use super::*;

fn imported() -> Session {
    Session::new(scriptcraft_fountain::parse("INT. ROOM - DAY\n\nJUNO (V.O.)\nHello, world.\n\nEXT. BEACH - NIGHT\n\nJUNO\nGood night.\n"))
}

fn ids(s: &mut Session) -> Vec<Value> {
    s.run("story.scenes", &Value::Null).unwrap().as_array().unwrap().iter().map(|r| r["id"].clone()).collect()
}

#[test]
fn imported_cues_are_shared_with_idea_profiles_and_renames_are_undoable() {
    let mut s = imported();
    assert_eq!(s.script.story.characters.len(), 1);
    assert_eq!(s.script.story.locations.len(), 2);
    let id = s.script.story.characters.keys().next().unwrap().clone();
    let card = s.run("beat.add", &json!({"title": "Juno", "kind": "Character"})).unwrap()["id"].as_u64().unwrap() as u32;
    assert_eq!(s.script.story.ideas.get(&card).unwrap().entity, Some(Entity::Character(id.clone())));
    let second = s.run("beat.add", &json!({"title": "Mara", "kind": "Character"})).unwrap()["id"].as_u64().unwrap() as u32;
    assert!(matches!(s.script.story.ideas.get(&second).unwrap().entity, Some(Entity::Character(_))));
    assert_eq!(s.script.story.characters.len(), 2);
    s.run("speech.setVoice", &json!({"character": "JUNO", "voice": "TestVoice"})).unwrap();
    s.run("story.character", &json!({"id": id, "character": {"name": "Iris"}})).unwrap();
    assert_eq!(s.script.board.get(card).unwrap().title, "Iris");
    assert_eq!(s.script.paras.iter().find(|p| p.element == Element::Character).unwrap().text, "IRIS (V.O.)");
    assert_eq!(s.script.settings.voices.cast["IRIS"], "TestVoice");
    assert!(s.undo());
    assert_eq!(s.script.board.get(card).unwrap().title, "JUNO");
}

#[test]
fn heading_sync_follows_scene_ids_and_keeps_manual_cards_independent() {
    let mut s = imported();
    let converted = s.run("beat.add", &json!({"title": "INT. station - NIGHT"})).unwrap()["id"].as_u64().unwrap() as u32;
    s.run("beat.toScene", &json!({"id": converted})).unwrap();
    let heading = s.script.beat_para(converted).unwrap();
    let id = s.script.paras[heading].scene_id.clone();
    let manual = s.run("beat.add", &json!({"title": "An unrelated note", "scene": 2})).unwrap()["id"].as_u64().unwrap() as u32;
    s.run("beat.edit", &json!({"id": converted, "title": "EXT. STATION - DAY"})).unwrap();
    assert_eq!(s.script.paras[heading].text, "EXT. STATION - DAY");
    s.run("scene.move", &json!({"from": 2, "to": 0})).unwrap();
    s.run("scene.setHeading", &json!({"index": 0, "heading": "EXT. ROAD - DAY"})).unwrap();
    assert_eq!(s.script.paras[s.script.beat_para(converted).unwrap()].scene_id, id);
    assert_eq!(s.script.board.get(converted).unwrap().title, "EXT. ROAD - DAY");
    assert_eq!(s.script.board.get(manual).unwrap().title, "An unrelated note");
    assert!(s.undo());
    assert_eq!(s.script.board.get(converted).unwrap().title, "EXT. STATION - DAY");
}

#[test]
fn payoff_order_uses_the_screenplay_and_links_both_passages() {
    let mut s = imported();
    let ids = ids(&mut s);
    s.run("story.foreshadow", &json!({"payoff": ids[0], "setup": ids[1]})).unwrap();
    s.run("story.chronology", &json!({"scene": ids[1], "before": ids[0]})).unwrap();
    let report = s.run("story.diagnostics", &Value::Null).unwrap();
    let warning = report.as_array().unwrap().iter().find(|r| r["kind"] == "Foreshadowing").unwrap();
    assert_eq!(warning["passages"].as_array().unwrap().len(), 2);
    assert_eq!(warning["scene"], ids[0]);
    s.run("scene.move", &json!({"from": 1, "to": 0})).unwrap();
    assert!(!s.run("story.diagnostics", &Value::Null).unwrap().as_array().unwrap().iter().any(|r| r["kind"] == "Foreshadowing"));
}

#[test]
fn dialogue_proposals_reject_stale_edits_and_accept_after_undo() {
    let mut s = imported();
    let ids = ids(&mut s);
    let edit =
        s.run("story.proposeDialogue", &json!({"scene": ids[0], "paragraph": 2, "text": "Good morning.", "rationale": "Set the mood."})).unwrap();
    let review = json!({"id": edit["id"], "accept": true});
    s.run("scene.setHeading", &json!({"index": 0, "heading": "INT. CABIN - DAY"})).unwrap();
    assert!(s.run("story.review", &review).is_err());
    assert!(s.undo());
    s.run("story.review", &review).unwrap();
    assert_eq!(s.script.paras[2].text, "Good morning.");
    assert!(s.undo());
    assert_eq!(s.script.paras[2].text, "Hello, world.");
}

#[test]
fn branch_switch_and_archive_preserve_working_metadata_and_old_revisions() {
    let mut s = imported();
    s.run("story.branch", &json!({"name": "Second"})).unwrap();
    s.run("beat.add", &json!({"title": "Main idea"})).unwrap();
    s.run("story.switchBranch", &json!({"name": "Second"})).unwrap();
    assert!(s.script.board.beats.is_empty());
    s.run("beat.add", &json!({"title": "Alternate idea"})).unwrap();
    s.run("story.capture", &json!({"name": "Second"})).unwrap();
    s.run("story.switchBranch", &json!({"name": "Main"})).unwrap();
    assert_eq!(s.script.board.beats[0].title, "Main idea");
    let reloaded = project::decode(&project::encode(&s.script).unwrap()).unwrap();
    assert_eq!(reloaded, s.script);
    assert_eq!(reloaded.story.branches["Second"].revisions.len(), 2);
}

#[test]
fn frame_ranges_follow_shot_order_and_approved_media_survives_checkpoint() {
    let mut s = imported();
    let ids = ids(&mut s);
    let a = s.run("story.shot", &json!({"scene": ids[0], "label": "Wide", "frames": 24})).unwrap()["id"].clone();
    let b = s.run("story.shot", &json!({"scene": ids[0], "label": "Close", "frames": 48})).unwrap()["id"].clone();
    s.run("story.shot", &json!({"id": b, "before": a})).unwrap();
    let shots = s.run("story.shots", &Value::Null).unwrap();
    assert_eq!(shots[0]["shot"]["id"], b);
    assert_eq!(shots[1]["start"], 48);
    let png = s.run("story.previewFrame", &json!({"frame": 1})).unwrap()["data"].clone();
    let started = s.run("story.beginFrame", &json!({"shot": b, "name": "close.png"})).unwrap();
    s.run("story.frameChunk", &json!({"token": started["token"], "data": png})).unwrap();
    let suggestion = s.run("story.finishFrame", &json!({"token": started["token"]})).unwrap();
    assert!(s.script.story.shots[0].image.is_none());
    s.run("story.review", &json!({"id": suggestion["id"], "accept": true})).unwrap();
    assert!(s.script.story.shots[0].image.is_some());
    let meta = project::checkpoint_metadata(&s.script).unwrap();
    let media = s.script.story.assets.iter().map(|(id, data)| (id.clone(), data.bytes.to_vec())).collect();
    assert!(project::restore_checkpoint(&meta, BTreeMap::new()).is_err());
    assert_eq!(project::restore_checkpoint(&meta, media).unwrap(), s.script);
}
