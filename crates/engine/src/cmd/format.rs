//! Character formatting: bold, italic, underline.

use scriptcraft_doc::{Element, Flag, Style, heading_parts};
use serde_json::{Value, json};

use crate::{CmdResult, CommandSpec, Session};

pub fn specs() -> Vec<CommandSpec> {
    const L: &str = "Format › Style";
    vec![
        CommandSpec::new("format.bold", "Bold", L, bold).key("Mod+B"),
        CommandSpec::new("format.italic", "Italic", L, italic).key("Mod+I"),
        CommandSpec::new("format.underline", "Underline", L, underline).key("Mod+U"),
        CommandSpec::new("format.plain", "Plain Text", L, plain).key("Mod+Shift+T"),
        CommandSpec::new("format.assistant", "Format Assistant", "Tools", assistant).pure(),
        CommandSpec::new("format.watermark", "Set Watermark", "Document", watermark).params("{text}"),
        CommandSpec::new("format.state", "Current Style", L, state).pure(),
    ]
}

fn watermark(s: &mut Session, v: &Value) -> CmdResult {
    let text = crate::p::req_str(v, "text")?;
    s.script.settings.watermark = scriptcraft_doc::sanitize(text).trim().chars().take(80).collect();
    Ok(json!({"text": s.script.settings.watermark}))
}

fn assistant(s: &mut Session, _: &Value) -> CmdResult {
    let mut warnings = Vec::new();
    let mut pending_cue = None;
    let mut speaking = false;
    for (index, p) in s.script.paras.iter().enumerate() {
        if !matches!(p.element, Element::Dialogue | Element::Parenthetical) {
            if let Some(para) = pending_cue.take() {
                warnings.push(json!({"paragraph": para, "message": "Character cue without dialogue"}));
            }
            speaking = false;
        }
        let empty = p.text.trim().is_empty();
        let message = match p.element {
            Element::SceneHeading
                if !empty && {
                    let (prefix, location, _) = heading_parts(&p.text);
                    prefix.is_empty() || location.is_empty()
                } =>
            {
                Some("Scene heading needs a prefix and location")
            }
            Element::Character if empty => Some("Empty character cue"),
            Element::Character => {
                pending_cue = Some(index);
                speaking = true;
                None
            }
            Element::Dialogue if empty => Some("Empty dialogue paragraph"),
            Element::Dialogue if !speaking => Some("Dialogue needs a character cue"),
            Element::Dialogue => {
                pending_cue = None;
                None
            }
            Element::Parenthetical if !speaking || !p.text.trim().starts_with('(') || !p.text.trim().ends_with(')') => {
                Some("Parenthetical needs a character cue and matching parentheses")
            }
            _ if s.script.upper(p.element) && p.text.chars().any(char::is_lowercase) => Some("Text differs from the element's uppercase setting"),
            _ => None,
        };
        if let Some(message) = message {
            warnings.push(json!({"paragraph": index, "message": message}));
        }
        if warnings.len() >= 1000 {
            break;
        }
    }
    if let Some(para) = pending_cue {
        warnings.push(json!({"paragraph": para, "message": "Character cue without dialogue"}));
    }
    Ok(json!(warnings))
}

/// The style at the caret: the pending style, or what typing would continue.
pub fn caret_style(s: &Session) -> Style {
    s.pending_style.unwrap_or_else(|| s.script.para(s.sel.focus.para).map_or(Style::PLAIN, |p| p.style_before(s.sel.focus.off)))
}

/// Toggle `f` on the selection; with only a caret, toggle it for the next typed text.
fn toggle(s: &mut Session, f: Flag) -> CmdResult {
    let (a, b) = s.sel.ordered();
    if a == b {
        let st = caret_style(s);
        s.pending_style = Some(st.with(f, !st.get(f)));
    } else {
        let on = !s.script.all_have(a, b, f);
        s.script.set_flag(a, b, f, on);
    }
    state(s, &Value::Null)
}

fn bold(s: &mut Session, _: &Value) -> CmdResult {
    toggle(s, Flag::Bold)
}
fn italic(s: &mut Session, _: &Value) -> CmdResult {
    toggle(s, Flag::Italic)
}
fn underline(s: &mut Session, _: &Value) -> CmdResult {
    toggle(s, Flag::Underline)
}

fn plain(s: &mut Session, _: &Value) -> CmdResult {
    let (a, b) = s.sel.ordered();
    if a == b {
        s.pending_style = Some(Style::PLAIN);
    } else {
        for f in [Flag::Bold, Flag::Italic, Flag::Underline] {
            s.script.set_flag(a, b, f, false);
        }
    }
    state(s, &Value::Null)
}

fn state(s: &mut Session, _: &Value) -> CmdResult {
    let (a, b) = s.sel.ordered();
    let get = |f: Flag| if a == b { caret_style(s).get(f) } else { s.script.all_have(a, b, f) };
    Ok(json!({"bold": get(Flag::Bold), "italic": get(Flag::Italic), "underline": get(Flag::Underline)}))
}
