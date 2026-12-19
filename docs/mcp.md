# StoryCraft MCP

```sh
storycraft-cli mcp --headless --automation-read-root ./projects --automation-write-root ./projects
```

The server uses stdio. Create the project directory before launching the server. Use absolute paths when the MCP client runs from another directory.

This client configuration starts a headless session.

```json
{
  "mcpServers": {
    "storycraft": {
      "command": "/absolute/path/to/storycraft-cli",
      "args": ["mcp", "--headless", "--automation-read-root", "/absolute/path/to/projects", "--automation-write-root", "/absolute/path/to/projects"]
    }
  }
}
```

For a live session, start `storycraft --control 7990` and replace `--headless` with `--connect 127.0.0.1:7990`. Start both processes with the same StoryCraft config directory. Open and save files in the live window, and use **Allow agents** to pause or resume automation. See [Control protocol](control-protocol.md) for settings and keys.

## Tools

| Tool | Arguments | Does |
|---|---|---|
| `open_project`, `save_project` | `path` | Open or save a headless project inside the configured roots |
| `get_story_graph`, `list_scenes` | | Find idea cards, links and stable scene IDs |
| `get_scene` | `scene` | Read one scene and its plan |
| `get_character_state` | `character`, `scene` | Read possessions and knowledge in chronological order |
| `analyze_continuity`, `explain_diagnostic` | Diagnostic `id` for the latter | Find warnings and open the supporting scene and paragraph references |
| `propose_diagnostic_explanation` | `id`, `rationale` | Put an interpretation in the review queue |
| `suggest_ghost_nodes` | | Get a starter question for the writer |
| `propose_ghost_node` | `id`, `question` | Offer a custom question on an idea card |
| `propose_scene_edit` | `scene`, `rationale`, either `action` or `paragraphs` with optional `from`, `to` | Queue an action addition or replace the scene body or a smaller passage |
| `propose_dialogue_edit` | `scene`, `paragraph`, `text`, `rationale` | Queue a single dialogue replacement |
| `list_characters`, `list_locations`, `list_shots`, `list_branches` | | Get IDs used in the corresponding commands |
| `compare_branches` | `name` | Compare an alternate draft with the working text |
| `get_storyboard_brief` | `shot` | Read a shot's scene and character references for an image-capable agent |
| `attach_storyboard_frame` | `shot`, `name`, `data` | Queue a base64 PNG or JPEG for approval |
| `render_preview` | Optional `frame` or output `path` | Return a PNG at the requested frame, or write an MP4 with FilmCraft |
| `export_animatic` | | Return a ZIP with an OpenTimelineIO timeline and media |

The browser exposes the shared command engine through `window.storycraft`. See [Browser build](../README.md#browser-build).

Paragraph offsets start at zero within the scene. Offset zero is the heading. Passage replacements start after the heading and use an exclusive end offset. Each replacement paragraph has an `element` and `text`. Editing the scene after a proposal is queued requires a fresh proposal.

For generation, call `list_shots` and `get_storyboard_brief` first. Generate a PNG or JPEG in the host or ArtCraft Studio and send it with `attach_storyboard_frame`. Accept it in **Story** before rendering. Video rendering needs an installed `filmcraft-cli` on the executable path, in the Windows Program Files folder, or at the path in `STORYCRAFT_FILMCRAFT_CLI`. The output must be an MP4 in an allowed write folder. PNG previews work without FilmCraft.
