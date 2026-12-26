//! Read and delete parity across the CLI, GraphQL and REST drivers (PRD 00175).
//!
//! Every driver runs in its own repo, so ids differ by design. They are mapped
//! to the step that created them (`<step N>`) and everything else is compared
//! literally against the expected outcome, not only driver against driver:
//! three equally empty outcomes must fail.

use std::sync::OnceLock;

use super::comparator::{compare_per_step, DiffClass};
use super::cross_driver_crud::created_ids;
use super::driver_cli::CliDriver;
use super::driver_graphql::GraphqlDriver;
use super::driver_rest::RestDriver;
use super::fixture::WorkflowFixture;
use super::outcome::{delete_value, read_value};
use super::result::{ConformanceResult, ConformanceValue, ConformanceWarning};
use super::workflows;

// Step indexes in `workflows::read_delete_parity`.
const CREATE_TARGET: usize = 0;
const REGISTER_TYPE: usize = 1;
const CREATE_LINKER: usize = 2;
const READ_TARGET: usize = 3;
const READ_LINKER: usize = 4;
const DELETE_TARGET: usize = 5;
const DELETE_LINKER: usize = 6;
const READ_UNKNOWN: usize = 7;

type DriverRun = (&'static str, Vec<ConformanceResult>);

fn run_on_all_drivers(fixture: &WorkflowFixture) -> [DriverRun; 3] {
    [
        ("CLI", CliDriver::new().run_workflow(fixture)),
        ("GraphQL", GraphqlDriver::new().run_workflow(fixture)),
        ("REST", RestDriver::new().run_workflow(fixture)),
    ]
}

/// One run of the parity fixture on the three drivers, ids mapped to steps.
/// Shared by the tests below: the outcomes are read-only.
fn parity_runs() -> &'static [DriverRun; 3] {
    static RUNS: OnceLock<[DriverRun; 3]> = OnceLock::new();
    RUNS.get_or_init(|| {
        let fixture = workflows::read_delete_parity();
        run_on_all_drivers(&fixture).map(|(driver, results)| {
            assert_eq!(results.len(), fixture.steps.len(), "{driver}");
            for step in [CREATE_TARGET, REGISTER_TYPE, CREATE_LINKER] {
                assert!(
                    matches!(results[step], ConformanceResult::Ok { .. }),
                    "{driver} seed step {step} should return Ok, got: {:?}",
                    results[step]
                );
            }
            let created = created_ids(&fixture, &results);
            let mapped = results.iter().map(|r| map_ids(r, &created)).collect();
            (driver, mapped)
        })
    })
}

fn map_ids(result: &ConformanceResult, created: &[(usize, String)]) -> ConformanceResult {
    match result {
        ConformanceResult::Ok { value, warnings } => ConformanceResult::Ok {
            value: map_value_ids(value, created),
            warnings: warnings
                .iter()
                .map(|w| ConformanceWarning {
                    message: map_text_ids(&w.message, created),
                    ..w.clone()
                })
                .collect(),
        },
        other => other.clone(),
    }
}

fn map_value_ids(value: &ConformanceValue, created: &[(usize, String)]) -> ConformanceValue {
    match value {
        ConformanceValue::String(text) => ConformanceValue::String(map_text_ids(text, created)),
        ConformanceValue::Array(items) => {
            ConformanceValue::Array(items.iter().map(|v| map_value_ids(v, created)).collect())
        }
        ConformanceValue::Object(fields) => ConformanceValue::Object(
            fields
                .iter()
                .map(|(key, v)| (key.clone(), map_value_ids(v, created)))
                .collect(),
        ),
        other => other.clone(),
    }
}

fn map_text_ids(text: &str, created: &[(usize, String)]) -> String {
    created.iter().fold(text.to_string(), |text, (step, id)| {
        text.replace(id.as_str(), &format!("<step {step}>"))
    })
}

fn clean(value: ConformanceValue) -> ConformanceResult {
    ConformanceResult::Ok {
        value,
        warnings: vec![],
    }
}

/// Compare one step on all three drivers, so a failure names every driver that
/// deviates and not only the first one.
fn assert_step_on_every_driver(step: usize, expected: &ConformanceResult) {
    let deviating: Vec<_> = parity_runs()
        .iter()
        .filter(|(_, results)| results[step] != *expected)
        .map(|(driver, results)| (driver, &results[step]))
        .collect();
    assert!(
        deviating.is_empty(),
        "step {step}: expected {expected:?}\n  deviating drivers: {deviating:?}"
    );
}

#[test]
fn read_of_an_untyped_doogat_returns_the_same_literal_fields_on_every_driver() {
    let target = read_value(
        "<step 0>".into(),
        "Parity target".into(),
        None,
        "Target body.\n\nSecond paragraph.".into(),
    );
    assert_step_on_every_driver(READ_TARGET, &clean(target));
}

#[test]
fn read_of_a_typed_doogat_returns_the_same_literal_fields_on_every_driver() {
    let linker = read_value(
        "<step 2>".into(),
        "Parity linker".into(),
        Some("rd_note".into()),
        "See [[<step 0>]] for details.".into(),
    );
    assert_step_on_every_driver(READ_LINKER, &clean(linker));
}

#[test]
fn delete_reports_the_linker_as_the_one_broken_backlink_on_every_driver() {
    let expected = ConformanceResult::Ok {
        value: delete_value(vec!["<step 2>".into()]),
        warnings: vec![ConformanceWarning {
            code: "BROKEN_BACKLINK".into(),
            message: "<step 2> (ddb/<step 2>.md) still references the deleted doogat".into(),
            fields: serde_json::Map::new(),
        }],
    };
    assert_step_on_every_driver(DELETE_TARGET, &expected);
}

#[test]
fn delete_without_backlinks_is_clean_on_every_driver() {
    assert_step_on_every_driver(DELETE_LINKER, &clean(delete_value(vec![])));
}

// The CLI has text errors only (decision D-CLI-1), so its code is the driver's
// catch-all; GraphQL and REST must agree on the machine-readable one.
#[test]
fn read_of_an_unknown_id_is_not_found_on_every_driver() {
    for (driver, results) in parity_runs() {
        let expected_code = if *driver == "CLI" {
            "CLI_ERROR"
        } else {
            "NOT_FOUND"
        };
        match &results[READ_UNKNOWN] {
            ConformanceResult::Err(error) => assert_eq!(error.code, expected_code, "{driver}"),
            other => panic!("{driver} read of an unknown id should be Err, got: {other:?}"),
        }
    }
}

#[test]
fn crud_baseline_has_no_variant_mismatch_between_rest_and_the_other_drivers() {
    let [cli, graphql, (_, rest)] = run_on_all_drivers(&workflows::crud_baseline());
    for (driver, results) in [cli, graphql] {
        let diffs = compare_per_step(&results, &rest);
        for (step, diff) in diffs.iter().enumerate() {
            assert!(
                matches!(
                    diff,
                    DiffClass::Match
                        | DiffClass::ValueMismatch
                        | DiffClass::WarningMismatch
                        | DiffClass::ErrorMismatch
                ),
                "step {step}: {diff:?}\n  {driver}={:?}\n  REST={:?}",
                results.get(step),
                rest.get(step)
            );
        }
    }
}
