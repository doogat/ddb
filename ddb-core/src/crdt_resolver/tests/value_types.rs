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
