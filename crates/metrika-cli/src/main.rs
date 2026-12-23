use anyhow::Result;
use clap::{Parser, Subcommand};
use metrika_core::*;
use metrika_db::*;
use metrika_io::*;
use rust_decimal::Decimal;
use rust_decimal_macros::dec;
use std::path::PathBuf;
use std::str::FromStr;

#[derive(Parser)]
#[command(name = "metrika", about = "Metrika CLI — Open-Core Swiss Construction Administration (Exatoshi AG)")]
struct Cli {
    /// Override SQLite database path (default: ~/.local/share/metrika/metrika.db)
    #[arg(long, global = true)]
    db: Option<PathBuf>,

    #[command(subcommand)]
    cmd: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Show database statistics and installed catalog summary
    Status,
    /// Seed synthetic open-source demo data (zero CRB/private data)
    SeedDemo,
    /// CPN/NPK catalog commands
    Cpn {
        #[command(subcommand)]
        sub: CpnCmd,
    },
    /// Search Swiss BKP/CCC cost classification
    Bkp {
        query: String,
        #[arg(long)]
        lang: Option<String>,
        #[arg(long, default_value_t = 20)]
        limit: i64,
    },
    /// Project commands
    Project {
        #[command(subcommand)]
        sub: ProjectCmd,
    },
    /// Document commands
    Doc {
        #[command(subcommand)]
        sub: DocCmd,
    },
    /// SIA 451 / IfA18 CRBX I/O commands
    Io {
        #[command(subcommand)]
        sub: IoCmd,
    },
    /// Evaluate a Swiss construction measurement formula
    Calc {
        expr: String,
    },
    /// OpenCatalog CH (.metrikacat) catalogue commands
    Catalog {
        #[command(subcommand)]
        sub: CatalogCmd,
    },
}

#[derive(Subcommand)]
enum CatalogCmd {
    Packs,
    Install {
        path: PathBuf,
        #[arg(long)]
        verify_official: bool,
    },
    Search {
        query: String,
        #[arg(long)]
        pack: Option<String>,
        #[arg(long, default_value_t = 20)]
        limit: i64,
    },
    Delete {
        slug: String,
    },
}

#[derive(Subcommand)]
enum CpnCmd {
    Chapters {
        #[arg(long)]
        lang: Option<String>,
        #[arg(long)]
        year: Option<i32>,
        #[arg(long)]
        installed: bool,
        #[arg(long)]
        query: Option<String>,
    },
    Search {
        query: String,
        #[arg(long)]
        chapter: Option<String>,
        #[arg(long)]
        lang: Option<String>,
        #[arg(long, default_value_t = 15)]
        limit: i64,
    },
    Tree {
        chapter: String,
        #[arg(long)]
        prefix: Option<String>,
        #[arg(long, default_value = "it")]
        lang: String,
        #[arg(long, default_value_t = 2026)]
        year: i32,
        #[arg(long, default_value_t = 50)]
        limit: i64,
    },
}

#[derive(Subcommand)]
enum ProjectCmd {
    List,
    Create {
        #[arg(long)]
        number: String,
        #[arg(long)]
        name: String,
        #[arg(long)]
        place: Option<String>,
    },
}

#[derive(Subcommand)]
enum DocCmd {
    List {
        #[arg(long)]
        project_id: Option<i64>,
    },
    Show {
        document_id: i64,
    },
    Recalc {
        document_id: i64,
    },
    Rename {
        document_id: i64,
        #[arg(long)]
        title: Option<String>,
        #[arg(long)]
        number: Option<String>,
    },
    Delete {
        document_id: i64,
    },
    DeleteChapter {
        document_id: i64,
        chapter_code: String,
    },
}

#[derive(Subcommand)]
enum IoCmd {
    InspectCrbx {
        path: PathBuf,
    },
    ImportCrbx {
        project_id: i64,
        path: PathBuf,
    },
    ExportCrbx {
        document_id: i64,
        out: PathBuf,
    },
    /// Export a Swiss publication-grade PDF via Typst (<0.3s)
    ExportPdf {
        document_id: i64,
        out: PathBuf,
        /// Print dotted fill-in lines where prices/amounts are zero (blank tender mode)
        #[arg(long)]
        blank: bool,
        /// Include measurement formulas below positions
        #[arg(long)]
        measurements: bool,
    },
    /// Export native Microsoft Word / Apple Pages (.docx)
    ExportDocx {
        document_id: i64,
        out: PathBuf,
        #[arg(long)]
        blank: bool,
    },
    /// Export native Excel (.xlsx) with live =ROUND(F*G,2) and =SUM(...) formulas
    ExportXlsx {
        document_id: i64,
        out: PathBuf,
    },
    /// Compare 2 or more bidder .crbx/.e1s files and detect +-25% pricing anomalies
    CompareCrbx {
        /// Paths formatted as `BidderName=/path/to/file.crbx` (or just `/path/to/file.crbx`)
        #[arg(required = true)]
        files: Vec<String>,
        #[arg(long, default_value = "25")]
        threshold_pct: String,
    },
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    let db_path = match cli.db {
        Some(p) => p,
        None => default_db_path()?,
    };
    let mut db = MetrikaDb::open(&db_path)?;

    match cli.cmd {
        Commands::Status => {
            let st = db.stats(&db_path.display().to_string())?;
            println!("{}", serde_json::to_string_pretty(&st)?);
        }
        Commands::SeedDemo => {
            db.seed_demo("it")?;
            println!("Seeded open demo data into {}", db_path.display());
        }
        Commands::Cpn { sub } => match sub {
            CpnCmd::Chapters { lang, year, installed, query } => {
                let rows = db.list_cpn_chapters(lang.as_deref(), year, installed, query.as_deref())?;
                println!("{}", serde_json::to_string_pretty(&rows)?);
            }
            CpnCmd::Search { query, chapter, lang, limit } => {
                let t0 = std::time::Instant::now();
                let hits = db.search_cpn(&query, chapter.as_deref(), lang.as_deref(), limit)?;
                let out = serde_json::json!({
                    "elapsed_ms": (t0.elapsed().as_secs_f64() * 1000.0 * 100.0).round() / 100.0,
                    "count": hits.len(),
                    "hits": hits
                });
                println!("{}", serde_json::to_string_pretty(&out)?);
            }
            CpnCmd::Tree { chapter, prefix, lang, year, limit } => {
                let rows = db.get_cpn_chapter_positions(&chapter, prefix.as_deref(), &lang, year, limit)?;
                println!("{}", serde_json::to_string_pretty(&rows)?);
            }
        },
        Commands::Bkp { query, lang, limit } => {
            let rows = db.search_bkp(&query, lang.as_deref(), limit)?;
            println!("{}", serde_json::to_string_pretty(&rows)?);
        }
        Commands::Project { sub } => match sub {
            ProjectCmd::List => {
                println!("{}", serde_json::to_string_pretty(&db.list_projects()?)?);
            }
            ProjectCmd::Create { number, name, place } => {
                let p = db.create_project("cli", &number, &name, None, None, None, place.as_deref())?;
                println!("{}", serde_json::to_string_pretty(&p)?);
            }
        },
        Commands::Doc { sub } => match sub {
            DocCmd::List { project_id } => {
                println!("{}", serde_json::to_string_pretty(&db.list_documents(project_id)?)?);
            }
            DocCmd::Show { document_id } => {
                println!("{}", serde_json::to_string_pretty(&db.get_full_document(document_id)?)?);
            }
            DocCmd::Recalc { document_id } => {
                println!("{}", serde_json::to_string_pretty(&db.recalculate_document(document_id)?)?);
            }
            DocCmd::Rename { document_id, title, number } => {
                let d = db.rename_document("cli", document_id, title.as_deref(), number.as_deref())?;
                println!("{}", serde_json::to_string_pretty(&d)?);
            }
            DocCmd::Delete { document_id } => {
                let res = db.delete_document("cli", document_id)?;
                println!("{}", serde_json::to_string_pretty(&res)?);
            }
            DocCmd::DeleteChapter { document_id, chapter_code } => {
                let res = db.delete_document_chapter("cli", document_id, &chapter_code)?;
                println!("{}", serde_json::to_string_pretty(&res)?);
            }
        },
        Commands::Io { sub } => match sub {
            IoCmd::InspectCrbx { path } => {
                let parsed = read_crbx_or_sia451(&path)?;
                println!("{}", serde_json::to_string_pretty(&parsed)?);
            }
            IoCmd::ImportCrbx { project_id, path } => {
                let parsed = read_crbx_or_sia451(&path)?;
                let num = if parsed.document_number.is_empty() { "IMP-001" } else { &parsed.document_number };
                let title = if parsed.title.is_empty() { "Import CRBX" } else { &parsed.title };
                let (disc, cash, vat_opt) = parsed.extract_conditions_summary();
                let vat = vat_opt.unwrap_or(dec!(8.1));
                let chapters: Vec<ImportedChapterInput> = parsed
                    .chapters
                    .iter()
                    .map(|ch| ImportedChapterInput {
                        code: ch.code.clone(),
                        edition_year: expand_sia_edition_year(&ch.edition_short, 2026),
                        name: ch.name.clone(),
                    })
                    .collect();
                let positions: Vec<ImportedPositionInput> = parsed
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
                let res = db.import_structured_document(
                    "cli", project_id, num, "OF", title, &parsed.language, vat, disc, cash, &chapters, &positions,
                )?;
                let totals = db.recalculate_document(res.document.id)?;
                println!("{}", serde_json::to_string_pretty(&serde_json::json!({
                    "document_id": res.document.id,
                    "positions_imported": res.positions_imported,
                    "ancestors_hydrated": res.ancestors_hydrated,
                    "descriptions_hydrated": res.descriptions_hydrated,
                    "total_positions": res.total_positions,
                    "totals": totals
                }))?);
            }
            IoCmd::ExportCrbx { document_id, out } => {
                let full = db.get_full_document(document_id)?;
                let proj = db.get_project(full.document.project_id)?;
                let input = ExportDocInput {
                    project: &proj,
                    document: &full.document,
                    chapters: &full.chapters,
                    positions: &full.positions,
                    measurements: &full.measurements,
                    conditions: &full.conditions,
                    blank_tender_mode: false,
                    include_measurements: true,
                };
                let sia = export_input_to_sia451(&input, "Metrika CLI 0.1");
                write_crbx(&sia, &out)?;
                println!("Exported CRBX to {}", out.display());
            }
            IoCmd::ExportPdf { document_id, out, blank, measurements } => {
                let t0 = std::time::Instant::now();
                let full = db.get_full_document(document_id)?;
                let proj = db.get_project(full.document.project_id)?;
                let input = ExportDocInput {
                    project: &proj,
                    document: &full.document,
                    chapters: &full.chapters,
                    positions: &full.positions,
                    measurements: &full.measurements,
                    conditions: &full.conditions,
                    blank_tender_mode: blank,
                    include_measurements: measurements,
                };
                export_pdf(&input, &out)?;
                println!("{}", serde_json::to_string_pretty(&serde_json::json!({
                    "ok": true,
                    "format": "pdf",
                    "output_path": out.display().to_string(),
                    "positions": full.positions.len(),
                    "elapsed_ms": (t0.elapsed().as_secs_f64() * 1000.0).round()
                }))?);
            }
            IoCmd::ExportDocx { document_id, out, blank } => {
                let t0 = std::time::Instant::now();
                let full = db.get_full_document(document_id)?;
                let proj = db.get_project(full.document.project_id)?;
                let input = ExportDocInput {
                    project: &proj,
                    document: &full.document,
                    chapters: &full.chapters,
                    positions: &full.positions,
                    measurements: &full.measurements,
                    conditions: &full.conditions,
                    blank_tender_mode: blank,
                    include_measurements: true,
                };
                export_docx(&input, &out)?;
                println!("{}", serde_json::to_string_pretty(&serde_json::json!({
                    "ok": true,
                    "format": "docx",
                    "output_path": out.display().to_string(),
                    "positions": full.positions.len(),
                    "elapsed_ms": (t0.elapsed().as_secs_f64() * 1000.0).round()
                }))?);
            }
            IoCmd::ExportXlsx { document_id, out } => {
                let t0 = std::time::Instant::now();
                let full = db.get_full_document(document_id)?;
                let proj = db.get_project(full.document.project_id)?;
                let input = ExportDocInput {
                    project: &proj,
                    document: &full.document,
                    chapters: &full.chapters,
                    positions: &full.positions,
                    measurements: &full.measurements,
                    conditions: &full.conditions,
                    blank_tender_mode: false,
                    include_measurements: true,
                };
                export_xlsx(&input, &out)?;
                println!("{}", serde_json::to_string_pretty(&serde_json::json!({
                    "ok": true,
                    "format": "xlsx",
                    "output_path": out.display().to_string(),
                    "positions": full.positions.len(),
                    "elapsed_ms": (t0.elapsed().as_secs_f64() * 1000.0).round()
                }))?);
            }
            IoCmd::CompareCrbx { files, threshold_pct } => {
                let mut offers = Vec::new();
                for spec in files {
                    let (name, path_str) = if let Some((n, p)) = spec.split_once('=') {
                        (n.to_string(), p.to_string())
                    } else {
                        let p = PathBuf::from(&spec);
                        let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or("Bidder").to_string();
                        (stem, spec)
                    };
                    let doc = read_crbx_or_sia451(&PathBuf::from(path_str))?;
                    offers.push(BidderOffer { bidder_name: name, doc });
                }
                let thr = Decimal::from_str(&threshold_pct).unwrap_or(dec!(25));
                let rep = compare_offers(&offers, thr);
                println!("{}", serde_json::to_string_pretty(&rep)?);
            }
        },
        Commands::Calc { expr } => {
            let val = eval_formula(&expr)?;
            let r5 = round_5_rappen(val);
            let tiered = RoundingTable::swiss_unit_price_default().round(val);
            println!("{}", serde_json::to_string_pretty(&serde_json::json!({
                "expression": expr,
                "result": val.to_string(),
                "round_5_rappen": r5.to_string(),
                "round_swiss_unit_tier": tiered.to_string()
            }))?);
        }
        Commands::Catalog { sub } => match sub {
            CatalogCmd::Packs => {
                println!("{}", serde_json::to_string_pretty(&db.list_open_catalog_packs()?)?);
            }
            CatalogCmd::Install { path, verify_official } => {
                let rep = db.install_metrikacat_file("cli", &path, verify_official)?;
                println!("{}", serde_json::to_string_pretty(&rep)?);
            }
            CatalogCmd::Search { query, pack, limit } => {
                let hits = db.search_open_catalog(Some(&query), pack.as_deref(), None, limit)?;
                println!("{}", serde_json::to_string_pretty(&hits)?);
            }
            CatalogCmd::Delete { slug } => {
                let deleted = db.delete_open_catalog_pack("cli", &slug)?;
                println!("{}", serde_json::to_string_pretty(&serde_json::json!({ "ok": true, "deleted": deleted, "slug": slug }))?);
            }
        },
    }
    let _ = Decimal::from_str("0");
    Ok(())
}
