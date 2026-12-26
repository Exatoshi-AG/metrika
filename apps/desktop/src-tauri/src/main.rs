#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod setup_ops;
mod store_ops;

use metrika_core::*;
use metrika_db::*;
use metrika_io::*;
use rust_decimal::Decimal;
use rust_decimal_macros::dec;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::process::Command;
use std::str::FromStr;

fn user_home_dir() -> PathBuf {
    std::env::var("HOME")
        .or_else(|_| std::env::var("USERPROFILE"))
        .map(PathBuf::from)
        .unwrap_or_else(|_| std::env::temp_dir())
}

fn open_file_os(path: &std::path::Path, reveal: bool) {
    #[cfg(target_os = "macos")]
    {
        let mut cmd = Command::new("open");
        if reveal {
            cmd.arg("-R");
        }
        let _ = cmd.arg(path).spawn();
    }
    #[cfg(target_os = "windows")]
    {
        if reveal {
            let _ = Command::new("explorer")
                .arg(format!("/select,{}", path.display()))
                .spawn();
        } else {
            let _ = Command::new("explorer").arg(path).spawn();
        }
    }
    #[cfg(all(not(target_os = "macos"), not(target_os = "windows")))]
    {
        let target = if reveal {
            path.parent().unwrap_or(path)
        } else {
            path
        };
        let _ = Command::new("xdg-open").arg(target).spawn();
    }
}

fn open_db() -> Result<(MetrikaDb, PathBuf), String> {
    let p = default_db_path().map_err(|e| e.to_string())?;
    let db = MetrikaDb::open(&p).map_err(|e| e.to_string())?;
    Ok((db, p))
}

fn parse_dec(s: &str, default: Decimal) -> Decimal {
    let norm = s.trim().replace('\'', "").replace(',', ".");
    Decimal::from_str(&norm).unwrap_or(default)
}

fn opt_parse_dec(s: Option<String>) -> Option<Decimal> {
    s.and_then(|v| {
        let t = v.trim();
        if t.is_empty() {
            None
        } else {
            let norm = t.replace('\'', "").replace(',', ".");
            Decimal::from_str(&norm).ok()
        }
    })
}

#[tauri::command]
fn get_status() -> Result<DbStats, String> {
    let (db, p) = open_db()?;
    db.stats(&p.display().to_string()).map_err(|e| e.to_string())
}

#[tauri::command]
fn seed_demo_data(language: Option<String>) -> Result<DbStats, String> {
    let (db, p) = open_db()?;
    db.seed_demo(language.as_deref().unwrap_or("it")).map_err(|e| e.to_string())?;
    db.stats(&p.display().to_string()).map_err(|e| e.to_string())
}

// ==================== COMPANY PROFILE (MITTENTE / QR-IBAN) ====================

#[tauri::command]
fn get_company_profile() -> Result<CompanyProfile, String> {
    let (db, _) = open_db()?;
    db.get_company_profile().map_err(|e| e.to_string())
}

#[tauri::command]
fn save_company_profile(profile: CompanyProfile) -> Result<CompanyProfile, String> {
    let (db, _) = open_db()?;
    db.save_company_profile("user", &profile).map_err(|e| e.to_string())
}

// ==================== PROJECTS ====================

#[tauri::command]
fn list_projects() -> Result<Vec<Project>, String> {
    let (db, _) = open_db()?;
    db.list_projects().map_err(|e| e.to_string())
}

#[tauri::command]
fn create_project(
    number: String,
    name: String,
    description: Option<String>,
    street: Option<String>,
    post_code: Option<String>,
    place: Option<String>,
) -> Result<Project, String> {
    let (db, _) = open_db()?;
    db.create_project(
        "user",
        number.trim(),
        name.trim(),
        description.as_deref().filter(|s| !s.trim().is_empty()),
        street.as_deref().filter(|s| !s.trim().is_empty()),
        post_code.as_deref().filter(|s| !s.trim().is_empty()),
        place.as_deref().filter(|s| !s.trim().is_empty()),
    )
    .map_err(|e| e.to_string())
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
fn update_project_details(
    project_id: i64,
    name: Option<String>,
    description: Option<String>,
    street: Option<String>,
    post_code: Option<String>,
    place: Option<String>,
    client_address_id: Option<i64>,
    architect_address_id: Option<i64>,
    engineer_address_id: Option<i64>,
    deadline_offer: Option<String>,
    work_start: Option<String>,
    status: Option<String>,
) -> Result<Project, String> {
    let (db, _) = open_db()?;
    db.update_project_details(
        "user",
        project_id,
        name.as_deref(),
        description.as_deref(),
        street.as_deref(),
        post_code.as_deref(),
        place.as_deref(),
        client_address_id,
        architect_address_id,
        engineer_address_id,
        deadline_offer.as_deref(),
        work_start.as_deref(),
        status.as_deref(),
    )
    .map_err(|e| e.to_string())
}

// ==================== DOCUMENTS & POSITIONS ====================

#[tauri::command]
fn list_documents(project_id: Option<i64>) -> Result<Vec<Document>, String> {
    let (db, _) = open_db()?;
    db.list_documents(project_id).map_err(|e| e.to_string())
}

#[tauri::command]
fn create_document(
    project_id: i64,
    number: String,
    doc_type: String,
    title: String,
    subject: Option<String>,
    language: String,
    vat_pct: Option<String>,
) -> Result<Document, String> {
    let (db, _) = open_db()?;
    let vat = opt_parse_dec(vat_pct).unwrap_or(dec!(8.1));
    db.create_document(
        "user",
        project_id,
        number.trim(),
        doc_type.trim(),
        title.trim(),
        subject.as_deref().filter(|s| !s.trim().is_empty()),
        language.trim(),
        vat,
    )
    .map_err(|e| e.to_string())
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
fn update_document_header(
    document_id: i64,
    title: Option<String>,
    number: Option<String>,
    subject: Option<String>,
    status: Option<String>,
    payment_days: Option<i32>,
    due_date: Option<String>,
    start_text: Option<String>,
    end_text: Option<String>,
    notes: Option<String>,
) -> Result<Document, String> {
    let (db, _) = open_db()?;
    db.update_document_header(
        "user",
        document_id,
        title.as_deref(),
        number.as_deref(),
        subject.as_deref(),
        status.as_deref(),
        payment_days,
        due_date.as_deref(),
        start_text.as_deref(),
        end_text.as_deref(),
        notes.as_deref(),
    )
    .map_err(|e| e.to_string())
}

#[tauri::command]
fn rename_document(
    document_id: i64,
    title: Option<String>,
    number: Option<String>,
) -> Result<Document, String> {
    let (db, _) = open_db()?;
    db.rename_document("user", document_id, title.as_deref(), number.as_deref())
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn delete_document(document_id: i64) -> Result<DeleteDocumentResult, String> {
    let (db, _) = open_db()?;
    db.delete_document("user", document_id)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn delete_document_chapter(
    document_id: i64,
    chapter_code: String,
) -> Result<DeleteChapterResult, String> {
    let (db, _) = open_db()?;
    db.delete_document_chapter("user", document_id, chapter_code.trim())
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn get_document(document_id: i64) -> Result<FullDocument, String> {
    let (db, _) = open_db()?;
    db.get_full_document(document_id).map_err(|e| e.to_string())
}

#[tauri::command]
fn convert_document(
    source_document_id: i64,
    target_doc_type: String,
    new_number: String,
    new_title: Option<String>,
    retention_pct: Option<String>,
) -> Result<Document, String> {
    let (db, _) = open_db()?;
    db.convert_document(
        "user",
        source_document_id,
        target_doc_type.trim(),
        new_number.trim(),
        new_title.as_deref(),
        opt_parse_dec(retention_pct),
    )
    .map_err(|e| e.to_string())
}

#[tauri::command]
fn get_situation_progress(document_id: i64) -> Result<SituationSummary, String> {
    let (db, _) = open_db()?;
    db.get_situation_progress(document_id).map_err(|e| e.to_string())
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
fn add_position(
    document_id: i64,
    chapter_code: String,
    pos_number: String,
    line_type: String,
    is_reserve: bool,
    description: String,
    unit: Option<String>,
    quantity: Option<String>,
    unit_price: Option<String>,
    bkp_code: Option<String>,
) -> Result<DocumentPosition, String> {
    let (db, _) = open_db()?;
    let q = opt_parse_dec(quantity).unwrap_or(Decimal::ZERO);
    let p = opt_parse_dec(unit_price).unwrap_or(Decimal::ZERO);
    db.add_position(
        "user",
        document_id,
        chapter_code.trim(),
        pos_number.trim(),
        line_type.trim(),
        is_reserve,
        &description,
        unit.as_deref().filter(|s| !s.trim().is_empty()),
        q,
        p,
        bkp_code.as_deref().filter(|s| !s.trim().is_empty()),
    )
    .map_err(|e| e.to_string())
}

#[tauri::command]
fn add_cpn_with_ancestors(
    document_id: i64,
    cpn_position_id: i64,
    as_reserve: bool,
    quantity: Option<String>,
    unit_price: Option<String>,
    custom_text: Option<String>,
) -> Result<AncestorInsertResult, String> {
    let (db, _) = open_db()?;
    db.add_cpn_position_with_ancestors(
        "user",
        document_id,
        cpn_position_id,
        as_reserve,
        opt_parse_dec(quantity).unwrap_or(Decimal::ZERO),
        opt_parse_dec(unit_price).unwrap_or(Decimal::ZERO),
        custom_text.as_deref().filter(|s| !s.trim().is_empty()),
    )
    .map_err(|e| e.to_string())
}

#[tauri::command]
fn update_position(
    position_id: i64,
    quantity: Option<String>,
    unit_price: Option<String>,
    description: Option<String>,
    is_reserve: Option<bool>,
    bkp_code: Option<String>,
) -> Result<DocumentPosition, String> {
    let (db, _) = open_db()?;
    db.update_position(
        "user",
        position_id,
        opt_parse_dec(quantity),
        opt_parse_dec(unit_price),
        description.as_deref(),
        is_reserve,
        bkp_code.as_deref(),
    )
    .map_err(|e| e.to_string())
}

#[tauri::command]
fn update_position_metadata(
    position_id: i64,
    price_type: Option<String>,
    quantity_type: Option<String>,
    remark: Option<String>,
) -> Result<DocumentPosition, String> {
    let (db, _) = open_db()?;
    db.update_position_metadata(
        "user",
        position_id,
        price_type.as_deref(),
        quantity_type.as_deref(),
        remark.as_deref(),
    )
    .map_err(|e| e.to_string())
}

#[tauri::command]
fn set_position_alternative(position_id: i64, is_alternative: bool) -> Result<DocumentPosition, String> {
    let (db, _) = open_db()?;
    db.set_position_alternative("user", position_id, is_alternative)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn delete_position(position_id: i64) -> Result<DocumentTotals, String> {
    let (db, _) = open_db()?;
    db.delete_position("user", position_id).map_err(|e| e.to_string())
}

#[tauri::command]
fn global_modify_document(
    document_id: i64,
    chapter_filter: Option<String>,
    price_delta_pct: Option<String>,
    apply_swiss_rounding: bool,
    set_bkp: Option<String>,
    set_price_type: Option<String>,
) -> Result<GlobalModifyResult, String> {
    let (db, _) = open_db()?;
    db.global_modify_document(
        "user",
        document_id,
        chapter_filter.as_deref(),
        opt_parse_dec(price_delta_pct),
        apply_swiss_rounding,
        set_bkp.as_deref(),
        set_price_type.as_deref(),
    )
    .map_err(|e| e.to_string())
}

#[tauri::command]
fn copy_positions_between_docs(
    src_document_id: i64,
    dst_document_id: i64,
    chapter_filter: Option<String>,
) -> Result<usize, String> {
    let (db, _) = open_db()?;
    db.copy_positions_between_documents("user", src_document_id, dst_document_id, chapter_filter.as_deref())
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn renumber_chapter(document_id: i64, chapter_code: String, start_num: i32, step: i32) -> Result<usize, String> {
    let (db, _) = open_db()?;
    db.renumber_free_positions("user", document_id, &chapter_code, start_num, step)
        .map_err(|e| e.to_string())
}

// ==================== MEASUREMENTS (AUSMASS) ====================

#[tauri::command]
fn add_measurement(
    position_id: i64,
    formula: String,
    operator: Option<String>,
    factor_pct: Option<String>,
    remark: Option<String>,
    plan_number: Option<String>,
) -> Result<MeasurementLine, String> {
    let (db, _) = open_db()?;
    let op = operator.unwrap_or_else(|| "+".into());
    let fac = opt_parse_dec(factor_pct).unwrap_or(dec!(100));
    db.add_measurement(
        "user",
        position_id,
        formula.trim(),
        op.trim(),
        fac,
        remark.as_deref().filter(|s| !s.trim().is_empty()),
        plan_number.as_deref().filter(|s| !s.trim().is_empty()),
    )
    .map_err(|e| e.to_string())
}

#[tauri::command]
fn delete_measurement(measurement_id: i64) -> Result<(), String> {
    let (db, _) = open_db()?;
    db.delete_measurement("user", measurement_id)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn eval_formula_cmd(expression: String) -> Result<String, String> {
    let v = eval_formula(&expression).map_err(|e| e.to_string())?;
    Ok(v.round_dp(3).to_string())
}

// ==================== CONDITIONS ====================

#[tauri::command]
fn set_conditions(
    document_id: i64,
    discount_pct: Option<String>,
    cash_discount_pct: Option<String>,
    retention_pct: Option<String>,
    advance_deduction_chf: Option<String>,
    vat_pct: Option<String>,
) -> Result<DocumentTotals, String> {
    let (db, _) = open_db()?;
    db.set_document_conditions_ext(
        "user",
        document_id,
        opt_parse_dec(discount_pct),
        opt_parse_dec(cash_discount_pct),
        opt_parse_dec(retention_pct),
        opt_parse_dec(advance_deduction_chf),
        opt_parse_dec(vat_pct),
    )
    .map_err(|e| e.to_string())
}

// ==================== CPN / CRB CATALOG & BKP ====================

#[tauri::command]
fn list_cpn_chapters(
    lang: Option<String>,
    version_year: Option<i32>,
    installed_only: Option<bool>,
    query: Option<String>,
) -> Result<Vec<CpnChapterSummary>, String> {
    let (db, _) = open_db()?;
    db.list_cpn_chapters(
        lang.as_deref(),
        version_year,
        installed_only.unwrap_or(true),
        query.as_deref(),
    )
    .map_err(|e| e.to_string())
}

#[tauri::command]
fn search_cpn(
    query: String,
    chapter_code: Option<String>,
    lang: Option<String>,
    limit: Option<i64>,
) -> Result<Vec<CpnPositionHit>, String> {
    let (db, _) = open_db()?;
    db.search_cpn(
        &query,
        chapter_code.as_deref(),
        lang.as_deref(),
        limit.unwrap_or(30),
    )
    .map_err(|e| e.to_string())
}

#[tauri::command]
fn get_cpn_tree(
    chapter_code: String,
    prefix: Option<String>,
    lang: Option<String>,
    version_year: Option<i32>,
    limit: Option<i64>,
) -> Result<Vec<CpnPositionHit>, String> {
    let (db, _) = open_db()?;
    db.get_cpn_chapter_positions(
        &chapter_code,
        prefix.as_deref(),
        lang.as_deref().unwrap_or("it"),
        version_year.unwrap_or(2026),
        limit.unwrap_or(200),
    )
    .map_err(|e| e.to_string())
}

#[tauri::command]
fn search_bkp(query: String, lang: Option<String>, limit: Option<i64>) -> Result<Vec<BkpEntry>, String> {
    let (db, _) = open_db()?;
    db.search_bkp(&query, lang.as_deref(), limit.unwrap_or(30))
        .map_err(|e| e.to_string())
}

// ==================== KALKULATION ====================

#[tauri::command]
fn get_price_analysis(position_id: i64) -> Result<Option<SavedPriceAnalysis>, String> {
    let (db, _) = open_db()?;
    db.get_price_analysis(position_id).map_err(|e| e.to_string())
}

#[derive(Debug, Deserialize)]
struct PriceAnalysisPayload {
    position_id: i64,
    salary_hours: String,
    salary_rate_chf: String,
    salary_supplement_pct: String,
    material_cost_chf: String,
    material_supplement_pct: String,
    inventory_cost_chf: String,
    inventory_supplement_pct: String,
    subcontractor_cost_chf: String,
    subcontractor_supplement_pct: String,
    risk_profit_pct: String,
    apply_swiss_rounding: bool,
    apply_to_position: bool,
}

#[tauri::command]
fn save_price_analysis(payload: PriceAnalysisPayload) -> Result<SavedPriceAnalysis, String> {
    let (db, _) = open_db()?;
    let inp = PriceAnalysisInput {
        salary_hours: parse_dec(&payload.salary_hours, Decimal::ZERO),
        salary_rate_chf: parse_dec(&payload.salary_rate_chf, Decimal::ZERO),
        salary_supplement_pct: parse_dec(&payload.salary_supplement_pct, Decimal::ZERO),
        material_cost_chf: parse_dec(&payload.material_cost_chf, Decimal::ZERO),
        material_supplement_pct: parse_dec(&payload.material_supplement_pct, Decimal::ZERO),
        inventory_cost_chf: parse_dec(&payload.inventory_cost_chf, Decimal::ZERO),
        inventory_supplement_pct: parse_dec(&payload.inventory_supplement_pct, Decimal::ZERO),
        subcontractor_cost_chf: parse_dec(&payload.subcontractor_cost_chf, Decimal::ZERO),
        subcontractor_supplement_pct: parse_dec(&payload.subcontractor_supplement_pct, Decimal::ZERO),
        risk_profit_pct: parse_dec(&payload.risk_profit_pct, Decimal::ZERO),
        apply_swiss_rounding: payload.apply_swiss_rounding,
    };
    db.save_price_analysis("user", payload.position_id, &inp, payload.apply_to_position)
        .map_err(|e| e.to_string())
}

// ==================== BKP COST CONTROL ====================

#[tauri::command]
fn list_cost_control(project_id: i64) -> Result<Vec<CostControlBudget>, String> {
    let (db, _) = open_db()?;
    db.list_cost_control(project_id).map_err(|e| e.to_string())
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
fn upsert_cost_control(
    project_id: i64,
    bkp_code: String,
    description: String,
    budget_chf: String,
    awarded_chf: String,
    variations_chf: String,
    billed_chf: String,
    forecast_chf: Option<String>,
) -> Result<CostControlBudget, String> {
    let (db, _) = open_db()?;
    db.upsert_cost_control(
        "user",
        project_id,
        bkp_code.trim(),
        description.trim(),
        parse_dec(&budget_chf, Decimal::ZERO),
        parse_dec(&awarded_chf, Decimal::ZERO),
        parse_dec(&variations_chf, Decimal::ZERO),
        parse_dec(&billed_chf, Decimal::ZERO),
        opt_parse_dec(forecast_chf),
    )
    .map_err(|e| e.to_string())
}

#[tauri::command]
fn sync_cost_control(project_id: i64) -> Result<Vec<CostControlBudget>, String> {
    let (db, _) = open_db()?;
    db.sync_cost_control_from_documents("user", project_id)
        .map_err(|e| e.to_string())
}

// ==================== eCCC-E / eCCC-GC (SN 506 511 / 506 512) ====================

#[tauri::command]
fn search_eccc(
    query: Option<String>,
    standard: Option<String>,
    level: Option<i32>,
    lang: Option<String>,
    limit: Option<i64>,
) -> Result<Vec<EcccEntry>, String> {
    let (db, _) = open_db()?;
    db.search_eccc(
        query.as_deref().unwrap_or(""),
        standard.as_deref(),
        level,
        lang.as_deref().unwrap_or("it"),
        limit.unwrap_or(100),
    )
    .map_err(|e| e.to_string())
}

#[tauri::command]
fn set_position_eccc(position_id: i64, eccc_code: Option<String>) -> Result<DocumentPosition, String> {
    let (db, _) = open_db()?;
    db.set_position_eccc("user", position_id, eccc_code.as_deref())
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn document_eccc_summary(
    document_id: i64,
    standard: Option<String>,
    lang: Option<String>,
) -> Result<EcccSummaryReport, String> {
    let (db, _) = open_db()?;
    db.document_eccc_summary(
        document_id,
        standard.as_deref(),
        lang.as_deref().unwrap_or("it"),
    )
    .map_err(|e| e.to_string())
}

#[tauri::command]
fn project_eccc_summary(
    project_id: i64,
    standard: Option<String>,
    lang: Option<String>,
) -> Result<EcccSummaryReport, String> {
    let (db, _) = open_db()?;
    db.project_eccc_summary(
        project_id,
        standard.as_deref(),
        lang.as_deref().unwrap_or("it"),
    )
    .map_err(|e| e.to_string())
}

// ==================== REGIE REPORTS ====================

#[tauri::command]
fn list_regie_reports(project_id: Option<i64>) -> Result<Vec<RegieReport>, String> {
    let (db, _) = open_db()?;
    db.list_regie_reports(project_id).map_err(|e| e.to_string())
}

#[tauri::command]
fn create_regie_report(
    project_id: i64,
    report_number: String,
    work_date: String,
    title: String,
    description: Option<String>,
    bkp_code: Option<String>,
) -> Result<RegieReport, String> {
    let (db, _) = open_db()?;
    db.create_regie_report(
        "user",
        project_id,
        report_number.trim(),
        work_date.trim(),
        title.trim(),
        description.as_deref().filter(|s| !s.trim().is_empty()),
        bkp_code.as_deref().filter(|s| !s.trim().is_empty()),
    )
    .map_err(|e| e.to_string())
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
fn add_regie_line(
    report_id: i64,
    category: String,
    description: String,
    worker_or_item: Option<String>,
    unit: String,
    quantity: String,
    unit_rate_chf: String,
    supplement_pct: Option<String>,
) -> Result<RegieLine, String> {
    let (db, _) = open_db()?;
    db.add_regie_line(
        "user",
        report_id,
        category.trim(),
        description.trim(),
        worker_or_item.as_deref().filter(|s| !s.trim().is_empty()),
        unit.trim(),
        parse_dec(&quantity, Decimal::ZERO),
        parse_dec(&unit_rate_chf, Decimal::ZERO),
        opt_parse_dec(supplement_pct).unwrap_or(Decimal::ZERO),
    )
    .map_err(|e| e.to_string())
}

#[tauri::command]
fn delete_regie_line(line_id: i64) -> Result<(), String> {
    let (db, _) = open_db()?;
    db.delete_regie_line("user", line_id).map_err(|e| e.to_string())
}

#[tauri::command]
fn update_regie_status(report_id: i64, status: String) -> Result<(), String> {
    let (db, _) = open_db()?;
    db.update_regie_status("user", report_id, status.trim())
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn invoice_regie_to_fr(
    project_id: i64,
    report_ids: Vec<i64>,
    invoice_number: String,
    title: Option<String>,
    vat_pct: Option<String>,
) -> Result<Document, String> {
    let (db, _) = open_db()?;
    db.invoice_regie_reports_to_fr(
        "user",
        project_id,
        &report_ids,
        invoice_number.trim(),
        title.as_deref(),
        opt_parse_dec(vat_pct).unwrap_or(dec!(8.1)),
    )
    .map_err(|e| e.to_string())
}

// ==================== 2D PDF PLAN TAKEOFF ====================

#[tauri::command]
fn list_pdf_plans(project_id: i64) -> Result<Vec<PdfTakeoffPlan>, String> {
    let (db, _) = open_db()?;
    db.list_pdf_plans(project_id).map_err(|e| e.to_string())
}

#[tauri::command]
fn save_pdf_plan(
    project_id: i64,
    name: String,
    file_path: String,
    page_number: i32,
    px_per_meter: f64,
) -> Result<PdfTakeoffPlan, String> {
    let (db, _) = open_db()?;
    db.save_pdf_plan(project_id, name.trim(), file_path.trim(), page_number, px_per_meter)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn update_pdf_plan_scale(plan_id: i64, px_per_meter: f64) -> Result<(), String> {
    let (db, _) = open_db()?;
    db.update_pdf_plan_scale(plan_id, px_per_meter)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn list_takeoff_measurements(plan_id: i64) -> Result<Vec<PdfTakeoffMeasurement>, String> {
    let (db, _) = open_db()?;
    db.list_takeoff_measurements(plan_id).map_err(|e| e.to_string())
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
fn add_takeoff_measurement(
    plan_id: i64,
    position_id: Option<i64>,
    kind: String,
    label: String,
    color: String,
    points_json: String,
    value: String,
    unit: String,
    formula: String,
) -> Result<PdfTakeoffMeasurement, String> {
    let (db, _) = open_db()?;
    db.add_takeoff_measurement(
        plan_id,
        position_id,
        &kind,
        &label,
        &color,
        &points_json,
        parse_dec(&value, Decimal::ZERO),
        &unit,
        &formula,
    )
    .map_err(|e| e.to_string())
}

#[tauri::command]
fn delete_takeoff_measurement(id: i64) -> Result<(), String> {
    let (db, _) = open_db()?;
    db.delete_takeoff_measurement(id).map_err(|e| e.to_string())
}

#[tauri::command]
fn read_local_pdf_bytes(file_path: String) -> Result<Vec<u8>, String> {
    std::fs::read(file_path.trim()).map_err(|e| format!("Cannot read PDF '{}': {e}", file_path))
}

// ==================== ADDRESSES ====================

#[tauri::command]
fn list_addresses(address_type: Option<String>, query: Option<String>) -> Result<Vec<Address>, String> {
    let (db, _) = open_db()?;
    db.list_addresses(address_type.as_deref(), query.as_deref())
        .map_err(|e| e.to_string())
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
fn create_address(
    name: String,
    address_type: String,
    contact_person: Option<String>,
    street: Option<String>,
    post_code: Option<String>,
    place: Option<String>,
    email: Option<String>,
    phone: Option<String>,
    iban: Option<String>,
    vat_number: Option<String>,
) -> Result<Address, String> {
    let (db, _) = open_db()?;
    db.create_address(
        "user",
        name.trim(),
        address_type.trim(),
        contact_person.as_deref().filter(|s| !s.trim().is_empty()),
        street.as_deref().filter(|s| !s.trim().is_empty()),
        post_code.as_deref().filter(|s| !s.trim().is_empty()),
        place.as_deref().filter(|s| !s.trim().is_empty()),
        Some("CH"),
        email.as_deref().filter(|s| !s.trim().is_empty()),
        phone.as_deref().filter(|s| !s.trim().is_empty()),
        iban.as_deref().filter(|s| !s.trim().is_empty()),
        vat_number.as_deref().filter(|s| !s.trim().is_empty()),
    )
    .map_err(|e| e.to_string())
}

// ==================== EXPORT / PRINT DIALOG / IMPORT / COMPARE ====================

#[derive(Debug, Serialize)]
struct ExportResult {
    output_path: String,
    format: String,
    elapsed_ms: u64,
}

#[tauri::command]
fn export_pdf_advanced_cmd(
    document_id: i64,
    options: PdfPrintOptions,
    open_after: bool,
) -> Result<ExportResult, String> {
    let t0 = std::time::Instant::now();
    let (db, _) = open_db()?;
    let full = db.get_full_document(document_id).map_err(|e| e.to_string())?;
    let proj = db.get_project(full.document.project_id).map_err(|e| e.to_string())?;
    let comp = db.get_company_profile().map_err(|e| e.to_string())?;
    let client = proj.client_address_id.and_then(|id| db.get_address(id).ok().flatten());
    let arch = proj.architect_address_id.and_then(|id| db.get_address(id).ok().flatten());
    let eng = proj.engineer_address_id.and_then(|id| db.get_address(id).ok().flatten());

    let export_dir = user_home_dir().join("Documents").join("Metrika_Exports");
    std::fs::create_dir_all(&export_dir).map_err(|e| e.to_string())?;
    let safe_num: String = full
        .document
        .number
        .chars()
        .map(|c| if c.is_alphanumeric() || c == '-' || c == '_' || c == '.' { c } else { '_' })
        .collect();
    let suffix = if options.blank_tender_mode {
        "_devis"
    } else if options.include_qr_bill {
        "_QR"
    } else {
        ""
    };
    let out_path = export_dir.join(format!("Metrika_{}_{}{suffix}.pdf", full.document.doc_type, safe_num));

    let adv = AdvancedExportInput {
        base: ExportDocInput {
            project: &proj,
            document: &full.document,
            chapters: &full.chapters,
            positions: &full.positions,
            measurements: &full.measurements,
            conditions: &full.conditions,
            blank_tender_mode: options.blank_tender_mode,
            include_measurements: options.include_measurements,
        },
        company: Some(&comp),
        client: client.as_ref(),
        architect: arch.as_ref(),
        engineer: eng.as_ref(),
        options,
    };
    export_pdf_advanced(&adv, &out_path).map_err(|e| e.to_string())?;
    if open_after {
        open_file_os(&out_path, false);
    }
    Ok(ExportResult {
        output_path: out_path.display().to_string(),
        format: "pdf".into(),
        elapsed_ms: t0.elapsed().as_millis() as u64,
    })
}

#[tauri::command]
fn export_document_file(
    document_id: i64,
    format: String,
    blank_tender: bool,
    include_measurements: bool,
    open_after: bool,
) -> Result<ExportResult, String> {
    if format == "pdf" {
        return export_pdf_advanced_cmd(
            document_id,
            PdfPrintOptions {
                blank_tender_mode: blank_tender,
                include_measurements,
                ..PdfPrintOptions::default()
            },
            open_after,
        );
    }
    let t0 = std::time::Instant::now();
    let (db, _) = open_db()?;
    let full = db.get_full_document(document_id).map_err(|e| e.to_string())?;
    let proj = db.get_project(full.document.project_id).map_err(|e| e.to_string())?;

    let export_dir = user_home_dir().join("Documents").join("Metrika_Exports");
    std::fs::create_dir_all(&export_dir).map_err(|e| e.to_string())?;

    let safe_num: String = full
        .document
        .number
        .chars()
        .map(|c| if c.is_alphanumeric() || c == '-' || c == '_' || c == '.' { c } else { '_' })
        .collect();
    let ext = match format.as_str() {
        "docx" => "docx",
        "xlsx" => "xlsx",
        "crbx" => "crbx",
        other => return Err(format!("Unsupported export format: {other}")),
    };
    let out_path = export_dir.join(format!("Metrika_{}_{}.{ext}", full.document.doc_type, safe_num));

    let inp = ExportDocInput {
        project: &proj,
        document: &full.document,
        chapters: &full.chapters,
        positions: &full.positions,
        measurements: &full.measurements,
        conditions: &full.conditions,
        blank_tender_mode: blank_tender,
        include_measurements,
    };

    match format.as_str() {
        "docx" => export_docx(&inp, &out_path).map_err(|e| e.to_string())?,
        "xlsx" => export_xlsx(&inp, &out_path).map_err(|e| e.to_string())?,
        "crbx" => {
            let sia = export_input_to_sia451(&inp, "Metrika Desktop 0.2");
            write_crbx(&sia, &out_path).map_err(|e| e.to_string())?;
        }
        _ => unreachable!(),
    }

    if open_after {
        open_file_os(&out_path, false);
    }

    Ok(ExportResult {
        output_path: out_path.display().to_string(),
        format,
        elapsed_ms: t0.elapsed().as_millis() as u64,
    })
}

#[tauri::command]
fn export_accounting_cmd(
    document_id: i64,
    target: String,
    open_after: bool,
) -> Result<ExportResult, String> {
    let t0 = std::time::Instant::now();
    let (db, _) = open_db()?;
    let full = db.get_full_document(document_id).map_err(|e| e.to_string())?;
    let proj = db.get_project(full.document.project_id).map_err(|e| e.to_string())?;
    let comp = db.get_company_profile().map_err(|e| e.to_string())?;
    let client = proj.client_address_id.and_then(|id| db.get_address(id).ok().flatten());

    let (tgt, ext) = match target.to_lowercase().as_str() {
        "abacus" => (AccountingTarget::Abacus, "xml"),
        "bexio" => (AccountingTarget::Bexio, "json"),
        _ => (AccountingTarget::Banana, "tsv"),
    };
    let export_dir = user_home_dir().join("Documents").join("Metrika_Exports");
    std::fs::create_dir_all(&export_dir).map_err(|e| e.to_string())?;
    let safe_num: String = full
        .document
        .number
        .chars()
        .map(|c| if c.is_alphanumeric() || c == '-' || c == '_' || c == '.' { c } else { '_' })
        .collect();
    let out_path = export_dir.join(format!("Metrika_{}_{}_{}.{ext}", full.document.doc_type, safe_num, target.to_lowercase()));
    let inp = ExportDocInput {
        project: &proj, document: &full.document, chapters: &full.chapters,
        positions: &full.positions, measurements: &full.measurements, conditions: &full.conditions,
        blank_tender_mode: false, include_measurements: false,
    };
    export_accounting(tgt, &inp, Some(&comp), client.as_ref(), &AccountingExportConfig::default(), &out_path)
        .map_err(|e| e.to_string())?;
    if open_after {
        open_file_os(&out_path, true);
    }
    Ok(ExportResult {
        output_path: out_path.display().to_string(),
        format: target,
        elapsed_ms: t0.elapsed().as_millis() as u64,
    })
}

#[tauri::command]
fn export_gaeb_cmd(
    document_id: i64,
    phase: String,
    open_after: bool,
) -> Result<ExportResult, String> {
    let t0 = std::time::Instant::now();
    let (db, _) = open_db()?;
    let full = db.get_full_document(document_id).map_err(|e| e.to_string())?;
    let proj = db.get_project(full.document.project_id).map_err(|e| e.to_string())?;
    let gp = GaebPhase::from_str_loose(&phase);
    let export_dir = user_home_dir().join("Documents").join("Metrika_Exports");
    std::fs::create_dir_all(&export_dir).map_err(|e| e.to_string())?;
    let safe_num: String = full
        .document
        .number
        .chars()
        .map(|c| if c.is_alphanumeric() || c == '-' || c == '_' || c == '.' { c } else { '_' })
        .collect();
    let out_path = export_dir.join(format!("Metrika_{}_{}.{}", full.document.doc_type, safe_num, gp.extension()));
    let inp = ExportDocInput {
        project: &proj, document: &full.document, chapters: &full.chapters,
        positions: &full.positions, measurements: &full.measurements, conditions: &full.conditions,
        blank_tender_mode: matches!(gp, GaebPhase::X81 | GaebPhase::X83),
        include_measurements: false,
    };
    write_gaeb_xml(&inp, gp, &out_path).map_err(|e| e.to_string())?;
    if open_after {
        open_file_os(&out_path, true);
    }
    Ok(ExportResult {
        output_path: out_path.display().to_string(),
        format: format!("GAEB {}", phase.to_uppercase()),
        elapsed_ms: t0.elapsed().as_millis() as u64,
    })
}

fn sia451_to_db_inputs(parsed: &Sia451Document) -> (Vec<ImportedChapterInput>, Vec<ImportedPositionInput>) {
    let chapters = parsed
        .chapters
        .iter()
        .map(|ch| ImportedChapterInput {
            code: ch.code.clone(),
            edition_year: expand_sia_edition_year(&ch.edition_short, 2026),
            name: ch.name.clone(),
        })
        .collect();
    let positions = parsed
        .positions
        .iter()
        .map(|p| {
            let formulas = if !p.formula_lines.is_empty() {
                p.formula_lines
                    .iter()
                    .map(|fl| ImportedFormulaInput {
                        formula: fl.formula.clone(),
                        quantity: fl.quantity,
                        operator: fl.operator.clone(),
                    })
                    .collect()
            } else {
                p.formulas
                    .iter()
                    .map(|f| ImportedFormulaInput {
                        formula: f.clone(),
                        quantity: p.quantity,
                        operator: "+".into(),
                    })
                    .collect()
            };
            ImportedPositionInput {
                chapter_code: p.chapter_code.clone(),
                pos_number: p.pos_number.clone(),
                primary_text: if !p.rtype2_text.is_empty() || !p.var_lines.is_empty() {
                    p.rtype2_text.clone()
                } else {
                    p.description_lines.join("\n")
                },
                var_lines: p
                    .var_lines
                    .iter()
                    .map(|vl| ImportedVarLine {
                        var_group: vl.var_group,
                        line_num: vl.line_num,
                        raw_text: vl.raw_text.clone(),
                    })
                    .collect(),
                unit: p.unit.clone(),
                unit_price: p.unit_price,
                quantity: p.quantity,
                price_type: p.price_type.clone(),
                quantity_type: p.quantity_type.clone(),
                formulas,
            }
        })
        .collect();
    (chapters, positions)
}

#[tauri::command]
fn import_gaeb_path(project_id: i64, file_path: String) -> Result<Document, String> {
    let (db, _) = open_db()?;
    let path = PathBuf::from(file_path.trim());
    let parsed = read_gaeb_xml(&path).map_err(|e| e.to_string())?;
    let num = if parsed.document_number.is_empty() { "GAEB-IMP" } else { &parsed.document_number };
    let title = if parsed.title.is_empty() { "Import GAEB DA XML" } else { &parsed.title };
    let (chapters, positions) = sia451_to_db_inputs(&parsed);
    let res = db
        .import_structured_document(
            "user",
            project_id,
            num,
            "OF",
            title,
            &parsed.language,
            dec!(8.1),
            None,
            None,
            &chapters,
            &positions,
        )
        .map_err(|e| e.to_string())?;
    Ok(res.document)
}

#[tauri::command]
fn import_crbx_catalog_cmd(
    file_path: String,
    language: Option<String>,
    version_year: Option<i32>,
) -> Result<CatalogImportReport, String> {
    let (mut db, _) = open_db()?;
    let path = PathBuf::from(file_path.trim());
    let parsed = read_crbx_or_sia451(&path).map_err(|e| e.to_string())?;
    let lang = language.unwrap_or_else(|| parsed.language.clone());
    let ver = version_year.unwrap_or(2026);
    let chs: Vec<(String, i32, String)> = parsed
        .chapters
        .iter()
        .map(|c| (c.code.clone(), expand_sia_edition_year(&c.edition_short, ver), c.name.clone()))
        .collect();
    let pos: Vec<(String, String, String, Option<String>)> = parsed
        .positions
        .iter()
        .map(|p| (p.chapter_code.clone(), p.pos_number.clone(), p.description_lines.join("\n"), p.unit.clone()))
        .collect();
    db.import_catalog_entries("user", &lang, ver, &chs, &pos)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn import_crbx_path(project_id: i64, file_path: String) -> Result<ImportedDocumentResult, String> {
    let (db, _) = open_db()?;
    let path = PathBuf::from(file_path.trim());
    let parsed = read_crbx_or_sia451(&path).map_err(|e| e.to_string())?;
    let num = if parsed.document_number.is_empty() { "CRBX-IMP" } else { &parsed.document_number };
    let title = if parsed.title.is_empty() { "Import IfA18 / SIA 451" } else { &parsed.title };
    let (disc, cash, vat_opt) = parsed.extract_conditions_summary();
    let vat = vat_opt.unwrap_or(dec!(8.1));
    let (chapters, positions) = sia451_to_db_inputs(&parsed);
    db.import_structured_document(
        "user",
        project_id,
        num,
        "OF",
        title,
        &parsed.language,
        vat,
        disc,
        cash,
        &chapters,
        &positions,
    )
    .map_err(|e| e.to_string())
}

#[tauri::command]
fn hydrate_document_structure(document_id: i64) -> Result<HydrateStructureResult, String> {
    let (db, _) = open_db()?;
    db.hydrate_document_structure("user", document_id)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn compare_documents_cmd(document_ids: Vec<i64>, threshold_pct: Option<String>) -> Result<OfferComparisonReport, String> {
    if document_ids.len() < 2 {
        return Err("Selezionare almeno 2 documenti per il confronto".into());
    }
    let (db, _) = open_db()?;
    let mut offers = Vec::new();
    for did in document_ids {
        let full = db.get_full_document(did).map_err(|e| e.to_string())?;
        let proj = db.get_project(full.document.project_id).map_err(|e| e.to_string())?;
        let label = format!("{} {} ({})", full.document.doc_type, full.document.number, full.document.title);
        let inp = ExportDocInput {
            project: &proj, document: &full.document, chapters: &full.chapters,
            positions: &full.positions, measurements: &full.measurements, conditions: &full.conditions,
            blank_tender_mode: false, include_measurements: true,
        };
        offers.push(BidderOffer {
            bidder_name: label.clone(),
            doc: export_input_to_sia451(&inp, &label),
        });
    }
    let thr = opt_parse_dec(threshold_pct).unwrap_or(dec!(25));
    Ok(compare_offers(&offers, thr))
}

// ==================== COMMAND LOG & UNDO ====================

#[tauri::command]
fn list_command_log(limit: Option<i64>) -> Result<Vec<CommandLogEntry>, String> {
    let (db, _) = open_db()?;
    db.list_command_log(limit.unwrap_or(50)).map_err(|e| e.to_string())
}

#[tauri::command]
fn undo_last() -> Result<Option<String>, String> {
    let (db, _) = open_db()?;
    db.undo_last_command().map_err(|e| e.to_string())
}

fn main() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            get_status,
            seed_demo_data,
            get_company_profile,
            save_company_profile,
            list_projects,
            create_project,
            update_project_details,
            list_documents,
            create_document,
            update_document_header,
            rename_document,
            delete_document,
            delete_document_chapter,
            get_document,
            convert_document,
            get_situation_progress,
            add_position,
            add_cpn_with_ancestors,
            update_position,
            update_position_metadata,
            set_position_alternative,
            delete_position,
            global_modify_document,
            copy_positions_between_docs,
            renumber_chapter,
            add_measurement,
            delete_measurement,
            eval_formula_cmd,
            set_conditions,
            list_cpn_chapters,
            search_cpn,
            get_cpn_tree,
            search_bkp,
            get_price_analysis,
            save_price_analysis,
            list_cost_control,
            upsert_cost_control,
            sync_cost_control,
            search_eccc,
            set_position_eccc,
            document_eccc_summary,
            project_eccc_summary,
            list_regie_reports,
            create_regie_report,
            add_regie_line,
            delete_regie_line,
            update_regie_status,
            invoice_regie_to_fr,
            list_pdf_plans,
            save_pdf_plan,
            update_pdf_plan_scale,
            list_takeoff_measurements,
            add_takeoff_measurement,
            delete_takeoff_measurement,
            read_local_pdf_bytes,
            list_addresses,
            create_address,
            export_pdf_advanced_cmd,
            export_document_file,
            export_accounting_cmd,
            export_gaeb_cmd,
            import_gaeb_path,
            import_crbx_catalog_cmd,
            import_crbx_path,
            hydrate_document_structure,
            compare_documents_cmd,
            list_command_log,
            undo_last,
            setup_ops::pick_local_file,
            setup_ops::pick_save_file,
            setup_ops::open_external_url,
            setup_ops::export_metrika_db_pack,
            setup_ops::import_metrika_db_pack,
            setup_ops::get_mcp_install_status,
            setup_ops::install_mcp_clients,
            store_ops::store_fetch_catalog,
            store_ops::store_start_checkout,
            store_ops::store_poll_and_install,
            store_ops::store_install_pack,
            store_ops::store_restore_purchases,
            store_ops::store_open_billing_portal,
            store_ops::open_catalog_list_packs,
            store_ops::open_catalog_list_trade_groups,
            store_ops::open_catalog_search,
            store_ops::open_catalog_add_to_document,
            store_ops::open_catalog_delete_pack,
            store_ops::open_catalog_import_local_file,
            store_ops::open_catalog_list_licenses
        ])
        .run(tauri::generate_context!())
        .expect("error while running Metrika desktop application");
}
