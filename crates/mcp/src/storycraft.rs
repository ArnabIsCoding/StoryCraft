//! StoryCraft agent tools over the shared Craft MCP protocol and file roots.

use std::path::{Path, PathBuf};

use craft_mcp::roots::{Access, Roots};
use craft_mcp_server::{Info, Server, Tools};
use serde_json::{Value, json};

use crate::{Backend, Headless, Remote, tools::ToolResult};

const COMMANDS: &[(&str, &str, &str, &[(&str, &str)])] = &[
    ("get_story_graph", "story.graph", "Inspect the idea cards and connections.", &[]),
    ("list_scenes", "story.scenes", "List screenplay scene IDs and pages.", &[]),
    ("get_scene", "story.scene", "Read one scene and its planning context.", &[("scene", "string")]),
    ("get_character_state", "story.state", "Read possessions and knowledge through a scene.", &[("character", "string"), ("scene", "string")]),
    ("analyze_continuity", "story.diagnostics", "Find conflicts in the recorded story facts.", &[]),
    ("explain_diagnostic", "story.explain", "Get the diagnostic and its evidence locations.", &[("id", "string")]),
    (
        "propose_diagnostic_explanation",
        "story.proposeExplanation",
        "Send an interpretation to the writer's review queue.",
        &[("id", "string"), ("rationale", "string")],
    ),
    ("list_characters", "story.characters", "Discover character profiles and IDs.", &[]),
    ("list_locations", "story.locations", "Discover locations and IDs.", &[]),
    ("list_shots", "story.shots", "Discover shot IDs and their frame ranges.", &[]),
    ("list_branches", "story.branches", "Discover branch and revision IDs.", &[]),
    ("suggest_ghost_nodes", "story.prompt", "Offer an optional question to spark an idea.", &[]),
    ("propose_ghost_node", "story.ghost", "Attach a reviewable question to a specific idea card.", &[("id", "integer"), ("question", "string")]),
    (
        "propose_scene_edit",
        "story.propose",
        "Queue an action addition or a passage replacement. Paragraph ranges are relative to the scene, start at 1 and exclude the end.",
        &[("scene", "string"), ("action?", "string"), ("rationale", "string"), ("paragraphs?", "array"), ("from?", "integer"), ("to?", "integer")],
    ),
    (
        "propose_dialogue_edit",
        "story.proposeDialogue",
        "Queue a replacement for one scene-relative dialogue paragraph.",
        &[("scene", "string"), ("paragraph", "integer"), ("text", "string"), ("rationale", "string")],
    ),
    ("compare_branches", "story.compare", "Compare a branch against the current draft.", &[("name", "string")]),
    ("get_storyboard_brief", "story.brief", "Read the scene and character context for a shot.", &[("shot", "string")]),
    (
        "attach_storyboard_frame",
        "story.asset",
        "Queue an image for writer approval. Provide PNG or JPEG bytes as base64.",
        &[("shot", "string"), ("name", "string"), ("data", "string")],
    ),
    (
        "render_preview",
        "story.previewFrame",
        "Return a PNG at frame (default zero), or render MP4 to an authorized path using FilmCraft.",
        &[("frame?", "integer"), ("path?", "string")],
    ),
    ("export_animatic", "document.export", "Return a ZIP with the editable OpenTimelineIO timeline and its media.", &[]),
    ("open_project", "file.open", "Open a screenplay from an allowed read folder in the headless session.", &[("path", "string")]),
    ("save_project", "file.saveAs", "Save a .storycraft project to an allowed write folder.", &[("path", "string")]),
];

struct StoryTools {
    backend: Box<dyn Backend>,
    roots: Roots,
    live: bool,
}

impl StoryTools {
    fn execute(&mut self, command: &str, params: Value) -> Result<Value, String> {
        self.backend.call("engine.execute", json!({"command": command, "params": params}))
    }

    fn invoke(&mut self, command: &str, name: &str, args: &Value) -> Result<Value, String> {
        let mut params = args.clone();
        if self.live {
            if name == "open_project" || name == "save_project" {
                return Err("Open and save files from the live StoryCraft window".into());
            }
            let info = self.backend.call("ui.inspect", json!({}))?;
            if let Some(path) = info["projectPath"].as_str() {
                self.roots.check(Path::new(path), Access::Read).map_err(|e| e.to_string())?;
            }
        }
        if let Some(path) = args["path"].as_str() {
            let access = if name == "open_project" { Access::Read } else { Access::Write };
            if name == "save_project" && Path::new(path).extension().and_then(|p| p.to_str()).is_none_or(|p| !p.eq_ignore_ascii_case("storycraft")) {
                return Err("Save to a .storycraft path".into());
            }
            let path = self.roots.check(Path::new(path), access).map_err(|e| e.to_string())?;
            params = json!({"path": path});
            if name == "render_preview" {
                return self.execute("story.previewVideo", params);
            }
        }
        if name == "attach_storyboard_frame"
            && !args["name"].as_str().and_then(scriptcraft_engine::project::media_type).is_some_and(|m| m.starts_with("image/"))
        {
            return Err("A storyboard frame must be a PNG or JPEG".into());
        }
        if name == "export_animatic" {
            params = json!({"format": "animatic"});
        }
        if name == "attach_storyboard_frame" {
            let data = args["data"].as_str().ok_or("Provide a base64 image")?;
            if data.len() > scriptcraft_doc::story::MAX_ASSET_BYTES.div_ceil(3) * 4 || !data.is_ascii() {
                return Err("Image exceeds the transfer limit or contains invalid base64".into());
            }
            if self.live && data.len() > 512 << 10 {
                let start = self.execute("story.beginFrame", json!({"name": args["name"], "shot": args["shot"]}))?;
                let token = start["token"].as_str().ok_or("Frame transfer did not start")?;
                for part in data.as_bytes().chunks(512 << 10) {
                    let chunk = std::str::from_utf8(part).map_err(|e| e.to_string())?;
                    self.execute("story.frameChunk", json!({"token": token, "data": chunk}))?;
                }
                return self.execute("story.finishFrame", json!({"token": token}));
            }
            params["role"] = json!("frame");
            params["review"] = json!(true);
        }
        self.execute(command, params)
    }
}

impl Tools for StoryTools {
    fn instructions(&self) -> String {
        "Read screenplay scenes and linked ideas, run continuity checks, and queue suggestions for the writer. Use scene IDs from list_scenes.".into()
    }

    fn list(&mut self) -> Vec<Value> {
        COMMANDS.iter().filter(|(name, _, _, _)| !self.live || !matches!(*name, "open_project" | "save_project"))
            .map(|(name, _, description, fields)| {
                let properties: serde_json::Map<String, Value> = fields.iter().map(|(key, kind)| {
                    let spec = if *kind == "array" {
                        json!({"type": "array", "items": {"type": "object", "properties": {"element": {"type": "string"}, "text": {"type": "string"}}, "required": ["element", "text"]}})
                    } else { json!({"type": kind}) };
                    (key.trim_end_matches('?').to_string(), spec)
                }).collect();
                let required: Vec<_> = fields.iter().filter(|(key, _)| !key.ends_with('?')).map(|(key, _)| key).collect();
                json!({"name": name, "description": description, "inputSchema": {"type": "object", "properties": properties, "required": required, "additionalProperties": false}})
            }).collect()
    }

    fn call(&mut self, name: &str, args: &Value) -> Value {
        let value = match COMMANDS.iter().find(|(tool, _, _, _)| *tool == name) {
            Some((_, command, _, _)) => self.invoke(command, name, args),
            None => Err(format!("Unknown tool {name}")),
        };
        ToolResult { value }.to_value()
    }
}

pub fn serve(args: &[String]) -> Result<(), String> {
    let mut read = Vec::new();
    let mut write = Vec::new();
    let mut remote = None;
    let mut headless = false;
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--automation-read-root" => read.push(PathBuf::from(args.next().ok_or("Missing read folder")?)),
            "--automation-write-root" => write.push(PathBuf::from(args.next().ok_or("Missing write folder")?)),
            "--connect" => remote = Some(args.next().ok_or("Missing loopback address")?),
            "--headless" => headless = true,
            _ => return Err(format!("Unknown MCP option {arg}")),
        }
    }
    if headless && remote.is_some() {
        return Err("Choose either --headless or --connect".into());
    }
    let roots = Roots::required(&read, &write).map_err(|e| e.to_string())?;
    let backend: Box<dyn Backend> = match remote {
        Some(addr) => Box::new(Remote::connect(addr)?),
        None => Box::new(Headless::default()),
    };
    let mut server = Server::new(
        Info { name: "storycraft", title: "StoryCraft", version: env!("CARGO_PKG_VERSION"), max_line: 46 << 20 },
        StoryTools { backend, roots, live: remote.is_some() },
    );
    server.serve(std::io::stdin().lock(), std::io::stdout().lock()).map_err(|e| e.to_string())
}
