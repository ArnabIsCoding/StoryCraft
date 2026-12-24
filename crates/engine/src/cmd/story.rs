//! One command surface for visual workspaces, CLI, browser hosts and agents.

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;
use std::sync::Arc;

use scriptcraft_doc::story::{
    self, Asset, Branch, Character, Connection, Entity, Fact, FactEvent, Location, Relationship, ScenePlan, Shot, SuggestedEdit, Suggestion,
    TextChange,
};
use scriptcraft_doc::{Element, Para, Pos, Scene, Script, clean_beat_title, heading_parts, voices::character_key};
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use crate::{CmdError, CmdResult, CommandSpec, Session, p, project};

#[path = "story_history.rs"]
mod history;
#[path = "story_media.rs"]
mod media;

pub const PROMPTS: [&str; 5] = [
    "What does your character want but refuse to ask for?",
    "What would change if this scene happened somewhere unexpected?",
    "What does the audience know that your character doesn't?",
    "Which detail from the opening could return in the ending?",
    "What choice makes the next scene inevitable?",
];

pub fn specs() -> Vec<CommandSpec> {
    use CommandSpec as C;
    vec![
        C::new("story.graph", "Story Graph", "Ideas", graph).pure(),
        C::new("story.idea", "Edit Idea", "Ideas", idea).params("{id, kind?, archived?, collapsed?, asset?}"),
        C::new("story.connect", "Connect Ideas", "Ideas", connect).params("{from, to, kind?, label?, remove?}"),
        C::new("story.discover", "Discover Screenplay Characters and Locations", "Story", discover),
        C::new("story.characters", "Character Profiles", "Characters", |s, _| Ok(json!(s.script.story.characters))).pure(),
        C::new("story.locations", "Location Profiles", "Moodboard", |s, _| Ok(json!(s.script.story.locations))).pure(),
        C::new("story.prompt", "Inspiration", "Ideas", prompt).params("{index?, id?}").pure(),
        C::new("story.ghost", "Update Ghost Suggestion", "Ideas", ghost).params("{id, question?}"),
        C::new("story.scenes", "Story Scenes", "Story", scenes).pure(),
        C::new("story.scene", "Scene Context", "Story", scene).params("{scene}").pure(),
        C::new("story.plan", "Edit Scene Plan", "Story", scene_plan).params("{scene, plan}"),
        C::new("story.emotion", "Draw Emotion Curve", "Story", emotion).params("{emotion, levels}"),
        C::new("story.fact", "Record Story Fact", "Story", fact).params("{scene, fact}"),
        C::new("story.foreshadow", "Link Setup and Payoff", "Story", foreshadow).params("{setup, payoff, remove?}"),
        C::new("story.storyline", "Set Storyline Colour", "Story", storyline).params("{name, rgb}"),
        C::new("story.character", "Edit Character", "Characters", character).params("{id?, character, reviewProse?, scene?}"),
        C::new("story.relate", "Set Relationship", "Characters", relate).params("{relationship}"),
        C::new("story.state", "Character State", "Characters", state).params("{character, scene}").pure(),
        C::new("story.diagnostics", "Story Debugger", "Story", diagnostics).pure(),
        C::new("story.explain", "Inspect Diagnostic Evidence", "Story", explain).params("{id}").pure(),
        C::new("story.proposeExplanation", "Propose Diagnostic Explanation", "Story", propose_explanation).params("{id, rationale}"),
        C::new("story.pacing", "Set Scene Length Target", "Story", pacing).params("{pages}"),
        C::new("story.thresholds", "Set Story Debugger Thresholds", "Story", thresholds).params("{absence?, storylineGap?}"),
        C::new("story.milestone", "Set Structure Milestone", "Story", milestone).params("{structure, name, scene?}"),
        C::new("story.chronology", "Move Scene in Chronology", "Story", chronology).params("{scene, before?}"),
        C::new("story.dismiss", "Dismiss Diagnostic", "Story", dismiss).params("{id}"),
        C::new("story.branch", "Create Draft Branch", "Story", branch).params("{name, scene?}"),
        C::new("story.capture", "Capture Alternate Draft", "Story", capture).params("{name}"),
        C::new("story.compare", "Compare Branch", "Story", compare).params("{name}").pure(),
        C::new("story.applyBranch", "Apply Branch", "Story", apply_branch).params("{name, scene?, restore?, resolve?}"),
        C::new("story.branches", "List Branches", "Story", history::list).pure(),
        C::new("story.switchBranch", "Switch Project Branch", "Story", history::switch).params("{name}"),
        C::new("story.revision", "Inspect Branch Revision", "Story", history::inspect).params("{name, revision}").pure(),
        C::new("story.restorePassage", "Recover or Merge Passage", "Story", history::passage)
            .params("{name, revision, scene, from, to, at, replace?}"),
        C::new("story.propose", "Propose Scene Edit", "Script", propose).params("{scene, action? | paragraphs?, from?, to?, rationale}"),
        C::new("story.proposeDialogue", "Propose Dialogue Edit", "Script", propose_dialogue).params("{scene, paragraph, text, rationale}"),
        C::new("story.review", "Review Suggestion", "Script", review).params("{id, accept}"),
        C::new("story.asset", "Attach Media", "Moodboard", asset).params("{name, data, scene?, idea?, shot?, role?}"),
        C::new("story.beginFrame", "Begin Frame Transfer", "Preview", begin_frame).params("{shot, name}").pure(),
        C::new("story.frameChunk", "Transfer Frame Chunk", "Preview", frame_chunk).params("{token, data}").pure(),
        C::new("story.finishFrame", "Finish Frame Transfer", "Preview", finish_frame).params("{token}"),
        C::new("story.reference", "Link Existing Media", "Moodboard", media::reference)
            .params("{asset, scene?, idea?, character?, location?, remove?}"),
        C::new("story.referenceCard", "Arrange Reference Card", "Moodboard", media::reference_card)
            .params("{id?, asset?, x?, y?, group?, notes?, remove?}"),
        C::new("story.palette", "Edit Reference Palette", "Moodboard", media::palette).params("{name, colours?, remove?}"),
        C::new("story.graveyardList", "Read Archived Ideas", "Ideas", media::graveyard_list).params("{data}").pure(),
        C::new("story.graveyardImport", "Reuse Archived Ideas", "Ideas", media::graveyard_import).params("{data, ids}"),
        C::new("story.shot", "Edit Storyboard Shot", "Preview", shot).params("{id?, scene?, label?, frames?, before?, remove?, captions?}"),
        C::new("story.shots", "List Storyboard Shots", "Preview", |s, _| Ok(json!(crate::animatic::timeline(&s.script)))).pure(),
        C::new("story.timing", "Estimate Scene Duration", "Preview", timing).params("{scene}").pure(),
        C::new("story.previewFrame", "Render Preview Frame", "Preview", preview_frame).params("{frame?}").pure(),
        C::new("story.previewVideo", "Render Preview Video", "Preview", preview_video).params("{path}").pure(),
        C::new("story.importBoard", "Synchronize BoardCraft Panels", "Preview", import_board).params("{text, apply?}"),
        C::new("story.brief", "Storyboard Brief", "Preview", brief).params("{shot}").pure(),
    ]
}

fn field<T: DeserializeOwned>(v: &Value, key: &str) -> Result<T, CmdError> {
    serde_json::from_value(v.get(key).cloned().unwrap_or(Value::Null)).map_err(|e| CmdError::Params(format!("{key}: {e}")))
}

fn nonempty(v: &Value, key: &str, max: usize) -> Result<String, CmdError> {
    let value = p::req_str(v, key)?.trim();
    if value.is_empty() || value.chars().count() > max || value.contains('\0') {
        return Err(CmdError::Params(format!("{key} must have 1–{max} characters")));
    }
    Ok(value.into())
}

fn scene_span(script: &Script, id: &str) -> Result<Range<usize>, CmdError> {
    span_in(&script.paras, id).ok_or_else(|| CmdError::Params(format!("No scene {id}")))
}

fn span_in(paras: &[Para], id: &str) -> Option<Range<usize>> {
    let from = paras.iter().position(|p| p.element == Element::SceneHeading && p.scene_id == id)?;
    let end = paras.iter().enumerate().skip(from + 1).find(|(_, p)| p.element == Element::SceneHeading).map_or(paras.len(), |(i, _)| i);
    Some(from..end)
}

fn graph(s: &mut Session, _: &Value) -> CmdResult {
    Ok(json!({"cards": s.script.board.beats, "ideas": s.script.story.ideas, "links": s.script.story.links, "connections": s.script.story.connections,
        "characters": s.script.story.characters, "locations": s.script.story.locations, "foreshadowing": s.script.story.foreshadowing}))
}

fn discover(s: &mut Session, _: &Value) -> CmdResult {
    s.script.discover_story_entities();
    Ok(json!({"characters": s.script.story.characters.len(), "locations": s.script.story.locations.len()}))
}

pub(super) fn set_idea_title(s: &mut Session, id: u32, input: &str) -> Result<(), CmdError> {
    let title = clean_beat_title(input);
    if let Some(idea) = s.script.story.ideas.get(&id) {
        match idea.entity.clone() {
            Some(Entity::Character(id)) => {
                if let Some(mut profile) = s.script.story.characters.get(&id).cloned() {
                    profile.name = title.clone();
                    character(s, &json!({"id": id, "character": profile, "reviewProse": true}))?;
                }
            }
            Some(Entity::Location(id)) => {
                if title.is_empty()
                    || title.len() > 200
                    || s.script.story.locations.iter().any(|(key, l)| *key != id && l.name.to_uppercase() == title.to_uppercase())
                {
                    return Err(CmdError::Params("Enter a unique location name of up to 200 bytes".into()));
                }
                if let Some(location) = s.script.story.locations.get_mut(&id) {
                    location.name = title.clone();
                }
            }
            None if idea.sync_heading => {
                if let Some(para) = s.script.beat_para(id) {
                    let heading = s.script.para_mut(para)?;
                    heading.text = title.to_uppercase();
                }
            }
            None => {}
        }
    }
    Ok(())
}

pub(super) fn idea(s: &mut Session, v: &Value) -> CmdResult {
    let id: u32 = field(v, "id")?;
    let card = s.script.board.get(id).ok_or_else(|| CmdError::Params("No idea card with that ID".into()))?;
    if let Some(asset) = p::str(v, "asset")
        && !s.script.story.assets.contains_key(asset)
    {
        return Err(CmdError::Params("No such asset".into()));
    }
    let kind = p::str(v, "kind").map(|k| k.trim().chars().take(40).collect::<String>());
    let entity = match kind.as_deref() {
        Some("Character") => {
            let key = character_key(&card.title);
            if key.is_empty() || card.title.len() > 120 {
                return Err(CmdError::Params("Give the character card a name of up to 120 bytes".into()));
            }
            let existing = s.script.story.characters.iter().find(|(_, c)| character_key(&c.name) == key).map(|(id, _)| id.clone());
            let key = match existing {
                Some(key) => key,
                None => {
                    let key = story::new_id().map_err(CmdError::Failed)?;
                    s.script.story.characters.insert(key.clone(), Character { name: card.title.clone(), ..Default::default() });
                    key
                }
            };
            Some(Entity::Character(key))
        }
        Some("Location") => {
            if card.title.is_empty() || card.title.len() > 200 {
                return Err(CmdError::Params("Give the location card a name of up to 200 bytes".into()));
            }
            let name = card.title.to_uppercase();
            let existing = s.script.story.locations.iter().find(|(_, l)| l.name.to_uppercase() == name).map(|(id, _)| id.clone());
            let key = match existing {
                Some(key) => key,
                None => {
                    let key = story::new_id().map_err(CmdError::Failed)?;
                    s.script.story.locations.insert(key.clone(), Location { name: card.title.clone(), ..Default::default() });
                    key
                }
            };
            Some(Entity::Location(key))
        }
        _ => None,
    };
    let idea = s.script.story.ideas.entry(id).or_default();
    if let Some(kind) = kind {
        idea.kind = kind;
        idea.entity = entity;
        if idea.entity.is_some() {
            idea.sync_heading = false;
        }
    }
    if let Some(archived) = v.get("archived").and_then(Value::as_bool) {
        idea.archived = archived;
    }
    if let Some(collapsed) = v.get("collapsed").and_then(Value::as_bool) {
        idea.collapsed = collapsed;
    }
    if let Some(asset) = p::str(v, "asset")
        && !idea.assets.iter().any(|id| id == asset)
    {
        idea.assets.push(asset.into());
    }
    Ok(json!(idea))
}

fn connect(s: &mut Session, v: &Value) -> CmdResult {
    let from: u32 = field(v, "from")?;
    let to: u32 = field(v, "to")?;
    if from == to || s.script.board.get(from).is_none() || s.script.board.get(to).is_none() {
        return Err(CmdError::Params("Select two different idea cards".into()));
    }
    let edge = (from, to);
    if v.get("remove").and_then(Value::as_bool) == Some(true) {
        s.script.story.links.remove(&edge);
        if let Some(edges) = s.script.story.connections.get_mut(&from) {
            edges.remove(&to);
        }
    } else if s.script.story.links.contains(&edge) || s.script.story.links.len() < 4000 {
        s.script.story.links.insert(edge);
        if v.get("label").is_some() || v.get("kind").is_some() {
            let info: &mut Connection = s.script.story.connections.entry(from).or_default().entry(to).or_default();
            if let Some(label) = p::str(v, "label") {
                info.label = scriptcraft_doc::sanitize(label).chars().take(120).collect();
            }
            if let Some(kind) = p::str(v, "kind") {
                info.kind = scriptcraft_doc::sanitize(kind).chars().take(40).collect();
            }
        }
    } else {
        return Err(CmdError::Failed("Too many connections".into()));
    }
    Ok(json!({"from": from, "to": to}))
}

fn prompt(s: &mut Session, v: &Value) -> CmdResult {
    let index = p::usize(v, "index").unwrap_or_else(|| story::new_id().ok().and_then(|id| usize::from_str_radix(id.get(..4)?, 16).ok()).unwrap_or(0));
    let card = v.get("id").and_then(Value::as_u64).and_then(|n| u32::try_from(n).ok()).and_then(|id| s.script.board.get(id));
    let mut choices: Vec<String> = PROMPTS.iter().map(|p| (*p).into()).collect();
    if let Some(character) = s.script.story.characters.values().nth(index % s.script.story.characters.len().max(1)) {
        choices.push(format!("What would make {} change their mind?", character.name));
    }
    if let Some(location) = s.script.story.locations.values().nth(index % s.script.story.locations.len().max(1)) {
        choices.push(format!("What could happen at {} that could happen nowhere else?", location.name));
    }
    if let Some(card) = card {
        choices.push(format!("What changes if “{}” fails?", card.label()));
    }
    if let Some(conflict) = s.script.board.beats.iter().find(|b| s.script.story.ideas.get(&b.id).is_some_and(|i| i.kind == "Conflict" && !i.archived))
    {
        choices.push(format!("Who benefits from the conflict in “{}”?", conflict.label()));
    }
    Ok(json!({"question": choices.get(index % choices.len()), "card": card.map(|b| b.label())}))
}

fn ghost(s: &mut Session, v: &Value) -> CmdResult {
    let id = field::<u32>(v, "id")?;
    if s.script.board.get(id).is_none() {
        return Err(CmdError::Params("No idea card with that ID".into()));
    }
    let question = if v.get("question").is_some_and(|q| !q.is_null()) { Some(nonempty(v, "question", 300)?) } else { None };
    s.script.story.ideas.entry(id).or_default().ghost = question;
    Ok(json!({"id": id}))
}

fn scenes(s: &mut Session, _: &Value) -> CmdResult {
    let layout = s.layout();
    let locations: BTreeMap<_, _> = s.script.story.locations.iter().map(|(id, l)| (l.name.to_uppercase(), id)).collect();
    Ok(json!(
        s.script
            .scenes()
            .iter()
            .filter_map(|sc| {
                let head = s.script.paras.get(sc.para)?;
                Some(json!({"id": head.scene_id, "heading": sc.heading, "number": sc.number,
            "index": sc.index, "paragraph": sc.para, "page": layout.page_number_of(sc.para),
            "location": locations.get(&heading_parts(&head.text).1.to_uppercase()), "plan": s.script.story.scenes.get(&head.scene_id)}))
            })
            .collect::<Vec<_>>()
    ))
}

fn scene(s: &mut Session, v: &Value) -> CmdResult {
    let id = p::req_str(v, "scene")?;
    let span = scene_span(&s.script, id)?;
    Ok(json!({"id": id, "paragraphs": s.script.paras.get(span), "plan": s.script.story.scenes.get(id)}))
}

fn scene_plan(s: &mut Session, v: &Value) -> CmdResult {
    let id = p::req_str(v, "scene")?;
    scene_span(&s.script, id)?;
    let mut plan: ScenePlan = field(v, "plan")?;
    if plan.facts.len() > 256
        || plan.facts.iter().any(|f| !valid_fact(s, f))
        || plan.references.iter().any(|id| !s.script.story.assets.contains_key(id))
        || plan.storylines.len() > 64
        || plan.tracks().any(|track| track.trim().is_empty() || track.len() > 240)
        || plan.silent.iter().chain(plan.character_changes.keys()).any(|id| !s.script.story.characters.contains_key(id))
    {
        return Err(CmdError::Params("Invalid scene facts or reference assets".into()));
    }
    plan.emotions = plan.emotions.map(|e| e.min(100));
    s.script.story.scenes.insert(id.into(), plan);
    Ok(json!({"scene": id}))
}

fn emotion(s: &mut Session, v: &Value) -> CmdResult {
    let index: usize = field(v, "emotion")?;
    if index >= story::EMOTIONS.len() {
        return Err(CmdError::Params("Choose one of the five emotions".into()));
    }
    let levels: BTreeMap<String, u8> = field(v, "levels")?;
    let scene_ids: BTreeSet<_> = s.script.paras.iter().filter(|p| p.element == Element::SceneHeading).map(|p| p.scene_id.as_str()).collect();
    if levels.iter().any(|(id, level)| !scene_ids.contains(id.as_str()) || *level > 100) {
        return Err(CmdError::Params("Curve points must name existing scenes and have levels between 0 and 100".into()));
    }
    let count = levels.len();
    for (id, level) in levels {
        if let Some(point) = s.script.story.scenes.entry(id).or_default().emotions.get_mut(index) {
            *point = level;
        }
    }
    Ok(json!({ "scenes": count }))
}

fn fact(s: &mut Session, v: &Value) -> CmdResult {
    let id = p::req_str(v, "scene")?;
    scene_span(&s.script, id)?;
    let entry: Fact = field(v, "fact")?;
    if !valid_fact(s, &entry) {
        return Err(CmdError::Params("Choose a character and enter a fact of up to 240 bytes".into()));
    }
    let plan = s.script.story.scenes.entry(id.into()).or_default();
    if plan.facts.len() >= 256 {
        return Err(CmdError::Failed("This scene has reached its fact limit".into()));
    }
    plan.facts.push(entry);
    Ok(json!({"facts": plan.facts.len()}))
}

fn valid_fact(s: &Session, fact: &Fact) -> bool {
    s.script.story.characters.contains_key(&fact.character)
        && !fact.subject.trim().is_empty()
        && fact.subject.len() <= 240
        && if matches!(fact.event, FactEvent::Gives | FactEvent::Reveals) {
            fact.other.as_ref().is_some_and(|id| *id != fact.character && s.script.story.characters.contains_key(id))
        } else {
            fact.other.is_none()
        }
}

fn chronology(s: &mut Session, v: &Value) -> CmdResult {
    let id = p::req_str(v, "scene")?;
    scene_span(&s.script, id)?;
    let mut ids: Vec<_> = ordered(&s.script).into_iter().map(|(key, _)| key).filter(|key| key != id).collect();
    let at = match p::str(v, "before") {
        Some(before) => ids.iter().position(|key| key == before).ok_or_else(|| CmdError::Params("Choose a different destination scene".into()))?,
        None => ids.len(),
    };
    ids.insert(at, id.into());
    for (i, key) in ids.into_iter().enumerate() {
        s.script.story.scenes.entry(key).or_default().chronology = i as i64 + 1;
    }
    Ok(json!({"scene": id}))
}

fn milestone(s: &mut Session, v: &Value) -> CmdResult {
    let structure = nonempty(v, "structure", 32)?;
    if !matches!(structure.as_str(), "three_acts" | "hero_journey") {
        return Err(CmdError::Params("Choose three_acts or hero_journey".into()));
    }
    let name = nonempty(v, "name", 80)?;
    if let Some(scene) = p::str(v, "scene") {
        scene_span(&s.script, scene)?;
        let marks = s.script.story.milestones.entry(structure).or_default();
        if marks.len() >= 24 && !marks.contains_key(&name) {
            return Err(CmdError::Failed("Too many structure milestones".into()));
        }
        marks.insert(name, scene.into());
    } else if let Some(marks) = s.script.story.milestones.get_mut(&structure) {
        marks.remove(&name);
    }
    Ok(json!({}))
}

fn foreshadow(s: &mut Session, v: &Value) -> CmdResult {
    let setup = p::req_str(v, "setup")?;
    let payoff = p::req_str(v, "payoff")?;
    scene_span(&s.script, setup)?;
    scene_span(&s.script, payoff)?;
    let key = (setup.to_owned(), payoff.to_owned());
    if v["remove"] == true {
        s.script.story.foreshadowing.remove(&key);
    } else if s.script.story.foreshadowing.len() < 4000 || s.script.story.foreshadowing.contains(&key) {
        s.script.story.foreshadowing.insert(key);
    } else {
        return Err(CmdError::Failed("Too many setup and payoff links".into()));
    }
    Ok(json!({"setup": setup, "payoff": payoff}))
}

fn storyline(s: &mut Session, v: &Value) -> CmdResult {
    let name = nonempty(v, "name", 60)?;
    let rgb: [u8; 3] = field(v, "rgb")?;
    s.script.story.storylines.insert(name, rgb);
    Ok(json!({}))
}

fn character(s: &mut Session, v: &Value) -> CmdResult {
    let scene = p::str(v, "scene");
    if let Some(scene) = scene {
        scene_span(&s.script, scene)?;
    }
    let mut value: Character = field(v, "character")?;
    if !value.credit.valid() {
        return Err(CmdError::Params("Cast details contain a control character or exceed the field limit".into()));
    }
    value.name = scriptcraft_doc::sanitize(&value.name).trim().to_string();
    let name = character_key(&value.name);
    if name.is_empty()
        || value.name.len() > 120
        || value.references.iter().any(|id| !s.script.story.assets.contains_key(id))
        || s.script.story.characters.iter().any(|(id, c)| Some(id.as_str()) != p::str(v, "id") && character_key(&c.name) == name)
    {
        return Err(CmdError::Params("Enter a unique character name of up to 120 bytes".into()));
    }
    let id = if let Some(id) = p::str(v, "id") {
        let old = s.script.story.characters.get(id).ok_or_else(|| CmdError::Params("No such character".into()))?;
        if v["character"].get("credit").is_none() {
            value.credit.clone_from(&old.credit);
        }
        let old_name = character_key(&old.name);
        if old_name != name {
            rename_cues(&mut s.script, &old_name, &name)?;
            if let Some(book) = s.script.story.series.as_mut() {
                for doc in Arc::make_mut(book).seasons.iter_mut().flat_map(|s| &mut s.episodes).filter_map(|e| e.document.as_mut()) {
                    rename_cues(Arc::make_mut(doc), &old_name, &name)?;
                }
            }
            if v["reviewProse"] == true {
                propose_prose_rename(s, &old_name, &value.name)?;
            }
        }
        id.into()
    } else {
        story::new_id().map_err(CmdError::Failed)?
    };
    s.script.story.characters.insert(id.clone(), value);
    if scene.is_none() && p::str(v, "id").is_none() && v["automatic"] != true {
        s.script.settings.cast.members.insert(id.clone(), true);
    }
    if let Some(scene) = scene {
        s.script.story.scenes.entry(scene.into()).or_default().silent.insert(id.clone());
    }
    Ok(json!({"id": id}))
}

fn rename_cues(script: &mut Script, old_name: &str, name: &str) -> Result<(), CmdError> {
    let cues: Vec<_> = script
        .paras
        .iter()
        .enumerate()
        .filter(|(_, p)| p.element == Element::Character && character_key(&p.text) == old_name)
        .map(|(i, p)| (i, cue_bounds(&p.text)))
        .collect();
    for (paragraph, (from, to)) in cues {
        replace_text(script, paragraph, from, to, name)?;
    }
    if let Some(voice) = script.settings.voices.cast.remove(old_name) {
        script.settings.voices.cast.entry(name.into()).or_insert(voice);
    }
    Ok(())
}

fn cue_bounds(text: &str) -> (usize, usize) {
    let head = text.split('(').next().unwrap_or("").trim_end();
    (head.len() - head.trim_start().len(), head.trim_end_matches('^').trim_end().len())
}

pub(super) fn replace_text(script: &mut Script, paragraph: usize, from: usize, to: usize, text: &str) -> Result<(), CmdError> {
    let para = script.para(paragraph).ok_or_else(|| CmdError::Params("Paragraph is missing".into()))?;
    if para.text.get(from..to).is_none() || para.text.len() - (to - from) + text.len() > scriptcraft_doc::MAX_PARA_BYTES {
        return Err(CmdError::Params("Invalid replacement range or text length".into()));
    }
    let style = para.style_before(from);
    let start = Pos::new(paragraph, from);
    script.delete_range(start, Pos::new(paragraph, to));
    script.insert_styled(start, text, style)?;
    Ok(())
}

fn propose_prose_rename(s: &mut Session, old: &str, name: &str) -> Result<(), CmdError> {
    let slots = 100usize.saturating_sub(s.script.story.suggestions.len());
    let mut pending = Vec::new();
    for scene in s.script.scenes() {
        if pending.len() == slots {
            break;
        }
        let Some(base) = s.script.paras.get(scene.para..scene.end) else { continue };
        let Some(head) = base.first() else { continue };
        let mut changes = Vec::new();
        for (paragraph, p) in base.iter().enumerate().filter(|(_, p)| matches!(p.element, Element::Action | Element::Dialogue)) {
            let word = |c: char| c.is_alphanumeric() || c == '_';
            for (from, _) in
                p.text.char_indices().filter(|(i, c)| word(*c) && !p.text.get(..*i).and_then(|left| left.chars().next_back()).is_some_and(word))
            {
                let Some(rest) = p.text.get(from..) else { continue };
                for (end, c) in rest.char_indices().take(old.chars().count().saturating_add(1)) {
                    let to = from + end + c.len_utf8();
                    if !p.text.get(to..).and_then(|right| right.chars().next()).is_some_and(word)
                        && p.text.get(from..to).is_some_and(|t| t.to_uppercase() == old)
                        && changes.len() < 256
                    {
                        changes.push(TextChange { paragraph, from, to, text: name.into() });
                    }
                }
            }
        }
        if !changes.is_empty() {
            pending.push(Suggestion {
                id: story::new_id().map_err(CmdError::Failed)?,
                scene: head.scene_id.clone(),
                rationale: format!("Review mentions of {old} after renaming to {name}."),
                action: format!("Replace {} possible mentions", changes.len()),
                base: Arc::new(base.to_vec()),
                edit: Some(SuggestedEdit::Text { changes }),
            });
        }
    }
    s.script.story.suggestions.extend(pending);
    Ok(())
}

fn relate(s: &mut Session, v: &Value) -> CmdResult {
    let mut r: Relationship = field(v, "relationship")?;
    scene_span(&s.script, &r.scene)?;
    if r.a == r.b || [&r.a, &r.b].iter().any(|id| !s.script.story.characters.contains_key(*id)) {
        return Err(CmdError::Params("Choose two different characters".into()));
    }
    if r.a > r.b {
        std::mem::swap(&mut r.a, &mut r.b);
    }
    s.script.story.relationships.retain(|old| old.a != r.a || old.b != r.b || old.scene != r.scene);
    s.script.story.relationships.push(r);
    Ok(json!({}))
}

fn ordered(s: &Script) -> Vec<(String, Scene)> {
    let mut scenes: Vec<_> = s.scenes().into_iter().filter_map(|sc| Some((s.paras.get(sc.para)?.scene_id.clone(), sc))).collect();
    scenes.sort_by_key(|(id, sc)| s.story.scenes.get(id).map(|p| p.chronology).filter(|n| *n != 0).unwrap_or(sc.index as i64 + 1));
    scenes
}

fn state(s: &mut Session, v: &Value) -> CmdResult {
    let id = p::req_str(v, "character")?;
    let until = p::req_str(v, "scene")?;
    scene_span(&s.script, until)?;
    let mut profile = s.script.story.characters.get(id).cloned().ok_or_else(|| CmdError::Params("No such character".into()))?;
    let mut possessions = BTreeSet::new();
    let mut knowledge = BTreeSet::new();
    let earlier = s.script.story.series.iter().flat_map(|b| b.episodes().take_while(|e| e.code != b.active)).filter_map(|e| e.document.as_deref());
    for doc in earlier.chain(std::iter::once(&s.script)) {
        for (scene, _) in ordered(doc) {
            if let Some(plan) = doc.story.scenes.get(&scene) {
                if let Some(change) = plan.character_changes.get(id) {
                    for (value, update) in [
                        (&mut profile.motivation, &change.motivation),
                        (&mut profile.secret, &change.secret),
                        (&mut profile.belief, &change.belief),
                        (&mut profile.arc, &change.arc),
                    ] {
                        if let Some(update) = update {
                            value.clone_from(update);
                        }
                    }
                }
                for fact in &plan.facts {
                    let subject = fact.subject.trim().to_lowercase();
                    match fact.event {
                        FactEvent::Gains if fact.character == id => {
                            possessions.insert(subject);
                        }
                        FactEvent::Loses | FactEvent::Gives if fact.character == id => {
                            possessions.remove(&subject);
                        }
                        FactEvent::Gives if fact.other.as_deref() == Some(id) => {
                            possessions.insert(subject);
                        }
                        FactEvent::Learns if fact.character == id => {
                            knowledge.insert(subject);
                        }
                        FactEvent::Reveals if fact.other.as_deref() == Some(id) => {
                            knowledge.insert(subject);
                        }
                        _ => {}
                    }
                }
            }
            if std::ptr::eq(doc, &s.script) && scene == until {
                break;
            }
        }
    }
    Ok(json!({"possessions": possessions, "knowledge": knowledge, "profile": profile}))
}

fn diagnostics(s: &mut Session, _: &Value) -> CmdResult {
    let layout = s.layout();
    let scenes: Vec<_> = s.script.scenes().into_iter().filter_map(|sc| Some((s.script.paras.get(sc.para)?.scene_id.as_str(), sc))).collect();
    let mut rows = Vec::new();
    let mut add = |kind: &str, reason: &str, id: &str, subject: &str, evidence: String, passages: &[(&str, usize)]| {
        let key = format!("{kind}:{reason}:{id}:{subject}");
        if !s.script.story.dismissed.contains(&key) {
            let references: Vec<_> = passages.iter().map(|(scene, paragraph)| json!({"scene": scene, "paragraph": paragraph})).collect();
            rows.push(json!({"id": key, "kind": kind, "scene": id, "evidence": evidence, "passages": references}));
        }
    };
    let mut possession = BTreeMap::new();
    let mut knowledge = BTreeMap::new();
    let name = |id: &str| s.script.story.characters.get(id).map(|p| p.name.as_str()).unwrap_or("Character");
    for (id, sc) in ordered(&s.script) {
        let Some(plan) = s.script.story.scenes.get(&id) else { continue };
        for fact in &plan.facts {
            let subject = fact.subject.trim().to_lowercase();
            let key = (fact.character.as_str(), subject.clone());
            let here = (id.as_str(), sc.para);
            match fact.event {
                FactEvent::Gains => {
                    possession.insert(key, (true, id.clone(), sc.para));
                }
                FactEvent::Loses | FactEvent::Gives => {
                    if fact.event == FactEvent::Gives {
                        if let Some((false, source, para)) = possession.get(&key) {
                            add(
                                "Continuity",
                                "transfer",
                                &id,
                                &subject,
                                format!("{} gives away {} after losing it.", name(&fact.character), fact.subject),
                                &[(source, *para), here],
                            );
                        }
                        if let Some(other) = &fact.other {
                            possession.insert((other.as_str(), subject.clone()), (true, id.clone(), sc.para));
                        }
                    }
                    possession.insert(key, (false, id.clone(), sc.para));
                }
                FactEvent::Uses => {
                    if let Some((false, source, para)) = possession.get(&key) {
                        add(
                            "Continuity",
                            "use",
                            &id,
                            &subject,
                            format!("{} uses {} after losing it.", name(&fact.character), fact.subject),
                            &[(source, *para), here],
                        );
                    }
                }
                FactEvent::Learns => {
                    knowledge.insert(key, (id.clone(), sc.para));
                }
                FactEvent::Reveals | FactEvent::Knows => {
                    if !knowledge.contains_key(&key) {
                        add(
                            "Knowledge",
                            fact.character.as_str(),
                            &id,
                            &subject,
                            format!("{} needs to learn {} first.", name(&fact.character), fact.subject),
                            &[here],
                        );
                    }
                    if let Some(other) = &fact.other {
                        knowledge.insert((other.as_str(), subject), (id.clone(), sc.para));
                    }
                }
            }
        }
    }

    let mut setups: BTreeMap<&str, Vec<(&str, &Scene)>> = BTreeMap::new();
    let mut payoffs: BTreeMap<&str, Vec<(&str, &Scene)>> = BTreeMap::new();
    let positions: BTreeMap<_, _> = scenes.iter().map(|(id, sc)| (*id, sc)).collect();
    let mut seen = BTreeMap::new();
    let mut tracks: BTreeMap<&str, (&str, &Scene, usize)> = BTreeMap::new();
    let target = s.script.story.pacing_target_pages.unwrap_or(4).clamp(1, 100);
    let absence = s.script.story.absence_pages.unwrap_or(28).clamp(1, 300);
    let gap = s.script.story.storyline_gap_pages.unwrap_or(10).clamp(1, 300);
    let mut long = None;
    for (id, sc) in &scenes {
        let here = (*id, sc.para);
        let page = layout.page_number_of(sc.para);
        let end = layout.page_number_of(sc.end.saturating_sub(1));
        let length = end.saturating_sub(page) + 1;
        if length > target {
            if let Some(previous) = long {
                add(
                    "Pacing",
                    "long",
                    id,
                    "",
                    format!("Consecutive scenes exceed {target} pages. This scene spans pages {page}–{end}."),
                    &[previous, here],
                );
            }
            long = Some(here);
        } else {
            long = None;
        }
        let mut present = BTreeMap::new();
        if let Some(plan) = s.script.story.scenes.get(*id) {
            if !plan.setup.trim().is_empty() {
                setups.entry(plan.setup.trim()).or_default().push((id, sc));
            }
            if !plan.payoff.trim().is_empty() {
                payoffs.entry(plan.payoff.trim()).or_default().push((id, sc));
            }
            for track in plan.tracks() {
                if let Some((previous, source, previous_end)) = tracks.insert(track, (id, sc, end)) {
                    let distance = page.saturating_sub(previous_end + 1);
                    if distance >= gap {
                        add("Storyline", "gap", id, track, format!("{track} disappears for {distance} pages."), &[(previous, source.para), here]);
                    }
                }
            }
            for id in &plan.silent {
                present.insert(character_key(name(id)), sc.para);
            }
        }
        for (offset, p) in s.script.paras.get(sc.para..sc.end).unwrap_or_default().iter().enumerate() {
            if p.element == Element::Character {
                let name = character_key(&p.text);
                if !name.is_empty() {
                    present.entry(name).or_insert(sc.para + offset);
                }
            }
        }
        for (name, para) in present {
            if let Some((previous, previous_page, previous_para)) = seen.insert(name.clone(), (*id, page, para))
                && page.saturating_sub(previous_page) >= absence
            {
                add(
                    "Character absence",
                    "gap",
                    id,
                    &name,
                    format!("{name} returns after {} pages.", page - previous_page),
                    &[(previous, previous_para), (id, para)],
                );
            }
        }
    }
    for (setup, payoff) in &s.script.story.foreshadowing {
        if let Some((a, b)) = positions.get(setup.as_str()).zip(positions.get(payoff.as_str()))
            && b.index < a.index
        {
            add(
                "Foreshadowing",
                "early",
                payoff,
                setup,
                format!("Payoff precedes its setup in scene {}.", a.index + 1),
                &[(setup, a.para), (payoff, b.para)],
            );
        }
    }
    for (&label, sources) in &setups {
        for &(id, scene) in sources {
            if !s.script.story.foreshadowing.iter().any(|(a, _)| a == id)
                && !payoffs.get(label).is_some_and(|targets| targets.iter().any(|(_, target)| target.index >= scene.index))
            {
                add("Foreshadowing", "missing", id, label, format!("No payoff follows the setup for {label}."), &[(id, scene.para)]);
            }
        }
    }
    for (label, targets) in payoffs {
        for (id, scene) in targets {
            if !s.script.story.foreshadowing.iter().any(|(_, b)| b == id)
                && !setups.get(label).is_some_and(|sources| sources.iter().any(|(_, source)| source.index <= scene.index))
            {
                let mut passages = vec![(id, scene.para)];
                if let Some((setup, source)) = setups.get(label).and_then(|sources| sources.iter().min_by_key(|(_, source)| source.index)) {
                    passages.push((setup, source.para));
                }
                add("Foreshadowing", "unresolved", id, label, format!("Payoff has no preceding setup for {label}."), &passages);
            }
        }
    }
    for (track, (id, scene, end)) in tracks {
        if layout.script_pages().saturating_sub(end) >= gap {
            add("Storyline", "ending", id, track, format!("{track} ends at least {gap} pages before the screenplay ends."), &[(id, scene.para)]);
        }
    }
    Ok(json!(rows))
}

fn pacing(s: &mut Session, v: &Value) -> CmdResult {
    let pages: usize = field(v, "pages")?;
    if !(1..=100).contains(&pages) {
        return Err(CmdError::Params("Use a target from 1 through 100 pages".into()));
    }
    s.script.story.pacing_target_pages = Some(pages);
    Ok(json!({"pages": pages}))
}

fn thresholds(s: &mut Session, v: &Value) -> CmdResult {
    for (key, target) in [("absence", &mut s.script.story.absence_pages), ("storylineGap", &mut s.script.story.storyline_gap_pages)] {
        if v.get(key).is_some() {
            let pages: usize = field(v, key)?;
            if !(1..=300).contains(&pages) {
                return Err(CmdError::Params("Choose a threshold between 1 and 300 pages".into()));
            }
            *target = Some(pages);
        }
    }
    Ok(json!({}))
}

fn explain(s: &mut Session, v: &Value) -> CmdResult {
    let id = p::req_str(v, "id")?;
    let rows = diagnostics(s, &Value::Null)?;
    rows.as_array()
        .into_iter()
        .flatten()
        .find(|row| row["id"] == id)
        .cloned()
        .ok_or_else(|| CmdError::Params("No active diagnostic with that ID".into()))
}

fn propose_explanation(s: &mut Session, v: &Value) -> CmdResult {
    let row = explain(s, v)?;
    let scene = p::req_str(&row, "scene")?;
    let span = scene_span(&s.script, scene)?;
    queue_suggestion(s, v, scene, span, row["evidence"].as_str().unwrap_or_default().into(), Some(SuggestedEdit::Note))
}

fn dismiss(s: &mut Session, v: &Value) -> CmdResult {
    s.script.story.dismissed.insert(nonempty(v, "id", 1024)?);
    Ok(json!({}))
}

fn branch(s: &mut Session, v: &Value) -> CmdResult {
    let name = nonempty(v, "name", 80)?;
    if s.script.story.branches.contains_key(&name) || s.script.story.branches.len() >= 32 {
        return Err(CmdError::Params("Choose an unused branch name. A project can hold up to 32 branches.".into()));
    }
    let scene = p::str(v, "scene").map(str::to_owned);
    let source = match &scene {
        Some(id) => s.script.paras.get(scene_span(&s.script, id)?).unwrap_or_default(),
        None => &s.script.paras,
    };
    let base = Arc::new(source.to_vec());
    let snapshot = history::snapshot(&s.script, scene.as_deref())?;
    let revision = history::revision(snapshot, None)?;
    let parent = s.script.story.active_branch.clone();
    s.script.story.branches.insert(name.clone(), Branch { scene, base: base.clone(), draft: base, revisions: vec![revision], parent });
    Ok(json!({"name": name}))
}

fn branch_named<'a>(s: &'a Script, v: &Value) -> Result<(&'a Branch, String), CmdError> {
    let name = p::req_str(v, "name")?;
    Ok((s.story.branches.get(name).ok_or_else(|| CmdError::Params("No such branch".into()))?, name.into()))
}

fn capture(s: &mut Session, v: &Value) -> CmdResult {
    let (old, name) = branch_named(&s.script, v)?;
    let mut next = old.clone();
    let span = next.scene.as_ref().map(|id| scene_span(&s.script, id)).transpose()?.unwrap_or(0..s.script.paras.len());
    next.draft = Arc::new(s.script.paras.get(span).unwrap_or_default().to_vec());
    history::capture_revision(&s.script, &mut next)?;
    s.script.story.branches.insert(name, next);
    Ok(json!({}))
}

fn compare(s: &mut Session, v: &Value) -> CmdResult {
    let (b, _) = branch_named(&s.script, v)?;
    let span = b
        .scene
        .as_ref()
        .and_then(|id| span_in(&s.script.paras, id))
        .unwrap_or_else(|| if b.scene.is_some() { 0..0 } else { 0..s.script.paras.len() });
    let current = Script::from_paras(s.script.paras.get(span).unwrap_or_default().to_vec())?;
    let draft = if let Some(id) = p::str(v, "revision") { history::find(b, id)?.document.paras.as_slice() } else { b.draft.as_slice() };
    let alternate = Script::from_paras(draft.to_vec())?;
    let mut report = json!(crate::compare::compare(&current, &alternate));
    report["current"] = json!(current.paras.iter().map(|p| &p.text).collect::<Vec<_>>());
    report["alternate"] = json!(alternate.paras.iter().map(|p| &p.text).collect::<Vec<_>>());
    Ok(report)
}

fn apply_branch(s: &mut Session, v: &Value) -> CmdResult {
    let (b, _) = branch_named(&s.script, v)?;
    let base = b.base.clone();
    let restore = v.get("restore").and_then(Value::as_bool) == Some(true);
    let requested = p::str(v, "revision").map(|id| history::find(b, id)).transpose()?;
    let snapshot = requested.or_else(|| if restore { b.revisions.first() } else { b.revisions.last() }).cloned();
    let draft = if let Some(requested) = requested {
        Arc::new(requested.document.paras.clone())
    } else if restore {
        base.clone()
    } else {
        b.draft.clone()
    };
    let wanted = b.scene.as_deref().or(p::str(v, "scene")).map(str::to_owned);
    let (range, before, update) = if let Some(id) = &wanted {
        let current = span_in(&s.script.paras, id).unwrap_or(s.script.paras.len()..s.script.paras.len());
        let before = span_in(&base, id).and_then(|span| base.get(span)).unwrap_or_default();
        let update = span_in(&draft, id).and_then(|span| draft.get(span)).unwrap_or_default();
        (current, before, update)
    } else {
        (0..s.script.paras.len(), base.as_slice(), draft.as_slice())
    };
    let current = s.script.paras.get(range.clone()).unwrap_or_default();
    let merged;
    let take_meta = restore || v["resolve"] == true || current == before;
    let update = if current != before && current != update && !restore && v["resolve"] != true {
        merged = history::merge_paragraphs(before, current, update)?;
        merged.as_slice()
    } else {
        update
    };
    if s.script.paras.len() - range.len() + update.len() > scriptcraft_doc::MAX_PARAS {
        return Err(CmdError::Failed("Merged screenplay would be too large".into()));
    }
    if take_meta && let Some(revision) = snapshot {
        history::restore_metadata(&mut s.script, &revision, wanted.as_deref());
    }
    s.script.paras.splice(range, update.iter().cloned());
    Ok(json!({}))
}

fn propose(s: &mut Session, v: &Value) -> CmdResult {
    let scene = p::req_str(v, "scene")?;
    let span = scene_span(&s.script, scene)?;
    let (action, edit) = if v.get("paragraphs").is_some() {
        let from = p::usize(v, "from").unwrap_or(1);
        let to = p::usize(v, "to").unwrap_or(span.len());
        let raw = v["paragraphs"].as_array().filter(|a| a.len() <= 1000).ok_or_else(|| CmdError::Params("Provide up to 1000 paragraphs".into()))?;
        if from == 0 || from > to || to > span.len() || v.get("action").is_some() {
            return Err(CmdError::Params("Use scene-relative paragraph ranges after the heading".into()));
        }
        let paragraphs = raw
            .iter()
            .map(|row| {
                let element = p::str(row, "element")
                    .and_then(Element::parse)
                    .filter(|e| *e != Element::SceneHeading)
                    .ok_or_else(|| CmdError::Params("Choose an element other than Scene Heading".into()))?;
                let text = p::req_str(row, "text")?;
                if text.len() > scriptcraft_doc::MAX_PARA_BYTES {
                    return Err(CmdError::Params("Paragraph exceeds its size limit".into()));
                }
                Ok(Para::new(element, scriptcraft_doc::sanitize(text)))
            })
            .collect::<Result<Vec<_>, CmdError>>()?;
        (format!("Replace scene paragraphs {from}–{to}"), Some(SuggestedEdit::Passage { from, to, paragraphs }))
    } else {
        (nonempty(v, "action", 4000)?, None)
    };
    queue_suggestion(s, v, scene, span, action, edit)
}

fn propose_dialogue(s: &mut Session, v: &Value) -> CmdResult {
    let scene = p::req_str(v, "scene")?;
    let span = scene_span(&s.script, scene)?;
    let paragraph = p::req_usize(v, "paragraph")?;
    let para = s
        .script
        .paras
        .get(span.clone())
        .and_then(|list| list.get(paragraph))
        .filter(|p| p.element == Element::Dialogue)
        .ok_or_else(|| CmdError::Params("Choose a scene-relative dialogue paragraph".into()))?;
    let text = nonempty(v, "text", 4000)?;
    let changes = vec![TextChange { paragraph, from: 0, to: para.text.len(), text }];
    queue_suggestion(s, v, scene, span, "Replace dialogue".into(), Some(SuggestedEdit::Text { changes }))
}

fn queue_suggestion(s: &mut Session, v: &Value, scene: &str, span: Range<usize>, action: String, edit: Option<SuggestedEdit>) -> CmdResult {
    let rationale = nonempty(v, "rationale", 1000)?;
    if s.script.story.suggestions.len() >= 100 {
        return Err(CmdError::Failed("Review existing suggestions before adding more".into()));
    }
    let id = story::new_id().map_err(CmdError::Failed)?;
    let base = Arc::new(s.script.paras.get(span).unwrap_or_default().to_vec());
    s.script.story.suggestions.push(Suggestion { id: id.clone(), scene: scene.into(), rationale, action, base, edit });
    Ok(json!({"id": id}))
}

fn review(s: &mut Session, v: &Value) -> CmdResult {
    let id = p::req_str(v, "id")?;
    let index = s.script.story.suggestions.iter().position(|x| x.id == id).ok_or_else(|| CmdError::Params("No such suggestion".into()))?;
    let suggestion = s.script.story.suggestions.get(index).cloned().ok_or_else(|| CmdError::Params("No such suggestion".into()))?;
    if field::<bool>(v, "accept")? {
        let span = scene_span(&s.script, &suggestion.scene)?;
        if s.script.paras.get(span.clone()) != Some(suggestion.base.as_slice()) {
            return Err(CmdError::Failed("The scene changed since this suggestion. Reject it and ask for a fresh review.".into()));
        }
        match suggestion.edit {
            Some(SuggestedEdit::Passage { from, to, paragraphs }) => {
                if from == 0
                    || from > to
                    || to > span.len()
                    || paragraphs.iter().any(|p| p.element == Element::SceneHeading)
                    || s.script.paras.len() - (to - from) + paragraphs.len() > scriptcraft_doc::MAX_PARAS
                {
                    return Err(CmdError::Params("Invalid passage replacement".into()));
                }
                s.script.paras.splice(span.start + from..span.start + to, paragraphs);
                super::set_caret(s, Pos::new(span.start + from, 0));
            }
            Some(SuggestedEdit::Text { changes }) => {
                for change in changes.iter().rev() {
                    if change.paragraph == 0 || change.paragraph >= span.len() {
                        return Err(CmdError::Params("Invalid proposal paragraph".into()));
                    }
                    replace_text(&mut s.script, span.start + change.paragraph, change.from, change.to, &change.text)?;
                }
            }
            Some(SuggestedEdit::Note) => {}
            Some(SuggestedEdit::Frame { shot, asset, previous }) => {
                let target = s
                    .script
                    .story
                    .shots
                    .iter_mut()
                    .find(|x| x.id == shot && x.scene == suggestion.scene && x.image == previous)
                    .ok_or_else(|| CmdError::Failed("The shot changed since this suggestion.".into()))?;
                if !s.script.story.assets.contains_key(&asset) {
                    return Err(CmdError::Failed("The proposed image is missing.".into()));
                }
                target.image = Some(asset);
            }
            None => {
                if s.script.paras.len() >= scriptcraft_doc::MAX_PARAS {
                    return Err(CmdError::Failed("The screenplay has reached its paragraph limit".into()));
                }
                s.script.paras.insert(span.end, Para::new(Element::Action, &suggestion.action));
                super::set_caret(s, Pos::new(span.end, 0));
            }
        }
    }
    s.script.story.suggestions.remove(index);
    Ok(json!({"id": id}))
}

fn asset(s: &mut Session, v: &Value) -> CmdResult {
    let name = nonempty(v, "name", 180)?;
    let kind = project::media_type(&name).ok_or_else(|| CmdError::Params("Choose a PNG, JPEG or supported audio file".into()))?;
    let role = p::str(v, "role").unwrap_or_default();
    let valid_role = match role {
        "" => true,
        "frame" | "image" => kind.starts_with("image/"),
        "music" | "ambience" => kind.starts_with("audio/"),
        _ => false,
    };
    if !valid_role {
        return Err(CmdError::Params("File type does not match the selected storyboard track".into()));
    }
    let data = p::req_str(v, "data")?;
    if data.len() > story::MAX_ASSET_BYTES.div_ceil(3) * 4 {
        return Err(CmdError::Params("Media is too large".into()));
    }
    let bytes = crate::b64::decode(data).map_err(CmdError::Params)?;
    if bytes.is_empty() || bytes.len() > story::MAX_ASSET_BYTES {
        return Err(CmdError::Params("Media is empty or too large".into()));
    }
    if role == "frame" && v["review"] == true {
        project::thumbnail(&bytes, 100).map_err(|e| CmdError::Params(format!("Invalid storyboard image: {e}")))?;
    }
    let id = project::digest(&bytes);
    media::insert_asset(&mut s.script.story, id.clone(), Asset { name, bytes: Arc::new(bytes) })?;
    for target in ["character", "location"] {
        if let Some(key) = p::str(v, target) {
            let mut input = json!({"asset": id});
            input[target] = json!(key);
            media::reference(s, &input)?;
        }
    }
    if let Some(scene) = p::str(v, "scene") {
        scene_span(&s.script, scene)?;
        let r = &mut s.script.story.scenes.entry(scene.into()).or_default().references;
        if !r.contains(&id) {
            r.push(id.clone());
        }
    }
    if let Some(idea_id) = v.get("idea") {
        idea(s, &json!({"id": idea_id, "asset": id}))?;
    }
    if let Some(shot_id) = p::str(v, "shot") {
        if role == "frame" && v["review"] == true {
            let shot = s.script.story.shots.iter().find(|x| x.id == shot_id).ok_or_else(|| CmdError::Params("No such shot".into()))?;
            let scene = shot.scene.clone();
            let span = scene_span(&s.script, &scene)?;
            let edit = SuggestedEdit::Frame { shot: shot_id.into(), asset: id.clone(), previous: shot.image.clone() };
            return queue_suggestion(
                s,
                &json!({"rationale": "Review the generated storyboard frame."}),
                &scene,
                span,
                "Attach storyboard frame".into(),
                Some(edit),
            );
        }
        let shot = s.script.story.shots.iter_mut().find(|x| x.id == shot_id).ok_or_else(|| CmdError::Params("No such shot".into()))?;
        if role == "ambience" {
            shot.ambience = Some(id.clone());
        } else if kind.starts_with("audio/") {
            shot.audio = Some(id.clone());
        } else {
            shot.image = Some(id.clone());
        }
    }
    if v["place"] == true {
        media::reference_card(s, &json!({"asset": id}))?;
    }
    Ok(json!({"id": id}))
}

pub(crate) struct Upload {
    token: String,
    shot: String,
    name: String,
    revision: u64,
    data: String,
}

fn begin_frame(s: &mut Session, v: &Value) -> CmdResult {
    let shot = nonempty(v, "shot", 64)?;
    let name = nonempty(v, "name", 180)?;
    if !s.script.story.shots.iter().any(|x| x.id == shot) || !project::media_type(&name).is_some_and(|m| m.starts_with("image/")) {
        return Err(CmdError::Params("Choose an existing shot and a PNG or JPEG".into()));
    }
    let token = story::new_id().map_err(CmdError::Failed)?;
    s.storyboard_upload = Some(Upload { token: token.clone(), shot, name, revision: s.revision(), data: String::new() });
    Ok(json!({"token": token}))
}

fn frame_chunk(s: &mut Session, v: &Value) -> CmdResult {
    let token = p::req_str(v, "token")?;
    let data = p::req_str(v, "data")?;
    let revision = s.revision();
    let upload = s
        .storyboard_upload
        .as_mut()
        .filter(|u| u.token == token && revision == u.revision)
        .ok_or_else(|| CmdError::Failed("Frame transfer expired or the project changed".into()))?;
    if data.len() > 512 << 10
        || !data.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/' | b'='))
        || upload.data.len().saturating_add(data.len()) > story::MAX_ASSET_BYTES.div_ceil(3) * 4
    {
        return Err(CmdError::Params("Invalid or oversized frame chunk".into()));
    }
    upload.data.push_str(data);
    Ok(json!({}))
}

fn finish_frame(s: &mut Session, v: &Value) -> CmdResult {
    let token = p::req_str(v, "token")?;
    if !s.storyboard_upload.as_ref().is_some_and(|u| u.token == token && s.revision() == u.revision) {
        return Err(CmdError::Failed("Frame transfer expired or the project changed".into()));
    }
    let upload = s.storyboard_upload.take().ok_or_else(|| CmdError::Failed("No frame transfer".into()))?;
    asset(s, &json!({"shot": upload.shot, "name": upload.name, "data": upload.data, "role": "frame", "review": true}))
}

fn timing(s: &mut Session, v: &Value) -> CmdResult {
    let id = p::req_str(v, "scene")?;
    let span = scene_span(&s.script, id)?;
    let frames = crate::animatic::scene_frames(s.script.paras.get(span).unwrap_or_default());
    Ok(json!({"frames": frames, "fps": crate::animatic::FPS}))
}

fn preview_frame(s: &mut Session, v: &Value) -> CmdResult {
    let frame = if v.get("frame").is_some() { field(v, "frame")? } else { 0 };
    let png = crate::animatic::preview_frame(&s.script, frame).map_err(CmdError::Failed)?;
    Ok(json!({"name": "Preview.png", "data": crate::b64::encode(&png), "frame": frame}))
}

fn preview_video(s: &mut Session, v: &Value) -> CmdResult {
    #[cfg(target_arch = "wasm32")]
    {
        let _ = (s, v);
        Err(CmdError::Disabled("FilmCraft video rendering needs the native app or CLI".into()))
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let path = p::req_str(v, "path")?;
        crate::animatic::render_video(&s.script, std::path::Path::new(path)).map_err(CmdError::Failed)?;
        Ok(json!({"path": path}))
    }
}

fn shot(s: &mut Session, v: &Value) -> CmdResult {
    let editing = match p::str(v, "id") {
        Some(id) => Some(s.script.story.shots.iter().position(|x| x.id == id).ok_or_else(|| CmdError::Params("No such shot".into()))?),
        None => None,
    };
    if v["remove"] == true {
        let i = editing.ok_or_else(|| CmdError::Params("Choose a shot to delete".into()))?;
        let removed = s.script.story.shots.remove(i);
        return Ok(json!({"id": removed.id}));
    }
    let old = editing.and_then(|i| s.script.story.shots.get(i));
    let scene = p::str(v, "scene").or_else(|| old.map(|x| x.scene.as_str())).ok_or_else(|| CmdError::Params("Choose a scene".into()))?;
    let span = scene_span(&s.script, scene)?;
    let frames: u32 = if v.get("frames").is_some() {
        field(v, "frames")?
    } else {
        old.map_or_else(|| crate::animatic::scene_frames(s.script.paras.get(span).unwrap_or_default()), |x| x.frames)
    };
    if !(1..=86400).contains(&frames) {
        return Err(CmdError::Params("Shot duration must be 1–86400 frames".into()));
    }
    let label = if v.get("label").is_some() { nonempty(v, "label", 200)? } else { old.map_or_else(|| "Shot".into(), |x| x.label.clone()) };
    let captions =
        if v.get("captions").is_some() { field::<Option<Vec<story::Caption>>>(v, "captions")? } else { old.and_then(|x| x.captions.clone()) };
    if captions.as_ref().is_some_and(|c| c.len() > 64 || c.iter().any(|c| c.start >= c.end || c.end > frames || c.text.len() > 4000)) {
        return Err(CmdError::Params("Caption times must fit inside the shot. Adjust captions before shortening the shot.".into()));
    }
    let before = p::str(v, "before");
    if let Some(before) = before
        && !s.script.story.shots.iter().any(|shot| shot.id == before && shot.scene == scene && old.is_none_or(|old| old.id != before))
    {
        return Err(CmdError::Params("Choose a different shot in the same scene".into()));
    }
    let scene = scene.to_owned();
    let shots = &mut s.script.story.shots;
    let mut updated = if let Some(i) = editing {
        shots.get(i).cloned().ok_or_else(|| CmdError::Params("No such shot".into()))?
    } else {
        if shots.len() >= 2000 {
            return Err(CmdError::Failed("Storyboard has reached its shot limit".into()));
        }
        Shot {
            id: story::new_id().map_err(CmdError::Failed)?,
            scene: scene.clone(),
            label: String::new(),
            frames,
            image: None,
            audio: None,
            ambience: None,
            captions: None,
            boardcraft_panel: None,
        }
    };
    updated.scene = scene;
    updated.label = label;
    updated.frames = frames;
    updated.captions = captions;
    let id = updated.id.clone();
    if let Some(i) = editing
        && v.get("before").is_none()
    {
        if let Some(shot) = shots.get_mut(i) {
            *shot = updated;
        }
    } else {
        if let Some(i) = editing {
            shots.remove(i);
        }
        let at = before.and_then(|before| shots.iter().position(|shot| shot.id == before)).unwrap_or(shots.len());
        shots.insert(at, updated);
    }
    Ok(json!({"id": id}))
}

fn import_board(s: &mut Session, v: &Value) -> CmdResult {
    let text = p::req_str(v, "text")?;
    if text.len() > 8 << 20 {
        return Err(CmdError::Params("BoardCraft timeline is too large".into()));
    }
    let options = craft_timeline::ImportOptions { base_dir: None, name: None, catalog: &craft_timeline::fx::Standard, namespace: "boardcraft" };
    let mut report = craft_timeline::Report::default();
    let imported = craft_timeline::otio::import(text, &options, &mut report).map_err(|e| CmdError::Params(e.to_string()))?;
    let sequence =
        imported.sequences.first().and_then(|id| imported.project.sequence(*id)).ok_or_else(|| CmdError::Params("No timeline found".into()))?;
    let mut markers: Vec<_> = sequence.markers.iter().filter(|m| !m.comment.is_empty()).collect();
    markers.sort_by_key(|m| m.start);
    let ids: BTreeSet<_> = s.script.paras.iter().filter(|p| p.element == Element::SceneHeading).map(|p| p.scene_id.as_str()).collect();
    let mut matched = BTreeSet::new();
    let mut updates = Vec::new();
    let mut skipped = 0;
    let rate = craft_timeline::FrameRate::new(crate::animatic::FPS, 1);
    if let Some(track) = sequence.video_tracks.first() {
        for clip in &track.items {
            let metadata: Value = clip.ext.as_ref().and_then(|value| serde_json::from_str(value).ok()).unwrap_or_default();
            let panel = metadata["panel_id"].as_u64().or_else(|| metadata["panel"].as_u64()).or_else(|| metadata["id"].as_u64());
            let scene = markers.iter().rev().find(|m| m.start <= clip.start).map(|m| m.comment.as_str());
            let Some((panel, scene)) = panel.zip(scene).filter(|(panel, scene)| ids.contains(scene) && matched.insert((*panel, *scene))) else {
                skipped += 1;
                continue;
            };
            let frames = ((clip.duration.0 as f64 / rate.tick_of(1).0 as f64).round() as u32).clamp(1, 86400);
            updates.push((panel, scene.to_owned(), frames, clip.name.clone()));
        }
    }
    if updates.is_empty() {
        return Err(CmdError::Params("No BoardCraft panels match the screenplay scene IDs".into()));
    }
    let first = s.script.story.shots.len();
    let existing: BTreeMap<_, _> =
        s.script.story.shots.iter().enumerate().filter_map(|(i, shot)| Some(((shot.boardcraft_panel?, shot.scene.clone()), i))).collect();
    let updated = updates.iter().filter(|(panel, scene, _, _)| existing.contains_key(&(*panel, scene.clone()))).count();
    let added = updates.len() - updated;
    if v["apply"] == true {
        if first + added > 2000 {
            return Err(CmdError::Failed("Storyboard has reached its shot limit".into()));
        }
        let mut used = BTreeSet::new();
        let mut shots = Vec::new();
        for (panel, scene, frames, label) in updates {
            let label = label.chars().take(200).collect::<String>();
            if let Some(&i) = existing.get(&(panel, scene.clone()))
                && let Some(old) = s.script.story.shots.get(i)
            {
                let mut shot = old.clone();
                if shot.captions.as_ref().is_none_or(|c| c.iter().all(|c| c.end <= frames)) {
                    shot.frames = frames;
                }
                shot.label = label;
                shots.push(shot);
                used.insert(i);
            } else {
                shots.push(Shot {
                    id: story::new_id().map_err(CmdError::Failed)?,
                    scene,
                    label,
                    frames,
                    image: None,
                    audio: None,
                    ambience: None,
                    captions: None,
                    boardcraft_panel: Some(panel),
                });
            }
        }
        shots.extend(s.script.story.shots.iter().enumerate().filter(|(i, _)| !used.contains(i)).map(|(_, shot)| shot.clone()));
        s.script.story.shots = shots;
    }
    Ok(json!({"added": added, "updated": updated, "unmatched": skipped, "applied": v["apply"] == true}))
}

fn brief(s: &mut Session, v: &Value) -> CmdResult {
    let id = p::req_str(v, "shot")?;
    let shot = s.script.story.shots.iter().find(|x| x.id == id).ok_or_else(|| CmdError::Params("No such shot".into()))?.clone();
    let context = scene(s, &json!({"scene": shot.scene}))?;
    Ok(json!({"shot": shot, "context": context, "characters": s.script.story.characters}))
}

#[cfg(test)]
#[path = "story_regression.rs"]
mod regression;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::io::{self, Format};

    #[test]
    fn graph_to_script_archive_review_and_animatic() {
        let mut session = Session::new(Script::new());
        let a = session.run("beat.add", &json!({"title": "INT. STATION - NIGHT", "text": "The last train arrives"})).unwrap()["id"].clone();
        let b = session.run("beat.add", &json!({"title": "A locked door"})).unwrap()["id"].clone();
        session.run("story.connect", &json!({"from": a, "to": b})).unwrap();
        let result = session.run("beat.toScene", &json!({"id": a})).unwrap();
        let para = result["para"].as_u64().unwrap() as usize;
        let scene = session.script.paras[para].scene_id.clone();
        assert!(!scene.is_empty());
        session.run("story.branch", &json!({"name": "Original", "scene": scene})).unwrap();
        let proposed =
            session.run("story.propose", &json!({"scene": scene, "action": "The doors slide open.", "rationale": "Show the arrival."})).unwrap();
        session.run("story.review", &json!({"id": proposed["id"], "accept": true})).unwrap();
        assert!(session.script.paras.iter().any(|p| p.text == "The doors slide open."));
        assert!(session.undo());
        assert_eq!(session.script.story.suggestions.len(), 1);
        let shot = session.run("story.shot", &json!({"scene": scene, "label": "Arrival", "frames": 72})).unwrap();
        let bundle = crate::animatic::bundle(&session.script).unwrap();
        let mut zip = craft_zip::Archive::open(&bundle, craft_zip::Limits { max_entries: 10, max_total_bytes: 1 << 20 }).unwrap();
        let timeline = zip.read("Animatic.otio", 1 << 20).unwrap().unwrap();
        assert!(String::from_utf8(timeline).unwrap().contains(shot["id"].as_str().unwrap()));
        let bytes = io::encode(&session.script, Format::StoryCraft).unwrap();
        let reloaded = io::parse(&bytes, Format::StoryCraft).unwrap();
        assert_eq!(reloaded, session.script);
    }

    #[test]
    fn stable_scene_identity_survives_reordering() {
        let mut s = Session::new(scriptcraft_fountain::parse("INT. ROOM - DAY\n\nA tap drips.\n\nEXT. GARDEN - NIGHT\n\nA dog barks.\n"));
        let a = s.script.paras.first().unwrap().scene_id.clone();
        s.run("story.plan", &json!({"scene": a, "plan": {"unfinished": true}})).unwrap();
        s.run("scene.move", &json!({"from": 0, "to": 1})).unwrap();
        assert_eq!(s.script.scenes()[1].heading, "INT. ROOM - DAY");
        assert_eq!(s.script.paras[s.script.scenes()[1].para].scene_id, a);
        assert!(s.script.story.scenes[&a].unfinished);
    }

    #[test]
    fn continuity_facts_and_project_media_survive_saving() {
        let mut s = Session::new(scriptcraft_fountain::parse("INT. ROOM - DAY\n\nA tap drips.\n\nEXT. GARDEN - NIGHT\n\nA dog barks.\n"));
        let scenes = s.run("story.scenes", &json!({})).unwrap();
        let first = scenes[0]["id"].clone();
        let second = scenes[1]["id"].clone();
        let character = s.run("story.character", &json!({"character": {"name": "Juno"}})).unwrap()["id"].clone();
        s.run("story.fact", &json!({"scene": first, "fact": {"character": character, "subject": "key", "event": "loses"}})).unwrap();
        s.run("story.fact", &json!({"scene": second, "fact": {"character": character, "subject": "key", "event": "uses"}})).unwrap();
        let warnings = s.run("story.diagnostics", &json!({})).unwrap();
        assert_eq!(warnings[0]["scene"], second);
        assert_eq!(warnings[0]["kind"], "Continuity");
        let bytes = b"media payload";
        let media = s.run("story.asset", &json!({"scene": first, "name": "sample.png", "data": crate::b64::encode(bytes)})).unwrap();
        let packed = io::encode(&s.script, Format::StoryCraft).unwrap();
        let unpacked = io::parse(&packed, Format::StoryCraft).unwrap();
        assert_eq!(unpacked, s.script);
        assert_eq!(unpacked.story.assets[media["id"].as_str().unwrap()].bytes.as_slice(), bytes);
    }
}
