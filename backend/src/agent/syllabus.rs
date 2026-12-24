use crate::api::{
    error::AppError,
    extractor::AuthSession,
    handlers::syllabus::{MAX_FILE, syllabus_handler},
};
use crate::state::Session;
use quick_xml::{Reader, events::Event};
use std::{
    collections::BTreeSet,
    io::{Cursor, Read},
    sync::Arc,
};

const MAX_XML: u64 = 12 * 1024 * 1024;

pub async fn read(session: Arc<Session>, course_id: String) -> Result<String, AppError> {
    let response = syllabus_handler(AuthSession(session), axum::extract::Path(course_id)).await?;
    let bytes = axum::body::to_bytes(response.into_body(), MAX_FILE)
        .await
        .map_err(|_| AppError::bad_request("大纲下载不完整或超过 32 MB"))?;
    tokio::task::spawn_blocking(move || extract(&bytes))
        .await?
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| {
            AppError::bad_request("无法提取大纲文字，可能是扫描件，请在 CourSys 查看原文")
        })
}

fn extract(bytes: &[u8]) -> Option<String> {
    if bytes.starts_with(b"%PDF-") {
        let doc = lopdf::Document::load_mem(bytes).ok()?;
        let pages: Vec<_> = doc.get_pages().into_keys().collect();
        if pages.len() > 250 {
            return None;
        }
        doc.extract_text_with_limit(&pages, MAX_XML as usize).ok()
    } else if docboss_doc::is_doc(bytes) {
        let doc = docboss_doc::read(bytes).ok()?;
        Some(docboss_output::to_text(&doc, &Default::default()))
    } else if bytes.starts_with(b"PK\x03\x04") {
        // Only the main document, never hyperlinks, macros, attachments or external parts.
        let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).ok()?;
        if archive.len() > 4096 {
            return None;
        }
        let member = archive.by_name("word/document.xml").ok()?;
        if member.size() > MAX_XML {
            return None;
        }
        let mut xml = Vec::new();
        if member.take(MAX_XML + 1).read_to_end(&mut xml).ok()? as u64 > MAX_XML {
            return None;
        }
        docx(&xml)
    } else {
        None
    }
}

fn docx(xml: &[u8]) -> Option<String> {
    let mut reader = Reader::from_reader(xml);
    let mut text = String::new();
    let mut visible = false;
    loop {
        match reader.read_event().ok()? {
            Event::Start(tag) if tag.local_name().as_ref() == b"t" => visible = true,
            Event::End(tag) => match tag.local_name().as_ref() {
                b"t" => visible = false,
                b"p" => text.push('\n'),
                _ => {}
            },
            Event::Empty(tag) => match tag.local_name().as_ref() {
                b"br" | b"cr" => text.push('\n'),
                b"tab" => text.push('\t'),
                // Older Word templates store the selected box in a symbol run.
                b"sym" => {
                    if let Some(code) = tag
                        .attributes()
                        .flatten()
                        .find(|a| a.key.local_name().as_ref() == b"char")
                        .and_then(|a| {
                            u32::from_str_radix(std::str::from_utf8(&a.value).ok()?, 16).ok()
                        })
                        .and_then(char::from_u32)
                    {
                        text.push(code);
                    }
                }
                _ => {}
            },
            Event::Text(t) if visible => text.push_str(&t.decode().ok()?),
            Event::GeneralRef(r) if visible => {
                if let Some(c) = r.resolve_char_ref().ok()? {
                    text.push(c);
                } else {
                    text.push_str(quick_xml::escape::resolve_predefined_entity(
                        &r.decode().ok()?,
                    )?);
                }
            }
            Event::DocType(_) => return None,
            Event::Eof => return Some(text),
            _ => {}
        }
    }
}

// Most TIS templates print *both* answers. Only an actual check mark or a
// single explicit value in the grading field identifies the grading system.
pub(super) fn grading(text: &str) -> serde_json::Value {
    use regex::Regex;
    use std::sync::LazyLock;
    use unicode_normalization::UnicodeNormalization;

    static HEADER: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
        r"(?i)(?:[计记]分(?:方式|制[度]?|方法)|成绩(?:记载|评定|记录)方式|gradingsystem|gradingscheme|gradingtype)+"
    ).unwrap()
    });
    static CHOICE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
        r"(?i)([☑☐√✓✔■☒□▢]*(?:[ab][.、):]?)?[☑☐√✓✔■☒□▢]*)(?:(?P<letter>(?:十三|13)(?:级|等)(?:等级|记分|计分|评分)?制?(?:lettergrad(?:ing|es?))?|lettergrad(?:ing|es?))|(?P<pass>(?:二|两|2)级(?:等级|记分|计分|评分)?制?|通过/不通过|合格/不合格|pass(?:/|or|-)fail|p/f))"
    ).unwrap()
    });

    let normalized = text
        .nfkc()
        .filter(|c| !c.is_whitespace())
        .map(|c| match c {
            '\u{f052}' | '\u{f0fe}' | '\u{f0fc}' => '☑',
            '\u{f06f}' | '\u{f0a8}' => '☐',
            other => other,
        })
        .collect::<String>();
    let mut found = None;
    let mut evidence = None;
    for heading in HEADER.find_iter(&normalized) {
        // A "记分制" inside e.g. "二级记分制" is part of an option.
        if normalized[..heading.start()].ends_with('级') {
            continue;
        }
        let field = normalized[heading.end()..]
            .chars()
            .take(160)
            .collect::<String>();
        // Some PDF fonts decode paired Wingdings checkboxes as a literal R/o.
        let field = if field.contains("RA.") && field.contains("oB.") {
            field.replace("RA.", "☑A.").replace("oB.", "☐B.")
        } else if field.contains("oA.") && field.contains("RB.") {
            field.replace("oA.", "☐A.").replace("RB.", "☑B.")
        } else {
            field
        };
        let field = [
            "课程审批",
            "教材及",
            "以上课程信息",
            "REVIEWANDAPPROVAL",
            "Textbook",
        ]
        .into_iter()
        .fold(field.as_str(), |s, end| {
            s.split_once(end).map_or(s, |p| p.0)
        });
        let mut checked = BTreeSet::new();
        let mut printed = BTreeSet::new();
        let mut boxes = false;
        for m in CHOICE.captures_iter(field) {
            let kind = if m.name("letter").is_some() {
                "letter"
            } else {
                "pass_fail"
            };
            printed.insert(kind);
            let prefix = &m[1];
            if prefix.contains(['☑', '√', '✓', '✔', '■', '☒']) {
                checked.insert(kind);
            }
            boxes |= prefix.contains(['☐', '□', '▢']);
        }
        let value = if checked.is_empty() && !boxes {
            printed
        } else {
            checked
        };
        if value.len() > 1 {
            return serde_json::json!({"system":"unknown","evidence":field});
        }
        if let Some(&kind) = value.first() {
            if found.is_some_and(|other| other != kind) {
                return serde_json::json!({"system":"unknown","conflict":true});
            }
            found = Some(kind);
            evidence = Some(field.to_owned());
        } else if evidence.is_none() && !field.is_empty() {
            evidence = Some(field.to_owned());
        }
    }
    serde_json::json!({"system":found.unwrap_or("unknown"),"evidence":evidence})
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    #[test]
    fn grading_uses_checked_option_or_explicit_value_not_the_template() {
        let field = |a: &str, b: &str| {
            format!(
                "记 分 方 式  GRADING SYSTEM {a} A. 十三级等级制 Letter Grading {b} B. 二级记分制（通过 / 不通过） Pass/Fail Grading 课程审批"
            )
        };
        for mark in ["\u{f052}", "\u{f0fe}", "\u{f06f} √", "✓"] {
            assert_eq!(grading(&field(mark, "\u{f06f}"))["system"], "letter");
        }
        assert_eq!(
            grading(&field("B \u{f06f}", "\u{f0fe}"))["system"],
            "pass_fail"
        );
        assert_eq!(grading(&field("R", "o"))["system"], "letter");
        assert_eq!(grading(&field("o", "R"))["system"], "pass_fail");
        for (a, b) in [("□", "□"), ("✓", "☑"), ("", ""), ("o", "o")] {
            assert_eq!(grading(&field(a, b))["system"], "unknown");
        }
        for invalid in [
            "记分方式 GRADING SYSTEM 课程审批",
            "二级记分制",
            "记分方式 ☐ A. 十三级等级制",
            "10% 出勤 90% 期末",
        ] {
            assert_eq!(grading(invalid)["system"], "unknown");
        }
        assert_eq!(
            grading("记分方式 grading system 十三级等级制 Letter Grading")["system"],
            "letter"
        );
        assert_eq!(grading("计分方式：二级制")["system"], "pass_fail");
        assert_eq!(grading("成绩记载方式：13级制")["system"], "letter");
        assert_eq!(grading("Grading System: Pass/Fail")["system"], "pass_fail");
    }

    #[test]
    fn extracts_only_word_text_and_preserves_unicode_and_entities() {
        let mut buf = Cursor::new(Vec::new());
        let mut zip = zip::ZipWriter::new(&mut buf);
        zip.start_file(
            "word/document.xml",
            zip::write::SimpleFileOptions::default(),
        )
        .unwrap();
        zip.write_all("<w:document><w:p><w:instrText>ignored</w:instrText><w:t>期末 &amp; 作业</w:t><w:br/><w:t>40&#37;</w:t></w:p></w:document>".as_bytes()).unwrap();
        zip.finish().unwrap();
        assert_eq!(extract(buf.get_ref()).unwrap(), "期末 & 作业\n40%\n");
        let checked = docx(r#"<w:p><w:t>记分方式</w:t><w:sym w:font="Wingdings" w:char="F0FE"/><w:t>A.十三级制</w:t><w:sym w:char="F06F"/><w:t>B.二级制</w:t></w:p>"#.as_bytes()).unwrap();
        assert_eq!(grading(&checked)["system"], "letter");
        assert!(extract(b"PK\x03\x04").is_none());
        assert!(extract(b"%PDF-unknown").is_none());
    }
}
