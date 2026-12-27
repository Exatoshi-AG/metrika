use anyhow::{anyhow, Context, Result};
use chrono::Utc;
use ed25519_dalek::{Signature, Verifier, VerifyingKey};
use flate2::read::GzDecoder;
use metrika_core::{DocumentPosition, PriceAnalysisInput};
use rusqlite::params;
use rust_decimal::Decimal;
use rust_decimal_macros::dec;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::io::Read;
use std::path::Path;
use std::str::FromStr;

use crate::repo::MetrikaDb;

/// Official Exatoshi AG Ed25519 public key (32 bytes hex) used to verify
/// `.metrikacat` catalog packs and `MTK-...` license signatures offline.
pub const EXATOSHI_CATALOG_PUBKEY_HEX: &str =
    "b016983a6717471fb0aafa32d90c3ea8f2ef90c3c8ce60cec758633da193a6eb";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OpenCatalogPack {
    pub id: i64,
    pub slug: String,
    pub name: String,
    pub version: String,
    pub publisher: String,
    pub license: String,
    pub source_type: String,
    pub region: String,
    pub currency: String,
    pub languages: Vec<String>,
    pub is_sponsored: bool,
    pub is_paid: bool,
    pub attribution_text: String,
    pub item_count: i64,
    pub signature_verified: bool,
    pub sha256: String,
    pub installed_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OpenCatalogItem {
    pub id: i64,
    pub pack_id: i64,
    pub pack_slug: String,
    pub currency: String,
    pub mtk_code: String,
    pub trade_group: String,
    pub sub_group: String,
    pub bkp_code: Option<String>,
    pub eccc_code: Option<String>,
    pub unit: String,
    pub title_it: String,
    pub title_de: String,
    pub title_fr: String,
    pub title_en: String,
    pub description_it: String,
    pub description_de: String,
    pub description_fr: String,
    pub description_en: String,
    pub price_min_chf: String,
    pub price_median_chf: String,
    pub price_max_chf: String,
    pub region_factors: HashMap<String, f64>,
    pub labor_hours: String,
    pub labor_rate_chf: String,
    pub material_cost_chf: String,
    pub equipment_cost_chf: String,
    pub subcontractor_cost_chf: String,
    pub risk_profit_pct: String,
    pub manufacturer_name: Option<String>,
    pub sku: Option<String>,
    pub datasheet_url: Option<String>,
    pub quote_url: Option<String>,
    pub source_type: String,
    pub license: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OpenCatalogLicense {
    pub id: i64,
    pub license_key: String,
    pub pack_slug: String,
    pub email: String,
    pub plan_type: String,
    pub status: String,
    pub valid_until: Option<String>,
    pub signature_ed25519: String,
    pub activated_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OpenCatalogTradeGroup {
    pub trade_group: String,
    pub item_count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OpenCatalogInstallReport {
    pub pack: OpenCatalogPack,
    pub items_installed: usize,
    pub signature_verified: bool,
    pub sha256: String,
    pub elapsed_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OpenCatalogInsertResult {
    pub position: DocumentPosition,
    pub kalkulation_saved: bool,
    pub chapter_code: String,
    pub computed_unit_price: String,
    pub currency: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MetrikaCatEnvelope {
    pub format: String,
    pub payload_raw: String,
    pub payload_sha256: String,
    #[serde(default)]
    pub signature_ed25519: String,
    #[serde(default)]
    pub signing_pubkey: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MetrikaCatPayload {
    pub pack: MetrikaCatPackMeta,
    pub items: Vec<MetrikaCatItemInput>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MetrikaCatPackMeta {
    pub slug: String,
    pub name: String,
    pub version: String,
    #[serde(default = "default_publisher")]
    pub publisher: String,
    #[serde(default = "default_license")]
    pub license: String,
    #[serde(default = "default_source_type")]
    pub source_type: String,
    #[serde(default = "default_region")]
    pub region: String,
    #[serde(default = "default_currency")]
    pub currency: String,
    #[serde(default = "default_languages")]
    pub languages: Vec<String>,
    #[serde(default)]
    pub is_sponsored: bool,
    #[serde(default)]
    pub is_paid: bool,
    #[serde(default)]
    pub attribution_text: String,
    #[serde(default)]
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MetrikaCatItemInput {
    pub mtk_code: String,
    pub trade_group: String,
    #[serde(default)]
    pub sub_group: String,
    #[serde(default)]
    pub bkp_code: Option<String>,
    #[serde(default)]
    pub eccc_code: Option<String>,
    #[serde(default = "default_unit")]
    pub unit: String,
    pub title_it: String,
    #[serde(default)]
    pub title_de: String,
    #[serde(default)]
    pub title_fr: String,
    #[serde(default)]
    pub title_en: String,
    #[serde(default)]
    pub description_it: String,
    #[serde(default)]
    pub description_de: String,
    #[serde(default)]
    pub description_fr: String,
    #[serde(default)]
    pub description_en: String,
    #[serde(default = "default_zero_2")]
    pub price_min_chf: String,
    #[serde(default = "default_zero_2")]
    pub price_median_chf: String,
    #[serde(default = "default_zero_2")]
    pub price_max_chf: String,
    #[serde(default)]
    pub region_factors: HashMap<String, f64>,
    #[serde(default = "default_zero_3")]
    pub labor_hours: String,
    #[serde(default = "default_zero_2")]
    pub labor_rate_chf: String,
    #[serde(default = "default_zero_2")]
    pub material_cost_chf: String,
    #[serde(default = "default_zero_2")]
    pub equipment_cost_chf: String,
    #[serde(default = "default_zero_2")]
    pub subcontractor_cost_chf: String,
    #[serde(default = "default_zero_2")]
    pub risk_profit_pct: String,
    #[serde(default)]
    pub manufacturer_name: Option<String>,
    #[serde(default)]
    pub sku: Option<String>,
    #[serde(default)]
    pub datasheet_url: Option<String>,
    #[serde(default)]
    pub quote_url: Option<String>,
    #[serde(default = "default_source_type")]
    pub source_type: String,
    #[serde(default = "default_license")]
    pub license: String,
}

fn default_publisher() -> String {
    "Exatoshi AG".into()
}
fn default_license() -> String {
    "Commercial — Exatoshi AG".into()
}
fn default_source_type() -> String {
    "exatoshi_original".into()
}
fn default_region() -> String {
    "CH".into()
}
fn default_currency() -> String {
    "CHF".into()
}
fn default_languages() -> Vec<String> {
    vec!["it".into(), "de".into(), "fr".into(), "en".into()]
}
fn default_unit() -> String {
    "pz".into()
}
fn default_zero_2() -> String {
    "0.00".into()
}
fn default_zero_3() -> String {
    "0.000".into()
}

fn now_iso() -> String {
    Utc::now().to_rfc3339()
}

fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hex::encode(hasher.finalize())
}

/// Verifies an Ed25519 signature (hex-encoded 64 bytes) against a hex-encoded 32-byte public key.
pub fn verify_ed25519_hex(message: &[u8], sig_hex: &str, pubkey_hex: &str) -> Result<bool> {
    let pk_bytes = hex::decode(pubkey_hex.trim()).context("Invalid Ed25519 pubkey hex")?;
    let sig_bytes = hex::decode(sig_hex.trim()).context("Invalid Ed25519 signature hex")?;
    let pk_arr: [u8; 32] = pk_bytes
        .try_into()
        .map_err(|_| anyhow!("Ed25519 pubkey must be 32 bytes"))?;
    let sig_arr: [u8; 64] = sig_bytes
        .try_into()
        .map_err(|_| anyhow!("Ed25519 signature must be 64 bytes"))?;
    let vk = VerifyingKey::from_bytes(&pk_arr).context("Malformed Ed25519 verifying key")?;
    let sig = Signature::from_bytes(&sig_arr);
    Ok(vk.verify(message, &sig).is_ok())
}

fn decode_metrikacat_bytes(raw: &[u8]) -> Result<MetrikaCatEnvelope> {
    let json_text = if raw.len() >= 2 && raw[0] == 0x1f && raw[1] == 0x8b {
        let mut decoder = GzDecoder::new(raw);
        let mut out = String::new();
        decoder
            .read_to_string(&mut out)
            .context("Failed to decompress gzip .metrikacat package")?;
        out
    } else {
        String::from_utf8(raw.to_vec()).context(".metrikacat must be gzip or UTF-8 JSON")?
    };
    let env: MetrikaCatEnvelope =
        serde_json::from_str(&json_text).context("Invalid .metrikacat envelope JSON")?;
    if env.format != "metrikacat-v1" {
        return Err(anyhow!("Unsupported .metrikacat format: {}", env.format));
    }
    Ok(env)
}

fn sanitize_fts_query(q: &str) -> String {
    let tokens: Vec<String> = q
        .split(|c: char| !c.is_alphanumeric() && c != '-' && c != '.')
        .map(|t| t.trim())
        .filter(|t| t.len() >= 2)
        .map(|t| {
            let safe = t.replace('"', "");
            if safe.contains('-') || safe.contains('.') {
                format!("\"{safe}\"*")
            } else {
                format!("{safe}*")
            }
        })
        .collect();
    tokens.join(" ")
}

fn extract_chapter_code(trade_group: &str, mtk_code: &str) -> String {
    // Derive clean short chapter code like "MTK-03" or prefix before '.' from mtk_code
    if let Some(prefix) = mtk_code.split('.').next() {
        let p = prefix.trim();
        if !p.is_empty() && p.len() <= 16 {
            return p.to_string();
        }
    }
    let digits: String = trade_group.chars().take_while(|c| c.is_ascii_digit()).collect();
    if !digits.is_empty() {
        format!("MTK-{digits}")
    } else {
        "MTK".to_string()
    }
}

fn dec_or_zero(s: &str) -> Decimal {
    Decimal::from_str(s.trim().replace(',', ".").as_str()).unwrap_or(Decimal::ZERO)
}

impl OpenCatalogItem {
    pub fn localized_title(&self, lang: &str) -> &str {
        let cand = match lang.to_lowercase().as_str() {
            "de" => self.title_de.as_str(),
            "fr" => self.title_fr.as_str(),
            "en" => self.title_en.as_str(),
            _ => self.title_it.as_str(),
        };
        if !cand.trim().is_empty() {
            cand
        } else {
            &self.title_it
        }
    }

    pub fn localized_description(&self, lang: &str) -> &str {
        let cand = match lang.to_lowercase().as_str() {
            "de" => self.description_de.as_str(),
            "fr" => self.description_fr.as_str(),
            "en" => self.description_en.as_str(),
            _ => self.description_it.as_str(),
        };
        if !cand.trim().is_empty() {
            cand
        } else {
            &self.description_it
        }
    }
}

impl MetrikaDb {
    /// Installs or upgrades a `.metrikacat` package atomically (pack + items + FTS5).
    /// When `require_official_signature` is true (e.g. Store downloads), verifies that
    /// the payload is signed with `EXATOSHI_CATALOG_PUBKEY_HEX`.
    pub fn install_metrikacat_bytes(
        &mut self,
        actor: &str,
        raw_bytes: &[u8],
        require_official_signature: bool,
    ) -> Result<OpenCatalogInstallReport> {
        self.install_metrikacat_bytes_with_pubkey(
            actor,
            raw_bytes,
            require_official_signature,
            EXATOSHI_CATALOG_PUBKEY_HEX,
        )
    }

    pub fn install_metrikacat_bytes_with_pubkey(
        &mut self,
        actor: &str,
        raw_bytes: &[u8],
        require_official_signature: bool,
        trusted_pubkey_hex: &str,
    ) -> Result<OpenCatalogInstallReport> {
        let t0 = std::time::Instant::now();
        let file_sha256 = sha256_hex(raw_bytes);
        let env = decode_metrikacat_bytes(raw_bytes)?;

        // 1. Verify payload SHA-256 integrity
        let computed_payload_sha = sha256_hex(env.payload_raw.as_bytes());
        if !computed_payload_sha.eq_ignore_ascii_case(env.payload_sha256.trim()) {
            return Err(anyhow!(
                "Integrità .metrikacat compromessa: SHA-256 payload non corrispondente"
            ));
        }

        // 2. Parse payload
        let payload: MetrikaCatPayload =
            serde_json::from_str(&env.payload_raw).context("Invalid .metrikacat payload JSON")?;
        let slug = payload.pack.slug.trim();
        if slug.is_empty() {
            return Err(anyhow!("Pack slug mancante in .metrikacat"));
        }

        // 3. Verify Ed25519 signature over "{payload_sha256}:{slug}:{version}"
        let sig_msg = format!(
            "{}:{}:{}",
            computed_payload_sha,
            slug,
            payload.pack.version.trim()
        );
        let signature_verified = if !env.signature_ed25519.trim().is_empty() {
            verify_ed25519_hex(sig_msg.as_bytes(), &env.signature_ed25519, trusted_pubkey_hex)
                .unwrap_or(false)
        } else {
            false
        };

        if require_official_signature && !signature_verified {
            return Err(anyhow!(
                "Firma digitale Ed25519 Exatoshi AG non valida o mancante per il pacchetto '{slug}'"
            ));
        }

        let now = now_iso();
        let updated_at = if payload.pack.updated_at.trim().is_empty() {
            now.clone()
        } else {
            payload.pack.updated_at.clone()
        };
        let langs_json = serde_json::to_string(&payload.pack.languages)?;
        let item_count = payload.items.len() as i64;

        let tx = self.conn.transaction()?;

        // Remove previous version of this pack (if upgrading)
        tx.execute("DELETE FROM open_catalog_fts WHERE pack_slug = ?1", [slug])?;
        tx.execute("DELETE FROM open_catalog_packs WHERE slug = ?1", [slug])?;

        tx.execute(
            "INSERT INTO open_catalog_packs (
                slug, name, version, publisher, license, source_type, region, currency,
                languages_json, is_sponsored, is_paid, attribution_text, item_count,
                signature_verified, sha256, installed_at, updated_at
             ) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17)",
            params![
                slug,
                payload.pack.name,
                payload.pack.version,
                payload.pack.publisher,
                payload.pack.license,
                payload.pack.source_type,
                payload.pack.region,
                payload.pack.currency,
                langs_json,
                if payload.pack.is_sponsored { 1 } else { 0 },
                if payload.pack.is_paid { 1 } else { 0 },
                payload.pack.attribution_text,
                item_count,
                if signature_verified { 1 } else { 0 },
                file_sha256,
                now,
                updated_at,
            ],
        )?;
        let pack_id = tx.last_insert_rowid();

        {
            let mut ins_item = tx.prepare(
                "INSERT INTO open_catalog_items (
                    pack_id, pack_slug, mtk_code, trade_group, sub_group, bkp_code, unit,
                    title_it, title_de, title_fr, title_en,
                    description_it, description_de, description_fr, description_en,
                    price_min_chf, price_median_chf, price_max_chf, region_factors_json,
                    labor_hours, labor_rate_chf, material_cost_chf, equipment_cost_chf,
                    subcontractor_cost_chf, risk_profit_pct,
                    manufacturer_name, sku, datasheet_url, quote_url, source_type, license, eccc_code
                 ) VALUES (
                    ?1,?2,?3,?4,?5,?6,?7,
                    ?8,?9,?10,?11,
                    ?12,?13,?14,?15,
                    ?16,?17,?18,?19,
                    ?20,?21,?22,?23,
                    ?24,?25,
                    ?26,?27,?28,?29,?30,?31,?32
                 )",
            )?;
            let mut ins_fts = tx.prepare(
                "INSERT INTO open_catalog_fts (
                    mtk_code, trade_group, sub_group,
                    title_it, title_de, title_fr, title_en,
                    description_it, description_de, description_fr, description_en,
                    manufacturer_name, sku, pack_slug, unit, item_id
                 ) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16)",
            )?;

            for item in &payload.items {
                let rf_json = serde_json::to_string(&item.region_factors)?;
                ins_item.execute(params![
                    pack_id,
                    slug,
                    item.mtk_code,
                    item.trade_group,
                    item.sub_group,
                    item.bkp_code,
                    item.unit,
                    item.title_it,
                    item.title_de,
                    item.title_fr,
                    item.title_en,
                    item.description_it,
                    item.description_de,
                    item.description_fr,
                    item.description_en,
                    item.price_min_chf,
                    item.price_median_chf,
                    item.price_max_chf,
                    rf_json,
                    item.labor_hours,
                    item.labor_rate_chf,
                    item.material_cost_chf,
                    item.equipment_cost_chf,
                    item.subcontractor_cost_chf,
                    item.risk_profit_pct,
                    item.manufacturer_name,
                    item.sku,
                    item.datasheet_url,
                    item.quote_url,
                    item.source_type,
                    item.license,
                    item.eccc_code,
                ])?;
                let item_id = tx.last_insert_rowid();
                ins_fts.execute(params![
                    item.mtk_code,
                    item.trade_group,
                    item.sub_group,
                    item.title_it,
                    item.title_de,
                    item.title_fr,
                    item.title_en,
                    item.description_it,
                    item.description_de,
                    item.description_fr,
                    item.description_en,
                    item.manufacturer_name.as_deref().unwrap_or(""),
                    item.sku.as_deref().unwrap_or(""),
                    slug,
                    item.unit,
                    item_id,
                ])?;
            }
        }

        tx.commit()?;

        self.log_command(
            actor,
            "open_catalog_install",
            "open_catalog_pack",
            Some(pack_id),
            &format!(
                "Installed OpenCatalog pack '{}' v{} ({} items, sig={})",
                slug, payload.pack.version, payload.items.len(), signature_verified
            ),
            None,
        )?;

        let pack = self
            .list_open_catalog_packs()?
            .into_iter()
            .find(|p| p.slug == slug)
            .ok_or_else(|| anyhow!("Pack just installed not found"))?;

        Ok(OpenCatalogInstallReport {
            pack,
            items_installed: payload.items.len(),
            signature_verified,
            sha256: file_sha256,
            elapsed_ms: t0.elapsed().as_millis() as u64,
        })
    }

    pub fn install_metrikacat_file(
        &mut self,
        actor: &str,
        path: &Path,
        require_official_signature: bool,
    ) -> Result<OpenCatalogInstallReport> {
        let bytes = std::fs::read(path)
            .with_context(|| format!("Cannot read .metrikacat file: {}", path.display()))?;
        self.install_metrikacat_bytes(actor, &bytes, require_official_signature)
    }

    pub fn list_open_catalog_packs(&self) -> Result<Vec<OpenCatalogPack>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, slug, name, version, publisher, license, source_type, region, currency,
                    languages_json, is_sponsored, is_paid, attribution_text, item_count,
                    signature_verified, sha256, installed_at, updated_at
             FROM open_catalog_packs
             ORDER BY is_paid DESC, name ASC",
        )?;
        let rows = stmt.query_map([], |r| {
            let langs_raw: String = r.get(9)?;
            let languages: Vec<String> =
                serde_json::from_str(&langs_raw).unwrap_or_else(|_| vec!["it".into()]);
            Ok(OpenCatalogPack {
                id: r.get(0)?,
                slug: r.get(1)?,
                name: r.get(2)?,
                version: r.get(3)?,
                publisher: r.get(4)?,
                license: r.get(5)?,
                source_type: r.get(6)?,
                region: r.get(7)?,
                currency: r.get(8)?,
                languages,
                is_sponsored: r.get::<_, i64>(10)? != 0,
                is_paid: r.get::<_, i64>(11)? != 0,
                attribution_text: r.get(12)?,
                item_count: r.get(13)?,
                signature_verified: r.get::<_, i64>(14)? != 0,
                sha256: r.get(15)?,
                installed_at: r.get(16)?,
                updated_at: r.get(17)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    pub fn list_open_catalog_trade_groups(
        &self,
        pack_slug: Option<&str>,
    ) -> Result<Vec<OpenCatalogTradeGroup>> {
        let mut out = Vec::new();
        if let Some(slug) = pack_slug.filter(|s| !s.trim().is_empty()) {
            let mut stmt = self.conn.prepare(
                "SELECT trade_group, COUNT(*) FROM open_catalog_items
                 WHERE pack_slug = ?1
                 GROUP BY trade_group
                 ORDER BY trade_group ASC",
            )?;
            let rows = stmt.query_map([slug], |r| {
                Ok(OpenCatalogTradeGroup {
                    trade_group: r.get(0)?,
                    item_count: r.get(1)?,
                })
            })?;
            for row in rows {
                out.push(row?);
            }
        } else {
            let mut stmt = self.conn.prepare(
                "SELECT trade_group, COUNT(*) FROM open_catalog_items
                 GROUP BY trade_group
                 ORDER BY trade_group ASC",
            )?;
            let rows = stmt.query_map([], |r| {
                Ok(OpenCatalogTradeGroup {
                    trade_group: r.get(0)?,
                    item_count: r.get(1)?,
                })
            })?;
            for row in rows {
                out.push(row?);
            }
        }
        Ok(out)
    }

    fn map_open_item_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<OpenCatalogItem> {
        let rf_raw: String = r.get(19)?;
        let region_factors: HashMap<String, f64> =
            serde_json::from_str(&rf_raw).unwrap_or_default();
        Ok(OpenCatalogItem {
            id: r.get(0)?,
            pack_id: r.get(1)?,
            pack_slug: r.get(2)?,
            currency: r.get(3)?,
            mtk_code: r.get(4)?,
            trade_group: r.get(5)?,
            sub_group: r.get(6)?,
            bkp_code: r.get(7)?,
            eccc_code: r.get(33)?,
            unit: r.get(8)?,
            title_it: r.get(9)?,
            title_de: r.get(10)?,
            title_fr: r.get(11)?,
            title_en: r.get(12)?,
            description_it: r.get(13)?,
            description_de: r.get(14)?,
            description_fr: r.get(15)?,
            description_en: r.get(16)?,
            price_min_chf: r.get(17)?,
            price_median_chf: r.get(18)?,
            price_max_chf: r.get(20)?,
            region_factors,
            labor_hours: r.get(21)?,
            labor_rate_chf: r.get(22)?,
            material_cost_chf: r.get(23)?,
            equipment_cost_chf: r.get(24)?,
            subcontractor_cost_chf: r.get(25)?,
            risk_profit_pct: r.get(26)?,
            manufacturer_name: r.get(27)?,
            sku: r.get(28)?,
            datasheet_url: r.get(29)?,
            quote_url: r.get(30)?,
            source_type: r.get(31)?,
            license: r.get(32)?,
        })
    }

    pub fn search_open_catalog(
        &self,
        query: Option<&str>,
        pack_slug: Option<&str>,
        trade_group: Option<&str>,
        limit: i64,
    ) -> Result<Vec<OpenCatalogItem>> {
        let lim = limit.clamp(1, 300);
        let q_trimmed = query.unwrap_or("").trim();
        let slug_opt = pack_slug.map(|s| s.trim()).filter(|s| !s.is_empty());
        let trade_opt = trade_group.map(|s| s.trim()).filter(|s| !s.is_empty());

        const COLS: &str = "i.id, i.pack_id, i.pack_slug, COALESCE(p.currency, 'CHF'), i.mtk_code, i.trade_group, i.sub_group, i.bkp_code, i.unit,
            i.title_it, i.title_de, i.title_fr, i.title_en,
            i.description_it, i.description_de, i.description_fr, i.description_en,
            i.price_min_chf, i.price_median_chf, i.region_factors_json, i.price_max_chf,
            i.labor_hours, i.labor_rate_chf, i.material_cost_chf, i.equipment_cost_chf,
            i.subcontractor_cost_chf, i.risk_profit_pct,
            i.manufacturer_name, i.sku, i.datasheet_url, i.quote_url, i.source_type, i.license, i.eccc_code";

        if !q_trimmed.is_empty() {
            let fts_q = sanitize_fts_query(q_trimmed);
            if !fts_q.is_empty() {
                let mut sql = format!(
                    "SELECT {COLS}
                     FROM open_catalog_fts f
                     JOIN open_catalog_items i ON i.id = CAST(f.item_id AS INTEGER)
                     LEFT JOIN open_catalog_packs p ON p.id = i.pack_id
                     WHERE open_catalog_fts MATCH ?1"
                );
                let mut binds: Vec<String> = vec![fts_q];
                if let Some(slug) = slug_opt {
                    binds.push(slug.to_string());
                    sql.push_str(&format!(" AND i.pack_slug = ?{}", binds.len()));
                }
                if let Some(tg) = trade_opt {
                    binds.push(tg.to_string());
                    sql.push_str(&format!(" AND i.trade_group = ?{}", binds.len()));
                }
                sql.push_str(&format!(" ORDER BY bm25(open_catalog_fts) LIMIT {lim}"));
                let mut stmt = self.conn.prepare(&sql)?;
                let rows = stmt.query_map(rusqlite::params_from_iter(binds.iter()), Self::map_open_item_row)?;
                let hits = rows.collect::<rusqlite::Result<Vec<_>>>()?;
                if !hits.is_empty() {
                    return Ok(hits);
                }
            }
            // Fallback LIKE search (e.g., exact code fragments)
            let like = format!("%{q_trimmed}%");
            let mut sql = format!(
                "SELECT {COLS} FROM open_catalog_items i
                 LEFT JOIN open_catalog_packs p ON p.id = i.pack_id
                 WHERE (i.mtk_code LIKE ?1 OR i.title_it LIKE ?1 OR i.title_de LIKE ?1
                        OR i.title_fr LIKE ?1 OR i.title_en LIKE ?1 OR i.description_it LIKE ?1
                        OR IFNULL(i.manufacturer_name,'') LIKE ?1 OR IFNULL(i.sku,'') LIKE ?1)"
            );
            let mut binds: Vec<String> = vec![like];
            if let Some(slug) = slug_opt {
                binds.push(slug.to_string());
                sql.push_str(&format!(" AND i.pack_slug = ?{}", binds.len()));
            }
            if let Some(tg) = trade_opt {
                binds.push(tg.to_string());
                sql.push_str(&format!(" AND i.trade_group = ?{}", binds.len()));
            }
            sql.push_str(&format!(" ORDER BY i.mtk_code ASC LIMIT {lim}"));
            let mut stmt = self.conn.prepare(&sql)?;
            let rows = stmt.query_map(rusqlite::params_from_iter(binds.iter()), Self::map_open_item_row)?;
            return Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?);
        }

        // Browse mode (no query)
        let mut sql = format!(
            "SELECT {COLS} FROM open_catalog_items i
             LEFT JOIN open_catalog_packs p ON p.id = i.pack_id
             WHERE 1=1"
        );
        let mut binds: Vec<String> = Vec::new();
        if let Some(slug) = slug_opt {
            binds.push(slug.to_string());
            sql.push_str(&format!(" AND i.pack_slug = ?{}", binds.len()));
        }
        if let Some(tg) = trade_opt {
            binds.push(tg.to_string());
            sql.push_str(&format!(" AND i.trade_group = ?{}", binds.len()));
        }
        sql.push_str(&format!(" ORDER BY i.trade_group ASC, i.mtk_code ASC LIMIT {lim}"));
        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt.query_map(rusqlite::params_from_iter(binds.iter()), Self::map_open_item_row)?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    pub fn get_open_catalog_item(&self, item_id: i64) -> Result<Option<OpenCatalogItem>> {
        let mut stmt = self.conn.prepare(
            "SELECT i.id, i.pack_id, i.pack_slug, COALESCE(p.currency, 'CHF'), i.mtk_code, i.trade_group, i.sub_group, i.bkp_code, i.unit,
                    i.title_it, i.title_de, i.title_fr, i.title_en,
                    i.description_it, i.description_de, i.description_fr, i.description_en,
                    i.price_min_chf, i.price_median_chf, i.region_factors_json, i.price_max_chf,
                    i.labor_hours, i.labor_rate_chf, i.material_cost_chf, i.equipment_cost_chf,
                    i.subcontractor_cost_chf, i.risk_profit_pct,
                    i.manufacturer_name, i.sku, i.datasheet_url, i.quote_url, i.source_type, i.license, i.eccc_code
             FROM open_catalog_items i
             LEFT JOIN open_catalog_packs p ON p.id = i.pack_id
             WHERE i.id = ?1",
        )?;
        let mut rows = stmt.query_map([item_id], Self::map_open_item_row)?;
        if let Some(r) = rows.next() {
            Ok(Some(r?))
        } else {
            Ok(None)
        }
    }

    pub fn delete_open_catalog_pack(&mut self, actor: &str, pack_slug: &str) -> Result<bool> {
        let tx = self.conn.transaction()?;
        tx.execute("DELETE FROM open_catalog_fts WHERE pack_slug = ?1", [pack_slug])?;
        let deleted = tx.execute("DELETE FROM open_catalog_packs WHERE slug = ?1", [pack_slug])?;
        tx.commit()?;
        if deleted > 0 {
            self.log_command(
                actor,
                "open_catalog_delete",
                "open_catalog_pack",
                None,
                &format!("Removed OpenCatalog pack '{pack_slug}'"),
                None,
            )?;
        }
        Ok(deleted > 0)
    }

    /// Inserts an OpenCatalog item into a document, creating/reusing its chapter,
    /// applying optional regional factor & price tier (`min`/`median`/`max`/`zero`),
    /// and auto-populating 4-element `price_analyses` (*Kalkulation*) when present.
    #[allow(clippy::too_many_arguments)]
    pub fn add_open_catalog_item_to_document(
        &self,
        actor: &str,
        document_id: i64,
        item_id: i64,
        lang: &str,
        price_tier: &str,
        region_code: Option<&str>,
        quantity: Decimal,
        custom_unit_price: Option<Decimal>,
    ) -> Result<OpenCatalogInsertResult> {
        let item = self
            .get_open_catalog_item(item_id)?
            .ok_or_else(|| anyhow!("Voce OpenCatalog id={item_id} non trovata"))?;

        let doc_currency: String = self
            .conn
            .query_row(
                "SELECT COALESCE(currency, 'CHF') FROM documents WHERE id = ?1",
                [document_id],
                |r| r.get(0),
            )
            .with_context(|| format!("Documento id={document_id} non trovato"))?;
        let pack_cur = item.currency.trim().to_ascii_uppercase();
        let doc_cur = doc_currency.trim().to_ascii_uppercase();
        if pack_cur != doc_cur && custom_unit_price.is_none() {
            return Err(anyhow!(
                "Valuta incompatibile: il pacchetto '{}' è in {pack_cur}, mentre il documento è in {doc_cur}. Specifica un prezzo unitario convertito manualmente oppure usa un documento in {pack_cur}.",
                item.pack_slug
            ));
        }

        let chapter_code = extract_chapter_code(&item.trade_group, &item.mtk_code);

        // Ensure chapter exists in document
        let existing_ch: Option<i64> = self
            .conn
            .query_row(
                "SELECT id FROM document_chapters WHERE document_id = ?1 AND code = ?2 LIMIT 1",
                params![document_id, chapter_code],
                |r| r.get(0),
            )
            .ok();
        if existing_ch.is_none() {
            let max_order: i32 = self
                .conn
                .query_row(
                    "SELECT COALESCE(MAX(sort_order), 0) FROM document_chapters WHERE document_id = ?1",
                    [document_id],
                    |r| r.get(0),
                )
                .unwrap_or(0);
            self.conn.execute(
                "INSERT INTO document_chapters (document_id, code, edition_year, version_year, name, language, user_defined, sort_order)
                 VALUES (?1, ?2, 2026, 2026, ?3, ?4, 1, ?5)",
                params![document_id, chapter_code, item.trade_group, lang, max_order + 1],
            )?;
        }

        // Compute regional multiplier
        let region_mult = region_code
            .and_then(|rc| item.region_factors.get(&rc.trim().to_uppercase()))
            .copied()
            .unwrap_or(1.0);
        let mult_dec = Decimal::from_str(&format!("{region_mult:.4}")).unwrap_or(dec!(1));

        let base_price = match price_tier.to_lowercase().as_str() {
            "min" => dec_or_zero(&item.price_min_chf),
            "max" => dec_or_zero(&item.price_max_chf),
            "zero" => Decimal::ZERO,
            _ => dec_or_zero(&item.price_median_chf),
        };
        let unit_price = custom_unit_price
            .unwrap_or_else(|| (base_price * mult_dec).round_dp(2));

        let title = item.localized_title(lang).trim();
        let desc = item.localized_description(lang).trim();
        let full_desc = if desc.is_empty() {
            title.to_string()
        } else {
            format!("{title}\n{desc}")
        };

        let pos = self.add_position(
            actor,
            document_id,
            &chapter_code,
            &item.mtk_code,
            "open_catalog",
            false,
            &full_desc,
            Some(&item.unit),
            quantity,
            unit_price,
            item.bkp_code.as_deref(),
        )?;

        // Tag provenance remark
        let mut remark_parts = vec![format!("Pack: {}", item.pack_slug)];
        if let Some(rc) = region_code.filter(|s| !s.trim().is_empty()) {
            remark_parts.push(format!("Regione: {}", rc.trim().to_uppercase()));
        }
        if let Some(mfr) = item.manufacturer_name.as_deref().filter(|s| !s.trim().is_empty()) {
            remark_parts.push(format!("Produttore: {mfr}"));
        }
        if let Some(sku) = item.sku.as_deref().filter(|s| !s.trim().is_empty()) {
            remark_parts.push(format!("SKU: {sku}"));
        }
        self.conn.execute(
            "UPDATE document_positions SET remark = ?1 WHERE id = ?2",
            params![remark_parts.join(" · "), pos.id],
        )?;
        if let Some(ec) = item.eccc_code.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            let norm = ec.to_ascii_uppercase();
            let valid: i64 = self
                .conn
                .query_row(
                    "SELECT COUNT(*) FROM eccc_entries WHERE UPPER(code) = ?1",
                    [&norm],
                    |r| r.get(0),
                )
                .unwrap_or(0);
            if valid > 0 {
                self.conn.execute(
                    "UPDATE document_positions SET eccc_code = ?1 WHERE id = ?2",
                    params![norm, pos.id],
                )?;
            }
        }

        // Auto-populate 4-element Kalkulation if analytical data is present
        let lh = dec_or_zero(&item.labor_hours);
        let lr = dec_or_zero(&item.labor_rate_chf);
        let mc = dec_or_zero(&item.material_cost_chf);
        let ec = dec_or_zero(&item.equipment_cost_chf);
        let sc = dec_or_zero(&item.subcontractor_cost_chf);
        let rp = dec_or_zero(&item.risk_profit_pct);

        let mut kalkulation_saved = false;
        if lh > Decimal::ZERO || mc > Decimal::ZERO || ec > Decimal::ZERO || sc > Decimal::ZERO {
            let input = PriceAnalysisInput {
                salary_hours: lh,
                salary_rate_chf: (lr * mult_dec).round_dp(2),
                salary_supplement_pct: Decimal::ZERO,
                material_cost_chf: (mc * mult_dec).round_dp(2),
                material_supplement_pct: Decimal::ZERO,
                inventory_cost_chf: (ec * mult_dec).round_dp(2),
                inventory_supplement_pct: Decimal::ZERO,
                subcontractor_cost_chf: (sc * mult_dec).round_dp(2),
                subcontractor_supplement_pct: Decimal::ZERO,
                risk_profit_pct: rp,
                apply_swiss_rounding: true,
            };
            // Save Kalkulation without overwriting chosen tier price unless tier == "kalk"
            let apply_to_pos = price_tier.eq_ignore_ascii_case("kalk");
            self.save_price_analysis(actor, pos.id, &input, apply_to_pos)?;
            kalkulation_saved = true;
        }

        let updated_pos = self
            .get_full_document(document_id)?
            .positions
            .into_iter()
            .find(|p| p.id == pos.id)
            .unwrap_or(pos);
        Ok(OpenCatalogInsertResult {
            computed_unit_price: format!("{:.2}", updated_pos.unit_price),
            currency: doc_cur,
            position: updated_pos,
            kalkulation_saved,
            chapter_code,
        })
    }

    pub fn upsert_open_catalog_license(
        &self,
        license_key: &str,
        pack_slug: &str,
        email: &str,
        plan_type: &str,
        status: &str,
        valid_until: Option<&str>,
        signature_ed25519: &str,
    ) -> Result<()> {
        let now = now_iso();
        self.conn.execute(
            "INSERT INTO open_catalog_licenses (
                license_key, pack_slug, email, plan_type, status, valid_until, signature_ed25519, activated_at, updated_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?8)
             ON CONFLICT(license_key) DO UPDATE SET
                pack_slug = excluded.pack_slug,
                email = excluded.email,
                plan_type = excluded.plan_type,
                status = excluded.status,
                valid_until = excluded.valid_until,
                signature_ed25519 = excluded.signature_ed25519,
                updated_at = excluded.updated_at",
            params![
                license_key.trim(),
                pack_slug.trim(),
                email.trim(),
                plan_type.trim(),
                status.trim(),
                valid_until,
                signature_ed25519.trim(),
                now,
            ],
        )?;
        Ok(())
    }

    pub fn list_open_catalog_licenses(&self) -> Result<Vec<OpenCatalogLicense>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, license_key, pack_slug, email, plan_type, status, valid_until,
                    signature_ed25519, activated_at, updated_at
             FROM open_catalog_licenses
             ORDER BY updated_at DESC",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(OpenCatalogLicense {
                id: r.get(0)?,
                license_key: r.get(1)?,
                pack_slug: r.get(2)?,
                email: r.get(3)?,
                plan_type: r.get(4)?,
                status: r.get(5)?,
                valid_until: r.get(6)?,
                signature_ed25519: r.get(7)?,
                activated_at: r.get(8)?,
                updated_at: r.get(9)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};
    use flate2::write::GzEncoder;
    use flate2::Compression;
    use std::io::Write;

    fn make_signed_pack(signing_key: &SigningKey, slug: &str) -> Vec<u8> {
        let mut rf = HashMap::new();
        rf.insert("TI".to_string(), 0.92);
        rf.insert("ZH".to_string(), 1.08);
        let payload = MetrikaCatPayload {
            pack: MetrikaCatPackMeta {
                slug: slug.into(),
                name: "Metrika Test Pack CH".into(),
                version: "2026.1.0".into(),
                publisher: "Exatoshi AG".into(),
                license: "Commercial".into(),
                source_type: "exatoshi_original".into(),
                region: "CH".into(),
                currency: "CHF".into(),
                languages: vec!["it".into(), "de".into(), "fr".into(), "en".into()],
                is_sponsored: false,
                is_paid: true,
                attribution_text: "© Exatoshi AG".into(),
                updated_at: "2026-12-23T15:00:00Z".into(),
            },
            items: vec![MetrikaCatItemInput {
                mtk_code: "MTK-SCAV.010.001".into(),
                trade_group: "03 · Scavi & Movimento Terra".into(),
                sub_group: "Sbancamento".into(),
                bkp_code: Some("211".into()),
                eccc_code: Some("B5".into()),
                unit: "m3".into(),
                title_it: "Scavo di sbancamento in terreno sciolto".into(),
                title_de: "Baugrubenaushub in Lockergestein".into(),
                title_fr: "Fouille en pleine masse en terrain meuble".into(),
                title_en: "Bulk excavation in loose soil".into(),
                description_it: "Scavo meccanico fino a 3m con carico su autocarro.".into(),
                description_de: "Maschineller Aushub bis 3m mit Verladen.".into(),
                description_fr: "Fouille mécanique jusqu'à 3m avec chargement.".into(),
                description_en: "Mechanical excavation up to 3m with loading.".into(),
                price_min_chf: "28.00".into(),
                price_median_chf: "40.00".into(),
                price_max_chf: "54.00".into(),
                region_factors: rf,
                labor_hours: "0.150".into(),
                labor_rate_chf: "90.00".into(),
                material_cost_chf: "0.00".into(),
                equipment_cost_chf: "22.50".into(),
                subcontractor_cost_chf: "0.00".into(),
                risk_profit_pct: "11.00".into(),
                manufacturer_name: None,
                sku: None,
                datasheet_url: None,
                quote_url: None,
                source_type: "exatoshi_original".into(),
                license: "Exatoshi Commercial".into(),
            }],
        };
        let payload_raw = serde_json::to_string(&payload).unwrap();
        let payload_sha256 = sha256_hex(payload_raw.as_bytes());
        let msg = format!("{payload_sha256}:{slug}:2026.1.0");
        let sig = signing_key.sign(msg.as_bytes());
        let env = MetrikaCatEnvelope {
            format: "metrikacat-v1".into(),
            payload_raw,
            payload_sha256,
            signature_ed25519: hex::encode(sig.to_bytes()),
            signing_pubkey: hex::encode(signing_key.verifying_key().to_bytes()),
        };
        let env_json = serde_json::to_vec(&env).unwrap();
        let mut gz = GzEncoder::new(Vec::new(), Compression::default());
        gz.write_all(&env_json).unwrap();
        gz.finish().unwrap()
    }

    #[test]
    fn test_metrikacat_verify_install_search_and_insert_kalkulation() {
        let mut db = MetrikaDb::open_in_memory().unwrap();
        let sk = SigningKey::from_bytes(&[7u8; 32]);
        let pk_hex = hex::encode(sk.verifying_key().to_bytes());
        let bytes = make_signed_pack(&sk, "mtk-ch-pro-2026");

        // Reject when verified against wrong pubkey
        let bad = db.install_metrikacat_bytes("test", &bytes, true);
        assert!(bad.is_err());

        // Accept with matching pubkey
        let rep = db
            .install_metrikacat_bytes_with_pubkey("test", &bytes, true, &pk_hex)
            .unwrap();
        assert!(rep.signature_verified);
        assert_eq!(rep.items_installed, 1);

        // Multilingual FTS5 search (DE query finds the IT/DE/FR/EN item!)
        let hits = db
            .search_open_catalog(Some("Lockergestein"), None, None, 20)
            .unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].mtk_code, "MTK-SCAV.010.001");

        // Insert into document with TI region factor (0.92 * 40.00 = 36.80)
        let proj = db
            .create_project("test", "P-01", "Progetto Test", None, None, None, None)
            .unwrap();
        let doc = db
            .create_document("test", proj.id, "OF-001", "OF", "Offerta OpenCatalog", None, "it", dec!(8.1))
            .unwrap();
        let ins = db
            .add_open_catalog_item_to_document(
                "test",
                doc.id,
                hits[0].id,
                "it",
                "median",
                Some("TI"),
                dec!(10),
                None,
            )
            .unwrap();
        assert_eq!(ins.computed_unit_price, "36.80");
        assert_eq!(ins.currency, "CHF");
        assert_eq!(ins.position.eccc_code.as_deref(), Some("B5"));
        assert_eq!(ins.position.amount, dec!(368.00));
        let full_doc = db.get_full_document(doc.id).unwrap();
        assert_eq!(full_doc.document.gross_total, dec!(368.00));
        assert!(ins.kalkulation_saved);
        let pa = db.get_price_analysis(ins.position.id).unwrap().unwrap();
        assert_eq!(pa.salary_hours, dec!(0.150));

        // Verify EUR pack is rejected when inserting into a CHF document without explicit conversion
        db.conn
            .execute(
                "UPDATE open_catalog_packs SET currency = 'EUR' WHERE slug = 'mtk-ch-pro-2026'",
                [],
            )
            .unwrap();
        let mixed_err = db.add_open_catalog_item_to_document(
            "test",
            doc.id,
            hits[0].id,
            "it",
            "median",
            Some("TI"),
            dec!(1),
            None,
        );
        assert!(mixed_err.is_err(), "EUR item must be rejected in CHF document without manual rate");
        db.conn
            .execute(
                "UPDATE open_catalog_packs SET currency = 'CHF' WHERE slug = 'mtk-ch-pro-2026'",
                [],
            )
            .unwrap();

        // License upsert & list
        db.upsert_open_catalog_license(
            "MTK-TEST-1111-2222",
            "mtk-ch-pro-2026",
            "antonio@exatoshi.ch",
            "annual",
            "active",
            Some("2027-12-23T00:00:00Z"),
            "deadbeef",
        )
        .unwrap();
        assert_eq!(db.list_open_catalog_licenses().unwrap().len(), 1);

        // Delete pack cleanly
        assert!(db.delete_open_catalog_pack("test", "mtk-ch-pro-2026").unwrap());
        assert_eq!(db.list_open_catalog_packs().unwrap().len(), 0);
        assert_eq!(
            db.search_open_catalog(Some("Lockergestein"), None, None, 20)
                .unwrap()
                .len(),
            0
        );
    }
}
