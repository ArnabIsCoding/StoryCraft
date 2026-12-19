use super::*;
use scriptcraft_doc::story::Revision;

pub(super) fn snapshot(script: &Script, scene: Option<&str>) -> Result<Script, CmdError> {
    let mut document = script.clone();
    document.story.series = None;
    document.story.branches.clear();
    document.story.active_branch = None;
    document.story.assets.clear();
    document.story.suggestions.clear();
    if let Some(id) = scene {
        document.paras = script.paras.get(scene_span(script, id)?).unwrap_or_default().to_vec();
        document.story.scenes.retain(|key, _| key == id);
        document.story.shots.retain(|shot| shot.scene == id);
        document.story.relationships.retain(|r| r.scene == id);
        document.story.foreshadowing.retain(|(a, b)| a == id || b == id);
        let linked: BTreeSet<_> = document.paras.first().into_iter().flat_map(|p| p.beats.iter().copied()).collect();
        document.board.beats.retain(|b| linked.contains(&b.id));
        document.story.ideas.retain(|key, _| linked.contains(key));
        document.story.links.retain(|(a, b)| linked.contains(a) && linked.contains(b));
        document.story.connections.retain(|a, edges| {
            edges.retain(|b, _| linked.contains(b));
            linked.contains(a) && !edges.is_empty()
        });
        document.story.boards.clear();
        document.story.palettes.clear();
        document.story.characters.clear();
        document.story.locations.clear();
        document.story.milestones.clear();
    }
    Ok(document)
}

pub(super) fn revision(document: Script, parent: Option<String>) -> Result<Revision, CmdError> {
    Ok(Revision { id: story::new_id().map_err(CmdError::Failed)?, parent, document: Arc::new(document) })
}

pub(super) fn capture_revision(script: &Script, branch: &mut Branch) -> Result<(), CmdError> {
    branch.migrate();
    let document = snapshot(script, branch.scene.as_deref())?;
    let head = branch.revisions.last();
    if head.is_some_and(|head| *head.document == document) {
        return Ok(());
    }
    if branch.revisions.len() >= 32 {
        return Err(CmdError::Failed("Branch revision limit reached. Create a new branch to keep another version.".into()));
    }
    branch.revisions.push(revision(document, head.map(|head| head.id.clone()))?);
    Ok(())
}

pub(super) fn list(s: &mut Session, _: &Value) -> CmdResult {
    let rows: Vec<_> = s
        .script
        .story
        .branches
        .iter()
        .map(|(name, b)| {
            let revisions: Vec<_> = b.revisions.iter().map(|r| json!({"id": r.id, "parent": r.parent})).collect();
            json!({"name": name, "scene": b.scene, "parent": b.parent, "revisions": revisions})
        })
        .collect();
    Ok(json!({"active": s.script.story.active_branch, "branches": rows}))
}

pub(super) fn find<'a>(b: &'a Branch, id: &str) -> Result<&'a Revision, CmdError> {
    b.revisions.iter().find(|r| r.id == id).ok_or_else(|| CmdError::Params("No such branch revision".into()))
}

pub(super) fn merge_paragraphs(base: &[Para], current: &[Para], alternate: &[Para]) -> Result<Vec<Para>, CmdError> {
    let ours = scriptcraft_collab::hunks(base, current);
    let theirs = scriptcraft_collab::hunks(base, alternate);
    if ours.iter().any(|a| theirs.iter().any(|b| a != b && a.at < b.at + b.del.max(1) && b.at < a.at + a.del.max(1))) {
        return Err(CmdError::Failed("Both drafts edited the same passage. Compare the versions and choose the text to keep.".into()));
    }
    let (base, current, alternate) =
        (Script::from_paras(base.to_vec())?, Script::from_paras(current.to_vec())?, Script::from_paras(alternate.to_vec())?);
    Ok(scriptcraft_collab::merge3(&base, &current, &alternate).paras)
}

pub(super) fn inspect(s: &mut Session, v: &Value) -> CmdResult {
    let (b, _) = branch_named(&s.script, v)?;
    let revision = find(b, p::req_str(v, "revision")?)?;
    Ok(json!({"revision": revision.id, "paragraphs": revision.document.paras}))
}

pub(super) fn restore_metadata(script: &mut Script, revision: &Revision, scene: Option<&str>) {
    if matches!(revision.id.as_str(), "baseline" | "alternate") {
        return;
    }
    let source = &revision.document;
    if let Some(id) = scene {
        script.story.scenes.remove(id);
        script.story.scenes.extend(source.story.scenes.get(id).cloned().map(|p| (id.to_string(), p)));
        script.story.shots.retain(|shot| shot.scene != id);
        script.story.shots.extend(source.story.shots.iter().filter(|x| x.scene == id).cloned());
        script.story.relationships.retain(|r| r.scene != id);
        script.story.relationships.extend(source.story.relationships.iter().filter(|x| x.scene == id).cloned());
        script.story.foreshadowing.retain(|(a, b)| a != id && b != id);
        script.story.foreshadowing.extend(source.story.foreshadowing.iter().filter(|(a, b)| a == id || b == id).cloned());
    } else {
        let mut state = source.story.clone();
        if script.story.series.is_some() {
            script.story.transfer_bible(&mut state);
        } else {
            state.assets = std::mem::take(&mut script.story.assets);
        }
        state.branches = std::mem::take(&mut script.story.branches);
        state.active_branch = script.story.active_branch.take();
        script.title.clone_from(&source.title);
        script.settings.clone_from(&source.settings);
        script.structure_tail.clone_from(&source.structure_tail);
        script.board.clone_from(&source.board);
        script.story = state;
    }
}

pub(super) fn switch(s: &mut Session, v: &Value) -> CmdResult {
    let (target, name) = branch_named(&s.script, v)?;
    if target.scene.is_some() {
        return Err(CmdError::Params("Use Apply Branch for a scene branch".into()));
    }
    let current = s.script.story.active_branch.clone().unwrap_or_else(|| "Main".into());
    if name == current && s.script.story.active_branch.is_some() {
        return Ok(json!({"active": name}));
    }
    if name != current {
        if let Some(mut edited) = s.script.story.branches.get(&current).cloned() {
            edited.draft = Arc::new(s.script.paras.clone());
            capture_revision(&s.script, &mut edited)?;
            s.script.story.branches.insert(current, edited);
        } else {
            branch(s, &json!({"name": current}))?;
        }
    }
    let (target, _) = branch_named(&s.script, v)?;
    let mut target = target.clone();
    target.migrate();
    let head = target.revisions.last().ok_or_else(|| CmdError::Failed("Branch revision is missing".into()))?;
    restore_metadata(&mut s.script, head, None);
    s.script.paras.clone_from(&head.document.paras);
    s.script.story.branches.insert(name.clone(), target);
    s.script.story.active_branch = Some(name.clone());
    Ok(json!({"active": name}))
}

pub(super) fn passage(s: &mut Session, v: &Value) -> CmdResult {
    let (b, _) = branch_named(&s.script, v)?;
    let revision = find(b, p::req_str(v, "revision")?)?;
    let id = p::req_str(v, "scene")?;
    let source = span_in(&revision.document.paras, id).ok_or_else(|| CmdError::Params("Scene is missing in the revision".into()))?;
    let target = scene_span(&s.script, id)?;
    let (from, to, at) = (p::req_usize(v, "from")?, p::req_usize(v, "to")?, p::req_usize(v, "at")?);
    let replace = v["replace"] == true;
    if from == 0
        || from >= to
        || to > source.len()
        || at == 0
        || at > target.len()
        || (replace && at == target.len())
        || s.script.paras.len() + (to - from) - usize::from(replace) > scriptcraft_doc::MAX_PARAS
    {
        return Err(CmdError::Params("Choose a valid passage and insertion point after the scene heading".into()));
    }
    let lines = revision.document.paras.get(source.start + from..source.start + to).unwrap_or_default().to_vec();
    let at = target.start + at;
    s.script.paras.splice(at..at + usize::from(replace), lines);
    Ok(json!({"scene": id}))
}
