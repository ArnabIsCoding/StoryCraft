//! Portable, versioned StoryCraft archives. Entries are read in memory, never extracted.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use craft_zip::{Archive, Compression, Limits, Writer};
use scriptcraft_doc::{
    Script,
    story::{Branch, MAX_ASSET_BYTES, MAX_MEDIA_BYTES},
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

const MAX_STORY: usize = 16 << 20;
const MAX_ASSETS: usize = 512;

#[derive(Serialize, Deserialize)]
struct Manifest {
    format: String,
    version: u32,
}

pub fn digest(data: &[u8]) -> String {
    format!("{:x}", Sha256::digest(data))
}

pub fn media_type(name: &str) -> Option<&'static str> {
    match name.rsplit_once('.')?.1.to_ascii_lowercase().as_str() {
        "png" => Some("image/png"),
        "jpg" | "jpeg" => Some("image/jpeg"),
        "wav" => Some("audio/wav"),
        "mp3" => Some("audio/mpeg"),
        "ogg" => Some("audio/ogg"),
        "webm" => Some("audio/webm"),
        "m4a" | "mp4" => Some("audio/mp4"),
        _ => None,
    }
}

pub fn encode(script: &Script) -> Result<Vec<u8>, String> {
    let mut writer = Writer::new();
    let version = if script.story.series.is_some() { 3 } else { 2 };
    let manifest = serde_json::to_vec(&Manifest { format: "storycraft".into(), version }).map_err(|e| e.to_string())?;
    writer.add("manifest.json", &manifest, Compression::Stored).map_err(|e| e.to_string())?;
    let mut doc = script.clone();
    let branches = std::mem::take(&mut doc.story.branches);
    if let Some(bytes) = script
        .story
        .shots
        .iter()
        .filter_map(|shot| shot.image.as_ref())
        .chain(script.story.boards.values().map(|card| &card.asset))
        .filter_map(|id| script.story.assets.get(id))
        .find_map(|asset| thumbnail(&asset.bytes, 320).ok())
    {
        writer.add("thumbnail.png", &bytes, Compression::Stored).map_err(|e| e.to_string())?;
    }
    let mut media_size = 0;
    if doc.story.assets.len() > MAX_ASSETS {
        return Err("Too many project assets".into());
    }
    for (id, asset) in &mut doc.story.assets {
        let data = std::mem::take(&mut asset.bytes);
        media_size += data.len();
        if data.is_empty() || data.len() > MAX_ASSET_BYTES || media_size > MAX_MEDIA_BYTES || digest(&data) != *id {
            return Err("Project media is invalid or exceeds its size limit".into());
        }
        writer.add(&format!("assets/{id}"), &data, Compression::Stored).map_err(|e| e.to_string())?;
    }
    for (path, bytes) in [("story.json", serde_json::to_vec(&doc)), ("history/snapshots.json", serde_json::to_vec(&branches))] {
        let bytes = bytes.map_err(|e| e.to_string())?;
        if bytes.len() > MAX_STORY {
            return Err(format!("{path} exceeds the project size limit"));
        }
        writer.add(path, &bytes, Compression::Deflated).map_err(|e| e.to_string())?;
    }
    let bytes = writer.finish().map_err(|e| e.to_string())?;
    if bytes.len() as u64 > crate::io::MAX_FILE {
        return Err("Project archive is too large".into());
    }
    Ok(bytes)
}

pub fn decode(bytes: &[u8]) -> Result<Script, String> {
    if bytes.len() as u64 > crate::io::MAX_FILE {
        return Err("Project archive is too large".into());
    }
    let mut archive =
        Archive::open(bytes, Limits { max_entries: (MAX_ASSETS + 4) as u64, max_total_bytes: (MAX_MEDIA_BYTES + MAX_STORY * 2 + (1 << 20)) as u64 })
            .map_err(|e| e.to_string())?;
    if archive.has_duplicate_names() {
        return Err("Project archive contains duplicate entries".into());
    }
    let mut read =
        |name: &str, limit: usize| archive.read(name, limit as u64).map_err(|e| e.to_string())?.ok_or_else(|| format!("Project is missing {name}"));
    let manifest: Manifest = serde_json::from_slice(&read("manifest.json", 4096)?).map_err(|e| e.to_string())?;
    if manifest.format != "storycraft" || !matches!(manifest.version, 1..=3) {
        return Err(format!("Unsupported project format or version ({}, {})", manifest.format, manifest.version));
    }
    let mut script: Script = serde_json::from_slice(&read("story.json", MAX_STORY)?).map_err(|e| e.to_string())?;
    let branches: BTreeMap<String, Branch> = serde_json::from_slice(&read("history/snapshots.json", MAX_STORY)?).map_err(|e| e.to_string())?;
    script.story.branches = branches;
    let mut total = 0;
    for (id, asset) in &mut script.story.assets {
        if id.len() != 64 || !id.bytes().all(|b| b.is_ascii_hexdigit()) || media_type(&asset.name).is_none() {
            return Err("Invalid project asset identifier or media type".into());
        }
        let data = read(&format!("assets/{id}"), MAX_ASSET_BYTES)?;
        total += data.len();
        if data.is_empty() || total > MAX_MEDIA_BYTES || digest(&data) != *id {
            return Err("Project asset is damaged or media exceeds the size limit".into());
        }
        asset.bytes = Arc::new(data);
    }
    if (manifest.version == 3) != script.story.series.is_some() {
        return Err("Project metadata does not match its version".into());
    }
    validate_series(&mut script)?;
    validate_story(&script.story, &script.story)?;
    script.normalize().map_err(|e| e.to_string())?;
    script.reconcile_story();
    script.story.migrate_history();
    Ok(script)
}

/// Parked episodes must not recursively hold more projects or their own media pools.
pub fn validate_series(script: &mut Script) -> Result<(), String> {
    let Some(mut book) = script.story.series.take() else { return Ok(()) };
    let series = Arc::make_mut(&mut book);
    if series.title.len() > 160
        || series.seasons.len() > 99
        || series.episodes().count() > 500
        || series.episode(&series.active).is_none()
        || series.links.len() > 4096
    {
        return Err("Invalid series or unknown active episode".into());
    }
    for (i, season) in series.seasons.iter_mut().enumerate() {
        if season.title.len() > 160 {
            return Err("Invalid season title".into());
        }
        for (j, ep) in season.episodes.iter_mut().enumerate() {
            if ep.code != format!("S{:02}E{:02}", i + 1, j + 1)
                || ep.title.len() > 160
                || ep.synopsis.len() > 4096
                || ep.status.len() > 40
                || (ep.code == series.active) != ep.document.is_none()
            {
                return Err("Invalid episode index".into());
            }
            if let Some(doc) = ep.document.as_mut() {
                let doc = Arc::make_mut(doc);
                if doc.story.series.is_some()
                    || !doc.story.assets.is_empty()
                    || !doc.story.characters.is_empty()
                    || !doc.story.locations.is_empty()
                    || !doc.story.storylines.is_empty()
                    || !doc.story.boards.is_empty()
                    || !doc.story.palettes.is_empty()
                {
                    return Err("Nested series or duplicate library".into());
                }
                validate_story(&doc.story, &script.story)?;
                doc.normalize().map_err(|e| e.to_string())?;
                doc.story.migrate_history();
            }
        }
    }
    for l in &series.links {
        if series.episode(&l.from).is_none()
            || series.episode(&l.to).is_none()
            || !scriptcraft_doc::story::valid_id(&l.setup)
            || !scriptcraft_doc::story::valid_id(&l.payoff)
            || l.note.len() > 2048
        {
            return Err("Invalid continuity link".into());
        }
    }
    script.story.series = Some(book);
    Ok(())
}

fn validate_story(story: &scriptcraft_doc::story::Story, pool: &scriptcraft_doc::story::Story) -> Result<(), String> {
    if story.branches.len() > 32 || story.shots.len() > 2000 || story.suggestions.len() > 100 {
        return Err("Project history or storyboard exceeds its size limit".into());
    }
    if !valid_media_refs(story, pool) {
        return Err("Project contains a reference to missing media".into());
    }
    for branch in story.branches.values() {
        let mut ids = BTreeSet::new();
        if branch.revisions.len() > 32
            || branch.revisions.iter().any(|r| {
                !scriptcraft_doc::story::valid_id(&r.id)
                    || r.parent.as_ref().is_some_and(|parent| !ids.contains(parent))
                    || !ids.insert(r.id.clone())
                    || !r.document.story.branches.is_empty()
                    || !r.document.story.assets.is_empty()
                    || r.document.story.series.is_some()
                    || !valid_media_refs(&r.document.story, pool)
                    || r.document.paras.len() > scriptcraft_doc::MAX_PARAS
            })
        {
            return Err("Project contains invalid branch history".into());
        }
    }
    Ok(())
}

fn valid_media_refs(story: &scriptcraft_doc::story::Story, pool: &scriptcraft_doc::story::Story) -> bool {
    story
        .ideas
        .values()
        .flat_map(|idea| &idea.assets)
        .chain(story.scenes.values().flat_map(|plan| &plan.references))
        .chain(story.characters.values().flat_map(|c| &c.references))
        .chain(story.locations.values().flat_map(|l| &l.references))
        .chain(story.boards.values().map(|b| &b.asset))
        .chain(story.shots.iter().flat_map(|shot| shot.image.iter().chain(&shot.audio).chain(&shot.ambience)))
        .chain(story.suggestions.iter().filter_map(|s| match &s.edit {
            Some(scriptcraft_doc::story::SuggestedEdit::Frame { asset, .. }) => Some(asset),
            _ => None,
        }))
        .all(|id| pool.assets.contains_key(id))
}

/// Browser recovery keeps the manifest and media in separate IndexedDB records.
pub fn checkpoint_metadata(script: &Script) -> Result<Vec<u8>, String> {
    let mut metadata = script.clone();
    for asset in metadata.story.assets.values_mut() {
        asset.bytes = Arc::default();
    }
    let data = serde_json::to_vec(&metadata).map_err(|e| e.to_string())?;
    if data.len() > MAX_STORY * 2 {
        return Err("Recovery metadata exceeds its size limit".into());
    }
    Ok(data)
}

pub fn restore_checkpoint(metadata: &[u8], mut media: BTreeMap<String, Vec<u8>>) -> Result<Script, String> {
    if metadata.len() > MAX_STORY * 2 || media.len() > MAX_ASSETS {
        return Err("Recovery checkpoint exceeds its size limit".into());
    }
    let mut script: Script = serde_json::from_slice(metadata).map_err(|e| e.to_string())?;
    let mut total = 0usize;
    for (id, asset) in &mut script.story.assets {
        let data = media.remove(id).ok_or_else(|| "Recovery media is missing".to_owned())?;
        total = total.saturating_add(data.len());
        if total > MAX_MEDIA_BYTES || data.is_empty() || data.len() > MAX_ASSET_BYTES || digest(&data) != *id || media_type(&asset.name).is_none() {
            return Err("Recovery media is invalid or exceeds its size limit".into());
        }
        asset.bytes = Arc::new(data);
    }
    validate_series(&mut script)?;
    validate_story(&script.story, &script.story)?;

    script.normalize().map_err(|e| e.to_string())?;
    script.reconcile_story();
    script.story.migrate_history();
    Ok(script)
}

pub fn thumbnail(data: &[u8], side: u32) -> Result<Vec<u8>, String> {
    let mut reader = image::ImageReader::new(std::io::Cursor::new(data)).with_guessed_format().map_err(|e| e.to_string())?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(8192);
    limits.max_image_height = Some(8192);
    limits.max_alloc = Some(96 << 20);
    reader.limits(limits);
    let image = reader.decode().map_err(|e| e.to_string())?.thumbnail(side, side);
    let mut bytes = std::io::Cursor::new(Vec::new());
    image.write_to(&mut bytes, image::ImageFormat::Png).map_err(|e| e.to_string())?;
    Ok(bytes.into_inner())
}
