//! Recover visible cast information from recognizable printed credits.
//! A free-form description stays together rather than guessing its separate fields.
use scriptcraft_doc::{
    Script, Template,
    cast::{Front, Purpose, Role, printable},
    story::{Character, new_id},
};

pub fn read(script: &mut Script, lines: Vec<String>) {
    let Some(header) = lines.first() else { return };
    let production = header.trim() == "CAST";
    let opts = &mut script.settings.cast;
    if production {
        opts.front = Front::Production;
        opts.purpose = Purpose::Production;
    } else {
        opts.script_type = Some(Template::StagePlay);
    }
    let mut role = Role::Other;
    let mut current = None;
    let mut field = None;
    for line in lines {
        let text = line.trim();
        if text.is_empty() || matches!(text, "CAST" | "CAST OF CHARACTERS") {
            continue;
        }
        if production
            && let Some(group) = [Role::Regular, Role::Recurring, Role::Guest, Role::Other].into_iter().find(|r| r.label().eq_ignore_ascii_case(text))
        {
            role = group;
            continue;
        }
        if !production && matches!(text, "SETTING" | "TIME") {
            field = Some(text == "TIME");
            continue;
        }
        if let Some(time) = field {
            append(if time { &mut opts.time } else { &mut opts.setting }, text);
            continue;
        }
        if line.starts_with("    ")
            && let Some(c) = current.as_ref().and_then(|id| script.story.characters.get_mut(id))
        {
            append(&mut c.credit.description, text);
            opts.descriptions = Some(true);
            continue;
        }
        let mut credit = scriptcraft_doc::cast::Credit { role, ..Default::default() };
        let name = if let Some((left, right)) = text.split_once(" ...") {
            let actor = right.trim_start_matches('.').trim();
            if actor != "UNCAST" && printable(actor, 160) {
                credit.actor = actor.into();
            }
            opts.actors = Some(true);
            left
        } else if let Some((left, right)) = text.split_once("  ") {
            append(&mut credit.description, right.trim());
            opts.descriptions = Some(true);
            left
        } else {
            text
        };
        if name.is_empty() || !printable(name, 120) {
            continue;
        }
        let Ok(id) = new_id() else { break };
        credit.order = u16::try_from(script.story.characters.len() + 1).unwrap_or_default();
        script.story.characters.insert(id.clone(), Character { name: name.into(), credit, ..Default::default() });
        opts.members.insert(id.clone(), true);
        current = Some(id);
    }
}

fn append(to: &mut String, s: &str) {
    if to.len() + s.len() < 600 && printable(s, 600) {
        if !to.is_empty() {
            to.push(' ');
        }
        to.push_str(s);
    }
}
