//! Desktop navigation and the connected scene notes / screenplay / timeline layout.
use crate::{
    ScriptApp, View,
    chrome::elide,
    icons::{self, Icon},
    studio,
};
use egui::{Align2, Color32, FontId, Frame, Panel, Rect, RichText, ScrollArea, Sense, Stroke, StrokeKind, Ui, pos2, vec2};
use scriptcraft_doc::{Scene, Script, StructureKind, story::EMOTIONS};
use serde_json::json;

pub struct Writing {
    pub combined: bool,
    pub script_zoom: Option<f32>,
    pub tint: bool,
    pub fit_on_open: bool,
    pub center_scene: bool,
    emotion_scene: Option<String>,
    held_choice: Option<egui::Key>,
    last: Option<usize>,
    search: String,
    filter: bool,
}
impl Default for Writing {
    fn default() -> Self {
        Self {
            combined: false,
            script_zoom: None,
            tint: true,
            fit_on_open: false,
            center_scene: false,
            emotion_scene: None,
            held_choice: None,
            last: None,
            search: String::new(),
            filter: false,
        }
    }
}

pub fn rail(app: &mut ScriptApp, ui: &mut Ui) {
    let t = app.tokens();
    let narrow = ui.available_width() < 860.;
    let width = if narrow { 48. } else { 76. };
    Panel::left("workspace rail").exact_size(width).resizable(false).frame(Frame::NONE.fill(t.chrome.lerp_to_gamma(t.panel, 0.55))).show(ui, |ui| {
        let available_height = ui.available_height();
        let height = ((available_height - 140.) / 8.).clamp(39., 68.);
        ScrollArea::vertical().id_salt("workspaces").show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.;
            ui.add_space(6.);
            for (view, label, icon, command) in [
                (View::Series, "Series", Icon::Series, "ui.view.series"),
                (View::BeatBoard, "Ideas", Icon::Beats, "ui.view.beats"),
                (View::Story, "Story", Icon::Cards, "ui.view.story"),
                (View::Characters, "Characters", Icon::People, "ui.view.characters"),
                (View::Page, "Script", Icon::Page, "ui.view.page"),
                (View::Moodboard, "Moodboard", Icon::Image, "ui.view.moodboard"),
                (View::Preview, "Preview", Icon::Play, "ui.view.preview"),
                (View::BeatBoard, "Graveyard", Icon::Archive, "ui.view.beats"),
            ] {
                if label == "Graveyard" {
                    ui.add_space(16.);
                }
                let on = crate::split::active_view(app) == view && (view != View::BeatBoard || app.board.graveyard == (label == "Graveyard"));
                let (r, response) = ui.allocate_exact_size(vec2(width, height), Sense::click());
                let col = if on { t.accent } else { t.text };
                if on || response.hovered() {
                    ui.painter().rect_filled(r.shrink2(vec2(5., 4.)), 7., if on { t.panel.lerp_to_gamma(t.accent, 0.2) } else { t.card });
                }
                if on {
                    ui.painter().rect_filled(Rect::from_center_size(r.left_center() + vec2(1.5, 0.), vec2(3., height * 0.47)), 1., t.accent);
                }
                let label_visible = !narrow && height >= 50.;
                icons::paint(ui, icon, Rect::from_center_size(r.center() - vec2(0., if label_visible { 9. } else { 0. }), vec2(24., 24.)), col);
                if label_visible {
                    ui.painter().text(
                        r.center() + vec2(0., 13.),
                        Align2::CENTER_CENTER,
                        app.prefs.appearance.language.text(label),
                        FontId::proportional(11.),
                        col,
                    );
                }
                if response.on_hover_text(label).clicked() {
                    app.run(command, json!({"graveyard": label=="Graveyard"}));
                }
                if view == View::Series {
                    ui.separator();
                    ui.add_space(3.);
                }
            }
            ui.add_space((available_height - height * 8. - 116.).max(6.));
            ui.vertical_centered(|ui| {
                if icons::button(ui, Icon::Save, "Save project", false).clicked() {
                    app.run("ui.save", json!({}));
                }
                if icons::button(ui, if t.dark { Icon::Sun } else { Icon::Moon }, "Switch theme", false).clicked() {
                    app.run("ui.theme.toggle", json!({}));
                }
                if ui.add(egui::Button::new("?").frame(false).min_size(vec2(26., 26.))).on_hover_text("About StoryCraft").clicked() {
                    app.run("ui.about", json!({}));
                }
            });
        });
    });
}
pub fn focus_bar(app: &mut ScriptApp, ui: &mut Ui) {
    Panel::top("draft focus").show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.toggle_value(&mut app.studio.focus, "Imperfect draft");
            if ui.button("Save").clicked() {
                app.run("ui.save", json!({}));
            }
        });
    });
}
pub fn tabs(app: &mut ScriptApp, ui: &mut Ui) {
    for (label, cmd, on) in [("Script", "ui.view.page", !app.combined()), ("Studio", "ui.view.studio", app.combined())] {
        if ui
            .add(
                egui::Button::selectable(
                    on,
                    crate::theme::label(label, 13.).color(if on && !app.dark {
                        Color32::WHITE
                    } else if on {
                        app.tokens().accent
                    } else {
                        app.tokens().text
                    }),
                )
                .min_size(vec2(94., 32.)),
            )
            .clicked()
        {
            app.run(cmd, json!({}));
        }
    }
}
const COLOURS: [[u8; 3]; 5] = [[182, 166, 255], [255, 155, 200], [255, 152, 142], [244, 195, 117], [122, 214, 201]];
fn colour(i: usize, dark: bool) -> Color32 {
    let [r, g, b] = COLOURS.get(i).copied().unwrap_or([167, 168, 180]);
    let c = Color32::from_rgb(r, g, b);
    if dark { c } else { c.lerp_to_gamma(Color32::BLACK, 0.49) }
}
pub fn mood(script: &Script, heading: usize) -> Option<usize> {
    let id = &script.paras.get(heading)?.scene_id;
    script.story.scenes.get(id)?.emotions.iter().enumerate().filter(|(_, n)| **n > 0).max_by_key(|(_, n)| **n).map(|(i, _)| i)
}
pub fn emotion(i: usize, dark: bool) -> (&'static str, Color32) {
    (EMOTIONS.get(i).copied().unwrap_or("Unrated"), colour(i, dark))
}

pub fn picture(ui: &Ui, app: &ScriptApp, key: &str, r: Rect) {
    let Some(asset) = app.session.script.story.assets.get(key) else { return };
    let Some(tex) = studio::texture(ui, key, &asset.bytes) else { return };
    let ratio = r.aspect_ratio() / tex.aspect_ratio().max(0.001);
    let uv = Rect::from_center_size(pos2(0.5, 0.5), vec2(ratio.min(1.), (1. / ratio).min(1.)));
    egui::Image::new((tex.id(), r.size())).uv(uv).corner_radius(5.).paint_at(ui, r);
}

fn location_label(location: &str) -> String {
    let mut chars = location.chars();
    chars.next().into_iter().flat_map(char::to_uppercase).chain(chars.flat_map(char::to_lowercase)).collect()
}

pub fn scene_image<'a>(script: &'a Script, scene: &Scene) -> Option<&'a str> {
    let h = script.paras.get(scene.para)?;
    let valid = |key: &&String| {
        script.story.assets.get(*key).is_some_and(|a| scriptcraft_engine::project::media_type(&a.name).is_some_and(|m| m.starts_with("image/")))
    };
    script
        .story
        .scenes
        .get(&h.scene_id)
        .into_iter()
        .flat_map(|p| &p.references)
        .chain(h.beats.iter().filter_map(|id| script.story.ideas.get(id)).flat_map(|b| &b.assets))
        .chain(script.story.shots.iter().filter(|s| s.scene == h.scene_id).filter_map(|s| s.image.as_ref()))
        .find(valid)
        .map(String::as_str)
}

fn jump(app: &mut ScriptApp, index: usize) {
    app.run("scene.goto", json!({"index":index}));
    app.canvas.scroll_to_caret = true;
}
fn assign(app: &mut ScriptApp, sc: &Scene, i: Option<usize>) {
    let script = &app.session.script;
    let Some(h) = script.paras.get(sc.para) else { return };
    let mut plan = script.story.scenes.get(&h.scene_id).cloned().unwrap_or_default();
    if let Some(i) = i {
        for (j, n) in plan.emotions.iter_mut().enumerate() {
            *n = if j == i { 100 } else { (*n).min(99) };
        }
    } else {
        plan.emotions.fill(0);
    }
    app.run("story.plan", json!({"scene":h.scene_id,"plan":plan}));
}

const EMOTION_HINT: &str = "Tap Alt, then 1–5 to set the scene emotion or 6 to clear";

fn current_scene(app: &ScriptApp) -> Option<Scene> {
    let doc = &app.session.script;
    // Studio displays the first scene while the caret is in a preamble such as FADE IN.
    let index = doc.scene_of(app.session.sel.focus.para).or_else(|| app.combined().then_some(0))?;
    doc.scenes().get(index).cloned()
}

pub fn emotion_keys(app: &mut ScriptApp, ctx: &egui::Context) {
    use egui::{Event, Key, Modifiers};
    if !matches!(crate::split::active_view(app), View::Page | View::Story)
        || app.find.is_some()
        || app.note_editor.is_some()
        || app.board.editor.is_some()
        || app.character_form.is_some()
        || app.forms.show
        || app.confirm_close
        || app.confirm_replace.is_some()
        || app.title_dialog
        || app.element_dialog
        || app.production.page_setup
        || app.production.revisions
        || app.production.print.is_some()
        || app.about
        || app.canvas.picker.is_some()
        || app.split.canvas.picker.is_some()
        || !ctx.input(|i| i.focused)
        || egui::Popup::is_any_open(ctx)
        || ctx.memory(|m| m.top_modal_layer().is_some())
        || ctx.memory(|m| m.focused()).is_some_and(|id| egui::TextEdit::load_state(ctx, id).is_some())
    {
        app.writing.emotion_scene = None;
        app.writing.held_choice = None;
        return;
    }
    let mut choice = None;
    ctx.input_mut(|input| {
        let mut consumed = std::collections::BTreeSet::new();
        for (index, event) in input.events.iter().enumerate() {
            let Event::Key { key, pressed, repeat, modifiers, .. } = *event else {
                if matches!(event, Event::Paste(_) | Event::Ime(_) | Event::WindowFocused(false)) {
                    app.writing.emotion_scene = None;
                }
                continue;
            };
            if !pressed {
                if app.writing.held_choice == Some(key) {
                    app.writing.held_choice = None;
                }
                continue;
            }
            let plain = matches!(modifiers, Modifiers::NONE | Modifiers::ALT);
            if plain && matches!(key, Key::AltLeft | Key::AltRight) {
                if !repeat && app.writing.emotion_scene.take().is_none() {
                    app.writing.emotion_scene = current_scene(app).and_then(|sc| app.session.script.para(sc.para).map(|h| h.scene_id.clone()));
                }
                consumed.insert(index);
                continue;
            }
            let target = app.writing.emotion_scene.take();
            if target.is_some() && key == Key::Escape {
                consumed.insert(index);
                continue;
            }
            let Some(number) = key.name().parse::<usize>().ok().filter(|n| (1..=EMOTIONS.len() + 1).contains(n)) else { continue };
            if !plain || (target.is_none() && !modifiers.alt && !(repeat && app.writing.held_choice == Some(key))) {
                continue;
            }
            if !repeat && let Some(sc) = current_scene(app) {
                let Some(h) = app.session.script.para(sc.para) else { continue };
                if target.is_some_and(|id| id != h.scene_id) {
                    continue;
                }
                choice = Some((sc, (number <= EMOTIONS.len()).then_some(number - 1)));
                app.writing.held_choice = Some(key);
            }
            consumed.insert(index);
            // Browser text arrives before its key event, native text after it.
            let text = if cfg!(target_arch = "wasm32") { index.checked_sub(1) } else { index.checked_add(1) };
            if let Some(i) = text
                && matches!(input.events.get(i), Some(Event::Text(s)) if s == key.name())
            {
                consumed.insert(i);
            }
        }
        if !consumed.is_empty() {
            let mut index = 0;
            input.events.retain(|_| {
                let keep = !consumed.contains(&index);
                index += 1;
                keep
            });
        }
    });
    if let Some((sc, emotion)) = choice {
        assign(app, &sc, emotion);
    }
}

pub fn emotion_choices(app: &mut ScriptApp, ctx: &egui::Context) {
    let Some(target) = app.writing.emotion_scene.as_ref() else { return };
    let Some(sc) = current_scene(app).filter(|sc| app.session.script.para(sc.para).is_some_and(|h| &h.scene_id == target)) else {
        app.writing.emotion_scene = None;
        return;
    };
    let current = mood(&app.session.script, sc.para);
    let mut choice = None;
    let area = egui::Area::new(egui::Id::new("scene emotion shortcuts"))
        .order(egui::Order::Foreground)
        .movable(false)
        .anchor(Align2::CENTER_BOTTOM, vec2(0., -48.))
        .show(ctx, |ui| {
            Frame::popup(ui.style()).inner_margin(12).show(ui, |ui| {
                ui.set_width((ctx.content_rect().width() - 64.).clamp(240., 600.));
                ui.horizontal(|ui| {
                    ui.strong(format!("Scene {:02}  ·  {}", sc.index + 1, elide(&sc.heading, 44)));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.weak("Esc to cancel");
                    });
                });
                ui.add_space(5.);
                ui.horizontal_wrapped(|ui| {
                    for (i, name) in EMOTIONS.iter().copied().chain(["Clear"]).enumerate() {
                        let value = (i < EMOTIONS.len()).then_some(i);
                        let label = RichText::new(format!("{}  {name}", i + 1)).color(if value == current && !app.dark {
                            Color32::WHITE
                        } else {
                            colour(i, app.dark)
                        });
                        if ui.selectable_label(value == current, label).clicked() {
                            choice = Some(value);
                        }
                    }
                });
            });
        });
    if let Some(value) = choice {
        assign(app, &sc, value);
        app.writing.emotion_scene = None;
    } else if area.response.clicked_elsewhere() {
        app.writing.emotion_scene = None;
    }
}
fn menu(app: &mut ScriptApp, ui: &mut Ui, sc: &Scene) {
    let current = mood(&app.session.script, sc.para);
    for (i, name) in EMOTIONS.iter().enumerate() {
        if ui.selectable_label(current == Some(i), RichText::new(*name).color(colour(i, app.dark))).clicked() {
            assign(app, sc, Some(i));
            ui.close();
        }
    }
    if ui.button("Clear emotions").clicked() {
        assign(app, sc, None);
        ui.close();
    }
}
fn add_note(app: &mut ScriptApp, i: usize) {
    jump(app, i);
    crate::annotations::open_new_note(app);
}
fn card_text(p: &egui::Painter, r: Rect, text: &str, font: FontId, color: Color32, rows: usize) {
    let mut job = egui::text::LayoutJob::simple(text.to_owned(), font, color, r.width().max(1.));
    job.wrap.max_rows = rows.max(1);
    let galley = p.layout_job(job);
    p.with_clip_rect(r.intersect(p.clip_rect())).galley(r.min, galley, color);
}

fn note_card(app: &mut ScriptApp, ui: &mut Ui, sc: &Scene, size: egui::Vec2, active: bool, follow: bool) {
    let t = app.tokens();
    let doc = &app.session.script;
    let Some(h) = doc.paras.get(sc.para) else { return };
    let plan = doc.story.scenes.get(&h.scene_id);
    let text = doc
        .paras
        .get(sc.para..sc.end)
        .unwrap_or_default()
        .iter()
        .flat_map(|p| &p.notes)
        .next()
        .map(|n| n.text.as_str())
        .or_else(|| plan.map(|p| p.description.as_str()).filter(|s| !s.is_empty()))
        .unwrap_or("Double-click to add a note");
    let (_, location, _) = scriptcraft_doc::heading_parts(&sc.heading);
    let title = if !sc.summary.is_empty() {
        &sc.summary
    } else if location.is_empty() {
        "Untitled scene"
    } else {
        &location
    };
    let (label, col) = emotion(mood(doc, sc.para).unwrap_or(5), t.dark);
    let image = scene_image(doc, sc);
    let w = size.x;
    let height = if image.is_some() { size.y } else { size.y.min(145.) };
    let (rect, response) = ui.allocate_exact_size(vec2(w, height), Sense::click());
    let p = ui.painter();
    let fill = t.card.lerp_to_gamma(
        col,
        if active {
            0.17
        } else if response.hovered() {
            0.08
        } else {
            0.
        },
    );
    p.rect_filled(rect, 7., fill);
    let mut y = rect.top() + 14.;
    if let Some(img) = image {
        let image_height = (height * 0.32).clamp(48., 69.);
        picture(ui, app, img, Rect::from_min_size(rect.min + vec2(1., 1.), vec2(w - 2., image_height)));
        y += image_height + 1.;
    } else {
        y += 1.;
    }
    p.rect_stroke(rect, 7., if active { Stroke::new(2., col) } else { Stroke::new(1., t.chrome_line) }, StrokeKind::Inside);
    let badge = Rect::from_min_size(rect.min + vec2(10., 9.), vec2(31., 21.));
    p.rect_filled(badge, 4., Color32::from_black_alpha(184));
    p.text(badge.center(), Align2::CENTER_CENTER, format!("{:02}", sc.index + 1), crate::theme::semibold(12.), Color32::WHITE);
    let tx = rect.left() + 15.;
    let offset = if image.is_none() { 38. } else { 0. };
    let title_rect = Rect::from_min_size(pos2(tx + offset, y - 2.), vec2((w - 30. - offset).max(1.), 22.));
    card_text(p, title_rect, title, crate::theme::semibold(16.), t.text, 1);
    let body = Rect::from_min_max(pos2(tx, y + 25.), rect.right_bottom() - vec2(14., 41.));
    card_text(p, body, &elide(text, 190), FontId::proportional(13.), t.text_soft, (body.height() / 17.) as usize);
    if response.has_focus() {
        response.show_tooltip_text(format!("{title}\n{text}"));
    }
    let response = response.on_hover_text(format!("{title}\n{text}"));
    p.circle_filled(pos2(tx + 4., rect.bottom() - 21.), 4., col);
    p.text(pos2(tx + 15., rect.bottom() - 21.), Align2::LEFT_CENTER, label, crate::theme::semibold(12.), col);
    p.text(
        rect.right_bottom() - vec2(14., 21.),
        Align2::RIGHT_CENTER,
        elide(&location_label(&location), ((w - 134.) / 8.).max(0.) as usize),
        FontId::proportional(11.),
        t.text_soft,
    );
    if follow && active {
        ui.scroll_to_rect(rect.expand(8.), Some(egui::Align::Max));
    }
    if response.clicked() {
        jump(app, sc.index);
    }
    if response.double_clicked() {
        let existing = app.session.script.note_refs().iter().position(|r| (sc.para..sc.end).contains(&r.para));
        if let Some(k) = existing {
            crate::annotations::open_note(app, k);
        } else {
            add_note(app, sc.index);
        }
    }
    response.on_hover_text("Jump to scene · Double-click to edit · Right-click for emotion and references").context_menu(|ui| {
        if ui.button("Add note…").clicked() {
            add_note(app, sc.index);
            ui.close();
        }
        if ui.button("Attach reference…").clicked() {
            if let Some(h) = app.session.script.paras.get(sc.para) {
                let params = json!({"scene":h.scene_id});
                let mut state = std::mem::take(&mut app.studio);
                studio::pick_media(app, &mut state, params);
                app.studio = state;
            }
            ui.close();
        }
        ui.separator();
        menu(app, ui, sc);
    });
}
fn act(script: &Script, scene: &Scene) -> Option<String> {
    script.paras.get(scene.para)?.structure.iter().find(|pt| pt.kind == StructureKind::Act).map(|pt| pt.title.clone())
}

fn notes(app: &mut ScriptApp, ui: &mut Ui, scenes: &[Scene], current: usize, follow: bool) {
    ui.horizontal(|ui| {
        ui.heading("Scene notes");
        ui.weak(scenes.len().to_string());
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.add(egui::Button::new("+  Add note").frame(false)).clicked() {
                add_note(app, current);
            }
            if icons::button(ui, Icon::Find, "Find a scene", app.writing.filter).clicked() {
                app.writing.filter ^= true;
            }
        });
    });
    if app.writing.filter {
        ui.add(egui::TextEdit::singleline(&mut app.writing.search).hint_text("Heading or summary").desired_width(f32::INFINITY));
    }
    ui.separator();
    let row_height = ((ui.available_height() - 70.) / 2.).clamp(176., 215.);
    ScrollArea::vertical().id_salt("studio-notes").auto_shrink([false, false]).show(ui, |ui| {
        let q = app.writing.search.to_lowercase();
        let filtered = app.writing.filter && !q.is_empty();
        let mut index = 0;
        let cols = if ui.available_width() > 465. { 2 } else { 1 };
        let w = ((ui.available_width() - 12. * (cols - 1) as f32) / cols as f32).max(130.);
        while index < scenes.len() {
            let group = scenes.get(index).and_then(|s| act(&app.session.script, s)).unwrap_or_else(|| "Scenes".to_string());
            let end = scenes.iter().skip(index + 1).find(|sc| act(&app.session.script, sc).is_some()).map_or(scenes.len(), |sc| sc.index);
            let group_scenes: Vec<_> = scenes
                .get(index..end)
                .unwrap_or_default()
                .iter()
                .filter(|sc| !filtered || sc.heading.to_lowercase().contains(&q) || sc.summary.to_lowercase().contains(&q))
                .collect();
            if !group_scenes.is_empty() {
                ui.add_space(5.);
                ui.horizontal(|ui| {
                    ui.label(crate::theme::label(&group, 13.));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.weak(format!("{} scenes", group_scenes.len()));
                    });
                });
                ui.add_space(7.);
                for row in group_scenes.chunks(cols) {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 12.;
                        for sc in row {
                            note_card(app, ui, sc, vec2(w, row_height), sc.index == current, follow);
                        }
                    });
                    ui.add_space(10.);
                }
            }
            index = end.max(index + 1);
        }
        if scenes.is_empty() {
            ui.label("Write a scene heading to start your timeline.");
        }
    });
}

fn timeline(app: &mut ScriptApp, ui: &mut Ui, scenes: &[Scene], current: usize, follow: bool) {
    let t = app.tokens();
    ui.horizontal(|ui| {
        ui.heading("Scene timeline");
        ui.separator();
        if ui.available_width() > 500.
            && let Some(book) = &app.session.script.story.series
            && let Some(e) = book.episode(&book.active)
        {
            ui.weak(format!("{}   /   {}", e.code, elide(&e.title, 30)));
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.add_enabled(current + 1 < scenes.len(), egui::Button::new("›")).clicked() {
                jump(app, current + 1);
            }
            if ui.add_enabled(current > 0, egui::Button::new("‹")).clicked() {
                jump(app, current.saturating_sub(1));
            }
            ui.weak(format!("{} scenes    ·    {} pages", scenes.len(), app.session.layout().script_pages()));
        });
    });
    ui.add_space(8.);
    let step = (ui.available_width() / scenes.len().max(1) as f32).clamp(100., 184.);
    let h = (ui.available_height() - 1.).clamp(80., 138.);
    ScrollArea::horizontal().id_salt("timeline").auto_shrink([false, false]).show_viewport(ui, |ui, v| {
        let (full, _) = ui.allocate_exact_size(vec2(step * scenes.len() as f32, h), Sense::hover());
        let start = (v.left() / step).max(0.) as usize;
        let cols = (v.width() / step).ceil() as usize + 2;
        let mut group_start = 0;
        let mut name = "Scenes".to_string();
        for (i, sc) in scenes.iter().enumerate() {
            if let Some(title) = act(&app.session.script, sc) {
                group_start = i;
                name = title;
            }
            if i + 1 == scenes.len() || scenes.get(i + 1).and_then(|n| act(&app.session.script, n)).is_some() {
                let r = Rect::from_min_size(full.min + vec2(step * group_start as f32, 0.), vec2((i + 1 - group_start) as f32 * step - 4., 24.));
                if ui.is_rect_visible(r) {
                    let p = ui.painter().with_clip_rect(r.intersect(ui.clip_rect()));
                    p.rect_filled(r, 4., t.card);
                    p.text(
                        pos2(r.left().max(ui.clip_rect().left()) + 10., r.center().y),
                        Align2::LEFT_CENTER,
                        &name,
                        FontId::proportional(12.),
                        t.text,
                    );
                }
            }
            let r = Rect::from_min_size(full.min + vec2(step * i as f32, 30.), vec2(step - 4., h - 30.));
            if i == current && follow {
                ui.scroll_to_rect(r, None);
            }
            if i < start || i >= start.saturating_add(cols) {
                continue;
            }
            let response = ui.interact(r, ui.id().with(("timeline", i)), Sense::click());
            let (label, col) = emotion(mood(&app.session.script, sc.para).unwrap_or(5), app.dark);
            let p = ui.painter().with_clip_rect(r.intersect(ui.clip_rect()));
            p.rect_filled(r, 5., t.chrome.lerp_to_gamma(col, if response.hovered() || current == i { 0.35 } else { 0.22 }));
            p.rect_filled(Rect::from_min_size(r.min, vec2(r.width(), 3.)), 1., col);
            if current == i {
                p.rect_stroke(r, 5., Stroke::new(2., col), StrokeKind::Inside);
            }
            p.text(r.min + vec2(10., 9.), Align2::LEFT_TOP, format!("{:02}", i + 1), FontId::proportional(12.), col);
            let (_, place, _) = scriptcraft_doc::heading_parts(&sc.heading);
            let s = if place.is_empty() { "Untitled" } else { &place };
            let title = location_label(s);
            let body = Rect::from_min_max(r.min + vec2(9., 26.), r.max - vec2(8., 3.));
            card_text(&p, body, &title, crate::theme::semibold(12.), t.text, (body.height() / 16.) as usize);
            p.text(r.right_top() + vec2(-8., 9.), Align2::RIGHT_TOP, label, FontId::proportional(11.), col);
            if response.has_focus() {
                response.show_tooltip_text(&sc.heading);
            }
            if response.clicked() {
                jump(app, i);
            }
            response.on_hover_text(&sc.heading).context_menu(|ui| menu(app, ui, sc));
        }
    });
}

pub fn panels(app: &mut ScriptApp, ui: &mut Ui) {
    let t = app.tokens();
    let scenes = app.session.script.scenes();
    let current = app.session.script.scene_of(app.session.sel.focus.para).unwrap_or(0);
    let follow = app.writing.last.replace(current) != Some(current);
    if follow {
        app.writing.center_scene = true;
    }
    let compact = ui.available_width() < 920.;
    Panel::top("studio modes").frame(Frame::NONE.fill(t.panel).inner_margin(egui::Margin::symmetric(14, 8))).show(ui, |ui| {
        ui.horizontal(|ui| {
            tabs(app, ui);
            if !compact {
                ui.add_space(20.);
                ui.separator();
                ui.weak("Alt · Emotion").on_hover_text(EMOTION_HINT);
                for (i, name) in EMOTIONS.iter().enumerate() {
                    ui.add_space(8.);
                    let (dot, _) = ui.allocate_exact_size(vec2(9., 16.), Sense::hover());
                    ui.painter().circle_filled(dot.center(), 4., colour(i, t.dark));
                    ui.label(*name);
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let (r, response) = ui.allocate_exact_size(vec2(38., 22.), Sense::click());
                let enabled = app.writing.tint;
                ui.painter().rect_filled(r, 11., if enabled { t.accent } else { t.text_soft });
                ui.painter().circle_filled(r.center() + vec2(if enabled { 8. } else { -8. }, 0.), 8., t.chrome);
                if response.on_hover_text("Tint screenplay").clicked() || ui.selectable_label(false, "Tint screenplay").clicked() {
                    app.run("ui.studio.tint", json!({}));
                }
            });
        });
    });
    let height = (ui.available_height() * 0.25).clamp(145., 204.);
    Panel::bottom("scene timeline")
        .exact_size(height)
        .resizable(false)
        .frame(Frame::NONE.fill(t.chrome).inner_margin(egui::Margin::symmetric(16, 10)))
        .show(ui, |ui| timeline(app, ui, &scenes, current, follow));
    let w = ui.available_width();
    if w > 570. {
        Panel::left("studio notes")
            .default_size((w * 0.468).min(640.))
            .min_size(190.)
            .max_size((w * 0.58).max(195.))
            .resizable(true)
            .frame(Frame::NONE.fill(t.panel).inner_margin(egui::Margin::symmetric(18, 8)))
            .show(ui, |ui| notes(app, ui, &scenes, current, follow));
    }
    Panel::top("studio format").frame(Frame::NONE.fill(t.panel).inner_margin(egui::Margin::symmetric(12, 7))).show(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            if w <= 570. {
                ui.menu_button("Notes", |ui| {
                    ui.set_width(280.);
                    notes(app, ui, &scenes, current, follow);
                });
            }
            if ui.available_width() > 580. {
                ui.heading("Screenplay");
                ui.separator();
            }
            egui::ComboBox::from_id_salt("element").selected_text(app.session.element().name()).show_ui(ui, |ui| {
                for e in scriptcraft_doc::Element::ALL {
                    if ui.selectable_label(e == app.session.element(), e.name()).clicked() {
                        app.run("element.set", json!({"element":e.id()}));
                    }
                }
            });
            for (label, cmd) in [("B", "format.bold"), ("I", "format.italic"), ("U", "format.underline")] {
                if ui.small_button(label).clicked() {
                    app.run(cmd, json!({}));
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button(format!("{}%", (app.canvas.zoom * 100.).round() as i32)).on_hover_text("Fit page width").clicked() {
                    app.writing.fit_on_open = true;
                }
                if ui.available_width() > 70. {
                    ui.weak(format!("{} pages", app.session.layout().script_pages()));
                }
            });
        });
    });
    Panel::bottom("studio scene status").frame(Frame::NONE.fill(t.panel).inner_margin(egui::Margin::symmetric(18, 3))).show(ui, |ui| {
        ui.horizontal(|ui| {
            if let Some(sc) = scenes.get(current) {
                let (name, col) = emotion(mood(&app.session.script, sc.para).unwrap_or(5), app.dark);
                let (_, place, _) = scriptcraft_doc::heading_parts(&sc.heading);
                ui.label(crate::theme::label(format!("•   {:02}  {}", current + 1, location_label(&place)), 12.).color(t.text));
                ui.menu_button(crate::theme::label(name, 12.).color(col), |ui| menu(app, ui, sc)).response.on_hover_text(EMOTION_HINT);
                let cast = scriptcraft_engine::reports::scene_cast(&app.session.script, sc).len();
                ui.menu_button(format!("Cast ({cast})"), |ui| {
                    ui.set_min_width(220.);
                    studio::scene_cast(app, ui, sc);
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.available_width() > 160. {
                        ui.weak("Tab for character  ·  Enter for action");
                    }
                });
            }
        });
    });
    if std::mem::take(&mut app.writing.fit_on_open) {
        app.canvas.zoom = ((ui.available_width() - 58.) / app.session.layout().page_width()).clamp(0.4, 2.);
        app.canvas.scroll_to_caret = true;
    }
}

pub fn paint_emotions(app: &ScriptApp, ui: &Ui, lines: &[scriptcraft_layout::Line], pr: Rect, z: f32) {
    let doc = &app.session.script;
    let p = ui.painter();
    let mut current = None;
    for line in lines {
        let Some(i) = line.para.filter(|_| line.kind == scriptcraft_layout::LineKind::Body) else { continue };
        let heading = doc.paras.get(i).is_some_and(|q| q.element == scriptcraft_doc::Element::SceneHeading);
        if current.is_none() || heading {
            let at = if heading {
                Some(i)
            } else {
                doc.paras.get(..=i).and_then(|ps| ps.iter().rposition(|q| q.element == scriptcraft_doc::Element::SceneHeading))
            };
            current = Some(at.and_then(|j| mood(doc, j)));
        }
        let Some(Some(k)) = current else { continue };
        let (label, col) = emotion(k, true);
        let y = pr.top() + line.y * z;
        let h = scriptcraft_geom::LINE_H * z;
        if heading {
            let band = Rect::from_min_size(pos2(pr.left(), y - 0.8 * h), vec2(pr.width(), 2.4 * h));
            p.rect_filled(band, 0., Color32::WHITE.lerp_to_gamma(col, 0.43));
            if !doc.settings.show_scene_numbers
                && line.start == 0
                && let Some(scene) = doc.scene_of(i)
            {
                p.text(
                    pos2(pr.left() + 26. * z, y + h * 0.5),
                    Align2::LEFT_CENTER,
                    format!("{:02}", scene + 1),
                    crate::theme::semibold(11. * z),
                    Color32::from_gray(65),
                );
            }
            p.text(pos2(pr.right() - 12., y + h * 0.5), Align2::RIGHT_CENTER, label, crate::theme::semibold(11. * z), colour(k, false));
        }
        p.rect_filled(Rect::from_min_size(pos2(pr.left(), y - h * 0.45), vec2(4., h * 1.95)), 0., col.lerp_to_gamma(Color32::BLACK, 0.2));
    }
}

pub fn inspector(app: &mut ScriptApp, ui: &mut Ui) {
    let t = app.tokens();
    if app.view == View::BeatBoard && app.session.script.board.beats.iter().any(|b| crate::beatboard::in_view(app, b.id)) {
        Panel::right("idea inspector").default_size(265.).min_size(200.).frame(Frame::NONE.fill(t.panel).inner_margin(16)).show(ui, |ui| {
            ScrollArea::vertical().show(ui, |ui| {
                ui.heading("Inspector");
                ui.separator();
                let Some(id) = app
                    .board
                    .selected
                    .filter(|id| crate::beatboard::in_view(app, *id))
                    .or_else(|| app.session.script.board.beats.iter().find(|b| crate::beatboard::in_view(app, b.id)).map(|b| b.id))
                else {
                    return;
                };
                let Some(b) = app.session.script.board.get(id).cloned() else { return };
                let meta = app.session.script.story.ideas.get(&id).cloned().unwrap_or_default();
                ui.add_space(14.);
                ui.weak("CARD");
                ui.colored_label(t.accent, if meta.kind.is_empty() { "Idea" } else { &meta.kind });
                ui.add_space(12.);
                ui.weak("Title");
                ui.strong(&b.title);
                ui.add_space(12.);
                ui.weak("Description");
                ui.label(&b.text);
                ui.add_space(12.);
                if app.board.graveyard {
                    if ui.button("Restore idea").clicked() {
                        app.run("story.idea", json!({"id":id,"archived":false}));
                    }
                    return;
                }
                if ui.button("Edit card…").clicked() {
                    crate::beatboard::edit(app, Some(id), (b.x, b.y));
                }
                ui.add_space(16.);
                ui.weak("Card colour");
                ui.horizontal_wrapped(|ui| {
                    for col in scriptcraft_doc::CardColor::ALL {
                        let (r, res) = ui.allocate_exact_size(vec2(18., 20.), Sense::click());
                        ui.painter().circle_filled(r.center(), 8., crate::cards::card_rgb(col));
                        if b.color == Some(col) {
                            ui.painter().circle_stroke(r.center(), 10., Stroke::new(1., t.text));
                        }
                        if res.on_hover_text(col.id()).clicked() {
                            app.run("beat.edit", json!({"id":id,"color":col.id()}));
                        }
                    }
                });
                ui.add_space(15.);
                ui.separator();
                ui.add_space(12.);
                ui.weak("LINKED SCENE");
                if let Some(i) = app.session.script.beat_scene(id) {
                    if let Some(sc) = app.session.script.scenes().get(i) {
                        ui.label(format!("{:02}   {}", i + 1, sc.heading));
                    }
                    if ui.button("Open in script").clicked() {
                        let caret = app.session.sel.focus;
                        let ready = app.session.script.beat_para(id).and_then(|p| p.checked_add(1)) == Some(caret.para)
                            && app
                                .session
                                .script
                                .para(caret.para)
                                .is_some_and(|p| p.element == scriptcraft_doc::Element::Action && p.text.is_empty());
                        if !ready {
                            jump(app, i);
                        }
                        app.run("ui.view.page", json!({}));
                        app.canvas.scroll_to_caret = true;
                    }
                } else if ui.button("Create scene from idea").clicked() {
                    app.run("beat.toScene", json!({"id":id}));
                }
                ui.add_space(20.);
                ui.separator();
                ui.add_space(10.);
                ui.weak("CONNECTIONS");
                let story = &app.session.script.story;
                for (a, b) in &story.links {
                    if *a != id && *b != id {
                        continue;
                    }
                    let other = if *a == id { *b } else { *a };
                    if crate::beatboard::in_view(app, other)
                        && let Some(beat) = app.session.script.board.get(other)
                    {
                        ui.horizontal(|ui| {
                            if ui.selectable_label(false, beat.label()).clicked() {
                                app.board.selected = Some(other);
                            }
                            if let Some(edge) = story.connections.get(a).and_then(|m| m.get(b)) {
                                ui.weak(&edge.label);
                            }
                        });
                    }
                }
                ui.weak("Shift-drag between cards to connect them.");
            });
        });
    }
    if app.view != View::Page {
        return;
    }
    let doc = &app.session.script;
    let Some(idx) = doc.scene_of(app.session.sel.focus.para) else { return };
    let Some(sc) = doc.scenes().get(idx).cloned() else { return };
    let Some(h) = doc.paras.get(sc.para).cloned() else { return };
    Panel::right("scene inspector").default_size(272.).min_size(205.).frame(Frame::NONE.fill(t.panel).inner_margin(16)).show(ui, |ui| {
        ScrollArea::vertical().show(ui, |ui| {
            ui.heading("Scene");
            ui.separator();
            if sc.heading.is_empty() {
                ui.weak("Write a scene heading to see scene details here.");
                return;
            }
            ui.add_space(12.);
            if let Some(key) = scene_image(&app.session.script, &sc) {
                let w = ui.available_width();
                let (r, _) = ui.allocate_exact_size(vec2(w, w * 0.52), Sense::hover());
                picture(ui, app, key, r);
                ui.add_space(10.);
            }
            ui.strong(format!("{:02}    {}", idx + 1, h.text));
            if let Some(plan) = app.session.script.story.scenes.get(&h.scene_id) {
                ui.label(&plan.description);
            }
            ui.add_space(10.);
            let (name, col) = emotion(mood(&app.session.script, sc.para).unwrap_or(5), app.dark);
            ui.menu_button(RichText::new(format!("Emotion   ·   {name}")).color(col), |ui| menu(app, ui, &sc)).response.on_hover_text(EMOTION_HINT);
            ui.add_space(12.);
            ui.separator();
            studio::scene_cast(app, ui, &sc);
            ui.add_space(10.);
            ui.separator();
            if !h.beats.is_empty() {
                ui.weak("LINKED IDEAS");
                for &id in &h.beats {
                    if let Some(beat) = app.session.script.board.get(id)
                        && ui.button(beat.label()).clicked()
                    {
                        app.board.selected = Some(id);
                        app.run("ui.view.beats", json!({}));
                    }
                }
                ui.separator();
            }
            if let Some(book) = app.session.script.story.series.clone() {
                for l in &book.links {
                    let (code, scene, caption) = if l.to == book.active && l.payoff == h.scene_id {
                        (&l.from, &l.setup, "Set up in")
                    } else if l.from == book.active && l.setup == h.scene_id {
                        (&l.to, &l.payoff, "Pays off in")
                    } else {
                        continue;
                    };
                    ui.add_space(10.);
                    ui.weak("CONTINUITY");
                    ui.label(&l.note);
                    if ui.button(format!("{caption}  {code}")).clicked() {
                        app.run("series.open", json!({"code":code,"scene":scene}));
                        return;
                    }
                }
            }
            ui.add_space(14.);
            ui.weak("SCRIPT NOTES");
            for (i, r) in app.session.script.note_refs().into_iter().enumerate().filter(|(_, r)| (sc.para..sc.end).contains(&r.para)) {
                if let Some(n) = app.session.script.note(r)
                    && ui.button(&n.text).clicked()
                {
                    crate::annotations::open_note(app, i);
                }
            }
            if ui.button("+  Add note").clicked() {
                crate::annotations::open_new_note(app);
            }
            ui.add_space(16.);
            ui.separator();
            if ui.button("Preview scene").clicked() {
                app.run("ui.view.preview", json!({}));
            }
        });
    });
}
