use anyhow::Result;
use rust_decimal::Decimal;
use rust_decimal_macros::dec;
use serde::{Deserialize, Serialize};
use std::str::FromStr;

fn default_lang() -> String {
    "it".into()
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Sia451Document {
    pub raw_header: String,
    pub project_name: String,
    pub document_number: String,
    pub title: String,
    pub generator: String,
    #[serde(default = "default_lang")]
    pub language: String,
    pub conditions: Vec<Sia451Condition>,
    pub chapters: Vec<Sia451Chapter>,
    pub positions: Vec<Sia451Position>,
    pub sender: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Sia451Condition {
    pub level: i32,
    pub name: String,
    pub is_percentage: bool,
    pub rate_or_amount: Decimal,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Sia451Chapter {
    pub code: String,
    pub edition_short: String,
    pub name: String,
}

/// Structured SIA 451 record-type `3` variable/option text line (`sub_rec = VVLL`).
/// Preserves leading spaces so variable overlays (`"up = ...."` + `"     Pz"` -> `"up = Pz"`)
/// and empty option selectors (`0301` -> catalog option #03) reconstruct identically to the source file.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Sia451VarLine {
    pub var_group: u32,
    pub line_num: u32,
    pub raw_text: String,
}

/// Structured SIA 451 record-type `6` measurement/formula line (`sub_rec = 0101..`).
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Sia451FormulaLine {
    pub formula: String,
    pub quantity: Decimal,
    pub operator: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Sia451Position {
    pub chapter_code: String,
    pub pos_number: String,
    /// Combined non-empty text lines (from record types `2` and `3`), kept for compatibility.
    pub description_lines: Vec<String>,
    /// Text payload from record type `2` (catalog Stichwort/Kurztext or full line 1).
    #[serde(default)]
    pub rtype2_text: String,
    /// Structured record type `3` lines preserving `sub_rec` (`VVLL`) and leading spaces.
    #[serde(default)]
    pub var_lines: Vec<Sia451VarLine>,
    pub unit: Option<String>,
    pub unit_price: Decimal,
    pub quantity: Decimal,
    #[serde(default)]
    pub price_type: Option<String>,
    #[serde(default)]
    pub quantity_type: Option<String>,
    pub formulas: Vec<String>,
    #[serde(default)]
    pub formula_lines: Vec<Sia451FormulaLine>,
}

fn slice_safe(s: &str, start: usize, end: usize) -> String {
    let chars: Vec<char> = s.chars().collect();
    if start >= chars.len() {
        return String::new();
    }
    let e = end.min(chars.len());
    chars[start..e].iter().collect::<String>().trim().to_string()
}

/// Slice preserving leading spaces (trimming only trailing whitespace/CR/LF).
fn slice_preserve_leading(s: &str, start: usize, end: usize) -> String {
    let chars: Vec<char> = s.chars().collect();
    if start >= chars.len() {
        return String::new();
    }
    let e = end.min(chars.len());
    chars[start..e]
        .iter()
        .collect::<String>()
        .trim_end()
        .to_string()
}

fn parse_sia_scaled(raw: &str, scale: u32) -> Decimal {
    let cleaned: String = raw
        .chars()
        .filter(|c| c.is_ascii_digit() || *c == '+' || *c == '-')
        .collect();
    if cleaned.is_empty() || cleaned == "+" || cleaned == "-" {
        return Decimal::ZERO;
    }
    let n = i128::from_str(&cleaned).unwrap_or(0);
    Decimal::from_i128_with_scale(n, scale)
}

/// Convert 2-digit SIA 451 edition year (`26` -> `2026`, `99` -> `1999`).
pub fn expand_sia_edition_year(edition_short: &str, fallback: i32) -> i32 {
    match edition_short.trim().parse::<i32>() {
        Ok(n) if n >= 1900 => n,
        Ok(n) if n >= 80 => 1900 + n,
        Ok(n) if n >= 0 => 2000 + n,
        _ => fallback,
    }
}

impl Sia451Document {
    /// Extract `(discount_pct, cash_discount_pct, vat_pct)` from SIA 451 `C` condition records.
    pub fn extract_conditions_summary(&self) -> (Option<Decimal>, Option<Decimal>, Option<Decimal>) {
        let mut discount = None;
        let mut cash_discount = None;
        let mut vat = None;
        for c in &self.conditions {
            if !c.is_percentage {
                continue;
            }
            let lower = c.name.to_lowercase();
            let pct = c.rate_or_amount.abs();
            if lower.contains("iva") || lower.contains("mwst") || lower.contains("tva") || lower.contains("vat") {
                vat = Some(pct);
            } else if lower.contains("sconto") || lower.contains("skonto") || lower.contains("escompte") {
                if pct > Decimal::ZERO {
                    cash_discount = Some(pct);
                }
            } else if lower.contains("ribasso") || lower.contains("rabatt") || lower.contains("rabais") || lower.contains("deduz") {
                if pct > Decimal::ZERO {
                    discount = Some(pct);
                }
            }
        }
        (discount, cash_discount, vat)
    }
}

/// Parse Swiss SIA 451 / IfA92 / IfA18 `.01s` / `.e1s` / `.d451` fixed-width record text.
pub fn parse_sia451(content: &str) -> Result<Sia451Document> {
    let mut doc = Sia451Document {
        language: "it".into(),
        ..Default::default()
    };

    let mut pos_index: std::collections::HashMap<(String, String), usize> =
        std::collections::HashMap::new();

    for line in content.lines() {
        if line.is_empty() {
            continue;
        }
        let rec = line.chars().next().unwrap_or(' ');
        match rec {
            'A' => {
                doc.raw_header = line.to_string();
                let lang_code = slice_safe(line, 41, 42);
                doc.language = match lang_code.as_str() {
                    "1" => "de".into(),
                    "2" => "fr".into(),
                    "3" => "it".into(),
                    "4" => "en".into(),
                    _ => "it".into(),
                };
                doc.project_name = slice_safe(line, 92, 122);
                doc.document_number = slice_safe(line, 122, 137);
                doc.title = slice_safe(line, 137, 167);
                doc.generator = slice_safe(line, 167, 230);
            }
            'C' => {
                let lvl = slice_safe(line, 1, 4).parse::<i32>().unwrap_or(0);
                let kind = slice_safe(line, 43, 44);
                let is_pct = kind == "%";
                let rate = if is_pct {
                    parse_sia_scaled(&slice_safe(line, 74, 82), 2)
                } else {
                    parse_sia_scaled(&slice_safe(line, 44, 60), 2)
                };
                let name = slice_safe(line, 92, 140);
                if !name.is_empty() || lvl == 0 {
                    doc.conditions.push(Sia451Condition {
                        level: lvl,
                        name: if name.is_empty() {
                            "Importo lordo".into()
                        } else {
                            name
                        },
                        is_percentage: is_pct,
                        rate_or_amount: rate,
                    });
                }
            }
            'G' => {
                let ch_code = slice_safe(line, 1, 4);
                let edition = slice_safe(line, 5, 7);
                let pos_raw = slice_safe(line, 7, 13);
                let sub_rec = slice_safe(line, 13, 17);
                let rtype = slice_safe(line, 41, 42);
                let payload_trimmed = slice_safe(line, 92, 300);

                if rtype == "1" {
                    doc.chapters.push(Sia451Chapter {
                        code: ch_code,
                        edition_short: edition,
                        name: payload_trimmed,
                    });
                    continue;
                }
                if pos_raw.is_empty() {
                    continue;
                }
                let pos_fmt = if pos_raw.len() == 6 && pos_raw.chars().all(|c| c.is_ascii_digit()) {
                    format!("{}.{}", &pos_raw[0..3], &pos_raw[3..6])
                } else if pos_raw.len() == 3 && pos_raw.chars().all(|c| c.is_ascii_digit()) {
                    format!("{pos_raw}.000")
                } else {
                    pos_raw.clone()
                };
                let key = (ch_code.clone(), pos_fmt.clone());
                let idx = if let Some(&i) = pos_index.get(&key) {
                    i
                } else {
                    let i = doc.positions.len();
                    doc.positions.push(Sia451Position {
                        chapter_code: ch_code,
                        pos_number: pos_fmt,
                        ..Default::default()
                    });
                    pos_index.insert(key, i);
                    i
                };
                let entry = &mut doc.positions[idx];
                match rtype.as_str() {
                    "2" => {
                        if !payload_trimmed.is_empty() {
                            if entry.rtype2_text.is_empty() {
                                entry.rtype2_text = payload_trimmed.clone();
                            } else {
                                entry.rtype2_text.push('\n');
                                entry.rtype2_text.push_str(&payload_trimmed);
                            }
                            entry.description_lines.push(payload_trimmed);
                        }
                    }
                    "3" => {
                        let raw_text = slice_preserve_leading(line, 92, 300);
                        let (var_group, line_num) = if sub_rec.len() == 4
                            && sub_rec.chars().all(|c| c.is_ascii_digit())
                        {
                            (
                                sub_rec[0..2].parse::<u32>().unwrap_or(0),
                                sub_rec[2..4].parse::<u32>().unwrap_or(0),
                            )
                        } else {
                            (0, entry.var_lines.len() as u32 + 1)
                        };
                        entry.var_lines.push(Sia451VarLine {
                            var_group,
                            line_num,
                            raw_text,
                        });
                        if !payload_trimmed.is_empty() {
                            entry.description_lines.push(payload_trimmed);
                        }
                    }
                    "5" => {
                        // SIA 451 fixed columns:
                        // [58..60] = 2-char CRB unit (`up`, `m `, `m2`, `m3`, `kg`, `pz`, ...)
                        // [60..61] = 1-char PriceType (`A`, `F`, `G`, `I`, `K`, `N`, `P`, `R`)
                        // [61..76] = signed unit price (scaled by 100)
                        let unit = slice_safe(line, 58, 60);
                        if !unit.is_empty() {
                            entry.unit = Some(unit);
                        }
                        let pt = slice_safe(line, 60, 61);
                        if !pt.is_empty() {
                            entry.price_type = Some(pt);
                        }
                        let price_raw = slice_safe(line, 61, 76);
                        let p = parse_sia_scaled(&price_raw, 2);
                        if p != Decimal::ZERO {
                            entry.unit_price = p;
                        }
                    }
                    "6" => {
                        // SIA 451 fixed columns:
                        // [43..44] = 1-char QuantityType (`A`..`W`; `Q/R/S/U` = eventuality/alt)
                        // [44..59] = signed quantity (scaled by 1000)
                        let qt = slice_safe(line, 43, 44);
                        if !qt.is_empty() && entry.quantity_type.is_none() {
                            entry.quantity_type = Some(qt);
                        }
                        let qty_raw = slice_safe(line, 44, 59);
                        let q = parse_sia_scaled(&qty_raw, 3);
                        if sub_rec.is_empty() {
                            entry.quantity = q;
                        } else if !payload_trimmed.is_empty() {
                            let op = if q.is_sign_negative() { "-" } else { "+" };
                            entry.formulas.push(payload_trimmed.clone());
                            entry.formula_lines.push(Sia451FormulaLine {
                                formula: payload_trimmed,
                                quantity: q.abs(),
                                operator: op.into(),
                            });
                        }
                    }
                    _ => {}
                }
            }
            'Z' => {
                doc.sender = slice_safe(line, 137, 230);
            }
            _ => {}
        }
    }
    Ok(doc)
}

/// Serialize a Metrika document to Swiss SIA 451 (`.e1s` / `.01s`) fixed-width records.
pub fn serialize_sia451(doc: &Sia451Document) -> String {
    let mut lines: Vec<String> = Vec::new();
    let date6 = chrono::Utc::now().format("%d%m%y").to_string();
    let lang_digit = match doc.language.to_lowercase().as_str() {
        "de" => "1",
        "fr" => "2",
        "en" => "4",
        _ => "3",
    };
    let hdr = format!(
        "A{date6}CRBX1721              010002      {lang_digit}ACC001              0000000000010000001001        {:<30}{:<15}{:<30}{:<20}{:<20}Metrika {} (Exatoshi AG)",
        doc.project_name.chars().take(30).collect::<String>(),
        doc.document_number.chars().take(15).collect::<String>(),
        doc.title.chars().take(30).collect::<String>(),
        "Exatoshi AG",
        "exatoshi.ch",
        env!("CARGO_PKG_VERSION")
    );
    lines.push(hdr);

    // Conditions (C records)
    lines.push("C000                                     0  +000000000000000".into());
    for (idx, c) in doc.conditions.iter().enumerate() {
        if c.level == 0 {
            continue;
        }
        let code = format!("{:03}", idx + 1);
        let scaled = (c.rate_or_amount * dec!(100)).round_dp(0).to_string();
        let num: i64 = scaled.parse().unwrap_or(0);
        let sign = if num < 0 { '-' } else { '+' };
        if c.is_percentage {
            lines.push(format!(
                "C{code}101        {:02}                        1 %+000000000000000+             {sign}{:06}           {}",
                c.level.saturating_sub(1),
                num.abs(),
                c.name
            ));
        } else {
            lines.push(format!(
                "C{code}502        {:02}                        1 P{sign}{:015}++000000000000                  {}",
                c.level.saturating_sub(1),
                num.abs(),
                c.name
            ));
        }
    }

    // Chapters & Positions (G records)
    let mut emitted_chapters = std::collections::HashSet::new();
    for ch in &doc.chapters {
        emitted_chapters.insert(ch.code.clone());
        lines.push(format!(
            "G{:<3} {:<2}                                  1                                                  {}",
            ch.code, ch.edition_short, ch.name
        ));
    }
    let ch_word = match doc.language.to_lowercase().as_str() {
        "de" => "Kapitel",
        "fr" => "Chapitre",
        "en" => "Chapter",
        _ => "Capitolo",
    };
    for p in &doc.positions {
        if !emitted_chapters.contains(&p.chapter_code) {
            emitted_chapters.insert(p.chapter_code.clone());
            lines.push(format!(
                "G{:<3} 26                                  1                                                  {} {}",
                p.chapter_code, ch_word, p.chapter_code
            ));
        }
        let p6 = p.pos_number.replace('.', "");
        let first_desc = if !p.rtype2_text.is_empty() {
            p.rtype2_text.as_str()
        } else {
            p.description_lines.first().map(|s| s.as_str()).unwrap_or("")
        };
        if first_desc.is_empty() {
            lines.push(format!(
                "G{:<3}   {:<6}                            2",
                p.chapter_code, p6
            ));
        } else {
            for r2_line in first_desc.lines() {
                lines.push(format!(
                    "G{:<3}   {:<6}                            2                                                  {}",
                    p.chapter_code, p6, r2_line
                ));
            }
        }
        if !p.var_lines.is_empty() {
            for vl in &p.var_lines {
                let sub = format!("{:02}{:02}", vl.var_group % 100, vl.line_num % 100);
                if vl.raw_text.is_empty() {
                    lines.push(format!(
                        "G{:<3}   {:<6}{sub}                        3",
                        p.chapter_code, p6
                    ));
                } else {
                    lines.push(format!(
                        "G{:<3}   {:<6}{sub}                        3                                                  {}",
                        p.chapter_code, p6, vl.raw_text
                    ));
                }
            }
        } else {
            for (li, extra) in p.description_lines.iter().skip(1).enumerate() {
                lines.push(format!(
                    "G{:<3}   {:<6}{:04}                        3                                                  {}",
                    p.chapter_code, p6, 101 + li, extra
                ));
            }
        }
        if let Some(u) = &p.unit {
            let pt = p.price_type.as_deref().unwrap_or("A");
            let qt = p.quantity_type.as_deref().unwrap_or("A");
            let p_cents: i128 = (p.unit_price * dec!(100)).round_dp(0).try_into().unwrap_or(0);
            let p_sign = if p_cents < 0 { '-' } else { '+' };
            lines.push(format!(
                "G{:<3}   {:<6}                            5                {:<2}{pt}{p_sign}{:012}",
                p.chapter_code,
                p6,
                u.chars().take(2).collect::<String>(),
                p_cents.abs()
            ));
            let q_milli: i128 = (p.quantity * dec!(1000)).round_dp(0).try_into().unwrap_or(0);
            let q_sign = if q_milli < 0 { '-' } else { '+' };
            lines.push(format!(
                "G{:<3}   {:<6}                            6 {qt}{q_sign}{:013}",
                p.chapter_code,
                p6,
                q_milli.abs()
            ));
            if !p.formula_lines.is_empty() {
                for (fi, fl) in p.formula_lines.iter().enumerate() {
                    let fq_milli: i128 = (fl.quantity * dec!(1000)).round_dp(0).try_into().unwrap_or(0);
                    let fq_sign = if fl.operator.trim() == "-" { '-' } else { '+' };
                    lines.push(format!(
                        "G{:<3}   {:<6}{:04}                        6 {qt}{fq_sign}{:013}                                  {}",
                        p.chapter_code,
                        p6,
                        101 + fi,
                        fq_milli.abs(),
                        fl.formula
                    ));
                }
            } else {
                for (fi, form) in p.formulas.iter().enumerate() {
                    lines.push(format!(
                        "G{:<3}   {:<6}{:04}                        6 {qt}{q_sign}{:013}                                  {}",
                        p.chapter_code,
                        p6,
                        101 + fi,
                        q_milli.abs(),
                        form
                    ));
                }
            }
        }
    }

    let total_lines = lines.len() + 1;
    lines.push(format!(
        "Z{date6}{date6}    010002      010002          {:013}   -0000000000010000001001        {:<30}{:<15}{}",
        total_lines,
        doc.project_name.chars().take(30).collect::<String>(),
        doc.document_number.chars().take(15).collect::<String>(),
        doc.sender
    ));
    lines.join("\r\n") + "\r\n"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_and_roundtrip_sia451_sample() {
        let sample = "A041126CRBX1721              010002      3ACC001              0000000000010000001001        DEMO                          001.26         DOCUMENTO DEMO                DEMO\r\n\
C005205        04                        1 %+000000000000000+             +000810           IVA\r\n\
G901 26                                  1                                                  Capitolo demo\r\n\
G901   111101                            2\r\n\
G901   1111010501                        3                                                       Pz\r\n\
G901   111101                            5                upA+\r\n\
G901   111101                            6 A+0000000001000\r\n\
G901   121101                            2                                                  Voce demo\r\n\
G901   121101                            5                m A+000000005000\r\n\
G901   121101                            6 A+0000000100000\r\n\
G901   1211010101                        6 A+0000000100000                                  80+30-10\r\n\
G901   131101                            2\r\n\
G901   1311010301                        3\r\n\
G901   131101                            5                pzA+\r\n\
G901   131101                            6 A+0000000001000\r\n\
Z141126041126    010002      010002          0000000000016   -0000000000010000001001        DEMO                          001.26         Exatoshi AG\r\n";
        let parsed = parse_sia451(sample).unwrap();
        assert_eq!(parsed.language, "it");
        assert_eq!(parsed.project_name, "DEMO");
        assert_eq!(parsed.document_number, "001.26");
        assert_eq!(parsed.chapters.len(), 1);
        assert_eq!(parsed.chapters[0].code, "901");
        assert_eq!(parsed.positions.len(), 3);

        // Verify unit extraction is cleanly 2 chars (`up`, `m`, `pz`) without PriceType `A` attached
        assert_eq!(parsed.positions[0].unit.as_deref(), Some("up"));
        assert_eq!(parsed.positions[0].price_type.as_deref(), Some("A"));
        assert_eq!(parsed.positions[0].var_lines.len(), 1);
        assert_eq!(parsed.positions[0].var_lines[0].var_group, 5);
        assert_eq!(parsed.positions[0].var_lines[0].raw_text, "     Pz");

        assert_eq!(parsed.positions[1].pos_number, "121.101");
        assert_eq!(parsed.positions[1].unit.as_deref(), Some("m"));
        assert_eq!(parsed.positions[1].quantity, dec!(100.000));
        assert_eq!(parsed.positions[1].unit_price, dec!(50.00));
        assert_eq!(parsed.positions[1].formulas, vec!["80+30-10"]);
        assert_eq!(parsed.conditions[0].rate_or_amount, dec!(8.10));

        // Empty rtype=3 selector preserved (`131.101` option #03)
        assert_eq!(parsed.positions[2].unit.as_deref(), Some("pz"));
        assert_eq!(parsed.positions[2].var_lines.len(), 1);
        assert_eq!(parsed.positions[2].var_lines[0].var_group, 3);
        assert_eq!(parsed.positions[2].var_lines[0].raw_text, "");

        let serialized = serialize_sia451(&parsed);
        let reparsed = parse_sia451(&serialized).unwrap();
        assert_eq!(reparsed.positions[0].var_lines.len(), 1);
        assert_eq!(reparsed.positions[0].var_lines[0].var_group, 5);
        assert_eq!(reparsed.positions[0].var_lines[0].raw_text, "     Pz");
        assert_eq!(reparsed.positions[1].unit.as_deref(), Some("m"));
        assert_eq!(reparsed.positions[1].quantity, dec!(100.000));
        assert_eq!(reparsed.positions[1].unit_price, dec!(50.00));
        assert_eq!(reparsed.positions[1].formula_lines.len(), 1);
        assert_eq!(reparsed.positions[1].formula_lines[0].quantity, dec!(100.000));
        assert_eq!(reparsed.positions[2].var_lines.len(), 1);
        assert_eq!(reparsed.positions[2].var_lines[0].var_group, 3);
        assert_eq!(reparsed.positions[2].var_lines[0].raw_text, "");
    }

    #[test]
    fn test_roundtrip_fixed_condition_and_signed_formula_lines() {
        let mut doc = Sia451Document {
            project_name: "ZURICH-TEST".into(),
            document_number: "OF-001".into(),
            title: "Ausschreibung".into(),
            language: "de".into(),
            conditions: vec![
                Sia451Condition {
                    level: 1,
                    name: "Pauschalabzug".into(),
                    is_percentage: false,
                    rate_or_amount: dec!(-1250.50),
                },
                Sia451Condition {
                    level: 2,
                    name: "MWST".into(),
                    is_percentage: true,
                    rate_or_amount: dec!(8.10),
                },
            ],
            positions: vec![Sia451Position {
                chapter_code: "241".into(),
                pos_number: "111.101".into(),
                rtype2_text: "Ortbeton Fundament".into(),
                unit: Some("m3".into()),
                unit_price: dec!(285.00),
                quantity: dec!(42.500),
                formula_lines: vec![
                    Sia451FormulaLine {
                        formula: "10*5*1".into(),
                        quantity: dec!(50.000),
                        operator: "+".into(),
                    },
                    Sia451FormulaLine {
                        formula: "Aussparung".into(),
                        quantity: dec!(7.500),
                        operator: "-".into(),
                    },
                ],
                ..Default::default()
            }],
            ..Default::default()
        };
        let raw = serialize_sia451(&doc);
        assert!(raw.contains("Kapitel 241"));
        assert!(!raw.contains("Metrika 0.3"));
        let reparsed = parse_sia451(&raw).unwrap();
        assert_eq!(reparsed.language, "de");
        let fixed = reparsed.conditions.iter().find(|c| c.name == "Pauschalabzug").unwrap();
        assert!(!fixed.is_percentage);
        assert_eq!(fixed.rate_or_amount, dec!(-1250.50));
        let fls = &reparsed.positions[0].formula_lines;
        assert_eq!(fls.len(), 2);
        assert_eq!(fls[0].quantity, dec!(50.000));
        assert_eq!(fls[0].operator, "+");
        assert_eq!(fls[1].quantity, dec!(7.500));
        assert_eq!(fls[1].operator, "-");
        doc.language = "fr".into();
        assert!(serialize_sia451(&doc).contains("Chapitre 241"));
    }
}
