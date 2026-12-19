//! Automatic writes use the same atomic file writer as Save. Never queue stale snapshots.
use crate::{ScriptApp, persist};
use scriptcraft_engine::io::{self, Format};
use std::{path::PathBuf, thread::JoinHandle, time::Duration};

#[derive(Default)]
pub(super) struct AutoSave {
    due: Option<(u64, f64)>,
    write: Option<(PathBuf, u64, JoinHandle<Result<(), String>>)>,
    backup: Option<(PathBuf, f64)>,
    pub retry: Option<&'static str>,
}

impl ScriptApp {
    pub(super) fn saving(&self) -> bool {
        self.auto_save.write.is_some()
    }

    // Manual saves, project changes and exit must not race an older write to the same path.
    pub(super) fn finish_write(&mut self) {
        let Some((path, revision, worker)) = self.auto_save.write.take() else { return };
        let result = worker.join().unwrap_or_else(|_| Err("Save worker stopped".into()));
        if self.session.path.as_ref() != Some(&path) {
            return;
        }
        match result {
            Ok(()) => {
                self.auto_save.retry = None;
                if self.session.revision() == revision {
                    self.session.dirty = false;
                    self.after_file("file.save");
                }
            }
            Err(e) => {
                self.auto_save.backup = None;
                self.auto_save.retry = Some("ui.save");
                self.set_status(format!("Auto Save failed. {e}"));
            }
        }
    }

    pub(super) fn tick_save(&mut self, ctx: &egui::Context, now: f64) {
        if let Some((_, _, worker)) = &self.auto_save.write {
            if !worker.is_finished() {
                ctx.request_repaint_after(Duration::from_millis(100));
                return;
            }
            self.finish_write();
        }
        let Some(path) = self.session.path.as_deref().filter(|p| Format::of(p) == Some(Format::StoryCraft)) else {
            self.auto_save.due = None;
            return;
        };
        if !self.prefs.files.auto_save
            || self.host.is_some()
            || !self.session.dirty
            || self.recovery_offer.is_some()
            || self.confirm_close
            || self.confirm_replace.is_some()
            || self.auto_save.retry.is_some()
        {
            self.auto_save.due = None;
            return;
        }
        let revision = self.session.revision();
        let due = match self.auto_save.due {
            Some((r, t)) if r == revision => t,
            _ => {
                self.auto_save.due = Some((revision, now + 2.));
                now + 2.
            }
        };
        if now < due {
            ctx.request_repaint_after(Duration::from_secs_f64((due - now).min(2.)));
            return;
        }
        self.auto_save.due = None;
        let dest = path.to_owned();
        let backup = self.auto_save.backup.as_ref().is_none_or(|(p, t)| p != path || now - t >= 60.);
        let dir = self.state_dir.clone().filter(|_| backup);
        let keep = self.prefs.files.backups_kept;
        let doc = self.session.script.clone();
        let worker = std::thread::Builder::new().name("storycraft-save".into()).spawn(move || {
            if let Some(dir) = dir {
                persist::backup(&dir, &dest, keep).map_err(|e| format!("Backup failed. {e}"))?;
            }
            io::write(&doc, &dest).map(|_| ())
        });
        match worker {
            Ok(job) => {
                if backup {
                    self.auto_save.backup = Some((path.to_owned(), now));
                }
                self.auto_save.write = Some((path.to_owned(), revision, job));
                ctx.request_repaint_after(Duration::from_millis(100));
            }
            Err(e) => {
                self.auto_save.retry = Some("ui.save");
                self.set_status(format!("Auto Save failed. {e}"));
            }
        }
    }

    pub(super) fn reset_write(&mut self) {
        self.auto_save.due = None;
        self.auto_save.retry = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use scriptcraft_engine::Session;
    use serde_json::json;

    #[test]
    fn auto_save_tracks_revisions_and_retains_the_previous_project() {
        let dir = std::env::temp_dir().join(format!("storycraft-auto-{}", scriptcraft_doc::story::new_id().unwrap()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("draft.storycraft");
        let start = || ScriptApp::new(Session::sample()).with_state_dir(dir.clone());
        let mut app = start();
        let ctx = egui::Context::default();
        let edit = |app: &mut ScriptApp| {
            app.execute("text.insert", json!({"text":"More. "})).unwrap();
        };
        app.execute("ui.saveAs", json!({"path":file})).unwrap();
        let old = std::fs::read(&file).unwrap();
        edit(&mut app);
        app.tick_save(&ctx, 0.);
        app.tick_save(&ctx, 4.);
        assert!(!app.saving() && app.session.dirty);
        app.execute("ui.autoSave", json!({"on":true})).unwrap();
        app.tick_save(&ctx, 5.);
        app.execute("ui.autoSave", json!({"on":false})).unwrap();
        app.tick_save(&ctx, 9.);
        assert!(!app.saving());
        assert_eq!(std::fs::read(&file).unwrap(), old);
        app.execute("ui.autoSave", json!({"on":true})).unwrap();
        app.tick_save(&ctx, 10.);
        app.tick_save(&ctx, 13.);
        assert!(app.saving());
        edit(&mut app);
        app.finish_write();
        assert!(app.session.dirty);
        app.tick_save(&ctx, 14.);
        app.tick_save(&ctx, 17.);
        app.finish_write();
        assert!(!app.session.dirty);
        assert_eq!(io::read(&file).unwrap().paras, app.session.script.paras);
        let backups: Vec<_> = std::fs::read_dir(dir.join(persist::BACKUPS)).unwrap().flatten().collect();
        assert_eq!(backups.len(), 1);
        assert_eq!(std::fs::read(backups[0].path()).unwrap(), old);
        edit(&mut app);
        app.session.path = Some(file.join("blocked.storycraft"));
        app.tick_save(&ctx, 18.);
        app.tick_save(&ctx, 21.);
        app.finish_write();
        assert!(app.auto_save.retry == Some("ui.save") && app.session.dirty);
        app.execute("ui.saveAs", json!({"path":file})).unwrap();
        assert!(app.auto_save.retry.is_none() && !app.session.dirty);
        app.on_exit();
        let mut again = start();
        assert!(again.prefs.files.auto_save);
        again.execute("ui.autoSave", json!({"on":false})).unwrap();
        again.on_exit();
        assert!(!start().prefs.files.auto_save);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
