use anyhow::{anyhow, Context, Result};
use metrika_core::*;
use rust_decimal::Decimal;
use rust_decimal_macros::dec;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::qrbill::{
    is_qr_iban, render_qrbill_svg, render_qrbill_typst_page_with_summary, QrBillData,
    QrBillHeaderSummary, QrBillParty,
};

/// Configurable Swiss print options.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PdfPrintOptions {
    #[serde(default)]
    pub include_cover_sheet: bool,
    #[serde(default = "default_true")]
    pub include_recapitulation: bool,
    #[serde(default = "default_true")]
    pub include_positions: bool,
    #[serde(default)]
    pub blank_tender_mode: bool,
    #[serde(default = "default_true")]
    pub include_measurements: bool,
    /// Show progressive Situation / Final Invoice comparison columns (`Contratto · Eseguito · Diff.`).
    #[serde(default)]
    pub include_diff_columns: bool,
    /// CRB abbreviated text mode (max 2 lines for headings & closed subpositions).
    #[serde(default)]
    pub short_text_mode: bool,
    /// Append official SIX Swiss QR-Bill payment slip on final page (auto-recommended on SI/AC/FA/FF/FR).
    #[serde(default)]
    pub include_qr_bill: bool,
    /// Optional subset of chapter codes to print (empty = all active chapters).
    #[serde(default)]
    pub chapter_filter: Vec<String>,
}

fn default_true() -> bool {
    true
}

impl Default for PdfPrintOptions {
    fn default() -> Self {
        Self {
            include_cover_sheet: false,
            include_recapitulation: true,
            include_positions: true,
            blank_tender_mode: false,
            include_measurements: true,
            include_diff_columns: false,
            short_text_mode: false,
            include_qr_bill: false,
            chapter_filter: Vec::new(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct ExportDocInput<'a> {
    pub project: &'a Project,
    pub document: &'a Document,
    pub chapters: &'a [DocumentChapter],
    pub positions: &'a [DocumentPosition],
    pub measurements: &'a [MeasurementLine],
    pub conditions: &'a [ConditionLine],
    pub blank_tender_mode: bool,
    pub include_measurements: bool,
}

/// Extended input carrying optional company/partner metadata and granular `PdfPrintOptions`.
#[derive(Debug, Clone)]
pub struct AdvancedExportInput<'a> {
    pub base: ExportDocInput<'a>,
    pub company: Option<&'a CompanyProfile>,
    pub client: Option<&'a Address>,
    pub architect: Option<&'a Address>,
    pub engineer: Option<&'a Address>,
    pub options: PdfPrintOptions,
}

/// Format a Decimal with Swiss thousands apostrophe (`12'345.65`).
pub fn format_chf(v: Decimal, decimals: usize) -> String {
    let neg = v.is_sign_negative();
    let s = format!("{:.prec$}", v.abs(), prec = decimals);
    let mut parts = s.split('.');
    let int_part = parts.next().unwrap_or("0");
    let frac_part = parts.next();

    let mut out = String::new();
    for (i, ch) in int_part.chars().rev().enumerate() {
        if i > 0 && i % 3 == 0 {
            out.push('\'');
        }
        out.push(ch);
    }
    let grouped: String = out.chars().rev().collect();
    let prefix = if neg { "-" } else { "" };
    match frac_part {
        Some(f) if decimals > 0 => format!("{prefix}{grouped}.{f}"),
        _ => format!("{prefix}{grouped}"),
    }
}

/// Escape text for Typst markup blocks `[...]`.
fn typst_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 16);
    for ch in s.chars() {
        if ch == '\r' || (ch.is_control() && ch != '\n' && ch != '\t') {
            continue;
        }
        match ch {
            '\\' | '#' | '*' | '_' | '[' | ']' | '<' | '>' | '@' | '$' | '`' | '~' | '"'
            | '/' | '=' | '-' | '+' => {
                out.push('\\');
                out.push(ch);
            }
            _ => out.push(ch),
        }
    }
    out
}

/// Escape text for Typst double-quoted strings `"..."`.
fn typst_str_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 8);
    for ch in s.chars() {
        if ch.is_control() {
            out.push(' ');
            continue;
        }
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            _ => out.push(ch),
        }
    }
    out
}

fn is_new_paragraph_marker(trimmed: &str) -> bool {
    trimmed.starts_with(". ")
        || trimmed.starts_with("• ")
        || trimmed.starts_with("- ")
        || trimmed.starts_with("– ")
        || trimmed.contains("......")
        || trimmed.contains("……")
        || trimmed.starts_with("Marca,")
        || trimmed.starts_with("Tipo,")
        || trimmed.starts_with("Prodotto")
        || trimmed.starts_with("Marke,")
        || trimmed.starts_with("Marque,")
        || trimmed.starts_with("Computo:")
        || trimmed.starts_with("Ausmass:")
        || trimmed.starts_with("Métré:")
        || trimmed.starts_with("Requisito ")
        || trimmed.starts_with("Protezione ")
        || trimmed.starts_with("Portata:")
        || trimmed.starts_with("Isolamento ")
}

/// Reflow legacy fixed-column (~32 char) CRB/SIA 451 wrapped lines into clean, wide Swiss prose:
/// - Rejoins hyphenated word-breaks (`mo-\ndificare` -> `modificare`, `po-\nsa.` -> `posa.`)
/// - Preserves intentional bullets (`. ` -> `• `), variable blanks (`......`), and user paragraph breaks
/// - Keeps user reserve lines cleanly legible without artificial 30-character stair-stepping.
pub fn reflow_crb_text(raw: &str) -> String {
    // Pre-pass: repair CRB split hyphenation when a variable placeholder (`Marca, tipo ......`)
    // was interleaved between `word-` and its lowercase continuation (`sa.`).
    let mut raw_lines: Vec<String> = raw.lines().map(|l| l.to_string()).collect();
    let mut idx = 0;
    while idx + 2 < raw_lines.len() {
        let l0 = raw_lines[idx].trim();
        let l1 = raw_lines[idx + 1].trim();
        let l2 = raw_lines[idx + 2].trim();
        let l0_hyph = l0.ends_with('-')
            && !l0.ends_with(" -")
            && l0.chars().rev().nth(1).map(|c| c.is_alphabetic()).unwrap_or(false);
        let l1_var = l1.contains("......") || l1.contains("……");
        let l2_cont = l2.chars().next().map(|c| c.is_lowercase()).unwrap_or(false) && l2.len() <= 16;
        if l0_hyph && l1_var && l2_cont {
            let mut stitched = l0.to_string();
            stitched.pop();
            stitched.push_str(l2);
            raw_lines[idx] = stitched;
            raw_lines.remove(idx + 2);
            continue;
        }
        idx += 1;
    }

    let mut paragraphs: Vec<String> = Vec::new();
    let mut cur = String::new();
    let mut prev_had_star = false;

    for raw_line in &raw_lines {
        let trimmed = raw_line.trim();
        if trimmed.is_empty() || trimmed.starts_with("-----") {
            if !cur.is_empty() {
                paragraphs.push(std::mem::take(&mut cur));
            }
            prev_had_star = false;
            continue;
        }

        let is_star_line = trimmed.starts_with('*') && trimmed.len() > 1;
        let line_clean = if let Some(rest) = trimmed.strip_prefix(". ") {
            format!("• {}", rest.trim())
        } else {
            trimmed.to_string()
        };

        let starts_new_para = cur.is_empty()
            || is_new_paragraph_marker(trimmed)
            || (is_star_line && !prev_had_star)
            || (!is_star_line && prev_had_star);

        if starts_new_para {
            if !cur.is_empty() {
                paragraphs.push(std::mem::take(&mut cur));
            }
            cur.push_str(&line_clean);
            prev_had_star = is_star_line;
            continue;
        }

        // Strip repeated leading '*' when continuing a soft-wrapped reserve block
        let cont = if is_star_line && prev_had_star {
            line_clean.trim_start_matches('*').trim_start()
        } else {
            line_clean.as_str()
        };

        // Rejoin legacy CRB hard hyphenation (`mon-` + `tata.` -> `montata.`)
        let ends_soft_hyphen = cur.ends_with('-')
            && !cur.ends_with(" -")
            && cur
                .chars()
                .rev()
                .nth(1)
                .map(|c| c.is_alphabetic())
                .unwrap_or(false)
            && cont
                .chars()
                .next()
                .map(|c| c.is_lowercase())
                .unwrap_or(false);

        if ends_soft_hyphen {
            cur.pop();
            cur.push_str(cont);
        } else if cur.ends_with("......") || cur.ends_with("……") {
            paragraphs.push(std::mem::take(&mut cur));
            cur.push_str(&line_clean);
        } else {
            cur.push(' ');
            cur.push_str(cont);
        }
        prev_had_star = is_star_line;
    }

    if !cur.is_empty() {
        paragraphs.push(cur);
    }
    paragraphs.join("\n")
}

/// Split a CRB `000` / `x00` / `x10` heading cleanly into `(bold_title, regular_remarks)`
/// so long legal disclaimers are NEVER rendered as a 12-line wall of bold text.
fn split_heading_and_remarks(raw: &str, is_zero_block: bool) -> (String, String) {
    let raw_lines: Vec<&str> = raw.lines().collect();
    if let Some(sep_idx) = raw_lines.iter().position(|l| l.trim().starts_with("-----")) {
        let head = reflow_crb_text(&raw_lines[..sep_idx].join("\n"));
        let body = reflow_crb_text(&raw_lines[(sep_idx + 1)..].join("\n"));
        return (head, body);
    }

    if is_zero_block {
        let mut iter = raw_lines.iter().map(|s| s.trim()).filter(|s| !s.is_empty());
        let first = iter.next().unwrap_or("").to_string();
        let rest: Vec<&str> = iter.collect();
        return (first, reflow_crb_text(&rest.join("\n")));
    }

    let remark_starters = [
        ". ",
        "Per quanto concerne",
        "Für die Vergütungsregeln",
        "Pour les règles",
        "In merito alle",
        "Estensione delle prestazioni",
        "Leistungsumfang",
        "Étendue des prestations",
    ];

    if let Some(idx) = raw_lines.iter().position(|l| {
        let t = l.trim();
        remark_starters.iter().any(|p| t.starts_with(p))
    }) {
        if idx > 0 {
            let head = reflow_crb_text(&raw_lines[..idx].join("\n"));
            let body = reflow_crb_text(&raw_lines[idx..].join("\n"));
            return (head, body);
        }
    }

    (reflow_crb_text(raw), String::new())
}

fn doc_type_label(code: &str, lang: &str) -> &'static str {
    match (code, lang) {
        ("OF", "de") => "Offerte",
        ("OF", "fr") => "Offre",
        ("OF", "en") => "Tender / Offer",
        ("OF", _) => "Offerta",
        ("CO", "de") => "Auftragsbestätigung",
        ("CO", "fr") => "Confirmation de commande",
        ("CO", "en") => "Order Confirmation",
        ("CO", _) => "Conferma ordinazione",
        ("VC", "de") => "Ausmassprotokoll",
        ("VC", "fr") => "Protocole de métré",
        ("VC", "en") => "Measurement Protocol",
        ("VC", _) => "Verbale computo",
        ("SI", "de") => "Teilrechnung",
        ("SI", "fr") => "Facture intermédiaire",
        ("SI", "en") => "Partial Invoice",
        ("SI", _) => "Situazione",
        ("AC", "de") => "Akontorechnung",
        ("AC", "fr") => "Facture d'acompte",
        ("AC", "en") => "Advance Invoice",
        ("AC", _) => "Acconto",
        ("FS", "de") => "Einzelrechnung",
        ("FS", "fr") => "Facture individuelle",
        ("FS", "en") => "Single Invoice",
        ("FS", _) => "Fattura singola",
        ("FA", "de") => "Rechnung",
        ("FA", "fr") => "Facture",
        ("FA", "en") => "Invoice",
        ("FA", _) => "Fattura",
        ("FF", "de") => "Schlussrechnung",
        ("FF", "fr") => "Facture finale",
        ("FF", "en") => "Final Invoice",
        ("FF", _) => "Fattura finale",
        ("FR", "de") => "Regierechnung",
        ("FR", "fr") => "Facture de régie",
        ("FR", "en") => "Daywork Invoice",
        ("FR", _) => "Fatturazione a regia",
        ("NC", "de") => "Gutschrift",
        ("NC", "fr") => "Note de crédit",
        ("NC", "en") => "Credit Note",
        ("NC", _) => "Nota di credito",
        _ => "Documento",
    }
}

struct PdfLabels {
    proj: &'static str,
    recap: &'static str,
    recap_chap_col: &'static str,
    recap_desc_col: &'static str,
    gross: &'static str,
    net_excl: &'static str,
    vat_lbl: &'static str,
    net_total: &'static str,
    total: &'static str,
    page: &'static str,
    of_word: &'static str,
    measure: &'static str,
    pos: &'static str,
    cd: &'static str,
    desc: &'static str,
    unit: &'static str,
    qty: &'static str,
    price: &'static str,
    amt: &'static str,
    client: &'static str,
    architect: &'static str,
    engineer: &'static str,
    site_loc: &'static str,
    deadline: &'static str,
    work_start: &'static str,
    pay_terms: &'static str,
    days_net: &'static str,
    stamp_sign: &'static str,
    client_sign: &'static str,
    contract_qty: &'static str,
    exec_qty: &'static str,
    diff_qty: &'static str,
    summary_title: &'static str,
}

fn labels_for(lang: &str) -> PdfLabels {
    match lang {
        "de" => PdfLabels {
            proj: "Projekt",
            recap: "Zusammenstellung der Kapitel",
            recap_chap_col: "Kapitel",
            recap_desc_col: "Bezeichnung",
            gross: "Bruttototal",
            net_excl: "Netto exkl. MwSt.",
            vat_lbl: "MwSt.",
            net_total: "Nettototal",
            total: "Total",
            page: "Seite",
            of_word: "von",
            measure: "Ausmass:",
            pos: "Pos.",
            cd: "Cd.",
            desc: "Beschreibung",
            unit: "ME",
            qty: "Menge",
            price: "Preis",
            amt: "Betrag",
            client: "Bauherrschaft",
            architect: "Architekt / Bauleitung",
            engineer: "Bauingenieur",
            site_loc: "Baustelle",
            deadline: "Eingabetermin",
            work_start: "Arbeitsbeginn",
            pay_terms: "Zahlungsfrist",
            days_net: "Tage netto",
            stamp_sign: "Ort, Datum / Stempel, Unterschrift Unternehmung",
            client_sign: "Ort, Datum / Visum Bauherrschaft · Bauleitung",
            contract_qty: "Vertrag",
            exec_qty: "Ausgef.",
            diff_qty: "Diff.",
            summary_title: "Finanzübersicht",
        },
        "fr" => PdfLabels {
            proj: "Projet",
            recap: "Récapitulation des chapitres",
            recap_chap_col: "Chapitre",
            recap_desc_col: "Désignation",
            gross: "Total brut",
            net_excl: "Total HT",
            vat_lbl: "TVA",
            net_total: "Total TTC",
            total: "Total",
            page: "Page",
            of_word: "sur",
            measure: "Métré:",
            pos: "Art.",
            cd: "Cd.",
            desc: "Description",
            unit: "Un.",
            qty: "Quantité",
            price: "Prix",
            amt: "Montant",
            client: "Maître d'ouvrage",
            architect: "Architecte / DT",
            engineer: "Ingénieur civil",
            site_loc: "Chantier",
            deadline: "Délai de remise",
            work_start: "Début des travaux",
            pay_terms: "Conditions paiement",
            days_net: "jours net",
            stamp_sign: "Lieu, date / Timbre, signature entreprise",
            client_sign: "Lieu, date / Visa Maître d'ouvrage · DT",
            contract_qty: "Contrat",
            exec_qty: "Exécuté",
            diff_qty: "Écart",
            summary_title: "Synthèse financière",
        },
        "en" => PdfLabels {
            proj: "Project",
            recap: "Chapter Recapitulation",
            recap_chap_col: "Chapter",
            recap_desc_col: "Work Section",
            gross: "Gross Total",
            net_excl: "Net Excl. VAT",
            vat_lbl: "VAT",
            net_total: "Net Total",
            total: "Total",
            page: "Page",
            of_word: "of",
            measure: "Takeoff:",
            pos: "Pos.",
            cd: "Cd.",
            desc: "Description",
            unit: "Unit",
            qty: "Quantity",
            price: "Price",
            amt: "Amount",
            client: "Client",
            architect: "Architect / Site Mgmt",
            engineer: "Civil Engineer",
            site_loc: "Site Location",
            deadline: "Submission Deadline",
            work_start: "Work Start",
            pay_terms: "Payment Terms",
            days_net: "days net",
            stamp_sign: "Place, Date / Stamp & Signature (Contractor)",
            client_sign: "Place, Date / Approval (Client / Site Mgmt)",
            contract_qty: "Contract",
            exec_qty: "Executed",
            diff_qty: "Diff.",
            summary_title: "Financial Summary",
        },
        _ => PdfLabels {
            proj: "Progetto",
            recap: "Ricapitolazione dei capitoli",
            recap_chap_col: "Capitolo",
            recap_desc_col: "Denominazione opera",
            gross: "Importo lordo",
            net_excl: "Imponibile IVA esclusa",
            vat_lbl: "IVA",
            net_total: "Totale netto",
            total: "Totale",
            page: "Pagina",
            of_word: "di",
            measure: "Computo:",
            pos: "Pos.",
            cd: "Cd.",
            desc: "Descrizione",
            unit: "Un.",
            qty: "Quantità",
            price: "Prezzo",
            amt: "Importo",
            client: "Committente",
            architect: "Architetto / Direzione Lavori",
            engineer: "Ingegnere civile",
            site_loc: "Ubicazione cantiere",
            deadline: "Termine d'inoltro",
            work_start: "Inizio lavori previsto",
            pay_terms: "Condizioni di pagamento",
            days_net: "giorni netto",
            stamp_sign: "Luogo, data / Timbro e firma impresa",
            client_sign: "Luogo, data / Visto Committente · Direzione Lavori",
            contract_qty: "Contratto",
            exec_qty: "Eseguito",
            diff_qty: "Diff.",
            summary_title: "Riepilogo finanziario",
        },
    }
}

fn price_type_text(pt: &str, lang: &str) -> Option<&'static str> {
    match (pt.trim().to_uppercase().as_str(), lang) {
        ("I", "de") => Some("Inbegr."),
        ("I", "fr") => Some("Inclus"),
        ("I", "en") => Some("Incl."),
        ("I", _) => Some("Incluso"),
        ("K", "de") => Some("Gratis"),
        ("K", "fr") => Some("Gratuit"),
        ("K", "en") => Some("Free"),
        ("K", _) => Some("Gratuito"),
        ("N", "de") => Some("Nicht off."),
        ("N", "fr") => Some("Non off."),
        ("N", "en") => Some("Not bid"),
        ("N", _) => Some("Non off."),
        _ => None,
    }
}

fn format_date_ch(iso: &str) -> String {
    let date_part = iso.split('T').next().unwrap_or(iso);
    let parts: Vec<&str> = date_part.split('-').collect();
    if parts.len() == 3 {
        format!("{}.{}.{}", parts[2], parts[1], parts[0])
    } else {
        date_part.to_string()
    }
}

fn format_address_block(addr: &Address) -> String {
    let mut lines = vec![format!("*{}*", typst_escape(&addr.name))];
    if let Some(st) = &addr.street {
        if !st.trim().is_empty() {
            lines.push(typst_escape(st.trim()));
        }
    }
    let city = format!(
        "{}-{} {}",
        addr.country,
        addr.post_code.as_deref().unwrap_or(""),
        addr.place.as_deref().unwrap_or("")
    )
    .trim()
    .to_string();
    if city.len() > 3 {
        lines.push(typst_escape(&city));
    }
    lines.join(" \\ ")
}

fn format_company_inline(comp: &CompanyProfile) -> String {
    let mut lines = Vec::new();
    let street = format!("{} {}", comp.street.trim(), comp.house_number.trim())
        .trim()
        .to_string();
    if !street.is_empty() {
        lines.push(typst_escape(&street));
    }
    let city = format!(
        "{}-{} {}",
        if comp.country.trim().is_empty() { "CH" } else { comp.country.trim() },
        comp.post_code.trim(),
        comp.place.trim()
    )
    .trim()
    .to_string();
    if city.len() > 3 {
        lines.push(typst_escape(&city));
    }
    let mut meta = Vec::new();
    if !comp.phone.trim().is_empty() {
        meta.push(comp.phone.trim().to_string());
    }
    if !comp.email.trim().is_empty() {
        meta.push(comp.email.trim().to_string());
    }
    if !comp.vat_number.trim().is_empty() {
        meta.push(comp.vat_number.trim().to_string());
    }
    if !meta.is_empty() {
        lines.push(format!(
            "#text(size: 7.4pt, fill: rgb(\"#64748b\"))[{}]",
            typst_escape(&meta.join(" · "))
        ));
    }
    lines.join(" \\ ")
}

/// Backwards-compatible wrapper using standard `ExportDocInput`.
pub fn render_typst_source(input: &ExportDocInput<'_>) -> String {
    let adv = AdvancedExportInput {
        base: input.clone(),
        company: None,
        client: None,
        architect: None,
        engineer: None,
        options: PdfPrintOptions {
            blank_tender_mode: input.blank_tender_mode,
            include_measurements: input.include_measurements,
            ..PdfPrintOptions::default()
        },
    };
    render_typst_source_advanced(&adv, None)
}

/// Render a publication-grade Swiss modernist Typst document with optional Executive Cover Sheet,
/// Recapitulation + SIA 118 Conditions, reflowed 5-level CRB/CPN chapters (standard or Situation difference columns),
/// and official SIX Swiss QR-Bill v2.3 with C5 window-envelope payment summary.
pub fn render_typst_source_advanced(
    adv: &AdvancedExportInput<'_>,
    qr_svg_filename: Option<&str>,
) -> String {
    let input = &adv.base;
    let opts = &adv.options;
    let lang = input.document.language.as_str();
    let lbl = labels_for(lang);
    let dtype_str = doc_type_label(&input.document.doc_type, lang);
    let date_ch = format_date_ch(&input.document.date);
    let place = input.project.place.as_deref().unwrap_or("");
    let place_date = if place.is_empty() {
        date_ch.clone()
    } else {
        format!("{place}, {date_ch}")
    };
    let cur = &input.document.currency;
    let dots = "..................";
    let company_name = adv
        .company
        .map(|c| c.name.trim())
        .filter(|s| !s.is_empty())
        .unwrap_or("Exatoshi AG");
    let footer_brand = adv
        .company
        .map(|c| c.footer_text.trim())
        .filter(|s| !s.is_empty())
        .unwrap_or(company_name);

    let filter_set: BTreeSet<&str> = opts.chapter_filter.iter().map(String::as_str).collect();
    let mut chapter_totals: BTreeMap<String, Decimal> = BTreeMap::new();
    let mut active_codes: BTreeSet<String> = BTreeSet::new();
    for p in input.positions {
        if !filter_set.is_empty() && !filter_set.contains(p.chapter_code.as_str()) {
            continue;
        }
        active_codes.insert(p.chapter_code.clone());
        if !p.is_alternative && !is_qty_type_excluded(&p.quantity_type) && p.unit.is_some() {
            *chapter_totals
                .entry(p.chapter_code.clone())
                .or_insert(Decimal::ZERO) += p.amount;
        }
    }

    let mut chapters_ordered: Vec<(String, i32, i32, String)> = input
        .chapters
        .iter()
        .filter(|c| active_codes.contains(&c.code))
        .map(|c| (c.code.clone(), c.edition_year, c.version_year, c.name.clone()))
        .collect();
    for code in &active_codes {
        if !chapters_ordered.iter().any(|(c, _, _, _)| c == code) {
            chapters_ordered.push((code.clone(), 2026, 2026, format!("{} {code}", crate::l10n::label("Capitolo", lang))));
        }
    }
    chapters_ordered.sort_by(|a, b| {
        let an = a.0.parse::<i64>().unwrap_or(i64::MAX);
        let bn = b.0.parse::<i64>().unwrap_or(i64::MAX);
        an.cmp(&bn).then_with(|| a.0.cmp(&b.0))
    });

    let crb_lang = Language::from_code(lang).crb_letter();
    let typst_lang = match lang {
        "de" | "fr" | "en" | "it" => lang,
        _ => "it",
    };

    let mut out = String::with_capacity(40_960);
    out.push_str(&format!(
        r##"#set document(title: "{title}", author: "{author}")
#set text(
  font: ("Helvetica Neue", "Helvetica", "Arial", "Liberation Sans"),
  size: 8.4pt,
  fill: rgb("#0f172a"),
  lang: "{typst_lang}",
  number-type: "lining",
  number-width: "tabular",
)
#set par(leading: 0.52em, spacing: 0.45em, justify: false)
#set page(
  paper: "a4",
  margin: (top: 18mm, bottom: 18mm, left: 16mm, right: 14mm),
  footer: [
    #line(length: 100%, stroke: 0.45pt + rgb("#cbd5e1"))
    #v(3pt)
    #grid(
      columns: (1fr, auto, 1fr),
      align(left)[#text(size: 7.2pt, fill: rgb("#475569"))[{footer_brand} · {dtype} {doc_num}]],
      align(center)[#text(size: 6.8pt, fill: rgb("#94a3b8"))[SIA 451 / IfA18]],
      align(right)[#text(size: 7.2pt, weight: "medium", fill: rgb("#334155"))[#context [{lbl_page} #counter(page).display("1") {lbl_of} #counter(page).final().first()]]]
    )
  ]
)
"##,
        title = typst_str_escape(&input.document.title),
        author = typst_str_escape(footer_brand),
        typst_lang = typst_lang,
        footer_brand = typst_escape(footer_brand),
        dtype = typst_escape(dtype_str),
        doc_num = typst_escape(&input.document.number),
        lbl_page = typst_escape(lbl.page),
        lbl_of = typst_escape(lbl.of_word),
    ));

    let mut has_emitted_page = false;

    // Project location string helper
    let mut site_parts = Vec::new();
    if let Some(d) = &input.project.description {
        if !d.trim().is_empty() {
            site_parts.push(d.trim().to_string());
        }
    }
    if let Some(st) = &input.project.street {
        let hn = input.project.house_number.as_deref().unwrap_or("");
        let s = format!("{} {}", st.trim(), hn.trim()).trim().to_string();
        if !s.is_empty() {
            site_parts.push(s);
        }
    }
    let pc_place = format!(
        "{}-{} {}",
        input.project.country,
        input.project.post_code.as_deref().unwrap_or(""),
        input.project.place.as_deref().unwrap_or("")
    )
    .trim()
    .to_string();
    if pc_place.len() > 3 {
        site_parts.push(pc_place.clone());
    }

    // ==================== 1. EXECUTIVE SWISS COVER SHEET (FRONTESPIZIO) ====================
    if opts.include_cover_sheet {
        has_emitted_page = true;
        let comp_block = if let Some(comp) = adv.company {
            if !comp.name.trim().is_empty() {
                format!(
                    "#text(size: 11.5pt, weight: \"bold\", fill: rgb(\"#0f172a\"))[{}] \\ #text(size: 8.2pt, fill: rgb(\"#475569\"))[{}]",
                    typst_escape(&comp.name),
                    format_company_inline(comp)
                )
            } else {
                format!("#text(size: 11.5pt, weight: \"bold\", fill: rgb(\"#0f172a\"))[{}]", typst_escape(company_name))
            }
        } else {
            format!("#text(size: 11.5pt, weight: \"bold\", fill: rgb(\"#0f172a\"))[{}]", typst_escape(company_name))
        };

        let cover_hero_title = if input.document.title.trim().is_empty()
            || input.document.title.trim().eq_ignore_ascii_case(dtype_str)
        {
            format!("{} — {}", input.project.number, input.project.name)
        } else {
            input.document.title.clone()
        };

        out.push_str(&format!(
            r##"
#rect(width: 100%, height: 3pt, fill: rgb("#1e3a8a"))
#v(12pt)
#grid(
  columns: (1fr, auto),
  [{comp_block}],
  align(right)[
    #box(fill: rgb("#1e3a8a"), radius: 2.5pt, inset: (x: 8pt, y: 3.5pt))[
      #text(size: 8pt, weight: "bold", fill: white, tracking: 0.06em)[{dtype_up}]
    ]
    #v(4pt)
    #text(size: 13pt, weight: "bold", fill: rgb("#0f172a"))[{doc_num}] \
    #text(size: 8.2pt, fill: rgb("#64748b"))[{place_date}]
  ]
)
#v(18pt)
#line(length: 100%, stroke: 0.5pt + rgb("#cbd5e1"))
#v(14pt)
#text(size: 15.5pt, weight: "bold", fill: rgb("#0f172a"))[{doc_title}]
"##,
            comp_block = comp_block,
            dtype_up = typst_escape(&dtype_str.to_uppercase()),
            doc_num = typst_escape(&input.document.number),
            place_date = typst_escape(&place_date),
            doc_title = typst_escape(&cover_hero_title),
        ));

        if let Some(subj) = &input.document.subject {
            if !subj.trim().is_empty() {
                out.push_str(&format!(
                    "\n#v(4pt)#text(size: 10pt, fill: rgb(\"#334155\"))[{}]\n",
                    typst_escape(subj.trim())
                ));
            }
        }

        // Architectural 2-column Metadata & Partners Card
        out.push_str(&format!(
            r##"
#v(16pt)
#box(width: 100%, fill: rgb("#f8fafc"), stroke: 0.55pt + rgb("#cbd5e1"), radius: 3pt, inset: (x: 13pt, y: 11pt))[
  #grid(
    columns: (42mm, 1fr),
    row-gutter: 7.5pt,
    column-gutter: 8pt,
    [#text(size: 7.8pt, weight: "bold", fill: rgb("#475569"))[{lbl_proj}]], [#text(weight: "bold")[{pnum} — {pname}]],
"##,
            lbl_proj = typst_escape(&lbl.proj.to_uppercase()),
            pnum = typst_escape(&input.project.number),
            pname = typst_escape(&input.project.name),
        ));

        if !site_parts.is_empty() {
            out.push_str(&format!(
                "    [#text(size: 7.8pt, weight: \"bold\", fill: rgb(\"#475569\"))[{}]], [{}],\n",
                typst_escape(&lbl.site_loc.to_uppercase()),
                site_parts
                    .iter()
                    .map(|s| typst_escape(s))
                    .collect::<Vec<_>>()
                    .join(" · ")
            ));
        }
        if let Some(c) = adv.client {
            out.push_str(&format!(
                "    [#text(size: 7.8pt, weight: \"bold\", fill: rgb(\"#475569\"))[{}]], [{}],\n",
                typst_escape(&lbl.client.to_uppercase()),
                format_address_block(c)
            ));
        }
        if let Some(a) = adv.architect {
            out.push_str(&format!(
                "    [#text(size: 7.8pt, weight: \"bold\", fill: rgb(\"#475569\"))[{}]], [{}],\n",
                typst_escape(&lbl.architect.to_uppercase()),
                format_address_block(a)
            ));
        }
        if let Some(e) = adv.engineer {
            out.push_str(&format!(
                "    [#text(size: 7.8pt, weight: \"bold\", fill: rgb(\"#475569\"))[{}]], [{}],\n",
                typst_escape(&lbl.engineer.to_uppercase()),
                format_address_block(e)
            ));
        }
        if let Some(dl) = &input.project.deadline_offer {
            if !dl.trim().is_empty() {
                out.push_str(&format!(
                    "    [#text(size: 7.8pt, weight: \"bold\", fill: rgb(\"#475569\"))[{}]], [{}],\n",
                    typst_escape(&lbl.deadline.to_uppercase()),
                    typst_escape(dl)
                ));
            }
        }
        if let Some(ws) = &input.project.work_start {
            if !ws.trim().is_empty() {
                out.push_str(&format!(
                    "    [#text(size: 7.8pt, weight: \"bold\", fill: rgb(\"#475569\"))[{}]], [{}],\n",
                    typst_escape(&lbl.work_start.to_uppercase()),
                    typst_escape(ws)
                ));
            }
        }
        if input.document.payment_days > 0 {
            out.push_str(&format!(
                "    [#text(size: 7.8pt, weight: \"bold\", fill: rgb(\"#475569\"))[{}]], [{} {}],\n",
                typst_escape(&lbl.pay_terms.to_uppercase()),
                input.document.payment_days,
                typst_escape(lbl.days_net)
            ));
        }
        out.push_str("  )\n]\n");

        if let Some(st) = &input.document.start_text {
            if !st.trim().is_empty() {
                out.push_str(&format!(
                    r##"
#v(14pt)
#box(width: 100%, stroke: (left: 2pt + rgb("#cbd5e1")), inset: (left: 10pt, y: 2pt))[
  #text(size: 8.5pt, fill: rgb("#334155"))[{st_txt}]
]
"##,
                    st_txt = typst_escape(st).replace('\n', " \\ ")
                ));
            }
        }

        // Executive Financial Summary Panel on Cover Sheet
        let gross_s = if opts.blank_tender_mode && input.document.gross_total == Decimal::ZERO {
            dots.to_string()
        } else {
            format_chf(input.document.gross_total, 2)
        };
        let net_ex_s = if opts.blank_tender_mode && input.document.net_without_vat == Decimal::ZERO {
            dots.to_string()
        } else {
            format_chf(input.document.net_without_vat, 2)
        };
        let vat_s = if opts.blank_tender_mode && input.document.vat_total == Decimal::ZERO {
            dots.to_string()
        } else {
            format_chf(input.document.vat_total, 2)
        };
        let net_s = if opts.blank_tender_mode && input.document.net_total == Decimal::ZERO {
            dots.to_string()
        } else {
            format_chf(input.document.net_total, 2)
        };
        let vat_pct_disp = input
            .conditions
            .iter()
            .find(|c| c.category == "vat")
            .map(|c| format!("{}%", c.percentage.round_dp(3).normalize()))
            .unwrap_or_else(|| "8.1%".into());

        out.push_str(&format!(
            r##"
#v(18pt)
#box(width: 100%, fill: white, stroke: (left: 3pt + rgb("#1e3a8a"), rest: 0.55pt + rgb("#cbd5e1")), radius: 2.5pt, inset: (x: 13pt, y: 11pt))[
  #text(size: 7.8pt, weight: "bold", fill: rgb("#1e3a8a"), tracking: 0.05em)[{sum_title}]
  #v(7pt)
  #table(
    columns: (1fr, 14mm, 36mm),
    stroke: none,
    inset: (x: 2pt, y: 3.5pt),
    align: (left, left, right),
    [{lbl_gross}], [{cur}], [{gross_s}],
    [{lbl_net_ex}], [{cur}], [{net_ex_s}],
    [{lbl_vat} ({vat_pct})], [{cur}], [{vat_s}],
    table.hline(stroke: 0.8pt + rgb("#0f172a")),
    [*#text(size: 10pt)[{lbl_net} ({cur})]*], [*#text(size: 10pt)[{cur}]*], [*#text(size: 11pt, fill: rgb("#1e3a8a"))[{net_s}]*],
    table.hline(stroke: 1.5pt + rgb("#0f172a")),
  )
]
#v(1fr)
#grid(
  columns: (1fr, 1fr),
  column-gutter: 24pt,
  [
    #text(size: 7.6pt, weight: "bold", fill: rgb("#475569"))[{lbl_stamp}]
    #v(28pt)
    #line(length: 100%, stroke: 0.5pt + rgb("#64748b"))
  ],
  [
    #text(size: 7.6pt, weight: "bold", fill: rgb("#475569"))[{lbl_client_sign}]
    #v(28pt)
    #line(length: 100%, stroke: 0.5pt + rgb("#64748b"))
  ]
)
"##,
            sum_title = typst_escape(&lbl.summary_title.to_uppercase()),
            lbl_gross = typst_escape(lbl.gross),
            lbl_net_ex = typst_escape(lbl.net_excl),
            lbl_vat = typst_escape(lbl.vat_lbl),
            vat_pct = typst_escape(&vat_pct_disp),
            lbl_net = typst_escape(lbl.net_total),
            cur = typst_escape(cur),
            gross_s = typst_escape(&gross_s),
            net_ex_s = typst_escape(&net_ex_s),
            vat_s = typst_escape(&vat_s),
            net_s = typst_escape(&net_s),
            lbl_stamp = typst_escape(lbl.stamp_sign),
            lbl_client_sign = typst_escape(lbl.client_sign),
        ));
    }

    // ==================== 2. RECAPITULATION PAGE (RIEPILOGO & CONDIZIONI SIA 118) ====================
    if opts.include_recapitulation {
        if has_emitted_page {
            out.push_str("\n#pagebreak()\n");
        }

        out.push_str(&format!(
            r##"
#rect(width: 100%, height: 2.5pt, fill: rgb("#1e3a8a"))
#v(8pt)
#grid(
  columns: (1fr, auto),
  [
    #text(size: 13pt, weight: "bold", fill: rgb("#0f172a"))[{dtype} {doc_num}]
"##,
            dtype = typst_escape(dtype_str),
            doc_num = typst_escape(&input.document.number),
        ));

        if !input.document.title.is_empty()
            && input.document.title.to_lowercase() != dtype_str.to_lowercase()
        {
            out.push_str(&format!(
                "    \\ #text(size: 9.5pt, weight: \"semibold\", fill: rgb(\"#334155\"))[{}]\n",
                typst_escape(&input.document.title)
            ));
        }
        if let Some(subj) = &input.document.subject {
            if !subj.trim().is_empty() {
                out.push_str(&format!(
                    "    \\ #text(size: 8.4pt, fill: rgb(\"#64748b\"))[{}]\n",
                    typst_escape(subj.trim())
                ));
            }
        }
        out.push_str(&format!(
            r##"  ],
  align(right)[
    #text(size: 8.4pt, weight: "medium", fill: rgb("#334155"))[{place_date}] \
    #text(size: 7.5pt, fill: rgb("#64748b"))[{comp_name}]
  ]
)
#v(10pt)
#box(width: 100%, fill: rgb("#f8fafc"), stroke: 0.5pt + rgb("#cbd5e1"), radius: 2.5pt, inset: (x: 10pt, y: 7pt))[
  #grid(
    columns: (24mm, 1fr),
    row-gutter: 3pt,
    [#text(size: 7.8pt, weight: "bold", fill: rgb("#475569"))[{lbl_proj_up}]],
    [#text(weight: "semibold")[{pnum} — {pname}]{site_extra}]
  )
]
#v(14pt)
#text(size: 9.5pt, weight: "bold", fill: rgb("#0f172a"))[{lbl_recap}]
#v(6pt)
#table(
  columns: (25mm, 1fr, 14mm, 34mm),
  stroke: none,
  inset: (x: 5pt, y: 4.5pt),
  align: (left, left, left, right),
  table.header(
    table.cell(fill: rgb("#0f172a"))[#text(size: 7.6pt, weight: "bold", fill: white)[{col_ch}]],
    table.cell(fill: rgb("#0f172a"))[#text(size: 7.6pt, weight: "bold", fill: white)[{col_desc}]],
    table.cell(fill: rgb("#0f172a"))[#text(size: 7.6pt, weight: "bold", fill: white)[{cur}]],
    table.cell(fill: rgb("#0f172a"))[#text(size: 7.6pt, weight: "bold", fill: white)[{col_amt}]],
  ),
"##,
            place_date = typst_escape(&place_date),
            comp_name = typst_escape(company_name),
            lbl_proj_up = typst_escape(&lbl.proj.to_uppercase()),
            pnum = typst_escape(&input.project.number),
            pname = typst_escape(&input.project.name),
            site_extra = if site_parts.is_empty() {
                String::new()
            } else {
                format!(
                    " \\ #text(size: 8pt, fill: rgb(\"#475569\"))[{}]",
                    site_parts
                        .iter()
                        .map(|s| typst_escape(s))
                        .collect::<Vec<_>>()
                        .join(" · ")
                )
            },
            lbl_recap = typst_escape(lbl.recap),
            col_ch = typst_escape(lbl.recap_chap_col),
            col_desc = typst_escape(lbl.recap_desc_col),
            cur = typst_escape(cur),
            col_amt = typst_escape(lbl.amt),
        ));

        for (idx, (code, ed, _ver, name)) in chapters_ordered.iter().enumerate() {
            let amt = chapter_totals.get(code).copied().unwrap_or(Decimal::ZERO);
            let amt_str = if opts.blank_tender_mode && amt == Decimal::ZERO {
                dots.to_string()
            } else {
                format_chf(amt, 2)
            };
            let bg = if idx % 2 == 1 {
                ", fill: rgb(\"#f8fafc\")"
            } else {
                ""
            };
            out.push_str(&format!(
                "  table.cell(stroke: (bottom: 0.35pt + rgb(\"#e2e8f0\")){bg})[#text(weight: \"semibold\")[{} {}/{}]], table.cell(stroke: (bottom: 0.35pt + rgb(\"#e2e8f0\")){bg})[{}], table.cell(stroke: (bottom: 0.35pt + rgb(\"#e2e8f0\")){bg})[#text(fill: rgb(\"#64748b\"))[{}]], table.cell(stroke: (bottom: 0.35pt + rgb(\"#e2e8f0\")){bg})[{}],\n",
                typst_escape(code),
                crb_lang,
                ed,
                typst_escape(name),
                typst_escape(cur),
                typst_escape(&amt_str)
            ));
        }

        let gross = input.document.gross_total;
        let gross_str = if opts.blank_tender_mode && gross == Decimal::ZERO {
            dots.to_string()
        } else {
            format_chf(gross, 2)
        };
        out.push_str(&format!(
            "  table.hline(stroke: 0.75pt + rgb(\"#0f172a\")),\n  table.cell(colspan: 2, fill: rgb(\"#f8fafc\"))[*{}*], table.cell(fill: rgb(\"#f8fafc\"))[*{}*], table.cell(fill: rgb(\"#f8fafc\"))[*{}*],\n",
            typst_escape(lbl.gross),
            typst_escape(cur),
            typst_escape(&gross_str)
        ));

        for c in input.conditions {
            if c.category == "gross" {
                continue;
            }
            let is_non_zero = c.percentage != Decimal::ZERO
                || c.fixed_amount != Decimal::ZERO
                || c.computed_amount != Decimal::ZERO;
            let show = match c.category.as_str() {
                "subtotal" | "vat" => !opts.blank_tender_mode || is_non_zero,
                _ => is_non_zero,
            };
            if !show {
                continue;
            }
            let label = if c.is_percentage && c.percentage != Decimal::ZERO {
                format!("{} ({}%)", crate::l10n::label(&c.name, lang), c.percentage.round_dp(3).normalize())
            } else {
                crate::l10n::label(&c.name, lang).to_string()
            };
            let val = if c.category == "subtotal" {
                c.subtotal_after
            } else {
                c.computed_amount
            };
            let val_str = if opts.blank_tender_mode && val == Decimal::ZERO {
                dots.to_string()
            } else {
                format_chf(val, 2)
            };
            let bold = c.category == "subtotal" || c.category == "vat";
            let is_deduction = val.is_sign_negative();
            if bold {
                out.push_str(&format!(
                    "  table.cell(colspan: 2, stroke: (top: 0.35pt + rgb(\"#cbd5e1\")))[*{}*], table.cell(stroke: (top: 0.35pt + rgb(\"#cbd5e1\")))[*{}*], table.cell(stroke: (top: 0.35pt + rgb(\"#cbd5e1\")))[*{}*],\n",
                    typst_escape(&label),
                    typst_escape(cur),
                    typst_escape(&val_str)
                ));
            } else if is_deduction {
                out.push_str(&format!(
                    "  table.cell(colspan: 2)[#text(fill: rgb(\"#475569\"))[{}]], [#text(fill: rgb(\"#64748b\"))[{}]], [#text(fill: rgb(\"#991b1b\"))[{}]],\n",
                    typst_escape(&label),
                    typst_escape(cur),
                    typst_escape(&val_str)
                ));
            } else {
                out.push_str(&format!(
                    "  table.cell(colspan: 2)[{}], [#text(fill: rgb(\"#64748b\"))[{}]], [{}],\n",
                    typst_escape(&label),
                    typst_escape(cur),
                    typst_escape(&val_str)
                ));
            }
        }

        if !opts.blank_tender_mode || input.document.net_total != Decimal::ZERO {
            out.push_str(&format!(
                "  table.hline(stroke: 0.9pt + rgb(\"#0f172a\")),\n  table.cell(colspan: 2, fill: rgb(\"#eff6ff\"), inset: (x: 5pt, y: 6pt))[*#text(size: 9.5pt, fill: rgb(\"#0f172a\"))[{} ({})]*], table.cell(fill: rgb(\"#eff6ff\"), inset: (x: 5pt, y: 6pt))[*#text(size: 9.5pt, fill: rgb(\"#1e3a8a\"))[{}]*], table.cell(fill: rgb(\"#eff6ff\"), inset: (x: 5pt, y: 6pt))[*#text(size: 10pt, fill: rgb(\"#1e3a8a\"))[{}]*],\n  table.hline(stroke: 1.5pt + rgb(\"#0f172a\")),\n",
                typst_escape(lbl.net_total),
                typst_escape(cur),
                typst_escape(cur),
                typst_escape(&format_chf(input.document.net_total, 2))
            ));
        }
        out.push_str(")\n");

        if let Some(et) = &input.document.end_text {
            if !et.trim().is_empty() {
                out.push_str(&format!(
                    r##"
#v(14pt)
#box(width: 100%, fill: rgb("#f8fafc"), stroke: (left: 2pt + rgb("#1e3a8a"), rest: 0.45pt + rgb("#e2e8f0")), radius: 2pt, inset: (x: 10pt, y: 8pt))[
  #text(size: 8.2pt, fill: rgb("#334155"))[{et_txt}]
]
"##,
                    et_txt = typst_escape(et).replace('\n', " \\ ")
                ));
            }
        }
    }

    // ==================== 3. CHAPTER PAGES (5-LEVEL REFLOWED CPN OR WITHDIFF) ====================
    if opts.include_positions {
        for (ch_code, ed, ver, ch_name) in &chapters_ordered {
            let ch_positions: Vec<&DocumentPosition> = input
                .positions
                .iter()
                .filter(|p| &p.chapter_code == ch_code)
                .collect();
            if ch_positions.is_empty() {
                continue;
            }
            let chap_label = format!("{ch_code} {crb_lang}/{ed}");
            let colspan_tot = if opts.include_diff_columns { 8 } else { 6 };

            out.push_str(&format!(
                r##"
#set page(
  margin: (top: 27mm, bottom: 17mm, left: 16mm, right: 14mm),
  header-ascent: 24%,
  header: [
    #set text(size: 8pt, fill: rgb("#0f172a"))
    #rect(width: 100%, height: 2pt, fill: rgb("#1e3a8a"))
    #v(4pt)
    #grid(
      columns: (1fr, auto),
      row-gutter: 2.5pt,
      [
        #text(weight: "bold", size: 8.8pt)[{dtype} {doc_num}]
        #h(8pt)
        #text(fill: rgb("#64748b"))[{lbl_proj}:] #text(weight: "medium")[{pnum} — {pname}]
      ],
      align(right)[
        #box(fill: rgb("#eff6ff"), stroke: 0.4pt + rgb("#bfdbfe"), radius: 2pt, inset: (x: 4.5pt, y: 1.5pt))[
          #text(size: 7.2pt, weight: "bold", fill: rgb("#1e3a8a"))[V'{ver}]
        ]
        #h(6pt)
        #text(size: 7.8pt, fill: rgb("#475569"))[{date_ch}]
      ],
      [
        #text(size: 8.8pt, weight: "bold", fill: rgb("#1e3a8a"))[{chap_lbl}]
        #h(6pt)
        #text(size: 8.8pt, weight: "bold", fill: rgb("#0f172a"))[{cname}]
      ],
      []
    )
    #v(3pt)
    #line(length: 100%, stroke: 0.65pt + rgb("#1e3a8a"))
  ]
)
"##,
                dtype = typst_escape(dtype_str),
                doc_num = typst_escape(&input.document.number),
                lbl_proj = typst_escape(lbl.proj),
                pnum = typst_escape(&input.project.number),
                pname = typst_escape(&input.project.name),
                chap_lbl = typst_escape(&chap_label),
                cname = typst_escape(ch_name),
                ver = ver,
                date_ch = typst_escape(&date_ch),
            ));

            if opts.include_diff_columns {
                out.push_str(&format!(
                    r##"#table(
  columns: (14mm, 6.5mm, 1fr, 9mm, 16mm, 16mm, 21mm, 16mm, 20mm),
  stroke: none,
  inset: (x: 2.2pt, y: 3pt),
  align: (left + top, center + top, left + top, left + bottom, right + bottom, right + bottom, right + bottom, right + bottom, right + bottom),
  table.header(
    table.cell(fill: rgb("#1e293b"), inset: (x: 2.5pt, y: 4.5pt))[#text(size: 7.2pt, weight: "bold", fill: white)[{lbl_pos}]],
    table.cell(fill: rgb("#1e293b"), inset: (x: 1.5pt, y: 4.5pt))[#text(size: 7.2pt, weight: "bold", fill: white)[{lbl_cd}]],
    table.cell(fill: rgb("#1e293b"), inset: (x: 2.5pt, y: 4.5pt))[#text(size: 7.2pt, weight: "bold", fill: white)[{lbl_desc}]],
    table.cell(fill: rgb("#1e293b"), inset: (x: 2pt, y: 4.5pt))[#text(size: 7.2pt, weight: "bold", fill: white)[{lbl_unit}]],
    table.cell(fill: rgb("#1e293b"), inset: (x: 2pt, y: 4.5pt))[#text(size: 7.2pt, weight: "bold", fill: white)[{lbl_cqty}]],
    table.cell(fill: rgb("#1e293b"), inset: (x: 2pt, y: 4.5pt))[#text(size: 7.2pt, weight: "bold", fill: white)[{lbl_eqty}]],
    table.cell(fill: rgb("#1e293b"), inset: (x: 2pt, y: 4.5pt))[#text(size: 7.2pt, weight: "bold", fill: white)[{lbl_dqty}]],
    table.cell(fill: rgb("#1e293b"), inset: (x: 2pt, y: 4.5pt))[#text(size: 7.2pt, weight: "bold", fill: white)[{lbl_price}]],
    table.cell(fill: rgb("#1e293b"), inset: (x: 2.5pt, y: 4.5pt))[#text(size: 7.2pt, weight: "bold", fill: white)[{lbl_amt}]],
  ),
"##,
                    lbl_pos = typst_escape(lbl.pos),
                    lbl_cd = typst_escape(lbl.cd),
                    lbl_desc = typst_escape(lbl.desc),
                    lbl_unit = typst_escape(lbl.unit),
                    lbl_cqty = typst_escape(lbl.contract_qty),
                    lbl_eqty = typst_escape(lbl.exec_qty),
                    lbl_dqty = typst_escape(lbl.diff_qty),
                    lbl_price = typst_escape(lbl.price),
                    lbl_amt = typst_escape(lbl.amt),
                ));
            } else {
                out.push_str(&format!(
                    r##"#table(
  columns: (15.5mm, 7.5mm, 1fr, 10.5mm, 20mm, 22mm, 24mm),
  stroke: none,
  inset: (x: 2.8pt, y: 3.2pt),
  align: (left + top, center + top, left + top, left + bottom, right + bottom, right + bottom, right + bottom),
  table.header(
    table.cell(fill: rgb("#1e293b"), inset: (x: 3pt, y: 4.8pt))[#text(size: 7.5pt, weight: "bold", fill: white)[{lbl_pos}]],
    table.cell(fill: rgb("#1e293b"), inset: (x: 2pt, y: 4.8pt))[#text(size: 7.5pt, weight: "bold", fill: white)[{lbl_cd}]],
    table.cell(fill: rgb("#1e293b"), inset: (x: 3pt, y: 4.8pt))[#text(size: 7.5pt, weight: "bold", fill: white)[{lbl_desc}]],
    table.cell(fill: rgb("#1e293b"), inset: (x: 2.5pt, y: 4.8pt))[#text(size: 7.5pt, weight: "bold", fill: white)[{lbl_unit}]],
    table.cell(fill: rgb("#1e293b"), inset: (x: 2.5pt, y: 4.8pt))[#text(size: 7.5pt, weight: "bold", fill: white)[{lbl_qty}]],
    table.cell(fill: rgb("#1e293b"), inset: (x: 2.5pt, y: 4.8pt))[#text(size: 7.5pt, weight: "bold", fill: white)[{lbl_price}]],
    table.cell(fill: rgb("#1e293b"), inset: (x: 3pt, y: 4.8pt))[#text(size: 7.5pt, weight: "bold", fill: white)[{lbl_amt}]],
  ),
"##,
                    lbl_pos = typst_escape(lbl.pos),
                    lbl_cd = typst_escape(lbl.cd),
                    lbl_desc = typst_escape(lbl.desc),
                    lbl_unit = typst_escape(lbl.unit),
                    lbl_qty = typst_escape(lbl.qty),
                    lbl_price = typst_escape(lbl.price),
                    lbl_amt = typst_escape(lbl.amt),
                ));
            }

            let mut current_block: Option<String> = None;
            let mut current_block_title = String::new();
            let mut current_block_sum = Decimal::ZERO;
            let mut current_block_has_priced = false;

            let emit_block_total =
                |out: &mut String, blk: &str, title: &str, sum: Decimal, blank: bool| {
                    let s_str = if blank && sum == Decimal::ZERO {
                        dots.to_string()
                    } else {
                        format_chf(sum, 2)
                    };
                    out.push_str(&format!(
                        "  table.cell(colspan: {colspan_tot}, fill: rgb(\"#f1f5f9\"), stroke: (top: 0.5pt + rgb(\"#94a3b8\"), bottom: 0.5pt + rgb(\"#cbd5e1\")), inset: (x: 3.5pt, y: 4pt))[*#text(size: 8.1pt, fill: rgb(\"#0f172a\"))[{} {} — {}]*], table.cell(fill: rgb(\"#f1f5f9\"), stroke: (top: 0.5pt + rgb(\"#94a3b8\"), bottom: 0.5pt + rgb(\"#cbd5e1\")), align: right + horizon, inset: (x: 3pt, y: 4pt))[*#text(size: 8.3pt, fill: rgb(\"#0f172a\"))[{}]*],\n",
                        typst_escape(lbl.total),
                        typst_escape(blk),
                        typst_escape(title),
                        typst_escape(&s_str)
                    ));
                };

            for p in &ch_positions {
                let digits: String = p
                    .pos_number
                    .chars()
                    .filter(|c| c.is_ascii_digit())
                    .collect();
                let block = if digits.len() >= 3 {
                    format!("{}00", &digits[0..1])
                } else {
                    "000".into()
                };
                if let Some(ref prev_blk) = current_block {
                    if prev_blk != &block && prev_blk != "000" && current_block_has_priced {
                        emit_block_total(
                            &mut out,
                            prev_blk,
                            &current_block_title,
                            current_block_sum,
                            opts.blank_tender_mode,
                        );
                        current_block_sum = Decimal::ZERO;
                        current_block_has_priced = false;
                    }
                }
                if current_block.as_deref() != Some(block.as_str()) {
                    current_block = Some(block.clone());
                    let (head, _) = split_heading_and_remarks(&p.description, block == "000");
                    let cleaned = head
                        .replace('\n', " ")
                        .trim()
                        .trim_end_matches(|c: char| c == ',' || c == ':' || c == ';')
                        .to_string();
                    current_block_title = cleaned;
                }

                let display_pos = p
                    .pos_number
                    .strip_suffix(".000")
                    .unwrap_or(&p.pos_number)
                    .to_string();
                let is_zero = display_pos == "000";
                let is_hundred = display_pos.len() == 3 && display_pos.ends_with("00");
                let is_ten = display_pos.len() == 3 && display_pos.ends_with('0') && !is_hundred;
                let is_alt_row = p.is_alternative || is_qty_type_excluded(&p.quantity_type);

                let cd = if p.is_reserve {
                    "#box(fill: rgb(\"#c81e1e\"), radius: 1.8pt, inset: (x: 3.2pt, y: 1.2pt))[#text(size: 6.8pt, weight: \"bold\", fill: white)[R]]"
                } else if is_alt_row {
                    "#box(fill: rgb(\"#b45309\"), radius: 1.8pt, inset: (x: 3.2pt, y: 1.2pt))[#text(size: 6.8pt, weight: \"bold\", fill: white)[A]]"
                } else {
                    ""
                };

                // Optional CRB short-text mode (max 2 lines on non-priced headings/closed subpositions)
                let effective_raw: String = if opts.short_text_mode && p.unit.is_none() {
                    p.description
                        .lines()
                        .filter(|l| !l.trim().starts_with("-----"))
                        .take(2)
                        .collect::<Vec<_>>()
                        .join("\n")
                } else {
                    p.description.clone()
                };

                let mut desc_rendered = if is_hundred {
                    let (head, body) = split_heading_and_remarks(&effective_raw, is_zero);
                    let head_esc = typst_escape(&head).replace('\n', " \\ ");
                    let body_esc = typst_escape(&body).replace('\n', " \\ ");
                    if is_zero {
                        if body_esc.trim().is_empty() {
                            format!("#text(size: 8.2pt, weight: \"bold\", fill: rgb(\"#334155\"))[{head_esc}]")
                        } else {
                            format!(
                                "#box(width: 100%, fill: rgb(\"#f8fafc\"), stroke: (left: 1.6pt + rgb(\"#94a3b8\")), inset: (left: 6pt, right: 4pt, y: 3.5pt))[#text(size: 8pt, weight: \"bold\", fill: rgb(\"#334155\"))[{head_esc}] \\ #v(1.5pt)#text(size: 7.3pt, fill: rgb(\"#475569\"))[{body_esc}]]"
                            )
                        }
                    } else if body_esc.trim().is_empty() {
                        format!(
                            "#v(3pt)#box(width: 100%, stroke: (bottom: 0.55pt + rgb(\"#1e3a8a\")), inset: (bottom: 2.5pt))[#text(size: 9pt, weight: \"bold\", fill: rgb(\"#0f172a\"))[{head_esc}]]"
                        )
                    } else {
                        format!(
                            "#v(3pt)#box(width: 100%, stroke: (bottom: 0.55pt + rgb(\"#1e3a8a\")), inset: (bottom: 2.5pt))[#text(size: 9pt, weight: \"bold\", fill: rgb(\"#0f172a\"))[{head_esc}]]#v(2.5pt)#text(size: 7.4pt, fill: rgb(\"#475569\"))[{body_esc}]"
                        )
                    }
                } else if is_ten {
                    let (head, body) = split_heading_and_remarks(&effective_raw, false);
                    let head_esc = typst_escape(&head).replace('\n', " \\ ");
                    let body_esc = typst_escape(&body).replace('\n', " \\ ");
                    if body_esc.trim().is_empty() {
                        format!("#v(2pt)#text(size: 8.4pt, weight: \"semibold\", fill: rgb(\"#1e293b\"))[{head_esc}]")
                    } else {
                        format!(
                            "#v(2pt)#text(size: 8.4pt, weight: \"semibold\", fill: rgb(\"#1e293b\"))[{head_esc}] \\ #text(size: 7.5pt, fill: rgb(\"#475569\"))[{body_esc}]"
                        )
                    }
                } else {
                    let reflowed = reflow_crb_text(&effective_raw);
                    let plain = typst_escape(&reflowed).replace('\n', " \\ ");
                    if p.is_reserve {
                        format!("#text(fill: rgb(\"#c81e1e\"))[{plain}]")
                    } else if p.unit.is_none() {
                        format!("#text(fill: rgb(\"#334155\"))[{plain}]")
                    } else {
                        plain
                    }
                };

                if let Some(rem) = &p.remark {
                    if !rem.trim().is_empty() {
                        desc_rendered.push_str(&format!(
                            " \\ #text(size: 7.3pt, style: \"italic\", fill: rgb(\"#64748b\"))[{}]",
                            typst_escape(rem.trim())
                        ));
                    }
                }

                if opts.include_measurements {
                    let mlines: Vec<&MeasurementLine> = input
                        .measurements
                        .iter()
                        .filter(|m| m.position_id == p.id)
                        .collect();
                    if !mlines.is_empty() {
                        let f_txt = mlines
                            .iter()
                            .map(|m| {
                                let plan = m
                                    .plan_number
                                    .as_deref()
                                    .filter(|s| !s.trim().is_empty())
                                    .map(|s| format!(" [{s}]"))
                                    .unwrap_or_default();
                                format!(
                                    "{} {} = {}{}",
                                    m.operator,
                                    m.formula,
                                    format_chf(m.quantity, 3),
                                    plan
                                )
                            })
                            .collect::<Vec<_>>()
                            .join("  ·  ");
                        desc_rendered.push_str(&format!(
                            " \\ #v(1.5pt)#box(fill: rgb(\"#f8fafc\"), stroke: 0.35pt + rgb(\"#cbd5e1\"), radius: 1.5pt, inset: (x: 4pt, y: 1.8pt))[#text(size: 7.1pt, fill: rgb(\"#475569\"))[*{}* {}]]",
                            typst_escape(lbl.measure),
                            typst_escape(&f_txt)
                        ));
                    }
                }

                // Prevent mid-row page splits on headings and normal positions (<= 16 lines)
                let approx_lines = effective_raw.lines().count();
                if approx_lines <= 16 {
                    desc_rendered = format!("#block(breakable: false)[{desc_rendered}]");
                }

                let unit_s = p.unit.as_deref().unwrap_or("");
                let (qty_s, cqty_s, dqty_typst, price_s, amt_s) = if p.unit.is_some() {
                    current_block_has_priced = true;
                    if !is_alt_row {
                        current_block_sum += p.amount;
                    }
                    let qs = if p.quantity != Decimal::ZERO {
                        format_chf(p.quantity, 2)
                    } else {
                        String::new()
                    };
                    let cqs = if p.quantity_contract != Decimal::ZERO {
                        format_chf(p.quantity_contract, 2)
                    } else {
                        String::new()
                    };
                    let diff_q = p.quantity - p.quantity_contract;
                    let dqs_typ = if p.quantity_contract != Decimal::ZERO {
                        let pct = (p.quantity * dec!(100) / p.quantity_contract).round_dp(0);
                        let color = if diff_q > Decimal::ZERO {
                            "#b91c1c"
                        } else if diff_q < Decimal::ZERO {
                            "#15803d"
                        } else {
                            "#64748b"
                        };
                        let sign = if diff_q > Decimal::ZERO { "+" } else { "" };
                        format!(
                            "#text(size: 7pt, fill: rgb(\"{color}\"))[{sign}{} ({pct}%)]",
                            typst_escape(&format_chf(diff_q, 1))
                        )
                    } else {
                        String::new()
                    };
                    let ps = if let Some(pt_lbl) = price_type_text(&p.price_type, lang) {
                        pt_lbl.to_string()
                    } else if p.unit_price != Decimal::ZERO {
                        format_chf(p.unit_price, 2)
                    } else if opts.blank_tender_mode {
                        dots.to_string()
                    } else {
                        "0.00".into()
                    };
                    let ams = if is_price_type_zero(&p.price_type) {
                        price_type_text(&p.price_type, lang)
                            .unwrap_or("0.00")
                            .to_string()
                    } else if p.amount != Decimal::ZERO {
                        format_chf(p.amount, 2)
                    } else if opts.blank_tender_mode {
                        dots.to_string()
                    } else {
                        "0.00".into()
                    };
                    (qs, cqs, dqs_typ, ps, ams)
                } else {
                    (
                        String::new(),
                        String::new(),
                        String::new(),
                        String::new(),
                        String::new(),
                    )
                };

                let pos_cell = if p.is_reserve {
                    format!(
                        "#text(fill: rgb(\"#c81e1e\"), weight: \"semibold\")[{}]",
                        typst_escape(&display_pos)
                    )
                } else if is_hundred {
                    format!(
                        "#v(4pt)#text(weight: \"bold\", fill: rgb(\"#1e3a8a\"))[{}]",
                        typst_escape(&display_pos)
                    )
                } else if is_ten {
                    format!(
                        "#v(2pt)#text(weight: \"semibold\", fill: rgb(\"#334155\"))[{}]",
                        typst_escape(&display_pos)
                    )
                } else {
                    format!("#text(fill: rgb(\"#475569\"))[{}]", typst_escape(&display_pos))
                };

                // Subtle row styling: hairline bottom separator on priced rows, ultra-soft rose tint on Reserve R
                let row_style = if p.unit.is_some() {
                    if p.is_reserve {
                        "fill: rgb(\"#fef2f2\"), stroke: (bottom: 0.35pt + rgb(\"#fecaca\"))"
                    } else if is_alt_row {
                        "fill: rgb(\"#fffbeb\"), stroke: (bottom: 0.35pt + rgb(\"#fde68a\"))"
                    } else {
                        "stroke: (bottom: 0.35pt + rgb(\"#e2e8f0\"))"
                    }
                } else {
                    ""
                };

                let wrap_cell = |content: &str, extra: &str| -> String {
                    let args: Vec<&str> = [row_style, extra]
                        .into_iter()
                        .filter(|s| !s.is_empty())
                        .collect();
                    if args.is_empty() {
                        format!("[{content}]")
                    } else {
                        format!("table.cell({})[{content}]", args.join(", "))
                    }
                };

                let amt_cell_txt = if p.unit.is_some() && !amt_s.is_empty() && !amt_s.starts_with('.') {
                    format!("#text(weight: \"semibold\")[{}]", typst_escape(&amt_s))
                } else {
                    typst_escape(&amt_s)
                };

                if opts.include_diff_columns {
                    out.push_str(&format!(
                        "  {}, {}, {}, {}, {}, {}, {}, {}, {},\n",
                        wrap_cell(&pos_cell, ""),
                        wrap_cell(cd, ""),
                        wrap_cell(&desc_rendered, ""),
                        wrap_cell(&typst_escape(unit_s), ""),
                        wrap_cell(&typst_escape(&cqty_s), ""),
                        wrap_cell(&typst_escape(&qty_s), ""),
                        wrap_cell(&dqty_typst, ""),
                        wrap_cell(&typst_escape(&price_s), ""),
                        wrap_cell(&amt_cell_txt, ""),
                    ));
                } else {
                    out.push_str(&format!(
                        "  {}, {}, {}, {}, {}, {}, {},\n",
                        wrap_cell(&pos_cell, ""),
                        wrap_cell(cd, ""),
                        wrap_cell(&desc_rendered, ""),
                        wrap_cell(&typst_escape(unit_s), ""),
                        wrap_cell(&typst_escape(&qty_s), ""),
                        wrap_cell(&typst_escape(&price_s), ""),
                        wrap_cell(&amt_cell_txt, ""),
                    ));
                }
            }

            if let Some(ref last_blk) = current_block {
                if last_blk != "000" && current_block_has_priced {
                    emit_block_total(
                        &mut out,
                        last_blk,
                        &current_block_title,
                        current_block_sum,
                        opts.blank_tender_mode,
                    );
                }
            }

            let ch_tot = chapter_totals.get(ch_code).copied().unwrap_or(Decimal::ZERO);
            let ch_tot_str = if opts.blank_tender_mode && ch_tot == Decimal::ZERO {
                dots.to_string()
            } else {
                format_chf(ch_tot, 2)
            };
            out.push_str(&format!(
                "  table.hline(stroke: 0.8pt + rgb(\"#0f172a\")),\n  table.cell(colspan: {colspan_tot}, fill: rgb(\"#eff6ff\"), inset: (x: 3.5pt, y: 5pt))[*#text(size: 8.6pt, fill: rgb(\"#0f172a\"))[{} {} — {}]*], table.cell(fill: rgb(\"#eff6ff\"), align: right + horizon, inset: (x: 3pt, y: 5pt))[*#text(size: 8.8pt, fill: rgb(\"#1e3a8a\"))[{}]*],\n  table.hline(stroke: 1.5pt + rgb(\"#0f172a\")),\n)\n",
                typst_escape(lbl.total),
                typst_escape(&chap_label),
                typst_escape(ch_name),
                typst_escape(&ch_tot_str)
            ));
        }
    }

    // ==================== 4. OFFICIAL SIX SWISS QR-BILL PAYMENT SLIP PAGE ====================
    if opts.include_qr_bill {
        if let Some(svg_name) = qr_svg_filename {
            let qr_data = build_qrbill_from_export(adv);
            let due_txt = input
                .document
                .due_date
                .clone()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| format!("{} {}", input.document.payment_days, lbl.days_net));
            let header_sum = QrBillHeaderSummary {
                doc_type_label: dtype_str.into(),
                doc_number: input.document.number.clone(),
                doc_title: input.document.title.clone(),
                doc_date: date_ch,
                due_text: due_txt,
                project_label: format!("{} — {}", input.project.number, input.project.name),
                vat_number: adv
                    .company
                    .map(|c| c.vat_number.clone())
                    .unwrap_or_default(),
                net_without_vat: format_chf(input.document.net_without_vat, 2),
                vat_total: format_chf(input.document.vat_total, 2),
                net_total: format_chf(input.document.net_total, 2),
                end_text: input.document.end_text.clone().unwrap_or_default(),
            };
            out.push_str(&render_qrbill_typst_page_with_summary(
                &qr_data,
                svg_name,
                Some(&header_sum),
            ));
        }
    }

    out
}

pub fn build_qrbill_from_export(adv: &AdvancedExportInput<'_>) -> QrBillData {
    let comp = adv.company.cloned().unwrap_or_default();
    let iban = if !comp.qr_iban.trim().is_empty() {
        comp.qr_iban.clone()
    } else if !comp.iban.trim().is_empty() {
        comp.iban.clone()
    } else {
        "CH4431999123000889012".into()
    };
    let ref_str = adv
        .base
        .document
        .qr_reference
        .clone()
        .unwrap_or_default();
    let ref_type = if is_qr_iban(&iban) { "QRR" } else { "NON" };

    let debtor = adv.client.map(|a| QrBillParty {
        name: a.name.clone(),
        street: a.street.clone().unwrap_or_default(),
        house_number: String::new(),
        post_code: a.post_code.clone().unwrap_or_default(),
        place: a.place.clone().unwrap_or_default(),
        country: a.country.clone(),
    });

    QrBillData {
        iban,
        creditor: QrBillParty {
            name: comp.name,
            street: comp.street,
            house_number: comp.house_number,
            post_code: comp.post_code,
            place: comp.place,
            country: comp.country,
        },
        amount: if adv.base.document.net_total > Decimal::ZERO {
            Some(adv.base.document.net_total)
        } else {
            None
        },
        currency: adv.base.document.currency.clone(),
        debtor,
        reference_type: ref_type.into(),
        reference: ref_str,
        additional_info: format!(
            "{} {} — {} ({})",
            doc_type_label(&adv.base.document.doc_type, &adv.base.document.language),
            adv.base.document.number,
            adv.base.project.name,
            adv.base.project.number
        ),
        language: adv.base.document.language.clone(),
    }
}

/// Locate `typst` across macOS `.app`, Linux `.AppImage`/`.deb`, Windows `.msi`/`.exe`, and dev shells.
pub fn find_typst_binary() -> PathBuf {
    let bin_name = if cfg!(target_os = "windows") {
        "typst.exe"
    } else {
        "typst"
    };
    if let Ok(env_bin) = std::env::var("METRIKA_TYPST_BIN") {
        let p = PathBuf::from(env_bin);
        if p.exists() {
            return p;
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let sidecar = dir.join(bin_name);
            if sidecar.exists() {
                return sidecar;
            }
        }
    }
    for candidate in ["/opt/homebrew/bin/typst", "/usr/local/bin/typst", "/usr/bin/typst"] {
        let p = PathBuf::from(candidate);
        if p.exists() {
            return p;
        }
    }
    PathBuf::from(bin_name)
}

/// Standard PDF export wrapper.
pub fn export_pdf(input: &ExportDocInput<'_>, out_pdf: &Path) -> Result<()> {
    let adv = AdvancedExportInput {
        base: input.clone(),
        company: None,
        client: None,
        architect: None,
        engineer: None,
        options: PdfPrintOptions {
            blank_tender_mode: input.blank_tender_mode,
            include_measurements: input.include_measurements,
            ..PdfPrintOptions::default()
        },
    };
    export_pdf_advanced(&adv, out_pdf)
}

/// Compile an advanced Swiss CPN tender / Situation / Invoice + QR-Bill directly to PDF via `typst`.
pub fn export_pdf_advanced(adv: &AdvancedExportInput<'_>, out_pdf: &Path) -> Result<()> {
    if let Some(parent) = out_pdf.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }

    let tmp_typ = out_pdf.with_extension("typ");
    let mut tmp_svg_path: Option<PathBuf> = None;
    let svg_name = if adv.options.include_qr_bill {
        let qr_data = build_qrbill_from_export(adv);
        let svg_content = render_qrbill_svg(&qr_data)?;
        let fname = format!(
            "{}_qrbill.svg",
            out_pdf.file_stem().and_then(|s| s.to_str()).unwrap_or("metrika")
        );
        let full_svg = out_pdf.with_file_name(&fname);
        std::fs::write(&full_svg, svg_content)?;
        tmp_svg_path = Some(full_svg);
        Some(fname)
    } else {
        None
    };

    let typst_src = render_typst_source_advanced(adv, svg_name.as_deref());
    std::fs::write(&tmp_typ, &typst_src)
        .with_context(|| format!("Failed writing {}", tmp_typ.display()))?;

    let typst_bin = find_typst_binary();
    let mut cmd = Command::new(&typst_bin);
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let status = cmd
        .arg("compile")
        .arg(&tmp_typ)
        .arg(out_pdf)
        .output()
        .with_context(|| {
            format!(
                "Failed executing `{}` (install via `brew install typst`)",
                typst_bin.display()
            )
        })?;

    let _ = std::fs::remove_file(&tmp_typ);
    if let Some(svg_p) = tmp_svg_path {
        let _ = std::fs::remove_file(svg_p);
    }

    if !status.status.success() {
        let stderr = String::from_utf8_lossy(&status.stderr);
        return Err(anyhow!("typst compile failed: {stderr}"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn swiss_chf_formatting() {
        assert_eq!(format_chf(dec!(12345.65), 2), "12'345.65");
        assert_eq!(format_chf(dec!(-9876543.1), 2), "-9'876'543.10");
        assert_eq!(format_chf(dec!(42.5), 3), "42.500");
    }

    #[test]
    fn crb_reflow_rejoins_hyphens_and_preserves_bullets() {
        let raw = ". Testo inventato (riga\ndi prova): parola spez-\nzata qui.\n. Elenco demo\nVoce demo, mon-\ntata.\nMarca, tipo ............";
        let out = reflow_crb_text(raw);
        assert!(out.contains("• Testo inventato (riga di prova): parola spezzata qui."));
        assert!(out.contains("montata."));
        assert!(out.contains("\nMarca, tipo ............"));
    }

    #[test]
    fn typst_source_contains_red_reserve_and_swiss_totals() {
        let proj = Project {
            id: 1, number: "001".into(), contract_number: None, name: "Residenza Test".into(),
            description: None, street: Some("Via Roma 1".into()), house_number: None,
            country: "CH".into(), post_code: Some("6900".into()), place: Some("Lugano".into()),
            client_address_id: None, architect_address_id: None, engineer_address_id: None,
            deadline_offer: None, work_start: None, status: "attivo".into(),
            active: true, created_at: "2026-12-10".into(), updated_at: "2026-12-10".into(),
        };
        let doc = Document {
            id: 1, project_id: 1, number: "001.26".into(), doc_type: "OF".into(),
            title: "Offerta CPN".into(), subject: None, uuid: "u".into(),
            date: "2026-12-10".into(), currency: "CHF".into(), language: "it".into(),
            gross_total: dec!(1000.00), net_without_vat: dec!(1000.00),
            vat_total: dec!(81.00), net_total: dec!(1081.00),
            sia451_id: None, notes: None, parent_document_id: None, status: "bozza".into(),
            payment_days: 30, due_date: None, qr_reference: None, start_text: None, end_text: None,
            situation_number: 0, retention_pct: dec!(0), previous_billed_chf: dec!(0),
            created_at: "2026-12-10".into(), updated_at: "2026-12-10".into(),
        };
        let chs = vec![DocumentChapter {
            id: 1, document_id: 1, code: "113".into(), edition_year: 2019, version_year: 2026,
            name: "Impianto di cantiere".into(), language: "it".into(), user_defined: false, sort_order: 1,
        }];
        let pos = vec![DocumentPosition {
            id: 1, document_id: 1, chapter_id: Some(1), chapter_code: "113".into(),
            pos_number: "111.002".into(), line_type: "reserve_r".into(), is_reserve: true,
            is_alternative: false, variant_group: None,
            description: "- Posizione personalizzata = test // nota".into(),
            unit: Some("up".into()), quantity: dec!(1), quantity_measured: dec!(1),
            unit_price: dec!(1000), amount: dec!(1000), vat_code: "1".into(),
            bkp_code: Some("211".into()), eccc_code: None, ecodevis_code: None,
            price_type: "A".into(), quantity_type: "A".into(),
            quantity_contract: dec!(1), quantity_previous: dec!(0), remark: None, sort_order: 1,
        }];
        let src = render_typst_source(&ExportDocInput {
            project: &proj, document: &doc, chapters: &chs, positions: &pos,
            measurements: &[], conditions: &[], blank_tender_mode: false, include_measurements: true,
        });
        assert!(src.contains("#c81e1e"));
        assert!(src.contains("1'081.00"));
        assert!(src.contains("\\- Posizione"));
    }
}
