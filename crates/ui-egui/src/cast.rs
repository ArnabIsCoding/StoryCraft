//! Shared desktop/browser controls. Edits go through undoable engine commands.
use crate::ScriptApp;
use egui::{ComboBox, Ui};
use scriptcraft_doc::{
    Template,
    cast::{Front, Purpose, Role},
    voices::character_key,
};
use serde_json::json;
use std::collections::BTreeSet;

#[derive(Default)]
pub struct Panel {
    pub open: bool,
    pub preview: bool,
    pub credits: bool,
    pub name: String,
}

pub fn dialog(app: &mut ScriptApp, ctx: &egui::Context) {
    if !app.cast.open {
        return;
    }
    let mut open = true;
    egui::Window::new("Cast & Credits")
        .open(&mut open)
        .collapsible(false)
        .default_size(egui::vec2(465., 550.))
        .default_pos(egui::pos2(70., 90.))
        .vscroll(true)
        .max_height((ctx.content_rect().height() - 155.).max(180.))
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.selectable_value(&mut app.cast.credits, false, "Formatting");
                ui.selectable_value(&mut app.cast.credits, true, "Characters");
            });
            ui.separator();
            if app.cast.credits {
                credits(app, ui);
            } else {
                format_options(app, ui);
            }
        });
    app.cast.open &= open;
}

fn choice(ui: &mut Ui, label: &str, value: &mut Option<bool>, auto: bool) {
    ui.horizontal_wrapped(|ui| {
        ui.label(label);
        ui.selectable_value(value, None, if auto { "Auto · On" } else { "Auto · Off" });
        ui.selectable_value(value, Some(true), "On");
        ui.selectable_value(value, Some(false), "Off");
    });
}

fn field(ui: &mut Ui, label: &str, text: &mut String, limit: usize) {
    ui.horizontal(|ui| {
        let id = ui.allocate_ui(egui::vec2(98., 22.), |ui| ui.label(label)).inner.id;
        ui.add(egui::TextEdit::singleline(text).desired_width(ui.available_width()).char_limit(limit)).labelled_by(id);
    });
    if text.len() > limit {
        let mut end = limit;
        while end > 0 && !text.is_char_boundary(end) {
            end -= 1;
        }
        text.truncate(end);
    }
}

fn format_options(app: &mut ScriptApp, ui: &mut Ui) {
    let st = &app.session.script.settings;
    let mut next = st.cast.clone();
    let detected = Template::detect(st);
    ui.add_space(5.);
    ComboBox::from_label("Script type")
        .width(216.)
        .selected_text(next.script_type.map_or_else(|| detected.map_or("Custom", Template::name), Template::name))
        .show_ui(ui, |ui| {
            for t in Template::ALL {
                ui.selectable_value(&mut next.script_type, Some(t), t.name());
            }
        })
        .response
        .on_hover_text("Change cast formatting only. To change script margins and spacing use Format → Template Formatting.");
    if next.script_type.is_none() && !next.scene_lists() && next.page() == Front::Off {
        ui.horizontal_wrapped(|ui| {
            ui.weak("Original pagination preserved.");
            if let Some(t) = detected
                && ui.button("Use template defaults").clicked()
            {
                next.script_type = Some(t);
            }
        });
    }
    ui.horizontal_wrapped(|ui| {
        ui.label("Draft");
        ui.selectable_value(&mut next.purpose, Purpose::Writing, "Writing draft");
        ui.selectable_value(&mut next.purpose, Purpose::Production, "Production draft");
    });
    if next != st.cast && next.script_type.is_none() {
        next.script_type = detected;
    }
    ui.add_space(5.);
    let mut preview = false;
    ui.group(|ui| {
        ui.set_width(ui.available_width());
        ui.strong("In the script");
        if next.scene_lists() {
            ui.label("Character names appear below each scene heading.");
            ui.weak("These lines can move page breaks. Scene numbers and runtime stay the same.");
        } else if next.introductions() {
            ui.label("Introduce characters in action. Review suggestions in Characters.");
        } else {
            ui.label("Scenes print without cast lines.");
        }
        match next.page() {
            Front::Characters => ui.label("A Cast of Characters page precedes the script."),
            Front::Production => ui.label("A production cast page precedes the script."),
            _ => ui.label("No separate cast page."),
        };
        if next.page() != Front::Off {
            ui.weak("Cast pages are unnumbered and excluded from runtime.");
            preview = ui.button("Show cast page").clicked();
        }
    });
    if next.page() == Front::Characters {
        ui.vertical(|ui| {
            field(ui, "Setting", &mut next.setting, 600);
            field(ui, "Time", &mut next.time, 600);
        });
    }
    ui.add_space(5.);
    ui.collapsing("Customize cast formatting", |ui| {
        let pages =
            [(Front::Auto, "Automatic"), (Front::Off, "None"), (Front::Characters, "Cast of Characters"), (Front::Production, "Production cast")];
        ComboBox::from_label("Cast page")
            .width(190.)
            .selected_text(pages.iter().find(|(f, _)| *f == next.front).map_or("Automatic", |(_, name)| *name))
            .show_ui(ui, |ui| {
                for (mode, name) in pages {
                    ui.selectable_value(&mut next.front, mode, name);
                }
            });
        choice(ui, "Scene cast", &mut next.per_scene, next.script_type == Some(Template::TvMultiCamera));
        if next.page() != Front::Off {
            let production = next.page() == Front::Production;
            choice(ui, "Actor credits", &mut next.actors, production);
            choice(ui, "Descriptions", &mut next.descriptions, !production);
            if production {
                ui.checkbox(&mut next.group, "Group by role");
            }
        }
        if ui.button("Restore automatic formatting").clicked() {
            next.front = Front::Auto;
            next.per_scene = None;
            next.actors = None;
            next.descriptions = None;
            next.group = true;
            next.script_type = next.script_type.or(detected);
        }
    });
    if next != st.cast {
        let mut patch = json!(next);
        if let Some(fields) = patch.as_object_mut() {
            fields.remove("members");
        }
        app.run("cast.set", patch);
    }
    if preview {
        app.run("ui.castPreview", json!({}));
    }
}

fn credits(app: &mut ScriptApp, ui: &mut Ui) {
    let doc = &app.session.script;
    let names: BTreeSet<_> = doc
        .story
        .characters
        .values()
        .map(|c| character_key(&c.name))
        .chain(doc.paras.iter().filter(|p| p.element == scriptcraft_doc::Element::Character).map(|p| character_key(&p.text)))
        .filter(|s| !s.is_empty())
        .collect();
    if !names.contains(&app.cast.name) {
        app.cast.name = names.first().cloned().unwrap_or_default();
    }
    let mut new = false;
    ui.horizontal_wrapped(|ui| {
        if !names.is_empty() {
            ComboBox::from_id_salt("cast-member").selected_text(&app.cast.name).width(230.).show_ui(ui, |ui| {
                for name in &names {
                    ui.selectable_value(&mut app.cast.name, name.clone(), name);
                }
            });
        }
        new = ui.button("+ New character").clicked();
    });
    if new {
        crate::studio::new_character(app, None);
        return;
    }
    if names.is_empty() {
        ui.label("Write a character cue or add a role here to get started.");
        return;
    }
    let name = app.cast.name.clone();
    let profile = doc.story.characters.iter().find(|(_, c)| character_key(&c.name) == name);
    let original = profile.map(|(_, c)| c.credit.clone()).unwrap_or_default();
    let mut credit = original.clone();
    let member = profile.and_then(|(id, _)| doc.settings.cast.members.get(id)).copied();
    let mut include = member;
    let mut caps = false;
    let mut jump = None;
    ui.push_id(&name, |ui| {
        if doc.settings.cast.introductions() {
            let intro = scriptcraft_engine::cmd::cast::introduction(doc, &name);
            ui.horizontal_wrapped(|ui| {
                if intro.missing() && ui.link("Speaks before a matching introduction").clicked() {
                    jump = intro.cue;
                }
                if let Some((pos, _)) = intro.mention
                    && ui.link("Show first mention").clicked()
                {
                    jump = Some(pos.para);
                }
                if intro.capitalize {
                    caps = ui.button("Capitalize name").clicked();
                }
            });
            if (!intro.age.is_empty() && credit.age.is_empty()) || (!intro.description.is_empty() && credit.description.is_empty()) {
                ui.horizontal_wrapped(|ui| {
                    ui.weak(format!(
                        "From action  {}",
                        [intro.age.as_str(), &intro.description].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · ")
                    ));
                    if ui.button("Use details").clicked() {
                        if credit.age.is_empty() {
                            credit.age = intro.age;
                        }
                        if credit.description.is_empty() {
                            credit.description = intro.description;
                        }
                    }
                });
            }
        }
        ui.add_space(6.);
        ui.strong("Public cast details");
        ui.weak("Shared across episodes. Private character notes stay off cast pages.");
        ui.vertical(|ui| {
            field(ui, "Actor", &mut credit.actor, 160);
            field(ui, "Age", &mut credit.age, 40);
            field(ui, "Gender", &mut credit.gender, 80);
            field(ui, "Description", &mut credit.description, 600);
            field(ui, "Casting needs", &mut credit.requirements, 300);
        });
        egui::Grid::new("billing").spacing([12., 7.]).show(ui, |ui| {
            ui.label("Role");
            ComboBox::from_id_salt("cast-group").selected_text(credit.role.label()).show_ui(ui, |ui| {
                for r in [Role::Regular, Role::Recurring, Role::Guest, Role::Other] {
                    ui.selectable_value(&mut credit.role, r, r.label());
                }
            });
            ui.end_row();
            ui.label("Billing order");
            ui.horizontal(|ui| {
                ui.add(egui::DragValue::new(&mut credit.order));
                ui.weak("0 follows first appearance");
            });
            ui.end_row();
        });
        ui.separator();
        ui.horizontal_wrapped(|ui| {
            ui.label("On this cast page");
            ui.selectable_value(&mut include, None, "Automatic");
            ui.selectable_value(&mut include, Some(true), "Include");
            ui.selectable_value(&mut include, Some(false), "Hide");
        });
        ui.weak("Automatic includes speaking roles and assigned silent roles in this script.");
    });
    if credit != original || member != include {
        app.run("cast.credit", json!({"name":name,"credit":credit,"include":include}));
    }
    if caps {
        app.run("cast.capitalize", json!({"name":name}));
    }
    if let Some(i) = jump {
        app.run("caret.set", json!({"para":i}));
        app.canvas.scroll_to_caret = true;
    }
}
