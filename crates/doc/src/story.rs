//! Visual planning metadata, kept in the same undo snapshot as the screenplay.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::{Element, Para, Script, clean_beat_title, heading_parts, voices::character_key};

pub const MAX_ASSET_BYTES: usize = 32 * 1024 * 1024;
pub const MAX_MEDIA_BYTES: usize = 96 * 1024 * 1024;
pub const EMOTIONS: [&str; 5] = ["Tension", "Suspense", "Fear", "Happiness", "Sadness"];

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Story {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub series: Option<Arc<crate::series::Series>>,
    pub ideas: BTreeMap<u32, Idea>,
    pub links: BTreeSet<(u32, u32)>,
    pub connections: BTreeMap<u32, BTreeMap<u32, Connection>>,
    pub scenes: BTreeMap<String, ScenePlan>,
    pub characters: BTreeMap<String, Character>,
    pub locations: BTreeMap<String, Location>,
    pub foreshadowing: BTreeSet<(String, String)>,
    pub relationships: Vec<Relationship>,
    pub storylines: BTreeMap<String, [u8; 3]>,
    pub shots: Vec<Shot>,
    pub assets: BTreeMap<String, Asset>,
    pub branches: BTreeMap<String, Branch>,
    pub active_branch: Option<String>,
    pub suggestions: Vec<Suggestion>,
    pub dismissed: BTreeSet<String>,
    pub pacing_target_pages: Option<usize>,
    pub absence_pages: Option<usize>,
    pub storyline_gap_pages: Option<usize>,
    pub boards: BTreeMap<String, ReferenceCard>,
    pub palettes: BTreeMap<String, Vec<[u8; 3]>>,
    pub milestones: BTreeMap<String, BTreeMap<String, String>>,
}

impl Story {
    pub fn is_empty(&self) -> bool {
        self == &Self::default()
    }

    pub fn migrate_history(&mut self) {
        for branch in self.branches.values_mut() {
            branch.migrate();
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Idea {
    pub kind: String,
    pub archived: bool,
    pub collapsed: bool,
    pub assets: Vec<String>,
    pub ghost: Option<String>,
    pub entity: Option<Entity>,
    pub sync_heading: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "id", rename_all = "snake_case")]
pub enum Entity {
    Character(String),
    Location(String),
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Connection {
    pub kind: String,
    pub label: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Location {
    pub name: String,
    pub references: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ReferenceCard {
    pub asset: String,
    pub x: f32,
    pub y: f32,
    pub group: String,
    pub notes: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ScenePlan {
    pub storyline: String,
    pub storylines: BTreeSet<String>,
    pub chronology: i64,
    pub unfinished: bool,
    pub emotions: [u8; 5],
    pub setup: String,
    pub payoff: String,
    pub facts: Vec<Fact>,
    pub references: Vec<String>,
    pub description: String,
    pub purpose: String,
    pub silent: BTreeSet<String>,
    pub character_changes: BTreeMap<String, CharacterChange>,
}

impl ScenePlan {
    pub fn tracks(&self) -> impl Iterator<Item = &str> {
        self.storylines
            .iter()
            .map(String::as_str)
            .chain((!self.storyline.is_empty() && !self.storylines.contains(&self.storyline)).then_some(self.storyline.as_str()))
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CharacterChange {
    pub motivation: Option<String>,
    pub secret: Option<String>,
    pub belief: Option<String>,
    pub arc: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Fact {
    pub character: String,
    pub subject: String,
    pub event: FactEvent,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub other: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FactEvent {
    Gains,
    Loses,
    Uses,
    Learns,
    Knows,
    Gives,
    Reveals,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Character {
    pub name: String,
    #[serde(skip_serializing_if = "crate::cast::Credit::is_default")]
    pub credit: crate::cast::Credit,
    pub motivation: String,
    pub secret: String,
    pub belief: String,
    pub arc: String,
    pub references: Vec<String>,
}

impl Script {
    /// Discover imported entities without replacing authored profiles.
    pub fn discover_story_entities(&mut self) {
        let mut cast: BTreeSet<_> = self.story.characters.values().map(|c| character_key(&c.name)).collect();
        let mut locations: BTreeSet<_> = self.story.locations.values().map(|l| l.name.to_uppercase()).collect();
        for paragraph in &self.paras {
            match paragraph.element {
                Element::Character => {
                    let name = character_key(&paragraph.text);
                    if !name.is_empty()
                        && name.len() <= 120
                        && cast.insert(name.clone())
                        && let Ok(id) = new_id()
                    {
                        self.story.characters.entry(id).or_insert(Character { name, ..Default::default() });
                    }
                }
                Element::SceneHeading => {
                    let (prefix, name, _) = heading_parts(&paragraph.text);
                    if !prefix.is_empty()
                        && !name.is_empty()
                        && name.len() <= 200
                        && locations.insert(name.to_uppercase())
                        && let Ok(id) = new_id()
                    {
                        self.story.locations.entry(id).or_insert(Location { name, ..Default::default() });
                    }
                }
                _ => {}
            }
        }
    }

    /// Reconcile live references while leaving historical snapshots untouched.
    pub fn reconcile_story(&mut self) {
        assign_scene_ids(&mut self.paras);
        if self.story.is_empty() {
            return;
        }
        let headings: BTreeSet<_> = self.paras.iter().filter(|p| p.element == Element::SceneHeading).map(|p| p.scene_id.as_str()).collect();
        let cards: BTreeSet<_> = self.board.beats.iter().map(|b| b.id).collect();
        self.story.ideas.retain(|id, _| cards.contains(id));
        self.story.links.retain(|(from, to)| from != to && cards.contains(from) && cards.contains(to));
        self.story.connections.retain(|from, edges| {
            edges.retain(|to, _| self.story.links.contains(&(*from, *to)));
            !edges.is_empty()
        });
        self.story.scenes.retain(|id, _| headings.contains(id.as_str()));
        self.story.foreshadowing.retain(|(a, b)| headings.contains(a.as_str()) && headings.contains(b.as_str()));
        self.story
            .relationships
            .retain(|r| headings.contains(r.scene.as_str()) && self.story.characters.contains_key(&r.a) && self.story.characters.contains_key(&r.b));
        for plan in self.story.scenes.values_mut() {
            plan.facts.retain(|f| {
                self.story.characters.contains_key(&f.character) && f.other.as_ref().is_none_or(|id| self.story.characters.contains_key(id))
            });
            plan.silent.retain(|id| self.story.characters.contains_key(id));
            plan.character_changes.retain(|id, _| self.story.characters.contains_key(id));
        }
        self.story.milestones.retain(|_, marks| {
            marks.retain(|_, scene| headings.contains(scene.as_str()));
            !marks.is_empty()
        });
        self.story.shots.retain(|s| headings.contains(s.scene.as_str()));
        for shot in &mut self.story.shots {
            shot.frames = shot.frames.clamp(1, 86_400);
            if let Some(captions) = &mut shot.captions {
                captions.retain(|cue| cue.start < cue.end && cue.end <= shot.frames);
                captions.truncate(64);
            }
        }
        for card in self.story.boards.values_mut() {
            card.x = crate::beats::clamp_f(card.x, -100_000.0, 100_000.0, 0.0);
            card.y = crate::beats::clamp_f(card.y, -100_000.0, 100_000.0, 0.0);
        }
        self.story.suggestions.retain(|s| headings.contains(s.scene.as_str()));
        let synced: BTreeMap<_, _> =
            self.paras.iter().filter(|p| p.element == Element::SceneHeading).flat_map(|p| p.beats.iter().map(move |id| (*id, &p.text))).collect();
        for card in &mut self.board.beats {
            if let Some(idea) = self.story.ideas.get_mut(&card.id) {
                let title = match &idea.entity {
                    Some(Entity::Character(id)) => self.story.characters.get(id).map(|c| &c.name),
                    Some(Entity::Location(id)) => self.story.locations.get(id).map(|l| &l.name),
                    None => None,
                };
                if let Some(title) = title {
                    card.title = clean_beat_title(title);
                    idea.sync_heading = false;
                } else {
                    idea.entity = None;
                    if idea.sync_heading {
                        if let Some(title) = synced.get(&card.id) {
                            card.title = clean_beat_title(title);
                        } else {
                            idea.sync_heading = false;
                        }
                    }
                }
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Relationship {
    pub a: String,
    pub b: String,
    pub scene: String,
    pub description: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Shot {
    pub id: String,
    pub scene: String,
    pub label: String,
    pub frames: u32,
    pub image: Option<String>,
    pub audio: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ambience: Option<String>,
    #[serde(default)]
    pub captions: Option<Vec<Caption>>,
    #[serde(default)]
    pub boardcraft_panel: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Caption {
    pub start: u32,
    pub end: u32,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Asset {
    pub name: String,
    #[serde(default, skip_serializing_if = "empty_bytes")]
    pub bytes: Arc<Vec<u8>>,
}

fn empty_bytes(bytes: &Arc<Vec<u8>>) -> bool {
    bytes.is_empty()
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Branch {
    pub scene: Option<String>,
    pub base: Arc<Vec<Para>>,
    pub draft: Arc<Vec<Para>>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub revisions: Vec<Revision>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Revision {
    pub id: String,
    pub parent: Option<String>,
    pub document: Arc<Script>,
}

impl Branch {
    pub fn migrate(&mut self) {
        if !self.revisions.is_empty() {
            return;
        }
        let baseline = Script { paras: self.base.as_ref().clone(), ..Script::new() };
        let alternate = Script { paras: self.draft.as_ref().clone(), ..Script::new() };
        self.revisions.push(Revision { id: "baseline".into(), parent: None, document: Arc::new(baseline) });
        if self.draft != self.base {
            self.revisions.push(Revision { id: "alternate".into(), parent: Some("baseline".into()), document: Arc::new(alternate) });
        }
    }
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Suggestion {
    pub id: String,
    pub scene: String,
    pub rationale: String,
    pub action: String,
    pub base: Arc<Vec<Para>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub edit: Option<SuggestedEdit>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SuggestedEdit {
    Passage { from: usize, to: usize, paragraphs: Vec<Para> },
    Text { changes: Vec<TextChange> },
    Note,
    Frame { shot: String, asset: String, previous: Option<String> },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TextChange {
    pub paragraph: usize,
    pub from: usize,
    pub to: usize,
    pub text: String,
}

/// Stable identities are created at the editing boundary so interchange parsing is deterministic.
pub fn assign_scene_ids(paras: &mut [Para]) {
    let mut used = BTreeSet::new();
    for para in paras {
        if para.element != Element::SceneHeading {
            para.scene_id.clear();
        } else if !valid_id(&para.scene_id) || !used.insert(para.scene_id.clone()) {
            let id = new_id().unwrap_or_else(|_| (used.len()..).map(|n| format!("scene-{n}")).find(|id| !used.contains(id)).unwrap_or_default());
            used.insert(id.clone());
            para.scene_id = id;
        }
    }
}

pub fn valid_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 64 && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

pub fn new_id() -> Result<String, String> {
    let mut bytes = [0; 12];
    getrandom::fill(&mut bytes).map_err(|e| e.to_string())?;
    Ok(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
}
