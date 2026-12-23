use anyhow::{anyhow, Context, Result};
use std::fs::File;
use std::io::{Read, Write};
use std::path::Path;
use zip::write::SimpleFileOptions;
use zip::{ZipArchive, ZipWriter};

use crate::sia451::{parse_sia451, serialize_sia451, Sia451Document};

fn is_sia451_entry_name(name_lower: &str) -> bool {
    if name_lower.starts_with("__macosx/") || name_lower.ends_with('/') {
        return false;
    }
    if name_lower.ends_with(".d451")
        || name_lower.ends_with(".x451")
        || name_lower.ends_with(".crb")
        || name_lower.ends_with(".sia")
        || name_lower.ends_with(".txt")
    {
        return true;
    }
    // Match `.01s`..`.99s` and `.e1s`..`.e9s` / `.a1s`..`.z9s` SIA 451 revision extensions
    if let Some(dot) = name_lower.rfind('.') {
        let ext = &name_lower[(dot + 1)..];
        let b = ext.as_bytes();
        if b.len() == 3 && b[2] == b's' && (b[0].is_ascii_alphanumeric()) && b[1].is_ascii_digit() {
            return true;
        }
    }
    false
}

/// Read either an IfA18 `.crbx` ZIP container or a raw SIA 451 `.01s`/`.e1s`/`.d451` file.
pub fn read_crbx_or_sia451(path: &Path) -> Result<Sia451Document> {
    let bytes = std::fs::read(path).with_context(|| format!("Failed reading {}", path.display()))?;
    // Check ZIP magic PK\x03\x04
    if bytes.len() >= 4 && &bytes[0..4] == b"PK\x03\x04" {
        let cursor = std::io::Cursor::new(bytes);
        let mut archive = ZipArchive::new(cursor)?;
        for i in 0..archive.len() {
            let mut file = archive.by_index(i)?;
            let name = file.name().to_lowercase();
            if is_sia451_entry_name(&name) {
                let mut raw = Vec::new();
                file.read_to_end(&mut raw)?;
                let text = decode_sia_bytes(&raw);
                return parse_sia451(&text);
            }
        }
        return Err(anyhow!("No SIA 451 (.e1s/.01s) entry found inside {}", path.display()));
    }
    let text = decode_sia_bytes(&bytes);
    parse_sia451(&text)
}

fn decode_sia_bytes(raw: &[u8]) -> String {
    if let Ok(s) = std::str::from_utf8(raw) {
        return s.to_string();
    }
    let (cow, _, _) = encoding_rs::WINDOWS_1252.decode(raw);
    cow.into_owned()
}

/// Write an IfA18 `.crbx` ZIP container containing the serialized `.e1s` SIA 451 payload.
pub fn write_crbx(doc: &Sia451Document, out_path: &Path) -> Result<()> {
    let payload = serialize_sia451(doc);
    let inner_name = format!(
        "{}.e1s",
        doc.project_name
            .chars()
            .filter(|c| c.is_alphanumeric() || *c == '_' || *c == '-' || *c == ' ')
            .collect::<String>()
            .trim()
    );
    let entry_name = if inner_name == ".e1s" {
        "tender.e1s".to_string()
    } else {
        inner_name
    };
    let file = File::create(out_path)?;
    let mut zip = ZipWriter::new(file);
    let options = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    zip.start_file(entry_name, options)?;
    zip.write_all(payload.as_bytes())?;
    zip.finish()?;
    Ok(())
}
