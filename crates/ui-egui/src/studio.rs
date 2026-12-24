use std::collections::BTreeMap;

use egui::{Color32, RichText, Ui, vec2};
use scriptcraft_doc::story::{Character, EMOTIONS, Fact, FactEvent, Relationship};
use serde_json::{Value, json};

use crate::{ScriptApp, View, split};

#[derive(Default)]
pub struct Studio {
    pub focus: bool,
    last_caret: Option<usize>,
    follow_card: bool,
    pub typewriter: bool,
    pub asset_target: Option<Value>,
    scene: String,
    chronology: bool,
    zoom: f32,
    pub(crate) colour: usize,
    pub(crate) show_colour: bool,
    overlay: usize,
    draw_emotion: Option<usize>,
    stroke: BTreeMap<String, u8>,
    stroke_previous: Option<egui::Pos2>,
    garden: bool,
    isolate: String,
    branch_name: String,
    branch_scene: bool,
    compare: Option<Value>,
    character: String,
    relation_to: String,
    relation: String,
    fact_character: String,
    fact_event: usize,
    fact_subject: String,
    frame: usize,
    playing_since: Option<f64>,
    narrated_scene: String,
    audio_shot: String,
    mood_pan: egui::Vec2,
    mood_zoom: f32,
    reference_card: String,
    ref_kind: usize,
    ref_target: String,
    palette_name: String,
    swatch: [u8; 3],
    payoff_scene: String,
    milestone: String,
    relation_positions: BTreeMap<String, egui::Vec2>,
    history_revision: String,
    history_scene_offset: usize,
    track_draft: (String, String),
}

pub(crate) struct CharacterForm {
    name: String,
    scene: Option<String>,
    error: Option<String>,
    focus: bool,
}

pub(crate) fn new_character(app: &mut ScriptApp, scene: Option<String>) {
    let name = match app.forms.get(&format!("new-character:{scene:?}")) {
        Some(crate::form_drafts::Form::NewCharacter { name, .. }) => name.clone(),
        _ => String::new(),
    };
    resume_character(app, name, scene);
}

pub(crate) fn resume_character(app: &mut ScriptApp, name: String, scene: Option<String>) {
    app.character_form = Some(CharacterForm { name, scene, error: None, focus: true });
}

pub(crate) fn show_character(app: &mut ScriptApp, id: &str) {
    app.studio.character = id.into();
    app.run("ui.view.characters", json!({}));
}

pub(crate) fn character_dialog(app: &mut ScriptApp, ctx: &egui::Context) {
    use scriptcraft_doc::voices::character_key;
    let Some(mut form) = app.character_form.take() else { return };
    let slot = format!("new-character:{:?}", form.scene);
    let mut save = false;
    let mut cancel = false;
    let dialog = egui::Modal::new(egui::Id::new("new-character-dialog")).show(ctx, |ui| {
        ui.set_min_width(320.);
        ui.heading("New character");
        ui.add_space(10.);
        let label = ui.label("Character name");
        let input = ui.add(egui::TextEdit::singleline(&mut form.name).desired_width(320.).hint_text("e.g. Mira Sen")).labelled_by(label.id);
        if std::mem::take(&mut form.focus) {
            input.request_focus();
        }
        if input.changed() {
            form.error = None;
            if form.name.is_empty() {
                app.forms.remove(&slot);
            } else {
                app.forms.put(slot.clone(), crate::form_drafts::Form::NewCharacter { name: form.name.clone(), scene: form.scene.clone() });
            }
        }
        let name = scriptcraft_doc::sanitize(&form.name);
        let key = character_key(name.trim());
        let validation = if key.is_empty() {
            Some("Enter a character name.")
        } else if name.trim().len() > 120 {
            Some("Use a name of up to 120 bytes.")
        } else if app.session.script.story.characters.values().any(|c| character_key(&c.name) == key) {
            Some("A character with this name already exists.")
        } else {
            None
        };
        if let Some(error) = form.error.as_deref().or_else(|| validation.filter(|_| !form.name.is_empty())) {
            ui.colored_label(Color32::from_rgb(235, 120, 120), error);
        }
        if let Some(scene) = &form.scene
            && let Some(heading) = app.session.script.paras.iter().find(|p| &p.scene_id == scene)
        {
            ui.weak(format!("Also add to the cast of {}", heading.text));
        }
        ui.add_space(12.);
        let enter = input.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        if enter && validation.is_some() {
            input.request_focus();
        }
        ui.horizontal(|ui| {
            cancel = ui.button("Cancel").clicked();
            save = ui.add_enabled(validation.is_none(), egui::Button::new("Add character")).clicked() || (validation.is_none() && enter);
        });
    });
    if cancel {
        app.forms.remove(&slot);
    }
    if cancel || dialog.should_close() {
        return;
    }
    if save {
        match app.execute("story.character", json!({"character":{"name":form.name},"scene":form.scene})) {
            Ok(result) => {
                app.studio.character = value(&result, "id").into();
                if app.cast.open {
                    app.cast.name = character_key(&form.name);
                    app.cast.credits = true;
                }
                app.forms.remove(&slot);
                app.set_status(format!("Added {}", form.name.trim()));
                return;
            }
            Err(error) => form.error = Some(error.to_string()),
        }
    }
    app.character_form = Some(form);
}

pub(crate) fn scene_cast(app: &mut ScriptApp, ui: &mut Ui, scene: &scriptcraft_doc::Scene) {
    use scriptcraft_doc::voices::character_key;
    let doc = &app.session.script;
    let Some(id) = doc.paras.get(scene.para).map(|p| p.scene_id.clone()).filter(|id| !id.is_empty()) else { return };
    let speakers = scriptcraft_engine::reports::speaking_cast(doc, scene);
    let mut plan = doc.story.scenes.get(&id).cloned().unwrap_or_default();
    let mut roster: Vec<_> = doc.story.characters.iter().map(|(id, c)| (id.clone(), c.name.clone())).collect();
    roster.sort_by_key(|(_, name)| name.to_lowercase());
    let speaking = |name: &str| speakers.iter().any(|speaker| character_key(speaker) == character_key(name));
    let mut changed = false;
    ui.horizontal_wrapped(|ui| {
        ui.label(crate::theme::label("Scene cast", 13.));
        ui.menu_button("+ Add cast", |ui| {
            ui.set_min_width(180.);
            let mut eligible = false;
            egui::ScrollArea::vertical().max_height(240.).show(ui, |ui| {
                for (key, name) in &roster {
                    if !speaking(name) && !plan.silent.contains(key) {
                        eligible = true;
                        if ui.button(name).clicked() {
                            plan.silent.insert(key.clone());
                            changed = true;
                            ui.close();
                        }
                    }
                }
                if !eligible {
                    ui.weak("No other characters available.");
                }
            });
            ui.separator();
            if ui.button("New character…").clicked() {
                new_character(app, Some(id.clone()));
                ui.close();
            }
        });
    });
    for name in &speakers {
        ui.horizontal_wrapped(|ui| {
            ui.label(name);
            ui.weak("Speaking");
        });
    }
    for (key, name) in &roster {
        if plan.silent.contains(key) && !speaking(name) {
            ui.horizontal_wrapped(|ui| {
                ui.label(name);
                ui.weak("Non-speaking");
                if ui.small_button("Remove").on_hover_text(format!("Remove {name} from this scene")).clicked() {
                    plan.silent.remove(key);
                    changed = true;
                }
            });
        }
    }
    if speakers.is_empty() && plan.silent.is_empty() {
        ui.weak("No characters in this scene yet.");
    }
    if changed {
        app.run("story.plan", json!({"scene": id, "plan": plan}));
    }
}

const COLOURS: [(&str, [u8; 3]); 6] = [
    ("Main storyline", [112, 104, 246]),
    ("Relationships", [222, 84, 151]),
    ("Conflict", [207, 72, 78]),
    ("Mystery", [215, 163, 56]),
    ("Growth", [29, 155, 143]),
    ("Unassigned", [132, 140, 151]),
];

pub fn options(app: &mut ScriptApp, ui: &mut Ui) {
    ui.toggle_value(&mut app.studio.focus, "Imperfect draft");
    if !app.studio.focus {
        ui.menu_button("Scene colours", |ui| {
            ui.checkbox(&mut app.studio.show_colour, "Show across workspaces");
            for (i, label) in ["Storylines", "Characters", "Emotions", "Revisions"].into_iter().enumerate() {
                if ui.selectable_value(&mut app.studio.colour, i, label).clicked() {
                    app.studio.show_colour = true;
                    ui.close();
                }
            }
        });
    }
    if app.view == View::Page && ui.toggle_value(&mut app.studio.typewriter, "Typewriter").changed() {
        app.canvas.scroll_to_caret = true;
    }
    if app.studio.focus && ui.button("Save").clicked() {
        app.run("ui.save", json!({}));
    }
    #[cfg(not(target_arch = "wasm32"))]
    if app.control.is_some() {
        ui.toggle_value(&mut app.automation_enabled, "Allow agents");
    }
    #[cfg(not(target_arch = "wasm32"))]
        ui.menu_button("Automation settings", |ui| {
            let prefs = &mut app.prefs.automation;
            ui.checkbox(&mut prefs.enabled, "Start MCP control on launch");
            ui.add(egui::DragValue::new(&mut prefs.port).range(1..=65535).prefix("Loopback port "));
            ui.add(egui::TextEdit::singleline(&mut prefs.read_root).hint_text("MCP allowed read folder"));
            ui.add(egui::TextEdit::singleline(&mut prefs.write_root).hint_text("MCP allowed write folder"));
            if !prefs.read_root.trim().is_empty() && !prefs.write_root.trim().is_empty() && ui.button("Copy MCP configuration").clicked() {
                let args = json!({"mcpServers": {"storycraft": {"command": "storycraft-cli", "args": [
                    "mcp", "--connect", format!("127.0.0.1:{}", prefs.port), "--automation-read-root", prefs.read_root, "--automation-write-root", prefs.write_root
                ]}}});
                ui.ctx().copy_text(serde_json::to_string_pretty(&args).unwrap_or_default());
            }
            ui.small("Restart to apply control startup settings.");
        });
}
pub fn import_dialog(app: &mut ScriptApp, ui: &mut Ui) {
    if let Some(import) = app.optimized_image.take() {
        let mut choice = None;
        let mut open = true;
        egui::Window::new("Import image").open(&mut open).show(ui.ctx(), |ui| {
            ui.label(&import.name);
            if ui.button(format!("Use original · {:.1} KiB", import.original.len() as f64 / 1024.0)).clicked() {
                choice = Some(false);
            }
            if ui.button(format!("Use smaller PNG · {:.1} KiB", import.smaller.len() as f64 / 1024.0)).clicked() {
                choice = Some(true);
            }
        });
        if let Some(small) = choice {
            let (name, bytes) = if small {
                (format!("{}.png", import.name.rsplit_once('.').map_or(import.name.as_str(), |(stem, _)| stem)), import.smaller)
            } else {
                (import.name, import.original)
            };
            attach(app, import.params, name, bytes);
        } else if open {
            app.optimized_image = Some(import);
        }
    }
}

pub fn show(app: &mut ScriptApp, ui: &mut Ui, view: View) {
    let mut state = std::mem::take(&mut app.studio);
    let index = app.session.sel.focus.para;
    if state.last_caret != Some(index) {
        state.last_caret = Some(index);
        if let Some(h) = app.session.script.paras.get(..=index).and_then(|ps| ps.iter().rev().find(|p| !p.scene_id.is_empty())) {
            state.scene.clone_from(&h.scene_id);
            state.follow_card = true;
            if view == View::Preview
                && let Some(c) = scriptcraft_engine::animatic::timeline(&app.session.script).iter().find(|c| c.shot.scene == state.scene)
            {
                state.frame = c.start as usize;
            }
        }
    }
    if view == View::Characters && !app.session.script.story.characters.contains_key(&state.character) {
        state.character = app
            .session
            .script
            .story
            .characters
            .iter()
            .min_by_key(|(_, c)| (c.references.is_empty(), std::cmp::Reverse(c.motivation.len()), &c.name))
            .map(|(id, _)| id.clone())
            .unwrap_or_default();
    }
    let prior_scene = state.scene.clone();
    if ui.available_width() > 870. {
        sidebars(app, ui, &mut state, view);
    }
    egui::ScrollArea::both().id_salt(view.id()).auto_shrink([false, false]).show(ui, |ui| {
        egui::Frame::new().inner_margin(18).show(ui, |ui| match view {
            View::Story => story(app, ui, &mut state),
            View::Characters => characters(app, ui, &mut state),
            View::Moodboard => moodboard(app, ui, &mut state),
            View::Preview => preview(app, ui, &mut state),
            _ => {}
        });
    });
    if matches!(view, View::Story | View::Preview)
        && state.scene != prior_scene
        && let Some(sc) =
            app.session.script.scenes().into_iter().find(|sc| app.session.script.para(sc.para).is_some_and(|h| h.scene_id == state.scene))
    {
        if app.session.script.scene_of(app.session.sel.focus.para) != Some(sc.index) {
            app.run("scene.goto", json!({"index":sc.index}));
        }
        state.follow_card = true;
    }
    app.studio = state;
}

fn scene_rows(app: &mut ScriptApp) -> Vec<Value> {
    app.session.run("story.scenes", &json!({})).ok().and_then(|v| v.as_array().cloned()).unwrap_or_default()
}

fn value<'a>(row: &'a Value, key: &str) -> &'a str {
    row.get(key).and_then(Value::as_str).unwrap_or_default()
}

pub(crate) fn scene_mark(script: &scriptcraft_doc::Script, heading: usize, mode: usize) -> Option<(Color32, &'static str)> {
    let p = script.paras.get(heading)?;
    let plan = script.story.scenes.get(&p.scene_id);
    let (index, chosen) = match mode {
        1 => {
            let cast = script
                .paras
                .get(heading + 1..)?
                .iter()
                .take_while(|p| p.element != scriptcraft_doc::Element::SceneHeading)
                .find(|p| p.element == scriptcraft_doc::Element::Character)?;
            (story_colour_index(&scriptcraft_doc::voices::character_key(&cast.text)), None)
        }
        2 => (plan?.emotions.iter().enumerate().filter(|(_, n)| **n > 0).max_by_key(|(_, n)| *n)?.0, None),
        3 => {
            let level = script
                .paras
                .get(heading..)?
                .iter()
                .skip(1)
                .take_while(|p| p.element != scriptcraft_doc::Element::SceneHeading)
                .flat_map(|p| &p.revs)
                .map(|r| r.level)
                .chain(p.revs.iter().map(|r| r.level))
                .max()?;
            (level as usize % COLOURS.len(), script.settings.revision.set(level).map(|r| r.color))
        }
        _ => {
            let track = plan?.tracks().next()?;
            (story_colour_index(track), script.story.storylines.get(track).copied())
        }
    };
    let [r, g, b] = chosen.unwrap_or(COLOURS[index].1);
    Some((Color32::from_rgb(r, g, b), ["●", "■", "▲", "◆", "○", "□"][index]))
}

fn story_colour_index(label: &str) -> usize {
    label.bytes().fold(0usize, |hash, b| hash.wrapping_mul(31).wrapping_add(usize::from(b))) % COLOURS.len()
}

fn scene_picker(app: &ScriptApp, ui: &mut Ui, state: &mut Studio, rows: &[Value]) {
    let selected = &mut state.scene;
    if !rows.iter().any(|row| value(row, "id") == selected) {
        *selected = rows.first().map_or("", |v| value(v, "id")).to_owned();
    }
    let row = rows.iter().find(|v| value(v, "id") == selected);
    let title = row.map_or("", |v| value(v, "heading"));
    if state.show_colour
        && let Some(para) = row.and_then(|r| r["paragraph"].as_u64())
        && let Some((colour, mark)) = scene_mark(&app.session.script, para as usize, state.colour)
    {
        ui.colored_label(colour, mark);
    }
    egui::ComboBox::from_id_salt("studio-scene").selected_text(if title.is_empty() { "Choose a scene" } else { title }).show_ui(ui, |ui| {
        for row in rows {
            let id = value(row, "id");
            let label = value(row, "heading");
            ui.selectable_value(selected, id.to_owned(), if label.is_empty() { "Untitled scene" } else { label });
        }
    });
}

fn goto(app: &mut ScriptApp, row: &Value) {
    if let Some(index) = row["index"].as_u64() {
        app.run("scene.goto", json!({"index": index}));
        split::show_page(app);
    }
}

fn story(app: &mut ScriptApp, ui: &mut Ui, state: &mut Studio) {
    let mut rows = scene_rows(app);
    ui.horizontal_wrapped(|ui| {
        ui.heading("Story");
        ui.separator();
        if ui.button("Scene cards").clicked() {
            split::set_view(app, View::Cards);
        }
        if ui.button("Outline").clicked() {
            split::set_view(app, View::Outline);
        }
        ui.toggle_value(&mut state.chronology, "Chronological order");
        ui.toggle_value(&mut state.garden, "Writing garden");
        if ui.button("Scene roulette").clicked() {
            let unfinished: Vec<_> = rows.iter().filter(|r| r["plan"]["unfinished"].as_bool() == Some(true)).collect();
            let random = scriptcraft_doc::story::new_id().ok().and_then(|id| usize::from_str_radix(id.get(..4)?, 16).ok()).unwrap_or(0);
            if let Some(row) = unfinished.get(random.checked_rem(unfinished.len()).unwrap_or(0)) {
                goto(app, row);
            } else {
                app.set_status("Mark a scene as unfinished to use scene roulette");
            }
        }
    });
    scene_cards(app, ui, state);
    ui.add_space(14.);
    ui.separator();
    ui.heading("Storylines");
    let tracks: std::collections::BTreeSet<_> = app.session.script.story.scenes.values().flat_map(|p| p.tracks().map(str::to_owned)).collect();
    let cell = ((ui.available_width() - 150.) / rows.len().max(1) as f32).clamp(38., 86.);
    egui::ScrollArea::horizontal().id_salt("scene storylines").show(ui, |ui| {
        ui.spacing_mut().item_spacing.x = 5.;
        ui.horizontal(|ui| {
            ui.add_space(145.);
            for (i, row) in rows.iter().enumerate() {
                if ui.add_sized([cell - 5., 25.], egui::Button::selectable(state.scene == value(row, "id"), format!("{:02}", i + 1))).clicked() {
                    state.scene = value(row, "id").into();
                }
            }
        });
        for (lane, track) in tracks.iter().enumerate() {
            let [r, g, b] = app.session.script.story.storylines.get(track).copied().unwrap_or(COLOURS[lane % COLOURS.len()].1);
            let color = Color32::from_rgb(r, g, b);
            ui.horizontal(|ui| {
                let (label, _) = ui.allocate_exact_size(vec2(140., 34.), egui::Sense::hover());
                ui.painter().circle_filled(label.left_center() + vec2(5., 0.), 4., color);
                ui.painter().text(
                    label.left_center() + vec2(19., 0.),
                    egui::Align2::LEFT_CENTER,
                    crate::chrome::elide(track, 18),
                    crate::theme::semibold(13.),
                    app.tokens().text,
                );
                for row in &rows {
                    let id = value(row, "id");
                    let active = app.session.script.story.scenes.get(id).is_some_and(|p| p.tracks().any(|n| n == track));
                    let (r, response) = ui.allocate_exact_size(vec2(cell - 5., 34.), egui::Sense::click());
                    let t = app.tokens();
                    ui.painter().rect_filled(r, 4., if active { t.card.lerp_to_gamma(color, 0.35) } else { t.card });
                    if active {
                        ui.painter().hline(r.shrink(8.).x_range(), r.center().y, egui::Stroke::new(2., color));
                    }
                    if state.scene == id {
                        ui.painter().rect_stroke(r, 4., egui::Stroke::new(1., t.accent), egui::StrokeKind::Inside);
                    }
                    if response.on_hover_text(value(row, "heading")).clicked() {
                        state.scene = id.into();
                    }
                }
            });
        }
    });
    ui.add_space(8.);
    ui.collapsing("Compare scene orders", |ui| {
        let mut chronological: Vec<_> = rows.iter().collect();
        chronological.sort_by_key(|row| chronology(row));
        ui.columns(2, |columns| {
            for (column, (label, order)) in
                columns.iter_mut().zip([("Audience order", rows.iter().collect::<Vec<_>>()), ("Chronological order", chronological)])
            {
                column.strong(label);
                for (i, row) in order.iter().enumerate() {
                    column.horizontal_wrapped(|ui| {
                        if ui.selectable_label(state.scene == value(row, "id"), format!("{}. {}", i + 1, value(row, "heading"))).clicked() {
                            state.scene = value(row, "id").into();
                        }
                        if ui.small_button("Open").clicked() {
                            goto(app, row);
                        }
                        for (symbol, destination) in [("↑", i.checked_sub(1)), ("↓", (i + 1 < order.len()).then_some(i + 1))] {
                            if let Some(to) = destination
                                && ui.small_button(symbol).clicked()
                            {
                                if label == "Audience order" {
                                    app.run("scene.move", json!({"from": i, "to": to}));
                                } else {
                                    let at = if to > i { to + 1 } else { to };
                                    app.run("story.chronology", json!({"scene": value(row, "id"), "before": order.get(at).map(|r| value(r, "id"))}));
                                }
                            }
                        }
                    });
                }
            }
        });
    });
    if state.chronology {
        rows.sort_by_key(chronology);
    }
    ui.collapsing("Story DNA and pacing", |ui| dna(app, ui, state, &rows));
    if state.garden {
        let words = app.session.script.word_count();
        let (rect, _) = ui.allocate_exact_size(vec2(310.0, 58.0), egui::Sense::hover());
        let paint = ui.painter();
        paint.rect_filled(rect, 6, Color32::from_rgb(26, 54, 46));
        let milestone = words / 100;
        let visible = if milestone == 0 { 0 } else { (milestone - 1) % 14 + 1 };
        let beds = milestone.div_ceil(14);
        for i in 0..visible {
            let base = rect.left_bottom() + vec2(12.0 + i as f32 * 21.0, -8.0);
            let tip = base - vec2(0.0, 18.0 + (i % 4) as f32 * 7.0);
            paint.line_segment([base, tip], (2.0, Color32::from_rgb(113, 201, 151)));
            paint.circle_filled(tip, 4.0 + (i % 3) as f32, Color32::from_rgb(241, 179, 119));
        }
        ui.small(format!("{words} words · {milestone} plants · {beds} garden beds"));
    }
    ui.separator();
    scene_picker(app, ui, state, &rows);
    if let Some(row) = rows.iter().find(|r| value(r, "id") == state.scene) {
        let mut plan = app.session.script.story.scenes.get(&state.scene).cloned().unwrap_or_default();
        let original = plan.clone();
        ui.horizontal_wrapped(|ui| {
            if ui.button("Open in Script").clicked() {
                goto(app, row);
            }
            ui.checkbox(&mut plan.unfinished, "Unfinished");
            ui.label("Chronology");
            ui.add(egui::DragValue::new(&mut plan.chronology).range(0..=10000).speed(0.1)).on_hover_text("0 follows screenplay order");
            ui.label("Storyline");
            if state.track_draft.0 != state.scene {
                state.track_draft = (state.scene.clone(), plan.tracks().collect::<Vec<_>>().join(", "));
            }
            ui.add(egui::TextEdit::singleline(&mut state.track_draft.1).hint_text("Separate storylines with commas"));
            if ui.button("Set storylines").clicked() {
                plan.storyline.clear();
                plan.storylines = state.track_draft.1.split(',').map(str::trim).filter(|p| !p.is_empty()).map(str::to_owned).collect();
            }
            let primary = plan.tracks().next().unwrap_or_default();
            let mut colour = app
                .session
                .script
                .story
                .storylines
                .get(primary)
                .copied()
                .or_else(|| COLOURS.iter().find(|(n, _)| *n == primary).map(|(_, c)| *c))
                .unwrap_or(COLOURS[5].1);
            if !primary.is_empty() && ui.color_edit_button_srgb(&mut colour).changed() {
                app.run("story.storyline", json!({"name": primary, "rgb": colour}));
            }
        });
        if plan.unfinished {
            ui.add(egui::TextEdit::singleline(&mut plan.description).hint_text("Working description"));
            ui.add(egui::TextEdit::singleline(&mut plan.purpose).hint_text("Purpose of this scene"));
        }
        egui::ComboBox::from_id_salt("payoff-target").selected_text("Link payoff scene").show_ui(ui, |ui| {
            for payoff in &rows {
                ui.selectable_value(&mut state.payoff_scene, value(payoff, "id").into(), value(payoff, "heading"));
            }
        });
        if ui.add_enabled(!state.payoff_scene.is_empty(), egui::Button::new("Link selected setup to payoff")).clicked() {
            app.run("story.foreshadow", json!({"setup": state.scene, "payoff": state.payoff_scene}));
        }
        for (_, payoff) in app.session.script.story.foreshadowing.iter().filter(|(a, _)| *a == state.scene).cloned().collect::<Vec<_>>() {
            if let Some(target) = rows.iter().find(|r| value(r, "id") == payoff) {
                ui.horizontal(|ui| {
                    if ui.link(value(target, "heading")).clicked() {
                        goto(app, target);
                    }
                    if ui.small_button("Unlink payoff").clicked() {
                        app.run("story.foreshadow", json!({"setup": state.scene, "payoff": payoff, "remove": true}));
                    }
                });
            }
        }
        if let Some(structure) = ["", "three_acts", "hero_journey"].get(state.overlay).copied().filter(|s| !s.is_empty()) {
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(&mut state.milestone).hint_text("Milestone name"));
                if ui.button("Set at selected scene").clicked() {
                    app.run("story.milestone", json!({"structure": structure, "name": state.milestone, "scene": state.scene}));
                }
                if ui.button("Remove milestone").clicked() {
                    app.run("story.milestone", json!({"structure": structure, "name": state.milestone}));
                }
            });
        }
        ui.horizontal_wrapped(|ui| {
            ui.label("Setup");
            ui.text_edit_singleline(&mut plan.setup);
            ui.label("Payoff");
            ui.text_edit_singleline(&mut plan.payoff);
        });
        ui.horizontal_wrapped(|ui| {
            for (i, (name, emotion)) in EMOTIONS.iter().zip(&mut plan.emotions).enumerate() {
                ui.push_id(i, |ui| {
                    ui.add(egui::Slider::new(emotion, 0..=100).text(*name));
                });
            }
        });
        if plan != original {
            app.run("story.plan", json!({"scene": state.scene, "plan": plan}));
        }
        facts(app, ui, state);
    }
    branches(app, ui, state, &rows);
    ui.collapsing("Story debugger", |ui| {
        let mut target = app.session.script.story.pacing_target_pages.unwrap_or(4);
        ui.horizontal(|ui| {
            ui.label("Scene length target");
            if ui.add(egui::DragValue::new(&mut target).range(1..=100).suffix(" pages")).changed() {
                app.run("story.pacing", json!({"pages": target}));
            }
        });
        for (key, label, mut count) in [
            ("absence", "Character absence", app.session.script.story.absence_pages.unwrap_or(28)),
            ("storylineGap", "Storyline gap", app.session.script.story.storyline_gap_pages.unwrap_or(10)),
        ] {
            if ui.add(egui::DragValue::new(&mut count).range(1..=300).prefix(label.to_owned() + " ").suffix(" pages")).changed() {
                let mut params = json!({});
                params[key] = json!(count);
                app.run("story.thresholds", params);
            }
        }
        if let Ok(Value::Array(warnings)) = app.session.run("story.diagnostics", &json!({})) {
            if warnings.is_empty() {
                ui.label("No conflicts in the recorded story facts.");
            }
            for warning in warnings {
                ui.horizontal_wrapped(|ui| {
                    ui.strong(value(&warning, "kind"));
                    ui.label(value(&warning, "evidence"));
                    for evidence in warning["passages"].as_array().into_iter().flatten() {
                        let label = rows.iter().find(|r| value(r, "id") == value(evidence, "scene")).map_or("Passage", |r| value(r, "heading"));
                        if ui.link(label).clicked()
                            && let Some(para) = evidence["paragraph"].as_u64()
                        {
                            app.run("caret.set", json!({"para": para, "off": 0}));
                            split::show_page(app);
                        }
                    }
                    if ui.button("Dismiss").clicked() {
                        app.run("story.dismiss", json!({"id": warning["id"]}));
                    }
                });
            }
        }
    });
    suggestions(app, ui);
    ui.collapsing("Dialogue isolation", |ui| {
        ui.text_edit_singleline(&mut state.isolate);
        ui.label("Enter a character's cue name.");
        let name = scriptcraft_doc::character_name(&state.isolate);
        if !name.is_empty() {
            let plan = scriptcraft_engine::speech::plan(&app.session.script, &Default::default(), &[], None);
            for line in plan.utterances.iter().filter(|u| u.character.as_deref() == Some(name.as_str())) {
                if ui.link(&line.text).clicked() {
                    app.run("caret.set", json!({"para": line.para, "off": 0}));
                    split::show_page(app);
                }
            }
        }
    });
}

fn chronology(row: &Value) -> i64 {
    row["plan"]["chronology"].as_i64().filter(|n| *n != 0).unwrap_or_else(|| row["index"].as_i64().unwrap_or(0) + 1)
}

fn dna(app: &mut ScriptApp, ui: &mut Ui, state: &mut Studio, rows: &[Value]) {
    ui.horizontal_wrapped(|ui| {
        ui.strong("Story DNA");
        ui.add(egui::Slider::new(&mut state.zoom, 0.5..=4.0).text("Zoom"));
        egui::ComboBox::from_id_salt("dna-colour").selected_text(["Storylines", "Characters", "Emotions", "Revisions"][state.colour]).show_ui(
            ui,
            |ui| {
                for (i, option) in ["Storylines", "Characters", "Emotions", "Revisions"].iter().enumerate() {
                    ui.selectable_value(&mut state.colour, i, *option);
                }
            },
        );
        egui::ComboBox::from_id_salt("dna-overlay").selected_text(["No structure overlay", "Three acts", "Hero's journey"][state.overlay]).show_ui(
            ui,
            |ui| {
                for (i, label) in ["No structure overlay", "Three acts", "Hero's journey"].iter().enumerate() {
                    ui.selectable_value(&mut state.overlay, i, *label);
                }
            },
        );
        egui::ComboBox::from_id_salt("dna-draw")
            .selected_text(state.draw_emotion.and_then(|i| EMOTIONS.get(i)).copied().unwrap_or("Browse curves"))
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut state.draw_emotion, None, "Browse curves");
                for (i, emotion) in EMOTIONS.into_iter().enumerate() {
                    ui.selectable_value(&mut state.draw_emotion, Some(i), format!("Draw {emotion}"));
                }
            });
    });
    let width = ui.available_width().max(420.0) * state.zoom.max(0.5);
    let sense = if state.draw_emotion.is_some() { egui::Sense::click_and_drag() } else { egui::Sense::hover() };
    let (rect, surface) = ui.allocate_exact_size(vec2(width, 100.0), sense);
    ui.painter().rect_filled(rect, 6, app.tokens().card);
    let max_page = app.session.layout().script_pages().max(1) as f32;
    let width_per_page = width / max_page;
    let mut positions = Vec::with_capacity(rows.len());
    if state.chronology {
        positions.extend((0..rows.len()).map(|i| rect.left() + (i as f32 + 0.5) / rows.len() as f32 * width));
    } else {
        for page_rows in rows.chunk_by(|a, b| a["page"] == b["page"]) {
            let page = page_rows.first().and_then(|r| r["page"].as_u64()).unwrap_or(1).saturating_sub(1) as f32;
            positions.extend((0..page_rows.len()).map(|i| rect.left() + (page + (i as f32 + 0.5) / page_rows.len() as f32) * width_per_page));
        }
    }
    if let Some(emotion) = state.draw_emotion {
        if (surface.dragged() || surface.clicked() || surface.drag_stopped())
            && let Some(pointer) = surface.interact_pointer_pos()
        {
            let previous = state.stroke_previous.replace(pointer).unwrap_or(pointer);
            let (left, right) = if previous.x < pointer.x { (previous, pointer) } else { (pointer, previous) };
            let nearest =
                positions.iter().enumerate().min_by(|(_, a), (_, b)| (*a - pointer.x).abs().total_cmp(&(*b - pointer.x).abs())).map(|(i, _)| i);
            for (i, (row, &x)) in rows.iter().zip(&positions).enumerate() {
                if Some(i) == nearest || (left.x..=right.x).contains(&x) {
                    let y = if right.x - left.x > 0.1 {
                        egui::lerp(left.y..=right.y, ((x - left.x) / (right.x - left.x)).clamp(0.0, 1.0))
                    } else {
                        pointer.y
                    };
                    let level = ((rect.bottom() - 4.0 - y) / 0.63).round().clamp(0.0, 100.0) as u8;
                    state.stroke.insert(value(row, "id").into(), level);
                }
            }
        }
        if surface.drag_stopped() || surface.clicked() {
            state.stroke_previous = None;
            let levels = std::mem::take(&mut state.stroke);
            if !levels.is_empty() {
                app.run("story.emotion", json!({"emotion": emotion, "levels": levels}));
            }
        }
    }
    let mut points: [Vec<egui::Pos2>; 5] = Default::default();
    for (i, (row, &x)) in rows.iter().zip(&positions).enumerate() {
        let plan = &row["plan"];
        let marker_style = row["paragraph"].as_u64().and_then(|p| scene_mark(&app.session.script, p as usize, state.colour));
        let (colour, mark) = marker_style.unwrap_or((Color32::GRAY, "○"));
        let marker = egui::Rect::from_min_size(egui::pos2(x, rect.top() + (i % 3) as f32 * 10.0), vec2(9.0, 9.0));
        ui.painter().text(marker.center(), egui::Align2::CENTER_CENTER, mark, egui::FontId::proportional(13.0), colour);
        if state.draw_emotion.is_none()
            && ui.interact(marker, ui.id().with(("dna-scene", i)), egui::Sense::click()).on_hover_text(value(row, "heading")).clicked()
        {
            goto(app, row);
        }
        for (e, line) in points.iter_mut().enumerate() {
            let level = if state.draw_emotion == Some(e) { state.stroke.get(value(row, "id")).copied() } else { None }
                .map_or_else(|| plan["emotions"].get(e).and_then(Value::as_u64).unwrap_or(0).min(100) as f32, f32::from);
            line.push(egui::pos2(x, rect.bottom() - 4.0 - level * 0.63));
        }
    }
    for (line, (_, [r, g, b])) in points.into_iter().zip(COLOURS) {
        if line.len() >= 2 {
            ui.painter().add(egui::Shape::line(line, (1.4, Color32::from_rgb(r, g, b))));
        }
    }
    if let Some(structure) = ["", "three_acts", "hero_journey"].get(state.overlay)
        && let Some(marks) = app.session.script.story.milestones.get(*structure)
    {
        for (label, id) in marks {
            if let Some((_, &x)) = rows.iter().zip(&positions).find(|(row, _)| value(row, "id") == id) {
                ui.painter().line_segment([egui::pos2(x, rect.top()), egui::pos2(x, rect.bottom())], (1.0, app.tokens().text_soft));
                ui.painter().text(
                    egui::pos2(x + 3.0, rect.top() + 32.0),
                    egui::Align2::LEFT_TOP,
                    label,
                    egui::FontId::proportional(12.0),
                    app.tokens().text,
                );
            }
        }
    }
    ui.collapsing("Pacing by scene", |ui| {
        let layout = app.session.layout();
        let map = scriptcraft_engine::storymap::story_map(&app.session.script, &layout);
        for scene in map.scenes {
            ui.add(egui::ProgressBar::new(((scene.end - scene.start) / 6.0).clamp(0.0, 1.0)).text(format!(
                "{:.1} pages · {}",
                scene.end - scene.start,
                scene.heading
            )));
        }
    });
    ui.small(if state.draw_emotion.is_some() {
        "Drag across scenes to draw the selected emotion. The per-scene sliders also edit these points."
    } else if state.chronology {
        "Chronological scene order · markers open the screenplay"
    } else {
        "Screenplay pages · markers open scenes · curves show writer-assigned emotions"
    });
}

fn character_picker(ui: &mut Ui, salt: &str, entries: &[(String, Character)], id: &mut String) {
    let name = entries.iter().find(|(key, _)| key == id).map_or("Choose a character", |(_, c)| c.name.as_str());
    egui::ComboBox::from_id_salt(salt).selected_text(name).show_ui(ui, |ui| {
        for (key, c) in entries {
            ui.selectable_value(id, key.clone(), &c.name);
        }
    });
}

fn facts(app: &mut ScriptApp, ui: &mut Ui, state: &mut Studio) {
    ui.collapsing("Continuity facts", |ui| {
        let entries: Vec<_> = app.session.script.story.characters.clone().into_iter().collect();
        let events = [
            ("Gains", FactEvent::Gains),
            ("Loses", FactEvent::Loses),
            ("Uses", FactEvent::Uses),
            ("Learns", FactEvent::Learns),
            ("Knows", FactEvent::Knows),
            ("Gives", FactEvent::Gives),
            ("Reveals", FactEvent::Reveals),
        ];
        character_picker(ui, "fact-character", &entries, &mut state.fact_character);
        egui::ComboBox::from_id_salt("fact-kind").selected_text(events[state.fact_event].0).show_ui(ui, |ui| {
            for (i, (label, _)) in events.iter().enumerate() {
                ui.selectable_value(&mut state.fact_event, i, *label);
            }
        });
        ui.text_edit_singleline(&mut state.fact_subject).on_hover_text("Object or secret");
        let transfer = matches!(events[state.fact_event].1, FactEvent::Gives | FactEvent::Reveals);
        if transfer {
            character_picker(ui, "fact-recipient", &entries, &mut state.relation_to);
        }
        if ui.button("Record fact").clicked() {
            let fact = Fact {
                character: state.fact_character.clone(),
                subject: state.fact_subject.clone(),
                event: events[state.fact_event].1,
                other: transfer.then(|| state.relation_to.clone()),
            };
            if app.execute("story.fact", json!({"scene": state.scene, "fact": fact})).is_ok() {
                state.fact_subject.clear();
            }
        }
        if let Some(plan) = app.session.script.story.scenes.get(&state.scene) {
            let mut plan = plan.clone();
            let mut remove = None;
            for (i, f) in plan.facts.iter().enumerate() {
                ui.horizontal(|ui| {
                    let name = app.session.script.story.characters.get(&f.character).map_or(f.character.as_str(), |c| c.name.as_str());
                    ui.label(format!("{name} · {:?} · {}", f.event, f.subject));
                    if ui.small_button("Remove").clicked() {
                        remove = Some(i);
                    }
                });
            }
            if let Some(i) = remove {
                plan.facts.remove(i);
                app.run("story.plan", json!({"scene": state.scene, "plan": plan}));
            }
        }
    });
}

fn branches(app: &mut ScriptApp, ui: &mut Ui, state: &mut Studio, rows: &[Value]) {
    ui.collapsing("Draft branches", |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.add(egui::TextEdit::singleline(&mut state.branch_name).hint_text("Branch name"));
            ui.checkbox(&mut state.branch_scene, "Selected scene only");
            if ui.button("Create branch").clicked() {
                let scene = state.branch_scene.then_some(state.scene.as_str());
                if app.execute("story.branch", json!({"name": state.branch_name, "scene": scene})).is_ok() {
                    state.branch_name.clear();
                }
            }
        });
        let names: Vec<_> = app.session.script.story.branches.keys().cloned().collect();
        if let Some(active) = &app.session.script.story.active_branch {
            ui.label(format!("Active branch · {active}"));
        }
        for name in names {
            let Some(branch) = app.session.script.story.branches.get(&name).cloned() else { continue };
            ui.push_id(&name, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.strong(branch.parent.as_ref().map_or_else(|| name.clone(), |parent| format!("{parent} → {name}")));
                    if branch.scene.is_none() && ui.button("Switch").clicked() {
                        app.run("story.switchBranch", json!({"name": name}));
                    }
                    if ui.button("Capture current draft").clicked() {
                        app.run("story.capture", json!({"name": name}));
                    }
                    if ui.button("Compare").clicked() {
                        state.compare = app.execute("story.compare", json!({"name": name})).ok();
                    }
                    if ui.button("Restore baseline").on_hover_text("Replaces the branch scope. Undo restores the current draft.").clicked() {
                        app.run("story.applyBranch", json!({"name": name, "restore": true}));
                    }
                    if ui.add_enabled(!rows.is_empty(), egui::Button::new("Merge selected scene")).clicked() {
                        app.run("story.applyBranch", json!({"name": name, "scene": state.scene}));
                    }
                    ui.menu_button("Resolve merge…", |ui| {
                        ui.label("Inspect Compare before applying the alternate version.");
                        if ui.button("Use alternate for selected scene").clicked() {
                            app.run("story.applyBranch", json!({"name": name, "scene": state.scene, "resolve": true}));
                            ui.close();
                        }
                        if ui.button("Use entire branch").clicked() {
                            app.run("story.applyBranch", json!({"name": name, "resolve": true}));
                            ui.close();
                        }
                    });
                });
                ui.collapsing("Revision history", |ui| {
                    for rev in &branch.revisions {
                        if ui.selectable_label(state.history_revision == rev.id, &rev.id).clicked() {
                            state.history_revision.clone_from(&rev.id);
                            state.compare = app.execute("story.compare", json!({"name": name, "revision": rev.id})).ok();
                        }
                    }
                    if let Some(rev) = branch.revisions.iter().find(|r| r.id == state.history_revision)
                        && let Some(anchor) = rev.document.paras.iter().position(|p| p.scene_id == state.scene)
                    {
                        ui.add(egui::DragValue::new(&mut state.history_scene_offset).range(1..=scriptcraft_doc::MAX_PARAS).prefix("Destination paragraph in current scene "));
                        for (index, line) in rev.document.paras.iter().skip(anchor + 1).take_while(|p| p.element != scriptcraft_doc::Element::SceneHeading).enumerate() {
                            if line.text.is_empty() { continue; }
                            ui.push_id(index, |ui| {
                                ui.horizontal(|ui| {
                                    ui.label(&line.text);
                                    let mut params = json!({"name": name, "revision": rev.id, "scene": state.scene, "from": index + 1, "to": index + 2,
                                        "at": state.history_scene_offset.max(1)});
                                    if ui.small_button("Recover").clicked() { app.run("story.restorePassage", params.clone()); }
                                    if line.element == scriptcraft_doc::Element::Dialogue && ui.small_button("Replace dialogue").clicked() {
                                        params["replace"] = json!(true);
                                        app.run("story.restorePassage", params);
                                    }
                                });
                            });
                        }
                    }
                });
            });
        }
        if let Some(report) = &state.compare
            && let Some(diffs) = report["diffs"].as_array()
        {
            if diffs.is_empty() {
                ui.label("The drafts match.");
            }
            ui.collapsing("Read side by side", |ui| {
                ui.columns(2, |cols| {
                    for (col, (label, key)) in cols.iter_mut().zip([("Current", "current"), ("Alternate", "alternate")]) {
                        col.strong(label);
                        for line in report[key].as_array().into_iter().flatten().filter_map(Value::as_str) { col.label(line); }
                    }
                });
            });
            for diff in diffs {
                ui.horizontal_wrapped(|ui| {
                    ui.strong(value(diff, "kind"));
                    if let Some(pieces) = diff["pieces"].as_array() {
                        for p in pieces {
                            let t = RichText::new(value(p, "text"));
                            ui.label(match value(p, "op") {
                                "removed" => t.strikethrough().color(Color32::LIGHT_RED),
                                "added" => t.underline().color(Color32::LIGHT_GREEN),
                                _ => t,
                            });
                        }
                    } else {
                        ui.label(value(diff, "text"));
                    }
                });
            }
        }
    });
}

pub fn suggestions(app: &mut ScriptApp, ui: &mut Ui) {
    let queue = app.session.script.story.suggestions.clone();
    ui.collapsing(format!("AI suggestions ({})", queue.len()), |ui| {
        for suggestion in queue {
            ui.strong(suggestion.rationale);
            ui.label(suggestion.action);
            match suggestion.edit {
                Some(scriptcraft_doc::story::SuggestedEdit::Passage { from, to, paragraphs }) => {
                    ui.collapsing("Review passage", |ui| {
                        ui.columns(2, |cols| {
                            for old in suggestion.base.get(from..to).unwrap_or_default() {
                                cols[0].label(&old.text);
                            }
                            for new in &paragraphs {
                                cols[1].label(&new.text);
                            }
                        });
                    });
                }
                Some(scriptcraft_doc::story::SuggestedEdit::Text { changes }) => {
                    for change in changes {
                        if let Some(old) = suggestion.base.get(change.paragraph).and_then(|p| p.text.get(change.from..change.to)) {
                            ui.label(format!("{old} → {}", change.text));
                        }
                    }
                }
                Some(scriptcraft_doc::story::SuggestedEdit::Frame { asset, .. }) => {
                    if let Some(frame) = app.session.script.story.assets.get(&asset) {
                        image(ui, &asset, &frame.bytes, vec2(300.0, 180.0));
                    }
                }
                _ => {}
            }
            ui.horizontal(|ui| {
                if ui.button("Accept").clicked() {
                    app.run("story.review", json!({"id": suggestion.id, "accept": true}));
                }
                if ui.button("Reject").clicked() {
                    app.run("story.review", json!({"id": suggestion.id, "accept": false}));
                }
            });
        }
    });
}

fn characters(app: &mut ScriptApp, ui: &mut Ui, state: &mut Studio) {
    let entries: Vec<_> = app.session.script.story.characters.clone().into_iter().collect();
    let mut rows = scene_rows(app);
    rows.sort_by_key(|r| (chronology(r), r["index"].as_u64().unwrap_or_default()));
    let compact = ui.available_width() < 700.;
    ui.horizontal_wrapped(|ui| {
        ui.heading("Profile");
        ui.separator();
        if crate::series::primary(ui, "+ New character", app.tokens().accent) {
            new_character(app, None);
        }
        if ui.button("Discover from screenplay").on_hover_text("Add characters already named in the script").clicked() {
            app.run("story.discover", json!({}));
        }
        if !compact {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                scene_picker(app, ui, state, &rows);
                ui.weak("Story time");
            });
        }
    });
    if compact {
        ui.horizontal(|ui| {
            ui.weak("Story time");
            scene_picker(app, ui, state, &rows);
        });
    }
    ui.separator();
    if let Some(scene) =
        app.session.script.scenes().into_iter().find(|sc| app.session.script.paras.get(sc.para).is_some_and(|p| p.scene_id == state.scene))
    {
        scene_cast(app, ui, &scene);
        ui.separator();
    }
    if entries.is_empty() {
        ui.label("Create a character to start building your cast.");
        return;
    }
    if let Some((_, c)) = entries.iter().find(|(id, _)| id == &state.character) {
        ui.add_space(12.);
        ui.horizontal(|ui| {
            if let Some(key) = c.references.first() {
                let (r, _) = ui.allocate_exact_size(vec2(222., 144.), egui::Sense::hover());
                crate::workspace::picture(ui, app, key, r);
            }
            ui.add_space(9.);
            ui.vertical(|ui| {
                ui.label(crate::theme::label(&c.name, 20.));
                ui.add_space(6.);
                ui.label(RichText::new(&c.motivation).color(app.tokens().text_soft));
            });
        });
        ui.add_space(20.);
        ui.separator();
        for (label, text) in [("Motivation", &c.motivation), ("Belief", &c.belief), ("Secret", &c.secret), ("Arc", &c.arc)] {
            if !text.is_empty() {
                ui.horizontal(|ui| {
                    ui.add_sized([110., 32.], egui::Label::new(label));
                    ui.label(text);
                });
            }
        }
        ui.add_space(12.);
        ui.separator();
        ui.heading("Relationships");
    }
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width().max(440.0), 245.0), egui::Sense::hover());
    let radius = (rect.width() / 3.).min(255.);
    let positions: std::collections::BTreeMap<_, _> = entries
        .iter()
        .enumerate()
        .map(|(i, (id, _))| {
            let angle = i as f32 / entries.len().max(1) as f32 * std::f32::consts::TAU;
            let offset = if id == &state.character { egui::Vec2::ZERO } else { vec2(angle.cos() * radius, angle.sin() * 75.) };
            (id.as_str(), rect.center() + offset + state.relation_positions.get(id).copied().unwrap_or_default())
        })
        .collect();
    let current = rows.iter().position(|r| value(r, "id") == state.scene).unwrap_or(0);
    let mut relations = std::collections::BTreeMap::new();
    for rel in &app.session.script.story.relationships {
        if let Some(index) = rows.iter().position(|r| value(r, "id") == rel.scene.as_str())
            && index <= current
        {
            let pair = (rel.a.as_str(), rel.b.as_str());
            if relations.get(&pair).is_none_or(|(previous, _)| index >= *previous) {
                relations.insert(pair, (index, rel.description.as_str()));
            }
        }
    }
    ui.painter().rect_filled(rect, 6, app.tokens().desk);
    for ((a, b), (_, label)) in relations {
        if let (Some(a), Some(b)) = (positions.get(a), positions.get(b)) {
            ui.painter().line_segment([*a, *b], (1.5, app.tokens().accent));
            ui.painter().text(a.lerp(*b, 0.5), egui::Align2::CENTER_BOTTOM, label, egui::FontId::proportional(12.0), app.tokens().text);
        }
    }
    for (id, c) in &entries {
        if let Some(pos) = positions.get(id.as_str()) {
            let rect = egui::Rect::from_center_size(*pos, vec2(130., 48.));
            let response = ui.interact(rect, ui.id().with(("character", id)), egui::Sense::click_and_drag());
            let t = app.tokens();
            ui.painter().rect_filled(rect, 5., t.card);
            let active = state.character == *id;
            ui.painter().rect_stroke(rect, 5., egui::Stroke::new(1., if active { t.accent } else { t.chrome_line }), egui::StrokeKind::Inside);
            if let Some(key) = c.references.first() {
                crate::workspace::picture(ui, app, key, egui::Rect::from_min_size(rect.min + vec2(7., 7.), vec2(34., 34.)));
            }
            ui.painter().text(
                rect.left_center() + vec2(49., 0.),
                egui::Align2::LEFT_CENTER,
                crate::chrome::elide(&c.name, 12),
                crate::theme::semibold(12.),
                t.text,
            );
            if response.clicked() || response.drag_started() {
                state.character.clone_from(id);
            }
            if response.dragged() {
                *state.relation_positions.entry(id.clone()).or_default() += response.drag_delta();
            }
        }
    }
    if let Some(mut at) = rows.iter().position(|row| value(row, "id") == state.scene)
        && ui.add(egui::Slider::new(&mut at, 0..=rows.len().saturating_sub(1)).text("Story time")).changed()
        && let Some(row) = rows.get(at)
    {
        state.scene = value(row, "id").into();
    }
    character_picker(ui, "character-editor", &entries, &mut state.character);
    if let Some((id, character)) = entries.iter().find(|(id, _)| id == &state.character) {
        let slot = format!("character:{id}");
        let mut updated = match app.forms.get(&slot) {
            Some(crate::form_drafts::Form::Profile { previous, value, .. }) if *previous == character.name => value.clone(),
            _ => character.clone(),
        };
        updated.references.clone_from(&character.references);
        updated.credit.clone_from(&character.credit);
        if ui.button("Cast & Credits…").clicked() {
            app.run("ui.cast", json!({"name":character.name}));
        }
        let mut changed = false;
        for (label, text) in [
            ("Name", &mut updated.name),
            ("Motivation", &mut updated.motivation),
            ("Secret", &mut updated.secret),
            ("Belief", &mut updated.belief),
            ("Arc", &mut updated.arc),
        ] {
            ui.horizontal(|ui| {
                ui.label(label);
                changed |= ui.text_edit_singleline(text).changed();
            });
        }
        if changed {
            if &updated == character {
                app.forms.remove(&slot);
            } else {
                app.forms.put(
                    slot.clone(),
                    crate::form_drafts::Form::Profile { id: id.clone(), previous: character.name.clone(), value: updated.clone() },
                );
            }
        }
        if &updated != character {
            ui.horizontal_wrapped(|ui| {
                if ui.button("Save character").clicked()
                    && app.execute("story.character", json!({"id":id,"character":updated,"reviewProse":true})).is_ok()
                {
                    app.forms.remove(&slot);
                }
                if ui.button("Discard").clicked() {
                    app.forms.remove(&slot);
                }
                ui.weak("Local draft");
            });
        }
        if let Ok(result) = app.session.run("story.state", &json!({"character": id, "scene": state.scene})) {
            for (label, key) in [("Possessions", "possessions"), ("Knowledge", "knowledge")] {
                let values = result[key].as_array().into_iter().flatten().filter_map(Value::as_str).collect::<Vec<_>>();
                ui.label(format!("{label} · {}", values.join(", ")));
            }
            for field in ["motivation", "secret", "belief", "arc"] {
                ui.label(format!("{field} · {}", value(&result["profile"], field)));
            }
        }
        for asset in &character.references {
            if let Some(reference) = app.session.script.story.assets.get(asset) {
                image(ui, asset, &reference.bytes, vec2(150.0, 110.0));
            }
        }
        if ui.button("Attach portrait").clicked() {
            pick_media(app, state, json!({"character": id, "role": "image"}));
        }
        if !state.scene.is_empty() {
            let mut plan = app.session.script.story.scenes.get(&state.scene).cloned().unwrap_or_default();
            let mut changed = false;
            let mut changes = plan.character_changes.remove(id).unwrap_or_default();
            let mut clear = false;
            ui.collapsing("Character changes in this scene", |ui| {
                for (label, update) in [
                    ("Motivation", &mut changes.motivation),
                    ("Secret", &mut changes.secret),
                    ("Belief", &mut changes.belief),
                    ("Arc", &mut changes.arc),
                ] {
                    let mut set = update.is_some();
                    if ui.checkbox(&mut set, label).changed() {
                        *update = set.then(String::new);
                        changed = true;
                    }
                    if let Some(text) = update {
                        changed |= ui.text_edit_singleline(text).changed();
                    }
                }
                clear = ui.button("Clear scene changes").clicked();
            });
            if !clear && changes != Default::default() {
                plan.character_changes.insert(id.clone(), changes);
            }
            if changed || clear {
                app.run("story.plan", json!({"scene": state.scene, "plan": plan}));
            }
            for row in &rows {
                let scene = value(row, "id");
                if let Some(change) = app.session.script.story.scenes.get(scene).and_then(|p| p.character_changes.get(id)) {
                    let label =
                        format!("{} · {}", value(row, "heading"), change.arc.as_deref().or(change.motivation.as_deref()).unwrap_or("State change"));
                    if ui.link(label).clicked() {
                        state.scene = scene.to_owned();
                    }
                }
            }
        }
        character_picker(ui, "relationship-target", &entries, &mut state.relation_to);
        ui.add(egui::TextEdit::singleline(&mut state.relation).hint_text("How do they relate in this scene?"));
        if ui.button("Set relationship").clicked() {
            let relation =
                Relationship { a: id.clone(), b: state.relation_to.clone(), scene: state.scene.clone(), description: state.relation.clone() };
            if app.execute("story.relate", json!({"relationship": relation})).is_ok() {
                state.relation.clear();
            }
        }
    }
}

pub(crate) struct ImageImport {
    params: Value,
    name: String,
    original: Vec<u8>,
    smaller: Vec<u8>,
}

fn attach(app: &mut ScriptApp, mut params: Value, name: String, bytes: Vec<u8>) {
    params["name"] = json!(name);
    params["data"] = json!(scriptcraft_engine::b64::encode(&bytes));
    app.run("story.asset", params);
}

pub(crate) fn receive_media(app: &mut ScriptApp, params: Value, name: String, bytes: Vec<u8>) {
    if bytes.len() > 320 * 1024
        && scriptcraft_engine::project::media_type(&name).is_some_and(|mime| mime.starts_with("image/"))
        && let Ok(smaller) = scriptcraft_engine::project::thumbnail(&bytes, 1600)
        && smaller.len() < bytes.len()
    {
        app.optimized_image = Some(ImageImport { params, name, original: bytes, smaller });
    } else {
        attach(app, params, name, bytes);
    }
}

pub fn pick_media(app: &mut ScriptApp, state: &mut Studio, target: Value) {
    if let Some(host) = &app.host {
        host.open_media(app.inbox.clone());
        state.asset_target = Some(target);
    } else if let Some(path) = app.pick(false, "Attach media", &["png", "jpg", "jpeg", "wav", "mp3", "ogg", "webm", "m4a"], "") {
        let file = std::path::Path::new(&path);
        let limit = scriptcraft_doc::story::MAX_ASSET_BYTES as u64;
        let result = std::fs::metadata(file)
            .and_then(|meta| if meta.len() > limit { Err(std::io::Error::other("Media is too large")) } else { std::fs::read(file) });
        match result {
            Ok(bytes) => {
                receive_media(app, target, file.file_name().and_then(|n| n.to_str()).unwrap_or_default().to_owned(), bytes);
            }
            Err(error) => app.set_status(error.to_string()),
        }
    }
}

pub fn image(ui: &mut Ui, id: &str, data: &[u8], size: egui::Vec2) {
    if let Some(handle) = texture(ui, id, data) {
        ui.add(egui::Image::new(&handle).max_size(size));
    } else {
        ui.label("Image preview unavailable");
    }
}

pub(crate) fn texture(ui: &Ui, id: &str, data: &[u8]) -> Option<egui::TextureHandle> {
    let key = format!("storycraft-image-{id}");
    let handle = ui.ctx().data_mut(|data| data.get_temp::<egui::TextureHandle>(egui::Id::new(&key)));
    handle.or_else(|| {
        let mut reader = image::ImageReader::new(std::io::Cursor::new(data)).with_guessed_format().ok()?;
        let mut limits = image::Limits::default();
        limits.max_image_width = Some(4096);
        limits.max_image_height = Some(4096);
        limits.max_alloc = Some(80 << 20);
        reader.limits(limits);
        let rgba = reader.decode().ok()?.thumbnail(720, 480).into_rgba8();
        let (w, h) = rgba.dimensions();
        let pixels = egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], rgba.as_raw());
        let handle = ui.ctx().load_texture(&key, pixels, egui::TextureOptions::LINEAR);
        ui.ctx().data_mut(|data| data.insert_temp(egui::Id::new(&key), handle.clone()));
        Some(handle)
    })
}

pub fn play_asset(app: &mut ScriptApp, id: &str, volume: f32) {
    play_asset_at(app, id, volume, 0.0);
}

fn play_asset_at(app: &mut ScriptApp, id: &str, volume: f32, offset_seconds: f64) {
    if let Some(asset) = app.session.script.story.assets.get(id).cloned()
        && let Some(mime) = scriptcraft_engine::project::media_type(&asset.name)
        && let Some(audio) = &mut app.audio
        && let Err(error) = audio.play(mime, &asset.bytes, volume, offset_seconds)
    {
        app.set_status(error);
    }
}

pub(crate) fn stop_preview(app: &mut ScriptApp) {
    crate::speech::stop(app);
    if let Some(audio) = &mut app.audio {
        audio.stop();
    }
}

pub(crate) fn leave_preview(app: &mut ScriptApp) {
    stop_preview(app);
    app.studio.playing_since = None;
    app.studio.audio_shot.clear();
    app.studio.narrated_scene.clear();
}

fn moodboard(app: &mut ScriptApp, ui: &mut Ui, state: &mut Studio) {
    ui.heading("Moodboard");
    let rows = scene_rows(app);
    scene_picker(app, ui, state, &rows);
    if ui.button("Attach reference").clicked() {
        let target = if state.scene.is_empty() { json!({"place": true}) } else { json!({"scene": state.scene, "place": true}) };
        pick_media(app, state, target);
    }
    let cards = app.session.script.story.boards.clone();
    let story = &app.session.script.story;
    let assets: Vec<_> = story
        .assets
        .iter()
        .filter(|(_, a)| scriptcraft_engine::project::media_type(&a.name).is_some_and(|m| m.starts_with("image/")))
        .map(|(id, a)| (id.clone(), a.name.clone()))
        .collect();
    let mut commands = Vec::new();
    ui.horizontal(|ui| {
        if state.mood_zoom <= 0. {
            state.mood_zoom = (ui.available_width() / 567.).clamp(0.7, 1.65);
        }
        ui.add(egui::Slider::new(&mut state.mood_zoom, 0.4..=2.0).text("Zoom"));
        if ui.button("Reset view").clicked() {
            state.mood_pan = egui::Vec2::ZERO;
            state.mood_zoom = 1.0;
        }
        ui.menu_button("Place existing image", |ui| {
            for (id, name) in &assets {
                if ui.button(name).clicked() {
                    commands.push(("story.referenceCard", json!({"asset": id})));
                    ui.close();
                }
            }
        });
    });
    let z = state.mood_zoom;
    let (surface, _) = ui.allocate_exact_size(vec2(ui.available_width().max(300.0), (330. * state.mood_zoom).max(420.)), egui::Sense::hover());
    let bg = ui.interact(surface, ui.id().with("mood-canvas"), egui::Sense::drag());
    if bg.dragged() {
        state.mood_pan += ui.input(|i| i.pointer.delta());
    }
    let paint = ui.painter_at(surface);
    paint.rect_filled(surface, 4.0, app.tokens().desk);
    for (id, card) in &cards {
        let Some(asset) = story.assets.get(&card.asset) else { continue };
        let r = egui::Rect::from_min_size(surface.min + state.mood_pan + vec2(card.x, card.y) * z, vec2(160.0, 138.0) * z);
        if !surface.intersects(r) {
            continue;
        }
        let response = ui.interact(r.intersect(surface), ui.id().with(("reference", id)), egui::Sense::click_and_drag());
        let drag_key = response.id.with("offset");
        let delta = ui.ctx().data_mut(|d| {
            if response.dragged() {
                let delta = response.drag_delta() + d.get_temp::<egui::Vec2>(drag_key).unwrap_or_default();
                d.insert_temp(drag_key, delta);
                delta
            } else if response.drag_stopped() {
                let delta = d.get_temp::<egui::Vec2>(drag_key).unwrap_or_default();
                d.remove::<egui::Vec2>(drag_key);
                delta
            } else {
                egui::Vec2::ZERO
            }
        });
        if response.clicked() || response.drag_started() {
            state.reference_card.clone_from(id);
        }
        if response.drag_stopped() {
            commands.push(("story.referenceCard", json!({"id": id, "x": card.x + delta.x / z, "y": card.y + delta.y / z})));
        }
        let r = r.translate(delta);
        paint.rect_filled(r, 4.0, app.tokens().card);
        if let Some(tex) = texture(ui, &card.asset, &asset.bytes) {
            let image = egui::Rect::from_center_size(r.center() - vec2(0., 10.) * z, vec2(157., 114.) * z);
            let ratio = image.aspect_ratio() / tex.aspect_ratio().max(0.001);
            paint.image(
                tex.id(),
                image,
                egui::Rect::from_center_size(egui::pos2(0.5, 0.5), vec2(ratio.min(1.), (1. / ratio).min(1.))),
                Color32::WHITE,
            );
        }
        if id == &state.reference_card {
            paint.rect_stroke(r, 4., egui::Stroke::new(2., app.tokens().accent), egui::StrokeKind::Inside);
        }
        let label = &asset.name;
        paint.text(
            r.center_bottom() - vec2(0.0, 7.0),
            egui::Align2::CENTER_BOTTOM,
            label,
            egui::FontId::proportional((10.0 * z).max(10.)),
            app.tokens().text,
        );
    }
    let reference = cards.get(&state.reference_card).and_then(|c| story.assets.get(&c.asset)).map_or("Choose a reference card", |a| a.name.as_str());
    egui::ComboBox::from_id_salt("selected-reference").selected_text(reference).show_ui(ui, |ui| {
        for (id, card) in &cards {
            if let Some(asset) = story.assets.get(&card.asset) {
                ui.selectable_value(&mut state.reference_card, id.clone(), &asset.name);
            }
        }
    });
    if let Some(card) = cards.get(&state.reference_card) {
        let mut card = card.clone();
        let changed = ui.add(egui::TextEdit::singleline(&mut card.group).hint_text("Group")).changed()
            | ui.add(egui::TextEdit::multiline(&mut card.notes).hint_text("Notes")).changed();
        if changed {
            commands.push(("story.referenceCard", json!({"id": state.reference_card, "group": card.group, "notes": card.notes})));
        }
        if ui.button("Remove placement").clicked() {
            commands.push(("story.referenceCard", json!({"id": state.reference_card, "remove": true})));
        }
        let choices = ["scene", "character", "location", "idea"];
        ui.horizontal_wrapped(|ui| {
            for (i, name) in choices.into_iter().enumerate() {
                if ui.selectable_value(&mut state.ref_kind, i, name).changed() {
                    state.ref_target.clear();
                }
            }
        });
        let kind = choices.get(state.ref_kind).copied().unwrap_or("scene");
        let target = match kind {
            "character" => story.characters.get(&state.ref_target).map(|c| c.name.as_str()),
            "location" => story.locations.get(&state.ref_target).map(|l| l.name.as_str()),
            "idea" => state.ref_target.parse::<u32>().ok().and_then(|id| app.session.script.board.get(id)).map(|b| b.label()),
            _ => rows.iter().find(|row| value(row, "id") == state.ref_target).map(|row| value(row, "heading")),
        };
        if target.is_none() {
            state.ref_target.clear();
        }
        egui::ComboBox::from_id_salt("reference-target").selected_text(target.unwrap_or("Select link target")).show_ui(ui, |ui| match kind {
            "character" => {
                for (id, item) in &story.characters {
                    ui.selectable_value(&mut state.ref_target, id.clone(), &item.name);
                }
            }
            "location" => {
                for (id, item) in &story.locations {
                    ui.selectable_value(&mut state.ref_target, id.clone(), &item.name);
                }
            }
            "idea" => {
                for item in &app.session.script.board.beats {
                    ui.selectable_value(&mut state.ref_target, item.id.to_string(), item.label());
                }
            }
            _ => {
                for row in &rows {
                    ui.selectable_value(&mut state.ref_target, value(row, "id").into(), value(row, "heading"));
                }
            }
        });
        ui.horizontal(|ui| {
            for (label, remove) in [("Link", false), ("Unlink", true)] {
                if ui.add_enabled(!state.ref_target.is_empty(), egui::Button::new(label)).clicked() {
                    let mut args = json!({"asset": card.asset, "remove": remove});
                    args[kind] = if kind == "idea" { json!(state.ref_target.parse::<u32>().ok()) } else { json!(state.ref_target) };
                    commands.push(("story.reference", args));
                }
            }
        });
    }
    ui.collapsing("Palettes", |ui| {
        for (name, colours) in &story.palettes {
            ui.horizontal_wrapped(|ui| {
                if ui.button(name).clicked() {
                    state.palette_name.clone_from(name);
                }
                for &[r, g, b] in colours {
                    ui.colored_label(Color32::from_rgb(r, g, b), format!("#{r:02X}{g:02X}{b:02X}"));
                }
            });
        }
        ui.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(&mut state.palette_name).hint_text("Palette name"));
            ui.color_edit_button_srgb(&mut state.swatch);
            if ui.button("Add swatch").clicked() {
                let mut colours = story.palettes.get(&state.palette_name).cloned().unwrap_or_default();
                colours.push(state.swatch);
                commands.push(("story.palette", json!({"name": state.palette_name, "colours": colours})));
            }
            if ui.button("Remove palette").clicked() {
                commands.push(("story.palette", json!({"name": state.palette_name, "remove": true})));
            }
        });
    });
    for (cmd, params) in commands {
        app.run(cmd, params);
    }
}

fn preview(app: &mut ScriptApp, ui: &mut Ui, state: &mut Studio) {
    use scriptcraft_engine::animatic::{FPS, dialogue_lines, timeline};
    let mut reveal = None;
    let rows = scene_rows(app);
    ui.horizontal_wrapped(|ui| {
        ui.heading("Preview");
        scene_picker(app, ui, state, &rows);
        if ui.add_enabled(!state.scene.is_empty(), egui::Button::new("+  Add shot").frame(false)).clicked() {
            let label = rows.iter().find(|r| value(r, "id") == state.scene).map_or("", |row| value(row, "heading"));
            if let Ok(added) = app.execute("story.shot", json!({"scene":state.scene,"label":if label.is_empty(){"New shot"}else{label}})) {
                stop_preview(app);
                state.playing_since = None;
                state.audio_shot.clear();
                reveal = added["id"].as_str().map(str::to_owned);
            }
        }
        ui.menu_button(crate::theme::label("Export / Import", 13.).color(app.tokens().accent), |ui| {
            for (label, command) in [
                ("Export FilmCraft timeline", "ui.exportAnimatic"),
                ("Export BoardCraft scene list", "ui.exportScenes"),
                ("Export shot list", "ui.exportShots"),
            ] {
                if ui.button(label).clicked() {
                    app.run(command, json!({}));
                    ui.close();
                }
            }
            if ui.button("Import BoardCraft timeline…").clicked() {
                if let Some(host) = &app.host {
                    host.open_story_artifact(app.inbox.clone(), "otio");
                    app.board_import_pending = true;
                } else if let Some(path) = app.pick(false, "Import BoardCraft timeline", &["otio"], "") {
                    use std::io::Read as _;
                    let input = std::fs::File::open(path).and_then(|file| {
                        let mut text = String::new();
                        file.take((8 << 20) + 1).read_to_string(&mut text)?;
                        Ok(text)
                    });
                    match input {
                        Ok(text) => app.preview_board_import(text),
                        Err(error) => app.set_status(error.to_string()),
                    }
                }
                ui.close();
            }
        });
    });
    if let Some((text, report)) = app.board_import.take() {
        ui.label(format!("{} new panels, {} matching panels, {} skipped", report["added"], report["updated"], report["unmatched"]));
        if ui.button("Apply panel changes").clicked() {
            app.run("story.importBoard", json!({"text": text, "apply": true}));
        } else if !ui.button("Cancel import").clicked() {
            app.board_import = Some((text, report));
        }
    }
    if !state.scene.is_empty()
        && let Ok(estimate) = app.session.run("story.timing", &json!({"scene": state.scene}))
    {
        ui.small(format!("Selected scene estimate · {:.1} seconds", estimate["frames"].as_u64().unwrap_or(0) as f64 / FPS as f64));
    }
    let timeline = timeline(&app.session.script);
    let lines = dialogue_lines(&app.session.script, &timeline);
    let shots: Vec<_> = timeline.into_iter().map(|c| (c.shot.clone(), c.start, c.end)).collect();
    if let Some(id) = &reveal
        && let Some((_, start, _)) = shots.iter().find(|(s, _, _)| s.id == *id)
    {
        state.frame = *start as usize;
    }
    let total = shots.last().map_or(0, |(_, _, end)| *end);
    ui.weak(format!("Full timeline · {} shots · {:.1} seconds at {FPS} fps", shots.len(), total as f64 / FPS as f64));
    let now = ui.input(|i| i.time);
    let mut frame = (state.frame as u64).min(total.saturating_sub(1));
    if let Some(started) = state.playing_since {
        frame = ((now - started).max(0.0) * FPS as f64) as u64;
        if frame >= total {
            stop_preview(app);
            state.playing_since = None;
            frame = 0;
        } else {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(30));
        }
    }
    if let Some((shot, start, _)) = shots.iter().find(|(_, a, b)| *a <= frame && frame < *b) {
        let w = ui.available_width().min(ui.ctx().content_rect().height() * 0.86).clamp(280., 840.);
        let (r, _) = ui.allocate_exact_size(vec2(w, w * 9. / 16.), egui::Sense::hover());
        ui.painter().rect_filled(r, 4., Color32::BLACK);
        if let Some(key) = &shot.image {
            crate::workspace::picture(ui, app, key, r);
        } else {
            ui.painter().text(
                r.center(),
                egui::Align2::CENTER_CENTER,
                "Attach a frame to this shot",
                egui::FontId::proportional(15.),
                Color32::LIGHT_GRAY,
            );
        }
        let caption = if let Some(cues) = &shot.captions {
            let within = frame.saturating_sub(*start);
            cues.iter().find(|cue| u64::from(cue.start) <= within && within < u64::from(cue.end)).map(|cue| cue.text.as_str())
        } else {
            lines.iter().find(|line| line.start <= frame && frame < line.end).map(|line| line.text.as_str())
        };
        if let Some(text) = caption.filter(|s| !s.is_empty()) {
            let p = ui.painter().with_clip_rect(r);
            let galley = p.layout(text.to_owned(), egui::FontId::proportional(16.), Color32::WHITE, r.width() * 0.8);
            let caption_rect =
                egui::Rect::from_center_size(r.center_bottom() - vec2(0., 20. + galley.size().y * 0.5), galley.size() + vec2(20., 12.));
            p.rect_filled(caption_rect, 4., Color32::from_black_alpha(205));
            p.galley(caption_rect.min + vec2(10., 6.), galley, Color32::WHITE);
        }
    }
    ui.horizontal(|ui| {
        ui.colored_label(app.tokens().accent, timecode(frame, FPS));
        ui.weak(format!("/ {}", timecode(total, FPS)));
        if ui.add_enabled(total > 0, egui::Button::new(if state.playing_since.is_some() { "Pause" } else { "Play animatic" })).clicked() {
            if state.playing_since.take().is_some() {
                stop_preview(app);
            } else {
                state.playing_since = Some(now - frame as f64 / FPS as f64);
                state.audio_shot.clear();
                state.narrated_scene.clear();
            }
        }
        if ui.button("Rewind").clicked() {
            stop_preview(app);
            state.playing_since = None;
            frame = 0;
        }
    });
    if total > 0 {
        let seek = ui.add(egui::Slider::new(&mut frame, 0..=total.saturating_sub(1)).text("Frame"));
        if seek.changed() {
            if state.playing_since.is_some() {
                state.playing_since = Some(now - frame as f64 / FPS as f64);
            }
            stop_preview(app);
            state.audio_shot.clear();
            state.narrated_scene.clear();
        }
        ui.horizontal(|ui| {
            ui.heading("Storyboard");
            ui.weak(format!("{} shots", shots.len()));
        });
        egui::ScrollArea::horizontal().id_salt("shot-timeline").show(ui, |ui| {
            ui.horizontal(|ui| {
                for (shot, start, end) in &shots {
                    let selected = *start <= frame && frame < *end;
                    let width = ((*end - *start) as f32 * 1.4).clamp(84., 220.);
                    let (r, res) = ui.allocate_exact_size(vec2(width, 94.), egui::Sense::click());
                    ui.painter().rect_filled(r, 5., app.tokens().card);
                    if let Some(key) = &shot.image {
                        crate::workspace::picture(ui, app, key, egui::Rect::from_min_size(r.min + vec2(2., 2.), vec2(width - 4., 65.)));
                    }
                    ui.painter().text(
                        r.left_bottom() + vec2(8., -7.),
                        egui::Align2::LEFT_BOTTOM,
                        crate::chrome::elide(&shot.label, (width / 8.) as usize),
                        egui::FontId::proportional(12.),
                        app.tokens().text,
                    );
                    if selected {
                        if reveal.is_some() {
                            res.scroll_to_me(Some(egui::Align::Center));
                        }
                        ui.painter().rect_stroke(r, 5., egui::Stroke::new(2., app.tokens().accent), egui::StrokeKind::Inside);
                        let x = r.left() + width * (frame - *start) as f32 / (*end - *start).max(1) as f32;
                        ui.painter().vline(x, r.y_range(), egui::Stroke::new(1.5, app.tokens().accent));
                    }
                    if res.clicked() {
                        stop_preview(app);
                        state.playing_since = None;
                        frame = *start;
                    }
                }
            });
            ui.horizontal(|ui| {
                for (shot, start, end) in &shots {
                    let width = ((*end - *start) as f32 * 1.4).clamp(84., 220.);
                    let (r, _) = ui.allocate_exact_size(vec2(width, 26.), egui::Sense::hover());
                    let p = ui.painter().with_clip_rect(r.intersect(ui.clip_rect()));
                    let accent = app.tokens().accent;
                    let cue = |a: u64, b: u64, text: &str| {
                        let span = (*end - *start).max(1) as f32;
                        let lo = a.max(*start);
                        let hi = b.min(*end);
                        if hi <= lo {
                            return;
                        }
                        let region = egui::Rect::from_min_max(
                            r.left_top() + vec2(width * (lo - *start) as f32 / span, 1.),
                            r.left_bottom() + vec2(width * (hi - *start) as f32 / span, -1.),
                        );
                        p.rect_filled(region, 3., app.tokens().card.lerp_to_gamma(accent, 0.3));
                        p.with_clip_rect(region.intersect(ui.clip_rect())).text(
                            region.left_center() + vec2(5., 0.),
                            egui::Align2::LEFT_CENTER,
                            crate::chrome::elide(text, 30),
                            egui::FontId::proportional(11.),
                            app.tokens().text,
                        );
                    };
                    if let Some(cues) = &shot.captions {
                        for c in cues {
                            cue(*start + u64::from(c.start), *start + u64::from(c.end), &c.text);
                        }
                    } else {
                        for line in &lines {
                            cue(line.start, line.end, &line.text);
                        }
                    }
                }
            });
        });
    }
    state.frame = frame as usize;
    let current_line = lines.iter().find(|line| line.start <= frame && frame < line.end);
    if let Some(index) = shots.iter().position(|(_, start, end)| *start <= frame && frame < *end)
        && let Some((shot, start, _)) = shots.get(index)
    {
        if state.playing_since.is_some() {
            if state.audio_shot != shot.id {
                let offset = frame.saturating_sub(*start) as f64 / FPS as f64;
                if let Some(audio) = &mut app.audio {
                    audio.stop();
                }
                if let Some(id) = &shot.audio {
                    play_asset_at(app, id, 0.36, offset);
                }
                if let Some(id) = &shot.ambience {
                    play_asset_at(app, id, 0.24, offset);
                }
                state.audio_shot.clone_from(&shot.id);
            }
            let key = current_line.map(|line| line.paragraph.to_string()).unwrap_or_default();
            if state.narrated_scene != key {
                crate::speech::stop(app);
                if let Some(line) = current_line {
                    app.run("speech.play", json!({"from": line.paragraph, "to": line.paragraph, "headings": false, "action": false}));
                }
                state.narrated_scene = key;
            }
        }
        let mut label = shot.label.clone();
        let mut duration = shot.frames;
        let within = (frame - start) as u32;
        if let Some(captions) = &shot.captions {
            for caption in captions.iter().filter(|c| c.start <= within && within < c.end) {
                ui.label(&caption.text);
            }
        } else if let Some(line) = current_line {
            ui.label(&line.text);
        }
        ui.horizontal_wrapped(|ui| {
            let changed = ui.text_edit_singleline(&mut label).changed()
                | ui.add(egui::DragValue::new(&mut duration).range(1..=86400).suffix(" frames")).changed();
            if changed && !label.trim().is_empty() {
                app.run("story.shot", json!({"id": shot.id, "label": label, "frames": duration}));
            }
            for (label, role) in [("Attach frame", "frame"), ("Attach music", "music"), ("Attach ambience", "ambience")] {
                if ui.button(label).clicked() {
                    pick_media(app, state, json!({"shot": shot.id, "role": role}));
                }
            }
            if let Some((prev, position, _)) = index.checked_sub(1).and_then(|i| shots.get(i)).filter(|(a, _, _)| a.scene == shot.scene)
                && ui.button("Move earlier").clicked()
            {
                app.run("story.shot", json!({"id": shot.id, "before": prev.id}));
                state.frame = *position as usize;
            }
            if let Some((next, _, _)) = shots.get(index + 1).filter(|(a, _, _)| a.scene == shot.scene)
                && ui.button("Move later").clicked()
            {
                app.run("story.shot", json!({"id": next.id, "before": shot.id}));
                state.frame = (start + u64::from(next.frames)) as usize;
            }
            if ui.button("Delete shot").clicked() {
                stop_preview(app);
                state.playing_since = None;
                app.run("story.shot", json!({"id": shot.id, "remove": true}));
            }
        });
        ui.collapsing("Timed captions", |ui| {
            if let Some(mut captions) = shot.captions.clone() {
                let mut changed = false;
                let mut remove = None;
                for (i, caption) in captions.iter_mut().enumerate() {
                    ui.horizontal(|ui| {
                        changed |=
                            ui.add(egui::DragValue::new(&mut caption.start).range(0..=caption.end.saturating_sub(1)).prefix("Start ")).changed();
                        changed |= ui.add(egui::DragValue::new(&mut caption.end).range(caption.start + 1..=shot.frames).prefix("End ")).changed();
                        changed |= ui.text_edit_singleline(&mut caption.text).changed();
                        if ui.small_button("Remove").clicked() {
                            remove = Some(i);
                        }
                    });
                }
                if let Some(i) = remove {
                    captions.remove(i);
                    changed = true;
                }
                if ui.button("Add caption").clicked() {
                    captions.push(scriptcraft_doc::story::Caption { start: 0, end: shot.frames, text: String::new() });
                    changed = true;
                }
                if changed {
                    app.run("story.shot", json!({"id": shot.id, "captions": captions}));
                }
                if ui.button("Use screenplay captions").clicked() {
                    app.run("story.shot", json!({"id": shot.id, "captions": null}));
                }
            } else if ui.button("Edit timing manually").clicked() {
                let captions: Vec<_> = lines
                    .iter()
                    .filter_map(|line| {
                        let end = line.end.min(start + u64::from(shot.frames));
                        let begin = line.start.max(*start);
                        (end > begin).then(|| json!({"start": begin - start, "end": end - start, "text": line.text}))
                    })
                    .collect();
                app.run("story.shot", json!({"id": shot.id, "captions": captions}));
            }
        });
    }
}

fn timecode(frame: u64, fps: i64) -> String {
    let fps = fps.max(1) as u64;
    let seconds = frame / fps;
    format!("{:02}:{:02}:{:02}:{:02}", seconds / 3600, seconds / 60 % 60, seconds % 60, frame % fps)
}

fn sidebars(app: &mut ScriptApp, ui: &mut Ui, state: &mut Studio, view: View) {
    let t = app.tokens();
    let panel = egui::Frame::NONE.fill(t.panel).inner_margin(15);
    if matches!(view, View::Characters | View::Moodboard) && ui.available_width() > 1020. {
        egui::Panel::left("project resources").default_size(217.).frame(panel).show(ui, |ui| {
            egui::ScrollArea::vertical().id_salt(view.id()).show(ui, |ui| {
                if view == View::Characters {
                    ui.heading("Characters");
                    ui.separator();
                    let mut people: Vec<_> = app.session.script.story.characters.iter().collect();
                    people.sort_by_key(|(_, c)| &c.name);
                    for (id, c) in people {
                        let (r, res) = ui.allocate_exact_size(vec2(ui.available_width(), 53.), egui::Sense::click());
                        if state.character == *id || res.hovered() {
                            ui.painter().rect_filled(r, 5., t.panel.lerp_to_gamma(t.accent, 0.2));
                        }
                        let face = egui::Rect::from_center_size(r.left_center() + vec2(25., 0.), vec2(38., 38.));
                        if let Some(key) = c.references.first() {
                            crate::workspace::picture(ui, app, key, face);
                        } else {
                            crate::icons::paint(ui, crate::icons::Icon::People, face.shrink(6.), t.text_soft);
                        }
                        ui.painter().text(
                            r.left_center() + vec2(57., 0.),
                            egui::Align2::LEFT_CENTER,
                            crate::chrome::elide(&c.name, 14),
                            egui::FontId::proportional(13.),
                            t.text,
                        );
                        if res.clicked() {
                            state.character.clone_from(id);
                        }
                    }
                } else {
                    ui.heading("References");
                    ui.separator();
                    ui.add_space(10.);
                    let st = &app.session.script.story;
                    ui.weak("PROJECT MEDIA");
                    for (id, card) in &st.boards {
                        if let Some(asset) = st.assets.get(&card.asset) {
                            let (r, res) = ui.allocate_exact_size(vec2(ui.available_width(), 58.), egui::Sense::click());
                            if id == &state.reference_card || res.hovered() {
                                ui.painter().rect_filled(r, 4., t.panel.lerp_to_gamma(t.accent, 0.2));
                            }
                            crate::workspace::picture(ui, app, &card.asset, egui::Rect::from_min_size(r.min + vec2(6., 6.), vec2(64., 46.)));
                            ui.painter().text(
                                r.left_center() + vec2(80., 0.),
                                egui::Align2::LEFT_CENTER,
                                crate::chrome::elide(&asset.name, 14),
                                egui::FontId::proportional(12.),
                                t.text,
                            );
                            if res.clicked() {
                                state.reference_card.clone_from(id);
                            }
                        }
                    }
                    ui.separator();
                    ui.weak("PALETTES");
                    for (name, palette) in &st.palettes {
                        ui.label(name);
                        ui.horizontal_wrapped(|ui| {
                            for &[r, g, b] in palette {
                                let (swatch, _) = ui.allocate_exact_size(vec2(22., 22.), egui::Sense::hover());
                                ui.painter().rect_filled(swatch, 4., Color32::from_rgb(r, g, b));
                            }
                        });
                    }
                }
            });
        });
    }
    egui::Panel::right("workspace details").default_size(262.).min_size(206.).frame(panel).show(ui, |ui| {
        egui::ScrollArea::vertical().id_salt(view.id()).show(ui, |ui| {
            let doc = &app.session.script;
            let scene = doc.scenes().into_iter().find(|sc| doc.paras.get(sc.para).is_some_and(|h| h.scene_id == state.scene));
            match view {
                View::Characters => {
                    ui.heading("Knowledge");
                    ui.separator();
                    ui.add_space(10.);
                    if let Some(c) = doc.story.characters.get(&state.character) {
                        ui.strong(format!("What {} knows", c.name));
                        if let Some(sc) = &scene {
                            ui.weak(format!("As of scene {:02}", sc.index + 1));
                        }
                        if let Ok(result) = app.session.run("story.state", &json!({"scene":state.scene,"character":state.character})) {
                            for (title, key) in [("Facts", "knowledge"), ("Possessions", "possessions")] {
                                ui.add_space(16.);
                                ui.weak(title);
                                let mut empty = true;
                                for item in result[key].as_array().into_iter().flatten().filter_map(Value::as_str) {
                                    empty = false;
                                    ui.label(item);
                                }
                                if empty {
                                    ui.weak("None recorded");
                                }
                            }
                            for key in ["motivation", "secret", "belief", "arc"] {
                                let v = value(&result["profile"], key);
                                if !v.is_empty() {
                                    ui.add_space(16.);
                                    ui.weak(key.to_uppercase());
                                    ui.label(v);
                                }
                            }
                        }
                        ui.add_space(15.);
                        if ui.button("Edit continuity facts").clicked() {
                            split::set_view(app, View::Story);
                        }
                    }
                }
                View::Moodboard => {
                    ui.heading("Reference");
                    ui.separator();
                    let st = &doc.story;
                    if !st.boards.contains_key(&state.reference_card) {
                        state.reference_card = st.boards.keys().next().cloned().unwrap_or_default();
                    }
                    if let Some(card) = st.boards.get(&state.reference_card) {
                        if let Some(asset) = st.assets.get(&card.asset) {
                            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 134.), egui::Sense::hover());
                            crate::workspace::picture(ui, app, &card.asset, r);
                            ui.strong(&asset.name);
                        }
                        ui.add_space(18.);
                        let mut group = card.group.clone();
                        let mut notes = card.notes.clone();
                        ui.weak("Group");
                        let mut changed = ui.text_edit_singleline(&mut group).changed();
                        ui.add_space(10.);
                        ui.weak("Notes");
                        changed |= ui.add(egui::TextEdit::multiline(&mut notes).desired_rows(5)).changed();
                        if changed {
                            app.run("story.referenceCard", json!({"id":state.reference_card,"group":group,"notes":notes}));
                        }
                        ui.add_space(18.);
                        ui.weak("Linked scenes");
                        let key = app.session.script.story.boards.get(&state.reference_card).map(|card| card.asset.clone()).unwrap_or_default();
                        for sc in app.session.script.scenes() {
                            if let Some(h) = app.session.script.paras.get(sc.para)
                                && app.session.script.story.scenes.get(&h.scene_id).is_some_and(|p| p.references.contains(&key))
                                && ui.button(&sc.heading).clicked()
                            {
                                app.run("scene.goto", json!({"index":sc.index}));
                                split::show_page(app);
                            }
                        }
                    }
                }
                View::Story => {
                    ui.heading("Scene plan");
                    ui.separator();
                    if let Some(sc) = scene {
                        ui.strong(format!("{:02}    {}", sc.index + 1, sc.heading));
                        let mut plan = app.session.script.story.scenes.get(&state.scene).cloned().unwrap_or_default();
                        let original = plan.clone();
                        ui.add_space(18.);
                        ui.weak("Purpose");
                        ui.text_edit_multiline(&mut plan.purpose);
                        ui.add_space(10.);
                        ui.weak("Description");
                        ui.text_edit_multiline(&mut plan.description);
                        ui.add_space(15.);
                        ui.separator();
                        ui.weak("Storylines");
                        for track in plan.tracks() {
                            ui.colored_label(t.accent, track);
                        }
                        ui.add_space(12.);
                        ui.weak("Emotion");
                        for (i, level) in plan.emotions.iter_mut().enumerate() {
                            let (name, c) = crate::workspace::emotion(i, t.dark);
                            ui.horizontal(|ui| {
                                ui.add(egui::Slider::new(level, 0..=100));
                                ui.colored_label(c, name);
                            });
                        }
                        if plan != original {
                            app.run("story.plan", json!({"scene":state.scene,"plan":plan}));
                        }
                        ui.add_space(10.);
                        ui.separator();
                        scene_cast(app, ui, &sc);
                        ui.add_space(16.);
                        if ui.button("Open in script").clicked() {
                            app.run("scene.goto", json!({"index":sc.index}));
                            split::show_page(app);
                        }
                    }
                }
                View::Preview => {
                    ui.heading("Shot");
                    ui.separator();
                    let timeline = scriptcraft_engine::animatic::timeline(doc);
                    if let Some(c) = timeline.iter().find(|c| c.start <= state.frame as u64 && (state.frame as u64) < c.end) {
                        let shot = c.shot;
                        ui.strong(&shot.label);
                        if let Some((i, sc)) =
                            doc.scenes().iter().enumerate().find(|(_, s)| doc.para(s.para).is_some_and(|p| p.scene_id == shot.scene))
                        {
                            ui.weak(format!("Scene {} · {}", i + 1, sc.heading));
                        }
                        ui.add_space(10.);
                        ui.weak("Duration");
                        let mut n = shot.frames;
                        let id = shot.id.clone();
                        let audio = [("Music", shot.audio.clone()), ("Ambience", shot.ambience.clone())];
                        let captions = shot.captions.clone();
                        if ui.add(egui::DragValue::new(&mut n).range(1..=86_400).suffix(" frames")).changed() {
                            app.run("story.shot", json!({"id":id,"frames":n}));
                        }
                        if ui.button("Replace frame").clicked() {
                            pick_media(app, state, json!({"shot":id,"role":"frame"}));
                        }
                        ui.add_space(14.);
                        ui.weak("Timed captions");
                        if let Some(cues) = captions {
                            for cue in cues {
                                ui.label(cue.text);
                            }
                        } else {
                            ui.label("From screenplay");
                        }
                        ui.add_space(16.);
                        ui.separator();
                        for (role, asset) in audio {
                            ui.add_space(10.);
                            ui.weak(role);
                            let label = asset.and_then(|key| app.session.script.story.assets.get(&key)).map_or("Attach audio", |a| &a.name);
                            if ui.button(label).clicked() {
                                pick_media(app, state, json!({"shot":id,"role":role.to_lowercase()}));
                            }
                        }
                    }
                }
                _ => {}
            }
        });
    });
}

fn scene_cards(app: &mut ScriptApp, ui: &mut Ui, state: &mut Studio) {
    let t = app.tokens();
    let cards = app.session.script.scenes();
    let width = ((ui.available_width() - 40.) / 4.).clamp(175., 240.);
    ui.add_space(12.);
    egui::ScrollArea::horizontal().id_salt("story scene cards").show(ui, |ui| {
        ui.horizontal(|ui| {
            for sc in &cards {
                let (rect, response) = ui.allocate_exact_size(vec2(width, 224.), egui::Sense::click());
                let Some(h) = app.session.script.paras.get(sc.para) else { continue };
                let active = state.scene == h.scene_id;
                let p = ui.painter_at(rect);
                p.rect_filled(rect, 7., t.card);
                let mut y = rect.top() + 46.;
                if let Some(key) = crate::workspace::scene_image(&app.session.script, sc) {
                    crate::workspace::picture(ui, app, key, egui::Rect::from_min_size(rect.min + vec2(2., 2.), vec2(width - 4., 89.)));
                    y = rect.top() + 101.;
                }
                let badge = egui::Rect::from_min_size(rect.min + vec2(10., 8.), vec2(32., 22.));
                p.rect_filled(badge, 4., Color32::from_black_alpha(180));
                p.text(badge.center(), egui::Align2::CENTER_CENTER, format!("{:02}", sc.index + 1), egui::FontId::proportional(12.), Color32::WHITE);
                let pos = egui::pos2(rect.left() + 12., y);
                let (_, name, _) = scriptcraft_doc::heading_parts(&sc.heading);
                p.text(pos, egui::Align2::LEFT_TOP, crate::chrome::elide(&name, 21), egui::FontId::proportional(14.), t.text);
                let plan = app.session.script.story.scenes.get(&h.scene_id);
                let desc = plan.map(|p| p.description.as_str()).filter(|s| !s.is_empty()).unwrap_or(&sc.summary);
                let g = p.layout(crate::chrome::elide(desc, 88), egui::FontId::proportional(12.), t.text, width - 24.);
                p.with_clip_rect(rect.shrink2(vec2(0., 31.)).intersect(ui.clip_rect())).galley(pos + vec2(0., 24.), g, t.text);
                if let Some(label) = plan.and_then(|p| p.tracks().next()) {
                    p.text(
                        rect.left_bottom() + vec2(12., -10.),
                        egui::Align2::LEFT_BOTTOM,
                        crate::chrome::elide(label, 22),
                        egui::FontId::proportional(12.),
                        t.accent,
                    );
                }
                if active {
                    p.rect_stroke(rect, 7., egui::Stroke::new(2., t.accent), egui::StrokeKind::Inside);
                    if state.follow_card {
                        response.scroll_to_me(None);
                        state.follow_card = false;
                    }
                }
                if response.clicked() {
                    state.scene.clone_from(&h.scene_id);
                    app.run("scene.goto", json!({"index":sc.index}));
                }
                if response.double_clicked() {
                    split::show_page(app);
                }
            }
        });
    });
    ui.add_space(12.);
}
