//! Editable Word screenplays. Word wraps and paginates the styled paragraphs itself.

use craft_zip::{Compression, Writer};
use quick_xml::escape::escape;
use scriptcraft_doc::{Align, Element, Para, Script, Style};

const W: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
const MAX_XML: usize = 64 << 20;
const MARGIN: i32 = 1440; // one inch, in twips
const LINE: i32 = 240; // twelve points

const CONTENT_TYPES: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
<Default Extension="xml" ContentType="application/xml"/>
<Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/>
<Override PartName="/word/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml"/>
</Types>"#;

const PACKAGE_RELS: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/>
</Relationships>"#;

const DOCUMENT_RELS: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/>
</Relationships>"#;

fn twips(inches: f32) -> i32 {
    (inches * 1440.0).round() as i32
}

fn alignment(align: Align) -> &'static str {
    match align {
        Align::Left => "left",
        Align::Center => "center",
        Align::Right => "right",
    }
}

fn styles(script: &Script, page_width: i32) -> String {
    let mut xml = format!(r#"<?xml version="1.0" encoding="UTF-8"?><w:styles xmlns:w="{W}">"#);
    xml.push_str(
        r#"<w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/><w:qFormat/>
<w:pPr><w:spacing w:before="0" w:after="0" w:line="240" w:lineRule="exact"/></w:pPr>
<w:rPr><w:rFonts w:ascii="Courier New" w:hAnsi="Courier New" w:eastAsia="Courier New" w:cs="Courier New"/><w:sz w:val="24"/><w:szCs w:val="24"/></w:rPr>
</w:style>"#,
    );
    for element in Element::ALL {
        let f = script.settings.elements.get(element).sanitized();
        let left = twips(f.left).min(page_width - 720) - MARGIN;
        let right = page_width - MARGIN - twips(f.right).min(page_width);
        xml.push_str(&format!(
            r#"<w:style w:type="paragraph" w:styleId="{}"><w:name w:val="{}"/><w:basedOn w:val="Normal"/><w:next w:val="{}"/><w:qFormat/><w:pPr>"#,
            element.id(),
            element.name(),
            f.enter.id()
        ));
        if matches!(element, Element::SceneHeading | Element::Character | Element::Parenthetical) {
            xml.push_str("<w:keepNext/>");
        }
        if f.new_page {
            xml.push_str("<w:pageBreakBefore/>");
        }
        xml.push_str(&format!(
            r#"<w:spacing w:before="{}" w:after="0" w:line="{}" w:lineRule="exact"/><w:ind w:left="{left}" w:right="{right}"/><w:jc w:val="{}"/></w:pPr>"#,
            i32::from(f.before) * LINE,
            i32::from(f.spacing) * LINE,
            alignment(f.align)
        ));
        if f.uppercase {
            xml.push_str("<w:rPr><w:caps/></w:rPr>");
        }
        xml.push_str("</w:style>");
    }
    for style in ["StoryCraftCastPage", "StoryCraftSceneCast"] {
        xml.push_str(&format!(r#"<w:style w:type="paragraph" w:styleId="{style}"><w:name w:val="{style}"/><w:basedOn w:val="Normal"/></w:style>"#));
    }
    xml.push_str("</w:styles>");
    xml
}

fn run(xml: &mut String, text: &str, style: Style) {
    // XML 1.0 excludes these characters even if they made it through document sanitation.
    let clean: String = text.chars().filter(|&c| c >= ' ' && !matches!(c, '\u{fffe}' | '\u{ffff}')).collect();
    xml.push_str("<w:r>");
    if !style.is_plain() {
        xml.push_str("<w:rPr>");
        if style.bold {
            xml.push_str("<w:b/>");
        }
        if style.italic {
            xml.push_str("<w:i/>");
        }
        if style.underline {
            xml.push_str(r#"<w:u w:val="single"/>"#);
        }
        xml.push_str("</w:rPr>");
    }
    xml.push_str(r#"<w:t xml:space="preserve">"#);
    xml.push_str(&escape(&clean));
    xml.push_str("</w:t></w:r>");
}

fn paragraph(xml: &mut String, p: &Para, in_column: bool, scene_numbers: bool) {
    xml.push_str(&format!(r#"<w:p><w:pPr><w:pStyle w:val="{}"/>"#, p.element.id()));
    if in_column {
        // These are the offsets within each column used by the screenplay layout.
        let (left, right) = match p.element {
            Element::Character => (1296, 0),
            Element::Parenthetical => (576, 432),
            _ => (0, 0),
        };
        xml.push_str(&format!(r#"<w:pageBreakBefore w:val="0"/><w:ind w:left="{left}" w:right="{right}"/><w:jc w:val="left"/>"#));
    }
    xml.push_str("</w:pPr>");
    if p.element == Element::SceneHeading {
        if scene_numbers && let Some(n) = &p.scene_number {
            run(xml, &format!("{n}  "), Style::PLAIN);
        }
        if p.omitted {
            run(xml, "OMITTED", Style::PLAIN);
            xml.push_str("</w:p>");
            return;
        }
    }
    for (text, style) in p.runs() {
        run(xml, text, style);
    }
    xml.push_str("</w:p>");
}

fn dialogue_end(paras: &[Para], start: usize) -> usize {
    let mut end = start + 1;
    while paras.get(end).is_some_and(|p| matches!(p.element, Element::Parenthetical | Element::Dialogue)) {
        end += 1;
    }
    end
}

fn dual_dialogue(xml: &mut String, left: &[Para], right: &[Para]) -> Result<(), String> {
    // 2.8-inch columns separated by a 0.3-inch gap, as in the screenplay layout.
    xml.push_str(r#"<w:tbl><w:tblPr><w:tblW w:w="8496" w:type="dxa"/><w:tblInd w:w="720" w:type="dxa"/>
<w:tblBorders><w:top w:val="nil"/><w:left w:val="nil"/><w:bottom w:val="nil"/><w:right w:val="nil"/><w:insideH w:val="nil"/><w:insideV w:val="nil"/></w:tblBorders>
<w:tblLayout w:type="fixed"/><w:tblCellMar><w:top w:w="0" w:type="dxa"/><w:left w:w="0" w:type="dxa"/><w:bottom w:w="0" w:type="dxa"/><w:right w:w="0" w:type="dxa"/></w:tblCellMar></w:tblPr>
<w:tblGrid><w:gridCol w:w="4464"/><w:gridCol w:w="4032"/></w:tblGrid><w:tr>"#);
    for (paras, width, gap) in [(left, 4464, 432), (right, 4032, 0)] {
        xml.push_str(&format!(r#"<w:tc><w:tcPr><w:tcW w:w="{width}" w:type="dxa"/><w:tcMar><w:right w:w="{gap}" w:type="dxa"/></w:tcMar></w:tcPr>"#));
        for p in paras {
            paragraph(xml, p, true, false);
            check_size(xml)?;
        }
        xml.push_str("</w:tc>");
    }
    xml.push_str("</w:tr></w:tbl>");
    Ok(())
}

fn title_page(xml: &mut String, script: &Script) -> Result<(), String> {
    if !script.settings.title_page || script.title.is_empty() {
        return Ok(());
    }
    let fields;
    let lines = if script.title.is_free_form() {
        &script.title.lines
    } else {
        fields = script.title.field_lines().into_iter().map(|(line, _)| line).collect();
        &fields
    };
    for (i, line) in lines.iter().enumerate() {
        xml.push_str(&format!(r#"<w:p><w:pPr><w:jc w:val="{}"/></w:pPr>"#, alignment(line.align)));
        run(xml, &line.text, line.style);
        if i + 1 == lines.len() {
            xml.push_str(r#"<w:r><w:br w:type="page"/></w:r>"#);
        }
        xml.push_str("</w:p>");
        check_size(xml)?;
    }
    Ok(())
}

fn check_size(xml: &str) -> Result<(), String> {
    if xml.len() > MAX_XML { Err("Word document exceeds the export size limit".into()) } else { Ok(()) }
}

fn cast_pages(xml: &mut String, script: &Script) -> Result<(), String> {
    use scriptcraft_geom::{LINE_H, TOP};
    let pages = scriptcraft_layout::cast_pages(script);
    for (i, page) in pages.iter().enumerate() {
        let mut next = TOP;
        for (j, line) in page.lines.iter().enumerate() {
            let before = ((line.y - next) * 20.).round().max(0.) as i32;
            let left = (line.x * 20.).round() as i32 - MARGIN;
            xml.push_str(&format!(
                r#"<w:p><w:pPr><w:pStyle w:val="StoryCraftCastPage"/><w:spacing w:before="{before}"/><w:ind w:left="{left}"/></w:pPr>"#
            ));
            run(xml, &line.text, Style::PLAIN);
            if j + 1 == page.lines.len()
                && (i + 1 < pages.len() || !script.paras.first().is_some_and(|p| script.settings.elements.get(p.element).new_page))
            {
                xml.push_str(r#"<w:r><w:br w:type="page"/></w:r>"#);
            }
            xml.push_str("</w:p>");
            next = line.y + LINE_H;
            check_size(xml)?;
        }
    }
    Ok(())
}

pub(crate) fn encode(script: &Script) -> Result<Vec<u8>, String> {
    let paper = script.settings.page.paper;
    let (width, height) = ((paper.width_pt() * 20.0).round() as i32, (paper.height_pt() * 20.0).round() as i32);
    let mut xml = format!(r#"<?xml version="1.0" encoding="UTF-8"?><w:document xmlns:w="{W}"><w:body>"#);
    title_page(&mut xml, script)?;
    cast_pages(&mut xml, script)?;
    let paras = &script.paras;
    let mut i = 0;
    while let Some(p) = paras.get(i) {
        if p.element == Element::Character {
            let end = dialogue_end(paras, i);
            if paras.get(end).is_some_and(|p| p.element == Element::Character && p.dual) {
                let next = dialogue_end(paras, end);
                if let (Some(left), Some(right)) = (paras.get(i..end), paras.get(end..next)) {
                    dual_dialogue(&mut xml, left, right)?;
                    i = next;
                    continue;
                }
            }
        }
        paragraph(&mut xml, p, false, script.settings.show_scene_numbers);
        if p.element == Element::SceneHeading
            && let Some(names) = script.scene_cast_line(i)
        {
            let format = script.settings.elements.get(Element::SceneHeading).sanitized();
            let left = twips(format.left) - MARGIN;
            let right = width - MARGIN - twips(format.right);
            xml.push_str(&format!(
                r#"<w:p><w:pPr><w:pStyle w:val="StoryCraftSceneCast"/><w:keepNext/><w:ind w:left="{left}" w:right="{right}"/></w:pPr>"#
            ));
            run(&mut xml, &names, Style::PLAIN);
            xml.push_str("</w:p>");
        }
        i += 1;
        if p.element == Element::SceneHeading && p.omitted {
            while paras.get(i).is_some_and(|p| p.element != Element::SceneHeading) {
                i += 1;
            }
        }
        check_size(&xml)?;
    }
    xml.push_str(&format!(
        r#"<w:sectPr><w:pgSz w:w="{width}" w:h="{height}"/><w:pgMar w:top="{MARGIN}" w:right="{MARGIN}" w:bottom="{MARGIN}" w:left="{MARGIN}" w:header="720" w:footer="720" w:gutter="0"/></w:sectPr></w:body></w:document>"#
    ));
    let styles = styles(script, width);
    let mut writer = Writer::new();
    for (path, data) in [
        ("[Content_Types].xml", CONTENT_TYPES),
        ("_rels/.rels", PACKAGE_RELS),
        ("word/_rels/document.xml.rels", DOCUMENT_RELS),
        ("word/document.xml", xml.as_str()),
        ("word/styles.xml", styles.as_str()),
    ] {
        writer.add(path, data.as_bytes(), Compression::Deflated).map_err(|e| e.to_string())?;
    }
    writer.finish().map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Session, io};
    use craft_zip::{Archive, Limits};
    use scriptcraft_doc::{Paper, Span};
    use serde_json::json;

    fn part(bytes: &[u8], path: &str) -> String {
        let mut zip = Archive::open(bytes, Limits { max_entries: 16, max_total_bytes: MAX_XML as u64 }).unwrap();
        String::from_utf8(zip.read(path, MAX_XML as u64).unwrap().unwrap()).unwrap()
    }

    #[test]
    fn editable_screenplay_package_and_export_commands() {
        let mut script = Script::new();
        script.title.title = "A title & a name".into();
        script.settings.page.paper = Paper::A4;
        script.settings.title_page = false;
        script.paras = Element::ALL.into_iter().map(|e| Para::new(e, e.name())).collect();
        script.paras[4].text = "Café <&>  hello".into();
        script.paras[4].spans = vec![Span { start: 0, end: 5, style: Style { bold: true, italic: true, underline: true } }];
        let mut format = script.settings.elements.get(Element::Dialogue);
        format.left = 2.0;
        format.spacing = 2;
        script.settings.elements.set(Element::Dialogue, format);
        let mut session = Session::new(script);
        session.path = Some("Draft.storycraft".into());
        session.dirty = true;
        let original = session.script.clone();
        let exported = session.run("document.export", &json!({"format": "docx"})).unwrap();
        assert_eq!(exported["name"], "Draft.docx");
        let bytes = crate::b64::decode(exported["data"].as_str().unwrap()).unwrap();
        let document = part(&bytes, "word/document.xml");
        let styles = part(&bytes, "word/styles.xml");
        assert!(!document.contains("A title"));
        assert!(document.contains(r#"<w:b/><w:i/><w:u w:val="single"/>"#));
        assert!(document.contains("Café"));
        assert!(document.contains("&lt;&amp;&gt;  hello"));
        assert!(document.contains(r#"w:w="11906" w:h="16838""#));
        for element in Element::ALL {
            assert!(styles.contains(&format!(r#"w:styleId="{}""#, element.id())));
            assert!(document.contains(&format!(r#"<w:pStyle w:val="{}"/>"#, element.id())));
        }
        let dialogue = styles.split(r#"w:styleId="dialogue""#).nth(1).unwrap().split("</w:style>").next().unwrap();
        assert!(dialogue.contains(r#"w:left="1440""#));
        assert!(dialogue.contains(r#"w:line="480""#));
        // The importer understands these styles and Unicode runs.
        let imported = io::parse(&bytes, io::Format::Docx).unwrap();
        assert!(
            imported.paras.iter().any(|p| p.element == Element::Dialogue && p.text.contains("Café") && p.spans.first().is_some_and(|s| s.style.bold))
        );
        #[cfg(not(target_arch = "wasm32"))]
        {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("Draft.docx");
            session.run("file.exportDocx", &json!({"path": path})).unwrap();
            assert_eq!(part(&std::fs::read(&path).unwrap(), "word/document.xml"), document);
            assert!(session.run("file.exportDocx", &json!({"path": dir.path().join("draft.pdf")})).is_err());
            assert!(session.run("file.saveAs", &json!({"path": path})).is_err());
        }
        assert_eq!(session.path.as_deref(), Some(std::path::Path::new("Draft.storycraft")));
        assert!(session.dirty);
        assert_eq!(session.script, original);
    }

    #[test]
    fn dual_dialogue_title_and_omitted_scene() {
        let mut script = Script::new();
        script.title.title = "Title & author".into();
        script.settings.show_scene_numbers = true;
        script.paras = vec![
            Para::new(Element::SceneHeading, "INT. ROOM - DAY"),
            Para::new(Element::Character, "MAYA"),
            Para::new(Element::Dialogue, "Don't move!"),
            Para::new(Element::Character, "JACK"),
            Para::new(Element::Parenthetical, "(shouting)"),
            Para::new(Element::Dialogue, "Get down!"),
            Para::new(Element::SceneHeading, "SECRET HEADING"),
            Para::new(Element::Action, "UNUSED SCENE"),
            Para::new(Element::SceneHeading, "EXT. ROAD - DAY"),
        ];
        script.paras[3].dual = true;
        script.paras[6].omitted = true;
        script.paras[6].scene_number = Some("2A".into());
        let data = encode(&script).unwrap();
        let xml = part(&data, "word/document.xml");
        assert!(xml.contains("Title &amp; author"));
        assert!(xml.contains(r#"<w:br w:type="page"/>"#));
        let table = xml.split("<w:tbl>").nth(1).unwrap().split("</w:tbl>").next().unwrap();
        let (left, right) = table.split_once("</w:tc>").unwrap();
        assert!(left.contains("MAYA") && left.contains("move!"));
        assert!(right.contains("JACK") && right.contains("(shouting)") && right.contains("Get down!"));
        assert_eq!(table.matches("<w:tc>").count(), 2);
        assert!(xml.contains("2A  ") && xml.contains("OMITTED") && xml.contains("EXT. ROAD - DAY"));
        assert!(!xml.contains("SECRET HEADING") && !xml.contains("UNUSED SCENE"));
    }
}
