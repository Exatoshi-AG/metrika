use anyhow::Result;
use rusqlite::Connection;

pub const SCHEMA_V1: &str = r#"
PRAGMA foreign_keys = ON;
PRAGMA journal_mode = WAL;

CREATE TABLE IF NOT EXISTS meta (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS command_log (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    timestamp TEXT NOT NULL,
    actor TEXT NOT NULL,
    action TEXT NOT NULL,
    entity_type TEXT NOT NULL,
    entity_id INTEGER,
    summary TEXT NOT NULL,
    undo_payload TEXT,
    undone INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE IF NOT EXISTS company_profile (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    name TEXT NOT NULL DEFAULT 'Impresa / Studio',
    street TEXT NOT NULL DEFAULT '',
    house_number TEXT NOT NULL DEFAULT '',
    post_code TEXT NOT NULL DEFAULT '6900',
    place TEXT NOT NULL DEFAULT 'Lugano',
    country TEXT NOT NULL DEFAULT 'CH',
    email TEXT NOT NULL DEFAULT '',
    phone TEXT NOT NULL DEFAULT '',
    website TEXT NOT NULL DEFAULT '',
    iban TEXT NOT NULL DEFAULT '',
    qr_iban TEXT NOT NULL DEFAULT '',
    vat_number TEXT NOT NULL DEFAULT '',
    payment_days INTEGER NOT NULL DEFAULT 30,
    footer_text TEXT NOT NULL DEFAULT 'Metrika · Exatoshi AG'
);

CREATE TABLE IF NOT EXISTS units (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    code_de TEXT NOT NULL,
    code_fr TEXT NOT NULL,
    code_it TEXT NOT NULL,
    code_en TEXT NOT NULL,
    name_de TEXT,
    name_fr TEXT,
    name_it TEXT,
    name_en TEXT,
    iso_code TEXT,
    print_decimals INTEGER NOT NULL DEFAULT 2
);

CREATE TABLE IF NOT EXISTS vat_rates (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    code TEXT NOT NULL,
    name_de TEXT NOT NULL,
    name_fr TEXT NOT NULL,
    name_it TEXT NOT NULL,
    name_en TEXT NOT NULL,
    percentage TEXT NOT NULL,
    valid_from TEXT,
    valid_to TEXT,
    is_default INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE IF NOT EXISTS formulas (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    expression TEXT NOT NULL,
    name_de TEXT NOT NULL,
    name_fr TEXT NOT NULL,
    name_it TEXT NOT NULL,
    name_en TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS post_codes (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    country TEXT NOT NULL DEFAULT 'CH',
    post_code TEXT NOT NULL,
    place TEXT NOT NULL,
    canton TEXT
);
CREATE INDEX IF NOT EXISTS idx_post_codes_code ON post_codes(post_code);

CREATE TABLE IF NOT EXISTS bkp_entries (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    code TEXT NOT NULL,
    level INTEGER NOT NULL,
    edition TEXT NOT NULL,
    language TEXT NOT NULL,
    name TEXT NOT NULL,
    definition TEXT
);
CREATE INDEX IF NOT EXISTS idx_bkp_code_lang ON bkp_entries(code, language);

CREATE TABLE IF NOT EXISTS eccc_entries (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    standard TEXT NOT NULL,
    code TEXT NOT NULL,
    level INTEGER NOT NULL,
    parent_code TEXT,
    name_it TEXT NOT NULL,
    name_de TEXT NOT NULL,
    name_fr TEXT NOT NULL,
    name_en TEXT NOT NULL,
    ref_unit TEXT,
    bkp_hint TEXT,
    UNIQUE(standard, code)
);
CREATE INDEX IF NOT EXISTS idx_eccc_std_code ON eccc_entries(standard, code);
CREATE INDEX IF NOT EXISTS idx_eccc_std_parent ON eccc_entries(standard, parent_code);

CREATE TABLE IF NOT EXISTS cpn_chapters (
    id INTEGER PRIMARY KEY,
    code TEXT NOT NULL,
    edition_year INTEGER NOT NULL,
    version_year INTEGER NOT NULL,
    revision INTEGER NOT NULL DEFAULT 0,
    name TEXT NOT NULL,
    language TEXT NOT NULL,
    installed INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX IF NOT EXISTS idx_cpn_chapters_lookup ON cpn_chapters(code, version_year, language, installed);

CREATE TABLE IF NOT EXISTS cpn_positions (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    chapter_id INTEGER NOT NULL REFERENCES cpn_chapters(id) ON DELETE CASCADE,
    pos_code TEXT NOT NULL,
    pos_formatted TEXT NOT NULL,
    pos_type INTEGER NOT NULL DEFAULT 0,
    is_reserve INTEGER NOT NULL DEFAULT 0,
    unit TEXT,
    search_title TEXT,
    full_text TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_cpn_positions_chapter ON cpn_positions(chapter_id, pos_code);

CREATE VIRTUAL TABLE IF NOT EXISTS cpn_fts USING fts5(
    chapter_code,
    chapter_name,
    pos_formatted,
    search_title,
    full_text,
    language UNINDEXED,
    version_year UNINDEXED,
    edition_year UNINDEXED,
    unit UNINDEXED,
    is_reserve UNINDEXED,
    position_id UNINDEXED,
    tokenize = 'unicode61 remove_diacritics 2'
);

CREATE TABLE IF NOT EXISTS addresses (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    name TEXT NOT NULL,
    address_type TEXT NOT NULL DEFAULT 'client',
    contact_person TEXT,
    street TEXT,
    post_code TEXT,
    place TEXT,
    country TEXT NOT NULL DEFAULT 'CH',
    email TEXT,
    phone TEXT,
    iban TEXT,
    vat_number TEXT,
    created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS projects (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    number TEXT NOT NULL,
    contract_number TEXT,
    name TEXT NOT NULL,
    description TEXT,
    street TEXT,
    house_number TEXT,
    country TEXT NOT NULL DEFAULT 'CH',
    post_code TEXT,
    place TEXT,
    client_address_id INTEGER REFERENCES addresses(id),
    architect_address_id INTEGER REFERENCES addresses(id),
    engineer_address_id INTEGER REFERENCES addresses(id),
    deadline_offer TEXT,
    work_start TEXT,
    status TEXT NOT NULL DEFAULT 'attivo',
    active INTEGER NOT NULL DEFAULT 1,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS documents (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    project_id INTEGER NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    number TEXT NOT NULL,
    doc_type TEXT NOT NULL DEFAULT 'OF',
    title TEXT NOT NULL,
    subject TEXT,
    uuid TEXT NOT NULL,
    date TEXT NOT NULL,
    currency TEXT NOT NULL DEFAULT 'CHF',
    language TEXT NOT NULL DEFAULT 'it',
    gross_total TEXT NOT NULL DEFAULT '0.00',
    net_without_vat TEXT NOT NULL DEFAULT '0.00',
    vat_total TEXT NOT NULL DEFAULT '0.00',
    net_total TEXT NOT NULL DEFAULT '0.00',
    sia451_id TEXT,
    notes TEXT,
    parent_document_id INTEGER REFERENCES documents(id) ON DELETE SET NULL,
    status TEXT NOT NULL DEFAULT 'bozza',
    payment_days INTEGER NOT NULL DEFAULT 30,
    due_date TEXT,
    qr_reference TEXT,
    start_text TEXT,
    end_text TEXT,
    situation_number INTEGER NOT NULL DEFAULT 0,
    retention_pct TEXT NOT NULL DEFAULT '0.00',
    previous_billed_chf TEXT NOT NULL DEFAULT '0.00',
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS document_chapters (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    document_id INTEGER NOT NULL REFERENCES documents(id) ON DELETE CASCADE,
    code TEXT NOT NULL,
    edition_year INTEGER NOT NULL DEFAULT 2026,
    version_year INTEGER NOT NULL DEFAULT 2026,
    name TEXT NOT NULL,
    language TEXT NOT NULL DEFAULT 'it',
    user_defined INTEGER NOT NULL DEFAULT 0,
    sort_order INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE IF NOT EXISTS document_positions (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    document_id INTEGER NOT NULL REFERENCES documents(id) ON DELETE CASCADE,
    chapter_id INTEGER REFERENCES document_chapters(id) ON DELETE SET NULL,
    chapter_code TEXT NOT NULL,
    pos_number TEXT NOT NULL,
    line_type TEXT NOT NULL DEFAULT 'cpn',
    is_reserve INTEGER NOT NULL DEFAULT 0,
    is_alternative INTEGER NOT NULL DEFAULT 0,
    variant_group TEXT,
    description TEXT NOT NULL,
    unit TEXT,
    quantity TEXT NOT NULL DEFAULT '0.000',
    quantity_measured TEXT NOT NULL DEFAULT '0.000',
    unit_price TEXT NOT NULL DEFAULT '0.00',
    amount TEXT NOT NULL DEFAULT '0.00',
    vat_code TEXT NOT NULL DEFAULT '1',
    bkp_code TEXT,
    ecodevis_code TEXT,
    price_type TEXT NOT NULL DEFAULT 'A',
    quantity_type TEXT NOT NULL DEFAULT 'A',
    quantity_contract TEXT NOT NULL DEFAULT '0.000',
    quantity_previous TEXT NOT NULL DEFAULT '0.000',
    remark TEXT,
    sort_order INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX IF NOT EXISTS idx_doc_positions_doc ON document_positions(document_id, sort_order);

CREATE TABLE IF NOT EXISTS measurement_lines (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    position_id INTEGER NOT NULL REFERENCES document_positions(id) ON DELETE CASCADE,
    line_number INTEGER NOT NULL DEFAULT 1,
    formula TEXT NOT NULL,
    operator TEXT NOT NULL DEFAULT '+',
    factor_pct TEXT NOT NULL DEFAULT '100.00',
    quantity TEXT NOT NULL DEFAULT '0.000',
    remark TEXT,
    plan_number TEXT,
    location_code TEXT,
    category_code TEXT
);

CREATE TABLE IF NOT EXISTS conditions (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    document_id INTEGER NOT NULL REFERENCES documents(id) ON DELETE CASCADE,
    level INTEGER NOT NULL,
    reference_level INTEGER NOT NULL DEFAULT 0,
    category TEXT NOT NULL,
    name TEXT NOT NULL,
    operand TEXT NOT NULL DEFAULT '+',
    is_percentage INTEGER NOT NULL DEFAULT 0,
    percentage TEXT NOT NULL DEFAULT '0.000',
    fixed_amount TEXT NOT NULL DEFAULT '0.00',
    computed_amount TEXT NOT NULL DEFAULT '0.00',
    subtotal_after TEXT NOT NULL DEFAULT '0.00',
    vat_code TEXT,
    include_in_total INTEGER NOT NULL DEFAULT 1
);

CREATE TABLE IF NOT EXISTS price_analyses (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    position_id INTEGER NOT NULL REFERENCES document_positions(id) ON DELETE CASCADE,
    salary_hours TEXT NOT NULL DEFAULT '0.000',
    salary_rate_chf TEXT NOT NULL DEFAULT '0.00',
    salary_supplement_pct TEXT NOT NULL DEFAULT '0.00',
    material_cost_chf TEXT NOT NULL DEFAULT '0.00',
    material_supplement_pct TEXT NOT NULL DEFAULT '0.00',
    inventory_cost_chf TEXT NOT NULL DEFAULT '0.00',
    inventory_supplement_pct TEXT NOT NULL DEFAULT '0.00',
    subcontractor_cost_chf TEXT NOT NULL DEFAULT '0.00',
    subcontractor_supplement_pct TEXT NOT NULL DEFAULT '0.00',
    risk_profit_pct TEXT NOT NULL DEFAULT '0.00',
    unit_price_final TEXT NOT NULL DEFAULT '0.00'
);

CREATE TABLE IF NOT EXISTS cost_control_budgets (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    project_id INTEGER NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    bkp_code TEXT NOT NULL,
    description TEXT NOT NULL,
    budget_chf TEXT NOT NULL DEFAULT '0.00',
    awarded_chf TEXT NOT NULL DEFAULT '0.00',
    variations_chf TEXT NOT NULL DEFAULT '0.00',
    billed_chf TEXT NOT NULL DEFAULT '0.00',
    forecast_chf TEXT NOT NULL DEFAULT '0.00'
);

CREATE TABLE IF NOT EXISTS regie_reports (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    project_id INTEGER NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    report_number TEXT NOT NULL,
    work_date TEXT NOT NULL,
    title TEXT NOT NULL,
    description TEXT,
    bkp_code TEXT,
    status TEXT NOT NULL DEFAULT 'aperto',
    invoice_document_id INTEGER REFERENCES documents(id) ON DELETE SET NULL,
    total_chf TEXT NOT NULL DEFAULT '0.00',
    created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS regie_lines (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    report_id INTEGER NOT NULL REFERENCES regie_reports(id) ON DELETE CASCADE,
    category TEXT NOT NULL DEFAULT 'lohn',
    description TEXT NOT NULL,
    worker_or_item TEXT,
    unit TEXT NOT NULL DEFAULT 'h',
    quantity TEXT NOT NULL DEFAULT '0.000',
    unit_rate_chf TEXT NOT NULL DEFAULT '0.00',
    supplement_pct TEXT NOT NULL DEFAULT '0.00',
    amount_chf TEXT NOT NULL DEFAULT '0.00'
);

CREATE TABLE IF NOT EXISTS pdf_takeoff_plans (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    project_id INTEGER NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    file_path TEXT NOT NULL,
    page_number INTEGER NOT NULL DEFAULT 1,
    px_per_meter REAL NOT NULL DEFAULT 50.0,
    created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS pdf_takeoff_measurements (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    plan_id INTEGER NOT NULL REFERENCES pdf_takeoff_plans(id) ON DELETE CASCADE,
    position_id INTEGER REFERENCES document_positions(id) ON DELETE SET NULL,
    kind TEXT NOT NULL,
    label TEXT NOT NULL,
    color TEXT NOT NULL DEFAULT '#2563eb',
    points_json TEXT NOT NULL,
    value TEXT NOT NULL DEFAULT '0.000',
    unit TEXT NOT NULL DEFAULT 'm',
    formula TEXT NOT NULL DEFAULT ''
);

-- ==================== OPEN CATALOG CH & STORE PACKS (SCHEMA V3) ====================
-- Completely separate from CRB/NPK (`cpn_*`) tables so proprietary Exatoshi AG packs,
-- Open Data (CC-BY), and Sponsored Manufacturer Catalogs coexist cleanly with CRB.

CREATE TABLE IF NOT EXISTS open_catalog_packs (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    slug TEXT NOT NULL UNIQUE,
    name TEXT NOT NULL,
    version TEXT NOT NULL,
    publisher TEXT NOT NULL DEFAULT 'Exatoshi AG',
    license TEXT NOT NULL DEFAULT 'Commercial — Exatoshi AG',
    source_type TEXT NOT NULL DEFAULT 'exatoshi_original',
    region TEXT NOT NULL DEFAULT 'CH',
    currency TEXT NOT NULL DEFAULT 'CHF',
    languages_json TEXT NOT NULL DEFAULT '["it","de","fr","en"]',
    is_sponsored INTEGER NOT NULL DEFAULT 0,
    is_paid INTEGER NOT NULL DEFAULT 0,
    attribution_text TEXT NOT NULL DEFAULT '',
    item_count INTEGER NOT NULL DEFAULT 0,
    signature_verified INTEGER NOT NULL DEFAULT 0,
    sha256 TEXT NOT NULL DEFAULT '',
    installed_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS open_catalog_items (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    pack_id INTEGER NOT NULL REFERENCES open_catalog_packs(id) ON DELETE CASCADE,
    pack_slug TEXT NOT NULL,
    mtk_code TEXT NOT NULL,
    trade_group TEXT NOT NULL,
    sub_group TEXT NOT NULL DEFAULT '',
    bkp_code TEXT,
    unit TEXT NOT NULL DEFAULT 'pz',
    title_it TEXT NOT NULL,
    title_de TEXT NOT NULL DEFAULT '',
    title_fr TEXT NOT NULL DEFAULT '',
    title_en TEXT NOT NULL DEFAULT '',
    description_it TEXT NOT NULL DEFAULT '',
    description_de TEXT NOT NULL DEFAULT '',
    description_fr TEXT NOT NULL DEFAULT '',
    description_en TEXT NOT NULL DEFAULT '',
    price_min_chf TEXT NOT NULL DEFAULT '0.00',
    price_median_chf TEXT NOT NULL DEFAULT '0.00',
    price_max_chf TEXT NOT NULL DEFAULT '0.00',
    region_factors_json TEXT NOT NULL DEFAULT '{}',
    labor_hours TEXT NOT NULL DEFAULT '0.000',
    labor_rate_chf TEXT NOT NULL DEFAULT '0.00',
    material_cost_chf TEXT NOT NULL DEFAULT '0.00',
    equipment_cost_chf TEXT NOT NULL DEFAULT '0.00',
    subcontractor_cost_chf TEXT NOT NULL DEFAULT '0.00',
    risk_profit_pct TEXT NOT NULL DEFAULT '0.00',
    manufacturer_name TEXT,
    sku TEXT,
    datasheet_url TEXT,
    quote_url TEXT,
    source_type TEXT NOT NULL DEFAULT 'exatoshi_original',
    license TEXT NOT NULL DEFAULT 'Exatoshi Commercial'
);
CREATE INDEX IF NOT EXISTS idx_open_catalog_items_pack ON open_catalog_items(pack_id, trade_group, mtk_code);
CREATE INDEX IF NOT EXISTS idx_open_catalog_items_slug ON open_catalog_items(pack_slug, mtk_code);

CREATE VIRTUAL TABLE IF NOT EXISTS open_catalog_fts USING fts5(
    mtk_code,
    trade_group,
    sub_group,
    title_it,
    title_de,
    title_fr,
    title_en,
    description_it,
    description_de,
    description_fr,
    description_en,
    manufacturer_name,
    sku,
    pack_slug UNINDEXED,
    unit UNINDEXED,
    item_id UNINDEXED,
    tokenize = 'unicode61 remove_diacritics 2'
);

CREATE TABLE IF NOT EXISTS open_catalog_licenses (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    license_key TEXT NOT NULL UNIQUE,
    pack_slug TEXT NOT NULL,
    email TEXT NOT NULL DEFAULT '',
    plan_type TEXT NOT NULL DEFAULT 'annual',
    status TEXT NOT NULL DEFAULT 'active',
    valid_until TEXT,
    signature_ed25519 TEXT NOT NULL DEFAULT '',
    activated_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_open_catalog_licenses_slug ON open_catalog_licenses(pack_slug, status);
"#;

fn ensure_column(conn: &Connection, table: &str, col: &str, col_def: &str) -> Result<()> {
    let mut stmt = conn.prepare(&format!("PRAGMA table_info(\"{table}\")"))?;
    let exists = stmt
        .query_map([], |r| r.get::<_, String>(1))?
        .filter_map(|r| r.ok())
        .any(|c| c.eq_ignore_ascii_case(col));
    if !exists {
        conn.execute(&format!("ALTER TABLE \"{table}\" ADD COLUMN {col} {col_def}"), [])?;
    }
    Ok(())
}

pub fn init_schema(conn: &Connection) -> Result<()> {
    conn.execute_batch(SCHEMA_V1)?;
    // Non-destructive V1 -> V2 migrations for existing user databases
    ensure_column(conn, "projects", "architect_address_id", "INTEGER REFERENCES addresses(id)")?;
    ensure_column(conn, "projects", "engineer_address_id", "INTEGER REFERENCES addresses(id)")?;
    ensure_column(conn, "projects", "deadline_offer", "TEXT")?;
    ensure_column(conn, "projects", "work_start", "TEXT")?;
    ensure_column(conn, "projects", "status", "TEXT NOT NULL DEFAULT 'attivo'")?;

    ensure_column(conn, "documents", "parent_document_id", "INTEGER REFERENCES documents(id) ON DELETE SET NULL")?;
    ensure_column(conn, "documents", "status", "TEXT NOT NULL DEFAULT 'bozza'")?;
    ensure_column(conn, "documents", "payment_days", "INTEGER NOT NULL DEFAULT 30")?;
    ensure_column(conn, "documents", "due_date", "TEXT")?;
    ensure_column(conn, "documents", "qr_reference", "TEXT")?;
    ensure_column(conn, "documents", "start_text", "TEXT")?;
    ensure_column(conn, "documents", "end_text", "TEXT")?;
    ensure_column(conn, "documents", "situation_number", "INTEGER NOT NULL DEFAULT 0")?;
    ensure_column(conn, "documents", "retention_pct", "TEXT NOT NULL DEFAULT '0.00'")?;
    ensure_column(conn, "documents", "previous_billed_chf", "TEXT NOT NULL DEFAULT '0.00'")?;

    ensure_column(conn, "document_positions", "price_type", "TEXT NOT NULL DEFAULT 'A'")?;
    ensure_column(conn, "document_positions", "quantity_type", "TEXT NOT NULL DEFAULT 'A'")?;
    ensure_column(conn, "document_positions", "quantity_contract", "TEXT NOT NULL DEFAULT '0.000'")?;
    ensure_column(conn, "document_positions", "quantity_previous", "TEXT NOT NULL DEFAULT '0.000'")?;
    ensure_column(conn, "document_positions", "remark", "TEXT")?;
    ensure_column(conn, "document_positions", "eccc_code", "TEXT")?;
    ensure_column(conn, "open_catalog_items", "eccc_code", "TEXT")?;

    crate::eccc::seed_eccc_entries(conn)?;

    conn.execute("INSERT OR IGNORE INTO company_profile (id) VALUES (1)", [])?;
    conn.execute(
        "INSERT OR REPLACE INTO meta(key, value) VALUES ('schema_version', '4')",
        [],
    )?;
    Ok(())
}
