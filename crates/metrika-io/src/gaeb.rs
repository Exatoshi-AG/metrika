//! GAEB DA XML 3.2 / 3.3 (`X81`, `X83`, `X84`, `X86`) Bidirectional Importer & Exporter.
//! Supports DACH / Swiss cross-border construction tender exchange cleanly in pure Rust.

use anyhow::{anyhow, Context, Result};
use rust_decimal::Decimal;
use std::collections::BTreeMap;
use std::path::Path;
use std::str::FromStr;

use crate::pdf::ExportDocInput;
use crate::sia451::{Sia451Chapter, Sia451Document, Sia451Position};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GaebPhase {
    /// X81 — Leistungsbeschreibung (Specification / Quantity survey)
    X81,
    /// X83 — Angebotsaufforderung (Tender request, blank prices)
    X83,
    /// X84 — Angebotsabgabe (Priced contractor offer)
    X84,
    /// X86 — Auftragserteilung (Awarded contract)
    X86,
}

impl GaebPhase {
    pub fn from_str_loose(s: &str) -> Self {
        match s.trim().to_uppercase().as_str() {
            "X81" | "81" | "DA81" => Self::X81,
            "X83" | "83" | "DA83" => Self::X83,
            "X86" | "86" | "DA86" => Self::X86,
            _ => Self::X84,
        }
    }

    pub fn phase_code(&self) -> &'static str {
        match self {
            Self::X81 => "81",
            Self::X83 => "83",
            Self::X84 => "84",
            Self::X86 => "86",
        }
    }

    pub fn extension(&self) -> &'static str {
        match self {
            Self::X81 => "x81",
            Self::X83 => "x83",
            Self::X84 => "x84",
            Self::X86 => "x86",
        }
    }
}

fn xml_esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

fn xml_unescape(s: &str) -> String {
    s.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&#10;", "\n")
        .replace("&#13;", "")
        .replace("&#160;", " ")
}

fn strip_tags(xml_fragment: &str) -> String {
    let mut out = String::with_capacity(xml_fragment.len());
    let mut in_tag = false;
    let mut tag_buf = String::new();
    for ch in xml_fragment.chars() {
        match ch {
            '<' => {
                in_tag = true;
                tag_buf.clear();
            }
            '>' => {
                in_tag = false;
                let low = tag_buf.trim().to_lowercase();
                if low == "br" || low == "br/" || low == "/p" || low == "p" {
                    if !out.ends_with('\n') && !out.is_empty() {
                        out.push('\n');
                    }
                }
            }
            _ if in_tag => tag_buf.push(ch),
            _ => out.push(ch),
        }
    }
    xml_unescape(&out)
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

/// Extract the first element's inner XML for `<tag ...>INNER</tag>` (case-sensitive local name).
fn extract_first_tag<'a>(xml: &'a str, tag: &str) -> Option<&'a str> {
    let open_pat = format!("<{tag}");
    let start = xml.find(&open_pat)?;
    let after_name = start + open_pat.len();
    // Ensure exact tag name boundary (`>`, space, or `/`)
    let next_ch = xml[after_name..].chars().next()?;
    if next_ch != '>' && !next_ch.is_whitespace() && next_ch != '/' {
        return None;
    }
    let gt = xml[after_name..].find('>')? + after_name;
    if xml[..gt].ends_with('/') {
        return Some("");
    }
    let close_pat = format!("</{tag}>");
    let end = xml[(gt + 1)..].find(&close_pat)? + gt + 1;
    Some(&xml[(gt + 1)..end])
}

/// Extract attribute `attr="value"` from an opening tag header.
fn extract_attr(open_tag: &str, attr: &str) -> Option<String> {
    let pat = format!("{attr}=\"");
    if let Some(i) = open_tag.find(&pat) {
        let rest = &open_tag[(i + pat.len())..];
        if let Some(e) = rest.find('"') {
            return Some(xml_unescape(&rest[..e]));
        }
    }
    let pat2 = format!("{attr}='");
    if let Some(i) = open_tag.find(&pat2) {
        let rest = &open_tag[(i + pat2.len())..];
        if let Some(e) = rest.find('\'') {
            return Some(xml_unescape(&rest[..e]));
        }
    }
    None
}

/// Collect balanced blocks `(open_tag_header, inner_xml)` for a given element name.
fn extract_all_blocks<'a>(xml: &'a str, tag: &str) -> Vec<(&'a str, &'a str)> {
    let mut blocks = Vec::new();
    let open_pat = format!("<{tag}");
    let close_pat = format!("</{tag}>");
    let mut cursor = 0usize;

    while let Some(rel) = xml[cursor..].find(&open_pat) {
        let start = cursor + rel;
        let after_name = start + open_pat.len();
        let next_ch = match xml[after_name..].chars().next() {
            Some(c) => c,
            None => break,
        };
        if next_ch != '>' && !next_ch.is_whitespace() && next_ch != '/' {
            cursor = after_name;
            continue;
        }
        let Some(gt_rel) = xml[after_name..].find('>') else { break };
        let gt = after_name + gt_rel;
        let header = &xml[start..=gt];
        if header.ends_with("/>") {
            blocks.push((header, ""));
            cursor = gt + 1;
            continue;
        }
        // Track nested same-name tags
        let mut depth = 1usize;
        let mut scan = gt + 1;
        let mut end_pos = None;
        while scan < xml.len() {
            let next_open = xml[scan..].find(&open_pat).map(|o| scan + o);
            let next_close = xml[scan..].find(&close_pat).map(|c| scan + c);
            match (next_open, next_close) {
                (Some(o), Some(c)) if o < c => {
                    let an = o + open_pat.len();
                    let valid = xml[an..]
                        .chars()
                        .next()
                        .map(|ch| ch == '>' || ch.is_whitespace() || ch == '/')
                        .unwrap_or(false);
                    if valid {
                        if let Some(ogt) = xml[an..].find('>') {
                            if !xml[o..=(an + ogt)].ends_with("/>") {
                                depth += 1;
                            }
                            scan = an + ogt + 1;
                            continue;
                        }
                    }
                    scan = an;
                }
                (_, Some(c)) => {
                    depth -= 1;
                    if depth == 0 {
                        end_pos = Some(c);
                        break;
                    }
                    scan = c + close_pat.len();
                }
                _ => break,
            }
        }
        if let Some(end) = end_pos {
            blocks.push((header, &xml[(gt + 1)..end]));
            cursor = end + close_pat.len();
        } else {
            break;
        }
    }
    blocks
}

/// Export a Metrika document to valid **GAEB DA XML 3.2** (`X81`, `X83`, `X84`, or `X86`).
pub fn render_gaeb_xml(input: &ExportDocInput<'_>, phase: GaebPhase) -> String {
    let pcode = phase.phase_code();
    let date_part = input.document.date.split('T').next().unwrap_or("2026-01-01");
    let blank_prices = matches!(phase, GaebPhase::X81 | GaebPhase::X83) || input.blank_tender_mode;

    let mut by_ch: BTreeMap<String, Vec<&metrika_core::DocumentPosition>> = BTreeMap::new();
    for p in input.positions {
        by_ch.entry(p.chapter_code.clone()).or_default().push(p);
    }

    let mut out = String::with_capacity(16_384);
    out.push_str(&format!(
        r##"<?xml version="1.0" encoding="UTF-8"?>
<GAEB xmlns="http://www.gaeb.de/GAEB_DA_XML/DA{pcode}/3.2">
  <GAEBInfo>
    <Version>3.2</Version>
    <VersDate>2013-10</VersDate>
    <Date>{date}</Date>
    <ProgSystem>Exatoshi AG Metrika 0.2</ProgSystem>
    <ProgName>Metrika GAEB DA XML Exporter</ProgName>
  </GAEBInfo>
  <PrjInfo>
    <NamePrj>{proj_num}</NamePrj>
    <LblPrj>{proj_name}</LblPrj>
    <Cur>{cur}</Cur>
    <CurLbl>{cur}</CurLbl>
  </PrjInfo>
  <Award>
    <DP>{pcode}</DP>
    <AwardInfo>
      <Cur>{cur}</Cur>
      <CurLbl>{cur}</CurLbl>
    </AwardInfo>
    <BoQ ID="BOQ_1">
      <BoQInfo>
        <Name>{doc_num}</Name>
        <LblBoQ>{doc_title}</LblBoQ>
        <Date>{date}</Date>
        <BoQBkdn>
          <Type>BoQLevel</Type>
          <Length>3</Length>
          <Num>Yes</Num>
        </BoQBkdn>
        <BoQBkdn>
          <Type>Item</Type>
          <Length>7</Length>
          <Num>Yes</Num>
        </BoQBkdn>
      </BoQInfo>
      <BoQBody>
"##,
        pcode = pcode,
        date = xml_esc(date_part),
        proj_num = xml_esc(&input.project.number),
        proj_name = xml_esc(&input.project.name),
        cur = xml_esc(&input.document.currency),
        doc_num = xml_esc(&input.document.number),
        doc_title = xml_esc(&input.document.title),
    ));

    let mut id_seq = 1usize;
    for (ch_code, positions) in &by_ch {
        let ch_name = input
            .chapters
            .iter()
            .find(|c| &c.code == ch_code)
            .map(|c| c.name.as_str())
            .unwrap_or("Capitolo");
        let ch_id = format!("CTGY_{id_seq}");
        id_seq += 1;

        out.push_str(&format!(
            r##"        <BoQCtgy ID="{ch_id}" RNoPart="{rno}">
          <LblTx><p><span>{ch_name}</span></p></LblTx>
          <BoQBody>
            <Itemlist>
"##,
            ch_id = ch_id,
            rno = xml_esc(ch_code),
            ch_name = xml_esc(ch_name),
        ));

        for p in positions {
            if p.unit.is_none() && p.description.trim().is_empty() {
                continue;
            }
            let item_id = format!("ITEM_{id_seq}");
            id_seq += 1;
            let first_line = p.description.lines().next().unwrap_or("").trim();
            let qu = p.unit.as_deref().unwrap_or("");
            let is_alt = p.is_alternative || metrika_core::is_qty_type_excluded(&p.quantity_type);

            out.push_str(&format!(
                "              <Item ID=\"{item_id}\" RNoPart=\"{rno}\">\n",
                item_id = item_id,
                rno = xml_esc(&p.pos_number),
            ));
            if is_alt {
                out.push_str("                <Provis>WithoutTotal</Provis>\n");
            }
            if !qu.is_empty() {
                out.push_str(&format!(
                    "                <Qty>{qty:.3}</Qty>\n                <QU>{qu}</QU>\n",
                    qty = p.quantity,
                    qu = xml_esc(qu),
                ));
                if !blank_prices {
                    out.push_str(&format!(
                        "                <UP>{up:.2}</UP>\n                <IT>{it:.2}</IT>\n",
                        up = p.unit_price,
                        it = p.amount,
                    ));
                }
            }
            out.push_str(&format!(
                r##"                <Description>
                  <CompleteText>
                    <DetailTxt><Text><p><span>{detail}</span></p></Text></DetailTxt>
                    <OutlineText><OutlTxt><TextOutlTxt><p><span>{outline}</span></p></TextOutlTxt></OutlTxt></OutlineText>
                  </CompleteText>
                </Description>
              </Item>
"##,
                detail = xml_esc(&p.description),
                outline = xml_esc(first_line),
            ));
        }

        out.push_str("            </Itemlist>\n          </BoQBody>\n        </BoQCtgy>\n");
    }

    out.push_str("      </BoQBody>\n    </BoQ>\n  </Award>\n</GAEB>\n");
    out
}

/// Write a Metrika document to a GAEB DA XML file (`.x81` / `.x83` / `.x84` / `.x86`).
pub fn write_gaeb_xml(input: &ExportDocInput<'_>, phase: GaebPhase, out_path: &Path) -> Result<()> {
    if let Some(parent) = out_path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }
    let xml = render_gaeb_xml(input, phase);
    std::fs::write(out_path, xml)?;
    Ok(())
}

/// Parse a GAEB DA XML (`X81`–`X86`, v3.0–3.3) string into canonical `Sia451Document`
/// ready for direct import into Metrika.
pub fn parse_gaeb_xml(xml: &str) -> Result<Sia451Document> {
    if !xml.contains("<GAEB") {
        return Err(anyhow!("Not a valid GAEB DA XML document (missing <GAEB root element)"));
    }

    let proj_name = extract_first_tag(xml, "LblPrj")
        .or_else(|| extract_first_tag(xml, "NamePrj"))
        .map(strip_tags)
        .unwrap_or_else(|| "GAEB Import".into());
    let doc_num = extract_first_tag(xml, "Name")
        .map(strip_tags)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "GAEB-001".into());
    let title = extract_first_tag(xml, "LblBoQ")
        .map(strip_tags)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| proj_name.clone());
    let generator = extract_first_tag(xml, "ProgSystem")
        .map(strip_tags)
        .unwrap_or_else(|| "GAEB DA XML".into());

    let mut chapters = Vec::new();
    let mut positions = Vec::new();

    let ctgys = extract_all_blocks(xml, "BoQCtgy");
    if ctgys.is_empty() {
        // Flat Itemlist without BoQCtgy
        let items = extract_all_blocks(xml, "Item");
        if !items.is_empty() {
            chapters.push(Sia451Chapter {
                code: "100".into(),
                edition_short: "26".into(),
                name: title.clone(),
            });
            for (hdr, body) in items {
                positions.push(parse_gaeb_item("100", hdr, body));
            }
        }
    } else {
        let mut idx = 0usize;
        for (ch_hdr, ch_body) in ctgys {
            idx += 1;
            let ch_code = extract_attr(ch_hdr, "RNoPart")
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| format!("{idx:03}"));
            let ch_lbl = extract_first_tag(ch_body, "LblTx")
                .map(strip_tags)
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| format!("Lot {ch_code}"));

            let items = extract_all_blocks(ch_body, "Item");
            if items.is_empty() {
                continue;
            }
            if !chapters.iter().any(|c: &Sia451Chapter| c.code == ch_code) {
                chapters.push(Sia451Chapter {
                    code: ch_code.clone(),
                    edition_short: "26".into(),
                    name: ch_lbl,
                });
            }
            for (ihdr, ibody) in items {
                positions.push(parse_gaeb_item(&ch_code, ihdr, ibody));
            }
        }
    }

    Ok(Sia451Document {
        raw_header: "GAEB DA XML".into(),
        project_name: proj_name,
        document_number: doc_num,
        title,
        generator,
        language: "de".into(),
        conditions: Vec::new(),
        chapters,
        positions,
        sender: "GAEB XML".into(),
    })
}

fn parse_gaeb_item(ch_code: &str, hdr: &str, body: &str) -> Sia451Position {
    let pos_num = extract_attr(hdr, "RNoPart")
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "001".into());
    let qty = extract_first_tag(body, "Qty")
        .and_then(|s| Decimal::from_str(s.trim().replace(',', ".").as_str()).ok())
        .unwrap_or(Decimal::ZERO);
    let unit = extract_first_tag(body, "QU")
        .map(strip_tags)
        .filter(|s| !s.is_empty());
    let up = extract_first_tag(body, "UP")
        .and_then(|s| Decimal::from_str(s.trim().replace(',', ".").as_str()).ok())
        .unwrap_or(Decimal::ZERO);

    let detail = extract_first_tag(body, "DetailTxt")
        .map(strip_tags)
        .filter(|s| !s.is_empty());
    let outline = extract_first_tag(body, "OutlineText")
        .or_else(|| extract_first_tag(body, "OutlTxt"))
        .map(strip_tags)
        .filter(|s| !s.is_empty());

    let desc = detail
        .or(outline)
        .unwrap_or_else(|| format!("Position {pos_num}"));

    Sia451Position {
        chapter_code: ch_code.to_string(),
        pos_number: pos_num,
        description_lines: desc.lines().map(String::from).collect(),
        rtype2_text: desc,
        unit,
        unit_price: up,
        quantity: qty,
        formulas: Vec::new(),
        ..Default::default()
    }
}

/// Read and parse a GAEB DA XML file (`.x81`, `.x83`, `.x84`, `.x86`, `.xml`) from disk.
pub fn read_gaeb_xml(path: &Path) -> Result<Sia451Document> {
    let bytes = std::fs::read(path)
        .with_context(|| format!("Cannot read GAEB XML file {}", path.display()))?;
    let text = String::from_utf8_lossy(&bytes);
    parse_gaeb_xml(&text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use metrika_core::*;
    use rust_decimal_macros::dec;

    #[test]
    fn gaeb_xml_x84_roundtrip() {
        let proj = Project {
            id: 1, number: "100".into(), contract_number: None, name: "Edificio Demo".into(),
            description: None, street: None, house_number: None, country: "CH".into(),
            post_code: Some("0000".into()), place: Some("Esempio".into()),
            client_address_id: None, architect_address_id: None, engineer_address_id: None,
            deadline_offer: None, work_start: None, status: "attivo".into(),
            active: true, created_at: "2026-12-10".into(), updated_at: "2026-12-10".into(),
        };
        let doc = Document {
            id: 1, project_id: 1, number: "OF-100".into(), doc_type: "OF".into(),
            title: "Rohbau & Betonarbeiten".into(), subject: None, uuid: "u".into(),
            date: "2026-12-10".into(), currency: "CHF".into(), language: "de".into(),
            gross_total: dec!(26800.00), net_without_vat: dec!(26800.00),
            vat_total: dec!(2170.80), net_total: dec!(28970.80),
            sia451_id: None, notes: None, parent_document_id: None, status: "bozza".into(),
            payment_days: 30, due_date: None, qr_reference: None, start_text: None, end_text: None,
            situation_number: 0, retention_pct: dec!(0), previous_billed_chf: dec!(0),
            created_at: "2026-12-10".into(), updated_at: "2026-12-10".into(),
        };
        let chs = vec![DocumentChapter {
            id: 1, document_id: 1, code: "241".into(), edition_year: 2019, version_year: 2026,
            name: "Ortbetonbau".into(), language: "de".into(), user_defined: false, sort_order: 1,
        }];
        let pos = vec![DocumentPosition {
            id: 1, document_id: 1, chapter_id: Some(1), chapter_code: "241".into(),
            pos_number: "511.113".into(), line_type: "cpn".into(), is_reserve: false,
            is_alternative: false, variant_group: None,
            description: "Bewehrungsstahl B500B, Durchmesser 18-26 mm".into(),
            unit: Some("kg".into()), quantity: dec!(8000), quantity_measured: dec!(8000),
            unit_price: dec!(3.35), amount: dec!(26800), vat_code: "1".into(),
            bkp_code: Some("211".into()), eccc_code: None, ecodevis_code: None,
            price_type: "A".into(), quantity_type: "A".into(),
            quantity_contract: dec!(8000), quantity_previous: dec!(0),
            remark: None, sort_order: 1,
        }];
        let inp = ExportDocInput {
            project: &proj, document: &doc, chapters: &chs, positions: &pos,
            measurements: &[], conditions: &[], blank_tender_mode: false, include_measurements: false,
        };
        let xml = render_gaeb_xml(&inp, GaebPhase::X84);
        assert!(xml.contains("http://www.gaeb.de/GAEB_DA_XML/DA84/3.2"));
        assert!(xml.contains("<UP>3.35</UP>"));

        let parsed = parse_gaeb_xml(&xml).unwrap();
        assert_eq!(parsed.chapters.len(), 1);
        assert_eq!(parsed.chapters[0].code, "241");
        assert_eq!(parsed.chapters[0].name, "Ortbetonbau");
        assert_eq!(parsed.positions.len(), 1);
        assert_eq!(parsed.positions[0].pos_number, "511.113");
        assert_eq!(parsed.positions[0].quantity, dec!(8000));
        assert_eq!(parsed.positions[0].unit_price, dec!(3.35));
        assert_eq!(parsed.positions[0].unit.as_deref(), Some("kg"));
        assert!(parsed.positions[0].description_lines[0].contains("B500B"));
    }
}
