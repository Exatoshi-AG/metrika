#![recursion_limit = "1024"]

//! Metrika MCP Server — JSON-RPC 2.0 over stdio for autonomous AI agent control
//! of Swiss construction projects, CPN/NPK 2026 catalogs, SIA 451 / IfA18 CRBX tenders,
//! formulas, analytical pricing, multi-bidder comparisons, and transactional Undo/Redo.

use anyhow::{anyhow, Result};
use metrika_core::*;
use metrika_db::*;
use metrika_io::*;
use rust_decimal::Decimal;
use rust_decimal_macros::dec;
use serde_json::{json, Value};
use std::io::{self, BufRead, Write};
use std::path::PathBuf;
use std::str::FromStr;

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

fn dec_arg(args: &Value, key: &str, default: Decimal) -> Decimal {
    args.get(key)
        .and_then(|v| {
            if let Some(s) = v.as_str() {
                Decimal::from_str(s.trim()).ok()
            } else if let Some(i) = v.as_i64() {
                Some(Decimal::from(i))
            } else if let Some(n) = v.as_f64() {
                Decimal::from_str(&n.to_string()).ok()
            } else {
                None
            }
        })
        .unwrap_or(default)
}

fn opt_dec_arg(args: &Value, key: &str) -> Option<Decimal> {
    args.get(key).and_then(|v| {
        if v.is_null() {
            None
        } else if let Some(s) = v.as_str() {
            Decimal::from_str(s.trim()).ok()
        } else if let Some(i) = v.as_i64() {
            Some(Decimal::from(i))
        } else if let Some(n) = v.as_f64() {
            Decimal::from_str(&n.to_string()).ok()
        } else {
            None
        }
    })
}

fn tool_definitions() -> Value {
    json!([
        {
            "name": "metrika_status",
            "description": "Return Metrika database status, installed CRB/CPN chapter counts, BKP entries, projects, and documents.",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "cpn_list_chapters",
            "description": "List CRB/CPN/NPK chapters available in the local catalog filtered by language (it/de/fr), version_year (e.g. 2026), installed_only, or text query.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "lang": { "type": "string", "description": "it, de, fr, or en" },
                    "version_year": { "type": "integer", "description": "Catalog version year, e.g. 2026" },
                    "installed_only": { "type": "boolean", "default": true },
                    "query": { "type": "string" }
                }
            }
        },
        {
            "name": "cpn_search",
            "description": "Instant FTS5 full-text search (<5ms) across installed CRB/CPN/NPK positions. Returns chapter, position number, unit, reserve flag, and complete multi-line text.",
            "inputSchema": {
                "type": "object",
                "required": ["query"],
                "properties": {
                    "query": { "type": "string", "description": "Search terms, e.g. 'scavo fosse 5,00' or 'acciaio B500B'" },
                    "chapter_code": { "type": "string", "description": "Optional chapter filter, e.g. '113' or '241'" },
                    "lang": { "type": "string", "description": "Optional language filter (it/de/fr)" },
                    "limit": { "type": "integer", "default": 15 }
                }
            }
        },
        {
            "name": "cpn_get_chapter_tree",
            "description": "Browse the official 5-level CPN hierarchy of a chapter (or paragraph prefix like '111' or '511.1').",
            "inputSchema": {
                "type": "object",
                "required": ["chapter_code"],
                "properties": {
                    "chapter_code": { "type": "string" },
                    "prefix": { "type": "string", "description": "Optional position prefix, e.g. '211' or '511.1'" },
                    "lang": { "type": "string", "default": "it" },
                    "version_year": { "type": "integer", "default": 2026 },
                    "limit": { "type": "integer", "default": 80 }
                }
            }
        },
        {
            "name": "bkp_search",
            "description": "Search Swiss CCC/BKP construction cost classification codes (5,148 entries).",
            "inputSchema": {
                "type": "object",
                "required": ["query"],
                "properties": {
                    "query": { "type": "string" },
                    "lang": { "type": "string" },
                    "limit": { "type": "integer", "default": 20 }
                }
            }
        },
        {
            "name": "eccc_search",
            "description": "Search Swiss element-based cost codes SN 506 511 (eCCC-E / eBKP-H) and SN 506 512 (eCCC-GC / eBKP-T) in IT/DE/FR/EN.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "query": { "type": "string", "default": "" },
                    "standard": { "type": "string", "description": "eCCC-E (eBKP-H) or eCCC-GC (eBKP-T); omit for both" },
                    "level": { "type": "integer", "description": "1 (main group), 2 (element group), or 3 (sub-element)" },
                    "lang": { "type": "string", "default": "it" },
                    "limit": { "type": "integer", "default": 40 }
                }
            }
        },
        {
            "name": "position_set_eccc",
            "description": "Assign or clear an explicit Swiss eCCC-E / eCCC-GC (eBKP-H/T) element code on a document position.",
            "inputSchema": {
                "type": "object",
                "required": ["position_id"],
                "properties": {
                    "position_id": { "type": "integer" },
                    "eccc_code": { "type": "string", "description": "e.g. C2.1, D5.1, E2.1, F1.1, G2.2 — omit or empty to reset to BKP auto-mapping" }
                }
            }
        },
        {
            "name": "document_eccc_summary",
            "description": "Aggregate a document or project cost breakdown by Swiss SN 506 511 (eCCC-E / eBKP-H) or SN 506 512 (eCCC-GC / eBKP-T) element groups, auto-mapping classic BKP/MTK codes where eccc_code is unset.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "document_id": { "type": "integer", "description": "Document ID to summarize (provide document_id or project_id)" },
                    "project_id": { "type": "integer", "description": "Project ID to summarize across active contracts/offers" },
                    "standard": { "type": "string", "default": "eCCC-E", "description": "eCCC-E (eBKP-H) or eCCC-GC (eBKP-T)" },
                    "lang": { "type": "string", "default": "it" }
                }
            }
        },
        {
            "name": "project_list",
            "description": "List all construction projects in Metrika.",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "project_create",
            "description": "Create a new Swiss construction project.",
            "inputSchema": {
                "type": "object",
                "required": ["number", "name"],
                "properties": {
                    "number": { "type": "string" },
                    "name": { "type": "string" },
                    "description": { "type": "string" },
                    "street": { "type": "string" },
                    "post_code": { "type": "string" },
                    "place": { "type": "string" }
                }
            }
        },
        {
            "name": "document_list",
            "description": "List documents (offers, orders, measurements, invoices, regie) optionally filtered by project_id.",
            "inputSchema": {
                "type": "object",
                "properties": { "project_id": { "type": "integer" } }
            }
        },
        {
            "name": "document_create",
            "description": "Create a new construction document (OF=Offer, CO=Order, VC=Measurement, SI=PartialInvoice, AC=Advance, FA=Invoice, FF=Final, FR=Regie, NC=CreditNote) with default Swiss VAT 8.1% condition cascade.",
            "inputSchema": {
                "type": "object",
                "required": ["project_id", "number", "title"],
                "properties": {
                    "project_id": { "type": "integer" },
                    "number": { "type": "string" },
                    "doc_type": { "type": "string", "default": "OF" },
                    "title": { "type": "string" },
                    "subject": { "type": "string" },
                    "language": { "type": "string", "default": "it" },
                    "vat_pct": { "type": "number", "default": 8.1 }
                }
            }
        },
        {
            "name": "document_get",
            "description": "Retrieve full document details including assigned chapters, positions, measurement formulas, commercial conditions, and exact CHF totals.",
            "inputSchema": {
                "type": "object",
                "required": ["document_id"],
                "properties": { "document_id": { "type": "integer" } }
            }
        },
        {
            "name": "document_add_position",
            "description": "Add a CPN, reserve ('R'), free, or heading position to a document and automatically recalculate exact CHF totals.",
            "inputSchema": {
                "type": "object",
                "required": ["document_id", "chapter_code", "pos_number", "description"],
                "properties": {
                    "document_id": { "type": "integer" },
                    "chapter_code": { "type": "string" },
                    "pos_number": { "type": "string" },
                    "line_type": { "type": "string", "default": "cpn", "description": "cpn | reserve_r | free | heading | regie" },
                    "is_reserve": { "type": "boolean", "default": false },
                    "description": { "type": "string" },
                    "unit": { "type": "string" },
                    "quantity": { "type": "number", "default": 0 },
                    "unit_price": { "type": "number", "default": 0 },
                    "bkp_code": { "type": "string" }
                }
            }
        },
        {
            "name": "document_update_position",
            "description": "Update quantity, unit price, description, reserve flag, or BKP code of a position and recalculate document totals (undoable).",
            "inputSchema": {
                "type": "object",
                "required": ["position_id"],
                "properties": {
                    "position_id": { "type": "integer" },
                    "quantity": { "type": "number" },
                    "unit_price": { "type": "number" },
                    "description": { "type": "string" },
                    "is_reserve": { "type": "boolean" },
                    "bkp_code": { "type": "string" }
                }
            }
        },
        {
            "name": "document_add_measurement",
            "description": "Add a Swiss construction measurement formula line (e.g. '80+30-10' or '(12,5+3,5)*2,4') to a position. Auto-evaluates exact Decimal quantity and syncs parent position + document totals.",
            "inputSchema": {
                "type": "object",
                "required": ["position_id", "formula"],
                "properties": {
                    "position_id": { "type": "integer" },
                    "formula": { "type": "string" },
                    "operator": { "type": "string", "default": "+" },
                    "factor_pct": { "type": "number", "default": 100 },
                    "remark": { "type": "string" },
                    "plan_number": { "type": "string" }
                }
            }
        },
        {
            "name": "document_set_conditions",
            "description": "Set commercial conditions (Ribasso %, Sconto %, IVA %) on a document and recalculate exact Swiss 5-Rappen rounded totals.",
            "inputSchema": {
                "type": "object",
                "required": ["document_id"],
                "properties": {
                    "document_id": { "type": "integer" },
                    "discount_pct": { "type": "number" },
                    "cash_discount_pct": { "type": "number" },
                    "vat_pct": { "type": "number" }
                }
            }
        },
        {
            "name": "calculate_price_analysis",
            "description": "Run 4-element Swiss analytical unit price calculation (Salary + Material + Inventory + Subcontractor + Risk/Profit + tiered Swiss Rappenrundung).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "salary_hours": { "type": "number", "default": 0 },
                    "salary_rate_chf": { "type": "number", "default": 0 },
                    "salary_supplement_pct": { "type": "number", "default": 0 },
                    "material_cost_chf": { "type": "number", "default": 0 },
                    "material_supplement_pct": { "type": "number", "default": 0 },
                    "inventory_cost_chf": { "type": "number", "default": 0 },
                    "inventory_supplement_pct": { "type": "number", "default": 0 },
                    "subcontractor_cost_chf": { "type": "number", "default": 0 },
                    "subcontractor_supplement_pct": { "type": "number", "default": 0 },
                    "risk_profit_pct": { "type": "number", "default": 0 },
                    "apply_swiss_rounding": { "type": "boolean", "default": true }
                }
            }
        },
        {
            "name": "crbx_import",
            "description": "Import a Swiss IfA18 (.crbx) or SIA 451 (.01s/.e1s/.d451) file into a project as a structured document.",
            "inputSchema": {
                "type": "object",
                "required": ["project_id", "file_path"],
                "properties": {
                    "project_id": { "type": "integer" },
                    "file_path": { "type": "string" }
                }
            }
        },
        {
            "name": "crbx_export",
            "description": "Export a Metrika document to a standard IfA18 (.crbx) ZIP archive containing SIA 451 (.e1s) records.",
            "inputSchema": {
                "type": "object",
                "required": ["document_id", "output_path"],
                "properties": {
                    "document_id": { "type": "integer" },
                    "output_path": { "type": "string" }
                }
            }
        },
        {
            "name": "eval_formula",
            "description": "Evaluate any Swiss construction geometry/measurement formula with exact Decimal precision and Rappenrundung.",
            "inputSchema": {
                "type": "object",
                "required": ["expression"],
                "properties": { "expression": { "type": "string" } }
            }
        },
        {
            "name": "command_log_list",
            "description": "List recent transactional edits (Agent Diff Review audit trail).",
            "inputSchema": {
                "type": "object",
                "properties": { "limit": { "type": "integer", "default": 20 } }
            }
        },
        {
            "name": "undo_last_command",
            "description": "Undo the most recent undoable write operation and recalculate affected document totals.",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "document_delete_position",
            "description": "Delete a position from a document and recalculate exact CHF totals (fully undoable via undo_last_command).",
            "inputSchema": {
                "type": "object",
                "required": ["position_id"],
                "properties": { "position_id": { "type": "integer" } }
            }
        },
        {
            "name": "document_set_alternative",
            "description": "Toggle whether a position is an Alternative ('A', excluded from gross total) and recalculate totals.",
            "inputSchema": {
                "type": "object",
                "required": ["position_id", "is_alternative"],
                "properties": {
                    "position_id": { "type": "integer" },
                    "is_alternative": { "type": "boolean" }
                }
            }
        },
        {
            "name": "export_pdf",
            "description": "Render a Swiss CRB/CPN tender document to publication-grade PDF via Typst (<0.3s) with Page 1 Recapitulation, 5-level CPN hierarchy, red 'R' reserve windows, and page X of Y footer.",
            "inputSchema": {
                "type": "object",
                "required": ["document_id", "output_path"],
                "properties": {
                    "document_id": { "type": "integer" },
                    "output_path": { "type": "string" },
                    "blank_tender_mode": { "type": "boolean", "default": false },
                    "include_measurements": { "type": "boolean", "default": true }
                }
            }
        },
        {
            "name": "export_docx",
            "description": "Export a Metrika document to native Microsoft Word / Apple Pages (.docx).",
            "inputSchema": {
                "type": "object",
                "required": ["document_id", "output_path"],
                "properties": {
                    "document_id": { "type": "integer" },
                    "output_path": { "type": "string" },
                    "blank_tender_mode": { "type": "boolean", "default": false }
                }
            }
        },
        {
            "name": "export_xlsx",
            "description": "Export a Metrika document to native Excel (.xlsx) with live =ROUND(F*G,2) and =SUM(...) formulas plus commercial conditions.",
            "inputSchema": {
                "type": "object",
                "required": ["document_id", "output_path"],
                "properties": {
                    "document_id": { "type": "integer" },
                    "output_path": { "type": "string" }
                }
            }
        },
        {
            "name": "offer_compare",
            "description": "Multi-bidder Swiss tender comparison ('Specchietto / Preisvergleich') with +-25% anomaly detection. Accepts either `crbx_files` ([{bidder_name, file_path}]) or `document_ids` ([{bidder_name, document_id}]).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "crbx_files": {
                        "type": "array",
                        "items": {
                            "type": "object",
                            "required": ["bidder_name", "file_path"],
                            "properties": {
                                "bidder_name": { "type": "string" },
                                "file_path": { "type": "string" }
                            }
                        }
                    },
                    "document_ids": {
                        "type": "array",
                        "items": {
                            "type": "object",
                            "required": ["bidder_name", "document_id"],
                            "properties": {
                                "bidder_name": { "type": "string" },
                                "document_id": { "type": "integer" }
                            }
                        }
                    },
                    "anomaly_threshold_pct": { "type": "number", "default": 25 }
                }
            }
        },
        {
            "name": "address_list",
            "description": "List Swiss address book entries (clients, contractors, architects, suppliers) optionally filtered by address_type or search query.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "address_type": { "type": "string", "description": "client | contractor | architect | supplier | sender" },
                    "query": { "type": "string" }
                }
            }
        },
        {
            "name": "address_create",
            "description": "Create a new address book entry (Anagrafica / Adressverwaltung) with Swiss CHE VAT/IBAN fields.",
            "inputSchema": {
                "type": "object",
                "required": ["name"],
                "properties": {
                    "name": { "type": "string" },
                    "address_type": { "type": "string", "default": "client" },
                    "contact_person": { "type": "string" },
                    "street": { "type": "string" },
                    "post_code": { "type": "string" },
                    "place": { "type": "string" },
                    "country": { "type": "string", "default": "CH" },
                    "email": { "type": "string" },
                    "phone": { "type": "string" },
                    "iban": { "type": "string" },
                    "vat_number": { "type": "string" }
                }
            }
        },
        {
            "name": "price_analysis_save",
            "description": "Compute and persist a 4-element Swiss Kalkulation (Salary, Material, Inventory, Subcontractor + Risk/Profit) on a position and optionally apply the Swiss-rounded unit price directly to the position.",
            "inputSchema": {
                "type": "object",
                "required": ["position_id"],
                "properties": {
                    "position_id": { "type": "integer" },
                    "salary_hours": { "type": "number", "default": 0 },
                    "salary_rate_chf": { "type": "number", "default": 0 },
                    "salary_supplement_pct": { "type": "number", "default": 0 },
                    "material_cost_chf": { "type": "number", "default": 0 },
                    "material_supplement_pct": { "type": "number", "default": 0 },
                    "inventory_cost_chf": { "type": "number", "default": 0 },
                    "inventory_supplement_pct": { "type": "number", "default": 0 },
                    "subcontractor_cost_chf": { "type": "number", "default": 0 },
                    "subcontractor_supplement_pct": { "type": "number", "default": 0 },
                    "risk_profit_pct": { "type": "number", "default": 0 },
                    "apply_swiss_rounding": { "type": "boolean", "default": true },
                    "apply_to_position": { "type": "boolean", "default": true }
                }
            }
        },
        {
            "name": "cost_control_list",
            "description": "List Swiss BKP/CCC cost control lines (Budget vs Awarded vs Variations vs Billed vs Forecast vs Variance) for a project.",
            "inputSchema": {
                "type": "object",
                "required": ["project_id"],
                "properties": { "project_id": { "type": "integer" } }
            }
        },
        {
            "name": "cost_control_upsert",
            "description": "Create or update a Swiss BKP cost control budget line for a project.",
            "inputSchema": {
                "type": "object",
                "required": ["project_id", "bkp_code", "description", "budget_chf"],
                "properties": {
                    "project_id": { "type": "integer" },
                    "bkp_code": { "type": "string" },
                    "description": { "type": "string" },
                    "budget_chf": { "type": "number" },
                    "awarded_chf": { "type": "number", "default": 0 },
                    "variations_chf": { "type": "number", "default": 0 },
                    "billed_chf": { "type": "number", "default": 0 },
                    "forecast_chf": { "type": "number" }
                }
            }
        },
        {
            "name": "cost_control_sync",
            "description": "Auto-aggregate awarded (CO or latest OF) and billed (SI/AC/FA/FF/FR) amounts by BKP/CPN code across all documents of a project.",
            "inputSchema": {
                "type": "object",
                "required": ["project_id"],
                "properties": { "project_id": { "type": "integer" } }
            }
        },
        {
            "name": "cpn_add_with_ancestors",
            "description": "Insert a CPN 2026 catalog position by cpn_position_id TOGETHER with all missing 5-level CRB ancestor headings (000 -> 500 -> 510 -> 511 -> 511.100 -> 511.111) and keep chapter order sorted.",
            "inputSchema": {
                "type": "object",
                "required": ["document_id", "cpn_position_id"],
                "properties": {
                    "document_id": { "type": "integer" },
                    "cpn_position_id": { "type": "integer" },
                    "as_reserve": { "type": "boolean", "default": false },
                    "quantity": { "type": "number", "default": 0 },
                    "unit_price": { "type": "number", "default": 0 },
                    "custom_text": { "type": "string" }
                }
            }
        },
        {
            "name": "document_convert",
            "description": "Convert a document along the official Swiss construction lifecycle: OF -> CO (Order Confirmation), CO -> VC (Measurement Protocol), CO|SI -> SI (Progressive Situation #N with automatic prior billing deduction & retention & QRR), CO|SI -> FF (Final Invoice).",
            "inputSchema": {
                "type": "object",
                "required": ["source_document_id", "target_doc_type", "new_number"],
                "properties": {
                    "source_document_id": { "type": "integer" },
                    "target_doc_type": { "type": "string", "description": "CO | VC | SI | AC | FF | FA" },
                    "new_number": { "type": "string" },
                    "new_title": { "type": "string" },
                    "retention_pct": { "type": "number" }
                }
            }
        },
        {
            "name": "document_situation_progress",
            "description": "Compute full Swiss progressive billing table (Contract vs Previous vs Period vs Cumulative, % progress, Diff, Retention, Prior Advances, Net Payable CHF) for SI / FF / VC documents.",
            "inputSchema": {
                "type": "object",
                "required": ["document_id"],
                "properties": { "document_id": { "type": "integer" } }
            }
        },
        {
            "name": "document_global_modify",
            "description": "Batch modify unit prices (+-pct), apply Swiss Rappenrundung, or bulk assign BKP / PriceType across a document or chapter (100% undoable).",
            "inputSchema": {
                "type": "object",
                "required": ["document_id"],
                "properties": {
                    "document_id": { "type": "integer" },
                    "chapter_filter": { "type": "string" },
                    "price_delta_pct": { "type": "number" },
                    "apply_swiss_rounding": { "type": "boolean", "default": true },
                    "set_bkp": { "type": "string" },
                    "set_price_type": { "type": "string", "description": "A|F|G|I|K|N|P|R" }
                }
            }
        },
        {
            "name": "document_copy_positions",
            "description": "Copy positions (optionally filtered by chapter_code) from one Metrika document into another.",
            "inputSchema": {
                "type": "object",
                "required": ["src_document_id", "dst_document_id"],
                "properties": {
                    "src_document_id": { "type": "integer" },
                    "dst_document_id": { "type": "integer" },
                    "chapter_filter": { "type": "string" }
                }
            }
        },
        {
            "name": "document_renumber",
            "description": "Renumber priced positions in a chapter sequentially.",
            "inputSchema": {
                "type": "object",
                "required": ["document_id", "chapter_code"],
                "properties": {
                    "document_id": { "type": "integer" },
                    "chapter_code": { "type": "string" },
                    "start_num": { "type": "integer", "default": 111101 },
                    "step": { "type": "integer", "default": 1 }
                }
            }
        },
        {
            "name": "document_set_conditions_ext",
            "description": "Set full Swiss SIA 118 condition cascade: discount_pct (Ribasso), cash_discount_pct (Sconto), retention_pct (Trattenuta garanzia), advance_deduction_chf (Deduzione acconti/situazioni prec.), and vat_pct (IVA 8.1%).",
            "inputSchema": {
                "type": "object",
                "required": ["document_id"],
                "properties": {
                    "document_id": { "type": "integer" },
                    "discount_pct": { "type": "number" },
                    "cash_discount_pct": { "type": "number" },
                    "retention_pct": { "type": "number" },
                    "advance_deduction_chf": { "type": "number" },
                    "vat_pct": { "type": "number" }
                }
            }
        },
        {
            "name": "company_profile_get",
            "description": "Get configured Swiss company/sender profile (address, QR-IBAN, CHE VAT number, payment days) used on cover sheets and SIX QR-Bills.",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "company_profile_save",
            "description": "Save Swiss company/sender profile (name, street, house_number, post_code, place, country, iban, qr_iban, vat_number, payment_days, footer_text).",
            "inputSchema": {
                "type": "object",
                "required": ["name"],
                "properties": {
                    "name": { "type": "string" },
                    "street": { "type": "string", "default": "" },
                    "house_number": { "type": "string", "default": "" },
                    "post_code": { "type": "string", "default": "6900" },
                    "place": { "type": "string", "default": "Lugano" },
                    "country": { "type": "string", "default": "CH" },
                    "email": { "type": "string", "default": "" },
                    "phone": { "type": "string", "default": "" },
                    "iban": { "type": "string", "default": "" },
                    "qr_iban": { "type": "string", "default": "" },
                    "vat_number": { "type": "string", "default": "" },
                    "payment_days": { "type": "integer", "default": 30 },
                    "footer_text": { "type": "string", "default": "Metrika · Exatoshi AG" }
                }
            }
        },
        {
            "name": "regie_list",
            "description": "List Swiss daily daywork / Regie reports (Rapporti a regia) with their labor/machine/material lines.",
            "inputSchema": {
                "type": "object",
                "properties": { "project_id": { "type": "integer" } }
            }
        },
        {
            "name": "regie_create",
            "description": "Create a new Swiss daily Regie report (Rapporto giornaliero a regia).",
            "inputSchema": {
                "type": "object",
                "required": ["project_id", "report_number", "work_date", "title"],
                "properties": {
                    "project_id": { "type": "integer" },
                    "report_number": { "type": "string" },
                    "work_date": { "type": "string" },
                    "title": { "type": "string" },
                    "description": { "type": "string" },
                    "bkp_code": { "type": "string" }
                }
            }
        },
        {
            "name": "regie_add_line",
            "description": "Add a labor (lohn), machine (maschine), material (material), or subcontractor (fremd) line to a Regie report.",
            "inputSchema": {
                "type": "object",
                "required": ["report_id", "description", "quantity", "unit_rate_chf"],
                "properties": {
                    "report_id": { "type": "integer" },
                    "category": { "type": "string", "default": "lohn" },
                    "description": { "type": "string" },
                    "worker_or_item": { "type": "string" },
                    "unit": { "type": "string", "default": "h" },
                    "quantity": { "type": "number" },
                    "unit_rate_chf": { "type": "number" },
                    "supplement_pct": { "type": "number", "default": 0 }
                }
            }
        },
        {
            "name": "regie_invoice_to_fr",
            "description": "Group one or more Regie daily reports into an official Swiss Regie Invoice (FR) with automatic QRR reference.",
            "inputSchema": {
                "type": "object",
                "required": ["project_id", "report_ids", "invoice_number"],
                "properties": {
                    "project_id": { "type": "integer" },
                    "report_ids": { "type": "array", "items": { "type": "integer" } },
                    "invoice_number": { "type": "string" },
                    "title": { "type": "string" },
                    "vat_pct": { "type": "number", "default": 8.1 }
                }
            }
        },
        {
            "name": "export_pdf_advanced",
            "description": "Full PDF export: cover sheet with client/architect/engineer, recapitulation, 5-level CPN or progress claim with difference columns, CRB short text mode, blank tender mode, measurements, chapter filter, and official SIX Swiss QR-Bill payment slip.",
            "inputSchema": {
                "type": "object",
                "required": ["document_id", "output_path"],
                "properties": {
                    "document_id": { "type": "integer" },
                    "output_path": { "type": "string" },
                    "include_cover_sheet": { "type": "boolean", "default": true },
                    "include_recapitulation": { "type": "boolean", "default": true },
                    "include_positions": { "type": "boolean", "default": true },
                    "blank_tender_mode": { "type": "boolean", "default": false },
                    "include_measurements": { "type": "boolean", "default": true },
                    "include_diff_columns": { "type": "boolean", "default": false },
                    "short_text_mode": { "type": "boolean", "default": false },
                    "include_qr_bill": { "type": "boolean", "default": false },
                    "chapter_filter": { "type": "array", "items": { "type": "string" } }
                }
            }
        },
        {
            "name": "project_update_details",
            "description": "Update project partners (client, architect, engineer address IDs), site location, submission deadline, work start date, or status.",
            "inputSchema": {
                "type": "object",
                "required": ["project_id"],
                "properties": {
                    "project_id": { "type": "integer" },
                    "name": { "type": "string" },
                    "description": { "type": "string" },
                    "street": { "type": "string" },
                    "post_code": { "type": "string" },
                    "place": { "type": "string" },
                    "client_address_id": { "type": "integer" },
                    "architect_address_id": { "type": "integer" },
                    "engineer_address_id": { "type": "integer" },
                    "deadline_offer": { "type": "string" },
                    "work_start": { "type": "string" },
                    "status": { "type": "string" }
                }
            }
        },
        {
            "name": "document_update_header",
            "description": "Update document title, number, subject, status, payment days, due date, cover-sheet start_text, payment end_text, or internal notes.",
            "inputSchema": {
                "type": "object",
                "required": ["document_id"],
                "properties": {
                    "document_id": { "type": "integer" },
                    "title": { "type": "string" },
                    "number": { "type": "string" },
                    "subject": { "type": "string" },
                    "status": { "type": "string" },
                    "payment_days": { "type": "integer" },
                    "due_date": { "type": "string" },
                    "start_text": { "type": "string" },
                    "end_text": { "type": "string" },
                    "notes": { "type": "string" }
                }
            }
        },
        {
            "name": "export_accounting",
            "description": "Export a Metrika invoice/situation/document to Swiss accounting suites: Banana Contabilità+ (.tsv), Abacus AbaConnect (.xml), or Bexio API v2 (.json).",
            "inputSchema": {
                "type": "object",
                "required": ["document_id", "target", "output_path"],
                "properties": {
                    "document_id": { "type": "integer" },
                    "target": { "type": "string", "enum": ["banana", "abacus", "bexio"] },
                    "output_path": { "type": "string" },
                    "debtor_account": { "type": "string", "default": "1100" },
                    "revenue_account": { "type": "string", "default": "3200" },
                    "vat_code_override": { "type": "string" }
                }
            }
        },
        {
            "name": "export_gaeb",
            "description": "Export a Metrika document to GAEB DA XML 3.2 (X81 specification, X83 blank tender, X84 priced offer, X86 contract).",
            "inputSchema": {
                "type": "object",
                "required": ["document_id", "output_path"],
                "properties": {
                    "document_id": { "type": "integer" },
                    "phase": { "type": "string", "default": "X84" },
                    "output_path": { "type": "string" }
                }
            }
        },
        {
            "name": "import_gaeb",
            "description": "Import a GAEB DA XML (X81/X83/X84/X86) tender or offer file into a Metrika project.",
            "inputSchema": {
                "type": "object",
                "required": ["project_id", "file_path"],
                "properties": {
                    "project_id": { "type": "integer" },
                    "file_path": { "type": "string" },
                    "doc_type": { "type": "string", "default": "OF" }
                }
            }
        },
        {
            "name": "import_crbx_catalog",
            "description": "Import official user-purchased CRB/CPN/NPK chapters from a .crbx / .e1s / .01s file directly into Metrika's local FTS5 CPN catalog.",
            "inputSchema": {
                "type": "object",
                "required": ["file_path"],
                "properties": {
                    "file_path": { "type": "string" },
                    "language": { "type": "string", "default": "it" },
                    "version_year": { "type": "integer", "default": 2026 }
                }
            }
        },
        {
            "name": "document_hydrate_structure",
            "description": "Hydrate all missing upstream 5-level CRB/CPN chapter headings (000 -> 100 -> 110 -> 111 -> 111.100 -> 111.110) and upgrade truncated catalog short-titles on an existing document without touching prices or measurements.",
            "inputSchema": {
                "type": "object",
                "required": ["document_id"],
                "properties": {
                    "document_id": { "type": "integer" }
                }
            }
        },
        {
            "name": "document_rename",
            "description": "Rename a document's title and/or number (fully undoable via undo_last_command).",
            "inputSchema": {
                "type": "object",
                "required": ["document_id"],
                "properties": {
                    "document_id": { "type": "integer" },
                    "title": { "type": "string" },
                    "number": { "type": "string" }
                }
            }
        },
        {
            "name": "document_delete",
            "description": "Permanently delete an entire document (positions, chapters, conditions, measurements). Safely unlinks child documents and invoiced regie reports. Requires confirm=true.",
            "inputSchema": {
                "type": "object",
                "required": ["document_id", "confirm"],
                "properties": {
                    "document_id": { "type": "integer" },
                    "confirm": { "type": "boolean" }
                }
            }
        },
        {
            "name": "document_delete_chapter",
            "description": "Delete an entire chapter (capitolato) and all its positions/measurements from a document, recalculating totals. Fully undoable via undo_last_command.",
            "inputSchema": {
                "type": "object",
                "required": ["document_id", "chapter_code"],
                "properties": {
                    "document_id": { "type": "integer" },
                    "chapter_code": { "type": "string" }
                }
            }
        },
        {
            "name": "open_catalog_list_packs",
            "description": "List all installed Metrika OpenCatalog CH / Store / Manufacturer / Open-Data catalog packs (100% separate from CRB/NPK).",
            "inputSchema": {
                "type": "object",
                "properties": {}
            }
        },
        {
            "name": "open_catalog_search",
            "description": "Full-text FTS5 search across installed Metrika OpenCatalog CH packs (IT/DE/FR/EN, indicative CH min/median/max prices, 4-element Kalkulation breakdown, manufacturer SKU).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "query": { "type": "string" },
                    "pack_slug": { "type": "string" },
                    "trade_group": { "type": "string" },
                    "limit": { "type": "integer", "default": 30 }
                }
            }
        },
        {
            "name": "open_catalog_add_item",
            "description": "Insert a Metrika OpenCatalog item into a document with localized IT/DE/FR/EN text, Swiss regional price factor (TI/ZH/GE/VD/BE/BS/GR/LU), min/median/max tier, and automatic 4-element Kalkulation.",
            "inputSchema": {
                "type": "object",
                "required": ["document_id", "item_id"],
                "properties": {
                    "document_id": { "type": "integer" },
                    "item_id": { "type": "integer" },
                    "lang": { "type": "string", "default": "it" },
                    "price_tier": { "type": "string", "enum": ["min", "median", "max", "zero", "kalk"], "default": "median" },
                    "region_code": { "type": "string", "description": "Optional Swiss canton code e.g. TI, ZH, GE, VD, BE" },
                    "quantity": { "type": "string", "default": "0" },
                    "custom_unit_price": { "type": "string" }
                }
            }
        },
        {
            "name": "open_catalog_install_file",
            "description": "Install or update a signed .metrikacat catalog pack from a local file into SQLite FTS5.",
            "inputSchema": {
                "type": "object",
                "required": ["file_path"],
                "properties": {
                    "file_path": { "type": "string" },
                    "require_official_signature": { "type": "boolean", "default": false }
                }
            }
        }
    ])
}

fn dispatch_tool(db: &mut MetrikaDb, db_path_str: &str, name: &str, args: &Value) -> Result<Value> {
    match name {
        "metrika_status" => Ok(serde_json::to_value(db.stats(db_path_str)?)?),
        "cpn_list_chapters" => {
            let lang = args.get("lang").and_then(|v| v.as_str());
            let year = args.get("version_year").and_then(|v| v.as_i64()).map(|v| v as i32);
            let installed = args.get("installed_only").and_then(|v| v.as_bool()).unwrap_or(true);
            let query = args.get("query").and_then(|v| v.as_str());
            Ok(serde_json::to_value(db.list_cpn_chapters(lang, year, installed, query)?)?)
        }
        "cpn_search" => {
            let q = args.get("query").and_then(|v| v.as_str()).ok_or_else(|| anyhow!("missing query"))?;
            let ch = args.get("chapter_code").and_then(|v| v.as_str());
            let lang = args.get("lang").and_then(|v| v.as_str());
            let limit = args.get("limit").and_then(|v| v.as_i64()).unwrap_or(15);
            let t0 = std::time::Instant::now();
            let hits = db.search_cpn(q, ch, lang, limit)?;
            Ok(json!({
                "elapsed_ms": (t0.elapsed().as_secs_f64() * 1000.0 * 100.0).round() / 100.0,
                "count": hits.len(),
                "hits": hits
            }))
        }
        "cpn_get_chapter_tree" => {
            let ch = args.get("chapter_code").and_then(|v| v.as_str()).ok_or_else(|| anyhow!("missing chapter_code"))?;
            let pref = args.get("prefix").and_then(|v| v.as_str());
            let lang = args.get("lang").and_then(|v| v.as_str()).unwrap_or("it");
            let year = args.get("version_year").and_then(|v| v.as_i64()).unwrap_or(2026) as i32;
            let limit = args.get("limit").and_then(|v| v.as_i64()).unwrap_or(80);
            Ok(serde_json::to_value(db.get_cpn_chapter_positions(ch, pref, lang, year, limit)?)?)
        }
        "bkp_search" => {
            let q = args.get("query").and_then(|v| v.as_str()).ok_or_else(|| anyhow!("missing query"))?;
            let lang = args.get("lang").and_then(|v| v.as_str());
            let limit = args.get("limit").and_then(|v| v.as_i64()).unwrap_or(20);
            Ok(serde_json::to_value(db.search_bkp(q, lang, limit)?)?)
        }
        "eccc_search" => {
            let q = args.get("query").and_then(|v| v.as_str()).unwrap_or("");
            let std = args.get("standard").and_then(|v| v.as_str());
            let lvl = match args.get("level") {
                None | Some(Value::Null) => None,
                Some(v) => {
                    let n = v.as_i64().ok_or_else(|| anyhow!("level must be an integer 1..=3"))?;
                    if !(1..=3).contains(&n) {
                        return Err(anyhow!("level must be between 1 and 3"));
                    }
                    Some(n as i32)
                }
            };
            let lang = args.get("lang").and_then(|v| v.as_str()).unwrap_or("it");
            let limit = args.get("limit").and_then(|v| v.as_i64()).unwrap_or(100);
            Ok(serde_json::to_value(db.search_eccc(q, std, lvl, lang, limit)?)?)
        }
        "position_set_eccc" => {
            let pid = args.get("position_id").and_then(|v| v.as_i64()).ok_or_else(|| anyhow!("missing position_id"))?;
            let code = match args.get("eccc_code") {
                None | Some(Value::Null) => None,
                Some(Value::String(s)) => Some(s.as_str()),
                Some(_) => return Err(anyhow!("eccc_code must be a string or null")),
            };
            Ok(serde_json::to_value(db.set_position_eccc("mcp", pid, code)?)?)
        }
        "document_eccc_summary" => {
            let std = args.get("standard").and_then(|v| v.as_str());
            let lang = args.get("lang").and_then(|v| v.as_str()).unwrap_or("it");
            let did = args.get("document_id").and_then(|v| v.as_i64());
            let pid = args.get("project_id").and_then(|v| v.as_i64());
            match (did, pid) {
                (Some(_), Some(_)) => Err(anyhow!("Provide either document_id or project_id, not both")),
                (Some(d), None) => Ok(serde_json::to_value(db.document_eccc_summary(d, std, lang)?)?),
                (None, Some(p)) => Ok(serde_json::to_value(db.project_eccc_summary(p, std, lang)?)?),
                (None, None) => Err(anyhow!("Provide document_id or project_id")),
            }
        }
        "project_list" => Ok(serde_json::to_value(db.list_projects()?)?),
        "project_create" => {
            let num = args.get("number").and_then(|v| v.as_str()).ok_or_else(|| anyhow!("missing number"))?;
            let nm = args.get("name").and_then(|v| v.as_str()).ok_or_else(|| anyhow!("missing name"))?;
            let p = db.create_project(
                "mcp", num, nm,
                args.get("description").and_then(|v| v.as_str()),
                args.get("street").and_then(|v| v.as_str()),
                args.get("post_code").and_then(|v| v.as_str()),
                args.get("place").and_then(|v| v.as_str()),
            )?;
            Ok(serde_json::to_value(p)?)
        }
        "document_list" => {
            let pid = args.get("project_id").and_then(|v| v.as_i64());
            Ok(serde_json::to_value(db.list_documents(pid)?)?)
        }
        "document_create" => {
            let pid = args.get("project_id").and_then(|v| v.as_i64()).ok_or_else(|| anyhow!("missing project_id"))?;
            let num = args.get("number").and_then(|v| v.as_str()).ok_or_else(|| anyhow!("missing number"))?;
            let title = args.get("title").and_then(|v| v.as_str()).ok_or_else(|| anyhow!("missing title"))?;
            let dt = args.get("doc_type").and_then(|v| v.as_str()).unwrap_or("OF");
            let subj = args.get("subject").and_then(|v| v.as_str());
            let lang = args.get("language").and_then(|v| v.as_str()).unwrap_or("it");
            let vat = dec_arg(args, "vat_pct", dec!(8.1));
            Ok(serde_json::to_value(db.create_document("mcp", pid, num, dt, title, subj, lang, vat)?)?)
        }
        "document_get" => {
            let did = args.get("document_id").and_then(|v| v.as_i64()).ok_or_else(|| anyhow!("missing document_id"))?;
            Ok(serde_json::to_value(db.get_full_document(did)?)?)
        }
        "document_add_position" => {
            let did = args.get("document_id").and_then(|v| v.as_i64()).ok_or_else(|| anyhow!("missing document_id"))?;
            let ch = args.get("chapter_code").and_then(|v| v.as_str()).ok_or_else(|| anyhow!("missing chapter_code"))?;
            let pn = args.get("pos_number").and_then(|v| v.as_str()).ok_or_else(|| anyhow!("missing pos_number"))?;
            let desc = args.get("description").and_then(|v| v.as_str()).ok_or_else(|| anyhow!("missing description"))?;
            let lt = args.get("line_type").and_then(|v| v.as_str()).unwrap_or("cpn");
            let is_r = args.get("is_reserve").and_then(|v| v.as_bool()).unwrap_or(false);
            let unit = args.get("unit").and_then(|v| v.as_str());
            let qty = dec_arg(args, "quantity", dec!(0));
            let price = dec_arg(args, "unit_price", dec!(0));
            let bkp = args.get("bkp_code").and_then(|v| v.as_str());
            Ok(serde_json::to_value(db.add_position("mcp", did, ch, pn, lt, is_r, desc, unit, qty, price, bkp)?)?)
        }
        "document_update_position" => {
            let pid = args.get("position_id").and_then(|v| v.as_i64()).ok_or_else(|| anyhow!("missing position_id"))?;
            let qty = opt_dec_arg(args, "quantity");
            let price = opt_dec_arg(args, "unit_price");
            let desc = args.get("description").and_then(|v| v.as_str());
            let is_r = args.get("is_reserve").and_then(|v| v.as_bool());
            let bkp = args.get("bkp_code").and_then(|v| v.as_str());
            Ok(serde_json::to_value(db.update_position("mcp", pid, qty, price, desc, is_r, bkp)?)?)
        }
        "document_add_measurement" => {
            let pid = args.get("position_id").and_then(|v| v.as_i64()).ok_or_else(|| anyhow!("missing position_id"))?;
            let formula = args.get("formula").and_then(|v| v.as_str()).ok_or_else(|| anyhow!("missing formula"))?;
            let op = args.get("operator").and_then(|v| v.as_str()).unwrap_or("+");
            let factor = dec_arg(args, "factor_pct", dec!(100));
            let remark = args.get("remark").and_then(|v| v.as_str());
            let plan = args.get("plan_number").and_then(|v| v.as_str());
            Ok(serde_json::to_value(db.add_measurement("mcp", pid, formula, op, factor, remark, plan)?)?)
        }
        "document_set_conditions" => {
            let did = args.get("document_id").and_then(|v| v.as_i64()).ok_or_else(|| anyhow!("missing document_id"))?;
            let d = opt_dec_arg(args, "discount_pct");
            let s = opt_dec_arg(args, "cash_discount_pct");
            let v = opt_dec_arg(args, "vat_pct");
            Ok(serde_json::to_value(db.set_document_conditions("mcp", did, d, s, v)?)?)
        }
        "calculate_price_analysis" => {
            let inp = PriceAnalysisInput {
                salary_hours: dec_arg(args, "salary_hours", dec!(0)),
                salary_rate_chf: dec_arg(args, "salary_rate_chf", dec!(0)),
                salary_supplement_pct: dec_arg(args, "salary_supplement_pct", dec!(0)),
                material_cost_chf: dec_arg(args, "material_cost_chf", dec!(0)),
                material_supplement_pct: dec_arg(args, "material_supplement_pct", dec!(0)),
                inventory_cost_chf: dec_arg(args, "inventory_cost_chf", dec!(0)),
                inventory_supplement_pct: dec_arg(args, "inventory_supplement_pct", dec!(0)),
                subcontractor_cost_chf: dec_arg(args, "subcontractor_cost_chf", dec!(0)),
                subcontractor_supplement_pct: dec_arg(args, "subcontractor_supplement_pct", dec!(0)),
                risk_profit_pct: dec_arg(args, "risk_profit_pct", dec!(0)),
                apply_swiss_rounding: args.get("apply_swiss_rounding").and_then(|v| v.as_bool()).unwrap_or(true),
            };
            let res = calculate_price_analysis(&inp, &RoundingTable::swiss_unit_price_default());
            Ok(serde_json::to_value(res)?)
        }
        "crbx_import" => {
            let pid = args.get("project_id").and_then(|v| v.as_i64()).ok_or_else(|| anyhow!("missing project_id"))?;
            let path = PathBuf::from(args.get("file_path").and_then(|v| v.as_str()).ok_or_else(|| anyhow!("missing file_path"))?);
            let parsed = read_crbx_or_sia451(&path)?;
            let num = if parsed.document_number.is_empty() { "CRBX-001" } else { &parsed.document_number };
            let title = if parsed.title.is_empty() { "Import CRBX" } else { &parsed.title };
            let (disc, cash, vat_opt) = parsed.extract_conditions_summary();
            let vat = vat_opt.unwrap_or(dec!(8.1));
            let (chapters, positions) = sia451_to_db_inputs(&parsed);
            let res = db.import_structured_document(
                "mcp", pid, num, "OF", title, &parsed.language, vat, disc, cash, &chapters, &positions,
            )?;
            let totals = db.recalculate_document(res.document.id)?;
            Ok(json!({
                "document_id": res.document.id,
                "positions_imported": res.positions_imported,
                "ancestors_hydrated": res.ancestors_hydrated,
                "descriptions_hydrated": res.descriptions_hydrated,
                "total_positions": res.total_positions,
                "totals": totals
            }))
        }
        "crbx_export" => {
            let did = args.get("document_id").and_then(|v| v.as_i64()).ok_or_else(|| anyhow!("missing document_id"))?;
            let out = PathBuf::from(args.get("output_path").and_then(|v| v.as_str()).ok_or_else(|| anyhow!("missing output_path"))?);
            let full = db.get_full_document(did)?;
            let proj = db.get_project(full.document.project_id)?;
            let inp = ExportDocInput {
                project: &proj,
                document: &full.document,
                chapters: &full.chapters,
                positions: &full.positions,
                measurements: &full.measurements,
                conditions: &full.conditions,
                blank_tender_mode: false,
                include_measurements: true,
            };
            let sia = export_input_to_sia451(&inp, "Metrika MCP");
            write_crbx(&sia, &out)?;
            Ok(json!({"ok": true, "output_path": out.display().to_string(), "positions": full.positions.len()}))
        }
        "document_delete_position" => {
            let pid = args.get("position_id").and_then(|v| v.as_i64()).ok_or_else(|| anyhow!("missing position_id"))?;
            Ok(serde_json::to_value(db.delete_position("mcp", pid)?)?)
        }
        "document_set_alternative" => {
            let pid = args.get("position_id").and_then(|v| v.as_i64()).ok_or_else(|| anyhow!("missing position_id"))?;
            let alt = args.get("is_alternative").and_then(|v| v.as_bool()).ok_or_else(|| anyhow!("missing is_alternative"))?;
            Ok(serde_json::to_value(db.set_position_alternative("mcp", pid, alt)?)?)
        }
        "export_pdf" => {
            let t0 = std::time::Instant::now();
            let did = args.get("document_id").and_then(|v| v.as_i64()).ok_or_else(|| anyhow!("missing document_id"))?;
            let out = PathBuf::from(args.get("output_path").and_then(|v| v.as_str()).ok_or_else(|| anyhow!("missing output_path"))?);
            let blank = args.get("blank_tender_mode").and_then(|v| v.as_bool()).unwrap_or(false);
            let meas = args.get("include_measurements").and_then(|v| v.as_bool()).unwrap_or(true);
            let full = db.get_full_document(did)?;
            let proj = db.get_project(full.document.project_id)?;
            let inp = ExportDocInput {
                project: &proj, document: &full.document, chapters: &full.chapters,
                positions: &full.positions, measurements: &full.measurements, conditions: &full.conditions,
                blank_tender_mode: blank, include_measurements: meas,
            };
            export_pdf(&inp, &out)?;
            Ok(json!({
                "ok": true, "format": "pdf", "output_path": out.display().to_string(),
                "positions": full.positions.len(), "elapsed_ms": (t0.elapsed().as_secs_f64() * 1000.0).round()
            }))
        }
        "export_docx" => {
            let t0 = std::time::Instant::now();
            let did = args.get("document_id").and_then(|v| v.as_i64()).ok_or_else(|| anyhow!("missing document_id"))?;
            let out = PathBuf::from(args.get("output_path").and_then(|v| v.as_str()).ok_or_else(|| anyhow!("missing output_path"))?);
            let blank = args.get("blank_tender_mode").and_then(|v| v.as_bool()).unwrap_or(false);
            let full = db.get_full_document(did)?;
            let proj = db.get_project(full.document.project_id)?;
            let inp = ExportDocInput {
                project: &proj, document: &full.document, chapters: &full.chapters,
                positions: &full.positions, measurements: &full.measurements, conditions: &full.conditions,
                blank_tender_mode: blank, include_measurements: true,
            };
            export_docx(&inp, &out)?;
            Ok(json!({
                "ok": true, "format": "docx", "output_path": out.display().to_string(),
                "positions": full.positions.len(), "elapsed_ms": (t0.elapsed().as_secs_f64() * 1000.0).round()
            }))
        }
        "export_xlsx" => {
            let t0 = std::time::Instant::now();
            let did = args.get("document_id").and_then(|v| v.as_i64()).ok_or_else(|| anyhow!("missing document_id"))?;
            let out = PathBuf::from(args.get("output_path").and_then(|v| v.as_str()).ok_or_else(|| anyhow!("missing output_path"))?);
            let full = db.get_full_document(did)?;
            let proj = db.get_project(full.document.project_id)?;
            let inp = ExportDocInput {
                project: &proj, document: &full.document, chapters: &full.chapters,
                positions: &full.positions, measurements: &full.measurements, conditions: &full.conditions,
                blank_tender_mode: false, include_measurements: true,
            };
            export_xlsx(&inp, &out)?;
            Ok(json!({
                "ok": true, "format": "xlsx", "output_path": out.display().to_string(),
                "positions": full.positions.len(), "elapsed_ms": (t0.elapsed().as_secs_f64() * 1000.0).round()
            }))
        }
        "offer_compare" => {
            let mut offers = Vec::new();
            if let Some(arr) = args.get("crbx_files").and_then(|v| v.as_array()) {
                for item in arr {
                    let b = item.get("bidder_name").and_then(|v| v.as_str()).ok_or_else(|| anyhow!("missing bidder_name"))?;
                    let fp = item.get("file_path").and_then(|v| v.as_str()).ok_or_else(|| anyhow!("missing file_path"))?;
                    let doc = read_crbx_or_sia451(&PathBuf::from(fp))?;
                    offers.push(BidderOffer { bidder_name: b.into(), doc });
                }
            }
            if let Some(arr) = args.get("document_ids").and_then(|v| v.as_array()) {
                for item in arr {
                    let b = item.get("bidder_name").and_then(|v| v.as_str()).ok_or_else(|| anyhow!("missing bidder_name"))?;
                    let did = item.get("document_id").and_then(|v| v.as_i64()).ok_or_else(|| anyhow!("missing document_id"))?;
                    let full = db.get_full_document(did)?;
                    let proj = db.get_project(full.document.project_id)?;
                    let inp = ExportDocInput {
                        project: &proj, document: &full.document, chapters: &full.chapters,
                        positions: &full.positions, measurements: &full.measurements, conditions: &full.conditions,
                        blank_tender_mode: false, include_measurements: true,
                    };
                    offers.push(BidderOffer { bidder_name: b.into(), doc: export_input_to_sia451(&inp, b) });
                }
            }
            if offers.len() < 2 {
                return Err(anyhow!("offer_compare requires at least 2 offers in crbx_files or document_ids"));
            }
            let thr = dec_arg(args, "anomaly_threshold_pct", dec!(25));
            Ok(serde_json::to_value(compare_offers(&offers, thr))?)
        }
        "address_list" => {
            let at = args.get("address_type").and_then(|v| v.as_str());
            let q = args.get("query").and_then(|v| v.as_str());
            Ok(serde_json::to_value(db.list_addresses(at, q)?)?)
        }
        "address_create" => {
            let name = args.get("name").and_then(|v| v.as_str()).ok_or_else(|| anyhow!("missing name"))?;
            let at = args.get("address_type").and_then(|v| v.as_str()).unwrap_or("client");
            Ok(serde_json::to_value(db.create_address(
                "mcp",
                name,
                at,
                args.get("contact_person").and_then(|v| v.as_str()),
                args.get("street").and_then(|v| v.as_str()),
                args.get("post_code").and_then(|v| v.as_str()),
                args.get("place").and_then(|v| v.as_str()),
                args.get("country").and_then(|v| v.as_str()),
                args.get("email").and_then(|v| v.as_str()),
                args.get("phone").and_then(|v| v.as_str()),
                args.get("iban").and_then(|v| v.as_str()),
                args.get("vat_number").and_then(|v| v.as_str()),
            )?)?)
        }
        "price_analysis_save" => {
            let pid = args.get("position_id").and_then(|v| v.as_i64()).ok_or_else(|| anyhow!("missing position_id"))?;
            let inp = PriceAnalysisInput {
                salary_hours: dec_arg(args, "salary_hours", dec!(0)),
                salary_rate_chf: dec_arg(args, "salary_rate_chf", dec!(0)),
                salary_supplement_pct: dec_arg(args, "salary_supplement_pct", dec!(0)),
                material_cost_chf: dec_arg(args, "material_cost_chf", dec!(0)),
                material_supplement_pct: dec_arg(args, "material_supplement_pct", dec!(0)),
                inventory_cost_chf: dec_arg(args, "inventory_cost_chf", dec!(0)),
                inventory_supplement_pct: dec_arg(args, "inventory_supplement_pct", dec!(0)),
                subcontractor_cost_chf: dec_arg(args, "subcontractor_cost_chf", dec!(0)),
                subcontractor_supplement_pct: dec_arg(args, "subcontractor_supplement_pct", dec!(0)),
                risk_profit_pct: dec_arg(args, "risk_profit_pct", dec!(0)),
                apply_swiss_rounding: args.get("apply_swiss_rounding").and_then(|v| v.as_bool()).unwrap_or(true),
            };
            let apply = args.get("apply_to_position").and_then(|v| v.as_bool()).unwrap_or(true);
            Ok(serde_json::to_value(db.save_price_analysis("mcp", pid, &inp, apply)?)?)
        }
        "cost_control_list" => {
            let pid = args.get("project_id").and_then(|v| v.as_i64()).ok_or_else(|| anyhow!("missing project_id"))?;
            Ok(serde_json::to_value(db.list_cost_control(pid)?)?)
        }
        "cost_control_upsert" => {
            let pid = args.get("project_id").and_then(|v| v.as_i64()).ok_or_else(|| anyhow!("missing project_id"))?;
            let bkp = args.get("bkp_code").and_then(|v| v.as_str()).ok_or_else(|| anyhow!("missing bkp_code"))?;
            let desc = args.get("description").and_then(|v| v.as_str()).ok_or_else(|| anyhow!("missing description"))?;
            let budget = opt_dec_arg(args, "budget_chf").ok_or_else(|| anyhow!("missing or invalid budget_chf"))?;
            let awarded = dec_arg(args, "awarded_chf", dec!(0));
            let vars = dec_arg(args, "variations_chf", dec!(0));
            let billed = dec_arg(args, "billed_chf", dec!(0));
            let forecast = opt_dec_arg(args, "forecast_chf");
            Ok(serde_json::to_value(db.upsert_cost_control("mcp", pid, bkp, desc, budget, awarded, vars, billed, forecast)?)?)
        }
        "cost_control_sync" => {
            let pid = args.get("project_id").and_then(|v| v.as_i64()).ok_or_else(|| anyhow!("missing project_id"))?;
            Ok(serde_json::to_value(db.sync_cost_control_from_documents("mcp", pid)?)?)
        }
        "cpn_add_with_ancestors" => {
            let did = args.get("document_id").and_then(|v| v.as_i64()).ok_or_else(|| anyhow!("missing document_id"))?;
            let cid = args.get("cpn_position_id").and_then(|v| v.as_i64()).ok_or_else(|| anyhow!("missing cpn_position_id"))?;
            let as_r = args.get("as_reserve").and_then(|v| v.as_bool()).unwrap_or(false);
            let qty = dec_arg(args, "quantity", dec!(0));
            let price = dec_arg(args, "unit_price", dec!(0));
            let custom = args.get("custom_text").and_then(|v| v.as_str());
            Ok(serde_json::to_value(db.add_cpn_position_with_ancestors("mcp", did, cid, as_r, qty, price, custom)?)?)
        }
        "document_convert" => {
            let sid = args.get("source_document_id").and_then(|v| v.as_i64()).ok_or_else(|| anyhow!("missing source_document_id"))?;
            let tgt = args.get("target_doc_type").and_then(|v| v.as_str()).ok_or_else(|| anyhow!("missing target_doc_type"))?;
            let num = args.get("new_number").and_then(|v| v.as_str()).ok_or_else(|| anyhow!("missing new_number"))?;
            let title = args.get("new_title").and_then(|v| v.as_str());
            let ret = opt_dec_arg(args, "retention_pct");
            Ok(serde_json::to_value(db.convert_document("mcp", sid, tgt, num, title, ret)?)?)
        }
        "document_situation_progress" => {
            let did = args.get("document_id").and_then(|v| v.as_i64()).ok_or_else(|| anyhow!("missing document_id"))?;
            Ok(serde_json::to_value(db.get_situation_progress(did)?)?)
        }
        "document_global_modify" => {
            let did = args.get("document_id").and_then(|v| v.as_i64()).ok_or_else(|| anyhow!("missing document_id"))?;
            let ch = args.get("chapter_filter").and_then(|v| v.as_str());
            let delta = opt_dec_arg(args, "price_delta_pct");
            let round = args.get("apply_swiss_rounding").and_then(|v| v.as_bool()).unwrap_or(true);
            let bkp = args.get("set_bkp").and_then(|v| v.as_str());
            let pt = args.get("set_price_type").and_then(|v| v.as_str());
            Ok(serde_json::to_value(db.global_modify_document("mcp", did, ch, delta, round, bkp, pt)?)?)
        }
        "document_copy_positions" => {
            let src = args.get("src_document_id").and_then(|v| v.as_i64()).ok_or_else(|| anyhow!("missing src_document_id"))?;
            let dst = args.get("dst_document_id").and_then(|v| v.as_i64()).ok_or_else(|| anyhow!("missing dst_document_id"))?;
            let ch = args.get("chapter_filter").and_then(|v| v.as_str());
            let count = db.copy_positions_between_documents("mcp", src, dst, ch)?;
            Ok(json!({"ok": true, "copied_positions": count}))
        }
        "document_renumber" => {
            let did = args.get("document_id").and_then(|v| v.as_i64()).ok_or_else(|| anyhow!("missing document_id"))?;
            let ch = args.get("chapter_code").and_then(|v| v.as_str()).ok_or_else(|| anyhow!("missing chapter_code"))?;
            let start = args.get("start_num").and_then(|v| v.as_i64()).unwrap_or(111101) as i32;
            let step = args.get("step").and_then(|v| v.as_i64()).unwrap_or(1) as i32;
            let count = db.renumber_free_positions("mcp", did, ch, start, step)?;
            Ok(json!({"ok": true, "renumbered": count}))
        }
        "document_set_conditions_ext" => {
            let did = args.get("document_id").and_then(|v| v.as_i64()).ok_or_else(|| anyhow!("missing document_id"))?;
            Ok(serde_json::to_value(db.set_document_conditions_ext(
                "mcp",
                did,
                opt_dec_arg(args, "discount_pct"),
                opt_dec_arg(args, "cash_discount_pct"),
                opt_dec_arg(args, "retention_pct"),
                opt_dec_arg(args, "advance_deduction_chf"),
                opt_dec_arg(args, "vat_pct"),
            )?)?)
        }
        "company_profile_get" => Ok(serde_json::to_value(db.get_company_profile()?)?),
        "company_profile_save" => {
            let cur = db.get_company_profile()?;
            let prof = CompanyProfile {
                id: 1,
                name: args.get("name").and_then(|v| v.as_str()).unwrap_or(&cur.name).into(),
                street: args.get("street").and_then(|v| v.as_str()).unwrap_or(&cur.street).into(),
                house_number: args.get("house_number").and_then(|v| v.as_str()).unwrap_or(&cur.house_number).into(),
                post_code: args.get("post_code").and_then(|v| v.as_str()).unwrap_or(&cur.post_code).into(),
                place: args.get("place").and_then(|v| v.as_str()).unwrap_or(&cur.place).into(),
                country: args.get("country").and_then(|v| v.as_str()).unwrap_or(&cur.country).into(),
                email: args.get("email").and_then(|v| v.as_str()).unwrap_or(&cur.email).into(),
                phone: args.get("phone").and_then(|v| v.as_str()).unwrap_or(&cur.phone).into(),
                website: args.get("website").and_then(|v| v.as_str()).unwrap_or(&cur.website).into(),
                iban: args.get("iban").and_then(|v| v.as_str()).unwrap_or(&cur.iban).into(),
                qr_iban: args.get("qr_iban").and_then(|v| v.as_str()).unwrap_or(&cur.qr_iban).into(),
                vat_number: args.get("vat_number").and_then(|v| v.as_str()).unwrap_or(&cur.vat_number).into(),
                payment_days: args.get("payment_days").and_then(|v| v.as_i64()).map(|v| v as i32).unwrap_or(cur.payment_days),
                footer_text: args.get("footer_text").and_then(|v| v.as_str()).unwrap_or(&cur.footer_text).into(),
            };
            Ok(serde_json::to_value(db.save_company_profile("mcp", &prof)?)?)
        }
        "regie_list" => {
            let pid = args.get("project_id").and_then(|v| v.as_i64());
            Ok(serde_json::to_value(db.list_regie_reports(pid)?)?)
        }
        "regie_create" => {
            let pid = args.get("project_id").and_then(|v| v.as_i64()).ok_or_else(|| anyhow!("missing project_id"))?;
            let num = args.get("report_number").and_then(|v| v.as_str()).ok_or_else(|| anyhow!("missing report_number"))?;
            let dt = args.get("work_date").and_then(|v| v.as_str()).ok_or_else(|| anyhow!("missing work_date"))?;
            let title = args.get("title").and_then(|v| v.as_str()).ok_or_else(|| anyhow!("missing title"))?;
            let desc = args.get("description").and_then(|v| v.as_str());
            let bkp = args.get("bkp_code").and_then(|v| v.as_str());
            Ok(serde_json::to_value(db.create_regie_report("mcp", pid, num, dt, title, desc, bkp)?)?)
        }
        "regie_add_line" => {
            let rid = args.get("report_id").and_then(|v| v.as_i64()).ok_or_else(|| anyhow!("missing report_id"))?;
            let cat = args.get("category").and_then(|v| v.as_str()).unwrap_or("lohn");
            let desc = args.get("description").and_then(|v| v.as_str()).ok_or_else(|| anyhow!("missing description"))?;
            let w = args.get("worker_or_item").and_then(|v| v.as_str());
            let unit = args.get("unit").and_then(|v| v.as_str()).unwrap_or("h");
            let qty = dec_arg(args, "quantity", dec!(0));
            let rate = dec_arg(args, "unit_rate_chf", dec!(0));
            let sup = dec_arg(args, "supplement_pct", dec!(0));
            Ok(serde_json::to_value(db.add_regie_line("mcp", rid, cat, desc, w, unit, qty, rate, sup)?)?)
        }
        "regie_invoice_to_fr" => {
            let pid = args.get("project_id").and_then(|v| v.as_i64()).ok_or_else(|| anyhow!("missing project_id"))?;
            let rids: Vec<i64> = args.get("report_ids").and_then(|v| v.as_array()).ok_or_else(|| anyhow!("missing report_ids"))?
                .iter().filter_map(|x| x.as_i64()).collect();
            let num = args.get("invoice_number").and_then(|v| v.as_str()).ok_or_else(|| anyhow!("missing invoice_number"))?;
            let title = args.get("title").and_then(|v| v.as_str());
            let vat = dec_arg(args, "vat_pct", dec!(8.1));
            Ok(serde_json::to_value(db.invoice_regie_reports_to_fr("mcp", pid, &rids, num, title, vat)?)?)
        }
        "export_pdf_advanced" => {
            let t0 = std::time::Instant::now();
            let did = args.get("document_id").and_then(|v| v.as_i64()).ok_or_else(|| anyhow!("missing document_id"))?;
            let out = PathBuf::from(args.get("output_path").and_then(|v| v.as_str()).ok_or_else(|| anyhow!("missing output_path"))?);
            let full = db.get_full_document(did)?;
            let proj = db.get_project(full.document.project_id)?;
            let comp = db.get_company_profile()?;
            let client = proj.client_address_id.and_then(|id| db.get_address(id).ok().flatten());
            let arch = proj.architect_address_id.and_then(|id| db.get_address(id).ok().flatten());
            let eng = proj.engineer_address_id.and_then(|id| db.get_address(id).ok().flatten());
            let ch_filter: Vec<String> = args
                .get("chapter_filter")
                .and_then(|v| v.as_array())
                .map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect())
                .unwrap_or_default();
            let opts = PdfPrintOptions {
                include_cover_sheet: args.get("include_cover_sheet").and_then(|v| v.as_bool()).unwrap_or(true),
                include_recapitulation: args.get("include_recapitulation").and_then(|v| v.as_bool()).unwrap_or(true),
                include_positions: args.get("include_positions").and_then(|v| v.as_bool()).unwrap_or(true),
                blank_tender_mode: args.get("blank_tender_mode").and_then(|v| v.as_bool()).unwrap_or(false),
                include_measurements: args.get("include_measurements").and_then(|v| v.as_bool()).unwrap_or(true),
                include_diff_columns: args.get("include_diff_columns").and_then(|v| v.as_bool()).unwrap_or(false),
                short_text_mode: args.get("short_text_mode").and_then(|v| v.as_bool()).unwrap_or(false),
                include_qr_bill: args.get("include_qr_bill").and_then(|v| v.as_bool()).unwrap_or(false),
                chapter_filter: ch_filter,
            };
            let adv = AdvancedExportInput {
                base: ExportDocInput {
                    project: &proj, document: &full.document, chapters: &full.chapters,
                    positions: &full.positions, measurements: &full.measurements, conditions: &full.conditions,
                    blank_tender_mode: opts.blank_tender_mode, include_measurements: opts.include_measurements,
                },
                company: Some(&comp),
                client: client.as_ref(),
                architect: arch.as_ref(),
                engineer: eng.as_ref(),
                options: opts,
            };
            export_pdf_advanced(&adv, &out)?;
            Ok(json!({
                "ok": true, "format": "pdf", "output_path": out.display().to_string(),
                "positions": full.positions.len(), "elapsed_ms": (t0.elapsed().as_secs_f64() * 1000.0).round()
            }))
        }
        "eval_formula" => {
            let expr = args.get("expression").and_then(|v| v.as_str()).ok_or_else(|| anyhow!("missing expression"))?;
            let val = eval_formula(expr)?;
            Ok(json!({
                "expression": expr,
                "result": val.to_string(),
                "round_5_rappen": round_5_rappen(val).to_string(),
                "round_swiss_unit_tier": RoundingTable::swiss_unit_price_default().round(val).to_string()
            }))
        }
        "command_log_list" => {
            let lim = args.get("limit").and_then(|v| v.as_i64()).unwrap_or(20);
            Ok(serde_json::to_value(db.list_command_log(lim)?)?)
        }
        "undo_last_command" => {
            Ok(json!({"result": db.undo_last_command()?}))
        }
        "project_update_details" => {
            let pid = args.get("project_id").and_then(|v| v.as_i64()).ok_or_else(|| anyhow!("missing project_id"))?;
            let p = db.update_project_details(
                "mcp",
                pid,
                args.get("name").and_then(|v| v.as_str()),
                args.get("description").and_then(|v| v.as_str()),
                args.get("street").and_then(|v| v.as_str()),
                args.get("post_code").and_then(|v| v.as_str()),
                args.get("place").and_then(|v| v.as_str()),
                args.get("client_address_id").and_then(|v| v.as_i64()),
                args.get("architect_address_id").and_then(|v| v.as_i64()),
                args.get("engineer_address_id").and_then(|v| v.as_i64()),
                args.get("deadline_offer").and_then(|v| v.as_str()),
                args.get("work_start").and_then(|v| v.as_str()),
                args.get("status").and_then(|v| v.as_str()),
            )?;
            Ok(serde_json::to_value(p)?)
        }
        "document_update_header" => {
            let did = args.get("document_id").and_then(|v| v.as_i64()).ok_or_else(|| anyhow!("missing document_id"))?;
            let d = db.update_document_header(
                "mcp",
                did,
                args.get("title").and_then(|v| v.as_str()),
                args.get("number").and_then(|v| v.as_str()),
                args.get("subject").and_then(|v| v.as_str()),
                args.get("status").and_then(|v| v.as_str()),
                args.get("payment_days").and_then(|v| v.as_i64()).map(|n| n as i32),
                args.get("due_date").and_then(|v| v.as_str()),
                args.get("start_text").and_then(|v| v.as_str()),
                args.get("end_text").and_then(|v| v.as_str()),
                args.get("notes").and_then(|v| v.as_str()),
            )?;
            Ok(serde_json::to_value(d)?)
        }
        "export_accounting" => {
            let did = args.get("document_id").and_then(|v| v.as_i64()).ok_or_else(|| anyhow!("missing document_id"))?;
            let target_str = args.get("target").and_then(|v| v.as_str()).unwrap_or("banana");
            let out = PathBuf::from(args.get("output_path").and_then(|v| v.as_str()).ok_or_else(|| anyhow!("missing output_path"))?);
            let target = match target_str.to_lowercase().as_str() {
                "abacus" => AccountingTarget::Abacus,
                "bexio" => AccountingTarget::Bexio,
                _ => AccountingTarget::Banana,
            };
            let full = db.get_full_document(did)?;
            let proj = db.get_project(full.document.project_id)?;
            let comp = db.get_company_profile()?;
            let client = proj.client_address_id.and_then(|id| db.get_address(id).ok().flatten());
            let mut cfg = AccountingExportConfig::default();
            if let Some(da) = args.get("debtor_account").and_then(|v| v.as_str()) {
                cfg.debtor_account = da.into();
            }
            if let Some(ra) = args.get("revenue_account").and_then(|v| v.as_str()) {
                cfg.revenue_account = ra.into();
            }
            cfg.vat_code_override = args.get("vat_code_override").and_then(|v| v.as_str()).map(String::from);
            let inp = ExportDocInput {
                project: &proj, document: &full.document, chapters: &full.chapters,
                positions: &full.positions, measurements: &full.measurements, conditions: &full.conditions,
                blank_tender_mode: false, include_measurements: false,
            };
            export_accounting(target, &inp, Some(&comp), client.as_ref(), &cfg, &out)?;
            Ok(json!({"ok": true, "target": target_str, "output_path": out.display().to_string()}))
        }
        "export_gaeb" => {
            let did = args.get("document_id").and_then(|v| v.as_i64()).ok_or_else(|| anyhow!("missing document_id"))?;
            let phase_str = args.get("phase").and_then(|v| v.as_str()).unwrap_or("X84");
            let out = PathBuf::from(args.get("output_path").and_then(|v| v.as_str()).ok_or_else(|| anyhow!("missing output_path"))?);
            let phase = GaebPhase::from_str_loose(phase_str);
            let full = db.get_full_document(did)?;
            let proj = db.get_project(full.document.project_id)?;
            let inp = ExportDocInput {
                project: &proj, document: &full.document, chapters: &full.chapters,
                positions: &full.positions, measurements: &full.measurements, conditions: &full.conditions,
                blank_tender_mode: matches!(phase, GaebPhase::X81 | GaebPhase::X83),
                include_measurements: false,
            };
            write_gaeb_xml(&inp, phase, &out)?;
            Ok(json!({"ok": true, "phase": phase_str, "output_path": out.display().to_string(), "positions": full.positions.len()}))
        }
        "import_gaeb" => {
            let pid = args.get("project_id").and_then(|v| v.as_i64()).ok_or_else(|| anyhow!("missing project_id"))?;
            let path = PathBuf::from(args.get("file_path").and_then(|v| v.as_str()).ok_or_else(|| anyhow!("missing file_path"))?);
            let dtype = args.get("doc_type").and_then(|v| v.as_str()).unwrap_or("OF");
            let parsed = read_gaeb_xml(&path)?;
            let (chapters, positions) = sia451_to_db_inputs(&parsed);
            let res = db.import_structured_document(
                "mcp", pid, &parsed.document_number, dtype, &parsed.title, &parsed.language,
                dec!(8.1), None, None, &chapters, &positions,
            )?;
            let totals = db.recalculate_document(res.document.id)?;
            Ok(json!({
                "document_id": res.document.id,
                "title": res.document.title,
                "chapters": parsed.chapters.len(),
                "positions_imported": res.positions_imported,
                "ancestors_hydrated": res.ancestors_hydrated,
                "total_positions": res.total_positions,
                "totals": totals
            }))
        }
        "import_crbx_catalog" => {
            let path = PathBuf::from(args.get("file_path").and_then(|v| v.as_str()).ok_or_else(|| anyhow!("missing file_path"))?);
            let lang = args.get("language").and_then(|v| v.as_str()).unwrap_or("it");
            let ver = args.get("version_year").and_then(|v| v.as_i64()).unwrap_or(2026) as i32;
            let parsed = read_crbx_or_sia451(&path)?;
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
            let rep = db.import_catalog_entries("mcp", lang, ver, &chs, &pos)?;
            Ok(serde_json::to_value(rep)?)
        }
        "document_hydrate_structure" => {
            let did = args.get("document_id").and_then(|v| v.as_i64()).ok_or_else(|| anyhow!("missing document_id"))?;
            Ok(serde_json::to_value(db.hydrate_document_structure("mcp", did)?)?)
        }
        "document_rename" => {
            let did = args.get("document_id").and_then(|v| v.as_i64()).ok_or_else(|| anyhow!("missing document_id"))?;
            let title = args.get("title").and_then(|v| v.as_str());
            let number = args.get("number").and_then(|v| v.as_str());
            Ok(serde_json::to_value(db.rename_document("mcp", did, title, number)?)?)
        }
        "document_delete" => {
            let did = args.get("document_id").and_then(|v| v.as_i64()).ok_or_else(|| anyhow!("missing document_id"))?;
            let confirm = args.get("confirm").and_then(|v| v.as_bool()).unwrap_or(false);
            if !confirm {
                return Err(anyhow!("document_delete requires confirm=true"));
            }
            Ok(serde_json::to_value(db.delete_document("mcp", did)?)?)
        }
        "document_delete_chapter" => {
            let did = args.get("document_id").and_then(|v| v.as_i64()).ok_or_else(|| anyhow!("missing document_id"))?;
            let ch = args.get("chapter_code").and_then(|v| v.as_str()).ok_or_else(|| anyhow!("missing chapter_code"))?;
            Ok(serde_json::to_value(db.delete_document_chapter("mcp", did, ch)?)?)
        }
        "open_catalog_list_packs" => Ok(serde_json::to_value(db.list_open_catalog_packs()?)?),
        "open_catalog_search" => {
            let q = args.get("query").and_then(|v| v.as_str());
            let slug = args.get("pack_slug").and_then(|v| v.as_str());
            let tg = args.get("trade_group").and_then(|v| v.as_str());
            let limit = args.get("limit").and_then(|v| v.as_i64()).unwrap_or(30);
            let hits = db.search_open_catalog(q, slug, tg, limit)?;
            Ok(json!({ "count": hits.len(), "items": hits }))
        }
        "open_catalog_add_item" => {
            let did = args.get("document_id").and_then(|v| v.as_i64()).ok_or_else(|| anyhow!("missing document_id"))?;
            let iid = args.get("item_id").and_then(|v| v.as_i64()).ok_or_else(|| anyhow!("missing item_id"))?;
            let lang = args.get("lang").and_then(|v| v.as_str()).unwrap_or("it");
            let tier = args.get("price_tier").and_then(|v| v.as_str()).unwrap_or("median");
            let region = args.get("region_code").and_then(|v| v.as_str());
            let qty = match args.get("quantity") {
                None | Some(Value::Null) => Decimal::ZERO,
                Some(v) => {
                    let s = v.as_str().map(|x| x.to_string()).or_else(|| v.as_f64().map(|f| f.to_string()))
                        .ok_or_else(|| anyhow!("invalid quantity"))?;
                    let norm = s.trim().replace('\'', "").replace('’', "").replace(',', ".");
                    Decimal::from_str(&norm).map_err(|_| anyhow!("invalid quantity: {s}"))?
                }
            };
            let custom_up = match args.get("custom_unit_price") {
                None | Some(Value::Null) => None,
                Some(v) => {
                    let s = v.as_str().map(|x| x.to_string()).or_else(|| v.as_f64().map(|f| f.to_string()))
                        .ok_or_else(|| anyhow!("invalid custom_unit_price"))?;
                    let norm = s.trim().replace('\'', "").replace('’', "").replace(',', ".");
                    Some(Decimal::from_str(&norm).map_err(|_| anyhow!("invalid custom_unit_price: {s}"))?)
                }
            };
            Ok(serde_json::to_value(db.add_open_catalog_item_to_document(
                "mcp", did, iid, lang, tier, region, qty, custom_up,
            )?)?)
        }
        "open_catalog_install_file" => {
            let fp = args.get("file_path").and_then(|v| v.as_str()).ok_or_else(|| anyhow!("missing file_path"))?;
            let req_sig = args.get("require_official_signature").and_then(|v| v.as_bool()).unwrap_or(false);
            Ok(serde_json::to_value(db.install_metrikacat_file("mcp", &PathBuf::from(fp), req_sig)?)?)
        }
        other => Err(anyhow!("Unknown tool: {other}")),
    }
}

fn main() -> Result<()> {
    let db_path = default_db_path()?;
    let db_path_str = db_path.display().to_string();
    let mut db = MetrikaDb::open(&db_path)?;

    let stdin = io::stdin();
    let mut stdout = io::stdout();

    for line in stdin.lock().lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        let req: Value = match serde_json::from_str(&line) {
            Ok(v) => v,
            Err(e) => {
                let err = json!({"jsonrpc": "2.0", "id": null, "error": {"code": -32700, "message": format!("Parse error: {e}")}});
                writeln!(stdout, "{err}")?;
                stdout.flush()?;
                continue;
            }
        };
        let id = req.get("id").cloned();
        let method = req.get("method").and_then(|v| v.as_str()).unwrap_or("");

        // Notifications have no id and expect no reply
        if id.is_none() {
            continue;
        }
        let id = id.unwrap();

        let resp = match method {
            "initialize" => json!({
                "jsonrpc": "2.0",
                "id": id,
                "result": {
                    "protocolVersion": "2024-11-05",
                    "capabilities": { "tools": { "listChanged": false } },
                    "serverInfo": { "name": "metrika-mcp", "version": env!("CARGO_PKG_VERSION") }
                }
            }),
            "ping" => json!({ "jsonrpc": "2.0", "id": id, "result": {} }),
            "tools/list" => json!({
                "jsonrpc": "2.0",
                "id": id,
                "result": { "tools": tool_definitions() }
            }),
            "tools/call" => {
                let params = req.get("params").cloned().unwrap_or_else(|| json!({}));
                let name = params.get("name").and_then(|v| v.as_str()).unwrap_or("");
                let args = params.get("arguments").cloned().unwrap_or_else(|| json!({}));
                match dispatch_tool(&mut db, &db_path_str, name, &args) {
                    Ok(val) => json!({
                        "jsonrpc": "2.0",
                        "id": id,
                        "result": {
                            "content": [{ "type": "text", "text": serde_json::to_string_pretty(&val)? }],
                            "isError": false
                        }
                    }),
                    Err(e) => json!({
                        "jsonrpc": "2.0",
                        "id": id,
                        "result": {
                            "content": [{ "type": "text", "text": format!("Error: {e}") }],
                            "isError": true
                        }
                    }),
                }
            }
            _ => json!({
                "jsonrpc": "2.0",
                "id": id,
                "error": { "code": -32601, "message": format!("Method not found: {method}") }
            }),
        };

        writeln!(stdout, "{resp}")?;
        stdout.flush()?;
    }
    Ok(())
}
