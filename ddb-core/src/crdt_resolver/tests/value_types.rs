//! Value types across a frontmatter merge.

use super::merge_frontmatter;
use automerge::ReadDoc;
use serde_yaml::Value;

fn yaml(text: &str) -> Value {
    serde_yaml::from_str(text).unwrap_or_else(|e| panic!("invalid YAML: {e}\n{text}"))
}

/// Merge with the two edits in both roles, so neither side is favoured.
fn merge_both_ways(ancestor: &str, a: &str, b: &str) -> [Value; 2] {
    [(a, b), (b, a)].map(|(ours, theirs)| {
        let (merged, _) = merge_frontmatter(ancestor, ours, theirs).unwrap();
        yaml(&merged)
    })
}

#[test]
fn merge_keeps_both_edits_when_the_title_needs_quotes() {
    // `-minus` is the near miss: it is plain text without quotes.
    for title in ["- minus", "key: value", "-minus"] {
        let doc = |status: &str, owner: &str| {
            format!("title: \"{title}\"\nstatus: {status}\nowner: {owner}")
        };
        let merges = merge_both_ways(
            &doc("open", "nobody"),
            &doc("closed", "nobody"),
            &doc("open", "alice"),
        );
        for merged in merges {
            assert_eq!(merged, yaml(&doc("closed", "alice")));
            assert_eq!(merged["title"], Value::from(title));
        }
    }

    // The same title without quotes is not YAML: the merge must say so,
    // whichever input holds it.
    let valid = "title: \"- minus\"";
    let invalid = "title: - minus";
    assert!(merge_frontmatter(valid, invalid, valid).is_err(), "ours");
    assert!(merge_frontmatter(valid, valid, invalid).is_err(), "theirs");
    assert!(
        merge_frontmatter(invalid, valid, valid).is_err(),
        "ancestor"
    );
}

#[test]
fn merge_keeps_null_and_number_types() {
    let ancestor = "title: Base\ndue: null\ncount: 42\nratio: 1.5\nrank: 7";
    let retitled = "title: Edited\ndue: null\ncount: 42\nratio: 1.5\nrank: 7";

    // The fields after the title: number edited, null set, number cleared,
    // null and number removed.
    for fields in [
        "due: null\ncount: 42\nratio: 1.5\nrank: 8",
        "due: 5\ncount: 42\nratio: 1.5\nrank: 7",
        "due: null\ncount: null\nratio: 1.5\nrank: 7",
        "ratio: 1.5\nrank: 7",
    ] {
        let edited = format!("title: Base\n{fields}");
        let expected = yaml(&format!("title: Edited\n{fields}"));
        for merged in merge_both_ways(ancestor, retitled, &edited) {
            assert_eq!(merged, expected);
        }
    }
}

#[test]
fn merge_keeps_types_of_fields_the_ancestor_lacks() {
    let added = "extra: 5\nextra_text: \"5\"\nnone: null\ncols: [{name: a}]";
    let ours = format!("title: Base\n{added}");
    let theirs = "title: Base\nowner: alice";
    let expected = yaml(&format!("title: Base\nowner: alice\n{added}"));

    for ancestor in ["title: Base", ""] {
        for merged in merge_both_ways(ancestor, &ours, theirs) {
            assert_eq!(merged, expected, "ancestor {ancestor:?}");
        }
    }
}

#[test]
fn merge_converges_when_both_sides_change_a_typed_field() {
    // The second pair differs only in type.
    for (a, b) in [("43", "44"), ("43", "\"43\"")] {
        let doc = |count: &str| format!("title: Base\ncount: {count}");
        let merges = merge_both_ways(&doc("42"), &doc(a), &doc(b));

        assert_eq!(merges[0], merges[1], "{a} against {b}");
        assert!(
            [yaml(&doc(a)), yaml(&doc(b))].contains(&merges[0]),
            "{a} against {b} gave {:?}",
            merges[0]
        );
    }
}

fn typedef_doc(version: u32, owner: &str) -> String {
    format!(
        r#"title: "null"
type: typedef
version: {version}
owner: {owner}
columns:
  - name: email
    required: true
    default: null
  - name: "123"
    required: false
    max: 123
unique_together:
  - [email, region]
  - [region, "123"]
attachments:
  - name: a.png
    size: 10
  - name: b.png
    size: 20
settings: {{theme: dark, size: 3, code: "3"}}
code: "123"
flag: true
flag_text: "true"
nothing: null
tilde: "~"
mixed: [123, "123"]
nul_text: "\0yaml:null""#
    )
}

/// Change the last item of every list, and one value of the mapping.
fn edit_nested_fields(doc: &str) -> String {
    [
        ("max: 123", "max: 124"),
        (r#"[region, "123"]"#, r#"[region, "124"]"#),
        ("size: 20", "size: 21"),
        ("size: 3,", "size: 4,"),
        (r#"[123, "123"]"#, r#"[123, "123", "124"]"#),
    ]
    .iter()
    .fold(doc.to_string(), |text, (from, to)| {
        assert_eq!(text.matches(from).count(), 1, "fixture lacks {from}");
        text.replace(from, to)
    })
}

#[test]
fn merge_keeps_nested_structures_and_the_text_null() {
    let ancestor = typedef_doc(1, "nobody");
    let new_owner = typedef_doc(1, "alice");

    for merged in merge_both_ways(&ancestor, &typedef_doc(2, "nobody"), &new_owner) {
        assert_eq!(merged["title"], Value::from("null"));
        assert_eq!(merged["code"], Value::from("123"));
        assert_eq!(merged["mixed"][0], Value::from(123));
        assert_eq!(merged["mixed"][1], Value::from("123"));
        assert_eq!(merged["nul_text"], Value::from("\0yaml:null"));
        // Every other value, and nothing dropped or added.
        assert_eq!(merged, yaml(&typedef_doc(2, "alice")));
    }

    // An edit inside the nested fields survives an edit on the other side.
    let expected = yaml(&edit_nested_fields(&new_owner));
    for merged in merge_both_ways(&ancestor, &edit_nested_fields(&ancestor), &new_owner) {
        assert_eq!(merged, expected);
    }
}

#[test]
fn merge_returns_bytes_that_hold_the_merged_fields() {
    let ancestor = "title: Base\ncount: 42\ndue: null\nrank: 7";
    let ours = "title: Edited\ncount: 42\ndue: null"; // removed rank
    let theirs = "title: Base\ncount: 42\ndue: null\nrank: 7\nextra: 5";

    let (_, bytes) = merge_frontmatter(ancestor, ours, theirs).unwrap();
    let doc = automerge::AutoCommit::load(&bytes).unwrap();
    let (value, map) = doc.get(automerge::ROOT, "frontmatter").unwrap().unwrap();
    assert!(matches!(
        value,
        automerge::Value::Object(automerge::ObjType::Map)
    ));

    let mut keys: Vec<String> = doc.keys(&map).collect();
    keys.sort();
    assert_eq!(keys, ["count", "due", "extra", "title"]);
}

#[test]
fn merge_ignores_quoting_in_text_fields() {
    for key in ["title", "id", "date", "type"] {
        let ancestor = format!("{key}: \"123\"\ncode: 123\ntags:\n  - \"7\"\n  - keep");
        // Quoting only in the text fields, but a real type change in `code`.
        let requoted = format!("{key}: 123\ncode: \"123\"\ntags:\n  - 7\n  - keep");
        // `70` is a new tag that only shares a prefix with `7`.
        let edited = format!("{key}: Renamed\ncode: 123\ntags:\n  - \"7\"\n  - keep\n  - \"70\"");

        for merged in merge_both_ways(&ancestor, &requoted, &edited) {
            assert_eq!(merged[key], Value::from("Renamed"), "{key}");
            assert_eq!(merged["code"], Value::from("123"));

            // A tag reads as text whatever its quoting, so compare the text.
            let mut tags: Vec<String> = merged["tags"]
                .as_sequence()
                .unwrap()
                .iter()
                .map(|tag| match tag {
                    Value::Number(n) => n.to_string(),
                    other => other.as_str().unwrap().to_string(),
                })
                .collect();
            tags.sort();
            assert_eq!(tags, ["7", "70", "keep"]);
        }
    }
}

/// The text fields, read with a typed target so that `1.10` stays visible.
#[derive(Debug, serde::Deserialize)]
struct TextFields {
    id: String,
    title: String,
    date: String,
    r#type: String,
    tags: Vec<String>,
}

fn text_fields_both_ways(ancestor: &str, a: &str, b: &str) -> [TextFields; 2] {
    [(a, b), (b, a)].map(|(ours, theirs)| {
        let (merged, _) = merge_frontmatter(ancestor, ours, theirs).unwrap();
        serde_yaml::from_str(&merged).unwrap_or_else(|e| panic!("{e}\n{merged}"))
    })
}

fn sorted(mut tags: Vec<String>) -> Vec<String> {
    tags.sort();
    tags
}

#[test]
fn merge_keeps_source_text_of_unedited_number_and_bool_like_text_fields() {
    // Each row: id, title, date, type, then two tags.
    for [id, title, date, kind, tag_a, tag_b] in [
        ["1.10", "1e3", "True", "+5", "0x1F", "1.10"],
        ["0x1F", "True", "+5", "1.10", "1e3", "True"],
        ["+5", "0x1F", "1.10", "1e3", "+5", "0x1F"],
        ["1e3", "1.10", "1e3", "True", "True", "1e3"],
        ["True", "+5", "0x1F", "0x1F", "1.10", "+5"],
    ] {
        let doc = |status: &str, owner: &str| {
            format!(
                "id: {id}\ntitle: {title}\ndate: {date}\ntype: {kind}\n\
                 tags:\n  - {tag_a}\n  - {tag_b}\nstatus: {status}\nowner: {owner}"
            )
        };
        let base = doc("open", "nobody");
        let (a, b) = (doc("closed", "nobody"), doc("open", "alice"));
        // The empty ancestor has no field at all: both sides added them.
        for (ancestor, a, b) in [(base.as_str(), &a, &b), ("", &base, &base)] {
            for merged in text_fields_both_ways(ancestor, a, b) {
                assert_eq!(merged.id, id);
                assert_eq!(merged.title, title);
                assert_eq!(merged.date, date);
                assert_eq!(merged.r#type, kind);
                assert_eq!(
                    sorted(merged.tags),
                    sorted(vec![tag_a.into(), tag_b.into()])
                );
            }
        }
    }
}

#[test]
fn merge_treats_requoting_as_no_edit_but_a_new_spelling_as_one() {
    let doc = |text: &str, tags: &str, owner: &str| {
        format!(
            "id: {text}\ntitle: {text}\ndate: {text}\ntype: {text}\n\
             tags: [{tags}]\nowner: {owner}"
        )
    };
    // Each row: ancestor, the other side's spelling, its tags, the expected text.
    for (ancestor, other, other_tags, expected) in [
        // Only the quotes differ, against a real rename.
        ("\"1.10\"", "2.50", "\"1.10\"", "2.50"),
        ("1.10", "\"2.50\"", "1.10", "2.50"),
        // Equal as a number, different as text: an edit.
        ("\"1.10\"", "1.1", "\"1.10\"", "1.1"),
        // Nothing but quotes changes anywhere.
        ("\"0x1F\"", "\"0x1F\"", "\"0x1F\"", "0x1F"),
    ] {
        let tag = ancestor.trim_matches('"');
        let requoted_text = if ancestor.starts_with('"') {
            tag.to_string()
        } else {
            format!("\"{tag}\"")
        };
        let base = doc(ancestor, ancestor, "nobody");
        let requoted = doc(&requoted_text, &requoted_text, "nobody");
        // `1.1` is a new tag that is numerically equal to `1.10`.
        let edited = doc(other, &format!("{other_tags}, 1.1"), "alice");

        for merged in text_fields_both_ways(&base, &requoted, &edited) {
            assert_eq!(merged.id, expected);
            assert_eq!(merged.title, expected);
            assert_eq!(merged.date, expected);
            assert_eq!(merged.r#type, expected);
            assert_eq!(sorted(merged.tags), sorted(vec![tag.into(), "1.1".into()]));
        }
    }
}

#[test]
fn merge_keeps_every_tag_a_string_when_one_needs_a_marker() {
    for tags in [
        &["null", "TRUE", "true"][..],
        &["1.10", "1.1", "null"][..],
        &["1.10"][..],
    ] {
        let list: Vec<String> = tags.iter().map(|t| format!("\"{t}\"")).collect();
        let doc = |status: &str, owner: &str| {
            format!(
                "tags: [{}]\nstatus: {status}\nowner: {owner}",
                list.join(", ")
            )
        };
        let merges = merge_both_ways(
            &doc("open", "nobody"),
            &doc("closed", "nobody"),
            &doc("open", "alice"),
        );
        for merged in merges {
            let mut got: Vec<&str> = merged["tags"]
                .as_sequence()
                .unwrap()
                .iter()
                .map(|t| t.as_str().unwrap_or_else(|| panic!("not text: {t:?}")))
                .collect();
            got.sort();
            let mut expected = tags.to_vec();
            expected.sort();
            assert_eq!(got, expected);
        }
    }
}

#[test]
fn merge_keeps_an_unchanged_empty_list_an_empty_sequence() {
    let doc = |status: &str, owner: &str| {
        format!(
            "aliases: []\ntags: []\nnone: null\nblank: ''\nfull: [a, b]\n\
             status: {status}\nowner: {owner}"
        )
    };
    let merges = merge_both_ways(
        &doc("open", "nobody"),
        &doc("closed", "nobody"),
        &doc("open", "alice"),
    );
    for merged in merges {
        assert_eq!(merged["aliases"], Value::Sequence(vec![]));
        assert_eq!(merged["tags"], Value::Sequence(vec![]));
        assert_eq!(merged, yaml(&doc("closed", "alice")));
    }

    let valid = doc("open", "nobody");
    assert!(merge_frontmatter(&valid, "aliases: [", &valid).is_err());
    assert!(merge_frontmatter(&valid, &valid, "aliases: [").is_err());
}

#[test]
fn merge_leaves_an_empty_sequence_after_the_final_item_is_removed() {
    let doc = |aliases: &str, tags: &str, owner: &str| {
        format!("aliases: {aliases}\ntags: {tags}\nowner: {owner}")
    };
    // Each row: ancestor lists, one side's lists, the other side's lists.
    for (base, a, b) in [
        // One side removes the only item.
        (["[x]", "[t]"], ["[]", "[]"], ["[x]", "[t]"]),
        // Both sides remove it.
        (["[x]", "[t]"], ["[]", "[]"], ["[]", "[]"]),
        // One side removes every one of several items.
        (["[x, y]", "[t, u]"], ["[]", "[]"], ["[x, y]", "[t, u]"]),
    ] {
        let merges = merge_both_ways(
            &doc(base[0], base[1], "nobody"),
            &doc(a[0], a[1], "nobody"),
            &doc(b[0], b[1], "alice"),
        );
        for merged in merges {
            assert_eq!(merged, yaml(&doc("[]", "[]", "alice")), "{base:?}");
        }
    }
}

#[test]
fn merge_keeps_source_text_beside_a_collection_value() {
    let doc = |owner: &str| {
        format!("title: 1.10\ndate: [x]\ntype: True\ntags: [1.10, [a], 0x1F]\nowner: {owner}")
    };
    for merged in merge_both_ways(&doc("nobody"), &doc("nobody"), &doc("alice")) {
        assert_eq!(merged["title"], Value::from("1.10"));
        assert_eq!(merged["type"], Value::from("True"));
        let tags = merged["tags"].as_sequence().unwrap();
        assert!(tags.contains(&Value::from("1.10")), "{tags:?}");
        assert!(tags.contains(&Value::from("0x1F")), "{tags:?}");
    }
}

/// Resolve a conflicted file with the two edits in both roles. Each result is
/// the parsed tags and the frontmatter of a file the parser accepted.
fn resolve_both_ways(ancestor: &str, a: &str, b: &str) -> [(Vec<String>, Value); 2] {
    let file = |frontmatter: &str| format!("---\n{frontmatter}\n---\nBody.");
    [(a, b), (b, a)].map(|(ours, theirs)| {
        let conflict = crate::types::ConflictFile {
            path: "ddb/20260226120000.md".into(),
            ancestor: Some(file(ancestor)),
            ours: file(ours),
            theirs: file(theirs),
            ours_hlc: None,
            theirs_hlc: None,
            ours_blob_oid: None,
            theirs_blob_oid: None,
        };
        let resolved = crate::crdt_resolver::resolve_conflicts(vec![conflict], None).unwrap();
        assert_eq!(resolved.len(), 1);
        assert_eq!(resolved[0].path, "ddb/20260226120000.md");
        let content = &resolved[0].content;
        let parsed = crate::parser::parse(content, &resolved[0].path)
            .unwrap_or_else(|e| panic!("{e}\n{content}"));
        let frontmatter = content.split("---\n").nth(1).unwrap();
        (parsed.meta.tags, yaml(frontmatter))
    })
}

#[test]
fn conflict_merge_reads_an_unchanged_empty_tags_key_as_no_tags() {
    // `subtags` is the near miss: its items are not tags and must stay.
    for [old, new, owner] in [["Base", "Edited", "alice"], ["Draft", "Final", "bob"]] {
        let doc = |tags: &str, title: &str, owner: &str| {
            format!("title: {title}\n{tags}\nsubtags: [x, y]\nowner: {owner}")
        };
        // The second key holds tags, so they must stay.
        for (tags, expected) in [("tags:", &[][..]), ("tags: [t, u]", &["t", "u"][..])] {
            let merges = resolve_both_ways(
                &doc(tags, old, "nobody"),
                &doc(tags, new, "nobody"),
                &doc(tags, old, owner),
            );
            for (mut got, merged) in merges {
                got.sort();
                assert_eq!(got, expected, "{tags}");
                assert_eq!(merged["title"], Value::from(new));
                assert_eq!(merged["owner"], Value::from(owner));
                assert_eq!(merged["subtags"], yaml("[x, y]"));
            }
        }
    }
}

#[test]
fn conflict_merge_reads_a_bare_tags_key_left_by_removing_every_tag_as_no_tags() {
    for (tags, owner) in [("tags: [alpha]", "alice"), ("tags:\n  - t\n  - u", "bob")] {
        let doc = |tags: &str, owner: &str| format!("title: Base\n{tags}\nowner: {owner}");
        let merges = resolve_both_ways(
            &doc(tags, "nobody"),
            &doc("tags:", "nobody"),
            &doc(tags, owner),
        );
        for (got, merged) in merges {
            assert!(got.is_empty(), "{tags}: {got:?}");
            assert_eq!(merged["title"], Value::from("Base"));
            assert_eq!(merged["owner"], Value::from(owner));
        }
    }
}
