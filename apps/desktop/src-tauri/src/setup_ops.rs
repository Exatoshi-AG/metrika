use chrono::Local;
use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
use flate2::Compression;
use metrika_db::{default_db_path, DbStats, MetrikaDb};
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DbPackExportResult {
    pub output_path: String,
    pub mode: String,
    pub raw_bytes: u64,
    pub compressed_bytes: u64,
    pub elapsed_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DbPackImportResult {
    pub stats: DbStats,
    pub backup_path: Option<String>,
    pub elapsed_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpClientInfo {
    pub id: String,
    pub name: String,
    pub config_path: String,
    pub detected: bool,
    pub configured: bool,
    pub current_command: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpSetupStatus {
    pub mcp_binary_path: String,
    pub mcp_binary_exists: bool,
    pub db_path: String,
    pub clients: Vec<McpClientInfo>,
}

fn user_home_dir() -> PathBuf {
    std::env::var("HOME")
        .or_else(|_| std::env::var("USERPROFILE"))
        .map(PathBuf::from)
        .unwrap_or_else(|_| std::env::temp_dir())
}

fn escape_applescript(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}

/// Native OS File Open Picker (runs safely off Cocoa main thread via osascript on macOS).
#[tauri::command]
pub fn pick_local_file(
    prompt: Option<String>,
    extensions: Option<Vec<String>>,
) -> Result<Option<String>, String> {
    let title = prompt.unwrap_or_else(|| "Seleziona file".into());
    let exts = extensions.unwrap_or_default();

    #[cfg(target_os = "macos")]
    {
        // Only apply macOS `of type` filter for universally known UTIs like `pdf` so custom
        // Swiss extensions (.crbx, .e1s, .01s, .x83, .metrikadb, .db) are NEVER grayed out.
        let std_only = !exts.is_empty()
            && exts.iter().all(|e| matches!(e.to_lowercase().as_str(), "pdf" | "xml" | "json" | "xlsx" | "docx" | "txt"));
        let script = if std_only {
            let list = exts
                .iter()
                .map(|e| format!("\"{}\"", escape_applescript(e)))
                .collect::<Vec<_>>()
                .join(", ");
            format!(
                "POSIX path of (choose file with prompt \"{}\" of type {{{}}})",
                escape_applescript(&title),
                list
            )
        } else {
            format!(
                "POSIX path of (choose file with prompt \"{}\")",
                escape_applescript(&title)
            )
        };

        let out = Command::new("osascript")
            .arg("-e")
            .arg(&script)
            .output()
            .map_err(|e| format!("Impossibile aprire il selettore file macOS: {e}"))?;

        if !out.status.success() {
            let err = String::from_utf8_lossy(&out.stderr);
            if err.contains("-128") || err.to_lowercase().contains("cancel") {
                return Ok(None);
            }
            return Err(format!("Selettore file interrotto: {}", err.trim()));
        }
        let chosen = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if chosen.is_empty() {
            Ok(None)
        } else {
            Ok(Some(chosen))
        }
    }

    #[cfg(target_os = "windows")]
    {
        let filter = if exts.is_empty() {
            "Tutti i file (*.*)|*.*".to_string()
        } else {
            let pat = exts.iter().map(|e| format!("*.{e}")).collect::<Vec<_>>().join(";");
            format!("File supportati ({pat})|{pat}|Tutti i file (*.*)|*.*")
        };
        let ps = format!(
            "Add-Type -AssemblyName System.Windows.Forms; $d = New-Object System.Windows.Forms.OpenFileDialog; $d.Title = '{}'; $d.Filter = '{}'; if ($d.ShowDialog() -eq 'OK') {{ Write-Output $d.FileName }}",
            title.replace('\'', "''"),
            filter.replace('\'', "''")
        );
        run_powershell_dialog(&ps)
    }

    #[cfg(all(not(target_os = "macos"), not(target_os = "windows")))]
    {
        let out = Command::new("zenity")
            .args(["--file-selection", "--title", &title])
            .output()
            .map_err(|e| format!("Installa zenity per il selettore file Linux: {e}"))?;
        if !out.status.success() {
            return Ok(None);
        }
        let chosen = String::from_utf8_lossy(&out.stdout).trim().to_string();
        Ok(if chosen.is_empty() { None } else { Some(chosen) })
    }
}

/// Run a Windows file dialog without a console window; the path comes back as UTF-8 (umlauts included).
#[cfg(target_os = "windows")]
fn run_powershell_dialog(script: &str) -> Result<Option<String>, String> {
    use std::os::windows::process::CommandExt;
    let full = format!("[Console]::OutputEncoding = [System.Text.Encoding]::UTF8; {script}");
    let out = Command::new("powershell")
        .args(["-NoProfile", "-STA", "-Command", &full])
        .creation_flags(0x0800_0000) // CREATE_NO_WINDOW
        .output()
        .map_err(|e| e.to_string())?;
    let chosen = String::from_utf8_lossy(&out.stdout)
        .trim_start_matches('\u{feff}')
        .trim()
        .to_string();
    Ok(if chosen.is_empty() { None } else { Some(chosen) })
}

/// Native OS File Save Picker for `.metrikadb` packages.
#[tauri::command]
pub fn pick_save_file(
    prompt: Option<String>,
    default_name: Option<String>,
) -> Result<Option<String>, String> {
    let title = prompt.unwrap_or_else(|| "Salva pacchetto Metrika".into());
    let def = default_name.unwrap_or_else(|| "Metrika_Backup.metrikadb".into());

    #[cfg(target_os = "macos")]
    {
        let script = format!(
            "POSIX path of (choose file name with prompt \"{}\" default name \"{}\")",
            escape_applescript(&title),
            escape_applescript(&def)
        );
        let out = Command::new("osascript")
            .arg("-e")
            .arg(&script)
            .output()
            .map_err(|e| format!("Impossibile aprire dialog salvataggio: {e}"))?;
        if !out.status.success() {
            let err = String::from_utf8_lossy(&out.stderr);
            if err.contains("-128") || err.to_lowercase().contains("cancel") {
                return Ok(None);
            }
            return Err(format!("Salvataggio annullato: {}", err.trim()));
        }
        let chosen = String::from_utf8_lossy(&out.stdout).trim().to_string();
        Ok(if chosen.is_empty() { None } else { Some(chosen) })
    }

    #[cfg(target_os = "windows")]
    {
        let ps = format!(
            "Add-Type -AssemblyName System.Windows.Forms; $d = New-Object System.Windows.Forms.SaveFileDialog; $d.Title = '{}'; $d.FileName = '{}'; if ($d.ShowDialog() -eq 'OK') {{ Write-Output $d.FileName }}",
            title.replace('\'', "''"),
            def.replace('\'', "''")
        );
        run_powershell_dialog(&ps)
    }

    #[cfg(all(not(target_os = "macos"), not(target_os = "windows")))]
    {
        let _ = (title, def);
        Ok(None)
    }
}

/// Safely open an external HTTPS URL in the system browser (strictly `https://` allowlisted).
#[tauri::command]
pub fn open_external_url(url: String) -> Result<(), String> {
    let u = url.trim();
    if !u.starts_with("https://") {
        return Err("Solo collegamenti HTTPS ufficiali sono consentiti".into());
    }
    #[cfg(target_os = "macos")]
    {
        Command::new("open").arg(u).spawn().map_err(|e| e.to_string())?;
    }
    #[cfg(target_os = "windows")]
    {
        // rundll32 receives the address as one argument: no shell, no console window.
        Command::new("rundll32")
            .args(["url.dll,FileProtocolHandler", u])
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    #[cfg(all(not(target_os = "macos"), not(target_os = "windows")))]
    {
        Command::new("xdg-open").arg(u).spawn().map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Export a WAL-safe, gzip-compressed `.metrikadb` snapshot (`full` or `catalog_only`).
#[tauri::command]
pub fn export_metrika_db_pack(
    mode: String,
    output_path: Option<String>,
) -> Result<DbPackExportResult, String> {
    let t0 = std::time::Instant::now();
    let db_path = default_db_path().map_err(|e| e.to_string())?;
    if !db_path.exists() {
        return Err("Database locale non ancora inizializzato".into());
    }

    let clean_mode = if mode.trim().eq_ignore_ascii_case("catalog_only") {
        "catalog_only"
    } else {
        "full"
    };

    let ts = Local::now().format("%Y%m%d_%H%M%S").to_string();
    let dest = match output_path.filter(|s| !s.trim().is_empty()) {
        Some(p) => {
            let pb = PathBuf::from(p.trim());
            if pb.extension().is_none() {
                pb.with_extension("metrikadb")
            } else {
                pb
            }
        }
        None => {
            let export_dir = user_home_dir().join("Documents").join("Metrika_Exports");
            fs::create_dir_all(&export_dir).map_err(|e| e.to_string())?;
            let suffix = if clean_mode == "catalog_only" {
                "Catalogo_CPN"
            } else {
                "Backup_Completo"
            };
            export_dir.join(format!("Metrika_{suffix}_{ts}.metrikadb"))
        }
    };

    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }

    let tmp_snap = std::env::temp_dir().join(format!("metrika_snap_{}_{}.db", std::process::id(), ts));
    let _ = fs::remove_file(&tmp_snap);

    // 1. Online WAL-safe SQLite snapshot via VACUUM INTO
    {
        let conn = Connection::open(&db_path).map_err(|e| format!("Apertura DB fallita: {e}"))?;
        conn.execute("VACUUM INTO ?1", [&tmp_snap.to_string_lossy().as_ref()])
            .map_err(|e| format!("Snapshot SQLite fallito: {e}"))?;
    }

    // 2. If `catalog_only`, strip all private projects/documents/addresses/profile and compact
    if clean_mode == "catalog_only" {
        let snap_conn = Connection::open(&tmp_snap).map_err(|e| e.to_string())?;
        let private_tables = [
            "pdf_takeoff_measurements",
            "pdf_takeoff_plans",
            "regie_lines",
            "regie_reports",
            "cost_control_budgets",
            "price_analyses",
            "measurement_lines",
            "formulas",
            "conditions",
            "document_positions",
            "document_chapters",
            "documents",
            "projects",
            "addresses",
            "company_profile",
            "command_log",
        ];
        snap_conn
            .execute_batch("PRAGMA foreign_keys = OFF;")
            .map_err(|e| e.to_string())?;
        for tbl in &private_tables {
            let _ = snap_conn.execute(&format!("DELETE FROM {tbl}"), []);
        }
        snap_conn
            .execute_batch("PRAGMA foreign_keys = ON; VACUUM;")
            .map_err(|e| e.to_string())?;
    }

    let raw_bytes = fs::metadata(&tmp_snap).map(|m| m.len()).unwrap_or(0);

    // 3. Compress snapshot into `.metrikadb` (gzip level 6 — fast & ~5x smaller)
    let compress_res = (|| -> Result<u64, String> {
        let mut src = File::open(&tmp_snap).map_err(|e| e.to_string())?;
        let out_file = File::create(&dest).map_err(|e| e.to_string())?;
        let mut enc = GzEncoder::new(out_file, Compression::default());
        io::copy(&mut src, &mut enc).map_err(|e| e.to_string())?;
        enc.finish().map_err(|e| e.to_string())?;
        Ok(fs::metadata(&dest).map(|m| m.len()).unwrap_or(0))
    })();

    let _ = fs::remove_file(&tmp_snap);
    let compressed_bytes = compress_res?;

    #[cfg(target_os = "macos")]
    {
        let _ = Command::new("open").arg("-R").arg(&dest).spawn();
    }
    #[cfg(target_os = "windows")]
    {
        let _ = Command::new("explorer")
            .arg(format!("/select,{}", dest.display()))
            .spawn();
    }
    #[cfg(all(not(target_os = "macos"), not(target_os = "windows")))]
    {
        if let Some(parent) = dest.parent() {
            let _ = Command::new("xdg-open").arg(parent).spawn();
        }
    }

    Ok(DbPackExportResult {
        output_path: dest.display().to_string(),
        mode: clean_mode.to_string(),
        raw_bytes,
        compressed_bytes,
        elapsed_ms: t0.elapsed().as_millis() as u64,
    })
}

/// Safely import/restore a `.metrikadb` (gzipped SQLite) or raw `.db` file with schema validation
/// and automatic pre-import backup of any existing live database.
#[tauri::command]
pub fn import_metrika_db_pack(file_path: String) -> Result<DbPackImportResult, String> {
    let t0 = std::time::Instant::now();
    let src_path = PathBuf::from(file_path.trim());
    if !src_path.exists() {
        return Err(format!("File non trovato: {}", src_path.display()));
    }

    let live_db = default_db_path().map_err(|e| e.to_string())?;
    let data_dir = live_db
        .parent()
        .ok_or_else(|| "Percorso cartella database non valido".to_string())?
        .to_path_buf();
    fs::create_dir_all(&data_dir).map_err(|e| e.to_string())?;

    let ts = Local::now().format("%Y%m%d_%H%M%S").to_string();
    let staging = data_dir.join(format!(".import_staging_{ts}.db"));
    let _ = fs::remove_file(&staging);

    // 1. Inspect magic bytes (gzip vs raw SQLite)
    let mut header = [0u8; 16];
    {
        let mut f = File::open(&src_path).map_err(|e| format!("Lettura file fallita: {e}"))?;
        let n = f.read(&mut header).map_err(|e| e.to_string())?;
        if n < 16 {
            return Err("File troppo piccolo o corrotto".into());
        }
    }

    let is_gzip = header[0] == 0x1f && header[1] == 0x8b;
    let is_sqlite = &header == b"SQLite format 3\0";

    if !is_gzip && !is_sqlite {
        return Err(
            "Formato non riconosciuto: scegli un pacchetto .metrikadb oppure un database Metrika (.db)."
                .into(),
        );
    }

    let extract_res = (|| -> Result<(), String> {
        if is_gzip {
            let f = File::open(&src_path).map_err(|e| e.to_string())?;
            let mut dec = GzDecoder::new(f);
            let mut out = File::create(&staging).map_err(|e| e.to_string())?;
            io::copy(&mut dec, &mut out).map_err(|e| format!("Decompressione .metrikadb fallita: {e}"))?;
        } else {
            fs::copy(&src_path, &staging).map_err(|e| format!("Copia DB fallita: {e}"))?;
        }

        // Verify staging header is valid SQLite after decompression
        let mut sh = [0u8; 16];
        {
            let mut sf = File::open(&staging).map_err(|e| e.to_string())?;
            sf.read_exact(&mut sh)
                .map_err(|_| "Il pacchetto compresso non contiene un database SQLite valido".to_string())?;
        }
        if &sh != b"SQLite format 3\0" {
            return Err("Il file compresso non contiene un database SQLite valido".into());
        }

        // Integrity & Metrika schema verification
        {
            let conn = Connection::open(&staging).map_err(|e| format!("Database non leggibile: {e}"))?;
            let check: String = conn
                .query_row("PRAGMA quick_check", [], |r| r.get(0))
                .map_err(|e| format!("Controllo integrità SQLite fallito: {e}"))?;
            if check != "ok" {
                return Err(format!("Database corrotto (quick_check: {check})"));
            }
            let has_tables: i64 = conn
                .query_row(
                    "SELECT count(*) FROM sqlite_master WHERE type='table' AND name IN ('cpn_chapters','projects')",
                    [],
                    |r| r.get(0),
                )
                .unwrap_or(0);
            if has_tables < 2 {
                return Err(
                    "Questo file SQLite non è un database Metrika (tabelle cpn_chapters / projects assenti)."
                        .into(),
                );
            }
        }

        // Ensure latest schema migrations apply cleanly before swapping
        let migrated = MetrikaDb::open(&staging).map_err(|e| format!("Migrazione schema fallita: {e}"))?;
        drop(migrated);
        Ok(())
    })();

    if let Err(e) = extract_res {
        let _ = fs::remove_file(&staging);
        return Err(e);
    }

    // 2. Non-destructive automatic backup of existing live database
    let mut backup_path: Option<String> = None;
    if live_db.exists() && fs::metadata(&live_db).map(|m| m.len()).unwrap_or(0) > 0 {
        let backup_dir = data_dir.join("backups");
        fs::create_dir_all(&backup_dir).map_err(|e| e.to_string())?;
        let bkp = backup_dir.join(format!("metrika_pre_import_{ts}.db"));
        if let Ok(conn) = Connection::open(&live_db) {
            if conn
                .execute("VACUUM INTO ?1", [&bkp.to_string_lossy().as_ref()])
                .is_err()
            {
                let _ = fs::copy(&live_db, &bkp);
            }
        } else {
            let _ = fs::copy(&live_db, &bkp);
        }
        if bkp.exists() {
            backup_path = Some(bkp.display().to_string());
        }
    }

    // 3. Remove stale WAL/SHM sidecars and atomically swap staging into live DB
    let _ = fs::remove_file(format!("{}-wal", live_db.display()));
    let _ = fs::remove_file(format!("{}-shm", live_db.display()));
    let _ = fs::remove_file(format!("{}-wal", staging.display()));
    let _ = fs::remove_file(format!("{}-shm", staging.display()));

    if let Err(e) = fs::rename(&staging, &live_db) {
        let _ = fs::remove_file(&staging);
        return Err(format!("Sostituzione atomica DB fallita: {e}"));
    }

    let db = MetrikaDb::open(&live_db).map_err(|e| e.to_string())?;
    let stats = db
        .stats(&live_db.display().to_string())
        .map_err(|e| e.to_string())?;

    Ok(DbPackImportResult {
        stats,
        backup_path,
        elapsed_ms: t0.elapsed().as_millis() as u64,
    })
}

fn resolve_mcp_binary() -> PathBuf {
    // 1. Embedded sibling inside Metrika.app/Contents/MacOS/metrika-mcp
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let name = if cfg!(target_os = "windows") {
                "metrika-mcp.exe"
            } else {
                "metrika-mcp"
            };
            let sibling = dir.join(name);
            if sibling.exists() {
                return sibling;
            }
        }
    }
    // 2. Installed /Applications/Metrika.app bundle on macOS
    #[cfg(target_os = "macos")]
    {
        let app_mcp = PathBuf::from("/Applications/Metrika.app/Contents/MacOS/metrika-mcp");
        if app_mcp.exists() {
            return app_mcp;
        }
    }
    // 3. Fallback local workspace release path
    user_home_dir().join("projects/metrika/target/release/metrika-mcp")
}

enum ClientFormat {
    JsonMcpServers,
    CodexToml,
}

struct KnownMcpClient {
    id: &'static str,
    name: &'static str,
    config_path: PathBuf,
    detect_paths: Vec<PathBuf>,
    format: ClientFormat,
}

fn known_mcp_clients() -> Vec<KnownMcpClient> {
    let home = user_home_dir();
    let mut list = vec![
        KnownMcpClient {
            id: "antigravity",
            name: "Google Antigravity (IDE & CLI)",
            config_path: home.join(".gemini/config/mcp_config.json"),
            detect_paths: vec![home.join(".gemini")],
            format: ClientFormat::JsonMcpServers,
        },
        KnownMcpClient {
            id: "chatgpt",
            name: "ChatGPT Desktop & OpenAI Codex",
            config_path: home.join(".codex/config.toml"),
            detect_paths: vec![
                home.join(".codex"),
                PathBuf::from("/Applications/ChatGPT.app"),
            ],
            format: ClientFormat::CodexToml,
        },
        KnownMcpClient {
            id: "claude_code",
            name: "Claude Code CLI",
            config_path: home.join(".claude.json"),
            detect_paths: vec![home.join(".claude.json"), home.join(".claude")],
            format: ClientFormat::JsonMcpServers,
        },
        KnownMcpClient {
            id: "cursor",
            name: "Cursor",
            config_path: home.join(".cursor/mcp.json"),
            detect_paths: vec![home.join(".cursor")],
            format: ClientFormat::JsonMcpServers,
        },
    ];

    #[cfg(target_os = "macos")]
    {
        list.insert(
            2,
            KnownMcpClient {
                id: "claude",
                name: "Claude Desktop",
                config_path: home.join("Library/Application Support/Claude/claude_desktop_config.json"),
                detect_paths: vec![
                    home.join("Library/Application Support/Claude"),
                    PathBuf::from("/Applications/Claude.app"),
                ],
                format: ClientFormat::JsonMcpServers,
            },
        );
    }

    #[cfg(target_os = "windows")]
    {
        if let Ok(appdata) = std::env::var("APPDATA") {
            let claude_dir = PathBuf::from(appdata).join("Claude");
            list.insert(
                2,
                KnownMcpClient {
                    id: "claude",
                    name: "Claude Desktop",
                    config_path: claude_dir.join("claude_desktop_config.json"),
                    detect_paths: vec![claude_dir],
                    format: ClientFormat::JsonMcpServers,
                },
            );
        }
    }

    list
}

fn inspect_json_client_config(path: &Path) -> Option<String> {
    let content = fs::read_to_string(path).ok()?;
    let val: serde_json::Value = serde_json::from_str(&content).ok()?;
    val.get("mcpServers")?
        .get("metrika")?
        .get("command")?
        .as_str()
        .map(|s| s.to_string())
}

fn inspect_codex_toml_config(path: &Path) -> Option<String> {
    let content = fs::read_to_string(path).ok()?;
    let mut in_metrika = false;
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            in_metrika = trimmed == "[mcp_servers.metrika]";
            continue;
        }
        if in_metrika && trimmed.starts_with("command") {
            if let Some((_, rhs)) = trimmed.split_once('=') {
                let cmd = rhs.trim().trim_matches('"').trim_matches('\'').to_string();
                if !cmd.is_empty() {
                    return Some(cmd);
                }
            }
        }
    }
    None
}

fn upsert_codex_toml_metrika(existing: &str, mcp_cmd: &str) -> String {
    let escaped = mcp_cmd.replace('\\', "\\\\").replace('"', "\\\"");
    let section = format!("[mcp_servers.metrika]\ncommand = \"{escaped}\"\nargs = []\n");

    let mut out_lines: Vec<String> = Vec::new();
    let mut skipping = false;
    let mut replaced = false;

    for line in existing.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            if skipping {
                skipping = false;
            }
            if trimmed == "[mcp_servers.metrika]" {
                out_lines.push(section.trim_end().to_string());
                skipping = true;
                replaced = true;
                continue;
            }
        }
        if !skipping {
            out_lines.push(line.to_string());
        }
    }

    let mut result = out_lines.join("\n");
    if !replaced {
        if !result.is_empty() && !result.ends_with('\n') {
            result.push('\n');
        }
        if !result.is_empty() {
            result.push('\n');
        }
        result.push_str(&section);
    } else if !result.ends_with('\n') {
        result.push('\n');
    }
    result
}

fn write_atomic_preserving_mode(path: &Path, content: &str) -> Result<(), String> {
    let existing_perms = fs::metadata(path).ok().map(|m| m.permissions());
    let tmp = path.with_extension("metrika_tmp");
    fs::write(&tmp, content).map_err(|e| e.to_string())?;
    if let Some(perms) = existing_perms {
        let _ = fs::set_permissions(&tmp, perms);
    }
    fs::rename(&tmp, path).map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub fn get_mcp_install_status() -> Result<McpSetupStatus, String> {
    let mcp_bin = resolve_mcp_binary();
    let db_path = default_db_path()
        .map(|p| p.display().to_string())
        .unwrap_or_default();

    let clients = known_mcp_clients()
        .into_iter()
        .map(|c| {
            let current_cmd = match c.format {
                ClientFormat::JsonMcpServers => inspect_json_client_config(&c.config_path),
                ClientFormat::CodexToml => inspect_codex_toml_config(&c.config_path),
            };
            let detected = c.config_path.exists() || c.detect_paths.iter().any(|p| p.exists());
            McpClientInfo {
                id: c.id.to_string(),
                name: c.name.to_string(),
                config_path: c.config_path.display().to_string(),
                detected,
                configured: current_cmd.is_some(),
                current_command: current_cmd,
            }
        })
        .collect();

    Ok(McpSetupStatus {
        mcp_binary_exists: mcp_bin.exists(),
        mcp_binary_path: mcp_bin.display().to_string(),
        db_path,
        clients,
    })
}

/// 1-click non-destructive registration of `metrika` MCP server in selected AI clients
/// (Antigravity, ChatGPT Desktop & OpenAI Codex TOML, Claude Desktop, Claude Code, Cursor).
#[tauri::command]
pub fn install_mcp_clients(targets: Vec<String>) -> Result<McpSetupStatus, String> {
    let mcp_bin = resolve_mcp_binary();
    if !mcp_bin.exists() {
        return Err(format!(
            "Binario metrika-mcp non trovato in {}",
            mcp_bin.display()
        ));
    }
    let mcp_cmd_str = mcp_bin.display().to_string();

    for c in known_mcp_clients() {
        if !targets.is_empty() && !targets.iter().any(|t| t == c.id) {
            continue;
        }
        if let Some(parent) = c.config_path.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }

        match c.format {
            ClientFormat::JsonMcpServers => {
                let mut root: serde_json::Value = if c.config_path.exists() {
                    let raw = fs::read_to_string(&c.config_path).unwrap_or_else(|_| "{}".into());
                    serde_json::from_str(&raw).unwrap_or_else(|_| serde_json::json!({}))
                } else {
                    serde_json::json!({})
                };

                if !root.is_object() {
                    root = serde_json::json!({});
                }
                let obj = root.as_object_mut().unwrap();
                let servers = obj
                    .entry("mcpServers")
                    .or_insert_with(|| serde_json::json!({}));
                if !servers.is_object() {
                    *servers = serde_json::json!({});
                }
                servers.as_object_mut().unwrap().insert(
                    "metrika".to_string(),
                    serde_json::json!({
                        "command": mcp_cmd_str,
                        "args": []
                    }),
                );

                let pretty = serde_json::to_string_pretty(&root).map_err(|e| e.to_string())?;
                write_atomic_preserving_mode(&c.config_path, &format!("{pretty}\n"))?;
            }
            ClientFormat::CodexToml => {
                let existing = if c.config_path.exists() {
                    fs::read_to_string(&c.config_path).unwrap_or_default()
                } else {
                    String::new()
                };
                let updated = upsert_codex_toml_metrika(&existing, &mcp_cmd_str);
                write_atomic_preserving_mode(&c.config_path, &updated)?;
            }
        }
    }

    get_mcp_install_status()
}
