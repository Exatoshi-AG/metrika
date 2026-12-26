use anyhow::Result;
use std::fs::File;
use std::io::Write;
use std::path::Path;
use zip::write::SimpleFileOptions;
use zip::ZipWriter;

use crate::l10n::label;
use crate::pdf::ExportDocInput;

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

fn str_cell(col: &str, row: usize, val: &str) -> String {
    format!(
        "<c r=\"{col}{row}\" t=\"inlineStr\"><is><t>{}</t></is></c>",
        xml_escape(val)
    )
}

fn num_cell(col: &str, row: usize, val: &str) -> String {
    format!("<c r=\"{col}{row}\"><v>{val}</v></c>")
}

fn formula_cell(col: &str, row: usize, expr: &str, cached: &str) -> String {
    format!("<c r=\"{col}{row}\"><f>{expr}</f><v>{cached}</v></c>")
}

/// Pure-Rust native Excel `.xlsx` exporter with live `=F*G` line formulas and `=SUM(...)` gross total.
pub fn export_xlsx(input: &ExportDocInput<'_>, out_path: &Path) -> Result<()> {
    let lang = input.document.language.as_str();
    let mut rows_xml = String::with_capacity(65_536);
    rows_xml.push_str(&format!(
        "<row r=\"1\">{}{}</row>",
        str_cell("A", 1, &format!("{} {} — {}", input.document.doc_type, input.document.number, input.document.title)),
        str_cell("E", 1, &format!("{}: {}-{}", label("Progetto", lang), input.project.number, input.project.name))
    ));
    rows_xml.push_str(&format!(
        "<row r=\"3\">{}{}{}{}{}{}{}{}{}</row>",
        str_cell("A", 3, label("Capitolo", lang)),
        str_cell("B", 3, label("Posizione", lang)),
        str_cell("C", 3, "Cd."),
        str_cell("D", 3, label("Descrizione", lang)),
        str_cell("E", 3, label("Un.", lang)),
        str_cell("F", 3, label("Quantità", lang)),
        str_cell("G", 3, label("Prezzo CHF", lang)),
        str_cell("H", 3, label("Importo CHF", lang)),
        str_cell("I", 3, "BKP")
    ));

    let first_data_row = 4usize;
    let mut r = first_data_row;
    for p in input.positions {
        let cd = if p.is_reserve { "R" } else if p.is_alternative { "A" } else { "" };
        let desc_clean = p.description.replace('\r', "");
        let qty_cell = if p.unit.is_some() { num_cell("F", r, &p.quantity.to_string()) } else { String::new() };
        let price_cell = if p.unit.is_some() { num_cell("G", r, &p.unit_price.to_string()) } else { String::new() };
        let amt_cell = if p.unit.is_some() && !p.is_alternative {
            formula_cell("H", r, &format!("ROUND(F{r}*G{r},2)"), &p.amount.to_string())
        } else {
            String::new()
        };
        rows_xml.push_str(&format!(
            "<row r=\"{r}\">{}{}{}{}{}{}{}{}{}</row>",
            str_cell("A", r, &p.chapter_code),
            str_cell("B", r, &p.pos_number),
            str_cell("C", r, cd),
            str_cell("D", r, &desc_clean),
            str_cell("E", r, p.unit.as_deref().unwrap_or("")),
            qty_cell,
            price_cell,
            amt_cell,
            str_cell("I", r, p.bkp_code.as_deref().unwrap_or("")),
        ));
        r += 1;
    }

    let last_data_row = r.saturating_sub(1).max(first_data_row);
    let mut tot_row = r + 1;
    rows_xml.push_str(&format!(
        "<row r=\"{tot_row}\">{}{}</row>",
        str_cell("D", tot_row, label("IMPORTO LORDO (CHF)", lang)),
        formula_cell("H", tot_row, &format!("SUM(H{first_data_row}:H{last_data_row})"), &input.document.gross_total.to_string())
    ));
    for c in input.conditions {
        if c.category == "gross" {
            continue;
        }
        tot_row += 1;
        let label = if c.is_percentage && c.percentage != rust_decimal::Decimal::ZERO {
            format!("{} ({}%)", crate::l10n::label(&c.name, lang), c.percentage.round_dp(3).normalize())
        } else {
            crate::l10n::label(&c.name, lang).to_string()
        };
        let val = if c.category == "subtotal" { c.subtotal_after } else { c.computed_amount };
        rows_xml.push_str(&format!(
            "<row r=\"{tot_row}\">{}{}</row>",
            str_cell("D", tot_row, &label),
            num_cell("H", tot_row, &val.to_string())
        ));
    }
    tot_row += 1;
    rows_xml.push_str(&format!(
        "<row r=\"{tot_row}\">{}{}</row>",
        str_cell("D", tot_row, label("TOTALE NETTO IVA INCL. (CHF)", lang)),
        num_cell("H", tot_row, &input.document.net_total.to_string())
    ));

    let sheet_xml = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">
  <cols>
    <col min="1" max="1" width="10" customWidth="1"/>
    <col min="2" max="2" width="12" customWidth="1"/>
    <col min="3" max="3" width="5" customWidth="1"/>
    <col min="4" max="4" width="60" customWidth="1"/>
    <col min="5" max="5" width="7" customWidth="1"/>
    <col min="6" max="8" width="14" customWidth="1"/>
    <col min="9" max="9" width="10" customWidth="1"/>
  </cols>
  <sheetData>{rows_xml}</sheetData>
</worksheet>"#
    );

    let workbook = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">
  <sheets><sheet name="Computo" sheetId="1" r:id="rId1"/></sheets>
</workbook>"#;

    let wb_rels = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/>
</Relationships>"#;

    let root_rels = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/>
</Relationships>"#;

    let content_types = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
  <Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
  <Default Extension="xml" ContentType="application/xml"/>
  <Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/>
  <Override PartName="/xl/worksheets/sheet1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/>
</Types>"#;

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
    zip.write_all(root_rels.as_bytes())?;
    zip.start_file("xl/workbook.xml", opts)?;
    zip.write_all(workbook.as_bytes())?;
    zip.start_file("xl/_rels/workbook.xml.rels", opts)?;
    zip.write_all(wb_rels.as_bytes())?;
    zip.start_file("xl/worksheets/sheet1.xml", opts)?;
    zip.write_all(sheet_xml.as_bytes())?;
    zip.finish()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use metrika_core::*;
    use rust_decimal_macros::dec;

    #[test]
    fn xlsx_writes_valid_zip_with_formulas() {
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
            currency: "CHF".into(), language: "it".into(), gross_total: dec!(500),
            net_without_vat: dec!(500), vat_total: dec!(40.5), net_total: dec!(540.5),
            sia451_id: None, notes: None, parent_document_id: None, status: "bozza".into(),
            payment_days: 30, due_date: None, qr_reference: None, start_text: None, end_text: None,
            situation_number: 0, retention_pct: dec!(0), previous_billed_chf: dec!(0),
            created_at: "2026-12-10".into(), updated_at: "2026-12-10".into(),
        };
        let pos = vec![DocumentPosition {
            id: 1, document_id: 1, chapter_id: None, chapter_code: "113".into(),
            pos_number: "111.101".into(), line_type: "cpn".into(), is_reserve: false,
            is_alternative: false, variant_group: None, description: "Recinzione".into(),
            unit: Some("m".into()), quantity: dec!(10), quantity_measured: dec!(10),
            unit_price: dec!(50), amount: dec!(500), vat_code: "1".into(),
            bkp_code: Some("211".into()), eccc_code: None, ecodevis_code: None,
            price_type: "A".into(), quantity_type: "A".into(),
            quantity_contract: dec!(10), quantity_previous: dec!(0), remark: None, sort_order: 1,
        }];
        let tmp = std::env::temp_dir().join("metrika_test_sheet.xlsx");
        export_xlsx(&ExportDocInput {
            project: &proj, document: &doc, chapters: &[], positions: &pos,
            measurements: &[], conditions: &[], blank_tender_mode: false, include_measurements: false,
        }, &tmp).unwrap();
        let f = File::open(&tmp).unwrap();
        let mut z = zip::ZipArchive::new(f).unwrap();
        let mut s = String::new();
        std::io::Read::read_to_string(&mut z.by_name("xl/worksheets/sheet1.xml").unwrap(), &mut s).unwrap();
        assert!(s.contains("ROUND(F4*G4,2)"));
        assert!(s.contains("SUM(H4:H4)"));
        let _ = std::fs::remove_file(&tmp);
    }
}
