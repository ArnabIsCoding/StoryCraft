//! The beat board: a free canvas of beat cards. Drag the background (or scroll) to pan,
//! Ctrl/Cmd + wheel or pinch to zoom, double-click empty space for a new beat, drag a card to
//! move it and its corner to resize it, double-click a card to edit it, right-click for links
//! to scenes, colour and delete. Moves are one command each (on release), so undo takes back a
//! whole drag.

use egui::{Align2, Color32, FontId, Id, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, Ui, Vec2, pos2, vec2};
use scriptcraft_doc::{Beat, CardColor};
use serde_json::json;

use crate::ScriptApp;
use crate::cards::card_rgb;
use crate::chrome::elide;

const MIN_ZOOM: f32 = 0.25;
const MAX_ZOOM: f32 = 2.0;
const HANDLE: f32 = 14.0;

/// What a drag is doing.
#[derive(Clone, Copy, Debug)]
enum DragKind {
    Move,
    Resize,
}

#[derive(Clone, Copy, Debug)]
struct Drag {
    id: u32,
    kind: DragKind,
    /// Where the pointer went down (screen) and the card's geometry then.
    from: Pos2,
    orig: (f32, f32, f32, f32),
}

/// The beat being added or edited in the Beat window.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct BeatEditor {
    /// `None` for a new beat.
    pub id: Option<u32>,
    pub title: String,
    pub text: String,
    pub color: Option<CardColor>,
    /// Linked scene (index).
    pub scene: Option<usize>,
    #[serde(default)]
    scene_id: Option<String>,
    /// Where a new beat goes (board points).
    pub at: (f32, f32),
    pub grab: bool,
    pub kind: String,
}

/// The board's view state (not saved with the script).
pub struct BoardState {
    /// The board point at the view's top-left corner.
    pub pan: Vec2,
    pub zoom: f32,
    pub selected: Option<u32>,
    drag: Option<Drag>,
    pub editor: Option<BeatEditor>,
    /// Screen rectangles of the cards last drawn (for demos and agents).
    pub rects: Vec<(u32, Rect)>,
    /// The view was framed around the cards once.
    framed: bool,
    reveal: Option<u32>,
    connection: Option<u32>,
    pub(crate) graveyard: bool,
    ghost: Option<(Option<u32>, String)>,
    inline: Option<BeatEditor>,
    pub(crate) graveyard_pending: bool,
    pub(crate) graveyard_source: Option<(String, Vec<serde_json::Value>)>,
    graveyard_selection: std::collections::BTreeSet<u32>,
}

impl Default for BoardState {
    fn default() -> Self {
        BoardState {
            pan: Vec2::ZERO,
            zoom: 1.0,
            selected: None,
            drag: None,
            editor: None,
            rects: Vec::new(),
            framed: false,
            reveal: None,
            connection: None,
            graveyard: false,
            ghost: None,
            inline: None,
            graveyard_pending: false,
            graveyard_source: None,
            graveyard_selection: Default::default(),
        }
    }
}

impl BoardState {
    pub(crate) fn archive_view(&mut self, archived: bool) {
        if self.graveyard != archived {
            self.graveyard = archived;
            self.selected = None;
            self.connection = None;
            self.editor = None;
            self.inline = None;
            self.framed = false;
            self.ghost = None;
        }
    }
    pub(crate) fn dismiss(&mut self, id: Option<u32>) {
        if self.editor.as_ref().is_some_and(|ed| ed.id == id) {
            self.editor = None;
        }
        if self.inline.as_ref().is_some_and(|ed| ed.id == id) {
            self.inline = None;
        }
    }
}
pub(crate) fn idea_slot(app: &ScriptApp, id: Option<u32>) -> String {
    // A deleted card's numeric id can be reused after Undo or a project replacement.
    let Some(b) = id.and_then(|i| app.session.script.board.get(i)) else { return format!("idea:{id:?}") };
    let digest = scriptcraft_engine::project::digest;
    format!("idea:{}:{}:{}", b.id, digest(b.title.as_bytes()), digest(b.text.as_bytes()))
}
impl BeatEditor {
    fn linked_scene(&self, app: &ScriptApp) -> Option<String> {
        let i = self.scene?;
        let heading = app.session.script.scenes().get(i)?.para;
        Some(app.session.script.para(heading)?.scene_id.clone())
    }
    pub(crate) fn matches(&self, app: &ScriptApp, slot: &str) -> bool {
        slot == idea_slot(app, self.id) && (self.scene.is_none() || self.scene_id.is_some() && self.scene_id == self.linked_scene(app))
    }
}

pub fn board_id() -> Id {
    Id::new("scriptcraft-beat-board")
}

/// Open the Beat window for a beat (or a new one at `at`).
pub fn edit(app: &mut ScriptApp, id: Option<u32>, at: (f32, f32)) {
    let slot = idea_slot(app, id);
    if let Some(crate::form_drafts::Form::Idea(ed)) = app.forms.get(&slot) {
        if !ed.matches(app, &slot) {
            app.forms.show = true;
            return;
        }
        app.board.inline = None;
        app.board.editor = Some(BeatEditor { grab: true, ..ed.clone() });
        return;
    }
    let mut ed = match id.and_then(|i| app.session.script.board.get(i).cloned()) {
        Some(b) => BeatEditor {
            id: Some(b.id),
            title: b.title.clone(),
            text: b.text.clone(),
            color: b.color,
            scene: app.session.script.beat_scene(b.id),
            scene_id: None,
            at: (b.x, b.y),
            grab: true,
            kind: app.session.script.story.ideas.get(&b.id).map(|i| i.kind.clone()).unwrap_or_default(),
        },
        None => BeatEditor { at, grab: true, ..BeatEditor::default() },
    };
    ed.scene_id = ed.linked_scene(app);
    app.board.editor = Some(ed);
}

pub(crate) fn in_view(app: &ScriptApp, id: u32) -> bool {
    app.session.script.story.ideas.get(&id).is_some_and(|m| m.archived) == app.board.graveyard
}

fn toolbar_spot(app: &ScriptApp, size: Vec2) -> (f32, f32) {
    use scriptcraft_doc::{BEAT_H, BEAT_W, BOARD_EXTENT};
    let board = &app.session.script.board;
    let card = vec2(BEAT_W, BEAT_H);
    let visible = Rect::from_min_size(app.board.pan.to_pos2(), size / app.board.zoom);
    let free = |at: Pos2| {
        let area = Rect::from_min_size(at, card).expand(10.);
        at.x.abs() <= BOARD_EXTENT
            && at.y.abs() <= BOARD_EXTENT
            && !board.beats.iter().any(|b| area.intersects(Rect::from_min_size(pos2(b.x, b.y), vec2(b.w, b.h))))
    };
    let center = visible.center() - card * 0.5;
    if free(center) {
        return (center.x, center.y);
    }
    let step = card + vec2(20., 20.);
    for y in 0..((visible.height() / step.y) as usize).min(40) {
        for x in 0..((visible.width() / step.x) as usize).min(40) {
            let at = visible.min + vec2(12. + step.x * x as f32, 12. + step.y * y as f32);
            if visible.contains(at + card) && free(at) {
                return (at.x, at.y);
            }
        }
    }
    let (x, y) = board.free_spot();
    if free(pos2(x, y)) {
        return (x, y);
    }
    // Search beyond the viewport when the visible board is full. The new card is revealed on add.
    for i in 0..=scriptcraft_doc::MAX_BEATS {
        let at = pos2(40. + (i % 50) as f32 * step.x, 40. + (i / 50) as f32 * step.y);
        if free(at) {
            return (at.x, at.y);
        }
    }
    (x, y)
}

/// Frame every card in a view of size `size`.
fn fit(app: &mut ScriptApp, size: Vec2) {
    let bounds = app
        .session
        .script
        .board
        .beats
        .iter()
        .filter(|b| in_view(app, b.id))
        .map(|b| Rect::from_min_size(pos2(b.x, b.y), vec2(b.w, b.h)))
        .reduce(|a, b| a.union(b));
    let Some(bounds) = bounds else {
        app.board.pan = Vec2::ZERO;
        app.board.zoom = 1.0;
        return;
    };
    let (x0, y0, x1, y1) = (bounds.left(), bounds.top(), bounds.right(), bounds.bottom());
    let margin = 40.0;
    let z = ((size.x - 2.0 * margin) / (x1 - x0).max(1.0)).min((size.y - 2.0 * margin) / (y1 - y0).max(1.0)).clamp(MIN_ZOOM, 1.0);
    app.board.zoom = z;
    app.board.pan = vec2((x0 + x1 - size.x / z) * 0.5, (y0 + y1 - size.y / z) * 0.5);
}

pub fn show(app: &mut ScriptApp, ui: &mut Ui) {
    let t = app.tokens();
    // The header row.
    let mut new_at_center = false;
    let mut want_fit = false;
    ui.add_space(8.0);
    ui.horizontal_wrapped(|ui| {
        ui.add_space(14.0);
        ui.label(RichText::new(if app.board.graveyard { "Graveyard" } else { "Ideas" }).strong().size(15.0));
        ui.add_space(8.0);
        if !app.board.graveyard && ui.button("+ Idea").on_hover_text("Add a card or double-click empty space").clicked() {
            new_at_center = true;
        }
        ui.add_space(8.0);
        if ui.small_button("−").on_hover_text("Zoom out").clicked() {
            app.board.zoom = (app.board.zoom / 1.2).max(MIN_ZOOM);
        }
        ui.label(RichText::new(format!("{:.0}%", app.board.zoom * 100.0)).size(11.5).color(t.text_soft));
        if ui.small_button("+").on_hover_text("Zoom in").clicked() {
            app.board.zoom = (app.board.zoom * 1.2).min(MAX_ZOOM);
        }
        if ui.small_button("Fit").on_hover_text("Show every card").clicked() {
            want_fit = true;
        }
        ui.add_space(10.0);
        if ui.button(if app.board.graveyard { "Back to Ideas" } else { "Graveyard" }).clicked() {
            app.board.archive_view(!app.board.graveyard);
        }
        if app.board.graveyard && ui.button("Reuse from project…").clicked() {
            app.board.graveyard_selection.clear();
            app.board.graveyard_source = None;
            if let Some(host) = &app.host {
                host.open_story_artifact(app.inbox.clone(), "storycraft");
                app.board.graveyard_pending = true;
            } else if let Some(path) = app.pick(false, "Open source project", &["storycraft"], "") {
                use std::io::Read as _;
                let limit = scriptcraft_engine::io::MAX_FILE;
                let bytes = std::fs::File::open(&path).and_then(|file| {
                    let mut bytes = Vec::new();
                    file.take(limit + 1).read_to_end(&mut bytes)?;
                    Ok(bytes)
                });
                match bytes {
                    Ok(bytes) if bytes.len() as u64 > limit => app.set_status("Project is too large"),
                    Ok(bytes) => load_graveyard(app, scriptcraft_engine::b64::encode(&bytes)),
                    Err(error) => app.set_status(error.to_string()),
                }
            }
        }
        if !app.board.graveyard && ui.button("Inspiration").clicked() {
            let id = app.board.selected;
            if let Ok(value) = app.session.run("story.prompt", &json!({"id": id}))
                && let Some(question) = value["question"].as_str()
            {
                app.board.ghost = Some((id, question.into()));
            }
        }
    });
    let agent_ghost =
        app.board.selected.and_then(|id| app.session.script.story.ideas.get(&id)?.ghost.as_ref().map(|question| (Some(id), question.clone())));
    let ghost = app.board.ghost.clone().or(agent_ghost);
    if let Some((None, question)) = &ghost {
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(question).italics().color(t.text_soft));
            if ui.small_button("Use as idea").clicked() {
                let (x, y) = app.session.script.board.free_spot();
                edit(app, None, (x, y));
                if let Some(editor) = &mut app.board.editor {
                    editor.text.clone_from(question);
                }
                app.board.ghost = None;
            }
            if ui.small_button("Dismiss").clicked() {
                app.board.ghost = None;
            }
        });
    }
    if !app.board.graveyard && app.session.script.board.is_empty() {
        ui.vertical_centered(|ui| {
            ui.add_space(14.0);
            ui.heading("What are you imagining?");
            ui.horizontal_wrapped(|ui| {
                for kind in ["Idea", "Character", "Location", "Conflict", "Ending"] {
                    if ui.button(kind).clicked() {
                        edit(app, None, (60.0, 60.0));
                        if app.forms.get(&idea_slot(app, None)).is_none()
                            && let Some(editor) = &mut app.board.editor
                        {
                            editor.kind = kind.into();
                        }
                    }
                }
                if ui.button("Start writing").clicked() {
                    crate::split::show_page(app);
                }
            });
        });
    }
    ui.add_space(6.0);
    let (rect, _) = ui.allocate_exact_size(ui.available_size().max(vec2(100.0, 100.0)), Sense::hover());
    let id = board_id().with(ui.id());
    let bg = ui.interact(rect, id, Sense::click_and_drag());
    if !app.board.framed {
        app.board.framed = true;
        if app.board.selected.is_none() {
            app.board.selected = app.session.script.board.beats.iter().find(|b| in_view(app, b.id)).map(|b| b.id);
        }
        fit(app, rect.size());
    }
    if want_fit {
        fit(app, rect.size());
    }
    if let Some(id) = app.board.reveal.take()
        && let Some(b) = app.session.script.board.get(id)
    {
        let card = Rect::from_min_size(pos2(b.x, b.y), vec2(b.w, b.h));
        let size = rect.size() / app.board.zoom;
        if !Rect::from_min_size(app.board.pan.to_pos2(), size).contains_rect(card) {
            app.board.pan = card.center().to_vec2() - size * 0.5;
        }
    }
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 0.0, t.desk);
    // Dotted grid.
    let z = app.board.zoom;
    let step = 24.0 * z;
    if step >= 8.0 {
        let ox = (-app.board.pan.x * z).rem_euclid(step);
        let oy = (-app.board.pan.y * z).rem_euclid(step);
        let dot = t.text_soft.gamma_multiply(0.22);
        let mut y = rect.top() + oy;
        while y < rect.bottom() {
            let mut x = rect.left() + ox;
            while x < rect.right() {
                painter.circle_filled(pos2(x, y), 1.0, dot);
                x += step;
            }
            y += step;
        }
    }
    let to_screen = |app: &ScriptApp, x: f32, y: f32| rect.min + (vec2(x, y) - app.board.pan) * app.board.zoom;
    let to_board = |app: &ScriptApp, p: Pos2| (p - rect.min) / app.board.zoom + app.board.pan;
    // Pan and zoom.
    let hovering = ui.rect_contains_pointer(rect);
    if hovering {
        let (zd, scroll, at) = ui.input(|i| (i.zoom_delta(), i.smooth_scroll_delta, i.pointer.hover_pos()));
        if (zd - 1.0).abs() > 1e-4 {
            let anchor = at.unwrap_or(rect.center());
            let before = to_board(app, anchor);
            app.board.zoom = (app.board.zoom * zd).clamp(MIN_ZOOM, MAX_ZOOM);
            let after = to_board(app, anchor);
            app.board.pan += before - after;
        } else if scroll != Vec2::ZERO {
            app.board.pan -= scroll / app.board.zoom;
        }
    }
    if bg.dragged() && app.board.drag.is_none() {
        app.board.pan -= ui.input(|i| i.pointer.delta()) / app.board.zoom;
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
    }
    if bg.clicked() {
        app.board.selected = None;
        bg.request_focus();
    }
    if !app.board.graveyard
        && bg.double_clicked()
        && let Some(p) = bg.interact_pointer_pos()
    {
        let b = to_board(app, p);
        edit(app, None, (b.x, b.y));
    }
    if new_at_center {
        edit(app, None, toolbar_spot(app, rect.size()));
    }
    let story = &app.session.script.story;
    let mut hidden = std::collections::BTreeSet::new();
    let mut queue: Vec<_> = story.ideas.iter().filter(|(_, i)| i.collapsed).map(|(id, _)| *id).collect();
    while let Some(id) = queue.pop() {
        for (from, to) in &story.links {
            if *from == id && !story.ideas.get(to).is_some_and(|i| i.collapsed) && hidden.insert(*to) {
                queue.push(*to);
            }
        }
    }
    let beats: Vec<Beat> = app
        .session
        .script
        .board
        .beats
        .iter()
        .filter(|b| story.ideas.get(&b.id).is_some_and(|i| i.archived) == app.board.graveyard)
        .filter(|b| app.board.graveyard || !hidden.contains(&b.id))
        .cloned()
        .collect();
    for (from, to) in &story.links {
        if let (Some(a), Some(b)) = (beats.iter().find(|b| b.id == *from), beats.iter().find(|b| b.id == *to)) {
            let source = to_screen(app, a.x + a.w / 2.0, a.y + a.h / 2.0);
            let center = to_screen(app, b.x + b.w / 2.0, b.y + b.h / 2.0);
            let direction = center - source;
            let from_scale = (direction.x.abs() / (a.w * z / 2.0)).max(direction.y.abs() / (a.h * z / 2.0));
            let scale = (direction.x.abs() / (b.w * z / 2.0)).max(direction.y.abs() / (b.h * z / 2.0));
            let start = source + direction / from_scale.max(1.0);
            let end = center - direction / scale.max(1.0);
            let dx = (end.x - start.x) * 0.55;
            let curve = egui::epaint::CubicBezierShape::from_points_stroke(
                [start, start + vec2(dx, 0.), end - vec2(dx, 0.), end],
                false,
                Color32::TRANSPARENT,
                Stroke::new(1.6, t.accent.gamma_multiply(0.75)),
            );
            painter.add(curve);
            painter.circle_filled(start, 3., t.accent);
            if direction.length() > 8.0 {
                painter.arrow(end - direction.normalized() * 11.0, direction.normalized() * 11.0, Stroke::new(2.0, t.accent));
            }
            if let Some(edge) = story.connections.get(from).and_then(|edges| edges.get(to)) {
                let label = [edge.kind.as_str(), edge.label.as_str()].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · ");
                let char_count = ((end.x - start.x).abs() / 6.0).max(6.0) as usize;
                let label = elide(&label, char_count);
                painter.text(start.lerp(end, 0.5), Align2::CENTER_BOTTOM, label, FontId::proportional(12.0), t.text);
            }
        }
    }
    if beats.is_empty() {
        painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            if app.board.graveyard { "No archived ideas yet" } else { "Double-click to add an idea" },
            FontId::proportional(15.0),
            t.text_soft,
        );
    }
    // Cards, bottom to top.
    let pointer = ui.input(|i| i.pointer.interact_pos());
    let mut rects = Vec::new();
    let mut actions: Vec<(&'static str, serde_json::Value)> = Vec::new();
    let mut open_editor: Option<u32> = None;
    let scenes = app.session.script.scenes();
    for b in &beats {
        // Live geometry while this card is dragged.
        let (mut x, mut y, mut w, mut h) = (b.x, b.y, b.w, b.h);
        if let (Some(d), Some(p)) = (app.board.drag.filter(|d| d.id == b.id), pointer) {
            let dv = (p - d.from) / app.board.zoom;
            match d.kind {
                DragKind::Move => (x, y) = (d.orig.0 + dv.x, d.orig.1 + dv.y),
                DragKind::Resize => {
                    w = (d.orig.2 + dv.x).clamp(scriptcraft_doc::BEAT_MIN, scriptcraft_doc::BEAT_MAX);
                    h = (d.orig.3 + dv.y).clamp(scriptcraft_doc::BEAT_MIN, scriptcraft_doc::BEAT_MAX);
                }
            }
        }
        let r = Rect::from_min_size(to_screen(app, x, y), vec2(w, h) * z);
        rects.push((b.id, r));
        if !r.intersects(rect) {
            continue;
        }
        let sense = if app.board.graveyard { Sense::click() } else { Sense::click_and_drag() };
        let resp = ui.interact(r.intersect(rect), id.with(("beat", b.id)), sense);
        if app.board.graveyard {
            if resp.clicked() {
                app.board.selected = Some(b.id);
            }
            paint_card(ui, &painter, app, b, r, &scenes, app.board.selected == Some(b.id));
            resp.context_menu(|ui| beat_menu(app, ui, b, &scenes, &mut actions, &mut open_editor));
            continue;
        }
        if resp.drag_started() && ui.input(|i| i.modifiers.shift) {
            app.board.connection = Some(b.id);
        }
        if app.board.connection == Some(b.id)
            && resp.dragged()
            && let Some(pointer) = pointer
        {
            painter.line_segment([r.center(), pointer], (2.0, t.accent));
        }
        if resp.drag_stopped() && app.board.connection == Some(b.id) {
            app.board.connection = None;
            if let Some(pointer) = pointer
                && let Some(other) = beats.iter().rev().find(|other| {
                    other.id != b.id && Rect::from_min_size(to_screen(app, other.x, other.y), vec2(other.w, other.h) * z).contains(pointer)
                })
            {
                actions.push(("story.connect", json!({"from": b.id, "to": other.id})));
            }
        }
        let handle_r = Rect::from_min_size(r.right_bottom() - vec2(HANDLE, HANDLE), vec2(HANDLE, HANDLE));
        let handle = ui.interact(handle_r.intersect(rect), id.with(("beat-size", b.id)), Sense::drag());
        for (resp, kind) in [(&resp, DragKind::Move), (&handle, DragKind::Resize)] {
            if resp.drag_started()
                && app.board.connection != Some(b.id)
                && let Some(p) = ui.input(|i| i.pointer.press_origin()).or_else(|| resp.interact_pointer_pos())
            {
                app.board.drag = Some(Drag { id: b.id, kind, from: p, orig: (b.x, b.y, b.w, b.h) });
                app.board.selected = Some(b.id);
                resp.request_focus();
            }
        }
        if (resp.drag_stopped() || handle.drag_stopped())
            && let Some(d) = app.board.drag.take().filter(|d| d.id == b.id)
        {
            let moved = (x, y, w, h) != d.orig;
            if moved {
                actions.push(("beat.move", json!({"id": b.id, "x": x.round(), "y": y.round(), "w": w.round(), "h": h.round()})));
            }
        }
        if resp.clicked() {
            if let Some(from) = app.board.connection.take()
                && from != b.id
            {
                actions.push(("story.connect", json!({"from": from, "to": b.id})));
            }
            app.board.selected = Some(b.id);
            resp.request_focus();
        }
        if resp.double_clicked() {
            edit(app, Some(b.id), (b.x, b.y));
            app.board.inline = app.board.editor.take();
        }
        if handle.hovered() || handle.dragged() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeNwSe);
        } else if resp.dragged() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        } else if resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
        }
        paint_card(ui, &painter, app, b, r, &scenes, app.board.selected == Some(b.id));
        resp.context_menu(|ui| beat_menu(app, ui, b, &scenes, &mut actions, &mut open_editor));
    }
    if let Some((Some(source), question)) = ghost
        && let Some((_, card)) = rects.iter().find(|(id, _)| *id == source)
    {
        let at = (card.right_top() + vec2(10.0, 0.0)).clamp(rect.min, (rect.max - vec2(200.0, 100.0)).max(rect.min));
        egui::Area::new(id.with("ghost-card")).fixed_pos(at).show(ui.ctx(), |ui| {
            egui::Frame::popup(ui.style()).show(ui, |ui| {
                ui.set_max_width(185.0);
                ui.label(question.as_str());
                if ui.small_button("Use as idea").clicked() {
                    let point = to_board(app, card.right_top() + vec2(25.0, 0.0));
                    edit(app, None, (point.x, point.y));
                    if let Some(editor) = &mut app.board.editor {
                        editor.text = question;
                    }
                    app.board.connection = Some(source);
                    app.board.ghost = None;
                    if agent_has_ghost(app, source) {
                        actions.push(("story.ghost", json!({"id": source})));
                    }
                } else if ui.small_button("Dismiss").clicked() {
                    app.board.ghost = None;
                    if agent_has_ghost(app, source) {
                        actions.push(("story.ghost", json!({"id": source})));
                    }
                }
            });
        });
    }
    if let Some(mut edit) = app.board.inline.take()
        && let Some(card_id) = edit.id
        && let Some((_, card)) = rects.iter().find(|(id, _)| *id == card_id)
    {
        let slot = idea_slot(app, edit.id);
        let old = (edit.title.clone(), edit.text.clone());
        let mut keep = true;
        egui::Area::new(id.with(("inline", card_id))).fixed_pos(card.min).show(ui.ctx(), |ui| {
            egui::Frame::popup(ui.style()).show(ui, |ui| {
                let width = card.width().clamp(180.0, 440.0) - 18.0;
                let title = ui.add(egui::TextEdit::singleline(&mut edit.title).desired_width(width).hint_text("Title"));
                if std::mem::take(&mut edit.grab) {
                    title.request_focus();
                }
                ui.add(egui::TextEdit::multiline(&mut edit.text).desired_width(width).desired_rows(4));
                ui.horizontal(|ui| {
                    if (ui.button("Save").clicked() || (title.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter))))
                        && app.execute("beat.edit", json!({"id": card_id,"title": edit.title,"text":edit.text})).is_ok()
                    {
                        keep = false;
                    }
                    if ui.button("Discard").clicked() {
                        keep = false;
                    }
                });
            });
        });
        if !keep {
            app.forms.remove(&slot);
        } else if old.0 != edit.title || old.1 != edit.text {
            app.forms.put(slot, crate::form_drafts::Form::Idea(edit.clone()));
        }
        if keep && !ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            app.board.inline = Some(edit);
        }
    }
    app.board.rects = rects;
    if !ui.input(|i| i.pointer.any_down()) {
        app.board.drag = None;
    }
    // Keys, when the board has the keyboard.
    let focused = ui.memory(|m| m.focused().is_some_and(|f| f == id || app.session.script.board.beats.iter().any(|b| f == id.with(("beat", b.id)))));
    if focused
        && !app.board.graveyard
        && let Some(sel) = app.board.selected.filter(|id| in_view(app, *id))
    {
        let (del, enter, esc) = ui.input(|i| {
            (
                i.key_pressed(egui::Key::Delete) || i.key_pressed(egui::Key::Backspace),
                i.key_pressed(egui::Key::Enter),
                i.key_pressed(egui::Key::Escape),
            )
        });
        if del {
            actions.push(("beat.delete", json!({"id": sel})));
            app.board.selected = None;
        } else if enter {
            open_editor = Some(sel);
        } else if esc {
            app.board.selected = None;
        }
    }
    for (cmd, p) in actions {
        let go = matches!(cmd, "beat.goto" | "beat.toScene");
        if app.execute(cmd, p).is_ok() && go {
            crate::split::show_page(app);
        }
    }
    if let Some(i) = open_editor {
        edit(app, Some(i), (0.0, 0.0));
    }
    if let Some((data, cards)) = app.board.graveyard_source.take() {
        let mut keep = true;
        egui::Window::new("Reuse archived ideas").show(ui.ctx(), |ui| {
            egui::ScrollArea::vertical().max_height(280.0).show(ui, |ui| {
                for row in &cards {
                    let Some(id) = row["id"].as_u64().and_then(|n| u32::try_from(n).ok()) else { continue };
                    let mut selected = app.board.graveyard_selection.contains(&id);
                    if ui.checkbox(&mut selected, row["title"].as_str().unwrap_or("Untitled")).changed() {
                        if selected {
                            app.board.graveyard_selection.insert(id);
                        } else {
                            app.board.graveyard_selection.remove(&id);
                        }
                    }
                }
            });
            if ui.button("Import selected").clicked()
                && app.execute("story.graveyardImport", json!({"data": data, "ids": app.board.graveyard_selection})).is_ok()
            {
                app.board.graveyard = false;
                keep = false;
            }
            if ui.button("Cancel").clicked() {
                keep = false;
            }
        });
        if keep {
            app.board.graveyard_source = Some((data, cards));
        }
    }
}

fn agent_has_ghost(app: &ScriptApp, id: u32) -> bool {
    app.session.script.story.ideas.get(&id).is_some_and(|i| i.ghost.is_some())
}

pub(crate) fn load_graveyard(app: &mut ScriptApp, data: String) {
    if let Ok(serde_json::Value::Array(cards)) = app.execute("story.graveyardList", json!({"data": data})) {
        app.board.graveyard_source = Some((data, cards));
    }
}

fn paint_card(ui: &Ui, p: &egui::Painter, app: &ScriptApp, b: &Beat, r: Rect, scenes: &[scriptcraft_doc::Scene], selected: bool) {
    let t = app.tokens();
    let z = app.board.zoom;
    let shadow = egui::epaint::Shadow { offset: [0, 2], blur: 10, spread: 0, color: Color32::from_black_alpha(if t.dark { 110 } else { 34 }) };
    p.add(shadow.as_shape(r, egui::CornerRadius::same(6)));
    p.rect_filled(r, 6.0, t.card);
    let band = b.color.map(card_rgb);
    if let Some(c) = band {
        let top = Rect::from_min_size(r.min, vec2(r.width(), (8.0 * z).max(3.0)));
        p.rect_filled(top, egui::CornerRadius { nw: 6, ne: 6, sw: 0, se: 0 }, c);
    }
    let stroke = if selected { Stroke::new(2.5, t.accent) } else { Stroke::new(0.7, t.paper_edge) };
    p.rect_stroke(r, 6.0, stroke, StrokeKind::Inside);
    let pad = 10.0 * z;
    let inner = r.shrink(pad);
    let clip = p.with_clip_rect(r.shrink(2.0).intersect(p.clip_rect()));
    let mut y = inner.top() + 4.0 * z;
    if let Some(idea) = app.session.script.story.ideas.get(&b.id) {
        if let Some(asset) = idea.assets.iter().find(|id| {
            app.session
                .script
                .story
                .assets
                .get(*id)
                .is_some_and(|a| scriptcraft_engine::project::media_type(&a.name).is_some_and(|m| m.starts_with("image/")))
        }) && r.height() > 122. * z
        {
            let h = (r.height() - 118. * z).min(108. * z);
            crate::workspace::picture(ui, app, asset, Rect::from_min_size(r.min + vec2(2., 2.), vec2((r.width() - 4.).max(1.), h)));
            y += h;
        }
        let caption = if idea.collapsed { format!("{} · collapsed", idea.kind) } else { idea.kind.clone() };
        if !caption.is_empty() {
            clip.text(pos2(inner.left(), y), Align2::LEFT_TOP, caption, FontId::proportional((10.0 * z).max(6.0)), t.accent);
            y += 16.0 * z;
        }
    }
    if !b.title.is_empty() {
        let g = p.layout(b.title.clone(), FontId::proportional((14.0 * z).max(6.0)), t.text, inner.width().max(10.0));
        let h = g.size().y;
        clip.galley(pos2(inner.left(), y), g, t.text);
        y += h + 4.0 * z;
    }
    let linked = app.session.script.beat_scene(b.id);
    let foot = if linked.is_some() { 18.0 * z } else { 0.0 };
    if !b.text.is_empty() && y < inner.bottom() - foot {
        let g = p.layout(b.text.clone(), FontId::proportional((12.0 * z).max(5.0)), t.text_soft, inner.width().max(10.0));
        let body = p.with_clip_rect(Rect::from_min_max(pos2(inner.left(), y), pos2(inner.right(), inner.bottom() - foot)).intersect(p.clip_rect()));
        body.galley(pos2(inner.left(), y), g, t.text_soft);
    }
    if let Some(i) = linked {
        let sc = scenes.get(i);
        let num = sc.and_then(|s| s.number.clone()).unwrap_or_else(|| (i + 1).to_string());
        let head = sc.map_or(String::new(), |s| s.heading.clone());
        let chars = ((inner.width() / (6.6 * z)).max(4.0)) as usize;
        let scene_colour =
            sc.filter(|_| app.studio.show_colour).and_then(|scene| crate::studio::scene_mark(&app.session.script, scene.para, app.studio.colour));
        let (colour, mark) = scene_colour.unwrap_or((t.accent, ""));
        let label = if mark.is_empty() { format!("Scene {num} · {head}") } else { format!("{mark} Scene {num} · {head}") };
        clip.text(pos2(inner.left(), inner.bottom()), Align2::LEFT_BOTTOM, elide(&label, chars), FontId::proportional((11.0 * z).max(5.0)), colour);
    }
    if app.board.graveyard {
        return;
    }
    // Resize grip.
    let g = r.right_bottom() - vec2(5.0, 5.0);
    for k in 1..=2 {
        let d = k as f32 * 4.0;
        clip.line_segment([g - vec2(d, 0.0), g - vec2(0.0, d)], Stroke::new(1.0, t.text_soft.gamma_multiply(0.6)));
    }
}

fn beat_menu(
    app: &mut ScriptApp,
    ui: &mut Ui,
    b: &Beat,
    scenes: &[scriptcraft_doc::Scene],
    actions: &mut Vec<(&'static str, serde_json::Value)>,
    open_editor: &mut Option<u32>,
) {
    app.board.selected = Some(b.id);
    if app.board.graveyard {
        if ui.button("Restore idea").clicked() {
            actions.push(("story.idea", json!({"id":b.id,"archived":false})));
            ui.close();
        }
        return;
    }
    if ui.button("Edit idea…").clicked() {
        *open_editor = Some(b.id);
        ui.close();
    }
    if ui.button("Connect to another card").on_hover_text("Click another card or use Shift-drag between cards").clicked() {
        app.board.connection = Some(b.id);
        ui.close();
    }
    let outgoing: Vec<_> = app
        .session
        .script
        .story
        .links
        .iter()
        .filter(|(from, _)| *from == b.id)
        .filter_map(|(_, to)| Some((*to, app.session.script.board.get(*to)?.label().to_owned())))
        .collect();
    if !outgoing.is_empty() {
        ui.menu_button("Edit connections", |ui| {
            for (to, name) in outgoing {
                ui.menu_button(name, |ui| {
                    let mut edge = app.session.script.story.connections.get(&b.id).and_then(|edges| edges.get(&to)).cloned().unwrap_or_default();
                    let changed = ui.add(egui::TextEdit::singleline(&mut edge.kind).hint_text("Relationship type")).changed()
                        | ui.add(egui::TextEdit::singleline(&mut edge.label).hint_text("Relationship name")).changed();
                    if changed {
                        actions.push(("story.connect", json!({"from": b.id, "to": to, "kind": edge.kind, "label": edge.label})));
                    }
                    if ui.button("Remove connection").clicked() {
                        actions.push(("story.connect", json!({"from": b.id, "to": to, "remove": true})));
                        ui.close();
                    }
                });
            }
        });
    }
    let meta = app.session.script.story.ideas.get(&b.id).cloned().unwrap_or_default();
    if ui.button(if meta.collapsed { "Expand branch" } else { "Collapse branch" }).clicked() {
        actions.push(("story.idea", json!({"id": b.id, "collapsed": !meta.collapsed})));
        ui.close();
    }
    if ui.button(if meta.archived { "Restore idea" } else { "Send to graveyard" }).clicked() {
        actions.push(("story.idea", json!({"id": b.id, "archived": !meta.archived})));
        ui.close();
    }
    if ui.button("Attach image or voice note").clicked() {
        let mut state = std::mem::take(&mut app.studio);
        crate::studio::pick_media(app, &mut state, json!({"idea": b.id}));
        app.studio = state;
        ui.close();
    }
    for id in &meta.assets {
        if let Some(asset) = app.session.script.story.assets.get(id) {
            if scriptcraft_engine::project::media_type(&asset.name).is_some_and(|mime| mime.starts_with("audio/")) {
                if ui.button(format!("Play {}", asset.name)).clicked() {
                    if let Some(audio) = &mut app.audio {
                        audio.stop();
                    }
                    crate::studio::play_asset(app, id, 1.0);
                }
            } else {
                ui.small(&asset.name);
            }
        }
    }
    let linked = app.session.script.beat_scene(b.id);
    if ui.add_enabled(linked.is_some(), egui::Button::new("Go to Scene")).clicked() {
        actions.push(("beat.goto", json!({"id": b.id})));
        ui.close();
    }
    ui.menu_button("Link to Scene", |ui| {
        egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
            for sc in scenes {
                let num = sc.number.clone().unwrap_or_else(|| (sc.index + 1).to_string());
                if ui.selectable_label(linked == Some(sc.index), format!("{num}  {}", elide(&sc.heading, 40))).clicked() {
                    actions.push(("beat.link", json!({"id": b.id, "scene": sc.index})));
                    ui.close();
                }
            }
        });
        ui.separator();
        if let Some(index) = linked
            && meta.entity.is_none()
            && ui.button(if meta.sync_heading { "Keep title independent" } else { "Sync title with heading" }).clicked()
        {
            actions.push(("beat.link", json!({"id": b.id, "scene": index, "syncHeading": !meta.sync_heading})));
            ui.close();
        }
        if ui.add_enabled(linked.is_some(), egui::Button::new("Unlink")).clicked() {
            actions.push(("beat.link", json!({"id": b.id, "scene": null})));
            ui.close();
        }
    });
    if ui.button("Create scene").on_hover_text("Add a scene using this idea as its heading and link them").clicked() {
        actions.push(("beat.toScene", json!({"id": b.id})));
        ui.close();
    }
    ui.separator();
    ui.horizontal(|ui| {
        for c in CardColor::ALL {
            let (r, resp) = ui.allocate_exact_size(vec2(18.0, 18.0), Sense::click());
            ui.painter().circle_filled(r.center(), 8.0, card_rgb(c));
            if b.color == Some(c) {
                ui.painter().circle_stroke(r.center(), 9.5, Stroke::new(1.5, ui.visuals().text_color()));
            }
            if resp.on_hover_text(c.id()).clicked() {
                actions.push(("beat.edit", json!({"id": b.id, "color": c.id()})));
                ui.close();
            }
        }
    });
    if ui.button("No Colour").clicked() {
        actions.push(("beat.edit", json!({"id": b.id, "color": null})));
        ui.close();
    }
    ui.separator();
    if ui.button("Delete idea").clicked() {
        actions.push(("beat.delete", json!({"id": b.id})));
        ui.close();
    }
}

/// The Beat window (new or edit).
pub fn dialog(app: &mut ScriptApp, ctx: &egui::Context) {
    let Some(mut ed) = app.board.editor.take() else { return };
    let t = app.tokens();
    let scenes = app.session.script.scenes();
    let (mut save, mut cancel, mut delete, mut goto, mut to_scene) = (false, false, false, false, false);
    let mut open = true;
    let slot = idea_slot(app, ed.id);
    let before = ed.clone();
    egui::Window::new(if ed.id.is_some() { "Edit idea" } else { "New idea" })
        .id(Id::new("beat-editor"))
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .pivot(Align2::CENTER_TOP)
        .default_pos(ctx.content_rect().center_top() + vec2(0.0, 110.0))
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label("Kind");
                egui::ComboBox::from_id_salt("idea-kind").selected_text(if ed.kind.is_empty() { "Idea" } else { &ed.kind }).show_ui(ui, |ui| {
                    for kind in ["Idea", "Character", "Location", "Conflict", "Ending"] {
                        ui.selectable_value(&mut ed.kind, kind.to_owned(), kind);
                    }
                });
            });
            let r = ui.add(egui::TextEdit::singleline(&mut ed.title).hint_text("Title").desired_width(380.0).font(FontId::proportional(15.0)));
            if std::mem::take(&mut ed.grab) {
                r.request_focus();
            }
            save = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            ui.add(egui::TextEdit::multiline(&mut ed.text).hint_text("What happens…").desired_rows(5).desired_width(380.0));
            if let Some(id) = ed.id {
                let recording = app.audio.as_ref().is_some_and(|audio| audio.recording());
                if ui.add_enabled(app.audio.is_some(), egui::Button::new(if recording { "Stop recording" } else { "Record voice note" })).clicked()
                    && let Some(audio) = &mut app.audio
                {
                    match audio.record(app.inbox.clone(), ctx.clone()) {
                        Ok(()) => app.studio.asset_target = Some(json!({"idea": id})),
                        Err(error) => app.set_status(error),
                    }
                }
                let assets = app.session.script.story.ideas.get(&id).map(|i| i.assets.clone()).unwrap_or_default();
                for key in assets {
                    if let Some(asset) = app.session.script.story.assets.get(&key)
                        && let Some(kind) = scriptcraft_engine::project::media_type(&asset.name)
                    {
                        if kind.starts_with("image/") {
                            crate::studio::image(ui, &key, &asset.bytes, vec2(280.0, 150.0));
                        } else if ui.button(format!("Play {}", asset.name)).clicked() {
                            if let Some(audio) = &mut app.audio {
                                audio.stop();
                            }
                            crate::studio::play_asset(app, &key, 1.0);
                        }
                    }
                }
            }
            ui.horizontal(|ui| {
                ui.label("Colour");
                for c in std::iter::once(None).chain(CardColor::ALL.into_iter().map(Some)) {
                    let (rr, resp) = ui.allocate_exact_size(vec2(18.0, 18.0), Sense::click());
                    match c {
                        Some(c) => {
                            ui.painter().circle_filled(rr.center(), 7.5, card_rgb(c));
                        }
                        None => {
                            ui.painter().circle_stroke(rr.center(), 7.0, Stroke::new(1.2, t.text_soft));
                        }
                    }
                    if ed.color == c {
                        ui.painter().circle_stroke(rr.center(), 9.5, Stroke::new(1.5, ui.visuals().text_color()));
                    }
                    if resp.on_hover_text(c.map_or("none", CardColor::id)).clicked() {
                        ed.color = c;
                    }
                }
            });
            ui.horizontal(|ui| {
                ui.label("Scene");
                let label = |i: Option<usize>| match i.and_then(|i| scenes.get(i)) {
                    Some(sc) => format!("{}  {}", sc.number.clone().unwrap_or_else(|| (sc.index + 1).to_string()), elide(&sc.heading, 36)),
                    None => "Not linked".to_string(),
                };
                egui::ComboBox::from_id_salt("beat-scene").width(300.0).selected_text(label(ed.scene)).show_ui(ui, |ui| {
                    ui.selectable_value(&mut ed.scene, None, "Not linked");
                    for sc in &scenes {
                        ui.selectable_value(&mut ed.scene, Some(sc.index), label(Some(sc.index)));
                    }
                });
            });
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui.button(if ed.id.is_some() { "Save" } else { "Add idea" }).clicked() {
                    save = true;
                }
                if ui.button(if app.forms.get(&slot).is_some() { "Discard" } else { "Cancel" }).clicked() {
                    cancel = true;
                }
                if ed.id.is_some() {
                    if ui.add_enabled(ed.scene.is_some(), egui::Button::new("Go to Scene")).clicked() {
                        save = true;
                        goto = true;
                    }
                    if ui.button("Create scene").clicked() {
                        save = true;
                        to_scene = true;
                    }
                    if ui.button("Delete").clicked() {
                        delete = true;
                    }
                }
            });
        });
    if cancel {
        app.forms.remove(&slot);
        return;
    }
    if before.title != ed.title || before.text != ed.text || before.color != ed.color || before.kind != ed.kind || before.scene != ed.scene {
        ed.scene_id = ed.linked_scene(app);
        if ed.id.is_none() && ed.title.is_empty() && ed.text.is_empty() && ed.scene.is_none() && ed.color.is_none() {
            app.forms.remove(&slot);
        } else {
            app.forms.put(slot.clone(), crate::form_drafts::Form::Idea(ed.clone()));
        }
    }
    if !open || !egui::Popup::is_any_open(ctx) && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
        return;
    }
    if delete {
        app.forms.remove(&slot);
        if let Some(id) = ed.id {
            app.run("beat.delete", json!({"id": id}));
        }
        return;
    }
    if !save {
        app.board.editor = Some(ed);
        return;
    }
    let color = ed.color.map(CardColor::id);
    let id = match ed.id {
        Some(id) => {
            if app.execute("beat.edit", json!({"id": id, "title": ed.title, "text": ed.text, "color": color, "kind": ed.kind})).is_err() {
                app.board.editor = Some(ed);
                return;
            }
            if app.session.script.beat_scene(id) != ed.scene {
                app.run("beat.link", json!({"id": id, "scene": ed.scene}));
            }
            Some(id)
        }
        None => app
            .execute(
                "beat.add",
                json!({"title": ed.title, "text": ed.text, "kind": ed.kind, "color": color, "x": ed.at.0, "y": ed.at.1, "scene": ed.scene}),
            )
            .ok()
            .and_then(|v| v["id"].as_u64())
            .and_then(|i| u32::try_from(i).ok()),
    };
    if id.is_some() {
        app.forms.remove(&slot);
        if ed.id.is_none() {
            app.board.reveal = id;
        }
    }
    app.board.selected = id;
    if let Some(id) = id
        && let Some(from) = app.board.connection.take()
        && from != id
    {
        app.run("story.connect", json!({"from": from, "to": id}));
    }
    if let Some(id) = id {
        if to_scene {
            app.run("beat.toScene", json!({"id": id}));
            crate::split::show_page(app);
        } else if goto {
            app.run("beat.goto", json!({"id": id}));
            crate::split::show_page(app);
        }
    }
    if id.is_none() {
        app.board.editor = Some(ed);
    }
}
