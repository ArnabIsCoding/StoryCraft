//! The series browser selects an episode without replacing the working script.
//! Only opening it changes the editor. The season reader is a cached projection.
use crate::{
    ScriptApp, View,
    chrome::elide,
    icons::{self, Icon},
    workspace,
};
use egui::{Align2, Color32, FontId, Frame, Panel, Rect, RichText, ScrollArea, Sense, Stroke, StrokeKind, Ui, vec2};
use scriptcraft_doc::{
    Script,
    series::{Episode, Season, Series},
};
use scriptcraft_engine::{CmdError, CmdResult};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default)]
pub struct State {
    pub reading: bool,
    season: usize,
    selected: String,
    search: String,
    searching: bool,
    title: String,
    first: String,
    form: Option<Form>,
    recent: Vec<String>,
    chosen: BTreeSet<String>,
    continuous: bool,
    flow: bool,
    no_acts: bool,
    preview: Option<(u64, Value, Script, scriptcraft_layout::Layout)>,
    counts: BTreeMap<String, usize>,
    revision: Option<u64>,
    jump: Option<usize>,
}
#[derive(Default)]
struct Form {
    action: &'static str,
    title: String,
    synopsis: String,
    status: String,
    from: String,
    setup: String,
    payoff: String,
}
impl State {
    pub fn reset_selection(&mut self, script: &Script) {
        self.preview = None;
        self.reading = false;
        self.revision = None;
        self.form = None;
        if let Some(book) = &script.story.series {
            self.season = book.seasons.iter().position(|s| s.episodes.iter().any(|e| e.code == book.active)).unwrap_or(0);
            self.selected.clone_from(&book.active);
            self.recent.retain(|code| code != &book.active);
            self.recent.insert(0, book.active.clone());
            self.recent.truncate(5);
        }
    }
    fn choose(&mut self, book: &Series, i: usize) {
        self.season = i;
        self.reading = false;
        self.form = None;
        self.search.clear();
        self.selected = book
            .seasons
            .get(i)
            .and_then(|s| s.episodes.iter().find(|e| e.code == book.active).or_else(|| s.episodes.first()))
            .map(|e| e.code.clone())
            .unwrap_or_default();
    }
    fn options(&self) -> Value {
        json!({"season":self.season+1,"episodes":self.chosen,"restart":!self.continuous,"newPage":!self.flow,"acts":!self.no_acts})
    }
    fn start(&mut self, s: &Season) {
        self.chosen = s.episodes.iter().filter(|e| e.status != "Outline").map(|e| e.code.clone()).collect();
        if self.chosen.is_empty() {
            self.chosen.extend(s.episodes.iter().map(|e| e.code.clone()));
        }
        self.jump = None;
        self.preview = None;
        self.reading = true;
    }
}
pub fn footer(app: &ScriptApp) -> Option<String> {
    let book = app.session.script.story.series.as_ref()?;
    let season = book.seasons.get(app.series.season)?;
    let pages = season.episodes.iter().map(|e| app.series.counts.get(&e.code).copied()).sum::<Option<usize>>();
    let page_summary = pages.map_or_else(String::new, |n| format!("     ·     {n} pages"));
    Some(format!(
        "{} seasons     ·     {} episodes     |     {}     /     {} episodes{page_summary}",
        book.seasons.len(),
        book.episodes().count(),
        season.title,
        season.episodes.len()
    ))
}
pub fn read(app: &mut ScriptApp, p: &Value) -> Result<(), CmdError> {
    let book = app.session.script.story.series.as_ref().ok_or_else(|| CmdError::Disabled("Open a series first".into()))?;
    let i = if p.get("season").is_some() {
        scriptcraft_engine::p::req_usize(p, "season")?.checked_sub(1).ok_or_else(|| CmdError::Params("Unknown season".into()))?
    } else {
        app.series.season
    };
    let season = book.seasons.get(i).ok_or_else(|| CmdError::Params("Unknown season".into()))?;
    if app.series.season != i {
        app.series.choose(book, i);
    }
    app.series.start(season);
    app.view = View::Series;
    Ok(())
}
pub fn export(app: &mut ScriptApp, p: &Value) -> CmdResult {
    let mut args = if p.get("season").is_some() { p.clone() } else { app.series.options() };
    if app.host.is_none() || p.get("path").is_some() {
        let Some(path) =
            p["path"].as_str().map(str::to_owned).or_else(|| app.pick(true, "Export season", &["pdf"], &format!("Season {}.pdf", args["season"])))
        else {
            return Ok(json!({}));
        };
        args["path"] = json!(path);
    }
    let result = app.session.run("series.pdf", &args)?;
    if let (Some(host), Some(data)) = (&app.host, result["data"].as_str()) {
        host.save(result["name"].as_str().unwrap_or("Season.pdf"), scriptcraft_engine::b64::decode(data).map_err(CmdError::Failed)?)
            .map_err(CmdError::Failed)?;
    }
    app.set_status("Season PDF exported");
    Ok(json!({"pages":result["pages"]}))
}

pub fn switcher(app: &mut ScriptApp, ui: &mut Ui) {
    let t = app.tokens();
    if ui.available_width() < 140. {
        return;
    }
    if let Some(b) = app.session.script.story.series.clone() {
        let ctx = if app.view == View::Series {
            b.seasons.get(app.series.season).map(|s| s.title.clone()).unwrap_or_default()
        } else {
            b.episode(&b.active).map(|e| format!("{}   ·   {}", e.code, e.title)).unwrap_or_default()
        };
        let label = format!("{}    /    {}", elide(&b.title, 25), elide(&ctx, 28));
        ui.add_space((ui.available_width() * 0.16 - 70.).max(0.));
        ui.menu_button(crate::theme::label(label, 13.), |ui| {
            ui.set_min_width(244.);
            ui.label("Recent scripts");
            for code in app.series.recent.clone() {
                if let Some(e) = b.episode(&code)
                    && ui.button(format!("{code}    {}", e.title)).clicked()
                {
                    open(app, &code, None, false);
                    ui.close();
                }
            }
            ui.separator();
            for (i, s) in b.seasons.iter().enumerate() {
                ui.menu_button(&s.title, |ui| {
                    if ui.button("Browse episodes").clicked() {
                        app.series.choose(&b, i);
                        app.run("ui.view.series", json!({}));
                        ui.close();
                    }
                    for e in &s.episodes {
                        if ui.button(format!("{}   {}", e.code, e.title)).clicked() {
                            open(app, &e.code, None, false);
                            ui.close();
                        }
                    }
                });
            }
        });
    } else {
        let name = app.session.path.as_ref().and_then(|p| p.file_stem()).and_then(|s| s.to_str()).unwrap_or(&app.session.script.title.title);
        if !name.is_empty() {
            ui.label(RichText::new(elide(name, 32)).color(t.text_soft));
        }
    }
    if ui.available_width() > 130. {
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            for (icon, tip, cmd) in [(Icon::Save, "Save project", "ui.save"), (Icon::Redo, "Redo", "edit.redo"), (Icon::Undo, "Undo", "edit.undo")] {
                if icons::button(ui, icon, tip, false).clicked() {
                    app.run(cmd, json!({}));
                }
            }
        });
    }
}

fn open(app: &mut ScriptApp, code: &str, scene: Option<&str>, studio: bool) {
    let mut v = json!({"code":code});
    if let Some(id) = scene {
        v["scene"] = json!(id);
    }
    if app.execute("series.open", v).is_ok() && studio {
        app.run("ui.view.studio", json!({}));
    }
}

pub fn primary(ui: &mut Ui, title: &str, accent: Color32) -> bool {
    ui.add(
        egui::Button::new(crate::theme::label(title, 13.).color(if accent.r() > 155 { Color32::from_rgb(35, 28, 52) } else { Color32::WHITE }))
            .fill(accent)
            .corner_radius(5.)
            .min_size(vec2(107., 31.)),
    )
    .clicked()
}
fn section(ui: &mut Ui, title: &str) {
    ui.add_space(14.);
    ui.label(crate::theme::label(title, 11.).color(ui.visuals().weak_text_color()));
    ui.add_space(9.);
}
fn create(app: &mut ScriptApp, ui: &mut Ui, state: &mut State) {
    ui.add_space(60.);
    ui.horizontal(|ui| {
        ui.add_space(((ui.available_width() - 410.) / 2.).max(0.));
        ui.vertical(|ui| {
            ui.set_max_width(380.);
            ui.heading("Start a series");
            ui.label("The current screenplay becomes the first episode. Your scenes, notes and drafts stay with it.");
            section(ui, "SERIES TITLE");
            ui.add(egui::TextEdit::singleline(&mut state.title).desired_width(370.).hint_text("Series title"));
            section(ui, "SEASON 1   /   EPISODE 1");
            ui.add(egui::TextEdit::singleline(&mut state.first).desired_width(370.).hint_text("Pilot"));
            ui.add_space(20.);
            if primary(ui, "Create series", app.tokens().accent) {
                let first = if state.first.trim().is_empty() { "Pilot" } else { &state.first };
                app.run("series.create", json!({"title":state.title,"episode":first}));
            }
            ui.add_space(12.);
            if ui.button("Open sample series   ·   The Last Signal").clicked() {
                app.run("file.sampleSeries", json!({}));
            }
        });
    });
}

fn rail(app: &mut ScriptApp, ui: &mut Ui, state: &mut State, b: &Series) {
    let t = app.tokens();
    ui.horizontal(|ui| {
        ui.heading("Series");
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.add(egui::Button::new("···").frame(false)).on_hover_text("Rename series").clicked() {
                state.form = Some(Form { action: "Rename series", title: b.title.clone(), ..Default::default() });
            }
        });
    });
    ui.separator();
    section(ui, "SEASONS");
    for (i, s) in b.seasons.iter().enumerate() {
        let on = state.season == i;
        let (r, res) = ui.allocate_exact_size(vec2(ui.available_width(), 36.), Sense::click());
        if on || res.hovered() {
            ui.painter().rect_filled(r, 5., if on { t.panel.lerp_to_gamma(t.accent, 0.2) } else { t.card });
        }
        let col = if on { t.accent } else { t.text };
        icons::paint(ui, Icon::Layers, Rect::from_center_size(r.left_center() + vec2(16., 0.), vec2(18., 18.)), col);
        ui.painter().text(
            r.left_center() + vec2(35., 0.),
            Align2::LEFT_CENTER,
            elide(&s.title, 17),
            if on { crate::theme::semibold(13.) } else { FontId::proportional(13.) },
            col,
        );
        ui.painter().text(r.right_center() - vec2(10., 0.), Align2::RIGHT_CENTER, s.episodes.len().to_string(), FontId::proportional(12.), col);
        if res.clicked() {
            state.choose(b, i);
        }
    }
    if b.seasons.len() < 99 && ui.add(egui::Button::new("+   New season").frame(false)).clicked() {
        state.form = Some(Form { action: "New season", title: format!("Season {}", b.seasons.len() + 1), ..Default::default() });
    }
    ui.add_space(13.);
    ui.separator();
    section(ui, "SERIES BIBLE");
    let st = &app.session.script.story;
    let rows = [
        ("Characters", st.characters.len(), "ui.view.characters", Icon::People),
        ("Locations", st.locations.len(), "", Icon::Find),
        ("Storylines", st.storylines.len(), "ui.view.story", Icon::StoryMap),
        ("References", st.assets.len(), "ui.view.moodboard", Icon::Image),
    ];
    for (title, n, cmd, icon) in rows {
        let (r, response) = ui.allocate_exact_size(vec2(ui.available_width(), 35.), Sense::click());
        if response.hovered() {
            ui.painter().rect_filled(r, 5., t.card);
        }
        icons::paint(ui, icon, Rect::from_center_size(r.left_center() + vec2(16., 0.), vec2(18., 18.)), t.text_soft);
        ui.painter().text(r.left_center() + vec2(35., 0.), Align2::LEFT_CENTER, title, FontId::proportional(13.), t.text);
        ui.painter().text(r.right_center() - vec2(10., 0.), Align2::RIGHT_CENTER, n.to_string(), FontId::proportional(12.), t.text_soft);
        if cmd.is_empty() {
            egui::Popup::from_toggle_button_response(&response).show(|ui| {
                for l in app.session.script.story.locations.values() {
                    ui.label(&l.name);
                }
            });
        } else if response.clicked() {
            app.run(cmd, json!({}));
        }
    }
    ui.add_space(14.);
    ui.separator();
    section(ui, "RECENT SCRIPTS");
    for code in &state.recent {
        if let Some(e) = b.episode(code) {
            let (r, res) = ui.allocate_exact_size(vec2(ui.available_width(), 56.), Sense::click());
            if res.hovered() {
                ui.painter().rect_filled(r, 5., t.card);
            }
            if let Some(id) = cover(app, e) {
                workspace::picture(ui, app, id, Rect::from_min_size(r.min + vec2(5., 6.), vec2(43., 43.)));
            }
            ui.painter().text(r.min + vec2(62., 10.), Align2::LEFT_TOP, elide(&e.title, 16), crate::theme::semibold(13.), t.text);
            ui.painter().text(r.min + vec2(62., 31.), Align2::LEFT_TOP, &e.code, FontId::proportional(12.), t.text_soft);
            if res.clicked() {
                open(app, code, None, false);
            }
        }
    }
}

fn cover<'a>(app: &'a ScriptApp, e: &Episode) -> Option<&'a str> {
    let d = app.session.script.episode(&e.code)?;
    let valid = |id: &String| {
        app.session
            .script
            .story
            .assets
            .get(id)
            .is_some_and(|a| scriptcraft_engine::project::media_type(&a.name).is_some_and(|ty| ty.starts_with("image/")))
    };
    d.story
        .shots
        .iter()
        .filter(|s| s.image.as_ref().is_some_and(valid))
        .max_by_key(|s| s.frames)
        .and_then(|s| s.image.as_deref())
        .or_else(|| d.story.scenes.values().flat_map(|p| &p.references).find(|id| valid(id)).map(String::as_str))
}
fn status_color(app: &ScriptApp, status: &str) -> Color32 {
    match status {
        "Locked" => workspace::emotion(4, app.dark).1,
        "In review" => workspace::emotion(3, app.dark).1,
        "Outline" => app.tokens().text_soft,
        _ => app.tokens().accent,
    }
}
fn rows(app: &mut ScriptApp, ui: &mut Ui, state: &mut State, season: &Season, row_height: f32) {
    let t = app.tokens();
    ui.horizontal(|ui| {
        if ui.add(egui::Button::new(crate::theme::label(elide(&season.title, 24), 16.)).frame(false)).on_hover_text("Rename season").clicked() {
            state.form = Some(Form { action: "Rename season", title: season.title.clone(), ..Default::default() });
        }
        ui.separator();
        ui.weak(format!("{} episodes", season.episodes.len()));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if primary(ui, "+  Episode", t.accent) {
                state.form = Some(Form { action: "New episode", ..Default::default() });
            }
            if ui.available_width() > 110. && ui.add(egui::Button::new("Export season").frame(false)).clicked() {
                state.start(season);
            }
            if icons::button(ui, Icon::Find, "Find episode", state.searching).clicked() {
                state.searching ^= true;
                if !state.searching {
                    state.search.clear();
                }
            }
            if ui.add(egui::Button::new("Read season").frame(false)).clicked() {
                state.start(season);
            }
        });
    });
    if state.searching {
        ui.add(egui::TextEdit::singleline(&mut state.search).hint_text("Find episode").desired_width(f32::INFINITY));
    }
    ui.separator();
    let wide = ui.available_width() > 560.;
    let title_x = if wide { 183. } else { 46. };
    let (head, _) = ui.allocate_exact_size(vec2(ui.available_width(), 32.), Sense::hover());
    for (x, label) in [(8., "EP."), (title_x, "TITLE"), (head.width() - 162., "STATUS"), (head.width() - 54., "PAGES")] {
        ui.painter().text(head.left_center() + vec2(x, 0.), Align2::LEFT_CENTER, label, crate::theme::semibold(11.), t.text_soft);
    }
    ui.separator();
    let q = state.search.to_lowercase();
    for (i, e) in season.episodes.iter().enumerate() {
        if !q.is_empty() && !e.title.to_lowercase().contains(&q) && !e.code.to_lowercase().contains(&q) {
            continue;
        }
        let on = state.selected == e.code;
        let (r, res) = ui.allocate_exact_size(vec2(ui.available_width(), row_height), Sense::click());
        let p = ui.painter().with_clip_rect(ui.clip_rect().intersect(r));
        if on || res.hovered() {
            p.rect_filled(r, 7., if on { t.panel.lerp_to_gamma(t.accent, 0.12) } else { t.card });
        }
        if on {
            p.rect_stroke(r, 7., Stroke::new(1., t.accent.gamma_multiply(0.65)), StrokeKind::Inside);
            p.rect_filled(Rect::from_min_size(r.min + vec2(0., 10.), vec2(3., r.height() - 20.)), 1., t.accent);
        }
        p.text(
            r.left_center() + vec2(17., 0.),
            Align2::CENTER_CENTER,
            format!("{:02}", i + 1),
            FontId::proportional(13.),
            if on { t.accent } else { t.text_soft },
        );
        if wide {
            let rect = Rect::from_min_size(r.min + vec2(48., 8.), vec2(110., row_height - 16.));
            if let Some(key) = cover(app, e) {
                workspace::picture(ui, app, key, rect);
            } else {
                p.rect_filled(rect, 5., t.card);
                icons::paint(ui, Icon::Page, Rect::from_center_size(rect.center(), vec2(26., 26.)), t.text_soft);
            }
        }
        let text = p.with_clip_rect(Rect::from_min_max(r.min, r.max - vec2(180., 0.)).intersect(ui.clip_rect()));
        let title_y = (row_height - 46.) * 0.5;
        let title = if app.session.script.episode_code() == Some(e.code.as_str()) { format!("{}  ·  Open", e.title) } else { e.title.clone() };
        let cap = ((r.width() - title_x - 180.) / 8.).max(6.) as usize;
        text.text(r.min + vec2(title_x, title_y), Align2::LEFT_TOP, elide(&title, cap), crate::theme::semibold(16.), t.text);
        text.text(
            r.min + vec2(title_x, title_y + 26.),
            Align2::LEFT_TOP,
            elide(&e.synopsis, (cap * 5 / 4).max(6)),
            FontId::proportional(12.),
            t.text_soft,
        );
        let col = status_color(app, &e.status);
        p.circle_filled(r.right_center() - vec2(160., 0.), 3.5, col);
        p.text(r.right_center() - vec2(149., 0.), Align2::LEFT_CENTER, elide(&e.status, 13), crate::theme::semibold(12.), col);
        if let Some(d) = app.session.script.episode(&e.code) {
            let count = state
                .counts
                .entry(e.code.clone())
                .or_insert_with(|| if d.paras.iter().all(|p| p.text.is_empty()) { 0 } else { scriptcraft_layout::layout(d).script_pages() });
            p.text(
                r.right_center() - vec2(21., 0.),
                Align2::RIGHT_CENTER,
                if *count == 0 { "—".into() } else { count.to_string() },
                FontId::proportional(13.),
                t.text,
            );
        }
        if res.clicked() {
            state.selected.clone_from(&e.code);
        }
        if res.double_clicked() {
            open(app, &e.code, None, false);
        }
    }
    ui.add_space(9.);
    ui.separator();
    ui.heading("Storylines");
    ui.add_space(8.);
    let tracks: Vec<_> = season
        .episodes
        .iter()
        .map(|e| {
            app.session.script.episode(&e.code).into_iter().flat_map(|d| d.story.scenes.values()).flat_map(|p| p.tracks()).collect::<BTreeSet<_>>()
        })
        .collect();
    let mut names = tracks.iter().flatten().copied().collect::<BTreeSet<_>>().into_iter().collect::<Vec<_>>();
    names.sort_by_key(|name| (*name != "Main storyline", *name));
    if names.is_empty() {
        ui.weak("Assign storylines in Story to follow them across episodes.");
    }
    let step = ((ui.available_width() - 148.) / season.episodes.len().max(1) as f32).clamp(48., 135.);
    ScrollArea::horizontal().id_salt("season arcs").show(ui, |ui| {
        ui.spacing_mut().item_spacing.x = 5.;
        ui.horizontal(|ui| {
            ui.add_space(144.);
            for (i, e) in season.episodes.iter().enumerate() {
                if ui.add_sized([step - 5., 24.], egui::Button::selectable(e.code == state.selected, format!("E{:02}", i + 1))).clicked() {
                    state.selected.clone_from(&e.code);
                }
            }
        });
        for name in names {
            let [r, g, b] = app.session.script.story.storylines.get(name).copied().unwrap_or([187, 165, 255]);
            let color = Color32::from_rgb(r, g, b);
            ui.horizontal(|ui| {
                let (label, _) = ui.allocate_exact_size(vec2(139., 31.), Sense::hover());
                ui.painter().circle_filled(label.left_center() + vec2(6., 0.), 4., color);
                ui.painter().text(label.left_center() + vec2(20., 0.), Align2::LEFT_CENTER, elide(name, 18), crate::theme::semibold(13.), t.text);
                for (e, items) in season.episodes.iter().zip(&tracks) {
                    let (r, res) = ui.allocate_exact_size(vec2(step - 5., 31.), Sense::click());
                    let on = items.contains(name);
                    ui.painter().rect_filled(r, 4., if on { t.card.lerp_to_gamma(color, 0.33) } else { t.card });
                    if on {
                        ui.painter().hline(r.shrink(10.).x_range(), r.center().y, Stroke::new(2., color));
                    }
                    if state.selected == e.code {
                        ui.painter().rect_stroke(r, 4., Stroke::new(1., t.accent), StrokeKind::Inside);
                    }
                    if res.clicked() {
                        state.selected.clone_from(&e.code);
                    }
                }
            });
        }
    });
}

fn detail(app: &mut ScriptApp, ui: &mut Ui, state: &mut State, b: &Series, e: &Episode) {
    let t = app.tokens();
    ui.horizontal(|ui| {
        ui.heading("Episode");
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.add(egui::Button::new("···").frame(false)).on_hover_text("Edit episode details").clicked() {
                state.form = Some(Form {
                    action: "Edit episode",
                    title: e.title.clone(),
                    synopsis: e.synopsis.clone(),
                    status: e.status.clone(),
                    ..Default::default()
                });
            }
        });
    });
    ui.separator();
    ui.add_space(12.);
    if let Some(key) = cover(app, e) {
        let w = ui.available_width();
        let (r, _) = ui.allocate_exact_size(vec2(w, w * 0.54), Sense::hover());
        workspace::picture(ui, app, key, r);
    }
    ui.add_space(12.);
    ui.label(crate::theme::label(&e.code, 11.).color(t.accent));
    ui.add_space(4.);
    ui.label(crate::theme::label(&e.title, 18.));
    ui.horizontal_wrapped(|ui| {
        let col = status_color(app, &e.status);
        let (r, _) = ui.allocate_exact_size(vec2(7., 15.), Sense::hover());
        ui.painter().circle_filled(r.center(), 3.5, col);
        ui.label(crate::theme::label(&e.status, 12.).color(col));
        let n = state
            .counts
            .get(&e.code)
            .copied()
            .or_else(|| app.session.script.episode(&e.code).map(|doc| scriptcraft_layout::layout(doc).script_pages()))
            .unwrap_or_default();
        let m = app.session.script.episode(&e.code).map_or(0, |d| d.scenes().len());
        ui.weak(format!("  {n} pages    ·    {m} scenes"));
    });
    ui.add_space(12.);
    ui.label(RichText::new(&e.synopsis).color(t.text_soft).size(13.));
    ui.add_space(28.);
    ui.horizontal_wrapped(|ui| {
        if primary(ui, &format!("Open script · {}", e.code), t.accent) {
            open(app, &e.code, None, false);
        }
        if ui.add(egui::Button::new(crate::theme::label("Studio", 13.)).min_size(vec2(76., 34.))).clicked() {
            open(app, &e.code, None, true);
        }
    });
    ui.add_space(18.);
    ui.separator();
    ui.horizontal(|ui| {
        section(ui, "CONTINUITY");
        if ui.add(egui::Button::new("+  Link").frame(false)).clicked() {
            state.form = Some(Form {
                action: "Link scenes",
                from: b.episodes().find(|a| a.code != e.code).map(|a| a.code.clone()).unwrap_or_default(),
                ..Default::default()
            });
        }
    });
    for l in b.links.iter().filter(|l| l.from == e.code || l.to == e.code) {
        let (code, id, caption) = if l.to == e.code { (&l.from, &l.setup, "Set up in") } else { (&l.to, &l.payoff, "Pays off in") };
        if let Some(other) = b.episode(code) {
            ui.weak(caption);
            let scene = app.session.script.episode(code).and_then(|doc| doc.paras.iter().find(|p| p.scene_id == *id));
            let heading = scene.map_or("Scene removed", |p| p.text.as_str());
            let (r, response) = ui.allocate_exact_size(vec2(ui.available_width(), 56.), Sense::click());
            ui.painter().rect_filled(r, 6., t.card);
            if let Some(key) = cover(app, other) {
                workspace::picture(ui, app, key, Rect::from_min_size(r.min + vec2(7., 7.), vec2(42., 42.)));
            }
            ui.painter().text(
                r.min + vec2(58., 12.),
                Align2::LEFT_TOP,
                format!("{code}  {}", elide(&other.title, 15)),
                crate::theme::semibold(12.),
                t.text,
            );
            ui.painter().text(r.min + vec2(58., 32.), Align2::LEFT_TOP, elide(heading, 24), FontId::proportional(11.), t.text_soft);
            if scene.is_some() && response.clicked() {
                open(app, code, Some(id), false);
            }
            response.context_menu(|ui| {
                if ui.button("Unlink").clicked() {
                    let mut params = json!(l);
                    params["remove"] = json!(true);
                    app.run("series.link", params);
                    ui.close();
                }
            });
            ui.add_space(8.);
            ui.label(RichText::new(&l.note).color(t.text_soft));
        }
    }
    ui.add_space(12.);
    ui.separator();
    ui.add_space(10.);
    if ui.add_sized([ui.available_width(), 36.], egui::Button::new("Draft history    ›").frame(false)).clicked() {
        open(app, &e.code, None, false);
        app.run("ui.view.story", json!({}));
    }
    ui.add_space(8.);
    ui.menu_button("Export episode", |ui| {
        for (name, cmd) in
            [("PDF", "ui.exportPdf"), ("Fountain", "ui.exportFountain"), ("Final Draft", "ui.exportFdx"), ("Word (.docx)", "ui.exportDocx")]
        {
            if ui.button(name).clicked() {
                open(app, &e.code, None, false);
                app.run(cmd, json!({}));
                ui.close();
            }
        }
    });
}

fn form(app: &mut ScriptApp, ui: &mut Ui, state: &mut State, book: &Series) {
    let Some(mut f) = state.form.take() else { return };
    let mut visible = true;
    let mut save = false;
    egui::Window::new(f.action).collapsible(false).open(&mut visible).show(ui.ctx(), |ui| {
        ui.set_min_width(320.);
        if f.action == "Link scenes" {
            ui.label("Setup episode");
            egui::ComboBox::from_id_salt("source").selected_text(&f.from).show_ui(ui, |ui| {
                for e in book.episodes().filter(|e| e.code != state.selected) {
                    if ui.selectable_value(&mut f.from, e.code.clone(), format!("{}  {}", e.code, e.title)).changed() {
                        f.setup.clear();
                    }
                }
            });
            for (key, code, value) in [("Setup", &f.from, &mut f.setup), ("Payoff", &state.selected, &mut f.payoff)] {
                ui.label(format!("{key} in {code}"));
                if let Some(d) = app.session.script.episode(code) {
                    let label = d.paras.iter().find(|p| !value.is_empty() && p.scene_id == *value).map_or("Choose scene", |p| p.text.as_str());
                    egui::ComboBox::from_id_salt(key).selected_text(label).show_ui(ui, |ui| {
                        for sc in d.scenes() {
                            if let Some(h) = d.paras.get(sc.para) {
                                ui.selectable_value(value, h.scene_id.clone(), format!("{}  {}", sc.index + 1, sc.heading));
                            }
                        }
                    });
                }
            }
            ui.label("Continuity note");
            ui.text_edit_multiline(&mut f.synopsis);
        } else {
            ui.label("Title");
            ui.text_edit_singleline(&mut f.title);
            if matches!(f.action, "New episode" | "Edit episode") {
                ui.label("Synopsis");
                ui.text_edit_multiline(&mut f.synopsis);
            }
            if f.action == "Edit episode" {
                ui.label("Draft status");
                ui.text_edit_singleline(&mut f.status);
            }
        }
        save = primary(ui, "Save", app.tokens().accent);
    });
    if save {
        let n = state.season + 1;
        let (cmd, v) = match f.action {
            "New season" => ("series.addSeason", json!({"title":f.title})),
            "Rename season" => ("series.edit", json!({"season":n,"title":f.title})),
            "Rename series" => ("series.edit", json!({"title":f.title})),
            "New episode" => ("series.addEpisode", json!({"season":n,"title":f.title,"synopsis":f.synopsis})),
            "Edit episode" => ("series.edit", json!({"code":state.selected,"title":f.title,"synopsis":f.synopsis,"status":f.status})),
            _ => ("series.link", json!({"from":f.from,"setup":f.setup,"to":state.selected,"payoff":f.payoff,"note":f.synopsis})),
        };
        if let Ok(result) = app.execute(cmd, v) {
            if cmd == "series.addSeason" {
                state.season = book.seasons.len();
                state.selected.clear();
            }
            if let Some(code) = result["code"].as_str() {
                state.selected = code.into();
            }
            return;
        }
    }
    if visible {
        state.form = Some(f);
    }
}

fn episode_page(doc: &Script, layout: &scriptcraft_layout::Layout, episode: &Episode, scene: Option<usize>) -> Option<usize> {
    let header = format!("{}    /    {}", episode.code, episode.title);
    let start = doc.paras.iter().position(|p| p.element == scriptcraft_doc::Element::General && p.text == header)?;
    let paragraph = match scene {
        Some(index) => {
            doc.paras.iter().enumerate().skip(start + 1).filter(|(_, p)| p.element == scriptcraft_doc::Element::SceneHeading).nth(index)?.0
        }
        None => start,
    };
    layout.caret(scriptcraft_doc::Pos::new(paragraph, 0)).map(|c| c.page)
}

fn reader(app: &mut ScriptApp, ui: &mut Ui, state: &mut State, s: &Season) {
    let t = app.tokens();
    let side = if ui.available_width() > 1030. { 212. } else { 0. };
    if side > 0. {
        Panel::left("reader contents").exact_size(side).frame(Frame::NONE.fill(t.panel).inner_margin(14)).show(ui, |ui| {
            if ui.button(format!("‹    {}", s.title)).clicked() {
                state.reading = false;
            }
            section(ui, "EPISODES");
            ScrollArea::vertical().show(ui, |ui| {
                for e in &s.episodes {
                    if ui
                        .add_enabled(
                            state.chosen.contains(&e.code),
                            egui::Button::selectable(e.code == state.selected, format!("{}   {}", e.code, elide(&e.title, 15))),
                        )
                        .clicked()
                    {
                        state.selected.clone_from(&e.code);
                        if let Some((_, _, doc, layout)) = &state.preview {
                            state.jump = episode_page(doc, layout, e, None);
                        }
                    }
                    if state.selected == e.code
                        && let Some(d) = app.session.script.episode(&e.code)
                    {
                        for sc in d.scenes() {
                            if ui.small_button(elide(&sc.heading, 25)).clicked()
                                && let Some((_, _, doc, layout)) = &state.preview
                            {
                                state.jump = episode_page(doc, layout, e, Some(sc.index));
                            }
                        }
                    }
                }
                ui.separator();
                if !state.selected.is_empty() && ui.button("Open episode").clicked() {
                    open(app, &state.selected, None, false);
                }
            });
        });
    }
    Panel::right("season export").exact_size(259.).frame(Frame::NONE.fill(t.panel).inner_margin(14)).show(ui, |ui| {
        ScrollArea::vertical().show(ui, |ui| {
            ui.heading("Export season");
            ui.separator();
            section(ui, "EPISODES");
            for e in &s.episodes {
                let mut on = state.chosen.contains(&e.code);
                if ui.checkbox(&mut on, format!("{}    {}", e.code, e.title)).changed() {
                    if on {
                        state.chosen.insert(e.code.clone());
                    } else {
                        state.chosen.remove(&e.code);
                    }
                }
            }
            section(ui, "SCENE NUMBERING");
            ui.radio_value(&mut state.continuous, false, "Restart each episode");
            ui.radio_value(&mut state.continuous, true, "Continue across episodes");
            section(ui, "LAYOUT");
            let mut page = !state.flow;
            let mut acts = !state.no_acts;
            ui.checkbox(&mut page, "Start episodes on new pages");
            ui.checkbox(&mut acts, "Include act headings");
            state.flow = !page;
            state.no_acts = !acts;
            ui.add_space(18.);
            if primary(ui, "Export PDF", t.accent) {
                app.run("ui.season.export", state.options());
            }
        });
    });
    let options = state.options();
    let rev = app.session.revision();
    if state.preview.as_ref().is_none_or(|(r, v, _, _)| *r != rev || v != &options) {
        state.preview = None;
        match scriptcraft_engine::cmd::series::compile(&app.session.script, &options) {
            Ok((doc, layout)) => {
                if let Some(episode) = s.episodes.iter().find(|e| e.code == state.selected && state.chosen.contains(&e.code)) {
                    state.jump = episode_page(&doc, &layout, episode, None);
                }
                state.preview = Some((rev, options, doc, layout));
            }
            Err(e) => {
                ui.label(e.to_string());
                if ui.button("Back to season").clicked() {
                    state.reading = false;
                }
                return;
            }
        }
    }
    let Some((_, _, _, layout)) = &state.preview else { return };
    ui.horizontal(|ui| {
        if ui.button("‹  Back").clicked() {
            state.reading = false;
        }
        ui.heading("Season script");
        ui.weak(format!("Read only    ·    {} pages", layout.script_pages()));
    });
    let z = ((ui.available_width() - 42.) / layout.page_width()).clamp(0.45, 1.3);
    ScrollArea::both().id_salt("season preview").auto_shrink([false, false]).show(ui, |ui| {
        for (i, page) in layout.pages.iter().enumerate() {
            let (r, _) = ui.allocate_exact_size(vec2(layout.page_width() * z, layout.page_height(i) * z), Sense::hover());
            if state.jump == Some(i) {
                ui.scroll_to_rect(r, Some(egui::Align::Min));
                state.jump = None;
            }
            if !ui.is_rect_visible(r) {
                continue;
            }
            ui.painter().rect_filled(r, 1., t.paper);
            for l in &page.lines {
                for (col, text, st) in l.segments() {
                    ui.painter().text(
                        r.min + vec2(l.x + col as f32 * scriptcraft_geom::CHAR_W, l.y) * z,
                        Align2::LEFT_TOP,
                        text,
                        crate::canvas::courier_styled(scriptcraft_geom::FONT_SIZE * z, st),
                        t.ink,
                    );
                }
            }
        }
    });
}

pub fn show(app: &mut ScriptApp, ui: &mut Ui) {
    let mut state = std::mem::take(&mut app.series);
    let before = app.session.script.episode_code().map(str::to_owned);
    if let Some(book) = app.session.script.story.series.clone() {
        if state.selected.is_empty() && state.recent.is_empty() {
            state.reset_selection(&app.session.script);
        }
        if state.revision != Some(app.session.revision()) {
            state.counts.clear();
            state.revision = Some(app.session.revision());
        }
        if book.seasons.get(state.season).is_none() || (!state.selected.is_empty() && book.episode(&state.selected).is_none()) {
            state.reset_selection(&app.session.script);
        }
        let t = app.tokens();
        if state.reading
            && let Some(s) = book.seasons.get(state.season)
        {
            reader(app, ui, &mut state, s);
        } else {
            let wide = ui.available_width() > 995.;
            if wide {
                Panel::left("series list").exact_size(224.).frame(Frame::NONE.fill(t.panel).inner_margin(egui::Margin::symmetric(10, 8))).show(
                    ui,
                    |ui| {
                        ScrollArea::vertical().show(ui, |ui| rail(app, ui, &mut state, &book));
                    },
                );
            } else {
                ui.menu_button("Seasons and series bible", |ui| {
                    ui.set_width(190.);
                    rail(app, ui, &mut state, &book);
                });
            }
            if let Some(s) = book.seasons.get(state.season) {
                if let Some(e) = book.episode(&state.selected) {
                    if ui.available_width() > 674. {
                        Panel::right("episode inspector")
                            .exact_size(280.)
                            .frame(Frame::NONE.fill(t.panel).inner_margin(egui::Margin::symmetric(17, 8)))
                            .show(ui, |ui| {
                                ScrollArea::vertical().show(ui, |ui| detail(app, ui, &mut state, &book, e));
                            });
                    } else {
                        ui.menu_button("Episode details", |ui| {
                            ui.set_width(238.);
                            detail(app, ui, &mut state, &book, e);
                        });
                    }
                }
                Frame::NONE.inner_margin(egui::Margin::symmetric(14, 8)).show(ui, |ui| {
                    let row_height = ((ui.available_height() - 290.) / s.episodes.len().max(1) as f32 - 5.).clamp(60., 76.);
                    ScrollArea::vertical()
                        .id_salt(("episodes", state.season))
                        .auto_shrink([false, false])
                        .show(ui, |ui| rows(app, ui, &mut state, s, row_height));
                });
            }
            form(app, ui, &mut state, &book);
        }
    } else {
        create(app, ui, &mut state);
    }
    if before.as_deref() != app.session.script.episode_code() {
        state.reset_selection(&app.session.script);
    }
    app.series = state;
}
