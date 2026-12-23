use anyhow::Result;
use rust_decimal::Decimal;
use std::collections::BTreeMap;
use std::fs::File;
use std::io::Write;
use std::path::Path;
use zip::write::SimpleFileOptions;
use zip::ZipWriter;

use crate::l10n::label;
use crate::pdf::{format_chf, ExportDocInput};

fn xml_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 8);
    for ch in s.chars() {
        if ch.is_control() && ch != '\t' && ch != '\n' && ch != '\r' {
            continue;
        }
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(ch),
        }
    }
    out
}

fn w_cell(text: &str, bold: bool, red: bool, right: bool, width_dxa: u32, shade: Option<&str>) -> String {
    let align = if right { "<w:jc w:val=\"right\"/>" } else { "" };
    let shd = shade
        .map(|c| format!("<w:shd w:val=\"clear\" w:color=\"auto\" w:fill=\"{c}\"/>"))
        .unwrap_or_default();
    let rpr = format!(
        "<w:rPr><w:rFonts w:ascii=\"Helvetica Neue\" w:hAnsi=\"Helvetica Neue\"/><w:sz w:val=\"17\"/>{}{}</w:rPr>",
        if bold { "<w:b/>" } else { "" },
        if red { "<w:color w:val=\"C81E1E\"/>" } else { "" }
    );
    let mut paras = String::new();
    for line in text.split('\n') {
        paras.push_str(&format!(
            "<w:p><w:pPr><w:spacing w:before=\"20\" w:after=\"20\"/>{align}</w:pPr><w:r>{rpr}<w:t xml:space=\"preserve\">{}</w:t></w:r></w:p>",
            xml_escape(line)
        ));
    }
    format!("<w:tc><w:tcPr><w:tcW w:w=\"{width_dxa}\" w:type=\"dxa\"/>{shd}</w:tcPr>{paras}</w:tc>")
}

/// Pure-Rust native Word `.docx` exporter (zero external dependencies, compatible with Microsoft Word & Apple Pages).
pub fn export_docx(input: &ExportDocInput<'_>, out_path: &Path) -> Result<()> {
    let lang = input.document.language.as_str();
    let mut chapter_totals: BTreeMap<String, Decimal> = BTreeMap::new();
    for p in input.positions {
        if !p.is_alternative && p.unit.is_some() {
            *chapter_totals.entry(p.chapter_code.clone()).or_insert(Decimal::ZERO) += p.amount;
        }
    }

    let mut body = String::with_capacity(65_536);
    body.push_str(&format!(
        "<w:p><w:r><w:rPr><w:b/><w:sz w:val=\"28\"/></w:rPr><w:t>{} {} — {}</w:t></w:r></w:p>",
        xml_escape(&input.document.doc_type),
        xml_escape(&input.document.number),
        xml_escape(&input.document.title)
    ));
    body.push_str(&format!(
        "<w:p><w:r><w:rPr><w:sz w:val=\"20\"/></w:rPr><w:t>{}: {}-{} {}</w:t></w:r></w:p>",
        label("Progetto", lang),
        xml_escape(&input.project.number),
        xml_escape(&input.project.name),
        xml_escape(input.project.place.as_deref().unwrap_or(""))
    ));

    // Recapitulation table
    body.push_str(&format!(
        "<w:p><w:r><w:rPr><w:b/><w:sz w:val=\"22\"/></w:rPr><w:t>{}</w:t></w:r></w:p>",
        label("Ricapitolazione", lang)
    ));
    body.push_str("<w:tbl><w:tblPr><w:tblW w:w=\"9600\" w:type=\"dxa\"/></w:tblPr>");
    let active_codes: std::collections::BTreeSet<&str> =
        input.positions.iter().map(|p| p.chapter_code.as_str()).collect();
    let mut active_chs: Vec<&metrika_core::DocumentChapter> = input
        .chapters
        .iter()
        .filter(|c| active_codes.contains(c.code.as_str()))
        .collect();
    active_chs.sort_by(|a, b| {
        let an = a.code.parse::<i64>().unwrap_or(i64::MAX);
        let bn = b.code.parse::<i64>().unwrap_or(i64::MAX);
        an.cmp(&bn).then_with(|| a.code.cmp(&b.code))
    });
    for ch in active_chs {
        let tot = chapter_totals.get(&ch.code).copied().unwrap_or(Decimal::ZERO);
        let t_str = if input.blank_tender_mode && tot == Decimal::ZERO {
            ".................".into()
        } else {
            format!("{} {}", input.document.currency, format_chf(tot, 2))
        };
        body.push_str("<w:tr>");
        body.push_str(&w_cell(&format!("{} {}/{}", ch.code, match lang { "de" => "D", "fr" => "F", "en" => "E", _ => "I" }, ch.edition_year), false, false, false, 1600, None));
        body.push_str(&w_cell(&ch.name, false, false, false, 5800, None));
        body.push_str(&w_cell(&t_str, false, false, true, 2200, None));
        body.push_str("</w:tr>");
    }
    body.push_str("<w:tr>");
    body.push_str(&w_cell(label("Totale netto", lang), true, false, false, 7400, Some("F1F5F9")));
    body.push_str(&w_cell(&format!("{} {}", input.document.currency, format_chf(input.document.net_total, 2)), true, false, true, 2200, Some("F1F5F9")));
    body.push_str("</w:tr></w:tbl>");

    // Positions table
    body.push_str("<w:p><w:r><w:br w:type=\"page\"/></w:r></w:p>");
    body.push_str("<w:tbl><w:tblPr><w:tblW w:w=\"9600\" w:type=\"dxa\"/></w:tblPr>");
    body.push_str("<w:tr>");
    body.push_str(&w_cell(label("Pos.", lang), true, false, false, 1100, Some("DCDCDC")));
    body.push_str(&w_cell("Cd.", true, false, false, 400, Some("DCDCDC")));
    body.push_str(&w_cell(label("Descrizione", lang), true, false, false, 4900, Some("DCDCDC")));
    body.push_str(&w_cell(label("Un.", lang), true, false, false, 600, Some("DCDCDC")));
    body.push_str(&w_cell(label("Quantità", lang), true, false, true, 850, Some("DCDCDC")));
    body.push_str(&w_cell(label("Prezzo", lang), true, false, true, 850, Some("DCDCDC")));
    body.push_str(&w_cell(label("Importo", lang), true, false, true, 900, Some("DCDCDC")));
    body.push_str("</w:tr>");

    for p in input.positions {
        let cd = if p.is_reserve { "R" } else { "" };
        let unit = p.unit.as_deref().unwrap_or("");
        let (q, pr, am) = if p.unit.is_some() {
            (
                if p.quantity != Decimal::ZERO { format_chf(p.quantity, 2) } else { String::new() },
                if p.unit_price != Decimal::ZERO { format_chf(p.unit_price, 2) } else { "........".into() },
                if p.amount != Decimal::ZERO { format_chf(p.amount, 2) } else { "........".into() },
            )
        } else {
            (String::new(), String::new(), String::new())
        };
        body.push_str("<w:tr>");
        body.push_str(&w_cell(&format!("{}.{}", p.chapter_code, p.pos_number), false, p.is_reserve, false, 1100, None));
        body.push_str(&w_cell(cd, true, p.is_reserve, false, 400, None));
        body.push_str(&w_cell(&p.description, false, p.is_reserve, false, 4900, None));
        body.push_str(&w_cell(unit, false, false, false, 600, None));
        body.push_str(&w_cell(&q, false, false, true, 850, None));
        body.push_str(&w_cell(&pr, false, false, true, 850, None));
        body.push_str(&w_cell(&am, false, false, true, 900, None));
        body.push_str("</w:tr>");
    }
    body.push_str("</w:tbl>");

    let document_xml = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:body>{body}<w:sectPr><w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="1134" w:right="850" w:bottom="1134" w:left="907"/></w:sectPr></w:body>
</w:document>"#
    );

    let content_types = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
  <Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
  <Default Extension="xml" ContentType="application/xml"/>
  <Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/>
</Types>"#;

    let rels = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/>
</Relationships>"#;

    if let Some(parent) = out_path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }
    let file = File::create(out_path)?;
    let mut zip = ZipWriter::new(file);
    let opts = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    zip.start_file("[Content_Types].xml", opts)?;
    zip.write_all(content_types.as_bytes())?;
    zip.start_file("_rels/.rels", opts)?;
    zip.write_all(rels.as_bytes())?;
    zip.start_file("word/document.xml", opts)?;
    zip.write_all(document_xml.as_bytes())?;
    zip.finish()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use metrika_core::*;
    use rust_decimal_macros::dec;

    #[test]
    fn docx_writes_valid_zip_with_word_xml() {
        let proj = Project {
            id: 1, number: "001".into(), contract_number: None, name: "Test".into(),
            description: None, street: None, house_number: None, country: "CH".into(),
            post_code: None, place: Some("Lugano".into()),
            client_address_id: None, architect_address_id: None, engineer_address_id: None,
            deadline_offer: None, work_start: None, status: "attivo".into(),
            active: true, created_at: "2026-12-10".into(), updated_at: "2026-12-10".into(),
        };
        let doc = Document {
            id: 1, project_id: 1, number: "001".into(), doc_type: "OF".into(),
            title: "Offerta".into(), subject: None, uuid: "u".into(), date: "2026-12-10".into(),
            currency: "CHF".into(), language: "it".into(), gross_total: dec!(100),
            net_without_vat: dec!(100), vat_total: dec!(8.1), net_total: dec!(108.1),
            sia451_id: None, notes: None, parent_document_id: None, status: "bozza".into(),
            payment_days: 30, due_date: None, qr_reference: None, start_text: None, end_text: None,
            situation_number: 0, retention_pct: dec!(0), previous_billed_chf: dec!(0),
            created_at: "2026-12-10".into(), updated_at: "2026-12-10".into(),
        };
        let tmp = std::env::temp_dir().join("metrika_test_doc.docx");
        export_docx(&ExportDocInput {
            project: &proj, document: &doc, chapters: &[], positions: &[],
            measurements: &[], conditions: &[], blank_tender_mode: false, include_measurements: false,
        }, &tmp).unwrap();
        let f = File::open(&tmp).unwrap();
        let mut z = zip::ZipArchive::new(f).unwrap();
        assert!(z.by_name("word/document.xml").is_ok());
        let _ = std::fs::remove_file(&tmp);
    }
}
