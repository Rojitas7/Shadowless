use super::disk::{invalid, leaf, Dir};
use serde_json::Value;
use std::collections::BTreeSet;
use std::ffi::OsStr;
use std::io;
use std::path::PathBuf;

pub(super) const PREFIX: &str = "shadowless-audio-";
pub(super) const NAME: &str = "manifest.json";

#[derive(Debug)]
pub(crate) struct EngineManifest {
    pub directory: PathBuf,
    pub base: Option<PathBuf>,
    pub origin_us: Option<i64>,
    /// Missing fields are representable so interrupted and older manifests
    /// can still be inspected without guessing whether they can be published.
    pub stems: Option<Vec<ManifestStem>>,
    /// Publication receipt `[published_dev, published_ino]` (ENGINE_CONTRACT "Cleaned"). Both or neither.
    pub published: Option<[u64; 2]>,
}

#[derive(Debug)]
pub(crate) struct ManifestStem {
    pub index: u32,
    pub file: String,
    pub name: String,
    pub first_audio_frame_us: Option<i64>,
    pub kind: Option<String>,
    pub app: Option<String>,
    pub game: Option<bool>,
    pub stream_index: Option<u32>,
}

pub(super) fn read(dir: &Dir) -> io::Result<EngineManifest> {
    parse(dir, &dir.read_json(NAME)?)
}

pub(super) fn parse(dir: &Dir, value: &Value) -> io::Result<EngineManifest> {
    if !value.is_object() || optional(value, "version", Value::as_u64)?.unwrap_or(1) > 1 {
        return Err(invalid("Unsupported engine spool manifest"));
    }
    let base = optional(value, "base", Value::as_str)?.map(PathBuf::from);
    let published = match (
        optional(value, "published_dev", Value::as_u64)?,
        optional(value, "published_ino", Value::as_u64)?,
    ) {
        (None, None) => None,
        (Some(dev), Some(ino)) if ino != 0 && value["version"] == 1 && base.as_ref().is_some_and(|base| base.is_absolute()) => {
            Some([dev, ino])
        }
        _ => return Err(invalid("Invalid engine publication receipt")),
    };
    let origin_us = optional(value, "origin_us", Value::as_i64)?;
    let stems = optional(value, "stems", Value::as_array)?
        .map(|rows| {
            if rows.len() > 66 {
                return Err(invalid("Too many manifest stems"));
            }
            let mut indices = BTreeSet::new();
            let mut files = BTreeSet::new();
            let mut stems = Vec::new();
            for row in rows {
                if !matches!(row["state"].as_str(), None | Some("ready")) || !row.is_object() {
                    return Err(invalid("Engine stem registration is incomplete"));
                }
                let index = row["index"]
                    .as_u64()
                    .and_then(|n| u32::try_from(n).ok())
                    .ok_or_else(|| invalid("Missing or invalid manifest stem index"))?;
                let file = row["file"]
                    .as_str()
                    .filter(|name| leaf(name) && name.ends_with(".mkv"))
                    .ok_or_else(|| invalid("Invalid manifest stem file"))?;
                let name = row["name"]
                    .as_str()
                    .filter(|name| !name.trim().is_empty() && !name.contains('\0'))
                    .ok_or_else(|| invalid("Missing or invalid manifest stem name"))?;
                if !indices.insert(index) || !files.insert(file) {
                    return Err(invalid("Duplicate manifest stem"));
                }
                stems.push(ManifestStem {
                    index,
                    file: file.into(),
                    name: name.into(),
                    first_audio_frame_us: optional(row, "first_audio_frame_us", Value::as_i64)?,
                    kind: optional(row, "kind", Value::as_str)?.map(str::to_owned),
                    app: optional(row, "app", Value::as_str)?.map(str::to_owned),
                    game: optional(row, "game", Value::as_bool)?,
                    stream_index: optional(row, "stream_index", |value| {
                        u32::try_from(value.as_u64()?).ok()
                    })?,
                });
            }
            stems.sort_by_key(|stem| stem.index);
            Ok(stems)
        })
        .transpose()?;
    Ok(EngineManifest {
        directory: dir.path.clone(),
        base,
        origin_us,
        stems,
        published,
    })
}

pub(super) fn optional<'a, T>(
    value: &'a Value,
    key: &str,
    parse: impl FnOnce(&'a Value) -> Option<T>,
) -> io::Result<Option<T>> {
    match value.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(value) => parse(value)
            .map(Some)
            .ok_or_else(|| invalid("Invalid spool JSON field")),
    }
}

pub(super) fn engine_name(name: &OsStr) -> Option<&str> {
    name.to_str()
        .filter(|name| leaf(name) && name.starts_with(PREFIX) && name.len() > PREFIX.len())
}
