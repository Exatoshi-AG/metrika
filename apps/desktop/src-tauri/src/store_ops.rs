use metrika_db::{
    default_db_path, MetrikaDb, OpenCatalogInsertResult, OpenCatalogInstallReport, OpenCatalogItem,
    OpenCatalogLicense, OpenCatalogPack, OpenCatalogTradeGroup,
};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::io::Read;
use std::path::PathBuf;
use std::str::FromStr;
use std::time::Duration;

fn store_base_url() -> String {
    std::env::var("METRIKA_STORE_URL")
        .ok()
        .map(|s| s.trim().trim_end_matches('/').to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "https://metrika.homes".to_string())
}

fn http_agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(10))
        .timeout_read(Duration::from_secs(30))
        .timeout_write(Duration::from_secs(15))
        .user_agent("Metrika-Desktop/0.4 (Exatoshi AG)")
        .build()
}

fn open_db() -> Result<MetrikaDb, String> {
    let p = default_db_path().map_err(|e| e.to_string())?;
    MetrikaDb::open(&p).map_err(|e| e.to_string())
}

fn open_browser_url(url: &str) -> Result<(), String> {
    if !(url.starts_with("https://") || url.starts_with("http://127.0.0.1") || url.starts_with("http://localhost")) {
        return Err(format!("URL checkout non consentito: {url}"));
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg(url)
            .spawn()
            .map_err(|e| format!("Impossibile aprire browser: {e}"))?;
    }
    #[cfg(target_os = "windows")]
    {
        std::process::Command::new("rundll32")
            .args(["url.dll,FileProtocolHandler", url])
            .spawn()
            .map_err(|e| format!("Impossibile aprire browser: {e}"))?;
    }
    #[cfg(all(not(target_os = "macos"), not(target_os = "windows")))]
    {
        std::process::Command::new("xdg-open")
            .arg(url)
            .spawn()
            .map_err(|e| format!("Impossibile aprire browser: {e}"))?;
    }
    Ok(())
}

fn resolve_store_url(base: &str, url_or_path: &str) -> String {
    if url_or_path.starts_with("https://") || url_or_path.starts_with("http://") {
        url_or_path.to_string()
    } else if url_or_path.starts_with('/') {
        format!("{base}{url_or_path}")
    } else {
        format!("{base}/{url_or_path}")
    }
}

fn download_and_install_pack(
    download_url: &str,
    expected_sha256: Option<&str>,
    license_key: Option<&str>,
) -> Result<OpenCatalogInstallReport, String> {
    let base = store_base_url();
    let full_url = resolve_store_url(&base, download_url);
    let agent = http_agent();
    let mut req = agent.get(&full_url);
    if let Some(lk) = license_key.filter(|s| !s.trim().is_empty()) {
        req = req.set("X-Metrika-License", lk.trim());
    }
    let resp = req
        .call()
        .map_err(|e| format!("Download pacchetto fallito ({full_url}): {e}"))?;

    let mut bytes = Vec::new();
    resp.into_reader()
        .take(100 * 1024 * 1024) // 100 MB safety cap
        .read_to_end(&mut bytes)
        .map_err(|e| format!("Errore lettura pacchetto: {e}"))?;

    if let Some(exp) = expected_sha256.filter(|s| !s.trim().is_empty()) {
        let mut hasher = Sha256::new();
        hasher.update(&bytes);
        let actual = hex::encode(hasher.finalize());
        if !actual.eq_ignore_ascii_case(exp.trim()) {
            return Err(format!(
                "SHA-256 pacchetto non corrispondente (atteso {}, ricevuto {})",
                exp, actual
            ));
        }
    }

    let mut db = open_db()?;
    // Store downloads MUST pass official Exatoshi AG Ed25519 signature verification
    db.install_metrikacat_bytes("store", &bytes, true)
        .map_err(|e| e.to_string())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StorePackListing {
    pub slug: String,
    pub name: String,
    #[serde(default)]
    pub tagline: String,
    #[serde(default)]
    pub description: String,
    pub version: String,
    pub tier: String,
    pub billing_interval: String,
    pub price_chf_cents: i64,
    #[serde(default = "default_true")]
    pub vat_included: bool,
    #[serde(default = "default_chf")]
    pub currency: String,
    #[serde(default)]
    pub languages: Vec<String>,
    #[serde(default)]
    pub item_count: i64,
    #[serde(default)]
    pub region: String,
    #[serde(default)]
    pub publisher: String,
    #[serde(default)]
    pub license_name: String,
    #[serde(default)]
    pub sha256: String,
    #[serde(default)]
    pub badge: String,
    #[serde(default)]
    pub download_url: Option<String>,
    // Enriched locally from SQLite:
    #[serde(default)]
    pub installed_version: Option<String>,
    #[serde(default)]
    pub installed_items: i64,
    #[serde(default)]
    pub update_available: bool,
    #[serde(default)]
    pub licensed: bool,
    #[serde(default)]
    pub license_key: Option<String>,
    #[serde(default)]
    pub license_valid_until: Option<String>,
}

fn default_true() -> bool {
    true
}
fn default_chf() -> String {
    "CHF".into()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StoreCatalogResponse {
    pub ok: bool,
    pub mode: String,
    pub store_url: String,
    #[serde(default)]
    pub vat_rate_pct: f64,
    #[serde(default = "default_chf")]
    pub currency: String,
    pub packs: Vec<StorePackListing>,
    #[serde(default)]
    pub offline_fallback: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StoreCheckoutResponse {
    pub ok: bool,
    pub mode: String,
    #[serde(default)]
    pub free: bool,
    #[serde(default)]
    pub installed: bool,
    #[serde(default)]
    pub order_token: Option<String>,
    #[serde(default)]
    pub checkout_url: Option<String>,
    #[serde(default)]
    pub install_report: Option<OpenCatalogInstallReport>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StoreOrderPollResponse {
    pub ok: bool,
    pub status: String, // "pending" | "paid" | "installed" | "failed" | "canceled"
    #[serde(default)]
    pub mode: String,
    #[serde(default)]
    pub pack_slug: Option<String>,
    #[serde(default)]
    pub license_key: Option<String>,
    #[serde(default)]
    pub valid_until: Option<String>,
    #[serde(default)]
    pub install_report: Option<OpenCatalogInstallReport>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StoreRestoreResponse {
    pub ok: bool,
    pub step: String, // "restored" | "code_sent" | "not_found"
    #[serde(default)]
    pub message: String,
    #[serde(default)]
    pub installed_packs: Vec<OpenCatalogInstallReport>,
    #[serde(default)]
    pub licenses_restored: usize,
    #[serde(default)]
    pub sandbox_code_hint: Option<String>,
}

fn normalize_store_lang(lang: Option<String>) -> &'static str {
    match lang.as_deref().map(|s| s.trim().to_ascii_lowercase()).as_deref() {
        Some("de") => "de",
        Some("fr") => "fr",
        Some("en") => "en",
        _ => "it",
    }
}

#[tauri::command]
pub fn store_fetch_catalog(lang: Option<String>) -> Result<StoreCatalogResponse, String> {
    let base = store_base_url();
    let db = open_db()?;
    let installed_packs = db.list_open_catalog_packs().unwrap_or_default();
    let local_licenses = db.list_open_catalog_licenses().unwrap_or_default();

    let clean_lang = normalize_store_lang(lang);
    let url = format!("{base}/api/store/catalog?lang={clean_lang}");
    let resp = http_agent().get(&url).call();

    match resp {
        Ok(r) => {
            let v: serde_json::Value = r
                .into_json()
                .map_err(|e| format!("Risposta JSON store non valida: {e}"))?;
            let mode = v
                .get("mode")
                .and_then(|x| x.as_str())
                .unwrap_or("sandbox")
                .to_string();
            let vat_rate_pct = v.get("vat_rate_pct").and_then(|x| x.as_f64()).unwrap_or(8.1);
            let currency = v
                .get("currency")
                .and_then(|x| x.as_str())
                .unwrap_or("CHF")
                .to_string();
            let raw_packs = v
                .get("packs")
                .cloned()
                .unwrap_or_else(|| serde_json::json!([]));
            let mut packs: Vec<StorePackListing> = serde_json::from_value(raw_packs)
                .map_err(|e| format!("Errore parsing catalogo store: {e}"))?;

            for p in &mut packs {
                if let Some(inst) = installed_packs.iter().find(|ip| ip.slug == p.slug) {
                    p.installed_version = Some(inst.version.clone());
                    p.installed_items = inst.item_count;
                    p.update_available = inst.version != p.version || (!p.sha256.is_empty() && inst.sha256 != p.sha256);
                }
                if p.price_chf_cents == 0 {
                    p.licensed = true;
                } else if let Some(lic) = local_licenses.iter().find(|l| {
                    l.status == "active"
                        && (l.pack_slug == p.slug
                            || (l.pack_slug == "mtk-ch-unlimited-2026"
                                && p.slug.starts_with("mtk-ch-")))
                }) {
                    p.licensed = true;
                    p.license_key = Some(lic.license_key.clone());
                    p.license_valid_until = lic.valid_until.clone();
                }
            }

            Ok(StoreCatalogResponse {
                ok: true,
                mode,
                store_url: base,
                vat_rate_pct,
                currency,
                packs,
                offline_fallback: false,
            })
        }
        Err(_) => {
            // Graceful 100% offline fallback: show locally installed packs
            let packs = installed_packs
                .into_iter()
                .map(|ip| {
                    let lic = local_licenses.iter().find(|l| l.pack_slug == ip.slug && l.status == "active");
                    StorePackListing {
                        slug: ip.slug.clone(),
                        name: ip.name,
                        tagline: ip.attribution_text,
                        description: format!("Installato localmente ({} voci indicizzate FTS5)", ip.item_count),
                        version: ip.version.clone(),
                        tier: if ip.is_paid { "pro".into() } else { "free".into() },
                        billing_interval: if ip.is_paid { "year".into() } else { "free".into() },
                        price_chf_cents: 0,
                        vat_included: true,
                        currency: ip.currency,
                        languages: ip.languages,
                        item_count: ip.item_count,
                        region: ip.region,
                        publisher: ip.publisher,
                        license_name: ip.license,
                        sha256: ip.sha256,
                        badge: "Offline".into(),
                        download_url: None,
                        installed_version: Some(ip.version),
                        installed_items: ip.item_count,
                        update_available: false,
                        licensed: true,
                        license_key: lic.map(|l| l.license_key.clone()),
                        license_valid_until: lic.and_then(|l| l.valid_until.clone()),
                    }
                })
                .collect();
            Ok(StoreCatalogResponse {
                ok: true,
                mode: "offline".into(),
                store_url: base,
                vat_rate_pct: 8.1,
                currency: "CHF".into(),
                packs,
                offline_fallback: true,
            })
        }
    }
}

#[tauri::command]
pub fn store_start_checkout(
    pack_slug: String,
    email: Option<String>,
    company_name: Option<String>,
    lang: Option<String>,
    billing_country: Option<String>,
    billing_business: Option<bool>,
    payment_mode: Option<String>,
) -> Result<StoreCheckoutResponse, String> {
    let base = store_base_url();
    let db = open_db()?;
    let prof = db.get_company_profile().ok();
    let effective_email = email
        .filter(|s| !s.trim().is_empty())
        .or_else(|| prof.as_ref().map(|p| p.email.clone()).filter(|s| !s.trim().is_empty()))
        .unwrap_or_default();
    let effective_company = company_name
        .filter(|s| !s.trim().is_empty())
        .or_else(|| prof.as_ref().map(|p| p.name.clone()).filter(|s| !s.trim().is_empty()))
        .unwrap_or_default();
    let clean_country = billing_country
        .map(|s| s.trim().to_ascii_uppercase())
        .filter(|s| s.len() == 2 && s.chars().all(|c| c.is_ascii_alphabetic()));
    let clean_mode = match payment_mode.as_deref().map(|s| s.trim()) {
        Some("one_time") => "one_time",
        _ => "subscription",
    };

    let url = format!("{base}/api/store/checkout");
    let mut payload = serde_json::json!({
        "pack_slug": pack_slug.trim(),
        "email": effective_email,
        "company_name": effective_company,
        "lang": normalize_store_lang(lang),
        "payment_mode": clean_mode,
    });
    if let Some(obj) = payload.as_object_mut() {
        if let Some(cc) = clean_country {
            obj.insert("billing_country".into(), serde_json::Value::String(cc));
        }
        if let Some(biz) = billing_business {
            obj.insert("billing_business".into(), serde_json::Value::Bool(biz));
        }
    }
    let resp = http_agent()
        .post(&url)
        .send_json(payload)
        .map_err(|e| format!("Connessione allo Store Metrika fallita: {e}"))?;

    let v: serde_json::Value = resp
        .into_json()
        .map_err(|e| format!("Risposta checkout non valida: {e}"))?;
    if !v.get("ok").and_then(|x| x.as_bool()).unwrap_or(false) {
        let err = v
            .get("error")
            .and_then(|x| x.as_str())
            .unwrap_or("checkout_failed");
        return Err(format!("Checkout non riuscito: {err}"));
    }

    let mode = v
        .get("mode")
        .and_then(|x| x.as_str())
        .unwrap_or("sandbox")
        .to_string();
    let is_free = v.get("free").and_then(|x| x.as_bool()).unwrap_or(false);

    if is_free {
        let dl_url = v
            .get("download_url")
            .and_then(|x| x.as_str())
            .ok_or_else(|| "URL download mancante per pacchetto gratuito".to_string())?;
        let sha = v.get("sha256").and_then(|x| x.as_str());
        let report = download_and_install_pack(dl_url, sha, None)?;
        return Ok(StoreCheckoutResponse {
            ok: true,
            mode,
            free: true,
            installed: true,
            order_token: None,
            checkout_url: None,
            install_report: Some(report),
        });
    }

    let checkout_url = v
        .get("checkout_url")
        .and_then(|x| x.as_str())
        .map(|u| resolve_store_url(&base, u))
        .ok_or_else(|| "checkout_url mancante dal server".to_string())?;
    let order_token = v
        .get("order_token")
        .and_then(|x| x.as_str())
        .map(|s| s.to_string());

    // Zero-friction: open Stripe Checkout directly in the user's native browser (Card / Apple Pay)
    open_browser_url(&checkout_url)?;

    Ok(StoreCheckoutResponse {
        ok: true,
        mode,
        free: false,
        installed: false,
        order_token,
        checkout_url: Some(checkout_url),
        install_report: None,
    })
}

#[tauri::command]
pub fn store_poll_and_install(order_token: String) -> Result<StoreOrderPollResponse, String> {
    let base = store_base_url();
    let url = format!("{base}/api/store/orders/{}/status", order_token.trim());
    let resp = http_agent()
        .get(&url)
        .call()
        .map_err(|e| format!("Errore verifica ordine: {e}"))?;
    let v: serde_json::Value = resp
        .into_json()
        .map_err(|e| format!("Risposta stato ordine non valida: {e}"))?;

    let status = v
        .get("status")
        .and_then(|x| x.as_str())
        .unwrap_or("pending")
        .to_string();
    let mode = v
        .get("mode")
        .and_then(|x| x.as_str())
        .unwrap_or("sandbox")
        .to_string();
    let pack_slug = v
        .get("pack_slug")
        .and_then(|x| x.as_str())
        .map(|s| s.to_string());

    if status != "paid" {
        return Ok(StoreOrderPollResponse {
            ok: true,
            status,
            mode,
            pack_slug,
            license_key: None,
            valid_until: None,
            install_report: None,
        });
    }

    // Paid! Auto-save signed license + auto-download + auto-verify Ed25519 + auto-install FTS5!
    let license_key = v
        .get("license_key")
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .to_string();
    let email = v
        .get("email")
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .to_string();
    let valid_until = v
        .get("valid_until")
        .and_then(|x| x.as_str())
        .map(|s| s.to_string());
    let sig = v
        .get("signature_ed25519")
        .and_then(|x| x.as_str())
        .unwrap_or("");
    let dl_url = v
        .get("download_url")
        .and_then(|x| x.as_str())
        .ok_or_else(|| "download_url mancante per ordine pagato".to_string())?;
    let sha = v.get("sha256").and_then(|x| x.as_str());

    if let (Some(slug), false) = (pack_slug.as_deref(), license_key.is_empty()) {
        let db = open_db()?;
        db.upsert_open_catalog_license(
            &license_key,
            slug,
            &email,
            "annual",
            "active",
            valid_until.as_deref(),
            sig,
        )
        .map_err(|e| e.to_string())?;
    }

    let report = download_and_install_pack(dl_url, sha, Some(&license_key))?;

    Ok(StoreOrderPollResponse {
        ok: true,
        status: "installed".into(),
        mode,
        pack_slug,
        license_key: if license_key.is_empty() { None } else { Some(license_key) },
        valid_until,
        install_report: Some(report),
    })
}

#[tauri::command]
pub fn store_install_pack(
    pack_slug: String,
    download_url: Option<String>,
    expected_sha256: Option<String>,
    license_key: Option<String>,
) -> Result<OpenCatalogInstallReport, String> {
    let dl = download_url.unwrap_or_else(|| format!("/api/store/packs/{}/download", pack_slug.trim()));
    // If license_key wasn't passed, try local license table automatically
    let effective_key = if license_key.as_deref().map(|s| !s.trim().is_empty()).unwrap_or(false) {
        license_key
    } else {
        open_db()
            .ok()
            .and_then(|db| db.list_open_catalog_licenses().ok())
            .and_then(|list| {
                list.into_iter()
                    .find(|l| {
                        l.status == "active"
                            && (l.pack_slug == pack_slug
                                || (l.pack_slug == "mtk-ch-unlimited-2026"
                                    && pack_slug.starts_with("mtk-ch-")))
                    })
                    .map(|l| l.license_key)
            })
    };
    download_and_install_pack(&dl, expected_sha256.as_deref(), effective_key.as_deref())
}

#[tauri::command]
pub fn store_restore_purchases(
    email: Option<String>,
    license_key: Option<String>,
    code: Option<String>,
    lang: Option<String>,
) -> Result<StoreRestoreResponse, String> {
    let base = store_base_url();
    let url = format!("{base}/api/store/restore");
    let clean_lang = normalize_store_lang(lang);
    let resp = http_agent()
        .post(&url)
        .send_json(serde_json::json!({
            "email": email.unwrap_or_default(),
            "license_key": license_key.unwrap_or_default(),
            "code": code.unwrap_or_default(),
            "lang": clean_lang,
        }))
        .map_err(|e| format!("Errore ripristino acquisti: {e}"))?;
    let v: serde_json::Value = resp
        .into_json()
        .map_err(|e| format!("Risposta restore non valida: {e}"))?;

    if !v.get("ok").and_then(|x| x.as_bool()).unwrap_or(false) {
        return Err(v
            .get("error")
            .and_then(|x| x.as_str())
            .unwrap_or("Ripristino non riuscito")
            .to_string());
    }

    let step = v
        .get("step")
        .and_then(|x| x.as_str())
        .unwrap_or("not_found")
        .to_string();
    let message = v
        .get("message")
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .to_string();
    let sandbox_code_hint = v
        .get("sandbox_code_hint")
        .and_then(|x| x.as_str())
        .map(|s| s.to_string());

    let mut installed_packs = Vec::new();
    let mut licenses_restored = 0usize;

    if step == "restored" {
        if let Some(arr) = v.get("licenses").and_then(|x| x.as_array()) {
            let db = open_db()?;
            for entry in arr {
                let lk = entry.get("license_key").and_then(|x| x.as_str()).unwrap_or("");
                let slug = entry.get("pack_slug").and_then(|x| x.as_str()).unwrap_or("");
                let em = entry.get("email").and_then(|x| x.as_str()).unwrap_or("");
                let valid = entry.get("valid_until").and_then(|x| x.as_str());
                let sig = entry.get("signature_ed25519").and_then(|x| x.as_str()).unwrap_or("");
                if !lk.is_empty() && !slug.is_empty() {
                    db.upsert_open_catalog_license(lk, slug, em, "annual", "active", valid, sig)
                        .map_err(|e| e.to_string())?;
                    licenses_restored += 1;
                }
                if let Some(dl_url) = entry.get("download_url").and_then(|x| x.as_str()) {
                    let sha = entry.get("sha256").and_then(|x| x.as_str());
                    if let Ok(rep) = download_and_install_pack(dl_url, sha, Some(lk)) {
                        installed_packs.push(rep);
                    }
                }
            }
        }
    }

    Ok(StoreRestoreResponse {
        ok: true,
        step,
        message,
        installed_packs,
        licenses_restored,
        sandbox_code_hint,
    })
}

#[tauri::command]
pub fn store_open_billing_portal(license_key: String, lang: Option<String>) -> Result<String, String> {
    let base = store_base_url();
    let url = format!("{base}/api/store/billing-portal");
    let clean_lang = normalize_store_lang(lang);
    let resp = http_agent()
        .post(&url)
        .send_json(serde_json::json!({
            "license_key": license_key.trim(),
            "lang": clean_lang,
        }))
        .map_err(|e| format!("Portale fatturazione non disponibile: {e}"))?;
    let v: serde_json::Value = resp
        .into_json()
        .map_err(|e| format!("Risposta portale non valida: {e}"))?;
    if !v.get("ok").and_then(|x| x.as_bool()).unwrap_or(false) {
        return Err(v
            .get("message")
            .or_else(|| v.get("error"))
            .and_then(|x| x.as_str())
            .unwrap_or("Portale disponibile dopo attivazione Stripe LIVE")
            .to_string());
    }
    let portal_url = v
        .get("portal_url")
        .and_then(|x| x.as_str())
        .ok_or_else(|| "portal_url mancante".to_string())?
        .to_string();
    open_browser_url(&portal_url)?;
    Ok(portal_url)
}

// ==================== LOCAL OPENCATALOG QUERIES & INSERT ====================

#[tauri::command]
pub fn open_catalog_list_packs() -> Result<Vec<OpenCatalogPack>, String> {
    let db = open_db()?;
    db.list_open_catalog_packs().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn open_catalog_list_trade_groups(
    pack_slug: Option<String>,
) -> Result<Vec<OpenCatalogTradeGroup>, String> {
    let db = open_db()?;
    db.list_open_catalog_trade_groups(pack_slug.as_deref())
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn open_catalog_search(
    query: Option<String>,
    pack_slug: Option<String>,
    trade_group: Option<String>,
    limit: Option<i64>,
) -> Result<Vec<OpenCatalogItem>, String> {
    let db = open_db()?;
    db.search_open_catalog(
        query.as_deref(),
        pack_slug.as_deref(),
        trade_group.as_deref(),
        limit.unwrap_or(80),
    )
    .map_err(|e| e.to_string())
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub fn open_catalog_add_to_document(
    document_id: i64,
    item_id: i64,
    lang: Option<String>,
    price_tier: Option<String>,
    region_code: Option<String>,
    quantity: Option<String>,
    custom_unit_price: Option<String>,
) -> Result<OpenCatalogInsertResult, String> {
    let db = open_db()?;
    let qty = quantity
        .as_deref()
        .and_then(|s| Decimal::from_str(s.trim().replace('\'', "").replace(',', ".").as_str()).ok())
        .unwrap_or(Decimal::ZERO);
    let custom_price = custom_unit_price.and_then(|s| {
        let t = s.trim();
        if t.is_empty() {
            None
        } else {
            Decimal::from_str(t.replace('\'', "").replace(',', ".").as_str()).ok()
        }
    });
    db.add_open_catalog_item_to_document(
        "user",
        document_id,
        item_id,
        lang.as_deref().unwrap_or("it"),
        price_tier.as_deref().unwrap_or("median"),
        region_code.as_deref(),
        qty,
        custom_price,
    )
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn open_catalog_delete_pack(pack_slug: String) -> Result<bool, String> {
    let mut db = open_db()?;
    db.delete_open_catalog_pack("user", &pack_slug)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn open_catalog_import_local_file(file_path: String) -> Result<OpenCatalogInstallReport, String> {
    let mut db = open_db()?;
    // Local files allow community/custom .metrikacat packs while recording signature_verified accurately
    db.install_metrikacat_file("user", &PathBuf::from(file_path.trim()), false)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn open_catalog_list_licenses() -> Result<Vec<OpenCatalogLicense>, String> {
    let db = open_db()?;
    db.list_open_catalog_licenses().map_err(|e| e.to_string())
}
