//! Cast presentation is derived from live cues and scene assignments, never inserted in the script.
use crate::{Element, Script, Template, voices::character_key};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Purpose {
    #[default]
    Writing,
    Production,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Front {
    #[default]
    Auto,
    Off,
    Characters,
    Production,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase", deny_unknown_fields)]
pub struct CastSettings {
    /// None preserves the pagination of projects predating automatic cast formatting.
    pub script_type: Option<Template>,
    pub purpose: Purpose,
    pub front: Front,
    pub per_scene: Option<bool>,
    pub actors: Option<bool>,
    pub descriptions: Option<bool>,
    pub group: bool,
    pub setting: String,
    pub time: String,
    /// Only explicit exceptions, by stable character ID. Membership belongs to this episode.
    pub members: BTreeMap<String, bool>,
}

impl Default for CastSettings {
    fn default() -> Self {
        Self {
            script_type: None,
            purpose: Purpose::Writing,
            front: Front::Auto,
            per_scene: None,
            actors: None,
            descriptions: None,
            group: true,
            setting: String::new(),
            time: String::new(),
            members: BTreeMap::new(),
        }
    }
}

impl CastSettings {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }
    pub fn page(&self) -> Front {
        if self.front != Front::Auto {
            return self.front;
        }
        match self.script_type {
            Some(Template::StagePlay) => Front::Characters,
            Some(Template::TvSingleCamera | Template::TvMultiCamera) if self.purpose == Purpose::Production => Front::Production,
            _ => Front::Off,
        }
    }
    pub fn scene_lists(&self) -> bool {
        self.per_scene.unwrap_or(self.script_type == Some(Template::TvMultiCamera))
    }
    pub fn introductions(&self) -> bool {
        matches!(self.script_type, None | Some(Template::Feature | Template::TvSingleCamera))
    }
    pub fn show_actors(&self) -> bool {
        self.actors.unwrap_or(self.page() == Front::Production)
    }
    pub fn show_descriptions(&self) -> bool {
        self.descriptions.unwrap_or(self.page() == Front::Characters)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Role {
    Regular,
    Recurring,
    Guest,
    #[default]
    Other,
}
impl Role {
    pub fn label(self) -> &'static str {
        match self {
            Self::Regular => "Series regulars",
            Self::Recurring => "Recurring",
            Self::Guest => "Guest cast",
            Self::Other => "Other roles",
        }
    }
}

/// Only these public fields may be printed. Private story notes never feed export.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Credit {
    pub actor: String,
    pub age: String,
    pub gender: String,
    pub description: String,
    pub requirements: String,
    pub role: Role,
    /// Zero means use order of appearance.
    pub order: u16,
}
impl Credit {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }
    pub fn valid(&self) -> bool {
        [(&self.actor, 160), (&self.age, 40), (&self.gender, 80), (&self.description, 600), (&self.requirements, 300)]
            .into_iter()
            .all(|(s, max)| printable(s, max))
    }
}

pub fn printable(value: &str, limit: usize) -> bool {
    value.len() <= limit && !value.chars().any(char::is_control)
}

impl Script {
    /// Recover the non-speaking portion of imported scene lists. Cues remain authoritative.
    pub fn restore_scene_cast(&mut self, lists: Vec<(usize, String)>) {
        if lists.is_empty() {
            return;
        }
        self.settings.cast.per_scene = Some(true);
        crate::story::assign_scene_ids(&mut self.paras);
        let mut ids: BTreeMap<_, _> = self.story.characters.iter().map(|(id, c)| (character_key(&c.name), id.clone())).collect();
        for (index, text) in lists {
            let Some(heading) = self.paras.get(index).filter(|p| p.element == Element::SceneHeading) else { continue };
            let scene = heading.scene_id.clone();
            let speakers: BTreeSet<_> = self
                .paras
                .iter()
                .skip(index + 1)
                .take_while(|p| p.element != Element::SceneHeading)
                .filter(|p| p.element == Element::Character)
                .map(|p| character_key(&p.text))
                .collect();
            for raw in text.trim().trim_start_matches('(').trim_end_matches(')').split(',') {
                let key = character_key(raw);
                if key.is_empty() || key.len() > 120 || speakers.contains(&key) {
                    continue;
                }
                let id = if let Some(id) = ids.get(&key) {
                    id.clone()
                } else {
                    let Ok(id) = crate::story::new_id() else { continue };
                    self.story.characters.insert(id.clone(), crate::story::Character { name: key.clone(), ..Default::default() });
                    ids.insert(key, id.clone());
                    id
                };
                self.story.scenes.entry(scene.clone()).or_default().silent.insert(id);
            }
        }
    }

    pub fn scene_cast_line(&self, index: usize) -> Option<String> {
        self.episode_cast_line(index, self)
    }

    /// Parked episodes refer to the active script's shared character profiles.
    pub fn episode_cast_line(&self, index: usize, project: &Script) -> Option<String> {
        if !self.settings.cast.scene_lists() {
            return None;
        }
        let paras = self.paras.get(index..)?;
        let heading = paras.first()?;
        if heading.element != Element::SceneHeading || heading.omitted {
            return None;
        }
        let count = paras.iter().skip(1).take_while(|p| p.element != Element::SceneHeading).count();
        let names = self.cast_between(index, index + 1 + count, Some(project));
        (!names.is_empty()).then(|| format!("({})", names.join(", ")))
    }

    /// Character keys in cue order followed by explicitly assigned silent roles.
    pub fn cast_between(&self, start: usize, end: usize, project: Option<&Script>) -> Vec<String> {
        let Some(paras) = self.paras.get(start..end) else { return Vec::new() };
        let mut seen = BTreeSet::new();
        let mut names = Vec::new();
        let mut add = |text: &str| {
            let key = character_key(text);
            if !key.is_empty() && seen.insert(key.clone()) {
                names.push(key);
            }
        };
        for p in paras.iter().filter(|p| p.element == Element::Character) {
            add(&p.text);
        }
        if let Some(project) = project
            && let Some(plan) = paras.first().and_then(|p| self.story.scenes.get(&p.scene_id))
        {
            for id in &plan.silent {
                if let Some(c) = project.story.characters.get(id) {
                    add(&c.name);
                }
            }
        }
        names
    }

    /// Script-wide cast in appearance order, including cues before the first heading.
    pub fn cast_members(&self) -> Vec<(String, Credit)> {
        self.episode_members(self)
    }

    pub fn episode_members(&self, project: &Script) -> Vec<(String, Credit)> {
        let opts = &self.settings.cast;
        let mut profiles = BTreeMap::new();
        for (id, c) in &project.story.characters {
            profiles.insert(character_key(&c.name), (id, c));
        }
        let mut seen = BTreeSet::new();
        let mut result = Vec::new();
        let mut add = |name: String| {
            if name.is_empty() || !seen.insert(name.clone()) {
                return;
            }
            let mut credit = Credit::default();
            if let Some((id, profile)) = profiles.get(&name) {
                if opts.members.get(*id) == Some(&false) {
                    return;
                }
                if profile.credit.valid() {
                    credit = profile.credit.clone();
                }
            }
            result.push((name, credit));
        };
        let mut omitted = false;
        for p in &self.paras {
            if p.element == Element::SceneHeading {
                omitted = p.omitted;
                if !omitted && let Some(plan) = self.story.scenes.get(&p.scene_id) {
                    for id in &plan.silent {
                        if let Some(profile) = project.story.characters.get(id) {
                            add(character_key(&profile.name));
                        }
                    }
                }
            } else if !omitted && p.element == Element::Character {
                add(character_key(&p.text));
            }
        }
        for (name, (id, _)) in profiles.iter() {
            if opts.members.get(*id) == Some(&true) {
                add(name.clone());
            }
        }
        result.sort_by_key(|(_, c)| (if opts.group && opts.page() == Front::Production { c.role } else { Role::Other }, c.order == 0, c.order));
        result
    }
}
