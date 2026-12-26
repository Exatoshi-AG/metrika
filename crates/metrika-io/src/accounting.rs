//! Swiss Construction Accounting Exports:
//! - **Banana Contabilità+** (`.tsv` UTF-8 BOM tab-separated Swiss journal, ready for 1-click import)
//! - **Abacus** (`.xml` official `AbaConnect` / `FibuImport` Swiss KMU Kontenplan journal with QRR & VAT)
//! - **Bexio** (`.json` Bexio API v2 `/2.0/kb_invoice` compatible structured invoice payload)

use anyhow::Result;
use chrono::{Duration, NaiveDate};
use metrika_core::*;
use rust_decimal::Decimal;
use rust_decimal_macros::dec;
use serde::{Deserialize, Serialize};
use std::path::Path;

use crate::pdf::ExportDocInput;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AccountingTarget {
    Banana,
    Abacus,
    Bexio,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AccountingExportConfig {
    /// Swiss KMU Debtor account (default `1100` — Debitori / Forderungen LL)
    pub debtor_account: String,
    /// Swiss KMU Construction Revenue account (default `3200` — Ricavi lavori edili / Bauleistungen)
    pub revenue_account: String,
    /// Guarantee Retention account (default `1109` — Trattenute di garanzia / Garantierückbehalt)
    pub retention_account: String,
    /// Customer Advances account (default `2030` — Acconti da clienti / Anzahlungen Kunden)
    pub advance_account: String,
    /// Swiss VAT Code (default auto-mapped: `V81` / `U81` for 8.1%, `V38` for 3.8%, `V26` for 2.6%)
    pub vat_code_override: Option<String>,
}

impl Default for AccountingExportConfig {
    fn default() -> Self {
        Self {
            debtor_account: "1100".into(),
            revenue_account: "3200".into(),
            retention_account: "1109".into(),
            advance_account: "2030".into(),
            vat_code_override: None,
        }
    }
}

fn doc_date_naive(iso: &str) -> NaiveDate {
    let part = iso.split('T').next().unwrap_or(iso);
    NaiveDate::parse_from_str(part, "%Y-%m-%d")
        .unwrap_or_else(|_| chrono::Utc::now().date_naive())
}

fn doc_vat_pct(conditions: &[ConditionLine]) -> Decimal {
    conditions
        .iter()
        .find(|c| c.category == "vat")
        .map(|c| c.percentage)
        .unwrap_or(dec!(8.1))
}

fn swiss_vat_code(vat_pct: Decimal, is_abacus: bool, override_code: Option<&str>) -> String {
    if let Some(ov) = override_code.filter(|s| !s.trim().is_empty()) {
        return ov.trim().to_string();
    }
    let prefix = if is_abacus { "U" } else { "V" };
    if vat_pct == dec!(8.1) {
        format!("{prefix}81")
    } else if vat_pct == dec!(3.8) {
        format!("{prefix}38")
    } else if vat_pct == dec!(2.6) {
        format!("{prefix}26")
    } else if vat_pct == Decimal::ZERO {
        format!("{prefix}0")
    } else {
        format!("{prefix}{}", vat_pct.round_dp(1).to_string().replace('.', ""))
    }
}

fn xml_esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

fn tsv_clean(s: &str) -> String {
    s.replace(['\t', '\r', '\n'], " ").trim().to_string()
}

/// Export a Metrika document to **Banana Contabilità+** UTF-8 TSV journal (`.tsv`).
/// Follows official Banana+ Swiss double-entry column headers (`Date`, `Doc`, `Description`,
/// `AccountDebit`, `AccountCredit`, `Amount`, `VatCode`, `Cc1`, `Notes`).
pub fn render_banana_tsv(
    input: &ExportDocInput<'_>,
    client: Option<&Address>,
    cfg: &AccountingExportConfig,
) -> String {
    let date = doc_date_naive(&input.document.date);
    let date_s = date.format("%Y-%m-%d").to_string();
    let doc_ref = format!("{}-{}", input.document.doc_type, input.document.number);
    let vat_pct = doc_vat_pct(input.conditions);
    let vat_code = swiss_vat_code(vat_pct, false, cfg.vat_code_override.as_deref());
    let client_name = client.map(|c| c.name.as_str()).unwrap_or("");
    let cc1 = format!("P-{}", input.project.number);

    // UTF-8 BOM for seamless Banana+ / Excel import on macOS & Windows
    let mut out = String::from("\u{FEFF}Date\tDoc\tDescription\tAccountDebit\tAccountCredit\tAmount\tVatCode\tCc1\tNotes\n");

    let main_desc = if client_name.is_empty() {
        format!("{} {} — {}", input.document.doc_type, input.document.number, input.document.title)
    } else {
        format!("{} {} · {} — {}", input.document.doc_type, input.document.number, client_name, input.document.title)
    };

    // Main net receivable booking (gross inclusive of VAT on Swiss VAT-inclusive revenue posting,
    // which Banana+ automatically splits into revenue + 2200 IVA dovuta via VatCode V81)
    let notes = input
        .document
        .qr_reference
        .as_deref()
        .filter(|r| !r.is_empty())
        .map(|r| format!("QRR:{r}"))
        .unwrap_or_else(|| format!("Progetto {}", input.project.name));

    out.push_str(&format!(
        "{}\t{}\t{}\t{}\t{}\t{:.2}\t{}\t{}\t{}\n",
        date_s,
        tsv_clean(&doc_ref),
        tsv_clean(&main_desc),
        tsv_clean(&cfg.debtor_account),
        tsv_clean(&cfg.revenue_account),
        input.document.net_total,
        tsv_clean(&vat_code),
        tsv_clean(&cc1),
        tsv_clean(&notes),
    ));

    // Optional separate retention (Garantierückbehalt) memo posting if present in conditions
    if let Some(ret) = input.conditions.iter().find(|c| c.category == "retention" && c.computed_amount != Decimal::ZERO) {
        let ret_abs = ret.computed_amount.abs();
        out.push_str(&format!(
            "{}\t{}\t{}\t{}\t{}\t{:.2}\t\t{}\tSIA 118 Art. 150 ({}%)\n",
            date_s,
            tsv_clean(&doc_ref),
            tsv_clean(&format!("Trattenuta garanzia {}% — {}", ret.percentage.round_dp(2).normalize(), input.project.name)),
            tsv_clean(&cfg.retention_account),
            tsv_clean(&cfg.debtor_account),
            ret_abs,
            tsv_clean(&cc1),
            ret.percentage.round_dp(2).normalize(),
        ));
    }

    // Optional advance deduction (acconti precedenti) breakdown note row when non-zero
    if input.document.previous_billed_chf > Decimal::ZERO {
        out.push_str(&format!(
            "{}\t{}\t{}\t{}\t{}\t{:.2}\t\t{}\tDeduzione situazioni/acconti prec.\n",
            date_s,
            tsv_clean(&doc_ref),
            tsv_clean(&format!("Storno acconti / situazioni prec. — {}", input.project.name)),
            tsv_clean(&cfg.advance_account),
            tsv_clean(&cfg.revenue_account),
            input.document.previous_billed_chf,
            tsv_clean(&cc1),
        ));
    }

    out
}

/// Export a Metrika document to **Abacus** `AbaConnect` Debtor / Fibu XML (`.xml`).
pub fn render_abacus_xml(
    input: &ExportDocInput<'_>,
    company: Option<&CompanyProfile>,
    client: Option<&Address>,
    cfg: &AccountingExportConfig,
) -> String {
    let date = doc_date_naive(&input.document.date);
    let pay_days = if input.document.payment_days > 0 {
        input.document.payment_days as i64
    } else {
        30
    };
    let due = date + Duration::days(pay_days);
    let vat_pct = doc_vat_pct(input.conditions);
    let vat_code = swiss_vat_code(vat_pct, true, cfg.vat_code_override.as_deref());
    let doc_ref = format!("{}-{}", input.document.doc_type, input.document.number);
    let qrr = input.document.qr_reference.as_deref().unwrap_or("");
    let creditor_name = company.map(|c| c.name.as_str()).unwrap_or("Exatoshi AG");
    let debtor_name = client.map(|c| c.name.as_str()).unwrap_or("Committente");
    let debtor_place = client.and_then(|c| c.place.as_deref()).unwrap_or("");

    format!(
        r##"<?xml version="1.0" encoding="UTF-8"?>
<AbaConnectContainer>
  <TaskCount>1</TaskCount>
  <Task>
    <Parameter>
      <Application>DEBI</Application>
      <Id>Belege</Id>
      <MapId>AbaDefault</MapId>
      <Version>2024.00</Version>
    </Parameter>
    <Transaction>
      <Document mode="SAVE">
        <DocumentCode>{doc_type}</DocumentCode>
        <DocumentNumber>{doc_ref}</DocumentNumber>
        <DocumentDate>{doc_date}</DocumentDate>
        <DueDate>{due_date}</DueDate>
        <Currency>{currency}</Currency>
        <Amount>{net_total:.2}</Amount>
        <TaxAmount>{vat_total:.2}</TaxAmount>
        <NetAmount>{net_excl:.2}</NetAmount>
        <Account>{debtor_acct}</Account>
        <CounterAccount>{rev_acct}</CounterAccount>
        <TaxCode>{vat_code}</TaxCode>
        <TaxRate>{vat_pct}</TaxRate>
        <QRReference>{qrr}</QRReference>
        <ProjectNumber>{proj_num}</ProjectNumber>
        <ProjectName>{proj_name}</ProjectName>
        <Creditor>{creditor}</Creditor>
        <DebtorName>{debtor}</DebtorName>
        <DebtorPlace>{debtor_place}</DebtorPlace>
        <Text>{title}</Text>
        <LineItem>
          <LineNumber>1</LineNumber>
          <Account>{rev_acct}</Account>
          <Amount>{net_excl:.2}</Amount>
          <TaxCode>{vat_code}</TaxCode>
          <TaxAmount>{vat_total:.2}</TaxAmount>
          <CostCentre1>{proj_num}</CostCentre1>
          <Text>{title}</Text>
        </LineItem>
      </Document>
    </Transaction>
  </Task>
</AbaConnectContainer>
"##,
        doc_type = xml_esc(&input.document.doc_type),
        doc_ref = xml_esc(&doc_ref),
        doc_date = date.format("%Y-%m-%d"),
        due_date = due.format("%Y-%m-%d"),
        currency = xml_esc(&input.document.currency),
        net_total = input.document.net_total,
        vat_total = input.document.vat_total,
        net_excl = input.document.net_without_vat,
        debtor_acct = xml_esc(&cfg.debtor_account),
        rev_acct = xml_esc(&cfg.revenue_account),
        vat_code = xml_esc(&vat_code),
        vat_pct = vat_pct.round_dp(2).normalize(),
        qrr = xml_esc(qrr),
        proj_num = xml_esc(&input.project.number),
        proj_name = xml_esc(&input.project.name),
        creditor = xml_esc(creditor_name),
        debtor = xml_esc(debtor_name),
        debtor_place = xml_esc(debtor_place),
        title = xml_esc(&input.document.title),
    )
}

#[derive(Debug, Serialize)]
struct BexioPosition {
    #[serde(rename = "type")]
    pos_type: &'static str,
    amount: String,
    unit_name: String,
    account_id_hint: String,
    tax_rate_pct: String,
    text: String,
    unit_price: String,
    line_total: String,
}

#[derive(Debug, Serialize)]
struct BexioInvoicePayload {
    schema: &'static str,
    title: String,
    document_nr: String,
    document_type: String,
    is_valid_from: String,
    is_valid_to: String,
    currency: String,
    mwst_type: u8, // 0 = excluding VAT (Swiss standard)
    mwst_is_net: bool,
    qr_iban: String,
    qr_reference: String,
    project_number: String,
    project_name: String,
    creditor_name: String,
    debtor_name: String,
    totals: BexioTotals,
    positions: Vec<BexioPosition>,
}

#[derive(Debug, Serialize)]
struct BexioTotals {
    gross_chf: String,
    net_without_vat_chf: String,
    vat_chf: String,
    net_total_chf: String,
}

/// Export a Metrika document to **Bexio** API v2 compatible JSON invoice payload (`.json`).
pub fn render_bexio_json(
    input: &ExportDocInput<'_>,
    company: Option<&CompanyProfile>,
    client: Option<&Address>,
    cfg: &AccountingExportConfig,
) -> Result<String> {
    let date = doc_date_naive(&input.document.date);
    let pay_days = if input.document.payment_days > 0 {
        input.document.payment_days as i64
    } else {
        30
    };
    let due = date + Duration::days(pay_days);
    let vat_pct = doc_vat_pct(input.conditions).round_dp(2).normalize().to_string();

    let positions: Vec<BexioPosition> = input
        .positions
        .iter()
        .filter(|p| {
            p.unit.is_some()
                && !p.is_alternative
                && !is_qty_type_excluded(&p.quantity_type)
                && p.quantity != Decimal::ZERO
        })
        .map(|p| BexioPosition {
            pos_type: "KbPositionCustom",
            amount: p.quantity.round_dp(3).normalize().to_string(),
            unit_name: p.unit.clone().unwrap_or_else(|| "up".into()),
            account_id_hint: cfg.revenue_account.clone(),
            tax_rate_pct: vat_pct.clone(),
            text: format!("{}.{} — {}", p.chapter_code, p.pos_number, p.description.lines().next().unwrap_or("")),
            unit_price: format!("{:.2}", p.unit_price),
            line_total: format!("{:.2}", p.amount),
        })
        .collect();

    let payload = BexioInvoicePayload {
        schema: "bexio-kb_invoice-v2-metrika",
        title: input.document.title.clone(),
        document_nr: format!("{}-{}", input.document.doc_type, input.document.number),
        document_type: input.document.doc_type.clone(),
        is_valid_from: date.format("%Y-%m-%d").to_string(),
        is_valid_to: due.format("%Y-%m-%d").to_string(),
        currency: input.document.currency.clone(),
        mwst_type: 0,
        mwst_is_net: true,
        qr_iban: company
            .map(|c| if !c.qr_iban.is_empty() { c.qr_iban.clone() } else { c.iban.clone() })
            .unwrap_or_default(),
        qr_reference: input.document.qr_reference.clone().unwrap_or_default(),
        project_number: input.project.number.clone(),
        project_name: input.project.name.clone(),
        creditor_name: company.map(|c| c.name.clone()).unwrap_or_default(),
        debtor_name: client.map(|c| c.name.clone()).unwrap_or_default(),
        totals: BexioTotals {
            gross_chf: format!("{:.2}", input.document.gross_total),
            net_without_vat_chf: format!("{:.2}", input.document.net_without_vat),
            vat_chf: format!("{:.2}", input.document.vat_total),
            net_total_chf: format!("{:.2}", input.document.net_total),
        },
        positions,
    };

    Ok(serde_json::to_string_pretty(&payload)?)
}

/// Write accounting export to disk for the chosen Swiss accounting suite.
pub fn export_accounting(
    target: AccountingTarget,
    input: &ExportDocInput<'_>,
    company: Option<&CompanyProfile>,
    client: Option<&Address>,
    cfg: &AccountingExportConfig,
    out_path: &Path,
) -> Result<()> {
    if let Some(parent) = out_path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }
    let content = match target {
        AccountingTarget::Banana => render_banana_tsv(input, client, cfg),
        AccountingTarget::Abacus => render_abacus_xml(input, company, client, cfg),
        AccountingTarget::Bexio => render_bexio_json(input, company, client, cfg)?,
    };
    std::fs::write(out_path, content)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_doc() -> (Project, Document, Vec<DocumentPosition>, Vec<ConditionLine>) {
        let proj = Project {
            id: 1, number: "001".into(), contract_number: None, name: "DEMO".into(),
            description: None, street: None, house_number: None, country: "CH".into(),
            post_code: Some("0000".into()), place: Some("Esempio".into()),
            client_address_id: None, architect_address_id: None, engineer_address_id: None,
            deadline_offer: None, work_start: None, status: "attivo".into(),
            active: true, created_at: "2026-12-10".into(), updated_at: "2026-12-10".into(),
        };
        let doc = Document {
            id: 1, project_id: 1, number: "SI-01".into(), doc_type: "SI".into(),
            title: "Situazione 1".into(), subject: None, uuid: "u".into(),
            date: "2026-12-10".into(), currency: "CHF".into(), language: "it".into(),
            gross_total: dec!(10000.00), net_without_vat: dec!(9000.00),
            vat_total: dec!(729.00), net_total: dec!(9729.00),
            sia451_id: None, notes: None, parent_document_id: None, status: "fatturato".into(),
            payment_days: 30, due_date: None,
            qr_reference: Some("210000000003139471430009017".into()),
            start_text: None, end_text: None, situation_number: 1,
            retention_pct: dec!(10), previous_billed_chf: dec!(0),
            created_at: "2026-12-10".into(), updated_at: "2026-12-10".into(),
        };
        let pos = vec![DocumentPosition {
            id: 1, document_id: 1, chapter_id: None, chapter_code: "241".into(),
            pos_number: "511.113".into(), line_type: "cpn".into(), is_reserve: false,
            is_alternative: false, variant_group: None,
            description: "Acciaio B500B".into(), unit: Some("kg".into()),
            quantity: dec!(2000), quantity_measured: dec!(2000),
            unit_price: dec!(5.00), amount: dec!(10000.00), vat_code: "1".into(),
            bkp_code: Some("211".into()), eccc_code: None, ecodevis_code: None,
            price_type: "A".into(), quantity_type: "A".into(),
            quantity_contract: dec!(2000), quantity_previous: dec!(0),
            remark: None, sort_order: 1,
        }];
        let conds = vec![
            ConditionLine {
                id: 1, document_id: 1, level: 4, reference_level: 3, category: "retention".into(),
                name: "Trattenuta di garanzia".into(), operand: "-".into(), is_percentage: true,
                percentage: dec!(10), fixed_amount: dec!(0), computed_amount: dec!(-1000),
                subtotal_after: dec!(9000), vat_code: None, include_in_total: true,
            },
            ConditionLine {
                id: 2, document_id: 1, level: 7, reference_level: 6, category: "vat".into(),
                name: "IVA".into(), operand: "+".into(), is_percentage: true,
                percentage: dec!(8.1), fixed_amount: dec!(0), computed_amount: dec!(729),
                subtotal_after: dec!(9729), vat_code: Some("1".into()), include_in_total: true,
            },
        ];
        (proj, doc, pos, conds)
    }

    #[test]
    fn accounting_exports_banana_abacus_bexio_valid() {
        let (proj, doc, pos, conds) = sample_doc();
        let inp = ExportDocInput {
            project: &proj, document: &doc, chapters: &[], positions: &pos,
            measurements: &[], conditions: &conds, blank_tender_mode: false, include_measurements: false,
        };
        let cfg = AccountingExportConfig::default();

        let banana = render_banana_tsv(&inp, None, &cfg);
        assert!(banana.contains("AccountDebit\tAccountCredit"));
        assert!(banana.contains("\t1100\t3200\t9729.00\tV81\t"));
        assert!(banana.contains("\t1109\t1100\t1000.00\t"));

        let abacus = render_abacus_xml(&inp, None, None, &cfg);
        assert!(abacus.contains("<AbaConnectContainer>"));
        assert!(abacus.contains("<Amount>9729.00</Amount>"));
        assert!(abacus.contains("<TaxCode>U81</TaxCode>"));
        assert!(abacus.contains("<QRReference>210000000003139471430009017</QRReference>"));

        let bexio = render_bexio_json(&inp, None, None, &cfg).unwrap();
        let v: serde_json::Value = serde_json::from_str(&bexio).unwrap();
        assert_eq!(v["totals"]["net_total_chf"], "9729.00");
        assert_eq!(v["positions"].as_array().unwrap().len(), 1);
    }
}
