use anyhow::{anyhow, Result};
use chrono::Utc;
use metrika_core::*;
use rusqlite::params;
use rust_decimal::Decimal;
use rust_decimal_macros::dec;
use serde::{Deserialize, Serialize};
use std::str::FromStr;

use crate::repo::MetrikaDb;

fn dec_from(s: &str) -> Decimal {
    Decimal::from_str(s.trim()).unwrap_or(Decimal::ZERO)
}

fn now_iso() -> String {
    Utc::now().to_rfc3339()
}

/// Swiss recursive Modulo 10 check digit (SIX QR-Bill QRR 27-digit reference).
pub fn swiss_mod10_check_digit(digits: &str) -> char {
    const TABLE: [usize; 10] = [0, 9, 4, 6, 8, 2, 7, 1, 3, 5];
    let mut carry = 0usize;
    for ch in digits.chars() {
        if let Some(d) = ch.to_digit(10) {
            carry = TABLE[(carry + d as usize) % 10];
        }
    }
    let check = (10 - carry) % 10;
    std::char::from_digit(check as u32, 10).unwrap_or('0')
}

/// Generate a valid 27-digit Swiss QRR reference from project_id + document_id + situation_number.
pub fn generate_qrr_reference(project_id: i64, document_id: i64, situation_number: i32) -> String {
    let base = format!(
        "210000{:06}{:08}{:06}",
        (project_id.abs() % 1_000_000),
        (document_id.abs() % 100_000_000),
        (situation_number.abs() % 1_000_000)
    );
    let check = swiss_mod10_check_digit(&base);
    format!("{base}{check}")
}

/// Compute ordered 5-level CRB/CPN ancestor codes for a 6-digit position code (e.g. `511111` ->
/// `["000000", "500000", "510000", "511000", "511100", "511110", "511111"]`).
pub fn cpn_ancestor_codes(pos_code: &str) -> Vec<String> {
    let digits: String = pos_code.chars().filter(|c| c.is_ascii_digit()).collect();
    if digits.len() != 6 {
        return vec![pos_code.replace('.', "")];
    }
    let mut seq = Vec::with_capacity(7);
    let push_uniq = |seq: &mut Vec<String>, s: String| {
        if !seq.contains(&s) {
            seq.push(s);
        }
    };
    push_uniq(&mut seq, "000000".into());
    push_uniq(&mut seq, format!("{}00000", &digits[0..1]));
    push_uniq(&mut seq, format!("{}0000", &digits[0..2]));
    push_uniq(&mut seq, format!("{}000", &digits[0..3]));
    push_uniq(&mut seq, format!("{}00", &digits[0..4]));
    push_uniq(&mut seq, format!("{}0", &digits[0..5]));
    push_uniq(&mut seq, digits);
    seq
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AncestorInsertResult {
    pub inserted_positions: Vec<DocumentPosition>,
    pub skipped_existing: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GlobalModifyResult {
    pub affected_count: usize,
    pub totals: DocumentTotals,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeleteDocumentResult {
    pub deleted_document_id: i64,
    pub project_id: i64,
    pub doc_type: String,
    pub number: String,
    pub title: String,
    pub positions_deleted: usize,
    pub chapters_deleted: usize,
    pub unlinked_children: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeleteChapterResult {
    pub document_id: i64,
    pub chapter_code: String,
    pub positions_deleted: usize,
    pub totals: DocumentTotals,
}

impl MetrikaDb {
    // ==================== COMPANY PROFILE (MITTENTE / QR-IBAN) ====================

    pub fn get_company_profile(&self) -> Result<CompanyProfile> {
        let res = self.conn.query_row(
            "SELECT id, name, street, house_number, post_code, place, country, email, phone,
                    website, iban, qr_iban, vat_number, payment_days, footer_text
             FROM company_profile WHERE id = 1",
            [],
            |r| {
                Ok(CompanyProfile {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    street: r.get(2)?,
                    house_number: r.get(3)?,
                    post_code: r.get(4)?,
                    place: r.get(5)?,
                    country: r.get(6)?,
                    email: r.get(7)?,
                    phone: r.get(8)?,
                    website: r.get(9)?,
                    iban: r.get(10)?,
                    qr_iban: r.get(11)?,
                    vat_number: r.get(12)?,
                    payment_days: r.get(13)?,
                    footer_text: r.get(14)?,
                })
            },
        );
        match res {
            Ok(p) => Ok(p),
            Err(_) => Ok(CompanyProfile::default()),
        }
    }

    pub fn save_company_profile(&self, actor: &str, p: &CompanyProfile) -> Result<CompanyProfile> {
        self.conn.execute(
            "INSERT INTO company_profile
             (id, name, street, house_number, post_code, place, country, email, phone, website, iban, qr_iban, vat_number, payment_days, footer_text)
             VALUES (1, ?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14)
             ON CONFLICT(id) DO UPDATE SET
               name=excluded.name, street=excluded.street, house_number=excluded.house_number,
               post_code=excluded.post_code, place=excluded.place, country=excluded.country,
               email=excluded.email, phone=excluded.phone, website=excluded.website,
               iban=excluded.iban, qr_iban=excluded.qr_iban, vat_number=excluded.vat_number,
               payment_days=excluded.payment_days, footer_text=excluded.footer_text",
            params![
                p.name, p.street, p.house_number, p.post_code, p.place, p.country,
                p.email, p.phone, p.website, p.iban, p.qr_iban, p.vat_number,
                p.payment_days, p.footer_text
            ],
        )?;
        self.log_command(actor, "company_profile_save", "company", Some(1), &format!("Updated company profile: {}", p.name), None)?;
        self.get_company_profile()
    }

    // ==================== PROJECT & DOCUMENT HEADERS ====================

    #[allow(clippy::too_many_arguments)]
    pub fn update_project_details(
        &self,
        actor: &str,
        project_id: i64,
        name: Option<&str>,
        description: Option<&str>,
        street: Option<&str>,
        post_code: Option<&str>,
        place: Option<&str>,
        client_address_id: Option<i64>,
        architect_address_id: Option<i64>,
        engineer_address_id: Option<i64>,
        deadline_offer: Option<&str>,
        work_start: Option<&str>,
        status: Option<&str>,
    ) -> Result<Project> {
        let cur = self.get_project(project_id)?;
        self.conn.execute(
            "UPDATE projects SET name=?1, description=?2, street=?3, post_code=?4, place=?5,
                    client_address_id=?6, architect_address_id=?7, engineer_address_id=?8,
                    deadline_offer=?9, work_start=?10, status=?11, updated_at=?12
             WHERE id=?13",
            params![
                name.unwrap_or(&cur.name),
                description.map(String::from).or(cur.description),
                street.map(String::from).or(cur.street),
                post_code.map(String::from).or(cur.post_code),
                place.map(String::from).or(cur.place),
                client_address_id.or(cur.client_address_id),
                architect_address_id.or(cur.architect_address_id),
                engineer_address_id.or(cur.engineer_address_id),
                deadline_offer.map(String::from).or(cur.deadline_offer),
                work_start.map(String::from).or(cur.work_start),
                status.unwrap_or(&cur.status),
                now_iso(),
                project_id,
            ],
        )?;
        self.log_command(actor, "project_update", "project", Some(project_id), &format!("Updated project id={project_id}"), None)?;
        self.get_project(project_id)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn update_document_header(
        &self,
        actor: &str,
        document_id: i64,
        title: Option<&str>,
        number: Option<&str>,
        subject: Option<&str>,
        status: Option<&str>,
        payment_days: Option<i32>,
        due_date: Option<&str>,
        start_text: Option<&str>,
        end_text: Option<&str>,
        notes: Option<&str>,
    ) -> Result<Document> {
        let cur = self.get_full_document(document_id)?.document;
        let next_title = title
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(&cur.title);
        let next_number = number
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(&cur.number);
        self.conn.execute(
            "UPDATE documents SET title=?1, number=?2, subject=?3, status=?4, payment_days=?5, due_date=?6,
                    start_text=?7, end_text=?8, notes=?9, updated_at=?10
             WHERE id=?11",
            params![
                next_title,
                next_number,
                subject.map(String::from).or(cur.subject),
                status.unwrap_or(&cur.status),
                payment_days.unwrap_or(cur.payment_days),
                due_date.map(String::from).or(cur.due_date),
                start_text.map(String::from).or(cur.start_text),
                end_text.map(String::from).or(cur.end_text),
                notes.map(String::from).or(cur.notes),
                now_iso(),
                document_id,
            ],
        )?;
        let undo = if next_title != cur.title || next_number != cur.number {
            Some(
                serde_json::json!({
                    "old_title": cur.title,
                    "old_number": cur.number,
                })
                .to_string(),
            )
        } else {
            None
        };
        let action = if undo.is_some() && subject.is_none() && status.is_none() && payment_days.is_none() && due_date.is_none() && start_text.is_none() && end_text.is_none() && notes.is_none() {
            "document_rename"
        } else {
            "document_header_update"
        };
        self.log_command(
            actor,
            action,
            "document",
            Some(document_id),
            &format!("Updated header/name of doc {document_id}: {next_number} — {next_title}"),
            undo.as_deref(),
        )?;
        Ok(self.get_full_document(document_id)?.document)
    }

    pub fn rename_document(
        &self,
        actor: &str,
        document_id: i64,
        title: Option<&str>,
        number: Option<&str>,
    ) -> Result<Document> {
        if title.map(|s| s.trim().is_empty()).unwrap_or(true)
            && number.map(|s| s.trim().is_empty()).unwrap_or(true)
        {
            return Err(anyhow!("Specificare almeno un nuovo titolo o numero documento"));
        }
        self.update_document_header(
            actor,
            document_id,
            title,
            number,
            None,
            None,
            None,
            None,
            None,
            None,
            None,
        )
    }

    pub fn delete_document(
        &self,
        actor: &str,
        document_id: i64,
    ) -> Result<DeleteDocumentResult> {
        let cur = self.get_full_document(document_id)?;
        let positions_deleted = cur.positions.len();
        let chapters_deleted = cur.chapters.len();
        let unlinked_children: usize = self.conn.query_row(
            "SELECT COUNT(*) FROM documents WHERE parent_document_id = ?1",
            [document_id],
            |r| r.get::<_, i64>(0),
        )? as usize;

        let tx = self.conn.unchecked_transaction()?;
        tx.execute(
            "UPDATE documents SET parent_document_id = NULL WHERE parent_document_id = ?1",
            [document_id],
        )?;
        tx.execute(
            "UPDATE regie_reports SET invoice_document_id = NULL WHERE invoice_document_id = ?1",
            [document_id],
        )?;
        tx.execute(
            "UPDATE pdf_takeoff_measurements SET position_id = NULL
             WHERE position_id IN (SELECT id FROM document_positions WHERE document_id = ?1)",
            [document_id],
        )?;
        tx.execute(
            "DELETE FROM measurement_lines
             WHERE position_id IN (SELECT id FROM document_positions WHERE document_id = ?1)",
            [document_id],
        )?;
        tx.execute(
            "DELETE FROM price_analyses
             WHERE position_id IN (SELECT id FROM document_positions WHERE document_id = ?1)",
            [document_id],
        )?;
        tx.execute("DELETE FROM conditions WHERE document_id = ?1", [document_id])?;
        tx.execute("DELETE FROM document_positions WHERE document_id = ?1", [document_id])?;
        tx.execute("DELETE FROM document_chapters WHERE document_id = ?1", [document_id])?;
        tx.execute("DELETE FROM documents WHERE id = ?1", [document_id])?;
        tx.commit()?;

        self.log_command(
            actor,
            "document_delete",
            "document",
            Some(document_id),
            &format!(
                "Deleted document [{}] {} — {} ({positions_deleted} pos., {chapters_deleted} cap., {unlinked_children} collegati scollegati)",
                cur.document.doc_type, cur.document.number, cur.document.title
            ),
            None,
        )?;

        Ok(DeleteDocumentResult {
            deleted_document_id: document_id,
            project_id: cur.document.project_id,
            doc_type: cur.document.doc_type,
            number: cur.document.number,
            title: cur.document.title,
            positions_deleted,
            chapters_deleted,
            unlinked_children,
        })
    }

    pub fn delete_document_chapter(
        &self,
        actor: &str,
        document_id: i64,
        chapter_code: &str,
    ) -> Result<DeleteChapterResult> {
        let code = chapter_code.trim();
        if code.is_empty() {
            return Err(anyhow!("Codice capitolo vuoto"));
        }

        // Snapshot chapter + positions + measurements + price analyses for lossless 1-click Undo
        let ch_snap: Option<serde_json::Value> = self
            .conn
            .query_row(
                "SELECT code, edition_year, version_year, name, language, user_defined, sort_order
                 FROM document_chapters WHERE document_id = ?1 AND code = ?2 LIMIT 1",
                params![document_id, code],
                |r| {
                    Ok(serde_json::json!({
                        "code": r.get::<_, String>(0)?,
                        "edition_year": r.get::<_, i32>(1)?,
                        "version_year": r.get::<_, i32>(2)?,
                        "name": r.get::<_, String>(3)?,
                        "language": r.get::<_, String>(4)?,
                        "user_defined": r.get::<_, i32>(5)?,
                        "sort_order": r.get::<_, i32>(6)?,
                    }))
                },
            )
            .ok();

        let mut pos_stmt = self.conn.prepare(
            "SELECT id, pos_number, line_type, is_reserve, is_alternative, variant_group,
                    description, unit, quantity, quantity_measured, unit_price, amount,
                    vat_code, bkp_code, eccc_code, ecodevis_code, price_type, quantity_type,
                    quantity_contract, quantity_previous, remark, sort_order
             FROM document_positions
             WHERE document_id = ?1 AND chapter_code = ?2
             ORDER BY sort_order, id",
        )?;
        let pos_rows: Vec<(i64, serde_json::Value)> = pos_stmt
            .query_map(params![document_id, code], |r| {
                let pid: i64 = r.get(0)?;
                Ok((
                    pid,
                    serde_json::json!({
                        "pos_number": r.get::<_, String>(1)?,
                        "line_type": r.get::<_, String>(2)?,
                        "is_reserve": r.get::<_, i64>(3)? != 0,
                        "is_alternative": r.get::<_, i64>(4)? != 0,
                        "variant_group": r.get::<_, Option<String>>(5)?,
                        "description": r.get::<_, String>(6)?,
                        "unit": r.get::<_, Option<String>>(7)?,
                        "quantity": r.get::<_, String>(8)?,
                        "quantity_measured": r.get::<_, String>(9)?,
                        "unit_price": r.get::<_, String>(10)?,
                        "amount": r.get::<_, String>(11)?,
                        "vat_code": r.get::<_, String>(12)?,
                        "bkp_code": r.get::<_, Option<String>>(13)?,
                        "eccc_code": r.get::<_, Option<String>>(14)?,
                        "ecodevis_code": r.get::<_, Option<String>>(15)?,
                        "price_type": r.get::<_, String>(16)?,
                        "quantity_type": r.get::<_, String>(17)?,
                        "quantity_contract": r.get::<_, String>(18)?,
                        "quantity_previous": r.get::<_, String>(19)?,
                        "remark": r.get::<_, Option<String>>(20)?,
                        "sort_order": r.get::<_, i64>(21)?,
                    }),
                ))
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        drop(pos_stmt);

        if ch_snap.is_none() && pos_rows.is_empty() {
            return Err(anyhow!("Capitolo '{code}' non trovato nel documento {document_id}"));
        }

        let mut pos_snapshots = Vec::with_capacity(pos_rows.len());
        for (pid, mut pjson) in pos_rows {
            let mut m_stmt = self.conn.prepare(
                "SELECT line_number, formula, operator, factor_pct, quantity, remark, plan_number, location_code, category_code
                 FROM measurement_lines WHERE position_id = ?1 ORDER BY line_number, id",
            )?;
            let meas: Vec<serde_json::Value> = m_stmt
                .query_map([pid], |r| {
                    Ok(serde_json::json!({
                        "line_number": r.get::<_, i64>(0)?,
                        "formula": r.get::<_, String>(1)?,
                        "operator": r.get::<_, String>(2)?,
                        "factor_pct": r.get::<_, String>(3)?,
                        "quantity": r.get::<_, String>(4)?,
                        "remark": r.get::<_, Option<String>>(5)?,
                        "plan_number": r.get::<_, Option<String>>(6)?,
                        "location_code": r.get::<_, Option<String>>(7)?,
                        "category_code": r.get::<_, Option<String>>(8)?,
                    }))
                })?
                .collect::<std::result::Result<Vec<_>, _>>()?;
            drop(m_stmt);

            let mut pa_stmt = self.conn.prepare(
                "SELECT salary_hours, salary_rate_chf, salary_supplement_pct,
                        material_cost_chf, material_supplement_pct,
                        inventory_cost_chf, inventory_supplement_pct,
                        subcontractor_cost_chf, subcontractor_supplement_pct,
                        risk_profit_pct, unit_price_final
                 FROM price_analyses WHERE position_id = ?1",
            )?;
            let pas: Vec<serde_json::Value> = pa_stmt
                .query_map([pid], |r| {
                    Ok(serde_json::json!({
                        "salary_hours": r.get::<_, String>(0)?,
                        "salary_rate_chf": r.get::<_, String>(1)?,
                        "salary_supplement_pct": r.get::<_, String>(2)?,
                        "material_cost_chf": r.get::<_, String>(3)?,
                        "material_supplement_pct": r.get::<_, String>(4)?,
                        "inventory_cost_chf": r.get::<_, String>(5)?,
                        "inventory_supplement_pct": r.get::<_, String>(6)?,
                        "subcontractor_cost_chf": r.get::<_, String>(7)?,
                        "subcontractor_supplement_pct": r.get::<_, String>(8)?,
                        "risk_profit_pct": r.get::<_, String>(9)?,
                        "unit_price_final": r.get::<_, String>(10)?,
                    }))
                })?
                .collect::<std::result::Result<Vec<_>, _>>()?;
            drop(pa_stmt);

            if let Some(obj) = pjson.as_object_mut() {
                obj.insert("measurements".into(), serde_json::Value::Array(meas));
                obj.insert("price_analyses".into(), serde_json::Value::Array(pas));
            }
            pos_snapshots.push(pjson);
        }

        let positions_deleted = pos_snapshots.len();
        let undo_payload = serde_json::json!({
            "document_id": document_id,
            "chapter_code": code,
            "chapter": ch_snap,
            "positions": pos_snapshots,
        })
        .to_string();

        let tx = self.conn.unchecked_transaction()?;
        tx.execute(
            "UPDATE pdf_takeoff_measurements SET position_id = NULL
             WHERE position_id IN (SELECT id FROM document_positions WHERE document_id = ?1 AND chapter_code = ?2)",
            params![document_id, code],
        )?;
        tx.execute(
            "DELETE FROM measurement_lines
             WHERE position_id IN (SELECT id FROM document_positions WHERE document_id = ?1 AND chapter_code = ?2)",
            params![document_id, code],
        )?;
        tx.execute(
            "DELETE FROM price_analyses
             WHERE position_id IN (SELECT id FROM document_positions WHERE document_id = ?1 AND chapter_code = ?2)",
            params![document_id, code],
        )?;
        tx.execute(
            "DELETE FROM document_positions WHERE document_id = ?1 AND chapter_code = ?2",
            params![document_id, code],
        )?;
        tx.execute(
            "DELETE FROM document_chapters WHERE document_id = ?1 AND code = ?2",
            params![document_id, code],
        )?;
        tx.commit()?;

        self.log_command(
            actor,
            "chapter_delete",
            "document_chapter",
            Some(document_id),
            &format!("Deleted chapter {code} from document {document_id} ({positions_deleted} pos.)"),
            Some(&undo_payload),
        )?;

        let totals = self.recalculate_document(document_id)?;
        Ok(DeleteChapterResult {
            document_id,
            chapter_code: code.to_string(),
            positions_deleted,
            totals,
        })
    }

    pub fn update_position_metadata(
        &self,
        actor: &str,
        position_id: i64,
        price_type: Option<&str>,
        quantity_type: Option<&str>,
        remark: Option<&str>,
    ) -> Result<DocumentPosition> {
        let (doc_id, cur_pt, cur_qt, cur_rem): (i64, String, String, Option<String>) = self.conn.query_row(
            "SELECT document_id, price_type, quantity_type, remark FROM document_positions WHERE id=?1",
            [position_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )?;
        self.conn.execute(
            "UPDATE document_positions SET price_type=?1, quantity_type=?2, remark=?3 WHERE id=?4",
            params![
                price_type.unwrap_or(&cur_pt),
                quantity_type.unwrap_or(&cur_qt),
                remark.map(String::from).or(cur_rem),
                position_id,
            ],
        )?;
        self.log_command(actor, "position_meta_update", "document_position", Some(position_id), &format!("Updated metadata on pos {position_id}"), None)?;
        self.recalculate_document(doc_id)?;
        self.get_full_document(doc_id)?
            .positions
            .into_iter()
            .find(|p| p.id == position_id)
            .ok_or_else(|| anyhow!("Position {position_id} not found"))
    }

    pub fn get_address(&self, address_id: i64) -> Result<Option<Address>> {
        let res = self.conn.query_row(
            "SELECT id, name, address_type, contact_person, street, post_code, place, country, email, phone, iban, vat_number
             FROM addresses WHERE id=?1",
            [address_id],
            |r| {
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
            },
        );
        match res {
            Ok(a) => Ok(Some(a)),
            Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
            Err(e) => Err(e.into()),
        }
    }

    // ==================== HIERARCHICAL CPN INSERT ====================

    /// Insert a CPN position from the local catalog TOGETHER with all missing 5-level CRB ancestors
    /// (`000` -> `500` -> `510` -> `511` -> `511.100` -> `511.110` -> `511.111`) and keep chapter order sorted.
    #[allow(clippy::too_many_arguments)]
    pub fn add_cpn_position_with_ancestors(
        &self,
        actor: &str,
        document_id: i64,
        cpn_position_id: i64,
        as_reserve: bool,
        quantity: Decimal,
        unit_price: Decimal,
        custom_text: Option<&str>,
    ) -> Result<AncestorInsertResult> {
        let direct = self.conn.query_row(
            "SELECT c.id, c.code, c.edition_year, c.name, p.pos_code, p.pos_formatted, p.is_reserve, p.unit, p.full_text
             FROM cpn_positions p
             JOIN cpn_chapters c ON p.chapter_id = c.id
             WHERE p.id = ?1",
            [cpn_position_id],
            |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, i32>(2)?, r.get::<_, String>(3)?, r.get::<_, String>(4)?, r.get::<_, String>(5)?, r.get::<_, i64>(6)?, r.get::<_, Option<String>>(7)?, r.get::<_, String>(8)?)),
        );
        let (chapter_id, ch_code, ed_year, ch_name, target_code, target_fmt, target_is_r, target_unit, target_text) = match direct {
            Ok(row) => row,
            Err(_) => {
                // Fallback via cpn_fts position_id -> resolve exact cpn_positions row
                let (fc, fp, fl, fy): (String, String, String, i32) = self.conn.query_row(
                    "SELECT chapter_code, pos_formatted, language, version_year FROM cpn_fts WHERE position_id = ?1 LIMIT 1",
                    [cpn_position_id],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
                )?;
                self.conn.query_row(
                    "SELECT c.id, c.code, c.edition_year, c.name, p.pos_code, p.pos_formatted, p.is_reserve, p.unit, p.full_text
                     FROM cpn_positions p
                     JOIN cpn_chapters c ON p.chapter_id = c.id
                     WHERE c.code = ?1 AND p.pos_formatted = ?2 AND c.language = ?3 AND c.version_year = ?4
                     LIMIT 1",
                    params![fc, fp, fl, fy],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?, r.get(7)?, r.get(8)?)),
                )?
            }
        };

        let doc_ch_id = self.ensure_document_chapter(document_id, &ch_code, ed_year, Some(&ch_name))?;
        let ancestor_codes = cpn_ancestor_codes(&target_code);

        let mut inserted_ids = Vec::new();
        let mut skipped_existing = 0usize;

        for code in &ancestor_codes {
            let is_target = code == &target_code;
            let row_opt: Option<(String, i64, Option<String>, String)> = if is_target {
                Some((
                    target_fmt.clone(),
                    if as_reserve || target_is_r != 0 { 1 } else { 0 },
                    target_unit.clone(),
                    custom_text.map(String::from).unwrap_or_else(|| target_text.clone()),
                ))
            } else {
                self.conn
                    .query_row(
                        "SELECT pos_formatted, is_reserve, unit, full_text
                         FROM cpn_positions WHERE chapter_id = ?1 AND pos_code = ?2 LIMIT 1",
                        params![chapter_id, code],
                        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
                    )
                    .ok()
            };

            let Some((pos_fmt, is_r, unit_opt, desc)) = row_opt else {
                continue;
            };

            let exists: bool = self.conn.query_row(
                "SELECT COUNT(*) > 0 FROM document_positions WHERE document_id=?1 AND chapter_code=?2 AND pos_number=?3",
                params![document_id, &ch_code, &pos_fmt],
                |r| r.get(0),
            )?;
            if exists && !is_target {
                skipped_existing += 1;
                continue;
            }
            // If target already exists and user inserts again with custom_text/reserve, still allow adding or skip identical heading
            if exists && is_target && unit_opt.is_none() {
                skipped_existing += 1;
                continue;
            }

            let (q, pr, lt) = if is_target && unit_opt.is_some() {
                let lt = if is_r != 0 { "reserve_r" } else { "cpn" };
                (quantity, unit_price, lt)
            } else {
                (Decimal::ZERO, Decimal::ZERO, "heading")
            };
            let amt = (q * pr).round_dp(2);
            self.conn.execute(
                "INSERT INTO document_positions
                 (document_id, chapter_id, chapter_code, pos_number, line_type, is_reserve, description, unit, quantity, unit_price, amount, sort_order)
                 VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,999999)",
                params![
                    document_id, doc_ch_id, &ch_code, &pos_fmt, lt, is_r,
                    &desc, unit_opt.as_deref(), q.to_string(), pr.to_string(), amt.to_string()
                ],
            )?;
            inserted_ids.push(self.conn.last_insert_rowid());
        }

        // Re-sort positions inside document cleanly by (numeric chapter_code, pos_number, id)
        self.resort_document_positions(document_id)?;
        self.log_command(
            actor,
            "cpn_insert_hierarchical",
            "document",
            Some(document_id),
            &format!("Inserted {ch_code}.{target_fmt} + {} ancestor(s)", inserted_ids.len().saturating_sub(1)),
            None,
        )?;
        self.recalculate_document(document_id)?;

        let full = self.get_full_document(document_id)?;
        let inserted_positions = full
            .positions
            .into_iter()
            .filter(|p| inserted_ids.contains(&p.id))
            .collect();
        Ok(AncestorInsertResult {
            inserted_positions,
            skipped_existing,
        })
    }

    pub fn resort_document_positions(&self, document_id: i64) -> Result<()> {
        let mut stmt = self.conn.prepare(
            "SELECT id, chapter_code, pos_number FROM document_positions WHERE document_id=?1",
        )?;
        let mut items: Vec<(i64, i64, String, String)> = stmt
            .query_map([document_id], |r| {
                let id: i64 = r.get(0)?;
                let ch: String = r.get(1)?;
                let pos: String = r.get(2)?;
                let ch_num = ch.parse::<i64>().unwrap_or(999_999);
                Ok((id, ch_num, ch, pos))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        items.sort_by(|a, b| a.1.cmp(&b.1).then_with(|| a.2.cmp(&b.2)).then_with(|| a.3.cmp(&b.3)).then_with(|| a.0.cmp(&b.0)));
        let tx = self.conn.unchecked_transaction()?;
        for (idx, (id, _, _, _)) in items.iter().enumerate() {
            tx.execute(
                "UPDATE document_positions SET sort_order=?1 WHERE id=?2",
                params![(idx as i64) + 1, id],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    // ==================== EXTENDED CONDITIONS (RETENTION + ADVANCE DEDUCTION) ====================

    #[allow(clippy::too_many_arguments)]
    pub fn set_document_conditions_ext(
        &self,
        actor: &str,
        document_id: i64,
        discount_pct: Option<Decimal>,
        cash_discount_pct: Option<Decimal>,
        retention_pct: Option<Decimal>,
        advance_deduction_chf: Option<Decimal>,
        vat_pct: Option<Decimal>,
    ) -> Result<DocumentTotals> {
        let full = self.get_full_document(document_id)?;
        let has_retention = full.conditions.iter().any(|c| c.category == "retention");
        let has_advance = full.conditions.iter().any(|c| c.category == "advance_deduction");

        // Upgrade older condition sets seamlessly when retention or advance deduction is requested
        if (!has_retention && retention_pct.is_some()) || (!has_advance && advance_deduction_chf.is_some()) {
            let cur_disc = full.conditions.iter().find(|c| c.category == "discount").map(|c| c.percentage).unwrap_or(Decimal::ZERO);
            let cur_cash = full.conditions.iter().find(|c| c.category == "cash_discount").map(|c| c.percentage).unwrap_or(Decimal::ZERO);
            let cur_vat = full.conditions.iter().find(|c| c.category == "vat").map(|c| c.percentage).unwrap_or(dec!(8.1));
            self.conn.execute("DELETE FROM conditions WHERE document_id = ?1", [document_id])?;
            for mut c in default_swiss_conditions(document_id, cur_vat) {
                if c.category == "discount" { c.percentage = cur_disc; }
                if c.category == "cash_discount" { c.percentage = cur_cash; }
                self.conn.execute(
                    "INSERT INTO conditions (document_id, level, reference_level, category, name, operand, is_percentage, percentage, fixed_amount, computed_amount, subtotal_after, vat_code, include_in_total)
                     VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13)",
                    params![
                        document_id, c.level, c.reference_level, c.category, c.name, c.operand,
                        if c.is_percentage { 1 } else { 0 }, c.percentage.to_string(),
                        c.fixed_amount.to_string(), "0.00", "0.00", c.vat_code, 1
                    ],
                )?;
            }
        }

        if let Some(d) = discount_pct {
            self.conn.execute(
                "UPDATE conditions SET percentage=?1, is_percentage=1 WHERE document_id=?2 AND category='discount'",
                params![d.to_string(), document_id],
            )?;
        }
        if let Some(s) = cash_discount_pct {
            self.conn.execute(
                "UPDATE conditions SET percentage=?1, is_percentage=1 WHERE document_id=?2 AND category='cash_discount'",
                params![s.to_string(), document_id],
            )?;
        }
        if let Some(r) = retention_pct {
            self.conn.execute(
                "UPDATE conditions SET percentage=?1, is_percentage=1 WHERE document_id=?2 AND category='retention'",
                params![r.to_string(), document_id],
            )?;
            self.conn.execute(
                "UPDATE documents SET retention_pct=?1 WHERE id=?2",
                params![r.to_string(), document_id],
            )?;
        }
        if let Some(adv) = advance_deduction_chf {
            self.conn.execute(
                "UPDATE conditions SET fixed_amount=?1, is_percentage=0 WHERE document_id=?2 AND category='advance_deduction'",
                params![adv.to_string(), document_id],
            )?;
            self.conn.execute(
                "UPDATE documents SET previous_billed_chf=?1 WHERE id=?2",
                params![adv.to_string(), document_id],
            )?;
        }
        if let Some(v) = vat_pct {
            self.conn.execute(
                "UPDATE conditions SET percentage=?1, is_percentage=1 WHERE document_id=?2 AND category='vat'",
                params![v.to_string(), document_id],
            )?;
        }

        self.log_command(actor, "conditions_update", "document", Some(document_id), &format!("Updated extended Swiss conditions on doc {document_id}"), None)?;
        self.recalculate_document(document_id)
    }

    // ==================== DOCUMENT CONVERSION & PROGRESSIVE SITUATIONS (OF -> CO -> VC -> SI -> FF) ====================

    /// Convert a Swiss construction document along its Swiss lifecycle:
    /// `OF -> CO` (Order Confirmation), `CO -> VC` (Measurement Protocol),
    /// `CO|SI -> SI` (Progressive Situation #N with automatic prior billing deduction & retention),
    /// `CO|SI -> FF` (Final Invoice with automatic deduction of all prior situations/advances).
    pub fn convert_document(
        &self,
        actor: &str,
        source_document_id: i64,
        target_doc_type: &str,
        new_number: &str,
        new_title: Option<&str>,
        retention_pct: Option<Decimal>,
    ) -> Result<Document> {
        let src = self.get_full_document(source_document_id)?;
        let dt = DocumentType::from_code(target_doc_type).code().to_string();
        // Strip previous lifecycle prefix so conversions stay clean ("Situazione 2 — Opere..." instead of chaining prefixes)
        let base_title = src
            .document
            .title
            .split(" — ")
            .last()
            .unwrap_or(&src.document.title)
            .trim();
        let default_title = match dt.as_str() {
            "CO" => format!("Conferma ordinazione — {base_title}"),
            "VC" => format!("Verbale di computo — {base_title}"),
            "SI" => format!("Situazione {} — {base_title}", src.document.situation_number + 1),
            "AC" => format!("Acconto — {base_title}"),
            "FF" => format!("Fattura finale — {base_title}"),
            _ => format!("{dt} — {base_title}"),
        };
        let title = new_title.filter(|s| !s.trim().is_empty()).unwrap_or(&default_title);
        let src_vat = src
            .conditions
            .iter()
            .find(|c| c.category == "vat")
            .map(|c| c.percentage)
            .unwrap_or(dec!(8.1));

        let new_doc = self.create_document(
            actor,
            src.document.project_id,
            new_number,
            &dt,
            title,
            src.document.subject.as_deref(),
            &src.document.language,
            src_vat,
        )?;

        let sit_num = match dt.as_str() {
            "SI" => src.document.situation_number + 1,
            "FF" => src.document.situation_number + 1,
            _ => 0,
        };

        // Compute automatic prior billed net_without_vat if converting from an earlier SI/AC
        let prev_billed = if matches!(dt.as_str(), "SI" | "FF") && matches!(src.document.doc_type.as_str(), "SI" | "AC") {
            (src.document.previous_billed_chf + src.document.net_without_vat).round_dp(2)
        } else {
            Decimal::ZERO
        };

        let ret_pct = retention_pct.unwrap_or_else(|| match dt.as_str() {
            "SI" => if src.document.retention_pct > Decimal::ZERO { src.document.retention_pct } else { dec!(10.0) },
            "FF" => dec!(0.0), // Released or adjusted on final invoice
            _ => Decimal::ZERO,
        });

        let qrr = if DocumentType::from_code(&dt).is_invoice_like() {
            Some(generate_qrr_reference(src.document.project_id, new_doc.id, sit_num))
        } else {
            None
        };

        self.conn.execute(
            "UPDATE documents SET parent_document_id=?1, situation_number=?2, retention_pct=?3,
                    previous_billed_chf=?4, qr_reference=?5, payment_days=?6, start_text=?7, end_text=?8
             WHERE id=?9",
            params![
                source_document_id,
                sit_num,
                ret_pct.to_string(),
                prev_billed.to_string(),
                qrr,
                src.document.payment_days,
                src.document.start_text,
                src.document.end_text,
                new_doc.id,
            ],
        )?;

        // Mark Offer as deliberato when converted to Order Confirmation
        if src.document.doc_type == "OF" && dt == "CO" {
            self.conn.execute("UPDATE documents SET status='deliberato' WHERE id=?1", [source_document_id])?;
        }

        // Clone chapters & positions with contract/previous quantities
        let mut ch_id_map = std::collections::HashMap::new();
        for ch in &src.chapters {
            let new_ch_id = self.ensure_document_chapter(new_doc.id, &ch.code, ch.edition_year, Some(&ch.name))?;
            ch_id_map.insert(ch.code.clone(), new_ch_id);
        }

        for p in &src.positions {
            let ch_id = ch_id_map.get(&p.chapter_code).copied();
            let q_contract = if p.quantity_contract > Decimal::ZERO {
                p.quantity_contract
            } else {
                p.quantity
            };
            let q_prev = if matches!(dt.as_str(), "SI" | "FF") && matches!(src.document.doc_type.as_str(), "SI" | "VC") {
                p.quantity
            } else {
                Decimal::ZERO
            };
            self.conn.execute(
                "INSERT INTO document_positions
                 (document_id, chapter_id, chapter_code, pos_number, line_type, is_reserve, is_alternative,
                  variant_group, description, unit, quantity, quantity_measured, unit_price, amount,
                  vat_code, bkp_code, eccc_code, ecodevis_code, price_type, quantity_type, quantity_contract, quantity_previous, remark, sort_order)
                 VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19,?20,?21,?22,?23,?24)",
                params![
                    new_doc.id, ch_id, &p.chapter_code, &p.pos_number, &p.line_type,
                    if p.is_reserve { 1 } else { 0 }, if p.is_alternative { 1 } else { 0 },
                    p.variant_group.as_deref(), &p.description, p.unit.as_deref(),
                    p.quantity.to_string(), p.quantity_measured.to_string(), p.unit_price.to_string(), p.amount.to_string(),
                    &p.vat_code, p.bkp_code.as_deref(), p.eccc_code.as_deref(), p.ecodevis_code.as_deref(),
                    &p.price_type, &p.quantity_type, q_contract.to_string(), q_prev.to_string(),
                    p.remark.as_deref(), p.sort_order
                ],
            )?;
            let new_pid = self.conn.last_insert_rowid();
            for m in src.measurements.iter().filter(|m| m.position_id == p.id) {
                self.conn.execute(
                    "INSERT INTO measurement_lines (position_id, line_number, formula, operator, factor_pct, quantity, remark, plan_number)
                     VALUES (?1,?2,?3,?4,?5,?6,?7,?8)",
                    params![
                        new_pid, m.line_number, &m.formula, &m.operator, m.factor_pct.to_string(),
                        m.quantity.to_string(), m.remark.as_deref(), m.plan_number.as_deref()
                    ],
                )?;
            }
        }

        // Transfer commercial conditions + retention + prior deduction
        let src_disc = src.conditions.iter().find(|c| c.category == "discount").map(|c| c.percentage);
        let src_cash = src.conditions.iter().find(|c| c.category == "cash_discount").map(|c| c.percentage);
        self.set_document_conditions_ext(
            actor,
            new_doc.id,
            src_disc,
            src_cash,
            Some(ret_pct),
            Some(prev_billed),
            Some(src_vat),
        )?;

        self.log_command(
            actor,
            "document_convert",
            "document",
            Some(new_doc.id),
            &format!("Converted {} {} -> {} {} (sit={}, ret={}%, prev_billed={})", src.document.doc_type, src.document.number, dt, new_number, sit_num, ret_pct, prev_billed),
            None,
        )?;
        Ok(self.get_full_document(new_doc.id)?.document)
    }

    pub fn get_situation_progress(&self, document_id: i64) -> Result<SituationSummary> {
        let full = self.get_full_document(document_id)?;
        let mut contract_gross = Decimal::ZERO;
        let mut cumulative_gross = Decimal::ZERO;
        let mut previous_gross = Decimal::ZERO;
        let mut lines = Vec::new();

        for p in &full.positions {
            if p.unit.is_none() || p.is_alternative || is_qty_type_excluded(&p.quantity_type) {
                continue;
            }
            let q_c = p.quantity_contract;
            let q_p = p.quantity_previous;
            let q_cum = p.quantity;
            let q_per = (q_cum - q_p).round_dp(3);
            let q_diff = (q_cum - q_c).round_dp(3);
            let pct = if q_c > Decimal::ZERO {
                (q_cum * dec!(100) / q_c).round_dp(1)
            } else if q_cum > Decimal::ZERO {
                dec!(100.0)
            } else {
                Decimal::ZERO
            };
            let a_c = (q_c * p.unit_price).round_dp(2);
            let a_p = (q_p * p.unit_price).round_dp(2);
            let a_cum = (q_cum * p.unit_price).round_dp(2);
            let a_per = (a_cum - a_p).round_dp(2);
            let a_diff = (a_cum - a_c).round_dp(2);
            contract_gross += a_c;
            previous_gross += a_p;
            cumulative_gross += a_cum;

            lines.push(SituationLineProgress {
                position_id: p.id,
                chapter_code: p.chapter_code.clone(),
                pos_number: p.pos_number.clone(),
                description: p.description.lines().next().unwrap_or("").chars().take(80).collect(),
                unit: p.unit.clone(),
                unit_price: p.unit_price,
                qty_contract: q_c,
                qty_previous: q_p,
                qty_cumulative: q_cum,
                qty_period: q_per,
                qty_diff_vs_contract: q_diff,
                progress_pct: pct,
                amount_contract: a_c,
                amount_previous: a_p,
                amount_cumulative: a_cum,
                amount_period: a_per,
                amount_diff_vs_contract: a_diff,
            });
        }

        let overall_pct = if contract_gross > Decimal::ZERO {
            (cumulative_gross * dec!(100) / contract_gross).round_dp(1)
        } else {
            Decimal::ZERO
        };
        let retention_chf = full
            .conditions
            .iter()
            .find(|c| c.category == "retention")
            .map(|c| c.computed_amount)
            .unwrap_or(Decimal::ZERO);

        Ok(SituationSummary {
            document_id,
            situation_number: full.document.situation_number,
            contract_gross_total: contract_gross.round_dp(2),
            cumulative_gross_total: cumulative_gross.round_dp(2),
            previous_gross_total: previous_gross.round_dp(2),
            period_gross_total: (cumulative_gross - previous_gross).round_dp(2),
            overall_progress_pct: overall_pct,
            retention_pct: full.document.retention_pct,
            retention_chf,
            previous_billed_chf: full.document.previous_billed_chf,
            net_without_vat: full.document.net_without_vat,
            vat_total: full.document.vat_total,
            net_payable_chf: full.document.net_total,
            lines,
        })
    }

    // ==================== GLOBAL MODIFICATIONS & RENUMBERING ====================

    #[allow(clippy::too_many_arguments)]
    pub fn global_modify_document(
        &self,
        actor: &str,
        document_id: i64,
        chapter_filter: Option<&str>,
        price_delta_pct: Option<Decimal>,
        apply_swiss_rounding: bool,
        set_bkp: Option<&str>,
        set_price_type: Option<&str>,
    ) -> Result<GlobalModifyResult> {
        let full = self.get_full_document(document_id)?;
        let rounding = RoundingTable::swiss_unit_price_default();
        let mut snapshot = Vec::new();
        let mut affected = 0usize;

        for p in &full.positions {
            if p.unit.is_none() {
                continue;
            }
            if let Some(ch) = chapter_filter {
                if !ch.trim().is_empty() && p.chapter_code != ch.trim() {
                    continue;
                }
            }
            snapshot.push(serde_json::json!({
                "id": p.id,
                "unit_price": p.unit_price.to_string(),
                "bkp_code": p.bkp_code,
                "price_type": p.price_type
            }));

            let mut new_price = p.unit_price;
            if let Some(delta) = price_delta_pct {
                if new_price != Decimal::ZERO {
                    new_price = (new_price * (Decimal::ONE + delta / dec!(100))).round_dp(2);
                }
            }
            if apply_swiss_rounding && new_price != Decimal::ZERO {
                new_price = rounding.round(new_price);
            }
            let new_bkp = set_bkp.filter(|s| !s.trim().is_empty()).map(String::from).or_else(|| p.bkp_code.clone());
            let new_pt = set_price_type.filter(|s| !s.trim().is_empty()).unwrap_or(&p.price_type);

            self.conn.execute(
                "UPDATE document_positions SET unit_price=?1, bkp_code=?2, price_type=?3 WHERE id=?4",
                params![new_price.to_string(), new_bkp, new_pt, p.id],
            )?;
            affected += 1;
        }

        let undo = serde_json::json!({"document_id": document_id, "snapshot": snapshot}).to_string();
        self.log_command(
            actor,
            "global_modify",
            "document",
            Some(document_id),
            &format!("Global modification on {affected} positions (delta={:?}%, round={apply_swiss_rounding}, bkp={set_bkp:?})", price_delta_pct),
            Some(&undo),
        )?;
        let totals = self.recalculate_document(document_id)?;
        Ok(GlobalModifyResult {
            affected_count: affected,
            totals,
        })
    }

    pub fn copy_positions_between_documents(
        &self,
        actor: &str,
        src_document_id: i64,
        dst_document_id: i64,
        chapter_filter: Option<&str>,
    ) -> Result<usize> {
        let src = self.get_full_document(src_document_id)?;
        let mut count = 0usize;
        let mut ch_cache: std::collections::HashMap<String, i64> = std::collections::HashMap::new();
        for p in &src.positions {
            if let Some(ch) = chapter_filter {
                if !ch.trim().is_empty() && p.chapter_code != ch.trim() {
                    continue;
                }
            }
            let ch_id = if let Some(&id) = ch_cache.get(&p.chapter_code) {
                id
            } else {
                let id = self.ensure_document_chapter(dst_document_id, &p.chapter_code, 2026, None)?;
                ch_cache.insert(p.chapter_code.clone(), id);
                id
            };
            self.conn.execute(
                "INSERT INTO document_positions
                 (document_id, chapter_id, chapter_code, pos_number, line_type, is_reserve, is_alternative,
                  variant_group, description, unit, quantity, quantity_measured, unit_price, amount,
                  vat_code, bkp_code, eccc_code, ecodevis_code, price_type, quantity_type,
                  quantity_contract, quantity_previous, remark, sort_order)
                 VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19,?20,?21,?22,?23,?24)",
                params![
                    dst_document_id,
                    ch_id,
                    &p.chapter_code,
                    &p.pos_number,
                    &p.line_type,
                    if p.is_reserve { 1 } else { 0 },
                    if p.is_alternative { 1 } else { 0 },
                    p.variant_group.as_deref(),
                    &p.description,
                    p.unit.as_deref(),
                    p.quantity.to_string(),
                    p.quantity_measured.to_string(),
                    p.unit_price.to_string(),
                    p.amount.to_string(),
                    &p.vat_code,
                    p.bkp_code.as_deref(),
                    p.eccc_code.as_deref(),
                    p.ecodevis_code.as_deref(),
                    &p.price_type,
                    &p.quantity_type,
                    p.quantity_contract.to_string(),
                    p.quantity_previous.to_string(),
                    p.remark.as_deref(),
                    p.sort_order,
                ],
            )?;
            count += 1;
        }
        self.resort_document_positions(dst_document_id)?;
        self.recalculate_document(dst_document_id)?;
        self.log_command(
            actor,
            "positions_copy",
            "document",
            Some(dst_document_id),
            &format!("Copied {count} positions from doc {src_document_id} to doc {dst_document_id}"),
            None,
        )?;
        Ok(count)
    }

    pub fn renumber_free_positions(
        &self,
        actor: &str,
        document_id: i64,
        chapter_code: &str,
        start_num: i32,
        step: i32,
    ) -> Result<usize> {
        let full = self.get_full_document(document_id)?;
        let mut n = start_num;
        let mut count = 0usize;
        for p in &full.positions {
            if p.chapter_code == chapter_code && p.unit.is_some() {
                let new_code = format!("{:03}.{:03}", n / 1000, n % 1000);
                self.conn.execute(
                    "UPDATE document_positions SET pos_number=?1 WHERE id=?2",
                    params![new_code, p.id],
                )?;
                n += step.max(1);
                count += 1;
            }
        }
        self.log_command(actor, "renumber_positions", "document", Some(document_id), &format!("Renumbered {count} positions in chapter {chapter_code}"), None)?;
        Ok(count)
    }

    // ==================== REGIE REPORTS ====================

    pub fn list_regie_reports(&self, project_id: Option<i64>) -> Result<Vec<RegieReport>> {
        let mut sql = String::from(
            "SELECT id, project_id, report_number, work_date, title, description, bkp_code, status, invoice_document_id, total_chf, created_at
             FROM regie_reports",
        );
        let mut bind: Vec<rusqlite::types::Value> = Vec::new();
        if let Some(pid) = project_id {
            sql.push_str(" WHERE project_id = ?");
            bind.push(pid.into());
        }
        sql.push_str(" ORDER BY work_date DESC, id DESC");
        let mut stmt = self.conn.prepare(&sql)?;
        let mut reports: Vec<RegieReport> = stmt
            .query_map(rusqlite::params_from_iter(bind), |r| {
                Ok(RegieReport {
                    id: r.get(0)?,
                    project_id: r.get(1)?,
                    report_number: r.get(2)?,
                    work_date: r.get(3)?,
                    title: r.get(4)?,
                    description: r.get(5)?,
                    bkp_code: r.get(6)?,
                    status: r.get(7)?,
                    invoice_document_id: r.get(8)?,
                    total_chf: dec_from(&r.get::<_, String>(9)?),
                    lines: Vec::new(),
                    created_at: r.get(10)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;

        for rep in &mut reports {
            let mut lstmt = self.conn.prepare(
                "SELECT id, report_id, category, description, worker_or_item, unit, quantity, unit_rate_chf, supplement_pct, amount_chf
                 FROM regie_lines WHERE report_id=?1 ORDER BY id",
            )?;
            rep.lines = lstmt
                .query_map([rep.id], |r| {
                    Ok(RegieLine {
                        id: r.get(0)?,
                        report_id: r.get(1)?,
                        category: r.get(2)?,
                        description: r.get(3)?,
                        worker_or_item: r.get(4)?,
                        unit: r.get(5)?,
                        quantity: dec_from(&r.get::<_, String>(6)?),
                        unit_rate_chf: dec_from(&r.get::<_, String>(7)?),
                        supplement_pct: dec_from(&r.get::<_, String>(8)?),
                        amount_chf: dec_from(&r.get::<_, String>(9)?),
                    })
                })?
                .collect::<rusqlite::Result<Vec<_>>>()?;
        }
        Ok(reports)
    }

    pub fn create_regie_report(
        &self,
        actor: &str,
        project_id: i64,
        report_number: &str,
        work_date: &str,
        title: &str,
        description: Option<&str>,
        bkp_code: Option<&str>,
    ) -> Result<RegieReport> {
        let ts = now_iso();
        self.conn.execute(
            "INSERT INTO regie_reports (project_id, report_number, work_date, title, description, bkp_code, status, total_chf, created_at)
             VALUES (?1,?2,?3,?4,?5,?6,'aperto','0.00',?7)",
            params![project_id, report_number, work_date, title, description, bkp_code, ts],
        )?;
        let id = self.conn.last_insert_rowid();
        self.log_command(actor, "regie_create", "regie_report", Some(id), &format!("Created Regie report {report_number} - {title}"), None)?;
        self.list_regie_reports(Some(project_id))?
            .into_iter()
            .find(|r| r.id == id)
            .ok_or_else(|| anyhow!("Regie report {id} missing"))
    }

    #[allow(clippy::too_many_arguments)]
    pub fn add_regie_line(
        &self,
        actor: &str,
        report_id: i64,
        category: &str,
        description: &str,
        worker_or_item: Option<&str>,
        unit: &str,
        quantity: Decimal,
        unit_rate_chf: Decimal,
        supplement_pct: Decimal,
    ) -> Result<RegieLine> {
        let amount = (quantity * unit_rate_chf * (Decimal::ONE + supplement_pct / dec!(100))).round_dp(2);
        self.conn.execute(
            "INSERT INTO regie_lines (report_id, category, description, worker_or_item, unit, quantity, unit_rate_chf, supplement_pct, amount_chf)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9)",
            params![
                report_id, category, description, worker_or_item, unit,
                quantity.to_string(), unit_rate_chf.to_string(), supplement_pct.to_string(), amount.to_string()
            ],
        )?;
        let id = self.conn.last_insert_rowid();
        self.recalculate_regie_report(report_id)?;
        self.log_command(actor, "regie_add_line", "regie_line", Some(id), &format!("Added {category} line CHF {amount} to regie {report_id}"), None)?;
        Ok(RegieLine {
            id,
            report_id,
            category: category.into(),
            description: description.into(),
            worker_or_item: worker_or_item.map(Into::into),
            unit: unit.into(),
            quantity,
            unit_rate_chf,
            supplement_pct,
            amount_chf: amount,
        })
    }

    pub fn delete_regie_line(&self, actor: &str, line_id: i64) -> Result<()> {
        let rep_id: i64 = self.conn.query_row("SELECT report_id FROM regie_lines WHERE id=?1", [line_id], |r| r.get(0))?;
        self.conn.execute("DELETE FROM regie_lines WHERE id=?1", [line_id])?;
        self.recalculate_regie_report(rep_id)?;
        self.log_command(actor, "regie_delete_line", "regie_line", Some(line_id), &format!("Deleted regie line {line_id}"), None)?;
        Ok(())
    }

    pub fn update_regie_status(&self, actor: &str, report_id: i64, status: &str) -> Result<()> {
        self.conn.execute("UPDATE regie_reports SET status=?1 WHERE id=?2", params![status, report_id])?;
        self.log_command(actor, "regie_status", "regie_report", Some(report_id), &format!("Set regie {report_id} status={status}"), None)?;
        Ok(())
    }

    fn recalculate_regie_report(&self, report_id: i64) -> Result<Decimal> {
        let mut stmt = self.conn.prepare("SELECT amount_chf FROM regie_lines WHERE report_id=?1")?;
        let mut tot = Decimal::ZERO;
        for row in stmt.query_map([report_id], |r| r.get::<_, String>(0))? {
            tot += dec_from(&row?);
        }
        tot = tot.round_dp(2);
        self.conn.execute("UPDATE regie_reports SET total_chf=?1 WHERE id=?2", params![tot.to_string(), report_id])?;
        Ok(tot)
    }

    /// Group one or more Regie daily reports into an official Swiss Regie Invoice (`FR`) with QRR reference!
    pub fn invoice_regie_reports_to_fr(
        &self,
        actor: &str,
        project_id: i64,
        report_ids: &[i64],
        invoice_number: &str,
        title: Option<&str>,
        vat_pct: Decimal,
    ) -> Result<Document> {
        if report_ids.is_empty() {
            return Err(anyhow!("Selezionare almeno un rapporto a regia"));
        }
        let all = self.list_regie_reports(Some(project_id))?;
        let selected: Vec<&RegieReport> = all.iter().filter(|r| report_ids.contains(&r.id)).collect();
        if selected.is_empty() {
            return Err(anyhow!("Nessun rapporto a regia trovato per il progetto {project_id}"));
        }

        let doc_title = title.unwrap_or("Fatturazione lavori a regia");
        let doc = self.create_document(actor, project_id, invoice_number, "FR", doc_title, None, "it", vat_pct)?;
        let qrr = generate_qrr_reference(project_id, doc.id, 1);
        self.conn.execute("UPDATE documents SET qr_reference=?1 WHERE id=?2", params![qrr, doc.id])?;
        self.ensure_document_chapter(doc.id, "990", 2026, Some("Lavori a regia (Rapporti giornalieri)"))?;

        let mut seq = 1i32;
        for rep in &selected {
            for l in &rep.lines {
                let pos_num = format!("{:03}.{:03}", seq / 1000 + 100, seq % 1000);
                let desc = format!(
                    "Rapporto {} ({}) [{}] — {}{}",
                    rep.report_number,
                    rep.work_date,
                    l.category.to_uppercase(),
                    l.description,
                    l.worker_or_item.as_ref().map(|w| format!(" ({w})")).unwrap_or_default()
                );
                let eff_price = (l.unit_rate_chf * (Decimal::ONE + l.supplement_pct / dec!(100))).round_dp(2);
                self.add_position(
                    actor,
                    doc.id,
                    "990",
                    &pos_num,
                    "regie",
                    false,
                    &desc,
                    Some(&l.unit),
                    l.quantity,
                    eff_price,
                    rep.bkp_code.as_deref(),
                )?;
                seq += 1;
            }
            self.conn.execute(
                "UPDATE regie_reports SET status='fatturato', invoice_document_id=?1 WHERE id=?2",
                params![doc.id, rep.id],
            )?;
        }
        self.recalculate_document(doc.id)?;
        Ok(self.get_full_document(doc.id)?.document)
    }

    // ==================== 2D PDF PLAN TAKEOFF PERSISTENCE ====================

    pub fn list_pdf_plans(&self, project_id: i64) -> Result<Vec<PdfTakeoffPlan>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, project_id, name, file_path, page_number, px_per_meter, created_at
             FROM pdf_takeoff_plans WHERE project_id=?1 ORDER BY id DESC",
        )?;
        let rows = stmt.query_map([project_id], |r| {
            Ok(PdfTakeoffPlan {
                id: r.get(0)?,
                project_id: r.get(1)?,
                name: r.get(2)?,
                file_path: r.get(3)?,
                page_number: r.get(4)?,
                px_per_meter: r.get(5)?,
                created_at: r.get(6)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    pub fn save_pdf_plan(
        &self,
        project_id: i64,
        name: &str,
        file_path: &str,
        page_number: i32,
        px_per_meter: f64,
    ) -> Result<PdfTakeoffPlan> {
        let ts = now_iso();
        self.conn.execute(
            "INSERT INTO pdf_takeoff_plans (project_id, name, file_path, page_number, px_per_meter, created_at)
             VALUES (?1,?2,?3,?4,?5,?6)",
            params![project_id, name, file_path, page_number, px_per_meter, ts],
        )?;
        let id = self.conn.last_insert_rowid();
        Ok(PdfTakeoffPlan {
            id,
            project_id,
            name: name.into(),
            file_path: file_path.into(),
            page_number,
            px_per_meter,
            created_at: ts,
        })
    }

    pub fn update_pdf_plan_scale(&self, plan_id: i64, px_per_meter: f64) -> Result<()> {
        self.conn.execute(
            "UPDATE pdf_takeoff_plans SET px_per_meter=?1 WHERE id=?2",
            params![px_per_meter, plan_id],
        )?;
        Ok(())
    }

    pub fn list_takeoff_measurements(&self, plan_id: i64) -> Result<Vec<PdfTakeoffMeasurement>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, plan_id, position_id, kind, label, color, points_json, value, unit, formula
             FROM pdf_takeoff_measurements WHERE plan_id=?1 ORDER BY id ASC",
        )?;
        let rows = stmt.query_map([plan_id], |r| {
            Ok(PdfTakeoffMeasurement {
                id: r.get(0)?,
                plan_id: r.get(1)?,
                position_id: r.get(2)?,
                kind: r.get(3)?,
                label: r.get(4)?,
                color: r.get(5)?,
                points_json: r.get(6)?,
                value: dec_from(&r.get::<_, String>(7)?),
                unit: r.get(8)?,
                formula: r.get(9)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn add_takeoff_measurement(
        &self,
        plan_id: i64,
        position_id: Option<i64>,
        kind: &str,
        label: &str,
        color: &str,
        points_json: &str,
        value: Decimal,
        unit: &str,
        formula: &str,
    ) -> Result<PdfTakeoffMeasurement> {
        self.conn.execute(
            "INSERT INTO pdf_takeoff_measurements (plan_id, position_id, kind, label, color, points_json, value, unit, formula)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9)",
            params![plan_id, position_id, kind, label, color, points_json, value.to_string(), unit, formula],
        )?;
        let id = self.conn.last_insert_rowid();
        Ok(PdfTakeoffMeasurement {
            id,
            plan_id,
            position_id,
            kind: kind.into(),
            label: label.into(),
            color: color.into(),
            points_json: points_json.into(),
            value,
            unit: unit.into(),
            formula: formula.into(),
        })
    }

    pub fn delete_takeoff_measurement(&self, id: i64) -> Result<()> {
        self.conn.execute("DELETE FROM pdf_takeoff_measurements WHERE id=?1", [id])?;
        Ok(())
    }

    // ==================== GUIDED OFFICIAL CRB / IfA18 CATALOG IMPORT ====================

    /// Import CRB/CPN/NPK chapters and positions parsed from a user-licensed `.crbx` / `.e1s` / `.01s`
    /// file (e.g. purchased from `webshop.crb.ch`) directly into Metrika's local FTS5 catalog.
    pub fn import_catalog_entries(
        &mut self,
        actor: &str,
        lang: &str,
        version_year: i32,
        chapters: &[(String, i32, String)],
        positions: &[(String, String, String, Option<String>)],
    ) -> Result<CatalogImportReport> {
        let tx = self.conn.transaction()?;
        let mut ch_id_map: std::collections::HashMap<String, (i64, i32, String)> =
            std::collections::HashMap::new();
        let mut chapters_added = 0usize;
        let mut chapters_updated = 0usize;

        for (code, edition_year, name) in chapters {
            let existing: Option<i64> = tx
                .query_row(
                    "SELECT id FROM cpn_chapters WHERE code=?1 AND language=?2 AND version_year=?3 LIMIT 1",
                    params![code, lang, version_year],
                    |r| r.get(0),
                )
                .ok();
            let cid = if let Some(id) = existing {
                tx.execute(
                    "UPDATE cpn_chapters SET name=?1, edition_year=?2, installed=1 WHERE id=?3",
                    params![name, edition_year, id],
                )?;
                chapters_updated += 1;
                id
            } else {
                tx.execute(
                    "INSERT INTO cpn_chapters (code, edition_year, version_year, revision, name, language, installed)
                     VALUES (?1,?2,?3,0,?4,?5,1)",
                    params![code, edition_year, version_year, name, lang],
                )?;
                chapters_added += 1;
                tx.last_insert_rowid()
            };
            ch_id_map.insert(code.clone(), (cid, *edition_year, name.clone()));
        }

        let mut positions_indexed = 0usize;
        let mut positions_skipped = 0usize;

        for (ch_code, pos_num, full_text, unit) in positions {
            let (cid, ed_year, ch_name) = if let Some(entry) = ch_id_map.get(ch_code) {
                entry.clone()
            } else {
                let fallback_name = format!("{} {ch_code}", crate::repo::chapter_word(&lang));
                tx.execute(
                    "INSERT INTO cpn_chapters (code, edition_year, version_year, revision, name, language, installed)
                     VALUES (?1,?2,?3,0,?4,?5,1)",
                    params![ch_code, version_year, version_year, fallback_name, lang],
                )?;
                let id = tx.last_insert_rowid();
                chapters_added += 1;
                let entry = (id, version_year, fallback_name);
                ch_id_map.insert(ch_code.clone(), entry.clone());
                entry
            };

            let digits: String = pos_num.chars().filter(|c| c.is_ascii_digit()).collect();
            let pos_code = if digits.len() >= 6 {
                digits[0..6].to_string()
            } else if digits.len() == 3 {
                format!("{digits}000")
            } else {
                format!("{:0<6}", digits)
            };
            let pos_fmt = if pos_code.len() == 6 {
                format!("{}.{}", &pos_code[0..3], &pos_code[3..6])
            } else {
                pos_num.clone()
            };

            let already: Option<i64> = tx
                .query_row(
                    "SELECT id FROM cpn_positions WHERE chapter_id=?1 AND pos_code=?2 LIMIT 1",
                    params![cid, pos_code],
                    |r| r.get(0),
                )
                .ok();
            if already.is_some() {
                positions_skipped += 1;
                continue;
            }

            let title = full_text.lines().next().unwrap_or("").trim().to_string();
            let unit_clean = unit.as_deref().filter(|u| !u.trim().is_empty());
            tx.execute(
                "INSERT INTO cpn_positions (chapter_id, pos_code, pos_formatted, pos_type, is_reserve, unit, search_title, full_text)
                 VALUES (?1,?2,?3,0,0,?4,?5,?6)",
                params![cid, pos_code, pos_fmt, unit_clean, title, full_text],
            )?;
            let rowid = tx.last_insert_rowid();
            tx.execute(
                "INSERT INTO cpn_fts (chapter_code, chapter_name, pos_formatted, search_title, full_text, language, version_year, edition_year, unit, is_reserve, position_id)
                 VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,0,?10)",
                params![
                    ch_code,
                    ch_name,
                    pos_fmt,
                    title,
                    full_text,
                    lang,
                    version_year,
                    ed_year,
                    unit_clean.unwrap_or(""),
                    rowid
                ],
            )?;
            positions_indexed += 1;
        }
        tx.commit()?;

        let _ = self.log_command(
            actor,
            "catalog_import",
            "cpn_catalog",
            None,
            &format!("Imported CRB catalog: +{chapters_added} chapters, {chapters_updated} updated, +{positions_indexed} FTS5 positions"),
            None,
        );

        Ok(CatalogImportReport {
            chapters_added,
            chapters_updated,
            positions_indexed,
            positions_skipped,
        })
    }

    // ==================== HIERARCHICAL SIA 451 / CRBX / GAEB IMPORT & HYDRATION ====================

    /// Resolve the best populated local CPN catalog chapter for `(code, edition_year, language)`.
    /// Always requires at least 1 row in `cpn_positions` so empty stub chapters are never selected.
    fn resolve_cpn_chapter(
        &self,
        chapter_code: &str,
        preferred_edition: i32,
        preferred_lang: &str,
    ) -> Option<(i64, i32, String)> {
        self.conn
            .query_row(
                "SELECT c.id, c.edition_year, c.name
                 FROM cpn_chapters c
                 WHERE c.code = ?1
                   AND EXISTS (SELECT 1 FROM cpn_positions p WHERE p.chapter_id = c.id)
                 ORDER BY
                   CASE WHEN c.language = ?2 THEN 0 ELSE 1 END ASC,
                   c.installed DESC,
                   CASE WHEN c.edition_year = ?3 THEN 0 ELSE 1 END ASC,
                   c.version_year DESC,
                   ABS(c.edition_year - ?3) ASC,
                   c.id DESC
                 LIMIT 1",
                params![chapter_code.trim(), preferred_lang.trim(), preferred_edition],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .ok()
    }

    /// Re-sort `document_chapters` numerically by chapter code (`113`, `117`, `211`, `241`, `315`...).
    pub fn resort_document_chapters(&self, document_id: i64) -> Result<()> {
        let mut stmt = self.conn.prepare(
            "SELECT id, code FROM document_chapters WHERE document_id = ?1",
        )?;
        let mut rows: Vec<(i64, i64, String)> = stmt
            .query_map([document_id], |r| {
                let id: i64 = r.get(0)?;
                let code: String = r.get(1)?;
                let num = code.trim().parse::<i64>().unwrap_or(999_999);
                Ok((id, num, code))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        rows.sort_by(|a, b| a.1.cmp(&b.1).then_with(|| a.2.cmp(&b.2)).then_with(|| a.0.cmp(&b.0)));
        let tx = self.conn.unchecked_transaction()?;
        for (idx, (id, _, _)) in rows.iter().enumerate() {
            tx.execute(
                "UPDATE document_chapters SET sort_order = ?1 WHERE id = ?2",
                params![(idx as i64) + 1, id],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Hydrate ALL missing upstream CRB/CPN parent hierarchy rows (`000 -> 100 -> 110 -> 111 -> 111.100 -> 111.110`)
    /// for every position in `document_id` from the local CPN catalog, and sort chapters & positions cleanly.
    fn hydrate_missing_ancestors_for_doc(
        &self,
        document_id: i64,
        preferred_lang: &str,
        preferred_editions: &std::collections::HashMap<String, i32>,
    ) -> Result<usize> {
        let mut stmt = self.conn.prepare(
            "SELECT chapter_code, pos_number FROM document_positions WHERE document_id = ?1",
        )?;
        let existing_rows: Vec<(String, String)> = stmt
            .query_map([document_id], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        drop(stmt);

        let mut existing_keys: std::collections::HashSet<(String, String)> = existing_rows
            .iter()
            .map(|(ch, pos)| (ch.clone(), normalize_pos_formatted(pos)))
            .collect();

        // Cache resolved catalog chapters and document_chapters IDs per chapter code
        let mut cpn_ch_cache: std::collections::HashMap<String, Option<(i64, i32, String)>> =
            std::collections::HashMap::new();
        let mut doc_ch_cache: std::collections::HashMap<String, i64> =
            std::collections::HashMap::new();

        let mut ancestors_added = 0usize;

        for (ch_code, pos_num) in &existing_rows {
            let Some(digits6) = normalize_crb_pos_code(pos_num) else {
                continue;
            };
            let pref_ed = preferred_editions.get(ch_code).copied().unwrap_or(2026);
            let cpn_ch = cpn_ch_cache
                .entry(ch_code.clone())
                .or_insert_with(|| self.resolve_cpn_chapter(ch_code, pref_ed, preferred_lang))
                .clone();

            let Some((cpn_chapter_id, cpn_ed, cpn_ch_name)) = cpn_ch else {
                continue;
            };

            let doc_ch_id = if let Some(&id) = doc_ch_cache.get(ch_code) {
                id
            } else {
                let id = self.ensure_document_chapter(
                    document_id,
                    ch_code,
                    cpn_ed,
                    Some(&cpn_ch_name),
                )?;
                doc_ch_cache.insert(ch_code.clone(), id);
                id
            };

            let anc_codes = cpn_ancestor_codes(&digits6);
            for anc_code in anc_codes {
                if anc_code == digits6 {
                    continue;
                }
                let anc_fmt = format!("{}.{}", &anc_code[0..3], &anc_code[3..6]);
                if existing_keys.contains(&(ch_code.clone(), anc_fmt.clone())) {
                    continue;
                }
                let cat_anc: Option<(String, i64, String)> = self
                    .conn
                    .query_row(
                        "SELECT pos_formatted, is_reserve, full_text
                         FROM cpn_positions
                         WHERE chapter_id = ?1 AND pos_code = ?2
                         LIMIT 1",
                        params![cpn_chapter_id, &anc_code],
                        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                    )
                    .ok();

                let Some((pos_fmt, is_r, full_text)) = cat_anc else {
                    continue;
                };
                let norm_fmt = normalize_pos_formatted(&pos_fmt);
                if existing_keys.contains(&(ch_code.clone(), norm_fmt.clone())) {
                    continue;
                }

                self.conn.execute(
                    "INSERT INTO document_positions
                     (document_id, chapter_id, chapter_code, pos_number, line_type, is_reserve,
                      description, unit, quantity, unit_price, amount, sort_order)
                     VALUES (?1,?2,?3,?4,'heading',?5,?6,NULL,'0','0','0',999999)",
                    params![document_id, doc_ch_id, ch_code, &norm_fmt, is_r, &full_text],
                )?;
                existing_keys.insert((ch_code.clone(), norm_fmt));
                ancestors_added += 1;
            }
        }

        if ancestors_added > 0 {
            self.resort_document_chapters(document_id)?;
            self.resort_document_positions(document_id)?;
        }
        Ok(ancestors_added)
    }

    /// Unified SIA 451 / IfA18 `.crbx` / `.e1s` / `.01s` / GAEB document importer:
    /// 1. Hydrates official full CRB descriptions & SIA 451 `VVLL` variable overrides from local CPN catalog.
    /// 2. Automatically hydrates the ENTIRE upstream chapter structure (`000 -> 100 -> 110 -> 111 -> 111.100 -> 111.110`)
    ///    just like single-position insertion (`add_cpn_position_with_ancestors`).
    /// 3. Preserves all quantities, Ausmass measurement formulas, PriceType/QuantityType, and SIA 118 conditions.
    /// 4. Sorts chapters and positions in strict hierarchical CRB order and recalculates totals.
    #[allow(clippy::too_many_arguments)]
    pub fn import_structured_document(
        &self,
        actor: &str,
        project_id: i64,
        number: &str,
        doc_type: &str,
        title: &str,
        language: &str,
        vat_pct: Decimal,
        discount_pct: Option<Decimal>,
        cash_discount_pct: Option<Decimal>,
        chapters: &[ImportedChapterInput],
        positions: &[ImportedPositionInput],
    ) -> Result<ImportedDocumentResult> {
        let lang = if language.trim().is_empty() { "it" } else { language.trim() };
        let doc = self.create_document(actor, project_id, number, doc_type, title, None, lang, vat_pct)?;

        let mut preferred_editions: std::collections::HashMap<String, i32> =
            std::collections::HashMap::new();
        let mut cpn_ch_cache: std::collections::HashMap<String, Option<(i64, i32, String)>> =
            std::collections::HashMap::new();
        let mut doc_ch_cache: std::collections::HashMap<String, i64> =
            std::collections::HashMap::new();

        for ch in chapters {
            let code = ch.code.trim().to_string();
            if code.is_empty() {
                continue;
            }
            preferred_editions.insert(code.clone(), ch.edition_year);
            let cpn_ch = cpn_ch_cache
                .entry(code.clone())
                .or_insert_with(|| self.resolve_cpn_chapter(&code, ch.edition_year, lang))
                .clone();
            let resolved_name = if !ch.name.trim().is_empty() {
                Some(ch.name.trim().to_string())
            } else {
                cpn_ch.as_ref().map(|x| x.2.clone())
            };
            let id = self.ensure_document_chapter(
                doc.id,
                &code,
                ch.edition_year,
                resolved_name.as_deref(),
            )?;
            doc_ch_cache.insert(code, id);
        }

        let mut positions_imported = 0usize;
        let mut descriptions_hydrated = 0usize;

        // Pass 1: Insert every explicit position from the imported file, hydrating catalog text & variables
        for (idx, p) in positions.iter().enumerate() {
            let ch_code = p.chapter_code.trim();
            if ch_code.is_empty() {
                continue;
            }
            let pref_ed = preferred_editions.get(ch_code).copied().unwrap_or(2026);
            let cpn_ch = cpn_ch_cache
                .entry(ch_code.to_string())
                .or_insert_with(|| self.resolve_cpn_chapter(ch_code, pref_ed, lang))
                .clone();

            let doc_ch_id = if let Some(&id) = doc_ch_cache.get(ch_code) {
                id
            } else {
                let id = self.ensure_document_chapter(
                    doc.id,
                    ch_code,
                    cpn_ch.as_ref().map(|x| x.1).unwrap_or(pref_ed),
                    cpn_ch.as_ref().map(|x| x.2.as_str()),
                )?;
                doc_ch_cache.insert(ch_code.to_string(), id);
                id
            };

            let pos_fmt = normalize_pos_formatted(&p.pos_number);
            let digits6 = normalize_crb_pos_code(&pos_fmt);

            let catalog_row: Option<(bool, Option<String>, Option<String>, String)> =
                if let (Some((cpn_chapter_id, _, _)), Some(ref d6)) = (&cpn_ch, &digits6) {
                    self.conn
                        .query_row(
                            "SELECT is_reserve, unit, search_title, full_text
                             FROM cpn_positions
                             WHERE chapter_id = ?1 AND pos_code = ?2
                             LIMIT 1",
                            params![cpn_chapter_id, d6],
                            |r| {
                                Ok((
                                    r.get::<_, i64>(0)? != 0,
                                    r.get::<_, Option<String>>(1)?
                                        .map(|u| u.trim().to_string())
                                        .filter(|u| !u.is_empty()),
                                    r.get::<_, Option<String>>(2)?,
                                    r.get::<_, String>(3)?,
                                ))
                            },
                        )
                        .ok()
                } else {
                    None
                };

            let resolved = resolve_imported_position_text(p, catalog_row.as_ref(), cpn_ch.is_some());
            if resolved.hydrated_from_catalog {
                descriptions_hydrated += 1;
            }

            let unit_final = p
                .unit
                .as_deref()
                .map(str::trim)
                .filter(|u| !u.is_empty())
                .map(String::from)
                .or_else(|| catalog_row.as_ref().and_then(|c| c.1.clone()));

            let pt = p
                .price_type
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("A");
            let qt = p
                .quantity_type
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("A");
            let is_alt = matches!(qt, "Q" | "R" | "S" | "U");
            let lt = if unit_final.is_some() {
                if resolved.is_reserve { "reserve_r" } else { "cpn" }
            } else {
                "heading"
            };
            let amt = (p.quantity * p.unit_price).round_dp(2);

            self.conn.execute(
                "INSERT INTO document_positions
                 (document_id, chapter_id, chapter_code, pos_number, line_type, is_reserve,
                  is_alternative, description, unit, quantity, quantity_measured, unit_price,
                  amount, price_type, quantity_type, sort_order)
                 VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?10,?11,?12,?13,?14,?15)",
                params![
                    doc.id,
                    doc_ch_id,
                    ch_code,
                    &pos_fmt,
                    lt,
                    if resolved.is_reserve { 1 } else { 0 },
                    if is_alt { 1 } else { 0 },
                    &resolved.description,
                    unit_final.as_deref(),
                    p.quantity.to_string(),
                    p.unit_price.to_string(),
                    amt.to_string(),
                    pt,
                    qt,
                    (idx as i64) + 1
                ],
            )?;
            let pos_id = self.conn.last_insert_rowid();
            positions_imported += 1;

            // Attach measurement / Ausmass formulas without ever clobbering a valid imported quantity
            if !p.formulas.is_empty() {
                let mut added_meas = 0usize;
                for (fi, f) in p.formulas.iter().enumerate() {
                    let expr = f.formula.trim();
                    if expr.is_empty() {
                        continue;
                    }
                    let op = if f.operator == "-" { "-" } else { "+" };
                    let qty_val = match eval_formula(expr) {
                        Ok(v) => {
                            let signed = if op == "-" { -v.abs() } else { v };
                            signed.round_dp(3)
                        }
                        Err(_) => {
                            let signed = if op == "-" { -f.quantity.abs() } else { f.quantity };
                            signed.round_dp(3)
                        }
                    };
                    self.conn.execute(
                        "INSERT INTO measurement_lines
                         (position_id, line_number, formula, operator, factor_pct, quantity)
                         VALUES (?1,?2,?3,?4,'100',?5)",
                        params![pos_id, (fi as i32) + 1, expr, op, qty_val.to_string()],
                    )?;
                    added_meas += 1;
                }
                if added_meas > 0 && p.quantity == Decimal::ZERO {
                    self.sync_position_from_measurements(pos_id)?;
                }
            }
        }

        // Pass 2: Automatically hydrate ALL missing upstream CRB/CPN chapter hierarchy rows
        let ancestors_hydrated =
            self.hydrate_missing_ancestors_for_doc(doc.id, lang, &preferred_editions)?;

        // Pass 3: Sort chapters & positions cleanly in hierarchical CRB order
        self.resort_document_chapters(doc.id)?;
        self.resort_document_positions(doc.id)?;

        // Pass 4: Apply imported SIA 451 conditions (discount, cash_discount, VAT) if provided
        if discount_pct.is_some() || cash_discount_pct.is_some() {
            self.set_document_conditions(
                actor,
                doc.id,
                discount_pct,
                cash_discount_pct,
                Some(vat_pct),
            )?;
        }

        self.recalculate_document(doc.id)?;
        let full = self.get_full_document(doc.id)?;
        let total_positions = full.positions.len();

        self.log_command(
            actor,
            "document_import_structured",
            "document",
            Some(doc.id),
            &format!(
                "Imported {} ({positions_imported} file rows + {ancestors_hydrated} CRB ancestors = {total_positions} total positions)",
                full.document.number
            ),
            None,
        )?;

        Ok(ImportedDocumentResult {
            document: full.document,
            positions_imported,
            ancestors_hydrated,
            descriptions_hydrated,
            total_positions,
        })
    }

    /// 1-click repair for already-imported documents: hydrates all missing upstream CRB/CPN
    /// parent hierarchy rows (`000 -> 100 -> 110 -> 111 -> 111.100 -> 111.110`), upgrades
    /// truncated SIA 451 `search_title` texts to full catalog descriptions, cleans old
    /// unit suffixes (`upA` -> `up`), and sorts everything cleanly without touching prices or formulas.
    pub fn hydrate_document_structure(
        &self,
        actor: &str,
        document_id: i64,
    ) -> Result<HydrateStructureResult> {
        let full = self.get_full_document(document_id)?;
        let lang = if full.document.language.trim().is_empty() {
            "it".to_string()
        } else {
            full.document.language.clone()
        };

        let mut preferred_editions: std::collections::HashMap<String, i32> =
            std::collections::HashMap::new();
        for ch in &full.chapters {
            preferred_editions.insert(ch.code.clone(), ch.edition_year);
        }

        // 1. Upgrade truncated catalog `search_title` descriptions & repair legacy `upA`/`m A`/`pzA` units
        let mut descriptions_upgraded = 0usize;
        let mut units_fixed = 0usize;
        let mut cpn_ch_cache: std::collections::HashMap<String, Option<(i64, i32, String)>> =
            std::collections::HashMap::new();

        for p in &full.positions {
            let Some(d6) = normalize_crb_pos_code(&p.pos_number) else {
                continue;
            };
            let pref_ed = preferred_editions.get(&p.chapter_code).copied().unwrap_or(2026);
            let cpn_ch = cpn_ch_cache
                .entry(p.chapter_code.clone())
                .or_insert_with(|| self.resolve_cpn_chapter(&p.chapter_code, pref_ed, &lang))
                .clone();
            let Some((cpn_chapter_id, _, _)) = cpn_ch else {
                continue;
            };

            let cat_row: Option<(Option<String>, Option<String>, String)> = self
                .conn
                .query_row(
                    "SELECT unit, search_title, full_text
                     FROM cpn_positions
                     WHERE chapter_id = ?1 AND pos_code = ?2
                     LIMIT 1",
                    params![cpn_chapter_id, &d6],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                )
                .ok();
            let Some((cat_unit, cat_title, cat_text)) = cat_row else {
                continue;
            };

            let cur_desc = p.description.trim();
            let matches_short = cur_desc.is_empty()
                || cat_title
                    .as_deref()
                    .map(|t| !t.trim().is_empty() && t.trim().eq_ignore_ascii_case(cur_desc))
                    .unwrap_or(false);
            if matches_short && !cat_text.trim().is_empty() && cat_text.trim() != cur_desc {
                self.conn.execute(
                    "UPDATE document_positions SET description = ?1 WHERE id = ?2",
                    params![cat_text.trim(), p.id],
                )?;
                descriptions_upgraded += 1;
            }

            if let Some(cur_u) = p.unit.as_deref() {
                let cu = cur_u.trim();
                let target_u = cat_unit.as_deref().unwrap_or("").trim();
                if cu.len() == 3 && !target_u.is_empty() {
                    let prefix = cu[..2].trim();
                    let last = cu.as_bytes()[2] as char;
                    if prefix.eq_ignore_ascii_case(target_u)
                        && matches!(last, 'A' | 'F' | 'G' | 'I' | 'K' | 'N' | 'P' | 'R')
                    {
                        self.conn.execute(
                            "UPDATE document_positions SET unit = ?1, price_type = ?2 WHERE id = ?3",
                            params![target_u, last.to_string(), p.id],
                        )?;
                        units_fixed += 1;
                    }
                } else if cu.len() == 1
                    && target_u.is_empty()
                    && matches!(cu, "A" | "F" | "G" | "I" | "K" | "N" | "P" | "R")
                {
                    self.conn.execute(
                        "UPDATE document_positions SET unit = NULL, price_type = ?1 WHERE id = ?2",
                        params![cu, p.id],
                    )?;
                    units_fixed += 1;
                }
            }
        }

        // 2. Hydrate all missing upstream CRB ancestor headings
        let ancestors_added =
            self.hydrate_missing_ancestors_for_doc(document_id, &lang, &preferred_editions)?;

        self.resort_document_chapters(document_id)?;
        self.resort_document_positions(document_id)?;
        self.recalculate_document(document_id)?;

        let updated = self.get_full_document(document_id)?;
        let total_positions = updated.positions.len();

        self.log_command(
            actor,
            "document_hydrate_structure",
            "document",
            Some(document_id),
            &format!(
                "Hydrated CPN structure: +{ancestors_added} ancestors, {descriptions_upgraded} descriptions, {units_fixed} units (total {total_positions})"
            ),
            None,
        )?;

        Ok(HydrateStructureResult {
            document_id,
            ancestors_added,
            descriptions_upgraded,
            units_fixed,
            total_positions,
        })
    }
}

fn normalize_crb_pos_code(pos_number: &str) -> Option<String> {
    let digits: String = pos_number.chars().filter(|c| c.is_ascii_digit()).collect();
    if digits.len() == 6 {
        Some(digits)
    } else if digits.len() == 3 {
        Some(format!("{digits}000"))
    } else {
        None
    }
}

fn normalize_pos_formatted(pos_number: &str) -> String {
    let trimmed = pos_number.trim();
    if let Some(d6) = normalize_crb_pos_code(trimmed) {
        format!("{}.{}", &d6[0..3], &d6[3..6])
    } else {
        trimmed.to_string()
    }
}

struct ResolvedImportedText {
    description: String,
    is_reserve: bool,
    hydrated_from_catalog: bool,
}

fn is_generic_var_search_title(title: &str) -> bool {
    let l = title.trim().to_lowercase();
    matches!(
        l.as_str(),
        "" | "specifiche" | "angaben" | "indications" | "specifications" | "diverse" | "diversi"
    )
}

fn resolve_imported_position_text(
    p: &ImportedPositionInput,
    catalog_row: Option<&(bool, Option<String>, Option<String>, String)>,
    chapter_exists_in_catalog: bool,
) -> ResolvedImportedText {
    let primary = p.primary_text.trim();
    let non_empty_vars: Vec<&str> = p
        .var_lines
        .iter()
        .map(|v| v.raw_text.trim())
        .filter(|s| !s.is_empty())
        .collect();

    let join_raw = || -> String {
        let mut parts = Vec::new();
        if !primary.is_empty() {
            parts.push(primary);
        }
        parts.extend(non_empty_vars.iter().copied());
        parts.join("\n")
    };

    // Case 1: Position not found in local CPN catalog (custom/free position or catalog not installed)
    let Some((cat_is_r, _cat_unit, cat_search_title_opt, cat_full_text)) = catalog_row else {
        return ResolvedImportedText {
            description: join_raw(),
            is_reserve: chapter_exists_in_catalog,
            hydrated_from_catalog: false,
        };
    };

    let cat_title = cat_search_title_opt.as_deref().unwrap_or("").trim();
    let cat_full = cat_full_text.trim();
    let primary_matches_title = !primary.is_empty()
        && !cat_title.is_empty()
        && primary.eq_ignore_ascii_case(cat_title);

    // Case 2A: No rtype=3 variable lines at all
    if p.var_lines.is_empty() {
        let primary_is_short_prefix = !primary.is_empty()
            && primary.chars().count() <= 32
            && (cat_full.to_lowercase().starts_with(&primary.to_lowercase())
                || primary.eq_ignore_ascii_case(cat_full));
        if primary.is_empty() || primary_matches_title || primary_is_short_prefix {
            return ResolvedImportedText {
                description: cat_full.to_string(),
                is_reserve: *cat_is_r,
                hydrated_from_catalog: true,
            };
        }
        // Custom self-contained description (e.g. Metrika/GAEB custom text)
        return ResolvedImportedText {
            description: primary.to_string(),
            is_reserve: true,
            hydrated_from_catalog: false,
        };
    }

    // Case 2B: rtype=3 lines are present!
    // Distinguish official SIA 451 CRB variable/option records vs Metrika multi-line text export:
    let cat_has_var_slots = cat_full.contains("...") || is_generic_var_search_title(cat_title);
    let is_sia451_var_overlay =
        (primary.is_empty() || primary_matches_title) && cat_has_var_slots;

    if !is_sia451_var_overlay {
        let combined = join_raw();
        if combined.is_empty() || combined == cat_full {
            return ResolvedImportedText {
                description: cat_full.to_string(),
                is_reserve: *cat_is_r,
                hydrated_from_catalog: true,
            };
        }
        let is_res = *cat_is_r || !cat_full.eq_ignore_ascii_case(&combined);
        return ResolvedImportedText {
            description: combined,
            is_reserve: is_res,
            hydrated_from_catalog: false,
        };
    }

    // Official SIA 451 CRB variable/option reconstruction
    let cat_lines: Vec<&str> = cat_full.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    let mut fixed_lead: Vec<String> = Vec::new();
    let mut var_templates: Vec<&str> = Vec::new();

    if primary_matches_title && !is_generic_var_search_title(cat_title) {
        if let Some(first_var_idx) = cat_lines.iter().position(|l| l.contains("...")) {
            for &l in &cat_lines[..first_var_idx] {
                fixed_lead.push(l.to_string());
            }
            let mut skip_cont_idx: Option<usize> = None;
            if let Some(last_fixed) = fixed_lead.last_mut() {
                if last_fixed.ends_with('-') && first_var_idx + 1 < cat_lines.len() {
                    let cand = cat_lines[first_var_idx + 1];
                    if cand.chars().next().map(|c| c.is_lowercase()).unwrap_or(false)
                        && cand.len() <= 16
                    {
                        last_fixed.pop();
                        last_fixed.push_str(cand);
                        skip_cont_idx = Some(first_var_idx + 1);
                    }
                }
            }
            for (i, &l) in cat_lines.iter().enumerate().skip(first_var_idx) {
                if Some(i) != skip_cont_idx {
                    var_templates.push(l);
                }
            }
        } else {
            var_templates = cat_lines;
        }
    } else {
        var_templates = cat_lines;
    }

    let mut out_lines: Vec<String> = fixed_lead;
    for vl in &p.var_lines {
        let template_opt = if vl.var_group > 0 {
            var_templates.get((vl.var_group - 1) as usize).copied()
        } else {
            None
        };
        let trimmed = vl.raw_text.trim();
        if trimmed.is_empty() {
            // Empty SIA 451 rtype=3 record selects standard CRB option #var_group (e.g. 131.101 #03)
            if let Some(tmpl) = template_opt {
                if !tmpl.trim().is_empty() {
                    out_lines.push(tmpl.trim().to_string());
                }
            }
        } else if vl.raw_text.starts_with("  ") {
            // Leading spaces overlay the dotted template prefix (e.g. `"up = ...."` + `"     Pz"` -> `"up = Pz"`)
            if let Some(tmpl) = template_opt {
                if let Some(dot_idx) = tmpl.find("...") {
                    let prefix = tmpl[..dot_idx].trim_end();
                    if !prefix.is_empty() {
                        out_lines.push(format!("{prefix} {trimmed}"));
                        continue;
                    }
                }
            }
            out_lines.push(trimmed.to_string());
        } else {
            // Free user override line (e.g. `Diversi ......` replaced with user prose)
            out_lines.push(trimmed.to_string());
        }
    }

    let final_desc = if out_lines.is_empty() {
        cat_full.to_string()
    } else {
        out_lines.join("\n")
    };

    ResolvedImportedText {
        description: final_desc,
        is_reserve: true,
        hydrated_from_catalog: true,
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImportedChapterInput {
    pub code: String,
    pub edition_year: i32,
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ImportedVarLine {
    pub var_group: u32,
    pub line_num: u32,
    pub raw_text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ImportedFormulaInput {
    pub formula: String,
    pub quantity: Decimal,
    pub operator: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ImportedPositionInput {
    pub chapter_code: String,
    pub pos_number: String,
    pub primary_text: String,
    pub var_lines: Vec<ImportedVarLine>,
    pub unit: Option<String>,
    pub unit_price: Decimal,
    pub quantity: Decimal,
    pub price_type: Option<String>,
    pub quantity_type: Option<String>,
    pub formulas: Vec<ImportedFormulaInput>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImportedDocumentResult {
    pub document: Document,
    pub positions_imported: usize,
    pub ancestors_hydrated: usize,
    pub descriptions_hydrated: usize,
    pub total_positions: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HydrateStructureResult {
    pub document_id: i64,
    pub ancestors_added: usize,
    pub descriptions_upgraded: usize,
    pub units_fixed: usize,
    pub total_positions: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CatalogImportReport {
    pub chapters_added: usize,
    pub chapters_updated: usize,
    pub positions_indexed: usize,
    pub positions_skipped: usize,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_swiss_mod10_official_example() {
        // SIX official Swiss QR-Bill specification test vector:
        // "21000000000313947143000901" -> check digit '7'
        assert_eq!(swiss_mod10_check_digit("21000000000313947143000901"), '7');
        let qrr = generate_qrr_reference(1, 42, 2);
        assert_eq!(qrr.len(), 27);
        assert_eq!(swiss_mod10_check_digit(&qrr[..26]), qrr.chars().last().unwrap());
    }

    #[test]
    fn test_cpn_ancestor_chain() {
        assert_eq!(
            cpn_ancestor_codes("511111"),
            vec!["000000", "500000", "510000", "511000", "511100", "511110", "511111"]
        );
        assert_eq!(
            cpn_ancestor_codes("111002"),
            vec!["000000", "100000", "110000", "111000", "111002"]
        );
    }

    #[test]
    fn test_import_structured_document_hydrates_ancestors_and_crb_variables() {
        let db = MetrikaDb::open_in_memory().unwrap();
        let proj = db
            .create_project("test", "001", "Demo Test", None, None, None, Some("Esempio"))
            .unwrap();

        // Populate synthetic chapter 901 hierarchy in local CPN catalog
        db.conn
            .execute(
                "INSERT INTO cpn_chapters (id, code, edition_year, version_year, revision, name, language, installed)
                 VALUES (100, '901', 2026, 2026, 0, 'Capitolo demo', 'it', 1)",
                [],
            )
            .unwrap();
        let cat_rows = [
            ("000000", "000.000", None, Some("Condizioni"), "Testo demo\n------------------------------\n. Punto demo."),
            ("100000", "100.000", None, Some("Gruppo A"), "Gruppo demo A, testo inventato"),
            ("110000", "110.000", None, Some("Gruppo A4"), "Gruppo demo A4"),
            ("111000", "111.000", None, Some("Voce A41"), "Voce demo A41."),
            ("111100", "111.100", None, Some("Voce A411"), "Voce demo A411."),
            ("111101", "111.101", Some("up"), Some("Specifiche"), "Campo demo ...................\nAltro campo ..................\nGruppo\nComputo: .....................\nup = .........................\nNote ........................."),
            ("200000", "200.000", None, Some("Gruppo B"), "Gruppo demo B"),
            ("210000", "210.000", None, Some("Gruppo B4"), "Gruppo demo B4"),
            ("212000", "212.000", None, Some("Voce B42"), "Voce demo B42."),
            ("212400", "212.400", None, Some("Voce B424"), "Voce demo B424, variante mobile."),
            ("212420", "212.420", None, Some("Voce B4242"), "Voce demo B4242."),
            ("212421", "212.421", Some("m"), Some("Voce demo,variante"), "Voce demo con variante.\nConcerne pos. ................\nDiversi ......................"),
            ("213000", "213.000", None, Some("Voce B43"), "Voce demo B43."),
            ("213200", "213.200", None, Some("Voce B432"), "Voce demo B432."),
            ("213210", "213.210", None, Some("Voce B4321"), "Voce demo B4321."),
            ("213211", "213.211", Some("pz"), Some("Specifiche"), "Opzione demo 1.\nOpzione demo 2.\nOpzione demo 3."),
        ];
        for (pc, pf, u, st, ft) in cat_rows {
            db.conn
                .execute(
                    "INSERT INTO cpn_positions (chapter_id, pos_code, pos_formatted, pos_type, is_reserve, unit, search_title, full_text)
                     VALUES (100, ?1, ?2, 2, 0, ?3, ?4, ?5)",
                    params![pc, pf, u, st, ft],
                )
                .unwrap();
        }

        // Import ONLY 3 leaf positions 
        let res = db
            .import_structured_document(
                "test",
                proj.id,
                "001.26",
                "OF",
                "Documento demo",
                "it",
                dec!(8.1),
                None,
                None,
                &[ImportedChapterInput {
                    code: "901".into(),
                    edition_year: 2026,
                    name: "Capitolo demo".into(),
                }],
                &[
                    ImportedPositionInput {
                        chapter_code: "901".into(),
                        pos_number: "111.101".into(),
                        primary_text: String::new(),
                        var_lines: vec![ImportedVarLine {
                            var_group: 5,
                            line_num: 1,
                            raw_text: "     Pz".into(),
                        }],
                        unit: Some("up".into()),
                        unit_price: dec!(500),
                        quantity: dec!(1),
                        ..Default::default()
                    },
                    ImportedPositionInput {
                        chapter_code: "901".into(),
                        pos_number: "212.421".into(),
                        primary_text: "Voce demo,variante".into(),
                        var_lines: vec![
                            ImportedVarLine { var_group: 2, line_num: 1, raw_text: "Prima riga".into() },
                            ImportedVarLine { var_group: 2, line_num: 2, raw_text: "seconda riga".into() },
                        ],
                        unit: Some("m".into()),
                        unit_price: dec!(20),
                        quantity: dec!(91),
                        formulas: vec![ImportedFormulaInput {
                            formula: "91".into(),
                            quantity: dec!(91),
                            operator: "+".into(),
                        }],
                        ..Default::default()
                    },
                    ImportedPositionInput {
                        chapter_code: "901".into(),
                        pos_number: "213.211".into(),
                        primary_text: String::new(),
                        var_lines: vec![ImportedVarLine {
                            var_group: 3,
                            line_num: 1,
                            raw_text: String::new(),
                        }],
                        unit: Some("pz".into()),
                        unit_price: dec!(850),
                        quantity: dec!(1),
                        ..Default::default()
                    },
                ],
            )
            .unwrap();

        assert_eq!(res.positions_imported, 3);
        assert_eq!(res.ancestors_hydrated, 13);
        assert_eq!(res.total_positions, 16);

        let full = db.get_full_document(res.document.id).unwrap();
        let nums: Vec<&str> = full.positions.iter().map(|p| p.pos_number.as_str()).collect();
        assert_eq!(
            nums,
            vec![
                "000.000", "100.000", "110.000", "111.000", "111.100", "111.101",
                "200.000", "210.000", "212.000", "212.400", "212.420", "212.421",
                "213.000", "213.200", "213.210", "213.211"
            ]
        );
        let p111 = full.positions.iter().find(|p| p.pos_number == "111.101").unwrap();
        assert_eq!(p111.description, "up = Pz");
        assert!(p111.is_reserve);

        let p212 = full.positions.iter().find(|p| p.pos_number == "212.421").unwrap();
        assert_eq!(
            p212.description,
            "Voce demo con variante.\nPrima riga\nseconda riga"
        );
        assert_eq!(p212.quantity, dec!(91));
        assert_eq!(full.measurements.len(), 1);

        let p213 = full.positions.iter().find(|p| p.pos_number == "213.211").unwrap();
        assert_eq!(p213.description, "Opzione demo 3.");
    }

    #[test]
    fn test_rename_delete_chapter_undo_and_delete_document() {
        let db = MetrikaDb::open_in_memory().unwrap();
        let proj = db
            .create_project("test", "P01", "Progetto Test", None, None, None, None)
            .unwrap();
        let doc1 = db
            .create_document("test", proj.id, "001.26", "OF", "Offerta Originale", None, "it", dec!(8.1))
            .unwrap();
        let p1 = db
            .add_position("test", doc1.id, "901", "111.101", "cpn", false, "Voce cantiere", Some("m"), dec!(10), dec!(50), None)
            .unwrap();
        db.add_measurement("test", p1.id, "4+6", "+", dec!(100), Some("Nord"), None).unwrap();
        db.add_position("test", doc1.id, "241", "211.101", "cpn", false, "Calcestruzzo", Some("m3"), dec!(5), dec!(200), None).unwrap();

        // 1. Rename document + Undo
        let renamed = db.rename_document("test", doc1.id, Some("Offerta Rinominata"), Some("002.26")).unwrap();
        assert_eq!(renamed.title, "Offerta Rinominata");
        assert_eq!(renamed.number, "002.26");
        let undo_r = db.undo_last_command().unwrap().unwrap();
        assert!(undo_r.contains("document_rename"));
        let restored_d = db.get_full_document(doc1.id).unwrap().document;
        assert_eq!(restored_d.title, "Offerta Originale");
        assert_eq!(restored_d.number, "001.26");

        // 2. Delete chapter 901 + Undo restores positions & measurements & totals
        let del_ch = db.delete_document_chapter("test", doc1.id, "901").unwrap();
        assert_eq!(del_ch.positions_deleted, 1);
        let after_ch = db.get_full_document(doc1.id).unwrap();
        assert_eq!(after_ch.positions.len(), 1);
        assert_eq!(after_ch.chapters.len(), 1);
        assert_eq!(after_ch.document.gross_total, dec!(1000));

        let undo_ch = db.undo_last_command().unwrap().unwrap();
        assert!(undo_ch.contains("chapter_delete"));
        let after_undo = db.get_full_document(doc1.id).unwrap();
        assert_eq!(after_undo.positions.len(), 2);
        assert_eq!(after_undo.measurements.len(), 1);
        assert_eq!(after_undo.document.gross_total, dec!(1500));

        // 3. Delete document safely unlinks child document
        let child = db
            .convert_document("test", doc1.id, "CO", "CO-001", Some("Contratto Figlio"), None)
            .unwrap();
        let del_doc = db.delete_document("test", doc1.id).unwrap();
        assert_eq!(del_doc.positions_deleted, 2);
        assert_eq!(del_doc.unlinked_children, 1);
        assert!(db.get_full_document(doc1.id).is_err());
        let child_after = db.get_full_document(child.id).unwrap().document;
        assert_eq!(child_after.parent_document_id, None);
    }
}
