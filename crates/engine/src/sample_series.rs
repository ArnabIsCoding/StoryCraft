//! Original, editable example. Each short episode contains a scene excerpt.
use crate::{CmdError, project};
use scriptcraft_doc::{
    Element, Para, Script, StructureKind, StructurePoint,
    series::{Continuity, Episode, Season, Series},
    story::{Asset, Idea, ReferenceCard, ScenePlan, Shot},
};
use std::sync::Arc;

const EPISODES: &[&[(&str, &str, &str, &str)]] = &[
    &[
        ("Breakwater", "Mira comes home to repair the harbour radio.", "causeway", "Locked"),
        ("The Watch", "A night shift puts Dev back at the lighthouse.", "beacon", "Locked"),
        ("Channel Nine", "Leela picks up a call from an empty channel.", "radio", "Locked"),
        ("The Sounding", "A new frequency cuts through the storm.", "mira", "Locked"),
        ("The Blank Reel", "Dev finds a tape with tomorrow’s date.", "tape", "Locked"),
        ("Dead Air", "Dev leaves a recording and heads out to sea.", "dev", "Locked"),
    ],
    &[
        ("No Return", "Dev’s boat is overdue. The coastguard calls off the search.", "dev", "Locked"),
        ("Low Tide", "The causeway opens for the first time in weeks.", "causeway", "In review"),
        ("Playback", "Mira hears her own voice on a reel her father left behind.", "mira", "Draft 3"),
        ("A Second Light", "A second beam appears beyond the reef.", "beacon", "Draft 1"),
        ("The Counterpart", "Leela finds another copy of the recording.", "tape", "Outline"),
        ("Open Channel", "Mira must choose which call to answer.", "radio", "Outline"),
    ],
];
const PLAYBACK: &[(&str, &str, &str, &str, &str, &str, &str, &str, &str, &str, usize)] = &[
    (
        "EXT. FERRY LANDING - DUSK",
        "The return",
        "Mira still checks the pier for Dev. Hold on the empty spot where he used to wait.",
        "dev",
        "A battered ferry nudges the pier. The last car off leaves a trail of salt water on the ramp.",
        "FERRYMAN",
        "Six hours, Mira. Then you're on your own.",
        "She checks her watch. The second hand has stopped.",
        "MIRA",
        "Have you got the time?",
        4,
    ),
    (
        "EXT. THE CAUSEWAY - DUSK",
        "The tide turns",
        "Let the water swallow the milestones behind her. There’s no easy way back.",
        "causeway",
        "A wave breaks over the causeway. Mira holds the receiver above her head.",
        "LEELA (V.O.)",
        "Can you see the white posts?",
        "Behind her the nearest post disappears.",
        "MIRA",
        "I can see one.",
        2,
    ),
    (
        "INT. LANTERN GALLERY - NIGHT",
        "Someone’s home",
        "The lamp is warm. Give Mira a beat to realise someone has been here.",
        "beacon",
        "The lens turns with a low hum. Mira touches the brass. Warm. She pulls her hand away.",
        "MIRA",
        "Baba?",
        "A relay clicks in the room below.",
        "LEELA (V.O.)",
        "Mira, come in.",
        0,
    ),
    (
        "INT. RADIO ROOM - NIGHT",
        "The first signal",
        "Keep the voice dry. Let Mira recognise it before we see her face.",
        "mira",
        "Rain trembles in the window frame. A green needle climbs out of the red.",
        "MIRA",
        "North Point to fishing vessel Lila. Do you copy?",
        "The tape starts turning. She hasn't touched it.",
        "VOICE (V.O.)",
        "If you're listening, you made it across.",
        1,
    ),
    (
        "INT. KEEPER’S COTTAGE - NIGHT",
        "Second cup",
        "Show how long the place has been empty. The two cups still sit together.",
        "radio",
        "Two enamel cups sit on the draining board. A ring of tea has dried inside the smaller one.",
        "MIRA",
        "You kept it.",
        "She takes the chipped cup down.",
        "LEELA (V.O.)",
        "He kept everything.",
        4,
    ),
    (
        "EXT. THE JETTY - NIGHT",
        "A small reprieve",
        "Let the two women laugh here. The next call will interrupt them.",
        "dev",
        "A string of tiny lights comes alive along the jetty. Mira holds the radio close.",
        "LEELA (V.O.)",
        "He wired those to a bicycle.",
        "Mira laughs for the first time in days.",
        "MIRA",
        "My bicycle.",
        3,
    ),
    (
        "INT. GENERATOR SHED - NIGHT",
        "The lights fail",
        "Cut the power mid-sentence. Leave the tape turning in the dark.",
        "tape",
        "The belt shudders. A light snaps out overhead. The tape reels keep turning.",
        "MIRA",
        "Leela?",
        "In the dark, the voice moves closer.",
        "VOICE (V.O.)",
        "You still have time.",
        2,
    ),
    (
        "EXT. AT SEA - DAWN",
        "Dev’s last call",
        "Reveal when Dev made the recording. Keep the shore out of frame.",
        "dev",
        "Dev holds a recorder against his chest as the boat lifts and falls.",
        "DEV",
        "Morning, little light.",
        "He checks the date on his watch.",
        "DEV",
        "I hope this finds you.",
        1,
    ),
    (
        "INT. LOWER GALLERY - NIGHT",
        "What she missed",
        "Mira finally listens instead of reaching for the controls.",
        "tape",
        "One small spool is nearly empty. Mira lowers her hand and lets the tape run.",
        "DEV (V.O.)",
        "I tried calling.",
        "She closes her eyes.",
        "MIRA",
        "I know.",
        4,
    ),
    (
        "EXT. THE CROSSING - DAWN",
        "The narrow path",
        "Make the tide the clock. Each new wave costs Mira a step.",
        "causeway",
        "The water has risen above the last marker. Mira shifts her bag to the other shoulder.",
        "LEELA (V.O.)",
        "Stay where you are.",
        "A boat horn sounds off the point.",
        "MIRA",
        "Is that him?",
        0,
    ),
    (
        "INT. RADIO ROOM - DAWN",
        "Answer the call",
        "Echo the first transmission. This time Mira chooses the words.",
        "mira",
        "Mira presses RECORD. The reels turn, slowly at first. The needle lifts.",
        "MIRA",
        "If you're listening, you made it across.",
        "She watches the needle settle.",
        "MIRA",
        "Leave the light on.",
        1,
    ),
    (
        "EXT. FIRST LIGHT - DAWN",
        "Homeward",
        "Give the last beat to Mira. The light goes out as the sun rises.",
        "causeway",
        "Sunlight reaches the causeway. Mira walks the last few yards with a reel under her arm.",
        "LEELA",
        "What’s on that one?",
        "Mira puts it away and takes Leela’s hand.",
        "MIRA",
        "Tomorrow.",
        3,
    ),
];
const STILLS: &[(&str, &[u8])] = &[
    ("beacon", include_bytes!("sample-series/beacon.jpg")),
    ("mira", include_bytes!("sample-series/mira.jpg")),
    ("radio", include_bytes!("sample-series/radio.jpg")),
    ("tape", include_bytes!("sample-series/tape.jpg")),
    ("causeway", include_bytes!("sample-series/causeway.jpg")),
    ("dev", include_bytes!("sample-series/dev.jpg")),
];

pub fn script() -> Result<Script, CmdError> {
    let mut doc = Script::new();
    doc.paras.clear();
    doc.title.title = "Playback".into();
    let mut stills = std::collections::BTreeMap::new();
    for (i, &(name, bytes)) in STILLS.iter().enumerate() {
        let id = project::digest(bytes);
        doc.story.assets.insert(id.clone(), Asset { name: format!("{name}.jpg"), bytes: Arc::new(bytes.to_vec()) });
        doc.story.boards.insert(
            name.to_owned(),
            ReferenceCard {
                asset: id.clone(),
                x: (i % 3) as f32 * 186.,
                y: (i / 3) as f32 * 166.,
                group: "North Point".into(),
                ..Default::default()
            },
        );
        stills.insert(name, id);
    }
    let image = |name: &str| stills.get(name).cloned().into_iter().collect::<Vec<_>>();
    for (i, &(heading, title, note, pic, action, cue, line, next, other, reply, mood)) in PLAYBACK.iter().enumerate() {
        let mut h = Para::new(Element::SceneHeading, heading);
        h.scene_id = format!("scene-{i}");
        h.summary = title.into();
        if let Some(act) = match i {
            0 => Some("Act I   Arrival"),
            4 => Some("Act II   Interference"),
            9 => Some("Act III   Daybreak"),
            _ => None,
        } {
            h.structure.push(StructurePoint::new(StructureKind::Act, act, "", None));
        }
        let mut plan = ScenePlan {
            description: note.into(),
            references: image(pic),
            storyline: match i {
                2 | 6 | 7 => "Mystery",
                4 | 5 | 8 => "Family",
                _ => "Main storyline",
            }
            .into(),
            ..Default::default()
        };
        if let Some(value) = plan.emotions.get_mut(mood) {
            *value = 85;
        }
        doc.story.scenes.insert(h.scene_id.clone(), plan);
        doc.paras.push(h);
        for (kind, text) in [
            (Element::Action, action),
            (Element::Character, cue),
            (Element::Dialogue, line),
            (Element::Action, next),
            (Element::Character, other),
            (Element::Dialogue, reply),
        ] {
            doc.paras.push(Para::new(kind, text));
        }
    }
    for (name, col) in [("Main storyline", [187, 165, 255]), ("Family", [106, 207, 196]), ("Mystery", [241, 184, 118])] {
        doc.story.storylines.insert(name.into(), col);
    }
    for (kind, title, body, pic, x, y) in [
        ("Idea", "The first signal", "Mira hears her own voice on a reel Dev left behind.", "tape", 320., 200.),
        ("Character", "Mira", "A radio engineer searching for her father’s boat.", "mira", 30., 40.),
        ("Location", "North Point", "A tidal island. Six hours until the sea cuts it off.", "beacon", 30., 370.),
        ("Conflict", "A familiar voice", "The recording knows what Mira will say next.", "radio", 610., 40.),
        ("Ending", "Crossing back", "Mira walks back with the unplayed reel.", "causeway", 610., 370.),
    ] {
        if let Some(id) = doc.board.add(title, body, None, x, y) {
            if let Some(b) = doc.board.get_mut(id) {
                b.w = 218.;
                b.h = 222.;
            }
            doc.story.ideas.insert(id, Idea { kind: kind.into(), assets: image(pic), ..Default::default() });
            if id == 1 {
                if let Some(p) = doc.paras.iter_mut().find(|p| p.scene_id == "scene-3") {
                    p.beats.push(id);
                }
            } else {
                doc.story.links.insert((1, id));
            }
        }
    }
    for (id, frames) in [("beacon", 96), ("radio", 96), ("mira", 120), ("tape", 72), ("causeway", 96)] {
        doc.story.shots.push(Shot {
            id: id.into(),
            scene: "scene-3".into(),
            label: id.into(),
            image: stills.get(id).cloned(),
            frames,
            audio: None,
            ambience: None,
            captions: None,
            boardcraft_panel: None,
        });
    }
    let mut book = Series {
        title: "The Last Signal".into(),
        active: "S02E03".into(),
        seasons: vec![],
        links: vec![Continuity {
            from: "S01E06".into(),
            setup: "recording".into(),
            to: "S02E03".into(),
            payoff: "scene-3".into(),
            note: "Dev hides the reel behind the radio before he sails.".into(),
        }],
    };
    for (i, rows) in EPISODES.iter().enumerate() {
        let mut season = Season { title: format!("Season {}", i + 1), episodes: vec![] };
        for (j, &(name, desc, pic, status)) in rows.iter().enumerate() {
            let code = format!("S{:02}E{:02}", i + 1, j + 1);
            let mut d = Script::new();
            d.title.title = name.into();
            let mut head = Para::new(Element::SceneHeading, if code == "S01E06" { "INT. RADIO ROOM - NIGHT" } else { "EXT. NORTH POINT - DUSK" });
            head.scene_id = "recording".into();
            head.summary = name.into();
            d.paras = vec![head, Para::new(Element::Action, desc)];
            if code == "S01E06" {
                d.paras.extend([
                    Para::new(Element::Character, "DEV"),
                    Para::new(Element::Dialogue, "Mira, if you hear this, leave the light on."),
                    Para::new(Element::Action, "He slips the reel behind the radio."),
                ]);
            }
            d.story.scenes.insert(
                "recording".into(),
                ScenePlan {
                    references: image(pic),
                    storyline: "Main storyline".into(),
                    storylines: [if j % 2 == 0 { "Family".into() } else { "Mystery".into() }].into_iter().collect(),
                    ..Default::default()
                },
            );
            let document = (code != book.active).then(|| Arc::new(d));
            season.episodes.push(Episode { code, title: name.into(), synopsis: desc.into(), status: status.into(), document });
        }
        book.seasons.push(season);
    }
    doc.story.series = Some(Arc::new(book));
    doc.normalize()?;
    doc.discover_story_entities();
    doc.story.palettes.insert("Blue hour".into(), vec![[16, 31, 40], [32, 66, 91], [83, 122, 145], [163, 182, 190], [148, 88, 39], [246, 186, 105]]);
    let mut mira = String::new();
    let mut dev = String::new();
    for (id, c) in &mut doc.story.characters {
        if c.name == "MIRA" {
            mira = id.clone();
            c.motivation = "Find her father before the tide covers the causeway.".into();
            c.belief = "Every voice leaves a trace. Every signal has a source.".into();
            c.secret = "She let his last call ring out.".into();
            c.arc = "She stops trying to change the last call and answers the next one.".into();
            c.references = image("mira");
        } else if c.name == "DEV" {
            dev = id.clone();
            c.motivation = "Leave a warning for Mira.".into();
            c.references = image("dev");
        }
    }
    if !mira.is_empty() && !dev.is_empty() {
        use scriptcraft_doc::story::{Fact, FactEvent, Relationship};
        doc.story.relationships.push(Relationship { a: dev, b: mira.clone(), scene: "scene-0".into(), description: "Father".into() });
        for (id, subject) in
            [("scene-0", "Dev missed the last ferry"), ("scene-2", "The lamp is warm"), ("scene-3", "The recorded voice belongs to Mira")]
        {
            if let Some(plan) = doc.story.scenes.get_mut(id) {
                plan.facts.push(Fact { character: mira.clone(), subject: subject.into(), event: FactEvent::Learns, other: None });
            }
        }
    }
    doc.reconcile_story();
    Ok(doc)
}
