# StoryCraft

StoryCraft is a local-first screenwriting studio built around a visual idea canvas. It derives its screenplay editor, pagination, interchange formats and command engine from ScriptCraft v0.5.1. The upstream license and attribution are in [NOTICE](NOTICE) and [ATTRIBUTION.md](ATTRIBUTION.md).

[Download StoryCraft beta builds](https://github.com/ArnabIsCoding/StoryCraft/releases) or [open the browser app](https://www.arnabiscoding.com/StoryCraft/). On desktop, start with the included series example using `storycraft --sample-series`.

## Run from source

Install the Rust toolchain in [rust-toolchain.toml](rust-toolchain.toml). On Linux, install ALSA development headers alongside the usual Wayland/X11 build dependencies.

```sh
cargo run -p storycraft
cargo run -p storycraft -- --sample
cargo run -p storycraft -- --sample-series
cargo run -p storycraft-cli -- convert script.fdx script.storycraft
```

Ideas is the starting view for new projects. Add two cards, Shift-drag between them, and name the connection from the card menu. Double-click a card to edit it on the canvas. Converting an idea to a scene links its title to the screenplay heading. Character and location cards share profiles with the other workspaces. Use **Story** for storyline lanes, audience and chronological order, character facts, diagnostics and draft history. Use **Moodboard** for reusable visual references and **Preview** to time shots and captions or export an editable FilmCraft timeline.

Open **Series** to organize the current screenplay into seasons and episodes. Each episode retains its own script, notes, scene plans, storyboard and drafts. Characters, locations, references and palettes are shared across the series. Link setup and payoff scenes between episodes from the episode inspector. Read a season or export selected episodes together as PDF, with independent or continuous scene numbering.

The **Studio** tab in Script combines scene notes, the editable screenplay and an episode timeline. Select a note or timeline block to jump to its scene. Right-click a block to set its dominant emotion, and use **Tint screenplay** to show or hide emotion colors on the page.

In Script, Studio and Reports, the status bar shows **Est. runtime** in minutes and seconds. StoryCraft uses the same one-minute-per-page guideline as industry-standard screenwriting apps. It skips the title page and counts only the written portion of the last page, so a page and a half shows as `01:30`. Dialogue and action can play faster or slower.

In Script, Studio or Story, tap **Alt** to see the current scene’s emotion choices. Press **1** for Tension, **2** for Suspense, **3** for Fear, **4** for Happiness, **5** for Sadness or **6** to clear all emotion levels. Press **Esc** to cancel. You can also hold Alt while pressing the number.

StoryCraft starts in **Dark mode**. Choose **Dark mode** or **Light mode** in the **View** menu. StoryCraft remembers the choice on this device.

**Save Project** writes a `.storycraft` file. On desktop and web, choose **File › Export Word (.docx)…** for an editable screenplay with styles and dual dialogue. The File menu also exports Fountain, FDX and PDF. Preview exports the BoardCraft scene list or the FilmCraft timeline. Keep the exported `media/` folder beside the `.otio` file.

**File › Auto Save** is off by default on desktop. Turn it on to save applied changes to a named `.storycraft` project after two seconds of inactivity. StoryCraft remembers the setting. Use Ctrl+S (Cmd+S on macOS) for the first save or to save immediately. Crash recovery runs independently. Browser recovery stays in the current browser profile. Choose **Download project** to keep a file.

Unfinished ideas, character profiles and script notes stay on this device. Choose **Draft pending** or **File › Local drafts** to resume, copy or discard an edit. Apply the edit in its form to include it in the project and exports. A character profile is shared across episodes. An idea belongs to one episode. If the original project or item cannot be identified, use **Copy text** to recover the edit.

## Cast formatting

Choose **File › New from Template** on desktop or in the browser. Switch between writing and production with **Production › Production Draft**. The choice is saved in the project.

| Template | Writing draft | Production draft |
|---|---|---|
| Feature Film | Introductions in action | Same |
| TV Drama / Single Camera | Introductions in action | Adds a cast page with actor credits |
| TV Sitcom / Multi-Camera | A live list under each scene heading | Keeps the scene lists and adds a cast page |
| Stage Play | Cast of Characters, setting and time | Same |

**Document › Cast & Credits** controls the cast page, scene lists and fields to print. In **Characters**, select a role to review its first mention, accept a capitalization or description suggestion, or enter public details. The same actor can play several roles. Set billing order to zero for appearance order. In a series, actors and public profiles are shared. Each episode includes its own speakers and silent roles. Use **Cast › + Add cast** in the navigator to assign a silent role to a scene.

Cast pages follow the title page and are excluded from screenplay numbering, page ranges and runtime. Scene lists occupy space in the script. They can cause a page break, but the estimate uses the script without those lines. PDF, print and Word include the selected formatting. Word controls its own text wrapping. Keep the `.storycraft` project to retain every setting and private note. PDF and Word import recover recognizable printed credits on a best-effort basis. Fountain contains the screenplay text only.

Existing projects keep their pagination. Choose **Use template defaults** in Cast & Credits, or pick a script type there to enable cast formatting without resetting margins.

## Browser build

```sh
cargo install wasm-bindgen-cli --version 0.2.129 --locked
cargo xtask web
```

Serve `apps/storycraft-web/dist/` from localhost or HTTPS. After the initial online load caches the application, the browser can reopen it offline. The file picker and downloads open and save the same native archives as desktop. IndexedDB stores the recovery checkpoint and its content-addressed media in separate records. Extract the FilmCraft ZIP download before importing the timeline.

Compatible browser hosts can use `window.storycraft.commands()`, `window.storycraft.execute("story.scenes", {})`, and `window.storycraft.docInspect({})`. Use the page API on a trusted origin.

## MCP

Register the compiled executable as a local stdio MCP server with the project's existing folders.

```sh
storycraft-cli mcp --headless --automation-read-root ./projects --automation-write-root ./projects
```

Use `open_project` to load a script in that session. For a live desktop session, set up the loopback connection in **Preferences**, or launch with `storycraft --control 7990` and use `--connect 127.0.0.1:7990`. Agents can inspect scene and shot context, check continuity and queue proposed screenplay edits or generated frames. The writer reviews proposals in **Story**. An image-capable host or ArtCraft Studio supplies generated images.

See the [MCP tool reference](docs/mcp.md) for client configuration and tool arguments.

## Project archive

A `.storycraft` project is a ZIP with `manifest.json`, `story.json`, `history/snapshots.json` and content-addressed media in `assets/`. Version 2 adds richer story records and an optional thumbnail. Version 3 stores the series hierarchy, episode documents and a shared media library. StoryCraft reads version 1 and 2 archives and preserves their saved draft versions. SHA-256 identifiers keep duplicate media shared. Desktop saving stages and flushes a temporary file before replacing the destination. Scene IDs stay stable when scenes move.

FDX and Fountain are interchange exports. Some Final Draft production metadata has limited compatibility. See the inherited [FDX format notes](docs/fdx-format.md) for the source of those limits.

## License

MIT OR Apache-2.0. Font and other bundled asset licenses appear in [ATTRIBUTION.md](ATTRIBUTION.md).
