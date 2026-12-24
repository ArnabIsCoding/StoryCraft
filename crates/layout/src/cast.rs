//! Shared cast page geometry for the editor, PDF, printing and Word.
use super::{LineKind, Page, body_rows, deco, wrap};
use scriptcraft_doc::{
    Script,
    cast::{Front, Role, printable},
};
use scriptcraft_geom::{CHAR_W, LINE_H, TOP, chars_between, inch};

struct Pages {
    pages: Vec<Page>,
    max_rows: usize,
    row: usize,
    width: f32,
    heading: &'static str,
}

impl Pages {
    fn line(&mut self, text: &str, center: bool) {
        let x = if center { (self.width - text.chars().count() as f32 * CHAR_W) / 2. } else { inch(1.5) };
        if let Some(page) = self.pages.last_mut() {
            page.lines.push(deco(LineKind::Cast, x, TOP + self.row as f32 * LINE_H, text));
        }
        self.row += 1;
    }

    fn reserve(&mut self, rows: usize) {
        if self.pages.is_empty() || self.row + rows > self.max_rows {
            self.pages.push(Page::default());
            self.row = 0;
            self.line(self.heading, true);
            self.row += 1;
        }
    }

    fn block(&mut self, heading: Option<&str>, lines: &[String]) {
        self.reserve(lines.len() + if heading.is_some() { 2 } else { 0 });
        if let Some(label) = heading {
            self.line(&label.to_uppercase(), true);
            self.row += 1;
        }
        for line in lines {
            self.reserve(1);
            self.line(line, false);
        }
        self.row += 1;
    }
}

fn wrapped(text: &str, width: usize) -> Vec<String> {
    wrap(text, width).into_iter().filter_map(|(a, b)| text.get(a..b).map(str::to_owned)).collect()
}

pub fn cast_pages(script: &Script) -> Vec<Page> {
    episode_cast_pages(script, script, script.settings.page.paper, None)
}

pub fn episode_cast_pages(script: &Script, project: &Script, paper: scriptcraft_doc::Paper, episode: Option<&str>) -> Vec<Page> {
    let opts = &script.settings.cast;
    let production = match opts.page() {
        Front::Production => true,
        Front::Characters => false,
        _ => return vec![],
    };
    let width = paper.width_pt();
    let cols = chars_between(inch(1.5), width - inch(1.)).max(40);
    let mut pages =
        Pages { pages: vec![], max_rows: body_rows(paper), row: 0, width, heading: if production { "CAST" } else { "CAST OF CHARACTERS" } };
    let members = script.episode_members(project);
    if !members.is_empty()
        && let Some(code) = episode
    {
        pages.reserve(2);
        pages.line(code, true);
        pages.row += 1;
    }
    let grouped = production && opts.group && members.iter().any(|(_, c)| c.role != Role::Other);
    let mut previous = None;
    for (name, c) in members {
        let heading = (grouped && previous != Some(c.role)).then(|| c.role.label());
        previous = Some(c.role);
        let mut lines = wrapped(&name, cols);
        if opts.show_actors() {
            let actor = if c.actor.trim().is_empty() { "UNCAST".to_owned() } else { c.actor.to_uppercase() };
            let used = name.chars().count() + actor.chars().count() + 2;
            if used + 3 <= cols {
                lines = vec![format!("{name} {} {actor}", ".".repeat(cols - used))];
            } else {
                lines.extend(wrapped(&actor, cols - 4).into_iter().map(|s| format!("    {s}")));
            }
        }
        if opts.show_descriptions() {
            let desc = [c.age.as_str(), &c.gender, &c.description, &c.requirements]
                .into_iter()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
                .join(", ");
            if !desc.is_empty() {
                let indent = if opts.show_actors() { 4 } else { 20 };
                let mut notes = wrapped(&desc, cols - indent).into_iter();
                let len = name.chars().count();
                if !opts.show_actors()
                    && len + 2 <= indent
                    && let Some(first) = notes.next()
                {
                    lines = vec![format!("{name}{}{first}", " ".repeat(indent - len))];
                }
                lines.extend(notes.map(|s| format!("{}{s}", " ".repeat(indent))));
            }
        }
        pages.block(heading, &lines);
    }
    if !production {
        for (label, text) in [("Setting", &opts.setting), ("Time", &opts.time)] {
            if !text.trim().is_empty() && printable(text, 600) {
                pages.block(Some(label), &wrapped(text.trim(), cols));
            }
        }
    }
    pages.pages
}
