//! Frontmatter quoting.

use super::*;

/// Texts that must survive a serialize and parse cycle as title, tag and type.
#[rustfmt::skip]
const READ_BACK_TEXTS: &[&str] = &[
    "\"quoted\" start", "- minus", "@home", "*star", "&amp", "!bang", "%pct",
    "`tick", "|pipe", ">gt", "'single", "? q", ",comma", "-", "---", "null", "~",
    " lead", "trail ", "line one\nline two", "a:\n---\nb", "a\tb", "a\rb",
    "a\u{0085}b", "a\u{2028}b", "a\u{2029}b", "a\u{FEFF}b", "a\u{FFFE}b",
    "a\u{FFFF}b", "true", "123", "1e3", r"back\slash", r#"say: "hi" \n"#,
];

fn titled_doogat(title: &str, tags: &[&str], doogat_type: &str) -> crate::types::ParsedDoogat {
    crate::types::ParsedDoogat {
        meta: DoogatMeta {
            id: Some(DoogatId("20260301120000".into())),
            title: Some(title.into()),
            tags: tags.iter().map(|t| t.to_string()).collect(),
            doogat_type: Some(doogat_type.into()),
            ..Default::default()
        },
        body: "Body.".into(),
        sections: vec![],
        reference_section: String::new(),
        inline_fields: vec![],
        links: vec![],
        body_tags: vec![],
        checkboxes: vec![],
        path: "test.md".into(),
        updated_at: None,
    }
}

fn read_back(serialized: &str) -> Result<DoogatMeta> {
    let zones = split_zones(serialized)?;
    parse_frontmatter(&zones.raw_frontmatter, "test.md")
}

#[test]
fn titles_tags_and_types_read_back_unchanged() {
    let mut failures = Vec::new();
    for &text in READ_BACK_TEXTS {
        let serialized = serialize(&titled_doogat(text, &[text, "second"], text));
        match read_back(&serialized) {
            Ok(meta) => {
                let same = meta.title.as_deref() == Some(text)
                    && meta.tags == [text, "second"]
                    && meta.doogat_type.as_deref() == Some(text);
                if !same {
                    failures.push(format!(
                        "{text:?}: title {:?}, tags {:?}, type {:?}",
                        meta.title, meta.tags, meta.doogat_type
                    ));
                }
            }
            Err(e) => failures.push(format!("{text:?}: parse error: {e}")),
        }
    }
    assert!(
        failures.is_empty(),
        "changed on read-back:\n{}",
        failures.join("\n")
    );
}

#[test]
fn titles_tags_and_types_that_yaml_reads_as_text_stay_unquoted() {
    let serialized = serialize(&titled_doogat("true", &["123", "2026-01-01"], "1e3"));

    for line in [
        "title: true\n",
        "tags:\n  - 123\n  - 2026-01-01\n",
        "type: 1e3\n",
    ] {
        assert!(serialized.contains(line), "missing {line:?}: {serialized}");
    }
}

#[test]
fn titles_tags_and_types_escape_only_what_the_quoted_form_requires() {
    assert_eq!(yaml_quote("q\"b\\n\nr\rt\t"), r#""q\"b\\n\nr\rt\t""#);
    assert_eq!(
        yaml_quote("é\u{1}\u{85}\u{2028}\u{2029}\u{FEFF}\u{FFFE}\u{FFFF}"),
        r#""é\u0001\u0085\u2028\u2029\uFEFF\uFFFE\uFFFF""#
    );
    assert_eq!(yaml_quote("a#b"), "\"a#b\"");
    assert_eq!(yaml_quote("a-b"), "a-b");
    assert_eq!(yaml_quote("null"), "\"null\"");
    assert_eq!(yaml_quote("nullable"), "nullable");
}

#[test]
fn titles_tags_and_types_that_are_empty_keep_bare_title_and_type_lines() {
    let serialized = serialize(&titled_doogat("", &["", "kept"], ""));

    assert!(serialized.contains("\ntitle: \n"), "{serialized}");
    assert!(serialized.contains("\ntype: \n"), "{serialized}");
    assert!(
        serialized.contains("tags:\n  - \"\"\n  - kept\n"),
        "{serialized}"
    );
    let meta = read_back(&serialized).expect("empty title and type must parse");
    assert_eq!(meta.title, None);
    assert_eq!(meta.doogat_type, None);
    assert_eq!(yaml_quote(""), "\"\"");
}
