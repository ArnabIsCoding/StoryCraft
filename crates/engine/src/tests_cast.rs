use crate::{
    Session,
    cmd::cast::introduction,
    io::{self, Format},
    project,
};
use scriptcraft_doc::{Element, Para, Script, Template};
use scriptcraft_layout::LineKind;
use serde_json::json;

fn draft(t: Template) -> Session {
    let mut script = Script::from_paras(vec![
        Para::new(Element::SceneHeading, "INT. STATION - NIGHT"),
        Para::new(Element::Action, "Mira Sen (32), a reporter, waits."),
        Para::new(Element::Character, "MIRA SEN (V.O.)"),
        Para::new(Element::Dialogue, "Hello."),
        Para::new(Element::Character, "MIRA SEN (CONT'D)"),
        Para::new(Element::Dialogue, "Anyone there?"),
        Para::new(Element::SceneHeading, "EXT. ROAD - NIGHT"),
        Para::new(Element::Character, "RAVI"),
        Para::new(Element::Dialogue, "Here."),
    ])
    .unwrap();
    t.apply(&mut script.settings);
    Session::new(script)
}

fn cast_text(s: &mut Session) -> String {
    s.layout().pages.iter().flat_map(|p| &p.lines).filter(|l| l.kind == LineKind::Cast).map(|l| l.text.as_str()).collect::<Vec<_>>().join("\n")
}

#[test]
fn four_templates_and_purpose_keep_body_and_script_clock() {
    for t in Template::ALL {
        let mut s = draft(t);
        s.script.title.title = "Arrival".into();
        s.run("scene.numberAll", &json!({})).unwrap();
        s.run("page.lock", &json!({})).unwrap();
        let labels = s.run("page.list", &json!({})).unwrap();
        let initial = s.layout();
        let text = s.script.paras.clone();
        let writing = cast_text(&mut s);
        assert_eq!(writing.contains("CAST OF CHARACTERS"), t == Template::StagePlay);
        assert_eq!(writing.contains("(MIRA SEN)"), t == Template::TvMultiCamera);
        s.run("cast.set", &json!({"purpose":"production"})).unwrap();
        s.run("cast.credit", &json!({"name":"Mira Sen","credit":{"role":"regular","actor":"Asha Das","description":"Reporter"}})).unwrap();
        let printed = cast_text(&mut s);
        match t {
            Template::Feature => assert!(printed.is_empty()),
            Template::StagePlay => assert!(printed.contains("Reporter") && !printed.contains("ASHA DAS")),
            _ => assert!(printed.contains("SERIES REGULARS") && printed.contains("ASHA DAS") && !printed.contains("Reporter")),
        }
        let layout = s.layout();
        assert!(layout.pages.first().unwrap().title_page);
        assert_eq!(layout.estimated_runtime_seconds(), initial.estimated_runtime_seconds());
        assert_eq!(layout.script_pages(), initial.script_pages());
        assert_eq!(s.script.paras, text);
        assert_eq!(labels, s.run("page.list", &json!({})).unwrap());
        let pages = s.run("print.pages", &json!({"titlePage":false})).unwrap();
        assert_eq!(pages["pages"][0], if t == Template::Feature { "1" } else { "cast" });
        assert_eq!(s.run("print.pages", &json!({"from":1,"to":1,"titlePage":false})).unwrap()["pages"], json!(["1"]));
        assert_eq!(layout.page_number_of(0), 1);
        let back = project::decode(&project::encode(&s.script).unwrap()).unwrap();
        assert_eq!(back.settings.cast, s.script.settings.cast);
        assert_eq!(back.cast_members(), s.script.cast_members());
    }
}

#[test]
fn multi_page_cast_and_sitcom_overflow_leave_runtime_and_locks_alone() {
    let mut s = draft(Template::TvMultiCamera);
    s.run("cast.set", &json!({"perScene":false})).unwrap();
    s.run("scene.lockNumbers", &json!({})).unwrap();
    let scene = s.script.paras[0].scene_id.clone();
    for i in 0..180 {
        let name = format!("STATION ASSISTANT NUMBER {i:03}");
        s.script.story.characters.insert(format!("extra-{i}"), scriptcraft_doc::story::Character { name, ..Default::default() });
        s.script.story.scenes.entry(scene.clone()).or_default().silent.insert(format!("extra-{i}"));
    }
    s.invalidate();
    let stats = s.run("document.stats", &json!({})).unwrap();
    let before = s.layout();
    s.run("cast.set", &json!({"purpose":"production"})).unwrap();
    let credits = s.layout();
    assert!(credits.pages.iter().filter(|p| p.number.is_none()).count() > 2);
    assert!(credits.pages.iter().filter(|p| p.number.is_some()).eq(before.pages.iter()));
    assert_eq!(s.run("document.stats", &json!({})).unwrap(), stats);
    assert_eq!(s.run("page.lock", &json!({})).unwrap()["pages"], before.script_pages());
    let locked = s.script.paras.clone();
    s.run("cast.set", &json!({"perScene":true})).unwrap();
    let after = s.layout();
    assert_eq!(s.script.paras, locked);
    assert!(after.script_pages() > before.script_pages());
    assert_eq!(after.estimated_runtime_seconds(), before.estimated_runtime_seconds());
    assert_eq!(after.pages.iter().find(|p| p.number.is_some()).unwrap().label, "1");
    assert_eq!(after.pages.last().unwrap().label, "2");
    assert_eq!(after.pages.iter().find(|p| p.number == Some(2)).unwrap().label, "1A");
}

#[test]
fn introductions_are_reviewed_and_overrides_are_undoable() {
    let mut s = draft(Template::Feature);
    let intro = introduction(&s.script, "MIRA SEN");
    assert!(intro.capitalize && !intro.missing());
    assert_eq!((intro.age.as_str(), intro.description.as_str()), ("32", "a reporter"));
    assert!(introduction(&s.script, "Ravi").missing());
    assert!(introduction(&s.script, "IRA").mention.is_none());
    s.run("cast.capitalize", &json!({"name":"Mira Sen"})).unwrap();
    assert!(s.script.paras[1].text.starts_with("MIRA SEN (32)"));
    assert!(s.undo());
    assert!(s.script.paras[1].text.starts_with("Mira Sen"));
    s.run("cast.set", &json!({"front":"characters","setting":"Station","time":"1998"})).unwrap();
    assert!(cast_text(&mut s).contains("Station"));
    s.run("cast.credit", &json!({"name":"Ravi","include":false})).unwrap();
    assert!(!cast_text(&mut s).contains("RAVI"));
    assert!(s.undo());
    assert!(cast_text(&mut s).contains("RAVI"));
    s.run("settings.element", &json!({"element":"action","left":2.0})).unwrap();
    assert_eq!(s.run("template.current", &json!({})).unwrap()["id"], "feature");
    assert!(s.run("cast.set", &json!({"purpose":"junk"})).is_err());
    assert!(s.run("cast.credit", &json!({"name":"RAVI","credit":{"age":"x".repeat(500)}})).is_err());
}

#[test]
fn live_lists_silent_roles_renames_omissions_and_private_notes() {
    let mut s = draft(Template::TvMultiCamera);
    let scene = s.script.paras[0].scene_id.clone();
    let id = s.run("story.character", &json!({"scene":scene,"character":{"name":"Porter","secret":"PRIVATE"}})).unwrap()["id"].clone();
    assert!(cast_text(&mut s).contains("(MIRA SEN, PORTER)"));
    s.run("cast.credit", &json!({"name":"Porter","credit":{"actor":"Asha Das"}})).unwrap();
    s.run("story.character", &json!({"id":id,"character":{"name":"Guard","secret":"PRIVATE"}})).unwrap();
    s.run("cast.set", &json!({"purpose":"production","descriptions":true})).unwrap();
    let lines = cast_text(&mut s);
    assert!(lines.contains("(MIRA SEN, GUARD)") && lines.contains("ASHA DAS") && !lines.contains("PRIVATE"));
    let xml = scriptcraft_fdx::write(&s.script);
    assert!(xml.contains("Cast List") && !xml.contains("PRIVATE"));
    let restored = scriptcraft_fdx::parse(&xml).unwrap();
    assert_eq!(restored.scene_cast_line(0).as_deref(), Some("(MIRA SEN, GUARD)"));
    assert_eq!(restored.paras.len(), s.script.paras.len());
    for format in [Format::Docx, Format::Pdf] {
        let bytes = io::encode(&s.script, format).unwrap();
        let back = io::parse(&bytes, format).unwrap();
        assert!(!back.paras.iter().any(|p| p.text.contains("ASHA DAS") || p.text.contains("(MIRA SEN, GUARD)")));
        assert!(back.story.characters.values().any(|c| c.name == "GUARD" && c.credit.actor == "ASHA DAS"), "{format:?} {:?}", back.story.characters);
        assert!(back.story.scenes.values().any(|p| !p.silent.is_empty()));
    }
    s.run("scene.omit", &json!({"index":0})).unwrap();
    assert!(!cast_text(&mut s).contains("GUARD"));
}

#[test]
fn shared_credits_are_filtered_by_episode() {
    let mut s = draft(Template::TvSingleCamera);
    s.run("cast.set", &json!({"purpose":"production"})).unwrap();
    s.run("cast.credit", &json!({"name":"Ravi","credit":{"actor":"Alex"}})).unwrap();
    s.run("series.create", &json!({"title":"Station","episode":"Pilot"})).unwrap();
    s.run("series.addEpisode", &json!({"season":1,"title":"Next"})).unwrap();
    s.run("series.open", &json!({"code":"S01E02"})).unwrap();
    assert!(cast_text(&mut s).is_empty());
    s.script.paras.push(Para::new(Element::Character, "RAVI"));
    s.invalidate();
    assert_eq!(s.script.settings.cast.script_type, Some(Template::TvSingleCamera));
    let text = cast_text(&mut s);
    assert!(text.contains("ALEX") && !text.contains("MIRA SEN"));
    for new_page in [true, false] {
        let (_, layout) = crate::cmd::series::compile(&s.script, &json!({"season":1,"newPage":new_page})).unwrap();
        let pages: Vec<_> = layout.pages.iter().filter(|p| p.number.is_none()).collect();
        assert_eq!(pages.len(), 2);
        for page in &pages {
            assert!(page.lines.iter().any(|l| l.text.contains("ALEX")));
        }
        assert!(pages[0].lines.iter().any(|l| l.text.contains("MIRA SEN")));
        assert!(!pages[1].lines.iter().any(|l| l.text.contains("MIRA SEN")));
    }
}
