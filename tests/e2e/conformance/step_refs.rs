use super::fixture::Step;
use super::result::{ConformanceError, ConformanceResult, ConformanceValue, ConformanceWarning};

/// Resolve a single step's args against the prior results and return a new
/// `Step` with the same op and substituted args. Used identically by every
/// driver's `run_workflow` loop — kept here to avoid duplication.
pub fn resolve_step(step: &Step, prior: &[ConformanceResult]) -> Step {
    Step {
        op: step.op,
        args: resolve_refs(&step.args, prior),
    }
}

/// Two reference forms resolve: a string that is exactly `$N.id`, and the
/// wikilink `[[$N.id]]` anywhere inside a longer string (a doogat body).
/// Every other occurrence of `$N.id` inside a text stays literal.
pub fn resolve_refs(args: &serde_json::Value, prior: &[ConformanceResult]) -> serde_json::Value {
    match args {
        serde_json::Value::String(s) => match resolve_ref(s, prior) {
            Some(id) => serde_json::Value::String(id.to_string()),
            None => serde_json::Value::String(resolve_wikilink_refs(s, prior)),
        },
        serde_json::Value::Array(items) => {
            serde_json::Value::Array(items.iter().map(|v| resolve_refs(v, prior)).collect())
        }
        serde_json::Value::Object(map) => {
            let resolved: serde_json::Map<String, serde_json::Value> = map
                .iter()
                .map(|(k, v)| (k.clone(), resolve_refs(v, prior)))
                .collect();
            serde_json::Value::Object(resolved)
        }
        _ => args.clone(),
    }
}

/// The prior step's id if `s` is exactly `$N.id` and step N returned one.
fn resolve_ref<'a>(s: &str, prior: &'a [ConformanceResult]) -> Option<&'a str> {
    match prior.get(parse_ref(s)?)? {
        ConformanceResult::Ok {
            value: ConformanceValue::String(id),
            ..
        } => Some(id),
        _ => None,
    }
}

fn resolve_wikilink_refs(s: &str, prior: &[ConformanceResult]) -> String {
    let mut resolved = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(start) = rest.find("[[") {
        let (before, link) = rest.split_at(start + 2);
        resolved.push_str(before);
        rest = link;
        let Some((target, _)) = link.split_once("]]") else {
            break;
        };
        if let Some(id) = resolve_ref(target, prior) {
            resolved.push_str(id);
            rest = &link[target.len()..];
        }
    }
    resolved.push_str(rest);
    resolved
}

fn parse_ref(s: &str) -> Option<usize> {
    let inner = s.strip_prefix('$')?.strip_suffix(".id")?;
    if inner.is_empty() {
        return None;
    }
    inner.parse::<usize>().ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};

    fn ok_string(s: &str) -> ConformanceResult {
        ConformanceResult::Ok {
            value: ConformanceValue::String(s.into()),
            warnings: vec![],
        }
    }

    fn ok_null() -> ConformanceResult {
        ConformanceResult::Ok {
            value: ConformanceValue::Null,
            warnings: vec![],
        }
    }

    fn err_result() -> ConformanceResult {
        ConformanceResult::Err(ConformanceError {
            code: "X".into(),
            message: "boom".into(),
            context: serde_json::Map::new(),
        })
    }

    #[test]
    fn replaces_top_level_dollar_0_id_string_with_prior_ok_string() {
        let args = Value::String("$0.id".into());
        let prior = vec![ok_string("ID123")];
        let result = resolve_refs(&args, &prior);
        assert_eq!(result, Value::String("ID123".into()));
    }

    #[test]
    fn leaves_unrelated_strings_alone() {
        let args = Value::String("hello".into());
        let prior = vec![ok_string("ID123")];
        let result = resolve_refs(&args, &prior);
        assert_eq!(result, Value::String("hello".into()));
    }

    #[test]
    fn recurses_into_object_values() {
        let args = json!({"id": "$0.id", "title": "T"});
        let prior = vec![ok_string("ID123")];
        let result = resolve_refs(&args, &prior);
        assert_eq!(result, json!({"id": "ID123", "title": "T"}));
    }

    #[test]
    fn recurses_into_array_elements() {
        let args = json!(["$0.id", "static"]);
        let prior = vec![ok_string("ID123")];
        let result = resolve_refs(&args, &prior);
        assert_eq!(result, json!(["ID123", "static"]));
    }

    #[test]
    fn recurses_into_nested_object_inside_array_inside_object() {
        let args = json!({
            "outer": [
                {"inner": "$0.id"},
                "unchanged"
            ]
        });
        let prior = vec![ok_string("DEEP")];
        let result = resolve_refs(&args, &prior);
        assert_eq!(
            result,
            json!({
                "outer": [
                    {"inner": "DEEP"},
                    "unchanged"
                ]
            })
        );
    }

    #[test]
    fn index_out_of_bounds_returns_string_unchanged() {
        let args = Value::String("$5.id".into());
        let prior = vec![ok_string("A"), ok_string("B")];
        let result = resolve_refs(&args, &prior);
        assert_eq!(result, Value::String("$5.id".into()));
    }

    #[test]
    fn prior_err_returns_string_unchanged() {
        let args = Value::String("$0.id".into());
        let prior = vec![err_result()];
        let result = resolve_refs(&args, &prior);
        assert_eq!(result, Value::String("$0.id".into()));
    }

    #[test]
    fn prior_unsupported_returns_string_unchanged() {
        let args = Value::String("$0.id".into());
        let prior = vec![ConformanceResult::Unsupported {
            reason: "no".into(),
        }];
        let result = resolve_refs(&args, &prior);
        assert_eq!(result, Value::String("$0.id".into()));
    }

    #[test]
    fn prior_setup_failed_returns_string_unchanged() {
        let args = Value::String("$0.id".into());
        let prior = vec![ConformanceResult::SetupFailed {
            reason: "no".into(),
        }];
        let result = resolve_refs(&args, &prior);
        assert_eq!(result, Value::String("$0.id".into()));
    }

    #[test]
    fn prior_ok_with_non_string_value_returns_string_unchanged() {
        let args = Value::String("$0.id".into());
        let prior = vec![ok_null()];
        let result = resolve_refs(&args, &prior);
        assert_eq!(result, Value::String("$0.id".into()));
    }

    #[test]
    fn string_with_dot_id_but_no_dollar_returns_unchanged() {
        let args = Value::String("0.id".into());
        let prior = vec![ok_string("ID123")];
        let result = resolve_refs(&args, &prior);
        assert_eq!(result, Value::String("0.id".into()));
    }

    #[test]
    fn string_with_dollar_but_no_dot_id_returns_unchanged() {
        let args = Value::String("$0".into());
        let prior = vec![ok_string("ID123")];
        let result = resolve_refs(&args, &prior);
        assert_eq!(result, Value::String("$0".into()));
    }

    #[test]
    fn string_with_dollar_id_but_trailing_space_returns_unchanged() {
        let args = Value::String("$0.id ".into());
        let prior = vec![ok_string("ID123")];
        let result = resolve_refs(&args, &prior);
        assert_eq!(result, Value::String("$0.id ".into()));
    }

    #[test]
    fn string_with_dollar_id_but_extra_suffix_returns_unchanged() {
        let args = Value::String("$0.id.extra".into());
        let prior = vec![ok_string("ID123")];
        let result = resolve_refs(&args, &prior);
        assert_eq!(result, Value::String("$0.id.extra".into()));
    }

    #[test]
    fn multi_digit_index_resolves_when_prior_has_enough_entries() {
        let mut prior: Vec<ConformanceResult> =
            (0..10).map(|i| ok_string(&format!("S{i}"))).collect();
        prior.push(ok_string("X"));
        assert_eq!(prior.len(), 11);
        let args = Value::String("$10.id".into());
        let result = resolve_refs(&args, &prior);
        assert_eq!(result, Value::String("X".into()));
    }

    #[test]
    fn non_string_integer_returned_as_is() {
        let args = json!(42);
        let prior: Vec<ConformanceResult> = vec![];
        let result = resolve_refs(&args, &prior);
        assert_eq!(result, json!(42));
    }

    #[test]
    fn non_string_null_returned_as_is() {
        let args = Value::Null;
        let prior: Vec<ConformanceResult> = vec![];
        let result = resolve_refs(&args, &prior);
        assert_eq!(result, Value::Null);
    }

    #[test]
    fn empty_prior_with_dollar_zero_id_returns_unchanged() {
        let args = Value::String("$0.id".into());
        let prior: &[ConformanceResult] = &[];
        let result = resolve_refs(&args, prior);
        assert_eq!(result, Value::String("$0.id".into()));
    }

    #[test]
    fn string_with_non_numeric_index_returns_unchanged() {
        let args = Value::String("$abc.id".into());
        let prior = vec![ok_string("ID123")];
        let result = resolve_refs(&args, &prior);
        assert_eq!(result, Value::String("$abc.id".into()));
    }

    #[test]
    fn string_matching_dollar_name_field_returns_unchanged() {
        let args = Value::String("$0.name".into());
        let prior = vec![ok_string("ID123")];
        let result = resolve_refs(&args, &prior);
        assert_eq!(result, Value::String("$0.name".into()));
    }

    #[test]
    fn string_with_bare_dot_id_dollar_returns_unchanged() {
        // "$.id" — no digits between $ and .id
        let args = Value::String("$.id".into());
        let prior = vec![ok_string("ID123")];
        let result = resolve_refs(&args, &prior);
        assert_eq!(result, Value::String("$.id".into()));
    }

    #[test]
    fn string_with_prefix_before_dollar_returns_unchanged() {
        let args = Value::String("prefix$0.id".into());
        let prior = vec![ok_string("ID123")];
        let result = resolve_refs(&args, &prior);
        assert_eq!(result, Value::String("prefix$0.id".into()));
    }

    #[test]
    fn wikilink_refs_resolve_inside_a_longer_text() {
        let args = json!({"body": "See [[$0.id]] and [[$1.id]].\n\nEnd [[$0.id]]"});
        let prior = vec![ok_string("A1"), ok_string("B2")];
        let result = resolve_refs(&args, &prior);
        assert_eq!(
            result,
            json!({"body": "See [[A1]] and [[B2]].\n\nEnd [[A1]]"})
        );
    }

    #[test]
    fn wikilinks_that_are_not_resolvable_refs_stay_literal() {
        let prior = vec![ok_string("A1"), ok_null()];
        for text in [
            "[[$5.id]]",
            "[[$1.id]]",
            "[[20260101000000]]",
            "[[$0.id|label]]",
            "open [[$0.id",
            "bare $0.id in text",
        ] {
            let args = Value::String(text.into());
            assert_eq!(resolve_refs(&args, &prior), args);
        }
    }

    #[test]
    fn prior_ok_with_int_value_returns_string_unchanged() {
        let args = Value::String("$0.id".into());
        let prior = vec![ConformanceResult::Ok {
            value: ConformanceValue::Int(99),
            warnings: vec![],
        }];
        let result = resolve_refs(&args, &prior);
        assert_eq!(result, Value::String("$0.id".into()));
    }

    #[test]
    fn prior_ok_with_warning_still_resolves_string() {
        let args = Value::String("$0.id".into());
        let prior = vec![ConformanceResult::Ok {
            value: ConformanceValue::String("ID456".into()),
            warnings: vec![ConformanceWarning {
                code: "WARN".into(),
                message: "minor warning".into(),
                fields: serde_json::Map::new(),
            }],
        }];
        let result = resolve_refs(&args, &prior);
        assert_eq!(result, Value::String("ID456".into()));
    }
}
