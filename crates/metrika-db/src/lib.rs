pub mod eccc;
pub mod open_catalog;
pub mod repo;
pub mod schema;
pub mod v2_ops;

pub use eccc::*;
pub use open_catalog::*;
pub use repo::*;
pub use schema::*;
pub use v2_ops::*;

use anyhow::Result;
use std::path::PathBuf;

/// Returns the default private user database path (`~/.local/share/metrika/metrika.db`),
/// overridable via `METRIKA_DB_PATH`. Never inside a git repository.
pub fn default_db_path() -> Result<PathBuf> {
    if let Ok(p) = std::env::var("METRIKA_DB_PATH") {
        let trimmed = p.trim();
        if !trimmed.is_empty() {
            return Ok(PathBuf::from(trimmed));
        }
    }
    let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("."));
    let dir = home.join(".local").join("share").join("metrika");
    std::fs::create_dir_all(&dir)?;
    Ok(dir.join("metrika.db"))
}
