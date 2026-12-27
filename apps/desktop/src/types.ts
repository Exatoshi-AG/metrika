export interface DbStats {
  db_path: string;
  cpn_chapters_total: number;
  cpn_chapters_installed: number;
  cpn_positions_indexed: number;
  bkp_entries: number;
  post_codes: number;
  projects: number;
  documents: number;
  document_positions: number;
  addresses: number;
  command_log_entries: number;
  open_catalog_packs?: number;
  open_catalog_items?: number;
}

export interface CompanyProfile {
  id: number;
  name: string;
  street: string;
  house_number: string;
  post_code: string;
  place: string;
  country: string;
  email: string;
  phone: string;
  website: string;
  iban: string;
  qr_iban: string;
  vat_number: string;
  payment_days: number;
  footer_text: string;
}

export interface Project {
  id: number;
  number: string;
  contract_number?: string | null;
  name: string;
  description?: string | null;
  street?: string | null;
  house_number?: string | null;
  country: string;
  post_code?: string | null;
  place?: string | null;
  client_address_id?: number | null;
  architect_address_id?: number | null;
  engineer_address_id?: number | null;
  deadline_offer?: string | null;
  work_start?: string | null;
  status: string;
  active: boolean;
  created_at: string;
  updated_at: string;
}

export interface DocumentSummary {
  id: number;
  project_id: number;
  number: string;
  doc_type: string;
  title: string;
  subject?: string | null;
  uuid: string;
  date: string;
  currency: string;
  language: string;
  gross_total: string;
  net_without_vat: string;
  vat_total: string;
  net_total: string;
  sia451_id?: string | null;
  notes?: string | null;
  parent_document_id?: number | null;
  status: string;
  payment_days: number;
  due_date?: string | null;
  qr_reference?: string | null;
  start_text?: string | null;
  end_text?: string | null;
  situation_number: number;
  retention_pct: string;
  previous_billed_chf: string;
  created_at: string;
  updated_at: string;
}

export interface DocumentChapter {
  id: number;
  document_id: number;
  code: string;
  edition_year: number;
  version_year: number;
  name: string;
  language: string;
  user_defined: boolean;
  sort_order: number;
}

export interface DocumentPosition {
  id: number;
  document_id: number;
  chapter_id?: number | null;
  chapter_code: string;
  pos_number: string;
  line_type: string;
  is_reserve: boolean;
  is_alternative: boolean;
  variant_group?: string | null;
  description: string;
  unit?: string | null;
  quantity: string;
  quantity_measured: string;
  unit_price: string;
  amount: string;
  vat_code: string;
  bkp_code?: string | null;
  eccc_code?: string | null;
  ecodevis_code?: string | null;
  price_type: string;
  quantity_type: string;
  quantity_contract: string;
  quantity_previous: string;
  remark?: string | null;
  sort_order: number;
}

export interface MeasurementLine {
  id: number;
  position_id: number;
  line_number: number;
  formula: string;
  operator: string;
  factor_pct: string;
  quantity: string;
  remark?: string | null;
  plan_number?: string | null;
  location_code?: string | null;
  category_code?: string | null;
}

export interface ConditionLine {
  id: number;
  document_id: number;
  level: number;
  reference_level: number;
  category: string;
  name: string;
  operand: string;
  is_percentage: boolean;
  percentage: string;
  fixed_amount: string;
  computed_amount: string;
  subtotal_after: string;
  vat_code?: string | null;
  include_in_total: boolean;
}

export interface FullDocument {
  document: DocumentSummary;
  chapters: DocumentChapter[];
  positions: DocumentPosition[];
  measurements: MeasurementLine[];
  conditions: ConditionLine[];
}

export interface CpnChapterSummary {
  id: number;
  code: string;
  edition_year: number;
  version_year: number;
  revision: number;
  name: string;
  language: string;
  installed: boolean;
  position_count: number;
}

export interface CpnPositionHit {
  id: number;
  chapter_code: string;
  chapter_name: string;
  edition_year: number;
  version_year: number;
  language: string;
  pos_code: string;
  pos_formatted: string;
  is_reserve: boolean;
  unit?: string | null;
  search_title?: string | null;
  text: string;
}

export interface AncestorInsertResult {
  inserted_positions: DocumentPosition[];
  skipped_existing: number;
}

export interface SavedPriceAnalysis {
  id: number;
  position_id: number;
  salary_hours: string;
  salary_rate_chf: string;
  salary_supplement_pct: string;
  material_cost_chf: string;
  material_supplement_pct: string;
  inventory_cost_chf: string;
  inventory_supplement_pct: string;
  subcontractor_cost_chf: string;
  subcontractor_supplement_pct: string;
  risk_profit_pct: string;
  unit_price_final: string;
}

export interface CostControlBudget {
  id: number;
  project_id: number;
  bkp_code: string;
  description: string;
  budget_chf: string;
  awarded_chf: string;
  variations_chf: string;
  billed_chf: string;
  forecast_chf: string;
  variance_chf: string;
}

export interface EcccEntry {
  code: string;
  standard: string;
  level: number;
  parent_code?: string | null;
  name: string;
  name_it: string;
  name_de: string;
  name_fr: string;
  name_en: string;
  ref_unit?: string | null;
  bkp_hint?: string | null;
}

export interface EcccSummaryRow {
  code: string;
  main_group: string;
  level: number;
  name: string;
  ref_unit?: string | null;
  position_count: number;
  explicit_count: number;
  mapped_count: number;
  total_chf: string;
  share_pct: string;
}

export interface EcccSummaryReport {
  standard: string;
  scope: string;
  scope_id: number;
  total_chf: string;
  total_positions: number;
  groups: EcccSummaryRow[];
  elements: EcccSummaryRow[];
}

export interface SituationLineProgress {
  position_id: number;
  chapter_code: string;
  pos_number: string;
  description: string;
  unit?: string | null;
  unit_price: string;
  qty_contract: string;
  qty_previous: string;
  qty_cumulative: string;
  qty_period: string;
  qty_diff_vs_contract: string;
  progress_pct: string;
  amount_contract: string;
  amount_previous: string;
  amount_cumulative: string;
  amount_period: string;
  amount_diff_vs_contract: string;
}

export interface SituationSummary {
  document_id: number;
  situation_number: number;
  contract_gross_total: string;
  cumulative_gross_total: string;
  previous_gross_total: string;
  period_gross_total: string;
  overall_progress_pct: string;
  retention_pct: string;
  retention_chf: string;
  previous_billed_chf: string;
  net_without_vat: string;
  vat_total: string;
  net_payable_chf: string;
  lines: SituationLineProgress[];
}

export interface RegieLine {
  id: number;
  report_id: number;
  category: string;
  description: string;
  worker_or_item?: string | null;
  unit: string;
  quantity: string;
  unit_rate_chf: string;
  supplement_pct: string;
  amount_chf: string;
}

export interface RegieReport {
  id: number;
  project_id: number;
  report_number: string;
  work_date: string;
  title: string;
  description?: string | null;
  bkp_code?: string | null;
  status: string;
  invoice_document_id?: number | null;
  total_chf: string;
  lines: RegieLine[];
  created_at: string;
}

export interface PdfTakeoffPlan {
  id: number;
  project_id: number;
  name: string;
  file_path: string;
  page_number: number;
  px_per_meter: number;
  created_at: string;
}

export interface PdfTakeoffMeasurement {
  id: number;
  plan_id: number;
  position_id?: number | null;
  kind: string;
  label: string;
  color: string;
  points_json: string;
  value: string;
  unit: string;
  formula: string;
}

export interface Address {
  id: number;
  name: string;
  address_type: string;
  contact_person?: string | null;
  street?: string | null;
  post_code?: string | null;
  place?: string | null;
  country: string;
  email?: string | null;
  phone?: string | null;
  iban?: string | null;
  vat_number?: string | null;
}

export interface CommandLogEntry {
  id: number;
  timestamp: string;
  actor: string;
  action: string;
  entity_type: string;
  entity_id?: number | null;
  summary: string;
  undo_payload?: string | null;
  undone: boolean;
}

export interface OfferComparisonRow {
  chapter_code: string;
  pos_number: string;
  description: string;
  unit?: string | null;
  quantity: string;
  bidder_prices: Record<string, string>;
  bidder_amounts: Record<string, string>;
  avg_unit_price: string;
  min_bidder?: string | null;
  max_bidder?: string | null;
  anomalies: string[];
}

export interface OfferComparisonReport {
  bidders: string[];
  bidder_totals: Record<string, string>;
  lowest_bidder?: string | null;
  rows: OfferComparisonRow[];
  anomaly_count: number;
}

export interface PdfPrintOptions {
  include_cover_sheet: boolean;
  include_recapitulation: boolean;
  include_positions: boolean;
  blank_tender_mode: boolean;
  include_measurements: boolean;
  include_diff_columns: boolean;
  short_text_mode: boolean;
  include_qr_bill: boolean;
  chapter_filter: string[];
}

export interface ExportResult {
  output_path: string;
  format: string;
  elapsed_ms: number;
}

export const PRICE_TYPES = [
  { code: 'A', label: 'A — Computo (Prezzo unitario)' },
  { code: 'F', label: 'F — Prezzo fisso' },
  { code: 'G', label: 'G — Globale' },
  { code: 'P', label: 'P — Forfettario' },
  { code: 'I', label: 'I — Incluso (CHF 0.00)' },
  { code: 'K', label: 'K — Gratuito (CHF 0.00)' },
  { code: 'N', label: 'N — Non offerto (CHF 0.00)' },
  { code: 'R', label: 'R — Regia' },
];

export const QUANTITY_TYPES = [
  { code: 'A', label: 'A — Stimate dal progettista (incl.)' },
  { code: 'B', label: 'B — Fisse progettista (incl.)' },
  { code: 'C', label: 'C — Fisse imprenditore (incl.)' },
  { code: 'D', label: 'D — Precomputo su incarico (incl.)' },
  { code: 'J', label: 'J — Eventuale progettista (incl.)' },
  { code: 'Q', label: 'Q — Eventuale progettista (ESCLUSA)' },
  { code: 'R', label: 'R — Eventuale fissa prog. (ESCLUSA)' },
  { code: 'W', label: 'W — Posizione "per" (solo PU)' },
];

export function formatChf(raw: string | number | undefined | null, decimals = 2): string {
  const num = typeof raw === 'number' ? raw : parseFloat(String(raw ?? '0').replace(/'/g, '').replace(',', '.'));
  if (!Number.isFinite(num)) return (0).toFixed(decimals);
  const neg = num < 0;
  const fixed = Math.abs(num).toFixed(decimals);
  const [intPart, fracPart] = fixed.split('.');
  const grouped = intPart.replace(/\B(?=(\d{3})+(?!\d))/g, "'");
  return `${neg ? '-' : ''}${grouped}${fracPart !== undefined ? '.' + fracPart : ''}`;
}

export interface OpenCatalogPack {
  id: number;
  slug: string;
  name: string;
  version: string;
  publisher: string;
  license: string;
  source_type: string;
  region: string;
  currency: string;
  languages: string[];
  is_sponsored: boolean;
  is_paid: boolean;
  attribution_text: string;
  item_count: number;
  signature_verified: boolean;
  sha256: string;
  installed_at: string;
  updated_at: string;
}

export interface OpenCatalogItem {
  id: number;
  pack_id: number;
  pack_slug: string;
  currency: string;
  mtk_code: string;
  trade_group: string;
  sub_group: string;
  bkp_code?: string | null;
  eccc_code?: string | null;
  unit: string;
  title_it: string;
  title_de: string;
  title_fr: string;
  title_en: string;
  description_it: string;
  description_de: string;
  description_fr: string;
  description_en: string;
  price_min_chf: string;
  price_median_chf: string;
  price_max_chf: string;
  region_factors: Record<string, number>;
  labor_hours: string;
  labor_rate_chf: string;
  material_cost_chf: string;
  equipment_cost_chf: string;
  subcontractor_cost_chf: string;
  risk_profit_pct: string;
  manufacturer_name?: string | null;
  sku?: string | null;
  datasheet_url?: string | null;
  quote_url?: string | null;
  source_type: string;
  license: string;
}

export interface OpenCatalogTradeGroup {
  trade_group: string;
  item_count: number;
}

export interface OpenCatalogLicense {
  id: number;
  license_key: string;
  pack_slug: string;
  email: string;
  plan_type: string;
  status: string;
  valid_until?: string | null;
  signature_ed25519: string;
  activated_at: string;
  updated_at: string;
}

export interface OpenCatalogInstallReport {
  pack: OpenCatalogPack;
  items_installed: number;
  signature_verified: boolean;
  sha256: string;
  elapsed_ms: number;
}

export interface OpenCatalogInsertResult {
  position: DocumentPosition;
  kalkulation_saved: boolean;
  chapter_code: string;
  computed_unit_price: string;
  currency: string;
}

export interface StorePackListing {
  slug: string;
  name: string;
  tagline: string;
  description: string;
  version: string;
  tier: string;
  billing_interval: string;
  price_chf_cents: number;
  vat_included: boolean;
  currency: string;
  languages: string[];
  item_count: number;
  region: string;
  publisher: string;
  license_name: string;
  sha256: string;
  badge: string;
  download_url?: string | null;
  installed_version?: string | null;
  installed_items: number;
  update_available: boolean;
  licensed: boolean;
  license_key?: string | null;
  license_valid_until?: string | null;
}

export interface StoreCatalogResponse {
  ok: boolean;
  mode: string;
  store_url: string;
  vat_rate_pct: number;
  currency: string;
  packs: StorePackListing[];
  offline_fallback: boolean;
}

export interface StoreCheckoutResponse {
  ok: boolean;
  mode: string;
  free: boolean;
  installed: boolean;
  order_token?: string | null;
  checkout_url?: string | null;
  install_report?: OpenCatalogInstallReport | null;
}

export interface StoreOrderPollResponse {
  ok: boolean;
  status: string;
  mode: string;
  pack_slug?: string | null;
  license_key?: string | null;
  valid_until?: string | null;
  install_report?: OpenCatalogInstallReport | null;
}

export interface StoreRestoreResponse {
  ok: boolean;
  step: string;
  message: string;
  installed_packs: OpenCatalogInstallReport[];
  licenses_restored: number;
  sandbox_code_hint?: string | null;
}
