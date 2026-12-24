//! Episodic projects keep the live episode in Session so editing, pagination,
//! reports and episode exports all use the same code as a single screenplay.
use crate::{CmdError, CmdResult, CommandSpec, Session, p};
use scriptcraft_doc::{
    Element, Para, Script, StructureKind,
    series::{Continuity, Episode, Season, Series},
};
use serde_json::{Value, json};
use std::{collections::BTreeSet, sync::Arc};
#[cfg(test)]
#[path = "series_tests.rs"]
mod tests;

pub fn specs() -> Vec<CommandSpec> {
    use CommandSpec as C;
    vec![
        C::new("series.create", "Make Series", "Series", create).params("{title, episode}"),
        C::new("series.list", "List Seasons and Episodes", "Series", list).pure(),
        C::new("series.addSeason", "Add Season", "Series", add_season).params("{title}"),
        C::new("series.addEpisode", "Add Episode", "Series", add_episode).params("{season, title, synopsis?}"),
        C::new("series.edit", "Edit Series Details", "Series", edit).params("{code?, season?, title?, synopsis?, status?}"),
        C::new("series.open", "Open Episode", "Series", open).params("{code, scene?}").pure(),
        C::new("series.link", "Link Setup to Payoff", "Series", link).params("{from, setup, to, payoff, note?, remove?}"),
        C::new("series.pdf", "Export Season PDF", "Series", pdf).params("{season, episodes?, restart?, newPage?, acts?, path?}").pure(),
    ]
}

fn bad(s: &str) -> CmdError {
    CmdError::Params(s.to_owned())
}
fn text(v: &Value, key: &str, limit: usize) -> Result<String, CmdError> {
    let raw = p::req_str(v, key)?;
    if raw.len() > limit || raw.contains('\0') || (key != "synopsis" && key != "note" && raw.trim().is_empty()) {
        return Err(bad("Missing or oversized series field"));
    }
    Ok(raw.trim().to_owned())
}

fn series(s: &mut Session) -> Result<&mut Series, CmdError> {
    s.script.story.series.as_mut().map(Arc::make_mut).ok_or_else(|| bad("Create a series first"))
}

fn number(v: &Value) -> Result<usize, CmdError> {
    p::req_usize(v, "season")?.checked_sub(1).ok_or_else(|| bad("Season numbers start at 1"))
}

fn create(s: &mut Session, v: &Value) -> CmdResult {
    if s.collab.active() {
        return Err(bad("Leave the live collaboration session before creating a series"));
    }
    if s.script.story.series.is_some() {
        return Err(bad("Already a series"));
    }
    let episode =
        Episode { code: "S01E01".into(), title: text(v, "episode", 160)?, synopsis: String::new(), status: "Draft 1".into(), document: None };
    s.script.story.series = Some(Arc::new(Series {
        title: text(v, "title", 160)?,
        active: episode.code.clone(),
        seasons: vec![Season { title: "Season 1".into(), episodes: vec![episode] }],
        links: vec![],
    }));
    Ok(json!({"code":"S01E01"}))
}
fn list(s: &mut Session, _: &Value) -> CmdResult {
    let Some(book) = &s.script.story.series else { return Ok(json!({"seasons":[]})) };
    let seasons: Vec<_> = book
        .seasons
        .iter()
        .map(|season| {
            let episodes: Vec<_> =
                season.episodes.iter().map(|e| json!({"code": e.code,"title":e.title,"synopsis":e.synopsis,"status":e.status})).collect();
            json!({"title":season.title,"episodes":episodes})
        })
        .collect();
    Ok(json!({"active":book.active,"title":book.title,"seasons":seasons,"links":book.links}))
}
fn add_season(s: &mut Session, v: &Value) -> CmdResult {
    let book = series(s)?;
    if book.seasons.len() >= 99 {
        return Err(bad("Season limit reached"));
    }
    book.seasons.push(Season { title: text(v, "title", 160)?, episodes: vec![] });
    Ok(json!({"season":book.seasons.len()}))
}
fn add_episode(s: &mut Session, v: &Value) -> CmdResult {
    let n = number(v)?;
    let mut doc = Script::new();
    doc.settings.cast = s.script.settings.cast.clone();
    doc.settings.cast.members.clear();
    doc.settings.elements = s.script.settings.elements;
    doc.settings.scene_letters = s.script.settings.scene_letters;
    doc.settings.page = s.script.settings.page.clone();
    let book = series(s)?;
    if book.episodes().count() >= 500 {
        return Err(bad("Episode limit reached"));
    }
    let season = book.seasons.get_mut(n).ok_or_else(|| bad("Unknown season"))?;
    let code = format!("S{:02}E{:02}", n + 1, season.episodes.len() + 1);
    doc.reconcile_story();
    let title = text(v, "title", 160)?;
    let synopsis = if v.get("synopsis").is_some() { text(v, "synopsis", 4096)? } else { String::new() };
    season.episodes.push(Episode { code: code.clone(), title, synopsis, status: "Outline".into(), document: Some(Arc::new(doc)) });
    Ok(json!({"code":code}))
}
fn edit(s: &mut Session, v: &Value) -> CmdResult {
    let book = series(s)?;
    if v.get("code").is_some() {
        let e = book.episode_mut(p::req_str(v, "code")?).ok_or_else(|| bad("Unknown episode"))?;
        if v.get("title").is_some() {
            e.title = text(v, "title", 160)?;
        }
        if v.get("status").is_some() {
            e.status = text(v, "status", 40)?;
        }
        if v.get("synopsis").is_some() {
            e.synopsis = text(v, "synopsis", 4096)?;
        }
    } else if v.get("season").is_some() {
        book.seasons.get_mut(number(v)?).ok_or_else(|| bad("Unknown season"))?.title = text(v, "title", 160)?;
    } else {
        book.title = text(v, "title", 160)?;
    }
    Ok(json!({}))
}

fn open(s: &mut Session, v: &Value) -> CmdResult {
    let code = p::req_str(v, "code")?;
    let doc = s.script.episode(code).ok_or_else(|| bad("Unknown episode"))?;
    let at = if v.get("scene").is_some() {
        let id = p::req_str(v, "scene")?;
        doc.paras.iter().position(|x| x.element == Element::SceneHeading && x.scene_id == id).ok_or_else(|| bad("Unknown scene"))?
    } else {
        0
    };
    if s.script.episode_code() != Some(code) {
        if s.collab.active() {
            return Err(bad("Leave the live collaboration session before switching episodes"));
        }
        let book = series(s)?;
        let previous = book.active.clone();
        if book.episode(&previous).is_none() {
            return Err(bad("Invalid active episode"));
        }
        let target = book.episode_mut(code).and_then(|e| e.document.take()).ok_or_else(|| bad("Missing episode"))?;
        let mut next = Arc::unwrap_or_clone(target);
        s.script.story.transfer_bible(&mut next.story);
        let old = std::mem::replace(&mut s.script, next);
        let book = series(s)?;
        if let Some(e) = book.episode_mut(&previous) {
            e.document = Some(Arc::new(old));
        }
        book.active = code.into();
        s.script.discover_story_entities();
        s.script.reconcile_story();
        s.storyboard_upload = None;
        s.invalidate();
    }
    super::set_caret(s, scriptcraft_doc::Pos::new(at, 0));
    Ok(json!({"code":code,"paragraph":at}))
}
fn link(s: &mut Session, v: &Value) -> CmdResult {
    let entry = Continuity {
        from: text(v, "from", 24)?,
        setup: text(v, "setup", 64)?,
        to: text(v, "to", 24)?,
        payoff: text(v, "payoff", 64)?,
        note: if v.get("note").is_some() { text(v, "note", 2048)? } else { String::new() },
    };
    let remove = v["remove"] == true;
    if !remove {
        for (code, scene) in [(&entry.from, &entry.setup), (&entry.to, &entry.payoff)] {
            if !s.script.episode(code).is_some_and(|doc| doc.paras.iter().any(|p| p.element == Element::SceneHeading && p.scene_id == *scene)) {
                return Err(bad("Choose an existing scene in each episode"));
            }
        }
    }
    let book = series(s)?;
    book.links.retain(|l| (&l.from, &l.setup, &l.to, &l.payoff) != (&entry.from, &entry.setup, &entry.to, &entry.payoff));
    if !remove {
        if book.links.len() >= 4096 {
            return Err(bad("Continuity link limit reached"));
        }
        book.links.push(entry);
    }
    Ok(json!({"links":book.links.len()}))
}

/// Both reader and PDF use this transient copy. Numbering never rewrites
/// production numbers, page locks or act markers in the actual episodes.
pub fn compile(script: &Script, v: &Value) -> Result<(Script, scriptcraft_layout::Layout), CmdError> {
    let season = script.story.series.as_ref().and_then(|b| b.seasons.get(number(v).ok()?)).ok_or_else(|| bad("Unknown season"))?;
    let mut selected = BTreeSet::new();
    if let Some(values) = v.get("episodes") {
        for value in values.as_array().filter(|xs| !xs.is_empty() && xs.len() <= 500).ok_or_else(|| bad("Select one or more episodes"))? {
            let code =
                value.as_str().filter(|code| season.episodes.iter().any(|e| e.code == *code)).ok_or_else(|| bad("Unknown episode in selection"))?;
            selected.insert(code);
        }
    }
    let mut paras = vec![];
    let mut breaks = BTreeSet::new();
    let mut lists = std::collections::BTreeMap::new();
    let mut fronts = std::collections::BTreeMap::<usize, Vec<_>>::new();
    let mut num = 0usize;
    for e in &season.episodes {
        if !selected.is_empty() && !selected.contains(e.code.as_str()) {
            continue;
        }
        let doc = script.episode(&e.code).ok_or_else(|| bad("Missing episode"))?;
        let credits = scriptcraft_layout::episode_cast_pages(doc, script, scriptcraft_doc::Paper::default(), Some(&e.code));
        if !credits.is_empty() {
            let before = if v["newPage"] == false { 0 } else { paras.len() };
            fronts.entry(before).or_default().extend(credits);
        }
        if v["restart"] != false {
            num = 0
        }
        if v["newPage"] != false {
            breaks.insert(paras.len());
        }
        paras.push(Para::new(Element::General, format!("{}    /    {}", e.code, e.title)));
        for (index, p) in doc.paras.iter().enumerate() {
            if v["acts"] != false {
                for point in p.structure.iter().filter(|x| x.kind == StructureKind::Act) {
                    paras.push(Para::new(Element::General, &point.title));
                }
            }
            if paras.len() >= scriptcraft_doc::MAX_PARAS {
                return Err(bad("Select fewer episodes"));
            }
            let mut para = p.clone();
            para.page_lock.clear();
            if para.element == Element::SceneHeading {
                if let Some(line) = doc.episode_cast_line(index, script) {
                    lists.insert(paras.len(), line);
                }
                num += 1;
                para.scene_number = Some(num.to_string());
            }
            paras.push(para)
        }
    }
    if paras.is_empty() {
        return Err(bad("No episodes selected"));
    }
    let mut document = Script::from_paras(paras)?;
    document.settings.show_scene_numbers = true;
    document.settings.title_page = false;
    let layout = scriptcraft_layout::layout_with_cast(&document, scriptcraft_layout::Mode::Pages, &breaks, &lists, fronts);
    Ok((document, layout))
}
fn pdf(s: &mut Session, v: &Value) -> CmdResult {
    let (doc, layout) = compile(&s.script, v)?;
    let bytes = scriptcraft_pdf::export_layout(&doc, &layout).map_err(|e| CmdError::Failed(e.to_string()))?;
    let name = format!("Season {}.pdf", number(v)? + 1);
    if let Some(path) = p::str(v, "path") {
        let path = std::path::Path::new(path);
        if crate::io::Format::of(path) != Some(crate::io::Format::Pdf) {
            return Err(bad("Use a PDF path"));
        }
        crate::io::write_bytes(path, &bytes).map_err(CmdError::Failed)?;
        return Ok(json!({"pages":layout.script_pages(),"name":name}));
    }
    Ok(json!({"name":name,"pages":layout.script_pages(),"data":crate::b64::encode(&bytes)}))
}
