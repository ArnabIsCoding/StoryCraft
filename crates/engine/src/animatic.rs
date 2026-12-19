//! BoardCraft scene interchange and a portable, frame-accurate FilmCraft handoff.

use std::collections::BTreeMap;
use std::sync::Arc;

use craft_timeline::build::{Builder, MediaSpec, empty_sequence, settings_for};
use craft_timeline::fx::Standard;
use craft_timeline::interchange::{Label, Marker, MarkerId, MarkerKind, MediaKind, TrackKind};
use craft_timeline::{FrameRate, Report, Tick};
use scriptcraft_doc::{Element, Script, character_name, story::Shot};
use serde_json::{Value, json};

pub const FPS: i64 = 24;

#[derive(Clone, Debug, serde::Serialize)]
pub struct Clip<'a> {
    pub shot: &'a Shot,
    pub heading: &'a str,
    pub start: u64,
    pub end: u64,
}

#[derive(Clone, Debug, serde::Serialize)]
pub struct Line {
    pub paragraph: usize,
    pub start: u64,
    pub end: u64,
    pub text: String,
}

pub fn timeline(script: &Script) -> Vec<Clip<'_>> {
    let mut start = 0;
    let mut by_scene: BTreeMap<_, Vec<_>> = BTreeMap::new();
    for shot in &script.story.shots {
        by_scene.entry(shot.scene.as_str()).or_default().push(shot);
    }
    let mut clips = Vec::with_capacity(script.story.shots.len());
    for para in script.paras.iter().filter(|p| p.element == Element::SceneHeading && !p.omitted) {
        for shot in by_scene.remove(para.scene_id.as_str()).into_iter().flatten() {
            let end = start + u64::from(shot.frames.clamp(1, 86400));
            clips.push(Clip { shot, heading: &para.text, start, end });
            start = end;
        }
    }
    clips
}

fn paragraph_frames(p: &scriptcraft_doc::Para) -> u64 {
    let text = &p.text;
    if text.trim().is_empty() {
        return 0;
    }
    let words = text.split_whitespace().count() as u64;
    let pauses = text.chars().filter(|c| matches!(c, '.' | '!' | '?' | ',')).count() as u64;
    match p.element {
        Element::Dialogue => words * 10 + pauses * 6 + 8,
        Element::Action | Element::Shot => (words * 5 + pauses * 8).max(24),
        Element::Parenthetical | Element::Transition => 12,
        _ => 0,
    }
}

pub fn scene_frames(paragraphs: &[scriptcraft_doc::Para]) -> u32 {
    paragraphs.iter().map(paragraph_frames).sum::<u64>().clamp(24, 86400) as u32
}

pub fn dialogue_lines(script: &Script, clips: &[Clip<'_>]) -> Vec<Line> {
    let mut lines = Vec::new();
    let spans: BTreeMap<_, _> =
        script.scenes().into_iter().filter_map(|sc| Some((script.paras.get(sc.para)?.scene_id.as_str(), sc.para..sc.end))).collect();
    for scene in clips.chunk_by(|a, b| a.shot.scene == b.shot.scene) {
        let Some((first, last)) = scene.first().zip(scene.last()) else { continue };
        let Some(span) = spans.get(first.shot.scene.as_str()) else { continue };
        let Some(paragraphs) = script.paras.get(span.clone()) else { continue };
        let frames = last.end - first.start;
        let estimate = paragraphs.iter().map(paragraph_frames).sum::<u64>().max(1);
        let mut offset = 0;
        for (i, para) in paragraphs.iter().enumerate() {
            let duration = paragraph_frames(para);
            let start = first.start + offset * frames / estimate;
            offset += duration;
            let end = first.start + offset * frames / estimate;
            if para.element == Element::Dialogue && end > start {
                lines.push(Line { paragraph: span.start + i, start, end, text: para.text.clone() });
            }
        }
    }
    lines
}

pub fn scene_list(script: &Script, layout: &crate::layout::Layout) -> Value {
    let scenes: Vec<_> = script
        .scenes()
        .iter()
        .map(|scene| {
            let paras = script.paras.get(scene.para..scene.end).unwrap_or_default();
            let mut cue = "";
            let mut parenthetical = "";
            let mut beats = Vec::new();
            let mut characters = Vec::new();
            for para in paras {
                match para.element {
                    Element::Character => {
                        cue = &para.text;
                        parenthetical = "";
                        let name = character_name(cue);
                        if !characters.contains(&name) {
                            characters.push(name);
                        }
                    }
                    Element::Parenthetical => parenthetical = &para.text,
                    Element::Dialogue => beats.push(
                        json!({"kind": "dialogue", "text": para.text, "character": character_name(cue), "cue": cue, "parenthetical": parenthetical}),
                    ),
                    Element::Action | Element::Shot | Element::Transition if !para.text.is_empty() => {
                        let kind = match para.element {
                            Element::Shot => "shot",
                            Element::Transition => "transition",
                            _ => "action",
                        };
                        beats.push(json!({"kind": kind, "text": para.text}));
                    }
                    _ => {}
                }
            }
            json!({"index": scene.index + 1, "number": scene.number.clone().unwrap_or_else(|| (scene.index + 1).to_string()),
            "id": paras.first().map(|p| &p.scene_id), "heading": scene.heading, "synopsis": scene.summary,
            "page_start": layout.page_number_of(scene.para), "page_end": layout.page_number_of(scene.end.saturating_sub(1)),
            "characters": characters, "beats": beats})
        })
        .collect();
    json!({"format": "scriptcraft-scenes", "version": 1, "generator": "StoryCraft", "title": script.title.title,
        "page_count": layout.script_pages(), "scenes": scenes})
}

pub struct Export {
    pub timeline: String,
    pub media: BTreeMap<String, Arc<Vec<u8>>>,
}

pub fn shot_list(script: &Script) -> String {
    fn csv(value: &str) -> String {
        format!("\"{}\"", value.replace('"', "\"\""))
    }
    let mut out = String::from("scene_id,scene,shot_id,shot,start_frame,frames,fps\r\n");
    for clip in timeline(script) {
        use std::fmt::Write;
        let shot = clip.shot;
        let _ = write!(
            out,
            "{},{},{},{},{},{},{FPS}\r\n",
            csv(&shot.scene),
            csv(clip.heading),
            csv(&shot.id),
            csv(&shot.label),
            clip.start,
            clip.end - clip.start
        );
    }
    out
}

fn extension(name: &str) -> Option<&'static str> {
    Some(match crate::project::media_type(name)? {
        "image/png" => "png",
        "image/jpeg" => "jpg",
        "audio/wav" => "wav",
        "audio/mpeg" => "mp3",
        "audio/ogg" => "ogg",
        "audio/webm" => "webm",
        "audio/mp4" => "m4a",
        _ => return None,
    })
}

fn placeholder() -> Result<Vec<u8>, String> {
    let mut bytes = std::io::Cursor::new(Vec::new());
    let image = image::RgbImage::from_pixel(640, 360, image::Rgb([30, 29, 42]));
    image.write_to(&mut bytes, image::ImageFormat::Png).map_err(|e| e.to_string())?;
    Ok(bytes.into_inner())
}

pub fn build(script: &Script) -> Result<Export, String> {
    let title = if script.title.title.is_empty() { "StoryCraft animatic" } else { &script.title.title };
    let rate = FrameRate::new(FPS, 1);
    let settings = settings_for(rate, 1280, 720, false);
    let mut builder = Builder::new(title, &Standard);
    let key = builder.reserve_sequence(title, settings.clone(), None);
    let mut sequence = empty_sequence(settings);
    let mut files = BTreeMap::new();
    let clips = timeline(script);
    for scene in clips.chunk_by(|a, b| a.shot.scene == b.shot.scene) {
        let Some(first) = scene.first() else { continue };
        let scene_id = &first.shot.scene;
        sequence.markers.push(Marker {
            id: MarkerId(builder.alloc()),
            start: rate.tick_of(first.start as i64),
            duration: Tick::ZERO,
            name: first.heading.into(),
            comment: scene_id.clone(),
            kind: MarkerKind::default(),
            color: Label::Forest,
            url: String::new(),
            author: String::new(),
            ext: None,
        });
        for entry in scene {
            let shot = entry.shot;
            let start = entry.start as i64;
            let duration = rate.tick_of((entry.end - entry.start) as i64);
            let file = if let Some(id) = &shot.image
                && let Some(asset) = script.story.assets.get(id)
                && let Some(ext @ ("png" | "jpg")) = extension(&asset.name)
            {
                let digest = crate::project::digest(&asset.bytes);
                let name = format!("media/{digest}.{ext}");
                files.insert(name.clone(), asset.bytes.clone());
                name
            } else {
                let name = "media/placeholder.png".to_string();
                if !files.contains_key(&name) {
                    files.insert(name.clone(), Arc::new(placeholder()?));
                }
                name
            };
            let media =
                MediaSpec { duration: Some(duration), video: Some((1280, 720, rate)), audio: None, start_tc: None, kind: Some(MediaKind::Still) };
            let item = builder.file_media(&file, &shot.label, &file, &media, None);
            let mut clip = builder.clip(item, TrackKind::Video, &shot.label, rate.tick_of(start), duration, Tick::ZERO);
            clip.ext = Some(json!({"shot_id": shot.id, "scene_id": scene_id, "heading": entry.heading, "captions": shot.captions}).to_string());
            builder.place(&mut sequence, TrackKind::Video, 0, clip);
            for (track, id) in [&shot.audio, &shot.ambience].into_iter().enumerate() {
                let Some(asset) = id.as_ref().and_then(|id| script.story.assets.get(id)) else { continue };
                let Some(ext @ ("wav" | "mp3" | "ogg" | "m4a" | "webm")) = extension(&asset.name) else { continue };
                let digest = crate::project::digest(&asset.bytes);
                let file = format!("media/{digest}.{ext}");
                files.insert(file.clone(), asset.bytes.clone());
                let spec =
                    MediaSpec { duration: Some(duration), video: None, audio: Some((48000, 2)), start_tc: None, kind: Some(MediaKind::AudioOnly) };
                let item = builder.file_media(&file, &asset.name, &file, &spec, None);
                let clip = builder.clip(item, TrackKind::Audio, &asset.name, rate.tick_of(start), duration, Tick::ZERO);
                builder.place(&mut sequence, TrackKind::Audio, track, clip);
            }
        }
    }
    if clips.is_empty() {
        return Err("Add a storyboard shot before exporting the animatic".into());
    }
    builder.put_sequence(key, sequence);
    builder.top.push(key);
    let model = builder.finish().project;
    let options = craft_timeline::ExportOptions {
        relative_to: None,
        name: Some(title),
        catalog: &Standard,
        namespace: "storycraft",
        xmeml_version: 5,
        fcpxml_version: craft_timeline::FcpxmlVersion::default(),
    };
    let timeline = craft_timeline::otio::export(&model, key, &options, &mut Report::default()).map_err(|e| e.to_string())?;
    Ok(Export { timeline, media: files })
}

pub fn preview_frame(script: &Script, frame: u64) -> Result<Vec<u8>, String> {
    let clips = timeline(script);
    let clip = clips.iter().find(|clip| clip.start <= frame && frame < clip.end).ok_or("Frame is outside the animatic")?;
    if let Some(asset) = clip.shot.image.as_ref().and_then(|id| script.story.assets.get(id)) {
        crate::project::thumbnail(&asset.bytes, 720)
    } else {
        placeholder()
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub fn render_video(script: &Script, output: &std::path::Path) -> Result<(), String> {
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};
    if output.extension().and_then(|e| e.to_str()).is_none_or(|e| !e.eq_ignore_ascii_case("mp4")) {
        return Err("Choose an .mp4 output path".into());
    }
    let stage = tempfile::tempdir().map_err(|e| e.to_string())?;
    let dir = stage.path();
    let animatic = build(script)?;
    let timeline = dir.join("Animatic.otio");
    let rendered = dir.join("Preview.mp4");
    std::fs::create_dir(dir.join("media")).map_err(|e| e.to_string())?;
    for (key, data) in animatic.media {
        std::fs::write(dir.join(key), data.as_slice()).map_err(|e| e.to_string())?;
    }
    std::fs::write(&timeline, animatic.timeline).map_err(|e| e.to_string())?;
    let operations = [
        json!({"id": "file.import", "params": {"paths": [timeline]}}),
        json!({"id": "file.exportMedia", "params": {"path": rendered, "format": "h264", "scale": 0.5, "wait": true}}),
    ];
    let steps = dir.join("render.jsonl");
    std::fs::write(&steps, operations.iter().map(Value::to_string).collect::<Vec<_>>().join("\n")).map_err(|e| e.to_string())?;
    let executable = std::env::var_os("STORYCRAFT_FILMCRAFT_CLI")
        .map(std::path::PathBuf::from)
        .or_else(|| {
            std::env::var_os("ProgramFiles").map(|dir| std::path::PathBuf::from(dir).join("FilmCraft/filmcraft-cli.exe")).filter(|p| p.is_file())
        })
        .unwrap_or_else(|| "filmcraft-cli".into());
    let mut command = Command::new(executable);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;
        command.creation_flags(0x0800_0000);
    }
    let mut child = command
        .arg("--data-dir")
        .arg(dir)
        .arg("run")
        .arg(steps)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("Install FilmCraft CLI or set STORYCRAFT_FILMCRAFT_CLI ({e})"))?;
    let end = Instant::now() + Duration::from_secs(45);
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => break,
            Ok(None) if Instant::now() < end => std::thread::sleep(Duration::from_millis(100)),
            result => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("FilmCraft did not complete the preview ({result:?}). For longer cuts use Export FilmCraft Timeline."));
            }
        }
    }
    use std::io::{Read as _, Write as _};
    let max = crate::io::MAX_FILE;
    let source = std::fs::File::open(rendered).map_err(|e| e.to_string())?;
    if source.metadata().map_err(|e| e.to_string())?.len() > max {
        return Err("Rendered preview exceeds its size limit".into());
    }
    let parent = output.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or_else(|| std::path::Path::new("."));
    let mut staged = tempfile::NamedTempFile::new_in(parent).map_err(|e| e.to_string())?;
    let copied = std::io::copy(&mut source.take(max + 1), &mut staged).map_err(|e| e.to_string())?;
    if copied == 0 || copied > max {
        return Err("Rendered preview is empty or exceeds its size limit".into());
    }
    staged.flush().map_err(|e| e.to_string())?;
    staged.persist(output).map_err(|e| e.to_string())?;
    Ok(())
}

pub fn bundle(script: &Script) -> Result<Vec<u8>, String> {
    let export = build(script)?;
    let mut writer = craft_zip::Writer::new();
    writer.add("Animatic.otio", export.timeline.as_bytes(), craft_zip::Compression::Deflated).map_err(|e| e.to_string())?;
    for (name, bytes) in export.media {
        writer.add(&name, &bytes, craft_zip::Compression::Stored).map_err(|e| e.to_string())?;
    }
    writer.finish().map_err(|e| e.to_string())
}
