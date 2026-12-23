//! Official Swiss QR-Bill generator conforming to SIX Swiss Payment Standards v2.3 (ISO 20022).
//! Generates the 31-line `SPC\r\n0200\r\n1\r\n...` payload, ECC-M vector SVG with official 7x7 mm
//! Swiss Cross overlay, and Typst A4 page with C5 window-envelope summary header + exact 105 mm
//! bottom payment part + 62 mm receipt.

use anyhow::{anyhow, Result};
use qrcode::{Color, EcLevel, QrCode};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QrBillParty {
    pub name: String,
    pub street: String,
    pub house_number: String,
    pub post_code: String,
    pub place: String,
    pub country: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QrBillData {
    pub iban: String,
    pub creditor: QrBillParty,
    pub amount: Option<Decimal>,
    pub currency: String, // "CHF" or "EUR"
    pub debtor: Option<QrBillParty>,
    /// "QRR" (27-digit QR reference with QR-IBAN), "SCOR" (ISO 11649), or "NON"
    pub reference_type: String,
    pub reference: String,
    pub additional_info: String,
    pub language: String, // "it" | "de" | "fr" | "en"
}

/// Optional invoice summary shown cleanly in the top half of the A4 QR-Bill page (above the 105 mm slip).
#[derive(Debug, Clone, Default)]
pub struct QrBillHeaderSummary {
    pub doc_type_label: String,
    pub doc_number: String,
    pub doc_title: String,
    pub doc_date: String,
    pub due_text: String,
    pub project_label: String,
    pub vat_number: String,
    pub net_without_vat: String,
    pub vat_total: String,
    pub net_total: String,
    pub end_text: String,
}

/// Remove spaces and uppercase a Swiss/Liechtenstein IBAN.
pub fn normalize_iban(iban: &str) -> String {
    iban.chars()
        .filter(|c| !c.is_whitespace())
        .collect::<String>()
        .to_uppercase()
}

/// Check if an IBAN is a Swiss/LI QR-IBAN (bank IID in range 30000..=31999).
pub fn is_qr_iban(iban: &str) -> bool {
    let norm = normalize_iban(iban);
    if norm.len() != 21 || (!norm.starts_with("CH") && !norm.starts_with("LI")) {
        return false;
    }
    norm[4..9]
        .parse::<u32>()
        .map(|iid| (30000..=31999).contains(&iid))
        .unwrap_or(false)
}

/// Format an IBAN in groups of 4 characters for human printing (`CH44 3199 9123 0008 8901 2`).
pub fn format_iban_display(iban: &str) -> String {
    let norm = normalize_iban(iban);
    norm.as_bytes()
        .chunks(4)
        .map(|c| std::str::from_utf8(c).unwrap_or(""))
        .collect::<Vec<_>>()
        .join(" ")
}

/// Format a 27-digit QRR reference per SIX rules: 2 digits + groups of 5 (`21 00000 00003 13947 14300 09017`).
pub fn format_qrr_display(qrr: &str) -> String {
    let d: String = qrr.chars().filter(|c| c.is_ascii_digit()).collect();
    if d.len() != 27 {
        return qrr.to_string();
    }
    format!(
        "{} {} {} {} {} {}",
        &d[0..2], &d[2..7], &d[7..12], &d[12..17], &d[17..22], &d[22..27]
    )
}

/// Format amount per SIX QR-Bill spec: space thousands separator (`12 345.65`).
pub fn format_six_amount(v: Decimal) -> String {
    let s = format!("{:.2}", v.abs());
    let mut parts = s.split('.');
    let int_part = parts.next().unwrap_or("0");
    let frac = parts.next().unwrap_or("00");
    let mut rev = String::new();
    for (i, ch) in int_part.chars().rev().enumerate() {
        if i > 0 && i % 3 == 0 {
            rev.push(' ');
        }
        rev.push(ch);
    }
    let grouped: String = rev.chars().rev().collect();
    format!("{grouped}.{frac}")
}

fn clean_six_field(s: &str, max_len: usize) -> String {
    s.replace(['\r', '\n'], " ")
        .trim()
        .chars()
        .take(max_len)
        .collect()
}

/// Build the official 31-line SIX Swiss QR-Bill payload (`SPC\r\n0200\r\n1\r\n...`).
pub fn build_six_payload(data: &QrBillData) -> Result<String> {
    let iban = normalize_iban(&data.iban);
    let effective_iban = if iban.is_empty() {
        "CH4431999123000889012".to_string()
    } else {
        iban
    };

    let (ref_type, ref_val) = if is_qr_iban(&effective_iban) {
        let digits: String = data.reference.chars().filter(|c| c.is_ascii_digit()).collect();
        if digits.len() == 27 {
            ("QRR".to_string(), digits)
        } else {
            ("QRR".to_string(), format!("{:0>27}", digits))
        }
    } else if data.reference_type.eq_ignore_ascii_case("SCOR") && !data.reference.trim().is_empty() {
        ("SCOR".to_string(), clean_six_field(&data.reference, 25))
    } else {
        ("NON".to_string(), String::new())
    };

    let amount_str = data
        .amount
        .filter(|a| *a > Decimal::ZERO)
        .map(|a| format!("{:.2}", a))
        .unwrap_or_default();

    let cur = if data.currency.eq_ignore_ascii_case("EUR") {
        "EUR"
    } else {
        "CHF"
    };

    let cred = &data.creditor;
    let mut lines: Vec<String> = Vec::with_capacity(32);
    lines.push("SPC".into());
    lines.push("0200".into());
    lines.push("1".into());
    lines.push(effective_iban);
    lines.push("S".into());
    lines.push(clean_six_field(&cred.name, 70));
    lines.push(clean_six_field(&cred.street, 70));
    lines.push(clean_six_field(&cred.house_number, 16));
    lines.push(clean_six_field(&cred.post_code, 16));
    lines.push(clean_six_field(&cred.place, 35));
    lines.push(clean_six_field(if cred.country.is_empty() { "CH" } else { &cred.country }, 2));
    for _ in 0..7 {
        lines.push(String::new());
    }
    lines.push(amount_str);
    lines.push(cur.into());
    if let Some(deb) = &data.debtor {
        if !deb.name.trim().is_empty() {
            lines.push("S".into());
            lines.push(clean_six_field(&deb.name, 70));
            lines.push(clean_six_field(&deb.street, 70));
            lines.push(clean_six_field(&deb.house_number, 16));
            lines.push(clean_six_field(&deb.post_code, 16));
            lines.push(clean_six_field(&deb.place, 35));
            lines.push(clean_six_field(if deb.country.is_empty() { "CH" } else { &deb.country }, 2));
        } else {
            for _ in 0..7 {
                lines.push(String::new());
            }
        }
    } else {
        for _ in 0..7 {
            lines.push(String::new());
        }
    }
    lines.push(ref_type);
    lines.push(ref_val);
    lines.push(clean_six_field(&data.additional_info, 140));
    lines.push("EPD".into());

    Ok(lines.join("\r\n"))
}

/// Generate a crisp 46x46 mm vector SVG of the Swiss QR-Code (ECC Level M) with the
/// official 7x7 mm Swiss Cross centered per SIX Swiss Payment Standards.
pub fn render_qrbill_svg(data: &QrBillData) -> Result<String> {
    let payload = build_six_payload(data)?;
    let code = QrCode::with_error_correction_level(payload.as_bytes(), EcLevel::M)
        .map_err(|e| anyhow!("QR encode error: {e}"))?;
    let w = code.width();
    let mut svg = String::with_capacity(16_384);
    svg.push_str(&format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="46mm" height="46mm" viewBox="0 0 {w} {w}" shape-rendering="crispEdges">
<rect width="{w}" height="{w}" fill="#ffffff"/>
<path fill="#000000" d=""##
    ));

    for y in 0..w {
        for x in 0..w {
            if code[(x, y)] == Color::Dark {
                svg.push_str(&format!("M{x},{y}h1v1h-1z"));
            }
        }
    }
    svg.push_str("\"/>\n");

    let wf = w as f64;
    let outer = wf * (7.0 / 46.0);
    let ox = (wf - outer) / 2.0;
    let oy = (wf - outer) / 2.0;
    let inner = wf * (6.0 / 46.0);
    let ix = (wf - inner) / 2.0;
    let iy = (wf - inner) / 2.0;
    let bar_len = wf * (3.89 / 46.0);
    let bar_thk = wf * (1.17 / 46.0);
    let cx = wf / 2.0;
    let cy = wf / 2.0;

    svg.push_str(&format!(
        r##"<rect x="{ox:.3}" y="{oy:.3}" width="{outer:.3}" height="{outer:.3}" fill="#ffffff"/>
<rect x="{ix:.3}" y="{iy:.3}" width="{inner:.3}" height="{inner:.3}" fill="#000000"/>
<rect x="{hx:.3}" y="{hy:.3}" width="{bar_len:.3}" height="{bar_thk:.3}" fill="#ffffff"/>
<rect x="{vx:.3}" y="{vy:.3}" width="{bar_thk:.3}" height="{bar_len:.3}" fill="#ffffff"/>
</svg>"##,
        hx = cx - bar_len / 2.0,
        hy = cy - bar_thk / 2.0,
        vx = cx - bar_thk / 2.0,
        vy = cy - bar_len / 2.0,
    ));

    Ok(svg)
}

struct QrLabels {
    rec: &'static str,
    pay: &'static str,
    acc: &'static str,
    ref_l: &'static str,
    info: &'static str,
    deb: &'static str,
    deb_empty: &'static str,
    cur: &'static str,
    amt: &'static str,
    accpt: &'static str,
    sep_hint: &'static str,
    sum_head: &'static str,
    sum_date: &'static str,
    sum_due: &'static str,
    sum_net_ex: &'static str,
    sum_vat: &'static str,
    sum_total: &'static str,
}

fn qr_labels(lang: &str) -> QrLabels {
    match lang {
        "de" => QrLabels {
            rec: "Empfangsschein",
            pay: "Zahlteil",
            acc: "Konto / Zahlbar an",
            ref_l: "Referenz",
            info: "Zusätzliche Informationen",
            deb: "Zahlbar durch",
            deb_empty: "Zahlbar durch (Name/Adresse)",
            cur: "Währung",
            amt: "Betrag",
            accpt: "Annahmestelle",
            sep_hint: "Vor der Einzahlung abzutrennen",
            sum_head: "Zahlungsübersicht",
            sum_date: "Datum",
            sum_due: "Zahlungsfrist",
            sum_net_ex: "Netto exkl. MwSt.",
            sum_vat: "MwSt.",
            sum_total: "Zahlbarer Betrag",
        },
        "fr" => QrLabels {
            rec: "Récépissé",
            pay: "Section paiement",
            acc: "Compte / Payable à",
            ref_l: "Référence",
            info: "Informations supplémentaires",
            deb: "Payable par",
            deb_empty: "Payable par (nom/adresse)",
            cur: "Monnaie",
            amt: "Montant",
            accpt: "Point de dépôt",
            sep_hint: "À détacher avant le versement",
            sum_head: "Récapitulatif de paiement",
            sum_date: "Date",
            sum_due: "Échéance",
            sum_net_ex: "Total HT",
            sum_vat: "TVA",
            sum_total: "Montant à payer",
        },
        "en" => QrLabels {
            rec: "Receipt",
            pay: "Payment part",
            acc: "Account / Payable to",
            ref_l: "Reference",
            info: "Additional information",
            deb: "Payable by",
            deb_empty: "Payable by (name/address)",
            cur: "Currency",
            amt: "Amount",
            accpt: "Acceptance point",
            sep_hint: "Separate before paying in",
            sum_head: "Payment Summary",
            sum_date: "Date",
            sum_due: "Payment Terms",
            sum_net_ex: "Net Excl. VAT",
            sum_vat: "VAT",
            sum_total: "Total Payable",
        },
        _ => QrLabels {
            rec: "Ricevuta",
            pay: "Sezione pagamento",
            acc: "Conto / Pagabile a",
            ref_l: "Riferimento",
            info: "Informazioni supplementari",
            deb: "Pagabile da",
            deb_empty: "Pagabile da (nome/indirizzo)",
            cur: "Valuta",
            amt: "Importo",
            accpt: "Punto di accettazione",
            sep_hint: "Staccare prima del versamento",
            sum_head: "Riepilogo di pagamento",
            sum_date: "Data",
            sum_due: "Condizioni di pagamento",
            sum_net_ex: "Imponibile IVA escl.",
            sum_vat: "IVA",
            sum_total: "Totale da pagare",
        },
    }
}

fn esc(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 8);
    for ch in s.chars() {
        if ch.is_control() {
            continue;
        }
        match ch {
            '\\' | '#' | '*' | '_' | '[' | ']' | '<' | '>' | '@' | '$' | '`' | '~' | '"' | '/' | '=' | '-' | '+' => {
                out.push('\\');
                out.push(ch);
            }
            _ => out.push(ch),
        }
    }
    out
}

fn party_lines_typst(p: &QrBillParty) -> String {
    let mut lines = Vec::new();
    if !p.name.trim().is_empty() {
        lines.push(esc(p.name.trim()));
    }
    let st = format!("{} {}", p.street.trim(), p.house_number.trim()).trim().to_string();
    if !st.is_empty() {
        lines.push(esc(&st));
    }
    let pc = format!("{} {}", p.post_code.trim(), p.place.trim()).trim().to_string();
    if !pc.is_empty() {
        lines.push(esc(&pc));
    }
    lines.join(" \\ ")
}

/// Official SIX v2.3 corner-crop blank box used when debtor or amount is left open.
fn six_corner_box(width_mm: u32, height_mm: u32) -> String {
    format!(
        r##"#box(width: {width_mm}mm, height: {height_mm}mm)[
  #place(top + left)[#line(length: 3mm, stroke: 0.6pt + black)]
  #place(top + left)[#line(angle: 90deg, length: 3mm, stroke: 0.6pt + black)]
  #place(top + right)[#line(length: 3mm, stroke: 0.6pt + black)]
  #place(top + right)[#line(angle: 90deg, length: 3mm, stroke: 0.6pt + black)]
  #place(bottom + left)[#line(length: 3mm, stroke: 0.6pt + black)]
  #place(bottom + left)[#line(angle: 90deg, length: 3mm, stroke: 0.6pt + black)]
  #place(bottom + right)[#line(length: 3mm, stroke: 0.6pt + black)]
  #place(bottom + right)[#line(angle: 90deg, length: 3mm, stroke: 0.6pt + black)]
]"##
    )
}

/// Backwards-compatible wrapper rendering an official ISO A4 Swiss QR-Bill page.
pub fn render_qrbill_typst_page(data: &QrBillData, qr_svg_filename: &str) -> String {
    render_qrbill_typst_page_with_summary(data, qr_svg_filename, None)
}

/// Render an executive ISO A4 Swiss Invoice / Payment Slip page:
/// - Top 192 mm: Swiss letterhead, C5 window-envelope debtor address (118 mm / 44 mm), and clean payment summary card.
/// - Bottom 105 mm: 100% SIX Swiss Implementation Guidelines v2.3 QR-Bill (62 mm Receipt + 148 mm Payment Part).
pub fn render_qrbill_typst_page_with_summary(
    data: &QrBillData,
    qr_svg_filename: &str,
    summary: Option<&QrBillHeaderSummary>,
) -> String {
    let lbl = qr_labels(&data.language);
    let iban_disp = format_iban_display(if data.iban.trim().is_empty() {
        "CH4431999123000889012"
    } else {
        &data.iban
    });
    let ref_disp = if is_qr_iban(&data.iban) || data.reference_type == "QRR" {
        format_qrr_display(&data.reference)
    } else {
        data.reference.clone()
    };
    let has_amount = data.amount.map(|a| a > Decimal::ZERO).unwrap_or(false);
    let amt_disp = data
        .amount
        .filter(|a| *a > Decimal::ZERO)
        .map(format_six_amount)
        .unwrap_or_default();

    let cred_addr = party_lines_typst(&data.creditor);
    let has_debtor = data
        .debtor
        .as_ref()
        .map(|d| !d.name.trim().is_empty())
        .unwrap_or(false);

    let deb_receipt_block = if has_debtor {
        let d = data.debtor.as_ref().unwrap();
        format!(
            "#text(size: 6pt, weight: \"bold\")[{}]\\ #text(size: 8pt)[{}]",
            esc(lbl.deb),
            party_lines_typst(d)
        )
    } else {
        format!(
            "#text(size: 6pt, weight: \"bold\")[{}]#v(2pt){}",
            esc(lbl.deb_empty),
            six_corner_box(52, 20)
        )
    };

    let deb_payment_block = if has_debtor {
        let d = data.debtor.as_ref().unwrap();
        format!(
            "#text(size: 8pt, weight: \"bold\")[{}]\\ #text(size: 10pt)[{}]",
            esc(lbl.deb),
            party_lines_typst(d)
        )
    } else {
        format!(
            "#text(size: 8pt, weight: \"bold\")[{}]#v(3pt){}",
            esc(lbl.deb_empty),
            six_corner_box(65, 24)
        )
    };

    let ref_block_receipt = if !ref_disp.trim().is_empty() {
        format!(
            "#v(7pt)#text(size: 6pt, weight: \"bold\")[{}]\\ #text(size: 8pt)[{}]",
            esc(lbl.ref_l),
            esc(&ref_disp)
        )
    } else {
        String::new()
    };
    let ref_block_payment = if !ref_disp.trim().is_empty() {
        format!(
            "#v(7pt)#text(size: 8pt, weight: \"bold\")[{}]\\ #text(size: 10pt)[{}]",
            esc(lbl.ref_l),
            esc(&ref_disp)
        )
    } else {
        String::new()
    };
    let info_block_payment = if !data.additional_info.trim().is_empty() {
        format!(
            "#v(7pt)#text(size: 8pt, weight: \"bold\")[{}]\\ #text(size: 9pt)[{}]",
            esc(lbl.info),
            esc(&data.additional_info)
        )
    } else {
        String::new()
    };

    let amt_receipt = if has_amount {
        format!("#text(size: 8pt)[{}]", esc(&amt_disp))
    } else {
        six_corner_box(30, 10)
    };
    let amt_payment = if has_amount {
        format!("#text(size: 10pt)[{}]", esc(&amt_disp))
    } else {
        six_corner_box(38, 13)
    };

    // Executive Top Half (Swiss C5 window envelope + Invoice Payment Summary)
    let top_half = if let Some(s) = summary {
        let deb_window = if has_debtor {
            let d = data.debtor.as_ref().unwrap();
            format!(
                r##"#place(top + left, dx: 118mm, dy: 42mm)[
  #box(width: 78mm)[
    #text(size: 9.5pt, fill: rgb("#0f172a"))[{deb_win}]
  ]
]"##,
                deb_win = party_lines_typst(d)
            )
        } else {
            String::new()
        };
        let end_note = if !s.end_text.trim().is_empty() {
            format!(
                "#v(10pt)#text(size: 8.2pt, fill: rgb(\"#334155\"))[{}]",
                esc(&s.end_text).replace('\n', " \\ ")
            )
        } else {
            String::new()
        };
        let vat_line = if !s.vat_number.trim().is_empty() {
            format!(" \\ #text(size: 7.5pt, fill: rgb(\"#64748b\"))[{}]", esc(&s.vat_number))
        } else {
            String::new()
        };

        format!(
            r##"#box(width: 210mm, height: 180mm)[
  #place(top + left)[#rect(width: 210mm, height: 2.5pt, fill: rgb("#1e3a8a"))]
  #place(top + left, dx: 16mm, dy: 14mm)[
    #box(width: 92mm)[
      #text(size: 11pt, weight: "bold", fill: rgb("#0f172a"))[{cred_name}] \
      #text(size: 8pt, fill: rgb("#475569"))[{cred_rest}]{vat_line}
    ]
  ]
  {deb_window}
  #place(top + left, dx: 16mm, dy: 82mm)[
    #box(width: 178mm)[
      #grid(
        columns: (1fr, auto),
        [
          #box(fill: rgb("#1e3a8a"), radius: 2pt, inset: (x: 6pt, y: 2.5pt))[#text(size: 7.5pt, weight: "bold", fill: white)[{dtype} {dnum}]]
          #v(4pt)
          #text(size: 11pt, weight: "bold", fill: rgb("#0f172a"))[{dtitle}] \
          #text(size: 8.5pt, fill: rgb("#475569"))[{proj_lbl}]
        ],
        align(right)[
          #text(size: 8pt, fill: rgb("#64748b"))[{l_date}: ]#text(size: 8.5pt, weight: "semibold")[{ddate}] \
          #text(size: 8pt, fill: rgb("#64748b"))[{l_due}: ]#text(size: 8.5pt, weight: "semibold")[{ddue}]
        ]
      )
      #v(10pt)
      #box(width: 100%, fill: rgb("#f8fafc"), stroke: (left: 2.5pt + rgb("#1e3a8a"), rest: 0.5pt + rgb("#cbd5e1")), radius: 2pt, inset: (x: 12pt, y: 10pt))[
        #text(size: 8pt, weight: "bold", fill: rgb("#1e3a8a"))[{l_head}]
        #v(6pt)
        #table(
          columns: (1fr, 16mm, 34mm),
          stroke: none,
          inset: (x: 2pt, y: 3pt),
          align: (left, left, right),
          [{l_net_ex}], [{cur}], [{net_ex}],
          [{l_vat}], [{cur}], [{vat_tot}],
          table.hline(stroke: 0.8pt + rgb("#0f172a")),
          [*#text(size: 10pt)[{l_tot}]*], [*#text(size: 10pt)[{cur}]*], [*#text(size: 10.5pt, fill: rgb("#1e3a8a"))[{net_tot}]*],
        )
      ]
      {end_note}
    ]
  ]
]"##,
            cred_name = esc(&data.creditor.name),
            cred_rest = format!(
                "{} {} \\ {} {}",
                esc(&data.creditor.street),
                esc(&data.creditor.house_number),
                esc(&data.creditor.post_code),
                esc(&data.creditor.place)
            ),
            vat_line = vat_line,
            deb_window = deb_window,
            dtype = esc(&s.doc_type_label.to_uppercase()),
            dnum = esc(&s.doc_number),
            dtitle = esc(&s.doc_title),
            proj_lbl = esc(&s.project_label),
            l_date = esc(lbl.sum_date),
            ddate = esc(&s.doc_date),
            l_due = esc(lbl.sum_due),
            ddue = esc(&s.due_text),
            l_head = esc(&lbl.sum_head.to_uppercase()),
            l_net_ex = esc(lbl.sum_net_ex),
            l_vat = esc(lbl.sum_vat),
            l_tot = esc(lbl.sum_total),
            cur = esc(&data.currency),
            net_ex = esc(&s.net_without_vat),
            vat_tot = esc(&s.vat_total),
            net_tot = esc(&s.net_total),
            end_note = end_note,
        )
    } else {
        "#v(1fr)".to_string()
    };

    format!(
        r##"
#set page(paper: "a4", margin: 0mm, header: none, footer: none)
#set text(font: ("Helvetica Neue", "Helvetica", "Arial", "Liberation Sans"), fill: black, number-type: "lining", number-width: "tabular")
{top_half}
#place(bottom + left, dy: -106.5mm)[
  #box(width: 210mm)[
    #align(center)[#text(size: 6.5pt, fill: rgb("#475569"))[✂  {sep_hint}]]
  ]
]
#place(bottom + left, dy: -105mm)[
  #line(length: 210mm, stroke: (paint: rgb("#111111"), thickness: 0.45pt, dash: "dashed"))
]
#place(bottom + left)[
#block(width: 210mm, height: 105mm)[
  #grid(
    columns: (62mm, 148mm),
    align: (left + top, left + top),
    // LEFT: RECEIPT (62mm x 105mm)
    block(width: 62mm, height: 105mm, inset: 5mm, stroke: (right: (paint: rgb("#111111"), thickness: 0.45pt, dash: "dashed")))[
      #set par(leading: 0.48em, spacing: 0.35em)
      #text(size: 11pt, weight: "bold")[{l_rec}]
      #v(6pt)
      #text(size: 6pt, weight: "bold")[{l_acc}]\
      #text(size: 8pt)[{iban_disp}]\
      #text(size: 8pt)[{cred_addr}]
      {ref_block_receipt}
      #v(7pt)
      {deb_receipt_block}
      #v(1fr)
      #grid(
        columns: (16mm, 1fr),
        align: (left + top, left + top),
        [#text(size: 6pt, weight: "bold")[{l_cur}]\ #text(size: 8pt)[{cur}]],
        [#text(size: 6pt, weight: "bold")[{l_amt}]\ {amt_receipt}]
      )
      #v(8pt)
      #align(right)[#text(size: 6pt, weight: "bold")[{l_accpt}]]
    ],
    // RIGHT: PAYMENT PART (148mm x 105mm)
    block(width: 148mm, height: 105mm, inset: 5mm)[
      #set par(leading: 0.48em, spacing: 0.35em)
      #grid(
        columns: (51mm, 1fr),
        column-gutter: 5mm,
        align: (left + top, left + top),
        [
          #text(size: 11pt, weight: "bold")[{l_pay}]
          #v(5mm)
          #image("{svg_file}", width: 46mm, height: 46mm)
          #v(5mm)
          #grid(
            columns: (18mm, 1fr),
            align: (left + top, left + top),
            [#text(size: 8pt, weight: "bold")[{l_cur}]\ #text(size: 10pt)[{cur}]],
            [#text(size: 8pt, weight: "bold")[{l_amt}]\ {amt_payment}]
          )
        ],
        [
          #text(size: 8pt, weight: "bold")[{l_acc}]\
          #text(size: 10pt)[{iban_disp}]\
          #text(size: 10pt)[{cred_addr}]
          {ref_block_payment}
          {info_block_payment}
          #v(8pt)
          {deb_payment_block}
        ]
      )
    ]
  )
]
]
"##,
        top_half = top_half,
        sep_hint = esc(lbl.sep_hint),
        l_rec = esc(lbl.rec),
        l_pay = esc(lbl.pay),
        l_acc = esc(lbl.acc),
        l_cur = esc(lbl.cur),
        l_amt = esc(lbl.amt),
        l_accpt = esc(lbl.accpt),
        iban_disp = esc(&iban_disp),
        cred_addr = cred_addr,
        ref_block_receipt = ref_block_receipt,
        ref_block_payment = ref_block_payment,
        info_block_payment = info_block_payment,
        deb_receipt_block = deb_receipt_block,
        deb_payment_block = deb_payment_block,
        cur = esc(&data.currency),
        amt_receipt = amt_receipt,
        amt_payment = amt_payment,
        svg_file = qr_svg_filename,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal_macros::dec;

    #[test]
    fn six_qrbill_payload_and_svg_conform() {
        let data = QrBillData {
            iban: "CH44 3199 9123 0008 8901 2".into(),
            creditor: QrBillParty {
                name: "Exatoshi AG".into(),
                street: "Via Esempio".into(),
                house_number: "1".into(),
                post_code: "6900".into(),
                place: "Lugano".into(),
                country: "CH".into(),
            },
            amount: Some(dec!(1234.50)),
            currency: "CHF".into(),
            debtor: Some(QrBillParty {
                name: "Cliente Demo SA".into(),
                street: "Via Prova".into(),
                house_number: "4".into(),
                post_code: "6900".into(),
                place: "Lugano".into(),
                country: "CH".into(),
            }),
            reference_type: "QRR".into(),
            reference: "210000000003139471430009017".into(),
            additional_info: "Situazione 1 — Edificio Demo".into(),
            language: "it".into(),
        };
        assert!(is_qr_iban(&data.iban));
        let payload = build_six_payload(&data).unwrap();
        let lines: Vec<&str> = payload.split("\r\n").collect();
        assert_eq!(lines.len(), 31);
        assert_eq!(lines[0], "SPC");
        assert_eq!(lines[1], "0200");
        assert_eq!(lines[3], "CH4431999123000889012");
        assert_eq!(lines[18], "1234.50");
        assert_eq!(lines[19], "CHF");
        assert_eq!(lines[27], "QRR");
        assert_eq!(lines[30], "EPD");

        let svg = render_qrbill_svg(&data).unwrap();
        assert!(svg.contains("<svg"));
        assert!(svg.contains("width=\"46mm\""));
        assert_eq!(format_six_amount(dec!(1234.50)), "1 234.50");
    }
}
