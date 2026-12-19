use super::*;
use crate::project;

#[test]
fn series_round_trip_isolates_drafts_and_preserves_shared_assets() {
    let mut s = Session::new(crate::sample_series::script().unwrap());
    s.run("story.branch", &json!({"name":"Alternate"})).unwrap();
    let original = s.script.paras.clone();
    let bytes = project::encode(&s.script).unwrap();
    s = Session::new(project::decode(&bytes).unwrap());
    s.run("series.open", &json!({"code":"S01E06","scene":"recording"})).unwrap();
    assert!(s.script.story.branches.is_empty());
    assert_eq!(s.script.story.assets.len(), 6);
    assert_ne!(s.script.paras, original);
    s.run("story.character", &json!({"character":{"name":"Ana"}})).unwrap();
    s.run("text.insert", &json!({"text":"changed "})).unwrap();
    let other = s.script.paras.clone();
    s.run("series.open", &json!({"code":"S02E03","scene":"scene-3"})).unwrap();
    assert_eq!(s.script.paras, original);
    assert!(s.script.story.characters.values().any(|c| c.name == "Ana"));
    assert!(s.script.story.branches.contains_key("Alternate"));
    let restored = project::decode(&project::encode(&s.script).unwrap()).unwrap();
    assert_eq!(restored.episode("S01E06").unwrap().paras, other);
    let media = s.script.story.assets.iter().map(|(id, a)| (id.clone(), a.bytes.as_ref().clone())).collect();
    let recovered = project::restore_checkpoint(&project::checkpoint_metadata(&s.script).unwrap(), media).unwrap();
    assert_eq!(recovered.episode("S01E06").unwrap().paras, other);
    assert_eq!(recovered.story.series.as_ref().unwrap().links.len(), 1);
}

#[test]
fn new_seasons_and_compiled_selection_keep_source_unchanged() {
    let mut s = Session::sample();
    let first = s.script.paras.clone();
    s.run("series.create", &json!({"title":"Tide","episode":"Pilot"})).unwrap();
    s.run("series.addSeason", &json!({"title":"Two"})).unwrap();
    for title in ["Next", "Finale"] {
        s.run("series.addEpisode", &json!({"season":2,"title":title})).unwrap();
    }
    s.run("series.open", &json!({"code":"S02E01"})).unwrap();
    s.run("document.setFountain", &json!({"text":"INT. OFFICE - DAY\n\nRain."})).unwrap();
    let before = s.script.clone();
    let (doc, layout) = compile(&s.script, &json!({"season":2,"restart":false})).unwrap();
    assert!(layout.script_pages() >= 2);
    assert_eq!(doc.scenes().last().unwrap().number.as_deref(), Some("2"));
    let (doc, _) = compile(&s.script, &json!({"season":2,"episodes":["S02E02"]})).unwrap();
    assert_eq!(doc.scenes().len(), 1);
    assert!(s.run("series.pdf", &json!({"season":2})).unwrap()["data"].as_str().unwrap().starts_with("JVBER"));
    assert!(s.run("series.open", &json!({"code":"S02E02","scene":"absent"})).is_err());
    assert!(s.run("series.addEpisode", &json!({"season":0,"title":"Invalid"})).is_err());
    assert!(compile(&s.script, &json!({"season":2,"episodes":["S01E01"]})).is_err());
    assert_eq!(before, s.script);
    assert_eq!(s.script.episode("S01E01").unwrap().paras, first);
}

#[test]
fn bad_active_episode_is_rejected() {
    let mut script = crate::sample_series::script().unwrap();
    Arc::make_mut(script.story.series.as_mut().unwrap()).active = "bad".into();
    assert!(project::decode(&project::encode(&script).unwrap()).is_err());
}

#[test]
fn shared_character_rename_reaches_inactive_episodes() {
    let mut s = Session::new(crate::sample_series::script().unwrap());
    let (character, profile) = s.script.story.characters.iter().find(|(_, p)| p.name == "DEV").unwrap();
    let mut updated = profile.clone();
    updated.name = "David".into();
    s.run("story.character", &json!({"id": character, "character": updated})).unwrap();
    s.run("series.open", &json!({"code":"S01E06"})).unwrap();
    assert!(s.script.paras.iter().any(|p| p.element == Element::Character && p.text == "DAVID"));
    assert!(!s.script.story.characters.values().any(|p| p.name == "DEV"));
}
