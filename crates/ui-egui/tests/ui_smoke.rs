//! The window runs headless (no GPU): typing through egui reaches the engine, every UI command
//! runs, and all views lay out without panicking.

use egui_kittest::kittest::Queryable;
use scriptcraft_engine::Session;
use scriptcraft_ui_egui::{ControlRequest, ScriptApp, UI_COMMANDS, View};
use serde_json::json;

fn harness(app: ScriptApp) -> egui_kittest::Harness<'static, ScriptApp> {
    egui_kittest::Harness::builder().with_size(egui::vec2(1280.0, 800.0)).build_ui_state(
        |ui, app: &mut ScriptApp| {
            let ctx = ui.ctx().clone();
            app.logic(&ctx);
            app.ui(ui);
        },
        app,
    )
}

fn step(h: &mut egui_kittest::Harness<'static, ScriptApp>, n: usize) {
    for _ in 0..n {
        let mut raw = std::mem::take(h.input_mut());
        h.state_mut().raw_input_hook(&mut raw);
        *h.input_mut() = raw;
        h.step();
    }
}

#[test]
fn alt_then_number_edits_the_current_scene_without_typing() {
    use egui::{Event, Key, Modifiers};
    let mut h = harness(ScriptApp::new(Session::sample()));
    h.state_mut().execute("ui.view.studio", json!({})).unwrap();
    step(&mut h, 4);
    let doc = &h.state().session.script;
    let heading = doc.scenes()[0].para;
    let id = doc.paras[heading].scene_id.clone();
    let paras = doc.paras.clone();
    let digit = |key, modifiers| [true, false].map(|pressed| Event::Key { key, physical_key: None, pressed, modifiers, repeat: false });
    for (i, key) in [Key::Num1, Key::Num2, Key::Num3, Key::Num4, Key::Num5, Key::Num6].into_iter().enumerate() {
        h.key_press(Key::AltLeft);
        step(&mut h, 2);
        let [down, up] = digit(key, Modifiers::NONE);
        h.state_mut().synthetic.extend([down, Event::Text(key.name().into()), up]);
        step(&mut h, 2);
        let levels = h.state().session.script.story.scenes[&id].emotions;
        assert_eq!(levels.iter().position(|&n| n == 100), (i < 5).then_some(i));
        if i == 5 {
            assert_eq!(levels, [0; 5]);
        }
        assert_eq!(h.state().session.script.paras, paras);
    }
    h.state_mut().execute("edit.undo", json!({})).unwrap();
    assert_eq!(h.state().session.script.story.scenes[&id].emotions[4], 100);
    h.key_press(Key::AltLeft);
    step(&mut h, 2);
    h.key_press(Key::Escape);
    step(&mut h, 2);
    let [down, up] = digit(Key::Num2, Modifiers::NONE);
    h.state_mut().synthetic.extend([down, Event::Text("2".into()), up]);
    step(&mut h, 2);
    assert_ne!(h.state().session.script.paras, paras);
    assert_eq!(h.state().session.script.story.scenes[&id].emotions[4], 100);
}

#[test]
fn typing_through_the_window() {
    let (tx, rx) = std::sync::mpsc::channel();
    let mut app = ScriptApp::new(Session::new(Default::default())).with_control(rx);
    app.dialogs = false;
    let mut h = harness(app);
    assert!(matches!(h.state().view, View::BeatBoard));
    h.state_mut().execute("ui.view.page", json!({})).unwrap();
    step(&mut h, 4);
    let send = |m: &str, p: serde_json::Value| {
        let (req, reply) = ControlRequest::new(m, p);
        tx.send(req).unwrap();
        reply
    };
    let mut replies = Vec::new();
    for (m, p) in [
        ("ui.text", json!({"text": "int. lab - night"})),
        ("ui.key", json!({"key": "Enter"})),
        ("ui.text", json!({"text": "Beakers bubble."})),
        ("ui.key", json!({"key": "Tab"})),
        ("ui.text", json!({"text": "ada"})),
        ("ui.key", json!({"key": "Enter"})),
        ("ui.text", json!({"text": "Eureka."})),
    ] {
        replies.push(send(m, p));
        step(&mut h, 3);
    }
    for r in replies {
        assert_eq!(r.try_recv().unwrap()["ok"], true);
    }
    let s = &h.state().session.script;
    let got: Vec<(&str, &str)> = s.paras.iter().map(|p| (p.element.id(), p.text.as_str())).collect();
    assert_eq!(got, vec![("sceneHeading", "INT. LAB - NIGHT"), ("action", "Beakers bubble."), ("character", "ADA"), ("dialogue", "Eureka.")]);
    let r = send("ui.inspect", json!({}));
    step(&mut h, 2);
    assert_eq!(r.try_recv().unwrap()["result"]["element"], "dialogue");
}

#[test]
fn series_to_studio_and_back() {
    let mut app = ScriptApp::new(Session::sample());
    app.dialogs = false;
    app.execute("file.sampleSeries", json!({})).unwrap();
    let mut h = harness(app);
    step(&mut h, 4);
    assert_eq!(h.state().view, View::Series);
    h.state_mut().execute("ui.season.read", json!({"season":2})).unwrap();
    step(&mut h, 3);
    h.state_mut().execute("series.open", json!({"code":"S02E03","scene":"scene-3"})).unwrap();
    let zoom = h.state().canvas.zoom;
    h.state_mut().execute("ui.view.studio", json!({})).unwrap();
    step(&mut h, 4);
    let view = h.state_mut().execute("ui.studio.tint", json!({"on":false})).unwrap();
    assert_eq!(view["studio"], true);
    assert_eq!(view["tint"], false);
    let para = h.state().session.sel.focus.para;
    assert_eq!(h.state().session.script.paras[para].scene_id, "scene-3");
    h.state_mut().execute("scene.goto", json!({"index":8})).unwrap();
    step(&mut h, 3);
    assert_eq!(h.state().session.script.scene_of(h.state().session.sel.focus.para), Some(8));
    h.state_mut().execute("series.open", json!({"code":"S01E06"})).unwrap();
    step(&mut h, 3);
    assert_eq!(h.state().session.script.episode_code(), Some("S01E06"));
    assert_eq!(h.state().canvas.zoom, zoom);
    h.state_mut().execute("ui.view.series", json!({})).unwrap();
    step(&mut h, 3);
    assert_eq!(h.state().view, View::Series);
}

#[test]
fn create_character_and_manage_scene_cast_through_the_window() {
    use egui::accesskit::Role;
    let mut app = ScriptApp::new(Session::sample());
    app.dialogs = false;
    app.canvas.blink = false;
    app.execute("file.sampleSeries", json!({})).unwrap();
    app.execute("series.open", json!({"code":"S02E03","scene":"scene-3"})).unwrap();
    app.execute("ui.view.characters", json!({})).unwrap();
    let mut h = harness(app);
    step(&mut h, 4);
    let initial = h.state().session.script.story.characters.len();

    h.get_by_label("+ New character").click();
    step(&mut h, 3);
    h.key_press(egui::Key::Enter);
    step(&mut h, 2);
    assert_eq!(h.state().session.script.story.characters.len(), initial);
    h.get_by_role_and_label(Role::TextInput, "Character name").click();
    step(&mut h, 2);
    h.event(egui::Event::Text("Aster Vale".into()));
    step(&mut h, 2);
    h.get_by_role_and_label(Role::Button, "Add character").click();
    step(&mut h, 3);
    let id = h.state().session.script.story.characters.iter().find(|(_, c)| c.name == "Aster Vale").unwrap().0.clone();
    assert_eq!(h.state().session.script.story.characters.len(), initial + 1);

    h.get_by_label("+ Add cast").click();
    step(&mut h, 3);
    h.get_by_role_and_label(Role::Button, "Aster Vale").click();
    step(&mut h, 3);
    assert!(h.state().session.script.story.scenes["scene-3"].silent.contains(&id));
    let report = h.state_mut().execute("report.scenes", json!({})).unwrap();
    assert!(report.as_array().unwrap().iter().any(|row| row["scene"] == 4 && row["characters"].as_array().unwrap().contains(&json!("Aster Vale"))));

    h.get_by_role_and_label(Role::Button, "Remove").click();
    step(&mut h, 3);
    assert!(!h.state().session.script.story.scenes["scene-3"].silent.contains(&id));

    h.get_by_label("+ Add cast").click();
    step(&mut h, 3);
    h.get_by_label("New character…").click();
    step(&mut h, 3);
    h.event(egui::Event::Text("Ravi Sen".into()));
    step(&mut h, 2);
    h.get_by_role_and_label(Role::Button, "Add character").click();
    step(&mut h, 3);
    let created = h.state().session.script.story.characters.iter().find(|(_, c)| c.name == "Ravi Sen").unwrap().0.clone();
    assert!(h.state().session.script.story.scenes["scene-3"].silent.contains(&created));
    h.state_mut().execute("edit.undo", json!({})).unwrap();
    assert!(!h.state().session.script.story.characters.contains_key(&created));
    assert!(!h.state().session.script.story.scenes["scene-3"].silent.contains(&created));
}

#[test]
fn every_ui_command_and_view_runs() {
    let mut app = ScriptApp::new(Session::sample());
    app.dialogs = false;
    let mut h = harness(app);
    step(&mut h, 3);
    for (id, ..) in UI_COMMANDS {
        let _ = h.state_mut().execute(id, json!({}));
        step(&mut h, 2);
    }
    for v in ["ui.view.cards", "ui.view.reports", "ui.theme.toggle", "ui.view.page", "ui.zoomIn", "ui.toggleNavigator"] {
        h.state_mut().execute(v, json!({})).unwrap();
        step(&mut h, 2);
    }
    assert!(h.state_mut().execute("ui.nope", json!({})).is_err());
    let cmds = h.state().describe_commands();
    assert!(cmds.as_array().unwrap().iter().any(|c| c["id"] == "ui.view.cards"));
}

#[test]
fn enter_in_an_empty_paragraph_shows_the_element_list() {
    let (tx, rx) = std::sync::mpsc::channel();
    let mut app = ScriptApp::new(Session::new(Default::default())).with_control(rx);
    app.dialogs = false;
    let mut h = harness(app);
    h.state_mut().execute("ui.view.page", json!({})).unwrap();
    step(&mut h, 4);
    let send = |m: &str, p: serde_json::Value| {
        let (req, _reply) = ControlRequest::new(m, p);
        tx.send(req).unwrap();
    };
    send("ui.text", json!({"text": "int. lab - night"}));
    step(&mut h, 3);
    send("ui.key", json!({"key": "Enter"}));
    step(&mut h, 3);
    // The new paragraph is an empty Action: Enter opens the list instead of changing it.
    send("ui.key", json!({"key": "Enter"}));
    step(&mut h, 3);
    assert!(h.state().canvas.picker.is_some());
    assert_eq!(h.state().session.element(), scriptcraft_doc::Element::Action);
    send("ui.key", json!({"key": "ArrowDown"}));
    send("ui.key", json!({"key": "Enter"}));
    step(&mut h, 4);
    assert!(h.state().canvas.picker.is_none());
    // The list opened on Scene Heading (Enter's usual target); one row down is Action.
    assert_eq!(h.state().session.element(), scriptcraft_doc::Element::Action);
    send("ui.key", json!({"key": "Enter"}));
    step(&mut h, 3);
    send("ui.text", json!({"text": "3"}));
    step(&mut h, 3);
    assert_eq!(h.state().session.element(), scriptcraft_doc::Element::Character);
    // Turned off, Enter changes the element directly.
    h.state_mut().enter_picker = false;
    send("ui.key", json!({"key": "Enter"}));
    step(&mut h, 3);
    assert_eq!(h.state().session.element(), scriptcraft_doc::Element::Action);
    assert_eq!(h.state().session.script.paras.len(), 2);
}

#[test]
fn autosave_backups_and_recent_files() {
    use scriptcraft_engine::io::{self, Format};
    use scriptcraft_ui_egui::persist;
    let dir = std::env::temp_dir().join(format!("scriptcraft-ui-state-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("draft.storycraft");
    let original = io::encode(&scriptcraft_engine::sample::script(), Format::StoryCraft).unwrap();
    std::fs::write(&file, &original).unwrap();
    let mut app = ScriptApp::new(Session::new(Default::default())).with_state_dir(dir.clone());
    app.dialogs = false;
    app.prefs.files.autosave_seconds = 1;
    let mut h = harness(app);
    step(&mut h, 3);
    h.state_mut().execute("file.open", json!({"path": file.to_str().unwrap()})).unwrap();
    assert_eq!(h.state().prefs.files.recent, vec![file.display().to_string()]);
    h.state_mut().execute("text.insert", json!({"text": "Edited. "})).unwrap();
    assert!(h.state().session.dirty);
    step(&mut h, 12);
    let r = persist::read_recovery(&dir).expect("autosaved");
    assert!(r.script.paras[0].text.starts_with("Edited."));
    // Saving keeps the previous version and removes the recovery copy.
    h.state_mut().execute("ui.save", json!({})).unwrap();
    assert!(!h.state().session.dirty);
    assert!(persist::read_recovery(&dir).is_none());
    let backups: Vec<_> = std::fs::read_dir(dir.join(persist::BACKUPS)).unwrap().flatten().collect();
    assert_eq!(backups.len(), 1);
    assert_eq!(std::fs::read(backups[0].path()).unwrap(), original);
    // Settings are written to config.toml when the app exits.
    h.state_mut().on_exit();
    let toml = std::fs::read_to_string(dir.join("config.toml")).unwrap();
    assert!(toml.contains("[files]") && toml.contains("draft.storycraft"), "{toml}");
    // A recovery file left by a crash is offered on the next start.
    persist::write_recovery(&dir, Some(&file), &scriptcraft_engine::sample::script()).unwrap();
    let next = ScriptApp::new(Session::new(Default::default())).with_state_dir(dir.clone());
    assert!(next.recovery_offer.is_some());
    assert_eq!(next.prefs.files.recent.len(), 1);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn new_script_with_unsaved_changes_asks_first() {
    let mut app = ScriptApp::new(Session::sample());
    app.execute("text.insert", json!({"text": "x"})).unwrap();
    let before = app.session.script.paras.len();
    let r = app.execute("file.new", json!({})).unwrap();
    assert_eq!(r["pending"], "unsaved changes");
    assert_eq!(app.session.script.paras.len(), before, "nothing replaced yet");
    assert!(app.confirm_replace.is_some());
    // Agents and tests (no dialogs) are never asked.
    let mut quiet = ScriptApp::new(Session::sample());
    quiet.dialogs = false;
    quiet.execute("text.insert", json!({"text": "x"})).unwrap();
    quiet.execute("file.new", json!({})).unwrap();
    assert_eq!(quiet.session.script.paras.len(), 1);
}

#[test]
fn speed_view_and_zoom() {
    let mut app = ScriptApp::new(Session::sample());
    app.dialogs = false;
    app.canvas.blink = false;
    let mut h = harness(app);
    step(&mut h, 3);
    h.state_mut().execute("ui.view.speed", json!({})).unwrap();
    step(&mut h, 2);
    assert!(h.state().session.speed);
    assert_eq!(h.state().canvas.page_rects.len(), 1, "one continuous page");
    // Reports and the status bar keep real pages.
    assert_eq!(h.state_mut().session.layout().script_pages(), 4);
    h.state_mut().execute("caret.docEnd", json!({})).unwrap();
    h.state_mut().execute("caret.up", json!({})).unwrap();
    h.state_mut().execute("ui.zoomFit", json!({})).unwrap();
    step(&mut h, 2);
    let z = h.state().canvas.zoom;
    assert!((0.4..=3.0).contains(&z) && z > 1.0, "{z}");
    h.state_mut().execute("ui.view.page", json!({})).unwrap();
    step(&mut h, 2);
    assert!(!h.state().session.speed);
    assert!(h.state().canvas.page_rects.len() > 1);
}

#[test]
fn closing_with_unsaved_changes_asks() {
    let mut app = ScriptApp::new(Session::sample());
    app.dialogs = false;
    // Clean: closes at once.
    assert!(app.close_requested());
    // Quit goes through the same path as the close button.
    app.execute("ui.quit", json!({})).unwrap();
    assert!(app.close_wanted);
    app.execute("text.insert", json!({"text": "x"})).unwrap();
    assert!(!app.close_requested(), "dirty: ask first");
    assert!(app.confirm_close);
    // "Don't Save" sets quit_requested; the next close goes through.
    app.confirm_close = false;
    app.quit_requested = true;
    assert!(app.close_requested());
    let mut h = harness(ScriptApp::new(Session::sample()));
    step(&mut h, 3);
    h.state_mut().execute("text.insert", json!({"text": "x"})).unwrap();
    assert!(!h.state_mut().close_requested());
    step(&mut h, 3);
    let names: Vec<String> = h.state().dialog_buttons.iter().map(|(n, _)| n.clone()).collect();
    assert_eq!(names, ["Save", "Don't Save", "Cancel"]);
}

/// A file host like the browser's: records downloads, and "picks" a file into the inbox.
struct MockHost {
    saved: std::sync::Arc<std::sync::Mutex<Vec<(String, Vec<u8>)>>>,
    pick: Option<(String, Vec<u8>)>,
}

impl scriptcraft_ui_egui::FileHost for MockHost {
    fn open(&self, inbox: scriptcraft_ui_egui::Inbox) {
        if let Some(f) = self.pick.clone() {
            inbox.lock().unwrap().push(f);
        }
    }
    fn save(&self, name: &str, bytes: Vec<u8>) -> Result<(), String> {
        self.saved.lock().unwrap().push((name.to_string(), bytes));
        Ok(())
    }
}

#[test]
fn automatic_cast_in_desktop_and_browser() {
    for browser in [false, true] {
        let saved = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let mut app = ScriptApp::new(Session::sample());
        app.dialogs = false;
        if browser {
            app.host = Some(Box::new(MockHost { saved: saved.clone(), pick: None }));
        }
        let mut h = harness(app);
        h.state_mut().execute("ui.view.page", json!({})).unwrap();
        h.state_mut().execute("template.apply", json!({"template":"tv-single-camera"})).unwrap();
        h.state_mut().execute("ui.cast", json!({})).unwrap();
        step(&mut h, 5);
        h.get_by_label("Production draft").click();
        step(&mut h, 4);
        let layout = h.state_mut().session.layout();
        assert!(layout.pages.iter().any(|p| p.number.is_none() && !p.title_page));
        h.get_by_label("Show cast page").click();
        step(&mut h, 5);
        assert!(h.query_by_label("Production draft").is_none());
        h.get_by_label("File").click();
        step(&mut h, 3);
        let word = h.get_by_label("Export Word (.docx)…");
        if browser {
            word.click();
            step(&mut h, 3);
            h.state_mut().execute("ui.exportPdf", json!({})).unwrap();
            let files = saved.lock().unwrap();
            assert_eq!(files.len(), 2);
            for (name, bytes) in files.iter() {
                let format = scriptcraft_engine::io::Format::of(std::path::Path::new(name)).unwrap();
                let doc = scriptcraft_engine::io::parse(bytes, format).unwrap();
                assert_eq!(doc.settings.cast.page(), scriptcraft_doc::cast::Front::Production);
            }
        } else {
            // Supply the native save dialog's result and read the actual file back.
            let path = std::env::temp_dir().join(format!("storycraft-cast-{}.docx", std::process::id()));
            h.state_mut().execute("ui.exportDocx", json!({"path":path})).unwrap();
            let bytes = std::fs::read(&path).unwrap();
            std::fs::remove_file(path).unwrap();
            let doc = scriptcraft_engine::io::parse(&bytes, scriptcraft_engine::io::Format::Docx).unwrap();
            assert_eq!(doc.settings.cast.page(), scriptcraft_doc::cast::Front::Production);
            assert_eq!(doc.paras.len(), h.state().session.script.paras.len());
        }
    }
}

#[test]
fn browser_style_open_and_download() {
    let saved = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let mut app = ScriptApp::new(Session::sample());
    app.dialogs = false;
    app.host = Some(Box::new(MockHost { saved: saved.clone(), pick: Some(("pier.fountain".into(), b"EXT. PIER - DAWN\n\nGulls.\n".to_vec())) }));
    let mut h = harness(app);
    step(&mut h, 3);
    h.state_mut().execute("ui.exportPdf", json!({})).unwrap();
    h.state_mut().execute("ui.exportFdx", json!({})).unwrap();
    h.state_mut().execute("ui.exportDocx", json!({})).unwrap();
    {
        let s = saved.lock().unwrap();
        assert_eq!(s[0].0, "Night Signal.pdf");
        assert!(s[0].1.starts_with(b"%PDF"));
        assert_eq!(s[1].0, "Night Signal.fdx");
        assert_eq!(s[2].0, "Night Signal.docx");
        assert!(s[2].1.starts_with(b"PK"));
    }
    h.state_mut().execute("ui.open", json!({})).unwrap();
    step(&mut h, 2);
    let st = h.state();
    assert_eq!(st.session.script.paras.len(), 2);
    assert_eq!(st.session.script.paras[0].text, "EXT. PIER - DAWN");
}

#[test]
fn misspellings_update_as_you_type() {
    // Regression: the spelling cache was keyed by the layout's address, which a new layout can
    // reuse, so a word typed later was never underlined.
    let mut app = ScriptApp::new(Session::sample());
    app.dialogs = false;
    let mut h = harness(app);
    step(&mut h, 3);
    for t in ["The ", "nedle ", "shivers."] {
        h.state_mut().execute("caret.docEnd", json!({})).unwrap();
        h.state_mut().execute("text.insert", json!({"text": t})).unwrap();
        step(&mut h, 2);
    }
    let st = h.state();
    let words: Vec<&str> = st.canvas.underlined().iter().filter_map(|&(p, a, b)| st.session.script.para(p)?.text.get(a..b)).collect();
    assert!(words.contains(&"NEDLE"), "underlined: {words:?}");
    let rev = h.state().session.revision();
    h.state_mut().execute("text.insert", json!({"text": "x"})).unwrap();
    assert!(h.state().session.revision() > rev);
}

#[test]
fn outline_view_drags_a_scene_under_an_act() {
    let mut app = ScriptApp::new(Session::sample());
    app.dialogs = false;
    let mut h = harness(app);
    step(&mut h, 3);
    h.state_mut().execute("structure.add", json!({"title": "One", "before": 0})).unwrap();
    h.state_mut().execute("structure.add", json!({"title": "Two", "before": 2})).unwrap();
    h.state_mut().execute("ui.view.outline", json!({})).unwrap();
    h.state_mut().execute("ui.toggleStoryMap", json!({})).unwrap();
    step(&mut h, 4);
    let rows: Vec<egui::Rect> = h.ctx.data(|d| d.get_temp(scriptcraft_ui_egui::outline::rows_id())).unwrap_or_default();
    assert_eq!(rows.len(), 6, "[One] 0 1 [Two] 2 3");
    let last_heading = h.state().session.script.scenes()[3].heading.clone();
    // Grab the last scene's grip (it is under act two: one level in) and drop it just below [One].
    let grip = egui::pos2(rows[5].left() + 26.0 + 11.0, rows[5].center().y);
    let drop = egui::pos2(grip.x, rows[1].top() + 4.0);
    let ev = |e: egui::Event, h: &mut egui_kittest::Harness<'static, ScriptApp>| h.state_mut().synthetic.push(e);
    ev(egui::Event::PointerMoved(grip), &mut h);
    step(&mut h, 1);
    ev(egui::Event::PointerButton { pos: grip, button: egui::PointerButton::Primary, pressed: true, modifiers: Default::default() }, &mut h);
    step(&mut h, 1);
    for k in 1..=8 {
        ev(egui::Event::PointerMoved(grip + (drop - grip) * (k as f32 / 8.0)), &mut h);
        step(&mut h, 1);
    }
    ev(egui::Event::PointerButton { pos: drop, button: egui::PointerButton::Primary, pressed: false, modifiers: Default::default() }, &mut h);
    step(&mut h, 3);
    let s = &h.state().session.script;
    assert_eq!(s.scenes()[0].heading, last_heading);
    // Act one opens the moved scene; act two still opens scene 2's old neighbour.
    assert_eq!(s.paras[s.scenes()[0].para].structure.first().map(|p| p.title.as_str()), Some("One"));
    assert_eq!(s.structure_count(), 2);
    // The story map and navigator draw with structure.
    h.state_mut().execute("ui.view.page", json!({})).unwrap();
    step(&mut h, 2);
}

#[test]
fn import_from_word_celtx_and_pdf() {
    // Through the host (the browser): the picked file arrives in the inbox and is imported.
    let saved = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let mut app = ScriptApp::new(Session::sample());
    app.dialogs = false;
    let html = br#"<p class="sceneheading">INT. LAMP ROOM - NIGHT</p><p class="character">NELL</p><p class="dialog">Light it.</p>"#;
    app.host = Some(Box::new(MockHost { saved, pick: Some(("lamp.celtx".into(), html.to_vec())) }));
    let mut h = harness(app);
    step(&mut h, 2);
    h.state_mut().execute("ui.import", json!({})).unwrap();
    step(&mut h, 2);
    let st = h.state();
    assert_eq!(st.session.script.paras.len(), 3);
    assert_eq!(st.session.script.paras[2].text, "Light it.");
    assert!(st.session.dirty && st.session.path.is_none());
    // Natively, with a path: a PDF exported by ScriptCraft comes back as the same script.
    let dir = std::env::temp_dir().join(format!("sc-ui-import-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let pdf = dir.join("night.pdf");
    let mut s = Session::sample();
    s.run("file.exportPdf", &json!({"path": pdf})).unwrap();
    let want = s.script.paras.len();
    let mut app = ScriptApp::new(Session::new(Default::default()));
    app.dialogs = false;
    let mut h = harness(app);
    step(&mut h, 2);
    let v = h.state_mut().execute("ui.import", json!({"path": pdf})).unwrap();
    assert_eq!(v["format"], "PDF");
    assert_eq!(h.state().session.script.paras.len(), want);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn russian_language_switch_preserves_script_and_command_ids() {
    let mut app = ScriptApp::new(Session::new(Default::default()));
    app.dialogs = false;
    let original = app.session.script.clone();
    app.execute("ui.language", json!({"language": "ru"})).unwrap();
    assert_eq!(app.prefs.appearance.language, scriptcraft_ui_egui::i18n::Language::Russian);
    assert_eq!(app.session.script, original);
    assert!(app.execute("ui.language", json!({"language": "unknown"})).is_err());
    let mut h = harness(app);
    step(&mut h, 4);
    assert!(h.query_by_label("Файл").is_some());
    assert!(h.query_by_label("File").is_none());
    for (id, params) in [
        ("text.insert", json!({"text": "ИНТ. КУХНЯ — НОЧЬ"})),
        ("text.enter", json!({})),
        ("text.insert", json!({"text": "Ёжик ждёт у окна."})),
        ("ui.view.cards", json!({})),
        ("ui.view.reports", json!({})),
        ("ui.titlePage", json!({})),
        ("ui.elementSettings", json!({})),
    ] {
        h.state_mut().execute(id, params).unwrap();
        step(&mut h, 2);
    }
    assert!(h.state().session.script.paras.iter().any(|p| p.text == "Ёжик ждёт у окна."));
    h.state_mut().execute("ui.language", json!({"language": "en"})).unwrap();
    assert_eq!(h.state().prefs.appearance.language, scriptcraft_ui_egui::i18n::Language::English);
    step(&mut h, 2);
    assert!(h.query_by_label("File").is_some());
    assert!(h.query_by_label("Файл").is_none());
}
