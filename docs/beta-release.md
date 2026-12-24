# StoryCraft beta release

StoryCraft is a local-first screenwriting studio. The beta’s main workflow takes a writer from a visual idea board to a linked screenplay, scene plan and storyboard. Export the screenplay as Fountain, FDX, PDF or Word (.docx), and send a timed storyboard to FilmCraft.

## Release build

Add release notes under `docs/releases/<tag>.md` before tagging. The Release workflow attaches the matching notes to the GitHub release. A tag such as `v0.5.1-beta.3` publishes a prerelease.

Use the existing CI, Release and Pages workflows from the independent StoryCraft repository declared in the Cargo workspace metadata. Keep the ScriptCraft attribution and license files and the WordNet license in each package. The Release workflow assembles the Windows ZIP, universal macOS application, Linux archives and web ZIP. Pages builds the same browser app for a static site. Enable GitHub Pages with GitHub Actions as the source before running that workflow.

Run a smoke test with a clean StoryCraft configuration on each platform. Open and save a project, import an FDX or Fountain script, create a character card and a shot, save again, then reopen and inspect the links. In the browser, reload following an unsaved edit and reopen after taking the browser offline. On each supported desktop OS and a supported browser, verify microphone permission, a short recording using a test source, playback and persistence. Verify the storyboard handoff with BoardCraft and FilmCraft.

## Submission package

Use the independent repository URL, Pages demo URL, release downloads, license notices and a short demo project with original or attributed assets. The demo should show a connected idea becoming a screenplay scene, locating diagnostic evidence and timing a storyboard. Report the platforms actually tested and the remaining Final Draft interchange gaps. The [Crafting Apps community page](https://getartcraft.com/apps) links to the community Discord for early builds and project discussion.
