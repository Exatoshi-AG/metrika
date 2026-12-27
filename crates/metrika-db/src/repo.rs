use anyhow::{anyhow, Result};
use chrono::Utc;
use metrika_core::*;
use rusqlite::{params, Connection};
use rust_decimal::Decimal;
use rust_decimal_macros::dec;
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::str::FromStr;
use uuid::Uuid;

pub struct MetrikaDb {
    pub conn: Connection,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DbStats {
    pub db_path: String,
    pub cpn_chapters_total: i64,
    pub cpn_chapters_installed: i64,
    pub cpn_positions_indexed: i64,
    pub bkp_entries: i64,
    #[serde(default)]
    pub eccc_entries: i64,
    pub post_codes: i64,
    pub projects: i64,
    pub documents: i64,
    pub document_positions: i64,
    pub addresses: i64,
    pub command_log_entries: i64,
    #[serde(default)]
    pub open_catalog_packs: i64,
    #[serde(default)]
    pub open_catalog_items: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FullDocument {
    pub document: Document,
    pub chapters: Vec<DocumentChapter>,
    pub positions: Vec<DocumentPosition>,
    pub measurements: Vec<MeasurementLine>,
    pub conditions: Vec<ConditionLine>,
}

fn dec_from(s: &str) -> Decimal {
    Decimal::from_str(s.trim()).unwrap_or(Decimal::ZERO)
}

fn now_iso() -> String {
    Utc::now().to_rfc3339()
}

/// "Chapter" in the given language, for chapters without a catalogue name.
pub(crate) fn chapter_word(lang: &str) -> &'static str {
    match lang {
        "de" => "Kapitel",
        "fr" => "Chapitre",
        "en" => "Chapter",
        _ => "Capitolo",
    }
}

impl MetrikaDb {
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let conn = Connection::open(path)?;
        conn.busy_timeout(std::time::Duration::from_secs(5))?;
        crate::schema::init_schema(&conn)?;
        Ok(Self { conn })
    }

    pub fn open_in_memory() -> Result<Self> {
        let conn = Connection::open_in_memory()?;
        crate::schema::init_schema(&conn)?;
        Ok(Self { conn })
    }

    pub fn stats(&self, path_str: &str) -> Result<DbStats> {
        let count = |sql: &str| -> Result<i64> {
            Ok(self.conn.query_row(sql, [], |r| r.get(0))?)
        };
        Ok(DbStats {
            db_path: path_str.to_string(),
            cpn_chapters_total: count("SELECT COUNT(*) FROM cpn_chapters")?,
            cpn_chapters_installed: count("SELECT COUNT(*) FROM cpn_chapters WHERE installed = 1")?,
            cpn_positions_indexed: count("SELECT COUNT(*) FROM cpn_positions")?,
            bkp_entries: count("SELECT COUNT(*) FROM bkp_entries")?,
            eccc_entries: count("SELECT COUNT(*) FROM eccc_entries").unwrap_or(0),
            post_codes: count("SELECT COUNT(*) FROM post_codes")?,
            projects: count("SELECT COUNT(*) FROM projects")?,
            documents: count("SELECT COUNT(*) FROM documents")?,
            document_positions: count("SELECT COUNT(*) FROM document_positions")?,
            addresses: count("SELECT COUNT(*) FROM addresses")?,
            command_log_entries: count("SELECT COUNT(*) FROM command_log")?,
            open_catalog_packs: count("SELECT COUNT(*) FROM open_catalog_packs").unwrap_or(0),
            open_catalog_items: count("SELECT COUNT(*) FROM open_catalog_items").unwrap_or(0),
        })
    }

    pub fn log_command(
        &self,
        actor: &str,
        action: &str,
        entity_type: &str,
        entity_id: Option<i64>,
        summary: &str,
        undo_payload: Option<&str>,
    ) -> Result<i64> {
        self.conn.execute(
            "INSERT INTO command_log (timestamp, actor, action, entity_type, entity_id, summary, undo_payload)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![now_iso(), actor, action, entity_type, entity_id, summary, undo_payload],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    pub fn list_command_log(&self, limit: i64) -> Result<Vec<CommandLogEntry>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, timestamp, actor, action, entity_type, entity_id, summary, undo_payload, undone
             FROM command_log ORDER BY id DESC LIMIT ?1",
        )?;
        let rows = stmt.query_map([limit], |r| {
            Ok(CommandLogEntry {
                id: r.get(0)?,
                timestamp: r.get(1)?,
                actor: r.get(2)?,
                action: r.get(3)?,
                entity_type: r.get(4)?,
                entity_id: r.get(5)?,
                summary: r.get(6)?,
                undo_payload: r.get(7)?,
                undone: r.get::<_, i64>(8)? != 0,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    pub fn undo_last_command(&self) -> Result<Option<String>> {
        let entry: Option<(i64, String, Option<i64>, Option<String>)> = self
            .conn
            .query_row(
                "SELECT id, action, entity_id, undo_payload FROM command_log
                 WHERE undone = 0 AND undo_payload IS NOT NULL ORDER BY id DESC LIMIT 1",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .ok();
        let Some((log_id, action, entity_id, Some(payload))) = entry else {
            return Ok(None);
        };
        let v: serde_json::Value = serde_json::from_str(&payload)?;
        let msg = match action.as_str() {
            "position_add" => {
                if let Some(pid) = entity_id {
                    let doc_id = v.get("document_id").and_then(|x| x.as_i64());
                    self.conn.execute("DELETE FROM document_positions WHERE id = ?1", [pid])?;
                    if let Some(did) = doc_id {
                        self.recalculate_document(did)?;
                    }
                    format!("Undone position_add (deleted position id={pid})")
                } else {
                    "Nothing to undo".into()
                }
            }
            "position_update" => {
                if let Some(pid) = entity_id {
                    let qty = v["quantity"].as_str().unwrap_or("0.000");
                    let price = v["unit_price"].as_str().unwrap_or("0.00");
                    let desc = v["description"].as_str().unwrap_or("");
                    let doc_id = v["document_id"].as_i64();
                    self.conn.execute(
                        "UPDATE document_positions SET quantity = ?1, unit_price = ?2, description = ?3 WHERE id = ?4",
                        params![qty, price, desc, pid],
                    )?;
                    if let Some(did) = doc_id {
                        self.recalculate_document(did)?;
                    }
                    format!("Undone position_update (restored position id={pid})")
                } else {
                    "Nothing to undo".into()
                }
            }
            "measurement_add" => {
                if let Some(mid) = entity_id {
                    let pos_id = v["position_id"].as_i64();
                    self.conn.execute("DELETE FROM measurement_lines WHERE id = ?1", [mid])?;
                    if let Some(pid) = pos_id {
                        self.sync_position_from_measurements(pid)?;
                    }
                    format!("Undone measurement_add (deleted measurement id={mid})")
                } else {
                    "Nothing to undo".into()
                }
            }
            "position_set_eccc" => {
                if let Some(pid) = entity_id {
                    let old_code = v.get("old_eccc_code").and_then(|x| x.as_str());
                    self.conn.execute(
                        "UPDATE document_positions SET eccc_code = ?1 WHERE id = ?2",
                        params![old_code, pid],
                    )?;
                    format!(
                        "Undone position_set_eccc (restored eccc_code={} on position id={pid})",
                        old_code.unwrap_or("(auto)")
                    )
                } else {
                    "Nothing to undo".into()
                }
            }
            "position_delete" => {
                let doc_id = v["document_id"].as_i64().ok_or_else(|| anyhow!("missing document_id in undo payload"))?;
                let ch_code = v["chapter_code"].as_str().unwrap_or("000");
                let ch_id = self.ensure_document_chapter(doc_id, ch_code, 2026, None)?;
                self.conn.execute(
                    "INSERT INTO document_positions
                     (document_id, chapter_id, chapter_code, pos_number, line_type, is_reserve, is_alternative, variant_group,
                      description, unit, quantity, quantity_measured, unit_price, amount, vat_code, bkp_code, eccc_code,
                      ecodevis_code, price_type, quantity_type, quantity_contract, quantity_previous, remark, sort_order)
                     VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19,?20,?21,?22,?23,?24)",
                    params![
                        doc_id,
                        ch_id,
                        ch_code,
                        v["pos_number"].as_str().unwrap_or(""),
                        v["line_type"].as_str().unwrap_or("cpn"),
                        if v["is_reserve"].as_bool().unwrap_or(false) { 1 } else { 0 },
                        if v["is_alternative"].as_bool().unwrap_or(false) { 1 } else { 0 },
                        v["variant_group"].as_str(),
                        v["description"].as_str().unwrap_or(""),
                        v["unit"].as_str(),
                        v["quantity"].as_str().unwrap_or("0.000"),
                        v["quantity_measured"].as_str().unwrap_or("0.000"),
                        v["unit_price"].as_str().unwrap_or("0.00"),
                        v["amount"].as_str().unwrap_or("0.00"),
                        v["vat_code"].as_str().unwrap_or("1"),
                        v["bkp_code"].as_str(),
                        v["eccc_code"].as_str(),
                        v["ecodevis_code"].as_str(),
                        v["price_type"].as_str().unwrap_or("A"),
                        v["quantity_type"].as_str().unwrap_or("A"),
                        v["quantity_contract"].as_str().unwrap_or("0.000"),
                        v["quantity_previous"].as_str().unwrap_or("0.000"),
                        v["remark"].as_str(),
                        v["sort_order"].as_i64().unwrap_or(9999),
                    ],
                )?;
                self.recalculate_document(doc_id)?;
                format!("Undone position_delete (restored {ch_code}.{})", v["pos_number"].as_str().unwrap_or(""))
            }
            "global_modify" => {
                let doc_id = v["document_id"].as_i64().ok_or_else(|| anyhow!("missing document_id"))?;
                if let Some(arr) = v["snapshot"].as_array() {
                    for row in arr {
                        if let Some(pid) = row["id"].as_i64() {
                            self.conn.execute(
                                "UPDATE document_positions SET unit_price=?1, bkp_code=?2, price_type=?3 WHERE id=?4",
                                params![
                                    row["unit_price"].as_str().unwrap_or("0.00"),
                                    row["bkp_code"].as_str(),
                                    row["price_type"].as_str().unwrap_or("A"),
                                    pid
                                ],
                            )?;
                        }
                    }
                }
                self.recalculate_document(doc_id)?;
                format!("Undone global_modify on document {doc_id}")
            }
            "document_rename" => {
                if let Some(did) = entity_id {
                    let old_title = v["old_title"].as_str().unwrap_or("");
                    let old_number = v["old_number"].as_str().unwrap_or("");
                    self.conn.execute(
                        "UPDATE documents SET title = ?1, number = ?2, updated_at = ?3 WHERE id = ?4",
                        params![old_title, old_number, now_iso(), did],
                    )?;
                    format!("Undone document_rename (restored {old_number} — {old_title})")
                } else {
                    "Nothing to undo".into()
                }
            }
            "chapter_delete" => {
                let doc_id = v["document_id"]
                    .as_i64()
                    .ok_or_else(|| anyhow!("missing document_id in chapter_delete undo"))?;
                let ch_code = v["chapter_code"].as_str().unwrap_or("000");
                let ch_id = if let Some(ch) = v.get("chapter").and_then(|x| x.as_object()) {
                    let ed = ch.get("edition_year").and_then(|x| x.as_i64()).unwrap_or(2026) as i32;
                    let ver = ch.get("version_year").and_then(|x| x.as_i64()).unwrap_or(2026) as i32;
                    let name = ch.get("name").and_then(|x| x.as_str()).unwrap_or(ch_code);
                    let lang = ch.get("language").and_then(|x| x.as_str()).unwrap_or("it");
                    let udef = ch.get("user_defined").and_then(|x| x.as_i64()).unwrap_or(0) as i32;
                    let sort = ch.get("sort_order").and_then(|x| x.as_i64()).unwrap_or(0) as i32;
                    self.conn.execute(
                        "INSERT INTO document_chapters (document_id, code, edition_year, version_year, name, language, user_defined, sort_order)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                        params![doc_id, ch_code, ed, ver, name, lang, udef, sort],
                    )?;
                    self.conn.last_insert_rowid()
                } else {
                    self.ensure_document_chapter(doc_id, ch_code, 2026, None)?
                };
                let mut restored = 0usize;
                if let Some(arr) = v["positions"].as_array() {
                    for p in arr {
                        self.conn.execute(
                            "INSERT INTO document_positions
                             (document_id, chapter_id, chapter_code, pos_number, line_type, is_reserve, is_alternative, variant_group,
                              description, unit, quantity, quantity_measured, unit_price, amount, vat_code, bkp_code, eccc_code, ecodevis_code,
                              price_type, quantity_type, quantity_contract, quantity_previous, remark, sort_order)
                             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19,?20,?21,?22,?23,?24)",
                            params![
                                doc_id,
                                ch_id,
                                ch_code,
                                p["pos_number"].as_str().unwrap_or(""),
                                p["line_type"].as_str().unwrap_or("cpn"),
                                if p["is_reserve"].as_bool().unwrap_or(false) { 1 } else { 0 },
                                if p["is_alternative"].as_bool().unwrap_or(false) { 1 } else { 0 },
                                p["variant_group"].as_str(),
                                p["description"].as_str().unwrap_or(""),
                                p["unit"].as_str(),
                                p["quantity"].as_str().unwrap_or("0.000"),
                                p["quantity_measured"].as_str().unwrap_or("0.000"),
                                p["unit_price"].as_str().unwrap_or("0.00"),
                                p["amount"].as_str().unwrap_or("0.00"),
                                p["vat_code"].as_str().unwrap_or("1"),
                                p["bkp_code"].as_str(),
                                p["eccc_code"].as_str(),
                                p["ecodevis_code"].as_str(),
                                p["price_type"].as_str().unwrap_or("A"),
                                p["quantity_type"].as_str().unwrap_or("A"),
                                p["quantity_contract"].as_str().unwrap_or("0.000"),
                                p["quantity_previous"].as_str().unwrap_or("0.000"),
                                p["remark"].as_str(),
                                p["sort_order"].as_i64().unwrap_or(9999),
                            ],
                        )?;
                        let new_pid = self.conn.last_insert_rowid();
                        if let Some(marr) = p["measurements"].as_array() {
                            for m in marr {
                                self.conn.execute(
                                    "INSERT INTO measurement_lines
                                     (position_id, line_number, formula, operator, factor_pct, quantity, remark, plan_number, location_code, category_code)
                                     VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)",
                                    params![
                                        new_pid,
                                        m["line_number"].as_i64().unwrap_or(1),
                                        m["formula"].as_str().unwrap_or(""),
                                        m["operator"].as_str().unwrap_or("+"),
                                        m["factor_pct"].as_str().unwrap_or("100.00"),
                                        m["quantity"].as_str().unwrap_or("0.000"),
                                        m["remark"].as_str(),
                                        m["plan_number"].as_str(),
                                        m["location_code"].as_str(),
                                        m["category_code"].as_str(),
                                    ],
                                )?;
                            }
                        }
                        if let Some(parr) = p["price_analyses"].as_array() {
                            for pa in parr {
                                self.conn.execute(
                                    "INSERT INTO price_analyses
                                     (position_id, salary_hours, salary_rate_chf, salary_supplement_pct,
                                      material_cost_chf, material_supplement_pct,
                                      inventory_cost_chf, inventory_supplement_pct,
                                      subcontractor_cost_chf, subcontractor_supplement_pct,
                                      risk_profit_pct, unit_price_final)
                                     VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12)",
                                    params![
                                        new_pid,
                                        pa["salary_hours"].as_str().unwrap_or("0.000"),
                                        pa["salary_rate_chf"].as_str().unwrap_or("0.00"),
                                        pa["salary_supplement_pct"].as_str().unwrap_or("0.00"),
                                        pa["material_cost_chf"].as_str().unwrap_or("0.00"),
                                        pa["material_supplement_pct"].as_str().unwrap_or("0.00"),
                                        pa["inventory_cost_chf"].as_str().unwrap_or("0.00"),
                                        pa["inventory_supplement_pct"].as_str().unwrap_or("0.00"),
                                        pa["subcontractor_cost_chf"].as_str().unwrap_or("0.00"),
                                        pa["subcontractor_supplement_pct"].as_str().unwrap_or("0.00"),
                                        pa["risk_profit_pct"].as_str().unwrap_or("0.00"),
                                        pa["unit_price_final"].as_str().unwrap_or("0.00"),
                                    ],
                                )?;
                            }
                        }
                        restored += 1;
                    }
                }
                self.recalculate_document(doc_id)?;
                format!("Undone chapter_delete (restored chapter {ch_code}, {restored} pos.)")
            }
            other => return Err(anyhow!("Undo not yet supported for action '{other}'")),
        };
        self.conn.execute("UPDATE command_log SET undone = 1 WHERE id = ?1", [log_id])?;
        Ok(Some(msg))
    }

    // ==================== CPN / CRB CATALOG ====================

    pub fn list_cpn_chapters(
        &self,
        lang: Option<&str>,
        version_year: Option<i32>,
        installed_only: bool,
        query: Option<&str>,
    ) -> Result<Vec<CpnChapterSummary>> {
        let mut sql = String::from(
            "SELECT c.id, c.code, c.edition_year, c.version_year, c.revision, c.name, c.language, c.installed,
                    (SELECT COUNT(*) FROM cpn_positions p WHERE p.chapter_id = c.id) AS pos_cnt
             FROM cpn_chapters c WHERE 1=1",
        );
        let mut bind: Vec<rusqlite::types::Value> = Vec::new();
        if let Some(l) = lang {
            sql.push_str(" AND c.language = ?");
            bind.push(l.to_lowercase().into());
        }
        if let Some(y) = version_year {
            sql.push_str(" AND c.version_year = ?");
            bind.push((y as i64).into());
        }
        if installed_only {
            sql.push_str(" AND c.installed = 1");
        }
        if let Some(q) = query {
            if !q.trim().is_empty() {
                sql.push_str(" AND (c.code LIKE ? OR c.name LIKE ?)");
                let pat = format!("%{}%", q.trim());
                bind.push(pat.clone().into());
                bind.push(pat.into());
            }
        }
        sql.push_str(" ORDER BY CAST(c.code AS INTEGER), c.code, c.version_year DESC LIMIT 300");
        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt.query_map(rusqlite::params_from_iter(bind), |r| {
            Ok(CpnChapterSummary {
                id: r.get(0)?,
                code: r.get(1)?,
                edition_year: r.get(2)?,
                version_year: r.get(3)?,
                revision: r.get(4)?,
                name: r.get(5)?,
                language: r.get(6)?,
                installed: r.get::<_, i64>(7)? != 0,
                position_count: r.get(8)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    pub fn search_cpn(
        &self,
        query: &str,
        chapter_code: Option<&str>,
        lang: Option<&str>,
        limit: i64,
    ) -> Result<Vec<CpnPositionHit>> {
        // Build safe FTS5 MATCH expression from user words
        let tokens: Vec<String> = query
            .split_whitespace()
            .map(|w| {
                let clean: String = w
                    .chars()
                    .filter(|c| c.is_alphanumeric() || *c == '.' || *c == '_')
                    .collect();
                clean
            })
            .filter(|w| !w.is_empty())
            .map(|w| format!("\"{w}\"*"))
            .collect();
        if tokens.is_empty() {
            return Ok(Vec::new());
        }
        let match_expr = tokens.join(" AND ");
        let mut sql = String::from(
            "SELECT position_id, chapter_code, chapter_name, edition_year, version_year, language,
                    pos_formatted, is_reserve, unit, search_title, full_text
             FROM cpn_fts WHERE cpn_fts MATCH ?",
        );
        let mut bind: Vec<rusqlite::types::Value> = vec![match_expr.into()];
        if let Some(ch) = chapter_code {
            if !ch.trim().is_empty() {
                sql.push_str(" AND chapter_code = ?");
                bind.push(ch.trim().to_string().into());
            }
        }
        if let Some(l) = lang {
            if !l.trim().is_empty() {
                sql.push_str(" AND language = ?");
                bind.push(l.trim().to_lowercase().into());
            }
        }
        sql.push_str(" ORDER BY bm25(cpn_fts) LIMIT ?");
        bind.push(limit.clamp(1, 100).into());

        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt.query_map(rusqlite::params_from_iter(bind), |r| {
            let pos_fmt: String = r.get(6)?;
            Ok(CpnPositionHit {
                id: r.get(0)?,
                chapter_code: r.get(1)?,
                chapter_name: r.get(2)?,
                edition_year: r.get(3)?,
                version_year: r.get(4)?,
                language: r.get(5)?,
                pos_code: pos_fmt.replace('.', ""),
                pos_formatted: pos_fmt,
                is_reserve: r.get::<_, i64>(7)? != 0,
                unit: r.get(8)?,
                search_title: r.get(9)?,
                text: r.get(10)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    pub fn get_cpn_chapter_positions(
        &self,
        chapter_code: &str,
        prefix: Option<&str>,
        lang: &str,
        version_year: i32,
        limit: i64,
    ) -> Result<Vec<CpnPositionHit>> {
        let mut sql = String::from(
            "SELECT p.id, c.code, c.name, c.edition_year, c.version_year, c.language,
                    p.pos_code, p.pos_formatted, p.is_reserve, p.unit, p.search_title, p.full_text
             FROM cpn_positions p
             JOIN cpn_chapters c ON p.chapter_id = c.id
             WHERE c.code = ? AND c.language = ? AND c.version_year = ?",
        );
        let mut bind: Vec<rusqlite::types::Value> = vec![
            chapter_code.trim().to_string().into(),
            lang.trim().to_lowercase().into(),
            (version_year as i64).into(),
        ];
        if let Some(pref) = prefix {
            let clean = pref.trim().replace('.', "");
            if !clean.is_empty() {
                sql.push_str(" AND p.pos_code LIKE ?");
                bind.push(format!("{clean}%").into());
            }
        }
        sql.push_str(" ORDER BY p.pos_code LIMIT ?");
        bind.push(limit.clamp(1, 500).into());
        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt.query_map(rusqlite::params_from_iter(bind), |r| {
            Ok(CpnPositionHit {
                id: r.get(0)?,
                chapter_code: r.get(1)?,
                chapter_name: r.get(2)?,
                edition_year: r.get(3)?,
                version_year: r.get(4)?,
                language: r.get(5)?,
                pos_code: r.get(6)?,
                pos_formatted: r.get(7)?,
                is_reserve: r.get::<_, i64>(8)? != 0,
                unit: r.get(9)?,
                search_title: r.get(10)?,
                text: r.get(11)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    // ==================== BKP ====================

    pub fn search_bkp(&self, query: &str, lang: Option<&str>, limit: i64) -> Result<Vec<BkpEntry>> {
        let pat = format!("%{}%", query.trim());
        let mut sql = String::from(
            "SELECT id, code, level, edition, language, name, definition
             FROM bkp_entries WHERE (code LIKE ? OR name LIKE ? OR COALESCE(definition,'') LIKE ?)",
        );
        let mut bind: Vec<rusqlite::types::Value> = vec![pat.clone().into(), pat.clone().into(), pat.into()];
        if let Some(l) = lang {
            sql.push_str(" AND language = ?");
            bind.push(l.to_lowercase().into());
        }
        sql.push_str(" ORDER BY code LIMIT ?");
        bind.push(limit.clamp(1, 100).into());
        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt.query_map(rusqlite::params_from_iter(bind), |r| {
            Ok(BkpEntry {
                id: r.get(0)?,
                code: r.get(1)?,
                level: r.get(2)?,
                edition: r.get(3)?,
                language: r.get(4)?,
                name: r.get(5)?,
                definition: r.get(6)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    // ==================== PROJECTS & DOCUMENTS ====================

    pub fn get_project(&self, project_id: i64) -> Result<Project> {
        Ok(self.conn.query_row(
            "SELECT id, number, contract_number, name, description, street, house_number, country,
                    post_code, place, client_address_id, architect_address_id, engineer_address_id,
                    deadline_offer, work_start, status, active, created_at, updated_at
             FROM projects WHERE id = ?1",
            [project_id],
            |r| {
                Ok(Project {
                    id: r.get(0)?,
                    number: r.get(1)?,
                    contract_number: r.get(2)?,
                    name: r.get(3)?,
                    description: r.get(4)?,
                    street: r.get(5)?,
                    house_number: r.get(6)?,
                    country: r.get(7)?,
                    post_code: r.get(8)?,
                    place: r.get(9)?,
                    client_address_id: r.get(10)?,
                    architect_address_id: r.get(11)?,
                    engineer_address_id: r.get(12)?,
                    deadline_offer: r.get(13)?,
                    work_start: r.get(14)?,
                    status: r.get::<_, Option<String>>(15)?.unwrap_or_else(|| "attivo".into()),
                    active: r.get::<_, i64>(16)? != 0,
                    created_at: r.get(17)?,
                    updated_at: r.get(18)?,
                })
            },
        )?)
    }

    pub fn list_projects(&self) -> Result<Vec<Project>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, number, contract_number, name, description, street, house_number, country,
                    post_code, place, client_address_id, architect_address_id, engineer_address_id,
                    deadline_offer, work_start, status, active, created_at, updated_at
             FROM projects ORDER BY id DESC",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(Project {
                id: r.get(0)?,
                number: r.get(1)?,
                contract_number: r.get(2)?,
                name: r.get(3)?,
                description: r.get(4)?,
                street: r.get(5)?,
                house_number: r.get(6)?,
                country: r.get(7)?,
                post_code: r.get(8)?,
                place: r.get(9)?,
                client_address_id: r.get(10)?,
                architect_address_id: r.get(11)?,
                engineer_address_id: r.get(12)?,
                deadline_offer: r.get(13)?,
                work_start: r.get(14)?,
                status: r.get::<_, Option<String>>(15)?.unwrap_or_else(|| "attivo".into()),
                active: r.get::<_, i64>(16)? != 0,
                created_at: r.get(17)?,
                updated_at: r.get(18)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    pub fn create_project(
        &self,
        actor: &str,
        number: &str,
        name: &str,
        description: Option<&str>,
        street: Option<&str>,
        post_code: Option<&str>,
        place: Option<&str>,
    ) -> Result<Project> {
        let ts = now_iso();
        self.conn.execute(
            "INSERT INTO projects (number, name, description, street, post_code, place, country, status, active, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'CH', 'attivo', 1, ?7, ?7)",
            params![number, name, description, street, post_code, place, ts],
        )?;
        let id = self.conn.last_insert_rowid();
        self.log_command(actor, "project_create", "project", Some(id), &format!("Created project {number} - {name}"), None)?;
        self.get_project(id)
    }

    pub fn list_documents(&self, project_id: Option<i64>) -> Result<Vec<Document>> {
        let mut sql = String::from(
            "SELECT id, project_id, number, doc_type, title, subject, uuid, date, currency, language,
                    gross_total, net_without_vat, vat_total, net_total, sia451_id, notes,
                    parent_document_id, status, payment_days, due_date, qr_reference, start_text, end_text,
                    situation_number, retention_pct, previous_billed_chf, created_at, updated_at
             FROM documents",
        );
        let mut bind: Vec<rusqlite::types::Value> = Vec::new();
        if let Some(pid) = project_id {
            sql.push_str(" WHERE project_id = ?");
            bind.push(pid.into());
        }
        sql.push_str(" ORDER BY id DESC");
        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt.query_map(rusqlite::params_from_iter(bind), |r| {
            Ok(Document {
                id: r.get(0)?,
                project_id: r.get(1)?,
                number: r.get(2)?,
                doc_type: r.get(3)?,
                title: r.get(4)?,
                subject: r.get(5)?,
                uuid: r.get(6)?,
                date: r.get(7)?,
                currency: r.get(8)?,
                language: r.get(9)?,
                gross_total: dec_from(&r.get::<_, String>(10)?),
                net_without_vat: dec_from(&r.get::<_, String>(11)?),
                vat_total: dec_from(&r.get::<_, String>(12)?),
                net_total: dec_from(&r.get::<_, String>(13)?),
                sia451_id: r.get(14)?,
                notes: r.get(15)?,
                parent_document_id: r.get(16)?,
                status: r.get::<_, Option<String>>(17)?.unwrap_or_else(|| "bozza".into()),
                payment_days: r.get::<_, Option<i32>>(18)?.unwrap_or(30),
                due_date: r.get(19)?,
                qr_reference: r.get(20)?,
                start_text: r.get(21)?,
                end_text: r.get(22)?,
                situation_number: r.get::<_, Option<i32>>(23)?.unwrap_or(0),
                retention_pct: dec_from(&r.get::<_, Option<String>>(24)?.unwrap_or_else(|| "0".into())),
                previous_billed_chf: dec_from(&r.get::<_, Option<String>>(25)?.unwrap_or_else(|| "0".into())),
                created_at: r.get(26)?,
                updated_at: r.get(27)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    pub fn create_document(
        &self,
        actor: &str,
        project_id: i64,
        number: &str,
        doc_type: &str,
        title: &str,
        subject: Option<&str>,
        language: &str,
        vat_pct: Decimal,
    ) -> Result<Document> {
        let ts = now_iso();
        let uuid = Uuid::new_v4().to_string();
        let dt_code = DocumentType::from_code(doc_type).code().to_string();
        self.conn.execute(
            "INSERT INTO documents (project_id, number, doc_type, title, subject, uuid, date, currency, language, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 'CHF', ?8, ?7, ?7)",
            params![project_id, number, dt_code, title, subject, uuid, ts, language],
        )?;
        let doc_id = self.conn.last_insert_rowid();
        for c in default_swiss_conditions(doc_id, vat_pct) {
            self.conn.execute(
                "INSERT INTO conditions (document_id, level, reference_level, category, name, operand, is_percentage, percentage, fixed_amount, computed_amount, subtotal_after, vat_code, include_in_total)
                 VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13)",
                params![
                    doc_id, c.level, c.reference_level, c.category, c.name, c.operand,
                    if c.is_percentage { 1 } else { 0 }, c.percentage.to_string(),
                    c.fixed_amount.to_string(), c.computed_amount.to_string(),
                    c.subtotal_after.to_string(), c.vat_code, if c.include_in_total { 1 } else { 0 }
                ],
            )?;
        }
        self.log_command(actor, "document_create", "document", Some(doc_id), &format!("Created {dt_code} {number} - {title}"), None)?;
        Ok(self.get_full_document(doc_id)?.document)
    }

    pub fn get_full_document(&self, document_id: i64) -> Result<FullDocument> {
        let document = self.conn.query_row(
            "SELECT id, project_id, number, doc_type, title, subject, uuid, date, currency, language,
                    gross_total, net_without_vat, vat_total, net_total, sia451_id, notes,
                    parent_document_id, status, payment_days, due_date, qr_reference, start_text, end_text,
                    situation_number, retention_pct, previous_billed_chf, created_at, updated_at
             FROM documents WHERE id = ?1",
            [document_id],
            |r| {
                Ok(Document {
                    id: r.get(0)?,
                    project_id: r.get(1)?,
                    number: r.get(2)?,
                    doc_type: r.get(3)?,
                    title: r.get(4)?,
                    subject: r.get(5)?,
                    uuid: r.get(6)?,
                    date: r.get(7)?,
                    currency: r.get(8)?,
                    language: r.get(9)?,
                    gross_total: dec_from(&r.get::<_, String>(10)?),
                    net_without_vat: dec_from(&r.get::<_, String>(11)?),
                    vat_total: dec_from(&r.get::<_, String>(12)?),
                    net_total: dec_from(&r.get::<_, String>(13)?),
                    sia451_id: r.get(14)?,
                    notes: r.get(15)?,
                    parent_document_id: r.get(16)?,
                    status: r.get::<_, Option<String>>(17)?.unwrap_or_else(|| "bozza".into()),
                    payment_days: r.get::<_, Option<i32>>(18)?.unwrap_or(30),
                    due_date: r.get(19)?,
                    qr_reference: r.get(20)?,
                    start_text: r.get(21)?,
                    end_text: r.get(22)?,
                    situation_number: r.get::<_, Option<i32>>(23)?.unwrap_or(0),
                    retention_pct: dec_from(&r.get::<_, Option<String>>(24)?.unwrap_or_else(|| "0".into())),
                    previous_billed_chf: dec_from(&r.get::<_, Option<String>>(25)?.unwrap_or_else(|| "0".into())),
                    created_at: r.get(26)?,
                    updated_at: r.get(27)?,
                })
            },
        )?;

        let mut ch_stmt = self.conn.prepare(
            "SELECT id, document_id, code, edition_year, version_year, name, language, user_defined, sort_order
             FROM document_chapters WHERE document_id = ?1 ORDER BY sort_order, code",
        )?;
        let chapters = ch_stmt
            .query_map([document_id], |r| {
                Ok(DocumentChapter {
                    id: r.get(0)?,
                    document_id: r.get(1)?,
                    code: r.get(2)?,
                    edition_year: r.get(3)?,
                    version_year: r.get(4)?,
                    name: r.get(5)?,
                    language: r.get(6)?,
                    user_defined: r.get::<_, i64>(7)? != 0,
                    sort_order: r.get(8)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;

        let mut pos_stmt = self.conn.prepare(
            "SELECT id, document_id, chapter_id, chapter_code, pos_number, line_type, is_reserve,
                    is_alternative, variant_group, description, unit, quantity, quantity_measured,
                    unit_price, amount, vat_code, bkp_code, ecodevis_code,
                    price_type, quantity_type, quantity_contract, quantity_previous, remark, sort_order, eccc_code
             FROM document_positions WHERE document_id = ?1 ORDER BY sort_order, id",
        )?;
        let positions = pos_stmt
            .query_map([document_id], |r| {
                Ok(DocumentPosition {
                    id: r.get(0)?,
                    document_id: r.get(1)?,
                    chapter_id: r.get(2)?,
                    chapter_code: r.get(3)?,
                    pos_number: r.get(4)?,
                    line_type: r.get(5)?,
                    is_reserve: r.get::<_, i64>(6)? != 0,
                    is_alternative: r.get::<_, i64>(7)? != 0,
                    variant_group: r.get(8)?,
                    description: r.get(9)?,
                    unit: r.get(10)?,
                    quantity: dec_from(&r.get::<_, String>(11)?),
                    quantity_measured: dec_from(&r.get::<_, String>(12)?),
                    unit_price: dec_from(&r.get::<_, String>(13)?),
                    amount: dec_from(&r.get::<_, String>(14)?),
                    vat_code: r.get(15)?,
                    bkp_code: r.get(16)?,
                    eccc_code: r.get(24)?,
                    ecodevis_code: r.get(17)?,
                    price_type: r.get::<_, Option<String>>(18)?.unwrap_or_else(|| "A".into()),
                    quantity_type: r.get::<_, Option<String>>(19)?.unwrap_or_else(|| "A".into()),
                    quantity_contract: dec_from(&r.get::<_, Option<String>>(20)?.unwrap_or_else(|| "0".into())),
                    quantity_previous: dec_from(&r.get::<_, Option<String>>(21)?.unwrap_or_else(|| "0".into())),
                    remark: r.get(22)?,
                    sort_order: r.get(23)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;

        let mut m_stmt = self.conn.prepare(
            "SELECT m.id, m.position_id, m.line_number, m.formula, m.operator, m.factor_pct, m.quantity,
                    m.remark, m.plan_number, m.location_code, m.category_code
             FROM measurement_lines m
             JOIN document_positions p ON m.position_id = p.id
             WHERE p.document_id = ?1 ORDER BY m.position_id, m.line_number, m.id",
        )?;
        let measurements = m_stmt
            .query_map([document_id], |r| {
                Ok(MeasurementLine {
                    id: r.get(0)?,
                    position_id: r.get(1)?,
                    line_number: r.get(2)?,
                    formula: r.get(3)?,
                    operator: r.get(4)?,
                    factor_pct: dec_from(&r.get::<_, String>(5)?),
                    quantity: dec_from(&r.get::<_, String>(6)?),
                    remark: r.get(7)?,
                    plan_number: r.get(8)?,
                    location_code: r.get(9)?,
                    category_code: r.get(10)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;

        let mut c_stmt = self.conn.prepare(
            "SELECT id, document_id, level, reference_level, category, name, operand, is_percentage,
                    percentage, fixed_amount, computed_amount, subtotal_after, vat_code, include_in_total
             FROM conditions WHERE document_id = ?1 ORDER BY level",
        )?;
        let conditions = c_stmt
            .query_map([document_id], |r| {
                Ok(ConditionLine {
                    id: r.get(0)?,
                    document_id: r.get(1)?,
                    level: r.get(2)?,
                    reference_level: r.get(3)?,
                    category: r.get(4)?,
                    name: r.get(5)?,
                    operand: r.get(6)?,
                    is_percentage: r.get::<_, i64>(7)? != 0,
                    percentage: dec_from(&r.get::<_, String>(8)?),
                    fixed_amount: dec_from(&r.get::<_, String>(9)?),
                    computed_amount: dec_from(&r.get::<_, String>(10)?),
                    subtotal_after: dec_from(&r.get::<_, String>(11)?),
                    vat_code: r.get(12)?,
                    include_in_total: r.get::<_, i64>(13)? != 0,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;

        Ok(FullDocument {
            document,
            chapters,
            positions,
            measurements,
            conditions,
        })
    }

    pub fn ensure_document_chapter(
        &self,
        document_id: i64,
        chapter_code: &str,
        edition_year: i32,
        name: Option<&str>,
    ) -> Result<i64> {
        if let Ok(id) = self.conn.query_row(
            "SELECT id FROM document_chapters WHERE document_id = ?1 AND code = ?2",
            params![document_id, chapter_code],
            |r| r.get::<_, i64>(0),
        ) {
            return Ok(id);
        }
        let resolved_name = if let Some(n) = name {
            n.to_string()
        } else {
            // Catalogue name in the language of the document when available.
            let lang: String = self
                .conn
                .query_row("SELECT language FROM documents WHERE id = ?1", [document_id], |r| r.get(0))
                .unwrap_or_else(|_| "it".into());
            self.conn
                .query_row(
                    "SELECT name FROM cpn_chapters WHERE code = ?1
                     ORDER BY installed DESC, (language = ?2) DESC, version_year DESC LIMIT 1",
                    params![chapter_code, lang],
                    |r| r.get::<_, String>(0),
                )
                .unwrap_or_else(|_| format!("{} {chapter_code}", chapter_word(&lang)))
        };
        let next_order: i32 = self.conn.query_row(
            "SELECT COALESCE(MAX(sort_order), 0) + 1 FROM document_chapters WHERE document_id = ?1",
            [document_id],
            |r| r.get(0),
        )?;
        self.conn.execute(
            "INSERT INTO document_chapters (document_id, code, edition_year, version_year, name, language, sort_order)
             VALUES (?1, ?2, ?3, 2026, ?4, 'it', ?5)",
            params![document_id, chapter_code, edition_year, resolved_name, next_order],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    #[allow(clippy::too_many_arguments)]
    pub fn add_position(
        &self,
        actor: &str,
        document_id: i64,
        chapter_code: &str,
        pos_number: &str,
        line_type: &str,
        is_reserve: bool,
        description: &str,
        unit: Option<&str>,
        quantity: Decimal,
        unit_price: Decimal,
        bkp_code: Option<&str>,
    ) -> Result<DocumentPosition> {
        let ch_id = self.ensure_document_chapter(document_id, chapter_code, 2026, None)?;
        let next_sort: i64 = self.conn.query_row(
            "SELECT COALESCE(MAX(sort_order), 0) + 1 FROM document_positions WHERE document_id = ?1",
            [document_id],
            |r| r.get(0),
        )?;
        let amount = (quantity * unit_price).round_dp(2);
        self.conn.execute(
            "INSERT INTO document_positions
             (document_id, chapter_id, chapter_code, pos_number, line_type, is_reserve, description, unit, quantity, unit_price, amount, bkp_code, sort_order)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13)",
            params![
                document_id, ch_id, chapter_code, pos_number, line_type,
                if is_reserve { 1 } else { 0 }, description, unit,
                quantity.to_string(), unit_price.to_string(), amount.to_string(),
                bkp_code, next_sort
            ],
        )?;
        let id = self.conn.last_insert_rowid();
        let undo = serde_json::json!({"document_id": document_id}).to_string();
        self.log_command(
            actor,
            "position_add",
            "document_position",
            Some(id),
            &format!("Added {chapter_code}.{pos_number} ({quantity} {} @ CHF {unit_price})", unit.unwrap_or("")),
            Some(&undo),
        )?;
        self.recalculate_document(document_id)?;
        let full = self.get_full_document(document_id)?;
        full.positions
            .into_iter()
            .find(|p| p.id == id)
            .ok_or_else(|| anyhow!("Position {id} not found after insert"))
    }

    pub fn update_position(
        &self,
        actor: &str,
        position_id: i64,
        quantity: Option<Decimal>,
        unit_price: Option<Decimal>,
        description: Option<&str>,
        is_reserve: Option<bool>,
        bkp_code: Option<&str>,
    ) -> Result<DocumentPosition> {
        let (doc_id, old_q, old_p, old_d, old_r, old_bkp): (i64, String, String, String, i64, Option<String>) =
            self.conn.query_row(
                "SELECT document_id, quantity, unit_price, description, is_reserve, bkp_code
                 FROM document_positions WHERE id = ?1",
                [position_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)),
            )?;
        let new_q = quantity.map(|x| x.to_string()).unwrap_or_else(|| old_q.clone());
        let new_p = unit_price.map(|x| x.to_string()).unwrap_or_else(|| old_p.clone());
        let new_d = description.unwrap_or(&old_d).to_string();
        let new_r = is_reserve.map(|b| if b { 1 } else { 0 }).unwrap_or(old_r);
        let new_bkp = bkp_code.map(String::from).or(old_bkp);
        self.conn.execute(
            "UPDATE document_positions SET quantity=?1, unit_price=?2, description=?3, is_reserve=?4, bkp_code=?5 WHERE id=?6",
            params![new_q, new_p, new_d, new_r, new_bkp, position_id],
        )?;
        let undo = serde_json::json!({
            "document_id": doc_id, "quantity": old_q, "unit_price": old_p, "description": old_d
        }).to_string();
        self.log_command(actor, "position_update", "document_position", Some(position_id), &format!("Updated position id={position_id}"), Some(&undo))?;
        self.recalculate_document(doc_id)?;
        let full = self.get_full_document(doc_id)?;
        full.positions
            .into_iter()
            .find(|p| p.id == position_id)
            .ok_or_else(|| anyhow!("Position {position_id} missing"))
    }

    pub fn set_position_alternative(&self, actor: &str, position_id: i64, is_alternative: bool) -> Result<DocumentPosition> {
        let doc_id: i64 = self.conn.query_row(
            "SELECT document_id FROM document_positions WHERE id = ?1",
            [position_id],
            |r| r.get(0),
        )?;
        self.conn.execute(
            "UPDATE document_positions SET is_alternative = ?1 WHERE id = ?2",
            params![if is_alternative { 1 } else { 0 }, position_id],
        )?;
        self.log_command(actor, "position_alternative", "document_position", Some(position_id), &format!("Set alternative={is_alternative} on position {position_id}"), None)?;
        self.recalculate_document(doc_id)?;
        self.get_full_document(doc_id)?
            .positions
            .into_iter()
            .find(|p| p.id == position_id)
            .ok_or_else(|| anyhow!("Position {position_id} missing"))
    }

    pub fn delete_position(&self, actor: &str, position_id: i64) -> Result<DocumentTotals> {
        let undo_obj = self.conn.query_row(
            "SELECT document_id, chapter_code, pos_number, line_type, is_reserve, is_alternative, variant_group,
                    description, unit, quantity, quantity_measured, unit_price, amount, vat_code, bkp_code, eccc_code,
                    ecodevis_code, price_type, quantity_type, quantity_contract, quantity_previous, remark, sort_order
             FROM document_positions WHERE id = ?1",
            [position_id],
            |r| {
                let doc_id: i64 = r.get(0)?;
                let ch_code: String = r.get(1)?;
                let pos_num: String = r.get(2)?;
                Ok((
                    doc_id,
                    ch_code.clone(),
                    pos_num.clone(),
                    serde_json::json!({
                        "document_id": doc_id,
                        "chapter_code": ch_code,
                        "pos_number": pos_num,
                        "line_type": r.get::<_, String>(3)?,
                        "is_reserve": r.get::<_, i64>(4)? != 0,
                        "is_alternative": r.get::<_, i64>(5)? != 0,
                        "variant_group": r.get::<_, Option<String>>(6)?,
                        "description": r.get::<_, String>(7)?,
                        "unit": r.get::<_, Option<String>>(8)?,
                        "quantity": r.get::<_, String>(9)?,
                        "quantity_measured": r.get::<_, String>(10)?,
                        "unit_price": r.get::<_, String>(11)?,
                        "amount": r.get::<_, String>(12)?,
                        "vat_code": r.get::<_, String>(13)?,
                        "bkp_code": r.get::<_, Option<String>>(14)?,
                        "eccc_code": r.get::<_, Option<String>>(15)?,
                        "ecodevis_code": r.get::<_, Option<String>>(16)?,
                        "price_type": r.get::<_, String>(17)?,
                        "quantity_type": r.get::<_, String>(18)?,
                        "quantity_contract": r.get::<_, String>(19)?,
                        "quantity_previous": r.get::<_, String>(20)?,
                        "remark": r.get::<_, Option<String>>(21)?,
                        "sort_order": r.get::<_, i64>(22)?,
                    }),
                ))
            },
        )?;
        let (doc_id, ch_code, pos_num, undo_json) = undo_obj;
        let undo = undo_json.to_string();
        self.conn.execute("DELETE FROM document_positions WHERE id = ?1", [position_id])?;
        self.log_command(
            actor,
            "position_delete",
            "document_position",
            Some(position_id),
            &format!("Deleted {ch_code}.{pos_num} (id={position_id})"),
            Some(&undo),
        )?;
        self.recalculate_document(doc_id)
    }

    pub fn delete_measurement(&self, actor: &str, measurement_id: i64) -> Result<()> {
        let pos_id: i64 = self.conn.query_row(
            "SELECT position_id FROM measurement_lines WHERE id = ?1",
            [measurement_id],
            |r| r.get(0),
        )?;
        self.conn.execute("DELETE FROM measurement_lines WHERE id = ?1", [measurement_id])?;
        self.log_command(actor, "measurement_delete", "measurement_line", Some(measurement_id), &format!("Deleted measurement id={measurement_id}"), None)?;
        self.sync_position_from_measurements(pos_id)
    }

    // ==================== ADDRESSES (ANAGRAFICHE) ====================

    pub fn list_addresses(&self, address_type: Option<&str>, query: Option<&str>) -> Result<Vec<Address>> {
        let mut sql = String::from(
            "SELECT id, name, address_type, contact_person, street, post_code, place, country, email, phone, iban, vat_number
             FROM addresses WHERE 1=1",
        );
        let mut bind: Vec<rusqlite::types::Value> = Vec::new();
        if let Some(at) = address_type {
            if !at.trim().is_empty() {
                sql.push_str(" AND address_type = ?");
                bind.push(at.trim().to_lowercase().into());
            }
        }
        if let Some(q) = query {
            if !q.trim().is_empty() {
                sql.push_str(" AND (name LIKE ? OR COALESCE(place,'') LIKE ? OR COALESCE(email,'') LIKE ?)");
                let pat = format!("%{}%", q.trim());
                bind.push(pat.clone().into());
                bind.push(pat.clone().into());
                bind.push(pat.into());
            }
        }
        sql.push_str(" ORDER BY name ASC LIMIT 500");
        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt.query_map(rusqlite::params_from_iter(bind), |r| {
            Ok(Address {
                id: r.get(0)?,
                name: r.get(1)?,
                address_type: r.get(2)?,
                contact_person: r.get(3)?,
                street: r.get(4)?,
                post_code: r.get(5)?,
                place: r.get(6)?,
                country: r.get(7)?,
                email: r.get(8)?,
                phone: r.get(9)?,
                iban: r.get(10)?,
                vat_number: r.get(11)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn create_address(
        &self,
        actor: &str,
        name: &str,
        address_type: &str,
        contact_person: Option<&str>,
        street: Option<&str>,
        post_code: Option<&str>,
        place: Option<&str>,
        country: Option<&str>,
        email: Option<&str>,
        phone: Option<&str>,
        iban: Option<&str>,
        vat_number: Option<&str>,
    ) -> Result<Address> {
        let ts = now_iso();
        let ctry = country.unwrap_or("CH");
        self.conn.execute(
            "INSERT INTO addresses (name, address_type, contact_person, street, post_code, place, country, email, phone, iban, vat_number, created_at)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12)",
            params![name, address_type, contact_person, street, post_code, place, ctry, email, phone, iban, vat_number, ts],
        )?;
        let id = self.conn.last_insert_rowid();
        self.log_command(actor, "address_create", "address", Some(id), &format!("Created address {name} ({address_type})"), None)?;
        Ok(Address {
            id,
            name: name.into(),
            address_type: address_type.into(),
            contact_person: contact_person.map(Into::into),
            street: street.map(Into::into),
            post_code: post_code.map(Into::into),
            place: place.map(Into::into),
            country: ctry.into(),
            email: email.map(Into::into),
            phone: phone.map(Into::into),
            iban: iban.map(Into::into),
            vat_number: vat_number.map(Into::into),
        })
    }

    // ==================== PRICE ANALYSES (KALKULATION) ====================

    pub fn get_price_analysis(&self, position_id: i64) -> Result<Option<SavedPriceAnalysis>> {
        let res = self.conn.query_row(
            "SELECT id, position_id, salary_hours, salary_rate_chf, salary_supplement_pct,
                    material_cost_chf, material_supplement_pct, inventory_cost_chf, inventory_supplement_pct,
                    subcontractor_cost_chf, subcontractor_supplement_pct, risk_profit_pct, unit_price_final
             FROM price_analyses WHERE position_id = ?1 ORDER BY id DESC LIMIT 1",
            [position_id],
            |r| {
                Ok(SavedPriceAnalysis {
                    id: r.get(0)?,
                    position_id: r.get(1)?,
                    salary_hours: dec_from(&r.get::<_, String>(2)?),
                    salary_rate_chf: dec_from(&r.get::<_, String>(3)?),
                    salary_supplement_pct: dec_from(&r.get::<_, String>(4)?),
                    material_cost_chf: dec_from(&r.get::<_, String>(5)?),
                    material_supplement_pct: dec_from(&r.get::<_, String>(6)?),
                    inventory_cost_chf: dec_from(&r.get::<_, String>(7)?),
                    inventory_supplement_pct: dec_from(&r.get::<_, String>(8)?),
                    subcontractor_cost_chf: dec_from(&r.get::<_, String>(9)?),
                    subcontractor_supplement_pct: dec_from(&r.get::<_, String>(10)?),
                    risk_profit_pct: dec_from(&r.get::<_, String>(11)?),
                    unit_price_final: dec_from(&r.get::<_, String>(12)?),
                })
            },
        );
        match res {
            Ok(v) => Ok(Some(v)),
            Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
            Err(e) => Err(e.into()),
        }
    }

    pub fn save_price_analysis(
        &self,
        actor: &str,
        position_id: i64,
        input: &PriceAnalysisInput,
        apply_to_position: bool,
    ) -> Result<SavedPriceAnalysis> {
        let calc = calculate_price_analysis(input, &RoundingTable::swiss_unit_price_default());
        self.conn.execute("DELETE FROM price_analyses WHERE position_id = ?1", [position_id])?;
        self.conn.execute(
            "INSERT INTO price_analyses
             (position_id, salary_hours, salary_rate_chf, salary_supplement_pct,
              material_cost_chf, material_supplement_pct, inventory_cost_chf, inventory_supplement_pct,
              subcontractor_cost_chf, subcontractor_supplement_pct, risk_profit_pct, unit_price_final)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12)",
            params![
                position_id,
                input.salary_hours.to_string(),
                input.salary_rate_chf.to_string(),
                input.salary_supplement_pct.to_string(),
                input.material_cost_chf.to_string(),
                input.material_supplement_pct.to_string(),
                input.inventory_cost_chf.to_string(),
                input.inventory_supplement_pct.to_string(),
                input.subcontractor_cost_chf.to_string(),
                input.subcontractor_supplement_pct.to_string(),
                input.risk_profit_pct.to_string(),
                calc.unit_price_final.to_string(),
            ],
        )?;
        let id = self.conn.last_insert_rowid();
        if apply_to_position {
            self.update_position(actor, position_id, None, Some(calc.unit_price_final), None, None, None)?;
        }
        self.log_command(
            actor,
            "price_analysis_save",
            "price_analysis",
            Some(id),
            &format!("Saved Kalkulation for position {position_id}: CHF {}", calc.unit_price_final),
            None,
        )?;
        Ok(SavedPriceAnalysis {
            id,
            position_id,
            salary_hours: input.salary_hours,
            salary_rate_chf: input.salary_rate_chf,
            salary_supplement_pct: input.salary_supplement_pct,
            material_cost_chf: input.material_cost_chf,
            material_supplement_pct: input.material_supplement_pct,
            inventory_cost_chf: input.inventory_cost_chf,
            inventory_supplement_pct: input.inventory_supplement_pct,
            subcontractor_cost_chf: input.subcontractor_cost_chf,
            subcontractor_supplement_pct: input.subcontractor_supplement_pct,
            risk_profit_pct: input.risk_profit_pct,
            unit_price_final: calc.unit_price_final,
        })
    }

    // ==================== BKP COST CONTROL (KOSTENKONTROLLE) ====================

    pub fn list_cost_control(&self, project_id: i64) -> Result<Vec<CostControlBudget>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, project_id, bkp_code, description, budget_chf, awarded_chf, variations_chf, billed_chf, forecast_chf
             FROM cost_control_budgets WHERE project_id = ?1 ORDER BY bkp_code ASC",
        )?;
        let rows = stmt.query_map([project_id], |r| {
            let budget = dec_from(&r.get::<_, String>(4)?);
            let awarded = dec_from(&r.get::<_, String>(5)?);
            let variations = dec_from(&r.get::<_, String>(6)?);
            let billed = dec_from(&r.get::<_, String>(7)?);
            let forecast = dec_from(&r.get::<_, String>(8)?);
            Ok(CostControlBudget {
                id: r.get(0)?,
                project_id: r.get(1)?,
                bkp_code: r.get(2)?,
                description: r.get(3)?,
                budget_chf: budget,
                awarded_chf: awarded,
                variations_chf: variations,
                billed_chf: billed,
                forecast_chf: forecast,
                variance_chf: (budget - forecast).round_dp(2),
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn upsert_cost_control(
        &self,
        actor: &str,
        project_id: i64,
        bkp_code: &str,
        description: &str,
        budget_chf: Decimal,
        awarded_chf: Decimal,
        variations_chf: Decimal,
        billed_chf: Decimal,
        forecast_chf: Option<Decimal>,
    ) -> Result<CostControlBudget> {
        let forecast = forecast_chf.unwrap_or_else(|| (awarded_chf + variations_chf).max(billed_chf).round_dp(2));
        let existing: Option<i64> = self
            .conn
            .query_row(
                "SELECT id FROM cost_control_budgets WHERE project_id = ?1 AND bkp_code = ?2",
                params![project_id, bkp_code],
                |r| r.get(0),
            )
            .ok();
        let id = if let Some(eid) = existing {
            self.conn.execute(
                "UPDATE cost_control_budgets
                 SET description=?1, budget_chf=?2, awarded_chf=?3, variations_chf=?4, billed_chf=?5, forecast_chf=?6
                 WHERE id=?7",
                params![
                    description,
                    budget_chf.to_string(),
                    awarded_chf.to_string(),
                    variations_chf.to_string(),
                    billed_chf.to_string(),
                    forecast.to_string(),
                    eid
                ],
            )?;
            eid
        } else {
            self.conn.execute(
                "INSERT INTO cost_control_budgets
                 (project_id, bkp_code, description, budget_chf, awarded_chf, variations_chf, billed_chf, forecast_chf)
                 VALUES (?1,?2,?3,?4,?5,?6,?7,?8)",
                params![
                    project_id,
                    bkp_code,
                    description,
                    budget_chf.to_string(),
                    awarded_chf.to_string(),
                    variations_chf.to_string(),
                    billed_chf.to_string(),
                    forecast.to_string()
                ],
            )?;
            self.conn.last_insert_rowid()
        };
        self.log_command(actor, "cost_control_upsert", "cost_control", Some(id), &format!("Updated BKP {bkp_code} budget={budget_chf} forecast={forecast}"), None)?;
        Ok(CostControlBudget {
            id,
            project_id,
            bkp_code: bkp_code.into(),
            description: description.into(),
            budget_chf,
            awarded_chf,
            variations_chf,
            billed_chf,
            forecast_chf: forecast,
            variance_chf: (budget_chf - forecast).round_dp(2),
        })
    }

    /// Aggregate project document amounts by BKP/CCC code:
    /// - Awarded (`appaltato`): `CO` (Conferma ordinazione) documents; if no `CO` exists yet, falls back to the latest `OF` (avoids double-counting competing bids).
    /// - Billed (`fatturato`): `SI`, `AC`, `FS`, `FA`, `FF`, `FR` documents.
    pub fn sync_cost_control_from_documents(&self, actor: &str, project_id: i64) -> Result<Vec<CostControlBudget>> {
        let has_co: bool = self.conn.query_row(
            "SELECT COUNT(*) > 0 FROM documents WHERE project_id = ?1 AND doc_type = 'CO'",
            [project_id],
            |r| r.get(0),
        )?;
        let fallback_of_id: Option<i64> = if has_co {
            None
        } else {
            self.conn
                .query_row(
                    "SELECT id FROM documents WHERE project_id = ?1 AND doc_type = 'OF' ORDER BY id DESC LIMIT 1",
                    [project_id],
                    |r| r.get(0),
                )
                .ok()
        };
        let mut stmt = self.conn.prepare(
            "SELECT COALESCE(NULLIF(p.bkp_code, ''), p.chapter_code) AS bkp,
                    d.id,
                    d.doc_type,
                    p.amount
             FROM document_positions p
             JOIN documents d ON p.document_id = d.id
             WHERE d.project_id = ?1 AND p.is_alternative = 0 AND p.unit IS NOT NULL",
        )?;
        let mut awarded_map: std::collections::BTreeMap<String, Decimal> = std::collections::BTreeMap::new();
        let mut billed_map: std::collections::BTreeMap<String, Decimal> = std::collections::BTreeMap::new();
        let rows = stmt.query_map([project_id], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, i64>(1)?,
                r.get::<_, String>(2)?,
                dec_from(&r.get::<_, String>(3)?),
            ))
        })?;
        for row in rows {
            let (bkp, did, dt, amt) = row?;
            match dt.as_str() {
                "SI" | "AC" | "FS" | "FA" | "FF" | "FR" => {
                    *billed_map.entry(bkp).or_insert(Decimal::ZERO) += amt;
                }
                "CO" => {
                    *awarded_map.entry(bkp).or_insert(Decimal::ZERO) += amt;
                }
                "OF" if fallback_of_id == Some(did) => {
                    *awarded_map.entry(bkp).or_insert(Decimal::ZERO) += amt;
                }
                _ => {}
            }
        }
        let mut all_keys: std::collections::BTreeSet<String> = awarded_map.keys().cloned().collect();
        all_keys.extend(billed_map.keys().cloned());
        for bkp in all_keys {
            let awarded = awarded_map.get(&bkp).copied().unwrap_or(Decimal::ZERO).round_dp(2);
            let billed = billed_map.get(&bkp).copied().unwrap_or(Decimal::ZERO).round_dp(2);
            let existing: Option<(String, Decimal, Decimal)> = self
                .conn
                .query_row(
                    "SELECT description, budget_chf, variations_chf FROM cost_control_budgets WHERE project_id=?1 AND bkp_code=?2",
                    params![project_id, &bkp],
                    |r| Ok((r.get(0)?, dec_from(&r.get::<_, String>(1)?), dec_from(&r.get::<_, String>(2)?))),
                )
                .ok();
            let (desc, budget, vars) = if let Some(ex) = existing {
                ex
            } else {
                let bkp_name: String = self
                    .conn
                    .query_row(
                        "SELECT name FROM bkp_entries WHERE code = ?1 ORDER BY CASE language WHEN 'it' THEN 0 ELSE 1 END LIMIT 1",
                        [&bkp],
                        |r| r.get(0),
                    )
                    .unwrap_or_else(|_| format!("BKP / Cap. {bkp}"));
                (bkp_name, awarded, Decimal::ZERO)
            };
            self.upsert_cost_control(actor, project_id, &bkp, &desc, budget, awarded, vars, billed, None)?;
        }
        self.list_cost_control(project_id)
    }

    pub fn add_measurement(
        &self,
        actor: &str,
        position_id: i64,
        formula: &str,
        operator: &str,
        factor_pct: Decimal,
        remark: Option<&str>,
        plan_number: Option<&str>,
    ) -> Result<MeasurementLine> {
        let raw_qty = eval_formula(formula)?;
        let signed = if operator == "-" { -raw_qty.abs() } else { raw_qty };
        let qty = (signed * factor_pct / dec!(100)).round_dp(3);
        let next_ln: i32 = self.conn.query_row(
            "SELECT COALESCE(MAX(line_number), 0) + 1 FROM measurement_lines WHERE position_id = ?1",
            [position_id],
            |r| r.get(0),
        )?;
        self.conn.execute(
            "INSERT INTO measurement_lines (position_id, line_number, formula, operator, factor_pct, quantity, remark, plan_number)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8)",
            params![position_id, next_ln, formula, operator, factor_pct.to_string(), qty.to_string(), remark, plan_number],
        )?;
        let id = self.conn.last_insert_rowid();
        let undo = serde_json::json!({"position_id": position_id}).to_string();
        self.log_command(actor, "measurement_add", "measurement_line", Some(id), &format!("Added formula '{formula}' = {qty} to pos {position_id}"), Some(&undo))?;
        self.sync_position_from_measurements(position_id)?;
        Ok(MeasurementLine {
            id,
            position_id,
            line_number: next_ln,
            formula: formula.into(),
            operator: operator.into(),
            factor_pct,
            quantity: qty,
            remark: remark.map(Into::into),
            plan_number: plan_number.map(Into::into),
            location_code: None,
            category_code: None,
        })
    }

    pub fn sync_position_from_measurements(&self, position_id: i64) -> Result<()> {
        let mut stmt = self.conn.prepare("SELECT quantity FROM measurement_lines WHERE position_id = ?1")?;
        let mut sum = Decimal::ZERO;
        for q in stmt.query_map([position_id], |r| r.get::<_, String>(0))? {
            sum += dec_from(&q?);
        }
        let doc_id: i64 = self.conn.query_row(
            "SELECT document_id FROM document_positions WHERE id = ?1",
            [position_id],
            |r| r.get(0),
        )?;
        self.conn.execute(
            "UPDATE document_positions SET quantity = ?1, quantity_measured = ?1 WHERE id = ?2",
            params![sum.round_dp(3).to_string(), position_id],
        )?;
        self.recalculate_document(doc_id)?;
        Ok(())
    }

    pub fn set_document_conditions(
        &self,
        actor: &str,
        document_id: i64,
        discount_pct: Option<Decimal>,
        cash_discount_pct: Option<Decimal>,
        vat_pct: Option<Decimal>,
    ) -> Result<DocumentTotals> {
        if let Some(d) = discount_pct {
            self.conn.execute(
                "UPDATE conditions SET percentage = ?1, is_percentage = 1 WHERE document_id = ?2 AND category = 'discount'",
                params![d.to_string(), document_id],
            )?;
        }
        if let Some(s) = cash_discount_pct {
            self.conn.execute(
                "UPDATE conditions SET percentage = ?1, is_percentage = 1 WHERE document_id = ?2 AND category = 'cash_discount'",
                params![s.to_string(), document_id],
            )?;
        }
        if let Some(v) = vat_pct {
            self.conn.execute(
                "UPDATE conditions SET percentage = ?1, is_percentage = 1 WHERE document_id = ?2 AND category = 'vat'",
                params![v.to_string(), document_id],
            )?;
        }
        self.log_command(actor, "conditions_update", "document", Some(document_id), &format!("Updated conditions for document {document_id}"), None)?;
        self.recalculate_document(document_id)
    }

    pub fn recalculate_document(&self, document_id: i64) -> Result<DocumentTotals> {
        let mut full = self.get_full_document(document_id)?;
        let totals = calculate_document_totals(&mut full.positions, full.conditions);
        let tx = self.conn.unchecked_transaction()?;
        for p in &full.positions {
            tx.execute(
                "UPDATE document_positions SET amount = ?1 WHERE id = ?2",
                params![p.amount.to_string(), p.id],
            )?;
        }
        for c in &totals.conditions {
            tx.execute(
                "UPDATE conditions SET computed_amount = ?1, subtotal_after = ?2 WHERE id = ?3",
                params![c.computed_amount.to_string(), c.subtotal_after.to_string(), c.id],
            )?;
        }
        tx.execute(
            "UPDATE documents SET gross_total=?1, net_without_vat=?2, vat_total=?3, net_total=?4, updated_at=?5 WHERE id=?6",
            params![
                totals.gross_total.to_string(),
                totals.net_without_vat.to_string(),
                totals.vat_total.to_string(),
                totals.net_total.to_string(),
                now_iso(),
                document_id
            ],
        )?;
        tx.commit()?;
        Ok(totals)
    }

    /// Seed a small 100% synthetic, open-source demo database (ZERO CRB or private data).
    pub fn seed_demo(&self, language: &str) -> Result<()> {
        // [chapter, title 100, text 100, title 101, text 101, title 901, text 901,
        //  project, note, street, post code, town, document, subject, item, remark]
        let (lang, d): (&str, [&str; 16]) = match language {
            "de" => ("de", [
                "Demo — Baustellenarbeiten (Open-Source-Beispiel)", "Baustelleneinrichtung Demo",
                "Einrichten von Bauzaun und Baustellensignalisation (fiktive Open-Source-Daten).", "Bauzaun",
                "Liefern und Aufstellen eines mobilen Bauzauns h = 2.00 m (Demobeispiel).", "Reserveposition R Demo",
                "Individuelle Leistung im Reservefenster R (Demobeispiel).", "Wohnhaus Demo Metrika",
                "Open-Source-Demoprojekt", "Musterstrasse 1", "8000", "Zürich", "Demo-Offerte", "Baustelleneinrichtung Demo",
                "Liefern und Aufstellen eines mobilen Bauzauns h = 2.00 m", "Umfang Parzelle",
            ]),
            "fr" => ("fr", [
                "Démo — Travaux de chantier (exemple open source)", "Installation de chantier démo",
                "Pose de la clôture et de la signalisation de chantier (données fictives open source).", "Clôture périphérique",
                "Fourniture et pose d’une clôture de chantier mobile h = 2.00 m (exemple démo).", "Position de réserve R démo",
                "Prestation personnalisée dans la fenêtre de réserve R (exemple démo).", "Résidence Démo Metrika",
                "Projet de démonstration open source", "Rue de l’Exemple 1", "1200", "Genève", "Offre de démonstration",
                "Installation de chantier démo", "Fourniture et pose d’une clôture de chantier mobile h = 2.00 m", "Périmètre de la parcelle",
            ]),
            "en" => ("en", [
                "Demo — Site works (open-source example)", "Demo site set-up",
                "Installation of site fencing and signage (fictitious open-source data).", "Perimeter fence",
                "Supply and installation of modular site fencing h = 2.00 m (demo example).", "Demo reserve item R",
                "Custom work in reserve window R (demo example).", "Metrika Demo Residence",
                "Open-source demo project", "Example Street 1", "8000", "Zurich", "Demo offer", "Demo site set-up",
                "Supply and installation of modular site fencing h = 2.00 m", "Plot perimeter",
            ]),
            _ => ("it", [
                "Demo — Opere di cantiere (esempio open-source)", "Allestimento cantiere demo",
                "Installazione recinzione e segnaletica di cantiere (dato fittizio open-source).", "Recinzione perimetrale",
                "Fornitura e posa recinzione modulare di cantiere h = 2.00 m (esempio demo).", "Posizione riserva R demo",
                "Prestazione personalizzata in finestra di riserva R (esempio demo).", "Residenza Demo Metrika",
                "Progetto dimostrativo open-source", "Via Esempio 1", "6900", "Lugano", "Offerta Demo", "Impianto cantiere demo",
                "Fornitura e posa recinzione modulare di cantiere h = 2.00 m", "Perimetro lotto",
            ]),
        };
        let ts = now_iso();
        self.conn.execute(
            "INSERT OR IGNORE INTO cpn_chapters (id, code, edition_year, version_year, revision, name, language, installed)
             VALUES (1, '901', 2026, 2026, 1, ?1, ?2, 1)",
            params![d[0], lang],
        )?;
        let demo_positions = [
            ("100000", "100.000", 0, None, d[1], d[2]),
            ("111101", "111.101", 0, Some("m"), d[3], d[4]),
            ("111901", "111.901", 1, Some("up"), d[5], d[6]),
        ];
        for (code, fmt, is_r, unit, title, text) in demo_positions {
            self.conn.execute(
                "INSERT INTO cpn_positions (chapter_id, pos_code, pos_formatted, is_reserve, unit, search_title, full_text)
                 VALUES (1, ?1, ?2, ?3, ?4, ?5, ?6)",
                params![code, fmt, is_r, unit, title, text],
            )?;
            let pid = self.conn.last_insert_rowid();
            self.conn.execute(
                "INSERT INTO cpn_fts (chapter_code, chapter_name, pos_formatted, search_title, full_text, language, version_year, edition_year, unit, is_reserve, position_id)
                 VALUES ('901', ?7, ?1, ?2, ?3, ?8, 2026, 2026, ?4, ?5, ?6)",
                params![fmt, title, text, unit.unwrap_or(""), is_r, pid, d[0], lang],
            )?;
        }
        let proj = self.create_project("cli", "DEMO-001", d[7], Some(d[8]), Some(d[9]), Some(d[10]), Some(d[11]))?;
        let doc = self.create_document("cli", proj.id, "001.26", "OF", d[12], Some(d[13]), lang, dec!(8.1))?;
        let pos = self.add_position("cli", doc.id, "901", "111.101", "cpn", false, d[14], Some("m"), dec!(100), dec!(45.00), Some("211"))?;
        self.add_measurement("cli", pos.id, "45+35+20", "+", dec!(100), Some(d[15]), Some("P-01"))?;
        self.log_command("cli", "seed_demo", "system", None, &format!("Seeded demo database at {ts}"), None)?;
        Ok(())
    }
}

#[cfg(test)]
mod demo_language_tests {
    use super::*;

    #[test]
    fn demo_project_follows_the_language() {
        for (lang, title) in [("it", "Offerta Demo"), ("de", "Demo-Offerte"), ("fr", "Offre de démonstration"), ("en", "Demo offer")] {
            let path = std::env::temp_dir().join(format!("metrika_demo_{lang}_{}.db", std::process::id()));
            let _ = std::fs::remove_file(&path);
            let db = MetrikaDb::open(&path).unwrap();
            db.seed_demo(lang).unwrap();
            let (t, l): (String, String) = db
                .conn
                .query_row("SELECT title, language FROM documents LIMIT 1", [], |r| Ok((r.get(0)?, r.get(1)?)))
                .unwrap();
            assert_eq!((t.as_str(), l.as_str()), (title, lang));
            let _ = std::fs::remove_file(&path);
        }
    }
}
