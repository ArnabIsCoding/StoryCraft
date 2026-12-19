//! The StoryCraft desktop app.
//!
//! Usage: `storycraft [--new | --sample] [--config-dir <dir>] [--control <port>] [file.fountain|file.fdx|file.docx|file.celtx|file.pdf]`
//!
//! With no file it opens the sample script (`--new` starts blank). Settings and data follow the
//! Craft suite's folder rules (craft-settings): `--config-dir`, then `STORYCRAFT_CONFIG_DIR`
//! (empty = isolated, nothing read or written), then a `portable` marker, then the platform
//! folder. `--control <port>` (or `STORYCRAFT_CONTROL_PORT`) starts a localhost JSON-lines
//! control server; every request carries the key the app writes to
//! `<data>/control-key.local-<port>` (see docs/control-protocol.md).
#![cfg_attr(all(target_os = "windows", not(debug_assertions)), windows_subsystem = "windows")]
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

mod control_server;
mod printing;
mod recording;
mod tts;

use scriptcraft_engine::Session;
use scriptcraft_ui_egui::ScriptApp;
use serde_json::json;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

/// Set by the signal handler: the process is being terminated.
static TERMINATING: AtomicBool = AtomicBool::new(false);

struct App(ScriptApp, Option<control_server::KeyFile>);

impl eframe::App for App {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if TERMINATING.load(Ordering::SeqCst) {
            // SIGTERM/SIGINT/SIGHUP: keep unsaved work as a recovery copy, drop the key, exit.
            self.0.emergency_save();
            if let Some(k) = &self.1 {
                k.remove();
            }
            std::process::exit(0);
        }
        self.0.logic(ctx);
        if std::mem::take(&mut self.0.close_wanted) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        let closing = ctx.input(|i| i.viewport().close_requested());
        if closing && !self.0.close_requested() {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
        } else if self.0.quit_requested {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }
    fn raw_input_hook(&mut self, _ctx: &egui::Context, raw: &mut egui::RawInput) {
        self.0.raw_input_hook(raw);
    }
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.0.ui(ui);
    }
    fn on_exit(&mut self) {
        self.0.on_exit();
        if let Some(k) = &self.1 {
            k.remove();
        }
    }
}

/// On SIGTERM/SIGINT/SIGHUP, wake the UI so it saves and exits; if it does not within 3 s
/// (frozen), remove the key file and exit anyway.
fn install_signal_handler(ctx: Arc<Mutex<Option<egui::Context>>>, key: Arc<Mutex<Option<control_server::KeyFile>>>) {
    let r = ctrlc::set_handler(move || {
        TERMINATING.store(true, Ordering::SeqCst);
        if let Some(c) = ctx.lock().ok().and_then(|g| g.clone()) {
            c.request_repaint();
        }
        let key = key.clone();
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_secs(3));
            if let Some(k) = key.lock().ok().and_then(|g| g.clone()) {
                k.remove();
            }
            std::process::exit(1);
        });
    });
    if let Err(e) = r {
        eprintln!("storycraft: no signal handler ({e})");
    }
}

fn main() -> eframe::Result<()> {
    let ctx_slot: Arc<Mutex<Option<egui::Context>>> = Arc::new(Mutex::new(None));
    let key_slot: Arc<Mutex<Option<control_server::KeyFile>>> = Arc::new(Mutex::new(None));
    install_signal_handler(ctx_slot.clone(), key_slot.clone());
    let mut control_port: Option<u16> = std::env::var("STORYCRAFT_CONTROL_PORT").ok().and_then(|p| p.parse().ok());
    let mut file: Option<String> = None;
    let mut blank = true;
    let mut series_sample = false;
    let mut config_dir: Option<std::path::PathBuf> = None;
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--control" => control_port = args.next().and_then(|p| p.parse().ok()),
            "--config-dir" => config_dir = args.next().map(std::path::PathBuf::from),
            "--new" => blank = true,
            "--sample" => blank = false,
            "--sample-series" => series_sample = true,
            "--help" | "-h" => {
                println!(
                    "storycraft [--new | --sample | --sample-series] [--config-dir <dir>] [--control <port>] [file.fountain|file.fdx|file.docx|file.celtx|file.pdf]"
                );
                return Ok(());
            }
            other => file = Some(other.to_string()),
        }
    }
    let mut session = if blank { Session::new(Default::default()) } else { Session::sample() };
    if series_sample && let Err(e) = session.run("file.sampleSeries", &json!({})) {
        eprintln!("storycraft: {e}");
    }
    if let Some(f) = &file
        && let Err(e) = session.run("file.open", &json!({"path": f}))
    {
        eprintln!("storycraft: {e}");
    }
    let mut options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([1440.0, 900.0]).with_min_inner_size([720.0, 480.0]).with_title("StoryCraft"),
        ..Default::default()
    };
    if let Ok(icon) = eframe::icon_data::from_png_bytes(include_bytes!("../assets/StoryCraft.png")) {
        options.viewport = options.viewport.with_icon(icon);
    }
    // macOS: winit's default app menu has a Quit item (Cmd+Q) that calls `terminate:` directly,
    // which would skip the unsaved-changes prompt. Without it, Cmd+Q reaches the app as a
    // shortcut (ui.quit) and goes through the same prompt as the close button.
    #[cfg(target_os = "macos")]
    {
        options.event_loop_builder = Some(Box::new(|b| {
            use winit::platform::macos::EventLoopBuilderExtMacOS;
            b.with_default_menu(false);
        }));
    }
    eframe::run_native(
        "StoryCraft",
        options,
        Box::new(move |cc| {
            if let Ok(mut g) = ctx_slot.lock() {
                *g = Some(cc.egui_ctx.clone());
            }
            let mut app = ScriptApp::new(session);
            let folders = scriptcraft_control_key::folders(config_dir);
            let data = folders.data.clone();
            app = app.with_folders(folders);
            if app.prefs.appearance.theme == scriptcraft_ui_egui::persist::Theme::System {
                app.dark = cc.egui_ctx.system_theme() != Some(egui::Theme::Light);
            }
            // Read aloud with the system's voices (and whisper.cpp dictation when installed).
            app.speaker = tts::detect().map(|s| Box::new(s) as Box<dyn scriptcraft_ui_egui::speech::SpeechHost>);
            app.audio = Some(Box::new(PreviewAudio::default()));
            // Print to the system's printers (CUPS, or the Windows print action).
            app.printer = printing::detect().map(|p| Box::new(p) as Box<dyn scriptcraft_ui_egui::printing::PrintHost>);
            let mut key_file = None;
            if let Some(port) = control_port.or_else(|| app.configured_control_port())
                && let Some((rx, kf)) = control_server::start(port, cc.egui_ctx.clone(), data.as_deref())
            {
                app = app.with_control(rx);
                if let Ok(mut g) = key_slot.lock() {
                    g.clone_from(&kf);
                }
                key_file = kf;
            }
            Ok(Box::new(App(app, key_file)))
        }),
    )
}

#[derive(Default)]
struct PreviewAudio {
    output: Option<rodio::OutputStream>,
    playing: Vec<rodio::Sink>,
    recorder: Option<recording::Recording>,
}

impl scriptcraft_ui_egui::AudioHost for PreviewAudio {
    fn play(&mut self, _: &str, bytes: &[u8], volume: f32, offset_seconds: f64) -> Result<(), String> {
        use rodio::Source as _;
        let source = rodio::Decoder::try_from(std::io::Cursor::new(bytes.to_vec())).map_err(|e| e.to_string())?;
        if self.output.is_none() {
            self.output = Some(rodio::OutputStreamBuilder::open_default_stream().map_err(|e| e.to_string())?);
        }
        let output = self.output.as_ref().ok_or("Could not open the audio device")?;
        let sink = rodio::Sink::connect_new(output.mixer());
        sink.set_volume(volume);
        let offset = std::time::Duration::try_from_secs_f64(offset_seconds).map_err(|e| e.to_string())?;
        sink.append(source.skip_duration(offset));
        self.playing.push(sink);
        Ok(())
    }

    fn stop(&mut self) {
        for sink in self.playing.drain(..) {
            sink.stop();
        }
    }

    fn recording(&self) -> bool {
        self.recorder.is_some()
    }

    fn record(&mut self, inbox: scriptcraft_ui_egui::Inbox, ctx: egui::Context) -> Result<(), String> {
        if let Some(recording) = self.recorder.take() {
            let data = recording.finish()?;
            inbox.lock().map_err(|e| e.to_string())?.push(("Voice note.wav".into(), data));
            ctx.request_repaint();
        } else {
            self.recorder = Some(recording::Recording::start()?);
        }
        Ok(())
    }
}
