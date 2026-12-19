use super::*;
use scriptcraft_doc::story::ReferenceCard;

pub(super) fn insert_asset(story: &mut story::Story, id: String, asset: Asset) -> Result<(), CmdError> {
    if !story.assets.contains_key(&id) {
        let total: usize = story.assets.values().map(|a| a.bytes.len()).sum();
        if story.assets.len() >= 512 || total.saturating_add(asset.bytes.len()) > story::MAX_MEDIA_BYTES {
            return Err(CmdError::Failed("The project's embedded media limit has been reached".into()));
        }
        story.assets.insert(id, asset);
    }
    Ok(())
}

pub(super) fn reference(s: &mut Session, v: &Value) -> CmdResult {
    let asset = p::req_str(v, "asset")?;
    if !s.script.story.assets.contains_key(asset) {
        return Err(CmdError::Params("No such asset".into()));
    }
    if let Some(scene) = p::str(v, "scene") {
        scene_span(&s.script, scene)?;
    }
    let st = &mut s.script.story;
    let refs = if let Some(scene) = p::str(v, "scene") {
        &mut st.scenes.entry(scene.into()).or_default().references
    } else if let Some(id) = p::str(v, "character") {
        &mut st.characters.get_mut(id).ok_or_else(|| CmdError::Params("No such character".into()))?.references
    } else if let Some(id) = p::str(v, "location") {
        &mut st.locations.get_mut(id).ok_or_else(|| CmdError::Params("No such location".into()))?.references
    } else if v.get("idea").is_some() {
        let id = field::<u32>(v, "idea")?;
        if s.script.board.get(id).is_none() {
            return Err(CmdError::Params("No such idea".into()));
        }
        &mut st.ideas.entry(id).or_default().assets
    } else {
        return Err(CmdError::Params("Choose a scene, character, location or idea".into()));
    };
    if v["remove"] == true {
        refs.retain(|id| id != asset);
    } else if !refs.iter().any(|id| id == asset) {
        refs.push(asset.into());
    }
    Ok(json!({"id": asset}))
}

pub(super) fn reference_card(s: &mut Session, v: &Value) -> CmdResult {
    let st = &mut s.script.story;
    let (id, mut card) = if let Some(id) = p::str(v, "id") {
        let card = st.boards.get(id).cloned().ok_or_else(|| CmdError::Params("No such reference card".into()))?;
        if v["remove"] == true {
            st.boards.remove(id);
            return Ok(json!({"id": id}));
        }
        (id.to_owned(), card)
    } else {
        if st.boards.len() >= 2000 || v["remove"] == true {
            return Err(CmdError::Params("Choose an existing card or free space on the board".into()));
        }
        let asset = p::req_str(v, "asset")?;
        if !st.assets.get(asset).and_then(|a| project::media_type(&a.name)).is_some_and(|mime| mime.starts_with("image/")) {
            return Err(CmdError::Params("Choose an image from the project".into()));
        }
        let n = st.boards.len();
        (
            story::new_id().map_err(CmdError::Failed)?,
            ReferenceCard { asset: asset.into(), x: (n % 4) as f32 * 180.0, y: (n / 4) as f32 * 155.0, ..Default::default() },
        )
    };
    for (key, coordinate) in [("x", &mut card.x), ("y", &mut card.y)] {
        if let Some(value) = v.get(key) {
            let n = value.as_f64().filter(|n| n.is_finite()).ok_or_else(|| CmdError::Params(format!("Invalid {key} coordinate")))?;
            *coordinate = n.clamp(-100_000.0, 100_000.0) as f32;
        }
    }
    if let Some(group) = p::str(v, "group") {
        card.group = clean_beat_title(group);
    }
    if let Some(notes) = p::str(v, "notes") {
        card.notes = scriptcraft_doc::clean_beat_text(notes);
    }
    st.boards.insert(id.clone(), card);
    Ok(json!({"id": id}))
}

pub(super) fn palette(s: &mut Session, v: &Value) -> CmdResult {
    let name = nonempty(v, "name", 80)?;
    let palettes = &mut s.script.story.palettes;
    if v["remove"] == true {
        palettes.remove(&name);
    } else {
        let colours: Vec<[u8; 3]> = field(v, "colours")?;
        if !(1..=24).contains(&colours.len()) || (palettes.len() >= 64 && !palettes.contains_key(&name)) {
            return Err(CmdError::Params("Choose 1 to 24 swatches per palette, up to 64 palettes".into()));
        }
        palettes.insert(name, colours);
    }
    Ok(json!({}))
}

fn source(v: &Value) -> Result<Script, CmdError> {
    let data = p::req_str(v, "data")?;
    if data.len() > (crate::io::MAX_FILE as usize).div_ceil(3) * 4 {
        return Err(CmdError::Params("Project is too large".into()));
    }
    project::decode(&crate::b64::decode(data).map_err(CmdError::Params)?).map_err(CmdError::Failed)
}

pub(super) fn graveyard_list(_: &mut Session, v: &Value) -> CmdResult {
    let script = source(v)?;
    let cards: Vec<_> = script.board.beats.iter().filter(|b| script.story.ideas.get(&b.id).is_some_and(|i| i.archived)).collect();
    Ok(json!(cards))
}

pub(super) fn graveyard_import(s: &mut Session, v: &Value) -> CmdResult {
    let ids: BTreeSet<u32> = field(v, "ids")?;
    if ids.is_empty() || ids.len() > scriptcraft_doc::MAX_BEATS {
        return Err(CmdError::Params("Select archived ideas to reuse".into()));
    }
    let script = source(v)?;
    let mut remap = BTreeMap::new();
    for id in ids {
        let Some(card) = script.board.get(id) else { return Err(CmdError::Params("No such source idea".into())) };
        let Some(source) = script.story.ideas.get(&id).filter(|i| i.archived) else {
            return Err(CmdError::Params("Choose an archived source idea".into()));
        };
        let (x, y) = s.script.board.free_spot();
        let dest = s.script.board.add(&card.title, &card.text, card.color, x, y).ok_or_else(|| CmdError::Failed("The beat board is full".into()))?;
        for key in &source.assets {
            let bytes = script.story.assets.get(key).ok_or_else(|| CmdError::Params("Missing idea media".into()))?;
            insert_asset(&mut s.script.story, key.clone(), bytes.clone())?;
        }
        idea(s, &json!({"id": dest, "kind": source.kind}))?;
        s.script.story.ideas.entry(dest).or_default().assets.clone_from(&source.assets);
        remap.insert(id, dest);
    }
    for (from, to) in script.story.links {
        if let Some((from_id, to_id)) = remap.get(&from).zip(remap.get(&to)) {
            let edge = script.story.connections.get(&from).and_then(|e| e.get(&to)).cloned().unwrap_or_default();
            connect(s, &json!({"from": from_id, "to": to_id, "kind": edge.kind, "label": edge.label}))?;
        }
    }
    Ok(json!({"ids": remap}))
}
