//! Mapping code shared by the conformance drivers: every driver extracts its
//! own response, then builds the one normalized outcome here (PRD 00175), so
//! `CliDriver`, `GraphqlDriver` and `RestDriver` results compare directly.
//!
//! The JSON readers are strict. A missing or mistyped key is a broken wire
//! contract and becomes an `Err` with code `CONTRACT_BREAK`, never an empty
//! default that would compare equal to a clean result.

use std::collections::BTreeMap;
use std::time::Duration;

use serde_json::Value;

use super::result::{ConformanceError, ConformanceResult, ConformanceValue, ConformanceWarning};

/// The transport answered, but not in the shape its contract promises.
pub fn contract_break(message: impl Into<String>) -> ConformanceResult {
    ConformanceResult::Err(ConformanceError {
        code: "CONTRACT_BREAK".into(),
        message: message.into(),
        context: serde_json::Map::new(),
    })
}

pub fn setup_failed_missing(field: &str) -> ConformanceResult {
    ConformanceResult::SetupFailed {
        reason: format!("missing arg: {field}"),
    }
}

/// Map a transport-level HTTP client error to `SetupFailed`. `stage` names
/// what failed when the error is not a timeout.
pub fn request_error(
    interface: &str,
    stage: &str,
    error: &reqwest::Error,
    timeout: Duration,
) -> ConformanceResult {
    let reason = if error.is_timeout() {
        format!(
            "{interface} request timed out after {}ms",
            timeout.as_millis()
        )
    } else {
        format!("{interface} {stage}: {error}")
    };
    ConformanceResult::SetupFailed { reason }
}

/// The normalized read outcome: exactly `id`, `title`, `type` and `body`. An
/// absent type is `Null`. The body is carried as received, never trimmed.
pub fn read_value(
    id: String,
    title: String,
    doogat_type: Option<String>,
    body: String,
) -> ConformanceValue {
    ConformanceValue::Object(BTreeMap::from([
        ("id".to_string(), ConformanceValue::String(id)),
        ("title".to_string(), ConformanceValue::String(title)),
        (
            "type".to_string(),
            doogat_type.map_or(ConformanceValue::Null, ConformanceValue::String),
        ),
        ("body".to_string(), ConformanceValue::String(body)),
    ]))
}

/// The read outcome from a JSON doogat (GraphQL `data.doogat`, REST `data`).
pub fn read_value_from_json(doogat: &Value) -> Result<ConformanceValue, ConformanceResult> {
    let doogat_type = match doogat.get("type") {
        Some(Value::Null) => None,
        Some(Value::String(name)) => Some(name.clone()),
        _ => {
            return Err(contract_break(format!(
                "`type` is not a string or null in {doogat}"
            )))
        }
    };
    Ok(read_value(
        json_string(doogat, "id")?,
        json_string(doogat, "title")?,
        doogat_type,
        json_string(doogat, "body")?,
    ))
}

/// The normalized delete outcome: `broken_backlinks`, the ids of the doogats
/// that still link to the deleted one, in response order.
pub fn delete_value(source_ids: Vec<String>) -> ConformanceValue {
    ConformanceValue::Object(BTreeMap::from([(
        "broken_backlinks".to_string(),
        ConformanceValue::Array(
            source_ids
                .into_iter()
                .map(ConformanceValue::String)
                .collect(),
        ),
    )]))
}

/// The delete outcome from a typed JSON backlink list; `id_key` is the
/// transport's spelling of the source id.
pub fn delete_value_from_json(
    backlinks: &Value,
    id_key: &str,
) -> Result<ConformanceValue, ConformanceResult> {
    let ids = json_array(backlinks, "broken backlinks")?
        .iter()
        .map(|backlink| json_string(backlink, id_key))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(delete_value(ids))
}

/// Decode a response's warnings array. Keys other than `code` and `message`
/// are kept in `fields`.
pub fn warnings_from_json(warnings: &Value) -> Result<Vec<ConformanceWarning>, ConformanceResult> {
    json_array(warnings, "warnings")?
        .iter()
        .map(|warning| {
            let mut fields = warning.as_object().cloned().unwrap_or_default();
            fields.remove("code");
            fields.remove("message");
            Ok(ConformanceWarning {
                code: json_string(warning, "code")?,
                message: json_string(warning, "message")?,
                fields,
            })
        })
        .collect()
}

/// Carry `applied` and the op kinds of a schema apply report through, so
/// fixtures can assert convergence (applied=false on a no-op re-apply) and
/// which migration actually ran, instead of only a variant-level Ok/Err
/// comparison (PRD 00184 task 7, BLAKE/BOB).
pub fn schema_apply_value_from_json(report: &Value) -> Result<ConformanceValue, ConformanceResult> {
    let applied = report["applied"]
        .as_bool()
        .ok_or_else(|| contract_break(format!("`applied` is not a boolean in {report}")))?;
    let ops = json_array(&report["ops"], "ops")?
        .iter()
        .map(|op| json_string(op, "kind").map(ConformanceValue::String))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(ConformanceValue::Object(BTreeMap::from([
        ("applied".to_string(), ConformanceValue::Bool(applied)),
        ("ops".to_string(), ConformanceValue::Array(ops)),
    ])))
}

/// A string member of an object outcome, for assertions on one key.
pub fn string_field<'a>(value: &'a ConformanceValue, key: &str) -> Option<&'a str> {
    match value {
        ConformanceValue::Object(fields) => match fields.get(key) {
            Some(ConformanceValue::String(text)) => Some(text),
            _ => None,
        },
        _ => None,
    }
}

fn json_string(object: &Value, key: &str) -> Result<String, ConformanceResult> {
    object[key]
        .as_str()
        .map(str::to_string)
        .ok_or_else(|| contract_break(format!("`{key}` is not a string in {object}")))
}

fn json_array<'a>(value: &'a Value, what: &str) -> Result<&'a Vec<Value>, ConformanceResult> {
    value
        .as_array()
        .ok_or_else(|| contract_break(format!("{what} is not an array: {value}")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn assert_contract_break<T: std::fmt::Debug>(result: Result<T, ConformanceResult>) {
        match result {
            Err(ConformanceResult::Err(error)) => assert_eq!(error.code, "CONTRACT_BREAK"),
            other => panic!("expected a CONTRACT_BREAK error, got: {other:?}"),
        }
    }

    #[test]
    fn read_value_from_json_keeps_only_the_four_keys_and_the_exact_body() {
        let value = read_value_from_json(&json!({
            "id": "1", "title": "T", "type": "note", "body": " b\n\n", "tags": ["x"],
        }));
        assert_eq!(
            value,
            Ok(ConformanceValue::Object(BTreeMap::from([
                ("id".into(), ConformanceValue::String("1".into())),
                ("title".into(), ConformanceValue::String("T".into())),
                ("type".into(), ConformanceValue::String("note".into())),
                ("body".into(), ConformanceValue::String(" b\n\n".into())),
            ])))
        );
    }

    #[test]
    fn read_value_from_json_maps_null_type_to_null() {
        let value =
            read_value_from_json(&json!({"id": "1", "title": "T", "type": null, "body": ""}));
        assert_eq!(
            value,
            Ok(read_value("1".into(), "T".into(), None, "".into()))
        );
    }

    #[test]
    fn read_value_from_json_rejects_null_data_and_missing_keys() {
        assert_contract_break(read_value_from_json(&Value::Null));
        assert_contract_break(read_value_from_json(
            &json!({"id": "1", "title": "T", "body": ""}),
        ));
        assert_contract_break(read_value_from_json(
            &json!({"id": "1", "title": "T", "type": null}),
        ));
    }

    #[test]
    fn delete_value_from_json_reads_source_ids_by_transport_key() {
        assert_eq!(
            delete_value_from_json(&json!([{"sourceId": "1"}, {"sourceId": "2"}]), "sourceId"),
            Ok(delete_value(vec!["1".into(), "2".into()]))
        );
        assert_eq!(
            delete_value_from_json(&json!([]), "source_id"),
            Ok(delete_value(vec![]))
        );
    }

    #[test]
    fn delete_value_from_json_rejects_missing_list_and_missing_id() {
        assert_contract_break(delete_value_from_json(&Value::Null, "source_id"));
        assert_contract_break(delete_value_from_json(
            &json!([{"source_path": "p"}]),
            "source_id",
        ));
    }

    #[test]
    fn warnings_from_json_keeps_code_message_and_extra_fields() {
        let warnings = warnings_from_json(&json!([{"code": "C", "message": "m", "path": "p"}]));
        assert_eq!(
            warnings,
            Ok(vec![ConformanceWarning {
                code: "C".into(),
                message: "m".into(),
                fields: serde_json::Map::from_iter([("path".to_string(), json!("p"))]),
            }])
        );
    }

    #[test]
    fn warnings_from_json_rejects_a_missing_array_and_a_missing_code() {
        assert_eq!(warnings_from_json(&json!([])), Ok(vec![]));
        assert_contract_break(warnings_from_json(&json!({})["warnings"]));
        assert_contract_break(warnings_from_json(&json!([{"message": "m"}])));
    }

    #[test]
    fn schema_apply_value_from_json_carries_applied_and_op_kinds() {
        let value = schema_apply_value_from_json(
            &json!({"applied": true, "ops": [{"kind": "create_table", "table": "t"}]}),
        );
        assert_eq!(
            value,
            Ok(ConformanceValue::Object(BTreeMap::from([
                ("applied".into(), ConformanceValue::Bool(true)),
                (
                    "ops".into(),
                    ConformanceValue::Array(vec![ConformanceValue::String("create_table".into())])
                ),
            ])))
        );
        assert_contract_break(schema_apply_value_from_json(&json!({"applied": true})));
    }

    #[test]
    fn request_error_names_interface_and_stage() {
        let error = reqwest::blocking::Client::new()
            .get("not a url")
            .build()
            .unwrap_err();
        match request_error("rest", "request failed", &error, Duration::from_millis(5)) {
            ConformanceResult::SetupFailed { reason } => {
                assert!(reason.starts_with("rest request failed: "), "{reason}");
            }
            other => panic!("expected SetupFailed, got: {other:?}"),
        }
    }
}
