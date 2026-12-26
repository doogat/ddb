//! RestDriver tests, split out from `driver_rest.rs` like the tests of the
//! other drivers.

use super::driver_rest::RestDriver;
use super::fixture::{
    AuthMode, ExpectedBehavior, InterfaceId, SetupExpectation, Step, StepOp, WorkflowFixture,
};
use super::outcome::{delete_value, string_field};
use super::result::{ConformanceResult, ConformanceValue};

fn fx(steps: Vec<(StepOp, serde_json::Value)>, timeout_ms: u64) -> WorkflowFixture {
    WorkflowFixture {
        id: "test".into(),
        title: "Test".into(),
        setup: SetupExpectation {
            auth_mode: AuthMode::None,
            timeout_ms,
            setup_steps: vec![],
        },
        steps: steps
            .into_iter()
            .map(|(op, args)| Step { op, args })
            .collect(),
        expected: ExpectedBehavior {
            value: None,
            warnings: vec![],
            error: None,
        },
        interfaces: vec![InterfaceId::Rest],
    }
}

fn setup_failed_reason(result: &ConformanceResult) -> &str {
    match result {
        ConformanceResult::SetupFailed { reason } => reason,
        other => panic!("expected SetupFailed, got: {other:?}"),
    }
}

#[test]
fn create_read_and_delete_round_trip() {
    let results = RestDriver::new().run_workflow(&fx(
        vec![
            (
                StepOp::CreateDoogat,
                serde_json::json!({"title": "REST round trip"}),
            ),
            (StepOp::ReadDoogat, serde_json::json!({"id": "$0.id"})),
            (StepOp::DeleteDoogat, serde_json::json!({"id": "$0.id"})),
        ],
        30_000,
    ));

    let id = match &results[0] {
        ConformanceResult::Ok {
            value: ConformanceValue::String(id),
            ..
        } => id,
        other => panic!("create should return the id, got: {other:?}"),
    };
    assert_eq!(id.len(), 14, "id should be 14 digits, got: {id}");
    assert!(id.chars().all(|c| c.is_ascii_digit()), "got: {id}");

    match &results[1] {
        ConformanceResult::Ok { value, warnings } => {
            assert_eq!(string_field(value, "id"), Some(id.as_str()));
            assert_eq!(string_field(value, "title"), Some("REST round trip"));
            assert_eq!(warnings, &vec![], "a clean read has no warnings");
        }
        other => panic!("read should return Ok, got: {other:?}"),
    }

    assert_eq!(
        results[2],
        ConformanceResult::Ok {
            value: delete_value(vec![]),
            warnings: vec![],
        }
    );
}

#[test]
fn read_of_an_unknown_id_carries_rest_code_message_and_status() {
    let results = RestDriver::new().run_workflow(&fx(
        vec![(
            StepOp::ReadDoogat,
            serde_json::json!({"id": "99999999999999"}),
        )],
        30_000,
    ));
    match &results[0] {
        ConformanceResult::Err(error) => {
            assert_eq!(error.code, "NOT_FOUND");
            assert!(!error.message.is_empty());
            assert_eq!(error.context.get("status"), Some(&serde_json::json!(404)));
        }
        other => panic!("expected Err, got: {other:?}"),
    }
}

// A create commits to git and mints an id, so it cannot finish within 1 ms.
#[test]
fn request_over_the_fixture_timeout_returns_setup_failed() {
    let results = RestDriver::new().run_workflow(&fx(
        vec![(StepOp::CreateDoogat, serde_json::json!({"title": "Slow"}))],
        1,
    ));
    assert_eq!(
        setup_failed_reason(&results[0]),
        "rest request timed out after 1ms"
    );
}

#[test]
fn killed_server_returns_setup_failed() {
    let mut driver = RestDriver::new();
    driver.kill_server_for_test();
    let results = driver.run_workflow(&fx(
        vec![(StepOp::ListDoogats, serde_json::json!({}))],
        5_000,
    ));
    let reason = setup_failed_reason(&results[0]);
    assert!(reason.starts_with("rest request failed"), "got: {reason}");
}

#[test]
fn operations_without_a_rest_spelling_are_unsupported() {
    let results = RestDriver::new().run_workflow(&fx(
        vec![
            (StepOp::ExecuteSql, serde_json::json!({"sql": "SELECT 1"})),
            (
                StepOp::Search,
                serde_json::json!({"query": "x", "types": ["a", "b"]}),
            ),
        ],
        30_000,
    ));
    for result in &results {
        assert!(
            matches!(result, ConformanceResult::Unsupported { reason } if !reason.is_empty()),
            "expected Unsupported, got: {result:?}"
        );
    }
}

#[test]
fn search_type_and_tag_filters_narrow_the_hits() {
    let schema = "\
types:
  - name: rt_note
    columns:
      - name: rt_label
        data_type: VARCHAR(255)
        zone: frontmatter
        required: false
";
    let results = RestDriver::new().run_workflow(&fx(
        vec![
            (StepOp::SchemaApply, serde_json::json!({"schema": schema})),
            (
                StepOp::CreateDoogat,
                serde_json::json!({
                    "title": "Alpha", "body": "needle", "type": "rt_note", "tags": ["a"],
                }),
            ),
            (
                StepOp::CreateDoogat,
                serde_json::json!({"title": "Beta", "body": "needle", "tags": ["b"]}),
            ),
            (
                StepOp::Search,
                serde_json::json!({"query": "needle", "types": ["rt_note"]}),
            ),
            (
                StepOp::Search,
                serde_json::json!({"query": "needle", "tag": "b"}),
            ),
        ],
        30_000,
    ));
    for (step, hit, miss) in [(3, "Alpha", "Beta"), (4, "Beta", "Alpha")] {
        match &results[step] {
            ConformanceResult::Ok {
                value: ConformanceValue::String(hits),
                ..
            } => {
                assert!(hits.contains(hit), "step {step} should hit {hit}: {hits}");
                assert!(!hits.contains(miss), "step {step} hit {miss}: {hits}");
            }
            other => panic!("search step {step} should return Ok, got: {other:?}"),
        }
    }
}
