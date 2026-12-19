//! An episode is edited as the ordinary session script. Only the other
//! episodes have parked documents, shared by undo snapshots via Arc.
use crate::{Script, story::Story};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Series {
    pub title: String,
    pub active: String,
    pub seasons: Vec<Season>,
    #[serde(default)]
    pub links: Vec<Continuity>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Season {
    pub title: String,
    pub episodes: Vec<Episode>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Episode {
    pub code: String,
    pub title: String,
    pub synopsis: String,
    pub status: String,
    pub document: Option<Arc<Script>>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Continuity {
    pub from: String,
    pub setup: String,
    pub to: String,
    pub payoff: String,
    pub note: String,
}

impl Series {
    pub fn episodes(&self) -> impl Iterator<Item = &Episode> {
        self.seasons.iter().flat_map(|s| &s.episodes)
    }

    pub fn episode(&self, code: &str) -> Option<&Episode> {
        self.episodes().find(|e| e.code == code)
    }

    pub fn episode_mut(&mut self, code: &str) -> Option<&mut Episode> {
        self.seasons.iter_mut().flat_map(|s| &mut s.episodes).find(|e| e.code == code)
    }
}

impl Script {
    pub fn episode(&self, code: &str) -> Option<&Self> {
        let series = self.story.series.as_ref()?;
        if code == series.active { Some(self) } else { series.episode(code)?.document.as_deref() }
    }

    pub fn episode_code(&self) -> Option<&str> {
        self.story.series.as_ref().map(|s| s.active.as_str())
    }
}

impl Story {
    /// These are project-wide. Everything else (including draft history,
    /// facts, notes, shots and scene links) travels with its episode.
    pub fn transfer_bible(&mut self, dest: &mut Self) {
        dest.series = self.series.take();
        dest.assets = std::mem::take(&mut self.assets);
        dest.characters = std::mem::take(&mut self.characters);
        dest.locations = std::mem::take(&mut self.locations);
        dest.storylines = std::mem::take(&mut self.storylines);
        dest.palettes = std::mem::take(&mut self.palettes);
        dest.boards = std::mem::take(&mut self.boards);
    }
}
