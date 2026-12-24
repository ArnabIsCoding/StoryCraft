//! Cast settings do not reformat authored paragraphs. Changing a credit never edits private notes.
use crate::{CmdError, CmdResult, CommandSpec, Session, p};
use scriptcraft_doc::{
    Element, Pos, Script, Template,
    cast::{CastSettings, Credit, printable},
    voices::character_key,
};
use serde::Serialize;
use serde_json::{Value, json};

pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new("cast.set", "Cast Formatting", "Document", configure)
            .params("{scriptType?, purpose?: writing|production, front?: auto|off|production|characters, perScene?: bool|null, actors?, descriptions?, group?, setting?, time?}"),
        CommandSpec::new("cast.credit","Cast Credit","Document",credit)
            .params("{name, credit?: {actor?, age?, gender?, description?, requirements?, role?: regular|recurring|guest|other, order?}, include?: bool|null}"),
        CommandSpec::new("cast.capitalize","Capitalize Introduction","Document",capitalize).params("{name}"),
        CommandSpec::new("cast.list","Cast List","Document",list).pure(),
    ]
}

fn list(s: &mut Session, _: &Value) -> CmdResult {
    let opts = &s.script.settings.cast;
    Ok(json!({"settings":opts,"page":opts.page(),"perScene":opts.scene_lists(),"members":s.script.cast_members().into_iter()
        .map(|(name,credit)|json!({"name":name,"credit":credit})).collect::<Vec<_>>()}))
}

fn merge<T: Serialize + serde::de::DeserializeOwned>(current: &T, patch: &Value) -> Result<T, CmdError> {
    let bad = || CmdError::Params("Expected cast fields".into());
    let mut next = serde_json::to_value(current).map_err(|_| bad())?;
    let fields = patch.as_object().filter(|v| !v.is_empty()).ok_or_else(bad)?;
    let target = next.as_object_mut().ok_or_else(bad)?;
    for (key, value) in fields {
        if key == "members" || !target.contains_key(key) {
            return Err(CmdError::Params("Unknown cast option".into()));
        }
        target.insert(key.clone(), value.clone());
    }
    serde_json::from_value(next).map_err(|_| CmdError::Params("Invalid cast option".into()))
}

fn configure(s: &mut Session, v: &Value) -> CmdResult {
    let mut next: CastSettings = merge(&s.script.settings.cast, v)?;
    if !printable(&next.setting, 600) || !printable(&next.time, 600) {
        return Err(CmdError::Params("Setting and time must each be a single line of up to 600 bytes".into()));
    }
    if next.script_type.is_none() && v.get("scriptType").is_none() {
        next.script_type = Template::detect(&s.script.settings);
    }
    s.script.settings.cast = next;
    Ok(json!({"page":s.script.settings.cast.page(),"perScene":s.script.settings.cast.scene_lists()}))
}

fn credit(s: &mut Session, v: &Value) -> CmdResult {
    let name = p::req_str(v, "name")?.trim();
    if !printable(name, 120) || character_key(name).is_empty() || (v.get("include").is_none() && v.get("credit").is_none()) {
        return Err(CmdError::Params("Choose a character and supply credit or membership details".into()));
    }
    let key = character_key(name);
    let profile = s.script.story.characters.iter().find(|(_, c)| character_key(&c.name) == key);
    let mut details = profile.map(|(_, c)| c.credit.clone()).unwrap_or_default();
    if let Some(fields) = v.get("credit") {
        details = merge::<Credit>(&details, fields)?;
        if !details.valid() {
            return Err(CmdError::Params("Cast details must be single lines within the field limits".into()));
        }
    }
    let include = v
        .get("include")
        .map(|value| serde_json::from_value::<Option<bool>>(value.clone()))
        .transpose()
        .map_err(|_| CmdError::Params("include requires true, false or null".into()))?;
    let id = if let Some((id, _)) = profile {
        id.clone()
    } else {
        let id = scriptcraft_doc::story::new_id().map_err(CmdError::Failed)?;
        s.script.story.characters.insert(id.clone(), scriptcraft_doc::story::Character { name: name.into(), ..Default::default() });
        id
    };
    if let Some(c) = s.script.story.characters.get_mut(&id) {
        c.credit = details;
    }
    if let Some(member) = include {
        let members = &mut s.script.settings.cast.members;
        if let Some(show) = member {
            members.insert(id.clone(), show);
        } else {
            members.remove(&id);
        }
    }
    Ok(json!({"id":id}))
}

#[derive(Default, Clone)]
pub struct Introduction {
    pub cue: Option<usize>,
    pub mention: Option<(Pos, usize)>,
    pub capitalize: bool,
    pub age: String,
    pub description: String,
}

impl Introduction {
    pub fn missing(&self) -> bool {
        self.cue.is_some_and(|cue| self.mention.is_none_or(|(at, _)| at.para > cue))
    }
}

/// Only offer information from an action line containing the whole name. The author
/// decides whether this was an introduction and whether to copy details into public credits.
pub fn introduction(script: &Script, name: &str) -> Introduction {
    let key = character_key(name);
    let mut result = Introduction::default();
    if key.is_empty() {
        return result;
    }
    let word = |c: char| c.is_alphanumeric() || c == '_';
    let mut omitted = false;
    for (i, p) in script.paras.iter().enumerate() {
        if p.element == Element::SceneHeading {
            omitted = p.omitted;
        }
        if omitted {
            continue;
        }
        if p.element == Element::Character && result.cue.is_none() && character_key(&p.text) == key {
            result.cue = Some(i);
        } else if p.element == Element::Action && result.mention.is_none() {
            for (a, c) in p.text.char_indices() {
                if !word(c) || p.text.get(..a).and_then(|t| t.chars().next_back()).is_some_and(word) {
                    continue;
                }
                let Some(rest) = p.text.get(a..) else { continue };
                let mut matched = String::new();
                for (offset, ch) in rest.char_indices() {
                    matched.extend(ch.to_uppercase());
                    if !key.starts_with(&matched) {
                        break;
                    }
                    if matched != key {
                        continue;
                    }
                    let end = offset + ch.len_utf8();
                    let tail = rest.get(end..).unwrap_or("");
                    if tail.starts_with(word) {
                        break;
                    }
                    result.mention = Some((Pos::new(i, a), a + end));
                    result.capitalize = rest.get(..end) != Some(key.as_str());
                    let mut detail = tail.trim_start();
                    if let Some((age, after)) = detail.strip_prefix('(').and_then(|t| t.split_once(')'))
                        && printable(age, 40)
                        && age.contains(|c: char| c.is_ascii_digit())
                    {
                        result.age = age.to_owned();
                        detail = after.trim_start();
                    }
                    if let Some(desc) = detail.strip_prefix(',').and_then(|t| t.split([',', '.', ';']).next()) {
                        result.description = desc.trim().chars().take(140).collect();
                    }
                    break;
                }
                if result.mention.is_some() {
                    break;
                }
            }
        }
        if result.cue.is_some() && result.mention.is_some() {
            break;
        }
    }
    result
}

fn capitalize(s: &mut Session, v: &Value) -> CmdResult {
    let name = p::req_str(v, "name")?;
    let intro = introduction(&s.script, name);
    let (start, to) = intro.mention.filter(|_| intro.capitalize).ok_or_else(|| CmdError::Disabled("No introduction to capitalize".into()))?;
    let key = character_key(name);
    super::story::replace_text(&mut s.script, start.para, start.off, to, &key)?;
    super::set_caret(s, Pos::new(start.para, start.off + key.len()));
    super::sel_result(s)
}
