use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};

/// Supported UI & catalog languages (Swiss quadrilingual: DE/FR/IT + EN).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    De,
    Fr,
    It,
    En,
}

impl Language {
    pub fn from_code(s: &str) -> Self {
        match s.trim().to_lowercase().as_str() {
            "d" | "de" | "1" => Self::De,
            "f" | "fr" | "2" => Self::Fr,
            "i" | "it" | "3" => Self::It,
            "e" | "en" | "4" => Self::En,
            _ => Self::It,
        }
    }

    pub fn code(&self) -> &'static str {
        match self {
            Self::De => "de",
            Self::Fr => "fr",
            Self::It => "it",
            Self::En => "en",
        }
    }

    pub fn crb_letter(&self) -> char {
        match self {
            Self::De => 'D',
            Self::Fr => 'F',
            Self::It => 'I',
            Self::En => 'E',
        }
    }
}

/// Core Swiss construction document types used in Swiss tendering.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum DocumentType {
    /// Offerta / Offerte / Offre (OF)
    Offer,
    /// Conferma ordinazione / Auftragsbestätigung / Contratto (CO/AB)
    OrderConfirmation,
    /// Verbale computo / Ausmassprotokoll (VC/AP)
    MeasurementProtocol,
    /// Situazione / Teilrechnung (SI/TR)
    PartialInvoice,
    /// Acconto / Akontorechnung (AC/AK)
    AdvanceInvoice,
    /// Fattura singola / Einzelrechnung (FS/ER)
    SingleInvoice,
    /// Fattura / Rechnung (FA/RG)
    Invoice,
    /// Fattura finale / Schlussrechnung (FF/SR)
    FinalInvoice,
    /// Fatturazione a regia / Regierechnung (FR/RR)
    RegieInvoice,
    /// Nota di credito / Gutschrift (NC/GS)
    CreditNote,
    /// Rapporto giornaliero / Rapport (RP)
    DailyReport,
    /// Bollettino di consegna / Lieferschein (BC/LS)
    DeliveryNote,
    /// Piano PDF / 2D Takeoff (PDF)
    PdfPlan,
    /// Documento esterno (DE/EX)
    External,
}

impl DocumentType {
    pub fn from_code(code: &str) -> Self {
        match code.trim().to_uppercase().as_str() {
            "OF" | "OFFER" => Self::Offer,
            "CO" | "AB" | "CC" | "ORDER" => Self::OrderConfirmation,
            "VC" | "AP" | "PM" | "MEASUREMENT" => Self::MeasurementProtocol,
            "SI" | "TR" | "PARTIAL" => Self::PartialInvoice,
            "AC" | "ACO" | "AK" | "AR" | "ADVANCE" => Self::AdvanceInvoice,
            "FS" | "ER" | "FI" | "SINGLE" => Self::SingleInvoice,
            "FA" | "RG" | "INVOICE" => Self::Invoice,
            "FF" | "SR" | "FINAL" => Self::FinalInvoice,
            "FR" | "RR" | "REGIE" => Self::RegieInvoice,
            "NC" | "GS" | "CREDIT" => Self::CreditNote,
            "RP" | "REPORT" => Self::DailyReport,
            "BC" | "LS" | "BL" | "DELIVERY" => Self::DeliveryNote,
            "PDF" => Self::PdfPlan,
            _ => Self::External,
        }
    }

    pub fn code(&self) -> &'static str {
        match self {
            Self::Offer => "OF",
            Self::OrderConfirmation => "CO",
            Self::MeasurementProtocol => "VC",
            Self::PartialInvoice => "SI",
            Self::AdvanceInvoice => "AC",
            Self::SingleInvoice => "FS",
            Self::Invoice => "FA",
            Self::FinalInvoice => "FF",
            Self::RegieInvoice => "FR",
            Self::CreditNote => "NC",
            Self::DailyReport => "RP",
            Self::DeliveryNote => "BC",
            Self::PdfPlan => "PDF",
            Self::External => "DE",
        }
    }

    pub fn is_invoice_like(&self) -> bool {
        matches!(
            self,
            Self::PartialInvoice
                | Self::AdvanceInvoice
                | Self::SingleInvoice
                | Self::Invoice
                | Self::FinalInvoice
                | Self::RegieInvoice
        )
    }
}

/// Sender / Company profile for official Swiss cover sheets and SIX QR-Bills.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompanyProfile {
    pub id: i64,
    pub name: String,
    pub street: String,
    pub house_number: String,
    pub post_code: String,
    pub place: String,
    pub country: String,
    pub email: String,
    pub phone: String,
    pub website: String,
    pub iban: String,
    pub qr_iban: String,
    pub vat_number: String,
    pub payment_days: i32,
    pub footer_text: String,
}

impl Default for CompanyProfile {
    fn default() -> Self {
        Self {
            id: 1,
            name: "Impresa / Studio (Configura in Anagrafiche)".into(),
            street: "".into(),
            house_number: "".into(),
            post_code: "6900".into(),
            place: "Lugano".into(),
            country: "CH".into(),
            email: "".into(),
            phone: "".into(),
            website: "".into(),
            iban: "".into(),
            qr_iban: "".into(),
            vat_number: "".into(),
            payment_days: 30,
            footer_text: "Metrika · Exatoshi AG".into(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Project {
    pub id: i64,
    pub number: String,
    pub contract_number: Option<String>,
    pub name: String,
    pub description: Option<String>,
    pub street: Option<String>,
    pub house_number: Option<String>,
    pub country: String,
    pub post_code: Option<String>,
    pub place: Option<String>,
    #[serde(default)]
    pub client_address_id: Option<i64>,
    #[serde(default)]
    pub architect_address_id: Option<i64>,
    #[serde(default)]
    pub engineer_address_id: Option<i64>,
    #[serde(default)]
    pub deadline_offer: Option<String>,
    #[serde(default)]
    pub work_start: Option<String>,
    #[serde(default = "default_proj_status")]
    pub status: String,
    pub active: bool,
    pub created_at: String,
    pub updated_at: String,
}

fn default_proj_status() -> String {
    "attivo".into()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Document {
    pub id: i64,
    pub project_id: i64,
    pub number: String,
    pub doc_type: String,
    pub title: String,
    pub subject: Option<String>,
    pub uuid: String,
    pub date: String,
    pub currency: String,
    pub language: String,
    pub gross_total: Decimal,
    pub net_without_vat: Decimal,
    pub vat_total: Decimal,
    pub net_total: Decimal,
    pub sia451_id: Option<String>,
    pub notes: Option<String>,
    #[serde(default)]
    pub parent_document_id: Option<i64>,
    #[serde(default = "default_doc_status")]
    pub status: String,
    #[serde(default = "default_pay_days")]
    pub payment_days: i32,
    #[serde(default)]
    pub due_date: Option<String>,
    #[serde(default)]
    pub qr_reference: Option<String>,
    #[serde(default)]
    pub start_text: Option<String>,
    #[serde(default)]
    pub end_text: Option<String>,
    #[serde(default)]
    pub situation_number: i32,
    #[serde(default)]
    pub retention_pct: Decimal,
    #[serde(default)]
    pub previous_billed_chf: Decimal,
    pub created_at: String,
    pub updated_at: String,
}

fn default_doc_status() -> String {
    "bozza".into()
}

fn default_pay_days() -> i32 {
    30
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DocumentChapter {
    pub id: i64,
    pub document_id: i64,
    pub code: String,
    pub edition_year: i32,
    pub version_year: i32,
    pub name: String,
    pub language: String,
    pub user_defined: bool,
    pub sort_order: i32,
}

/// A line/position inside a document (supports 5-level CPN hierarchy, PriceType A..R, QuantityType A..W,
/// progressive situation tracking, and red "R" reserve windows).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DocumentPosition {
    pub id: i64,
    pub document_id: i64,
    pub chapter_id: Option<i64>,
    pub chapter_code: String,
    /// e.g. "111.002", "121.101", "000.000", or free number
    pub pos_number: String,
    /// "heading", "cpn", "reserve_r", "free", "alternative", "remark", "subtotal", "regie"
    pub line_type: String,
    /// True if user-edited / CRB reserve window ("R" — rendered in red in official Swiss tenders)
    pub is_reserve: bool,
    pub is_alternative: bool,
    pub variant_group: Option<String>,
    pub description: String,
    pub unit: Option<String>,
    pub quantity: Decimal,
    pub quantity_measured: Decimal,
    pub unit_price: Decimal,
    pub amount: Decimal,
    pub vat_code: String,
    pub bkp_code: Option<String>,
    #[serde(default)]
    pub eccc_code: Option<String>,
    pub ecodevis_code: Option<String>,
    /// SIA 451 PriceType: A=Computo, F=Fisso, G=Globale, I=Incluso, K=Gratuito, N=Non offerto, P=Forfettario, R=Regia
    #[serde(default = "default_price_type")]
    pub price_type: String,
    /// SIA 451 QuantityType: A/B/C/D/J/K/L/M (included), Q/R/S/U (eventuali escluse), W (per)
    #[serde(default = "default_qty_type")]
    pub quantity_type: String,
    /// Contract quantity (from parent CO/OF) for progressive Situations (SI) & Final Invoices (FF)
    #[serde(default)]
    pub quantity_contract: Decimal,
    /// Previously billed cumulative quantity (from prior SI)
    #[serde(default)]
    pub quantity_previous: Decimal,
    #[serde(default)]
    pub remark: Option<String>,
    pub sort_order: i64,
}

fn default_price_type() -> String {
    "A".into()
}

fn default_qty_type() -> String {
    "A".into()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MeasurementLine {
    pub id: i64,
    pub position_id: i64,
    pub line_number: i32,
    pub formula: String,
    pub operator: String, // "+", "-"
    pub factor_pct: Decimal,
    pub quantity: Decimal,
    pub remark: Option<String>,
    pub plan_number: Option<String>,
    pub location_code: Option<String>,
    pub category_code: Option<String>,
}

/// Commercial condition line in the document summary cascade
/// (Gross, Ribasso, Subtotal, Sconto, Trattenuta Garanzia, Deduzione Acconti, IVA).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConditionLine {
    pub id: i64,
    pub document_id: i64,
    pub level: i32,
    pub reference_level: i32,
    /// "gross" | "discount" | "subtotal" | "cash_discount" | "retention" | "advance_deduction" | "misc" | "vat"
    pub category: String,
    pub name: String,
    pub operand: String, // "+", "-"
    pub is_percentage: bool,
    pub percentage: Decimal,
    pub fixed_amount: Decimal,
    pub computed_amount: Decimal,
    pub subtotal_after: Decimal,
    pub vat_code: Option<String>,
    pub include_in_total: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CpnChapterSummary {
    pub id: i64,
    pub code: String,
    pub edition_year: i32,
    pub version_year: i32,
    pub revision: i32,
    pub name: String,
    pub language: String,
    pub installed: bool,
    pub position_count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CpnPositionHit {
    pub id: i64,
    pub chapter_code: String,
    pub chapter_name: String,
    pub edition_year: i32,
    pub version_year: i32,
    pub language: String,
    pub pos_code: String,
    pub pos_formatted: String,
    pub is_reserve: bool,
    pub unit: Option<String>,
    pub search_title: Option<String>,
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BkpEntry {
    pub id: i64,
    pub code: String,
    pub level: i32,
    pub edition: String,
    pub language: String,
    pub name: String,
    pub definition: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Address {
    pub id: i64,
    pub name: String,
    pub address_type: String, // "client", "contractor", "architect", "engineer", "supplier", "sender"
    pub contact_person: Option<String>,
    pub street: Option<String>,
    pub post_code: Option<String>,
    pub place: Option<String>,
    pub country: String,
    pub email: Option<String>,
    pub phone: Option<String>,
    pub iban: Option<String>,
    pub vat_number: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CommandLogEntry {
    pub id: i64,
    pub timestamp: String,
    pub actor: String, // "user" | "mcp" | "cli"
    pub action: String,
    pub entity_type: String,
    pub entity_id: Option<i64>,
    pub summary: String,
    pub undo_payload: Option<String>,
    pub undone: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SavedPriceAnalysis {
    pub id: i64,
    pub position_id: i64,
    pub salary_hours: Decimal,
    pub salary_rate_chf: Decimal,
    pub salary_supplement_pct: Decimal,
    pub material_cost_chf: Decimal,
    pub material_supplement_pct: Decimal,
    pub inventory_cost_chf: Decimal,
    pub inventory_supplement_pct: Decimal,
    pub subcontractor_cost_chf: Decimal,
    pub subcontractor_supplement_pct: Decimal,
    pub risk_profit_pct: Decimal,
    pub unit_price_final: Decimal,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CostControlBudget {
    pub id: i64,
    pub project_id: i64,
    pub bkp_code: String,
    pub description: String,
    pub budget_chf: Decimal,
    pub awarded_chf: Decimal,
    pub variations_chf: Decimal,
    pub billed_chf: Decimal,
    pub forecast_chf: Decimal,
    pub variance_chf: Decimal,
}

/// Line-level progressive billing comparison for Swiss Situations (SI) & Final Invoices (FF).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SituationLineProgress {
    pub position_id: i64,
    pub chapter_code: String,
    pub pos_number: String,
    pub description: String,
    pub unit: Option<String>,
    pub unit_price: Decimal,
    pub qty_contract: Decimal,
    pub qty_previous: Decimal,
    pub qty_cumulative: Decimal,
    pub qty_period: Decimal,
    pub qty_diff_vs_contract: Decimal,
    pub progress_pct: Decimal,
    pub amount_contract: Decimal,
    pub amount_previous: Decimal,
    pub amount_cumulative: Decimal,
    pub amount_period: Decimal,
    pub amount_diff_vs_contract: Decimal,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SituationSummary {
    pub document_id: i64,
    pub situation_number: i32,
    pub contract_gross_total: Decimal,
    pub cumulative_gross_total: Decimal,
    pub previous_gross_total: Decimal,
    pub period_gross_total: Decimal,
    pub overall_progress_pct: Decimal,
    pub retention_pct: Decimal,
    pub retention_chf: Decimal,
    pub previous_billed_chf: Decimal,
    pub net_without_vat: Decimal,
    pub vat_total: Decimal,
    pub net_payable_chf: Decimal,
    pub lines: Vec<SituationLineProgress>,
}

/// Swiss daily daywork / Regie report (`Rapporto a regia` / `Regierapport`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RegieReport {
    pub id: i64,
    pub project_id: i64,
    pub report_number: String,
    pub work_date: String,
    pub title: String,
    pub description: Option<String>,
    pub bkp_code: Option<String>,
    pub status: String, // "aperto" | "firmato" | "fatturato"
    pub invoice_document_id: Option<i64>,
    pub total_chf: Decimal,
    pub lines: Vec<RegieLine>,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RegieLine {
    pub id: i64,
    pub report_id: i64,
    /// "lohn" (Manodopera) | "maschine" (Macchine/Inventario) | "material" (Materiali) | "fremd" (Terzi)
    pub category: String,
    pub description: String,
    pub worker_or_item: Option<String>,
    pub unit: String,
    pub quantity: Decimal,
    pub unit_rate_chf: Decimal,
    pub supplement_pct: Decimal,
    pub amount_chf: Decimal,
}

/// Persisted 2D PDF Plan Takeoff record.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PdfTakeoffPlan {
    pub id: i64,
    pub project_id: i64,
    pub name: String,
    pub file_path: String,
    pub page_number: i32,
    pub px_per_meter: f64,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PdfTakeoffMeasurement {
    pub id: i64,
    pub plan_id: i64,
    pub position_id: Option<i64>,
    pub kind: String, // "line" | "polyline" | "area" | "count"
    pub label: String,
    pub color: String,
    pub points_json: String,
    pub value: Decimal,
    pub unit: String,
    pub formula: String,
}

/// Swiss SN 506 511 (eCCC-E / eBKP-H) & SN 506 512 (eCCC-GC / eBKP-T) element-based cost entry.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EcccEntry {
    pub code: String,
    /// "eCCC-E" (Edilizia / eBKP-H, SN 506 511) or "eCCC-GC" (Genio civile / eBKP-T, SN 506 512)
    pub standard: String,
    pub level: i32,
    pub parent_code: Option<String>,
    pub name: String,
    pub name_it: String,
    pub name_de: String,
    pub name_fr: String,
    pub name_en: String,
    pub ref_unit: Option<String>,
    pub bkp_hint: Option<String>,
}

/// Element-level cost aggregation row for eCCC-E / eCCC-GC reporting & IfA18 export.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EcccSummaryRow {
    pub code: String,
    pub main_group: String,
    pub level: i32,
    pub name: String,
    pub ref_unit: Option<String>,
    pub position_count: i64,
    pub explicit_count: i64,
    pub mapped_count: i64,
    pub total_chf: Decimal,
    pub share_pct: Decimal,
}

/// Full eCCC-E / eCCC-GC cost breakdown for a document or project.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EcccSummaryReport {
    pub standard: String,
    pub scope: String,
    pub scope_id: i64,
    pub total_chf: Decimal,
    pub total_positions: i64,
    pub groups: Vec<EcccSummaryRow>,
    pub elements: Vec<EcccSummaryRow>,
}
