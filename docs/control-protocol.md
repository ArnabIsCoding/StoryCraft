# Control protocol

The desktop app can be driven over a loopback JSON-lines socket — the same transport the MCP bridge
(`storycraft-cli mcp --connect`) uses.

```sh
storycraft --control 7990            # or STORYCRAFT_CONTROL_PORT=7990
```

## Keys

On start the app writes a random 256-bit key to `<data>/control-key.local-<port>` (mode 0600),
followed on a second line by the app's process id. The file is removed when the app exits,
including on SIGTERM, SIGINT or SIGHUP (unsaved changes are kept as a recovery copy first).
Clients read the first line; a file whose process is no longer running is reported as stale.
Every request must carry the key as `key`; requests with a missing or wrong key are refused.

`<data>` is StoryCraft's data folder, following the Craft suite's folder rules. It uses
the platform data folder by default (macOS `~/Library/Application Support/storycraft`, Linux
`~/.local/share/storycraft`, Windows `%LOCALAPPDATA%\storycraft`), or `<config>/data` when
`--config-dir` or `STORYCRAFT_CONFIG_DIR` redirects the app. Run the MCP bridge with the same
`STORYCRAFT_CONFIG_DIR` so it finds the key. An empty `STORYCRAFT_CONFIG_DIR` isolates the profile
without writing a key file. The server binds 127.0.0.1 only.

## Requests

One JSON object per line; one reply per line, `{"id", "ok": true, "result"}` or `{"id", "ok": false, "error"}`.

```json
{"id":1,"key":"…","method":"engine.execute","params":{"command":"text.insert","params":{"text":"INT. DINER - NIGHT"}}}
{"id":2,"key":"…","method":"ui.screenshot","params":{"path":"/tmp/shot.png"}}
```

| Method | Params | Does |
|---|---|---|
| `engine.execute` | `{command, params}` | run any command (engine or `ui.*`) |
| `engine.commands` | | every command with id, label, location, shortcut, params, enabled |
| `document.inspect` | `{from?, count?}` | paragraphs, selection, title page, page count |
| `ui.inspect` | | view, theme, zoom, page rectangles, caret, SmartType state |
| `ui.key` | `{key, shift?, alt?, cmd?}` | a key press through egui (`Enter`, `Tab`, `A`, `ArrowUp`…) |
| `ui.text` | `{text}` | typed text through egui |
| `ui.click` | `{x, y, count?, shift?, button?: "right"}` | a pointer click in window points |
| `ui.drag` | `{x, y, toX, toY}` | press, move in steps over several frames, release |
| `ui.screenshot` | `{path?}` | PNG of the window (base64 `png` in the reply without `path`) |

## Headless screenshots

`cargo run -p scriptcraft-ui-egui --example ui_shot -- script.jsonl` renders the window offscreen
(wgpu) and accepts the same methods, plus `{"shot": "/abs/out.png"}` and `{"steps": n}`. The
README images are made this way.
