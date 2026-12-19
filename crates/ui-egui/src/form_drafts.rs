//! Unsubmitted edits belong to the local writer, never to Script or its undo history.
use crate::{ScriptApp, annotations::NoteEditor, beatboard::BeatEditor};
use scriptcraft_doc::story::Character;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::path::Path;

const LIMIT: usize = 4 << 20;
#[derive(Clone, Serialize, Deserialize)]
pub(crate) enum Form {
    Idea(BeatEditor),
    Profile { id: String, previous: String, value: Character },
    NewCharacter { name: String, scene: Option<String> },
    Note(NoteEditor),
}

#[derive(Serialize, Deserialize)]
struct Draft {
    project: String,
    episode: Option<String>,
    slot: String,
    form: Form,
}

#[derive(Default)]
pub(crate) struct Local {
    entries: Vec<Draft>,
    project: String,
    episode: String,
    pub changed: bool,
    pub failed: bool,
    pub show: bool,
}

fn project_key(path: Option<&Path>) -> String {
    if let Some(p) = path {
        #[cfg(not(target_arch = "wasm32"))]
        let canonical = p.canonicalize().ok();
        #[cfg(not(target_arch = "wasm32"))]
        let p = canonical.as_deref().unwrap_or(p);
        return format!("file:{}", scriptcraft_engine::project::digest(p.as_os_str().as_encoded_bytes()));
    }
    // Untitled sessions must never borrow another session's drafts.
    scriptcraft_doc::story::new_id().unwrap_or_default()
}

impl Local {
    pub fn new(session: &scriptcraft_engine::Session) -> Self {
        Self {
            project: project_key(session.path.as_deref()),
            episode: session.script.episode_code().unwrap_or_default().into(),
            ..Default::default()
        }
    }
    pub fn switch(&mut self, session: &scriptcraft_engine::Session, replaced: bool, saved_as: bool) {
        if replaced || (saved_as && session.path.is_some()) {
            let next = project_key(session.path.as_deref());
            if saved_as && next != self.project {
                for draft in &mut self.entries {
                    if draft.project == self.project {
                        draft.project.clone_from(&next);
                        self.changed = true;
                    }
                }
            }
            self.project = next;
        }
        self.episode = session.script.episode_code().unwrap_or_default().into();
    }
    fn matches(&self, d: &Draft) -> bool {
        d.project == self.project && d.episode.as_ref().is_none_or(|s| s == &self.episode)
    }
    pub fn pending(&self) -> bool {
        self.entries.iter().any(|d| self.matches(d))
    }
    pub fn any(&self) -> bool {
        !self.entries.is_empty()
    }
    pub fn get(&self, slot: &str) -> Option<&Form> {
        self.entries.iter().rev().find(|d| self.matches(d) && d.slot == slot).map(|d| &d.form)
    }
    pub fn remove(&mut self, slot: &str) {
        if let Some(i) = self.entries.iter().rposition(|d| self.matches(d) && d.slot == slot) {
            self.entries.remove(i);
            self.changed = true;
        }
    }
    pub fn put(&mut self, slot: String, form: Form) {
        self.remove(&slot);
        let shared = matches!(form, Form::Profile { .. } | Form::NewCharacter { scene: None, .. });
        self.entries.push(Draft { project: self.project.clone(), episode: (!shared).then(|| self.episode.clone()), slot, form });
        self.changed = true;
    }
    fn load(&mut self, bytes: &[u8]) {
        if bytes.len() <= LIMIT
            && let Ok(entries) = serde_json::from_slice(bytes)
        {
            self.entries = entries;
        } else {
            self.failed = true;
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    pub fn read(&mut self, dir: &Path) {
        use std::io::Read;
        let mut bytes = Vec::new();
        match std::fs::File::open(dir.join("form-drafts.json")).and_then(|f| f.take(LIMIT as u64 + 1).read_to_end(&mut bytes)) {
            Ok(_) => self.load(&bytes),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(_) => self.failed = true,
        }
    }
}

impl ScriptApp {
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn flush_forms(&mut self) {
        let Some(dir) = &self.state_dir else { return };
        if !self.forms.changed {
            return;
        }
        self.forms.changed = false;
        let result = self.local_form_bytes().and_then(|bytes| {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
            scriptcraft_engine::io::write_bytes(&dir.join("form-drafts.json"), &bytes)
        });
        self.forms.failed = result.is_err();
        if let Err(e) = result {
            self.set_status(format!("Draft could not be stored locally. {e}"));
        }
    }
    pub fn local_form_bytes(&self) -> Result<Vec<u8>, String> {
        let bytes = serde_json::to_vec(&self.forms.entries).map_err(|e| e.to_string())?;
        if bytes.len() > LIMIT {
            return Err("Local drafts are full. Apply or discard older drafts.".into());
        }
        Ok(bytes)
    }
    pub fn take_form_changes(&mut self) -> bool {
        std::mem::take(&mut self.forms.changed)
    }
    pub fn form_store_failed(&mut self, failed: bool) {
        self.forms.failed = failed;
    }
    pub fn local_project_key(&self) -> &str {
        &self.forms.project
    }
    pub fn restore_browser_forms(&mut self, bytes: &[u8], project: Option<String>) {
        if let Some(key) = project.filter(|s| !s.is_empty() && s.len() <= 96) {
            self.forms.project = key;
        }
        self.forms.load(bytes);
    }
}

impl Form {
    fn text(&self) -> String {
        match self {
            Self::Idea(ed) => format!("{}\n{}", ed.title, ed.text),
            Self::Profile { value: c, .. } => format!("{}\n{}\n{}\n{}\n{}", c.name, c.motivation, c.secret, c.belief, c.arc),
            Self::NewCharacter { name, .. } => name.clone(),
            Self::Note(ed) => ed.text.clone(),
        }
    }
}

pub(crate) fn window(app: &mut ScriptApp, ctx: &egui::Context) {
    if !app.forms.show {
        return;
    }
    let mut open = true;
    let mut action = None;
    egui::Window::new("Local drafts").open(&mut open).collapsible(false).vscroll(true).default_width(360.).show(ctx, |ui| {
        ui.label("Only on this device. Apply a draft to include it in your project.");
        if app.forms.failed {
            ui.label("Could not store drafts. Retry or copy the text before closing.");
            if ui.button("Retry local save").clicked() {
                app.forms.changed = true;
            }
        }
        if !app.forms.any() {
            ui.weak("No pending edits.");
        }
        for (i, d) in app.forms.entries.iter().enumerate().rev() {
            ui.push_id(i, |ui| {
                ui.separator();
                let text = d.form.text();
                let matching = app.forms.matches(d);
                let kind = match d.form {
                    Form::Idea(_) => "Idea",
                    Form::NewCharacter { .. } | Form::Profile { .. } => "Character",
                    Form::Note(_) => "Script note",
                };
                ui.strong(format!(
                    "{}  ·  {}",
                    kind,
                    if matching {
                        "Current project"
                    } else if app.forms.project == d.project {
                        d.episode.as_deref().unwrap_or("Other episode")
                    } else {
                        "Other project"
                    }
                ));
                ui.label(crate::chrome::elide(text.trim(), 90));
                ui.horizontal(|ui| {
                    if matching && ui.button("Resume").clicked() {
                        action = Some((i, false));
                    }
                    if ui.button("Copy text").clicked() {
                        ctx.copy_text(text);
                    }
                    if ui.button("Discard").clicked() {
                        action = Some((i, true));
                    }
                });
            });
        }
    });
    app.forms.show = open;
    let Some((i, discard)) = action else { return };
    let Some(entry) = app.forms.entries.get(i) else { return };
    if discard {
        if app.forms.matches(entry) {
            match &entry.form {
                Form::Idea(ed) => app.board.dismiss(ed.id),
                Form::Profile { .. } => {}
                Form::NewCharacter { .. } => app.character_form = None,
                Form::Note(_) => app.note_editor = None,
            }
        }
        app.forms.entries.remove(i);
        app.forms.changed = true;
        app.forms.show = app.forms.any();
        return;
    }
    match entry.form.clone() {
        Form::Idea(mut ed) if ed.matches(app, &entry.slot) && ed.id.is_none_or(|id| app.session.script.board.get(id).is_some()) => {
            app.run("ui.view.beats", json!({}));
            ed.grab = true;
            app.board.editor = Some(ed);
        }
        Form::Profile { id, previous, .. } if app.session.script.story.characters.get(&id).is_some_and(|c| c.name == previous) => {
            crate::studio::show_character(app, &id);
        }
        Form::NewCharacter { name, scene } if scene.as_ref().is_none_or(|id| app.session.script.paras.iter().any(|p| &p.scene_id == id)) => {
            crate::studio::resume_character(app, name, scene)
        }
        Form::Note(mut ed) if ed.slot(app) == entry.slot && app.session.script.para(ed.anchor.para).is_some() => {
            ed.grab = true;
            app.note_editor = Some(ed);
        }
        _ => {
            app.set_status("The original item has changed. Copy the draft text to recover it.");
            return;
        }
    }
    app.forms.show = false;
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;
    use scriptcraft_engine::Session;
    #[test]
    fn drafts_follow_the_project_and_the_right_episode_but_never_the_file() {
        let dir = std::env::temp_dir().join(format!("storycraft-forms-{}", scriptcraft_doc::story::new_id().unwrap()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("sample.storycraft");
        let start = || ScriptApp::new(Session::sample()).with_state_dir(dir.clone());
        let mut app = start();
        app.execute("file.sampleSeries", json!({})).unwrap();
        let code = app.session.script.episode_code().unwrap().to_owned();
        let (id, dev) = app.session.script.story.characters.iter().find(|(_, c)| c.name == "DEV").unwrap();
        let id = id.clone();
        let profile = format!("character:{id}");
        let mut value = dev.clone();
        value.name = "DAV".into();
        app.forms.put(profile.clone(), Form::Profile { id: id.clone(), previous: "DEV".into(), value });
        let idea = crate::beatboard::idea_slot(&app, None);
        let mut edit = BeatEditor::default();
        edit.title = "Rain on the roof".into();
        app.forms.put(idea.clone(), Form::Idea(edit));
        app.execute("ui.saveAs", json!({"path":file})).unwrap();
        app.execute("ui.autoSave", json!({"on":true})).unwrap();
        app.execute("series.open", json!({"code":"S01E06"})).unwrap();
        assert!(app.forms.get(&idea).is_none());
        assert!(app.forms.get(&profile).is_some());
        app.execute("series.open", json!({"code":code})).unwrap();
        app.execute("ui.save", json!({})).unwrap();
        app.on_exit();

        let mut clean = ScriptApp::new(Session::sample());
        clean.execute("file.open", json!({"path":file})).unwrap();
        assert!(!clean.forms.pending());
        assert_eq!(clean.session.script.story.characters[&id].name, "DEV");
        assert!(!clean.session.script.board.beats.iter().any(|b| b.title == "Rain on the roof"));

        let mut restored = start();
        assert!(!restored.forms.pending());
        restored.execute("file.open", json!({"path":file})).unwrap();
        assert!(matches!(restored.forms.get(&profile),Some(Form::Profile{value,..}) if value.name=="DAV"));
        crate::beatboard::edit(&mut restored, None, (0., 0.));
        assert_eq!(restored.board.editor.as_ref().unwrap().title, "Rain on the roof");
        restored.forms.remove(&profile);
        assert!(restored.forms.get(&idea).is_some());
        assert_eq!(restored.session.script.story.characters[&id].name, "DEV");
        restored.execute("file.new", json!({})).unwrap();
        assert!(!restored.forms.pending());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
