use super::comparator::{compare_per_step, DiffClass};
use super::driver_cli::CliDriver;
use super::driver_graphql::GraphqlDriver;
use super::driver_rest::RestDriver;
use super::fixture::WorkflowFixture;
use super::result::ConformanceResult;
use super::workflows;

/// Whether this step's `SchemaApply` result reports a real migration
/// (applied=true / at least one op) as opposed to a converged no-op, read
/// from whichever driver's value shape produced it (PRD 00184 task 7):
/// the GraphQL and REST drivers carry an `Object{applied, ops}` value; the
/// CLI driver carries the raw rendered stdout ("no changes" on a no-op, one
/// line per op otherwise -- ddb-cli/src/commands/schema.rs).
fn schema_apply_applied(result: &ConformanceResult) -> bool {
    match result {
        ConformanceResult::Ok {
            value: super::result::ConformanceValue::Object(fields),
            ..
        } => matches!(
            fields.get("applied"),
            Some(super::result::ConformanceValue::Bool(true))
        ),
        ConformanceResult::Ok {
            value: super::result::ConformanceValue::String(stdout),
            ..
        } => stdout != "no changes",
        other => panic!("expected an Ok schema-apply result, got: {other:?}"),
    }
}

/// Whether this step's `SchemaApply` result's op list names `kind`, read
/// from any driver's value shape (see `schema_apply_applied`).
fn schema_apply_has_op_kind(result: &ConformanceResult, kind: &str) -> bool {
    match result {
        ConformanceResult::Ok {
            value: super::result::ConformanceValue::Object(fields),
            ..
        } => match fields.get("ops") {
            Some(super::result::ConformanceValue::Array(ops)) => ops
                .iter()
                .any(|op| matches!(op, super::result::ConformanceValue::String(s) if s == kind)),
            _ => false,
        },
        ConformanceResult::Ok {
            value: super::result::ConformanceValue::String(stdout),
            ..
        } => stdout.lines().any(|line| line.starts_with(kind)),
        other => panic!("expected an Ok schema-apply result, got: {other:?}"),
    }
}

type DriverRun = (&'static str, Vec<ConformanceResult>);

fn run_on_all_drivers(fixture: &WorkflowFixture) -> [DriverRun; 3] {
    [
        ("CLI", CliDriver::new().run_workflow(fixture)),
        ("GraphQL", GraphqlDriver::new().run_workflow(fixture)),
        ("REST", RestDriver::new().run_workflow(fixture)),
    ]
}

fn assert_no_variant_mismatch(runs: &[DriverRun; 3]) {
    let [cli, graphql, rest] = runs;
    for ((left, left_results), (right, right_results)) in
        [(cli, graphql), (cli, rest), (graphql, rest)]
    {
        let diffs = compare_per_step(left_results, right_results);
        for (i, diff) in diffs.iter().enumerate() {
            assert_ne!(
                *diff,
                DiffClass::VariantMismatch,
                "step {i}: one driver succeeded where the other failed\n  {left}={:?}\n  {right}={:?}",
                left_results[i],
                right_results[i]
            );
        }
    }
}

#[test]
fn index_evolution_migration_result_count_matches_step_count() {
    let fixture = workflows::index_evolution_migration();
    for (driver, results) in run_on_all_drivers(&fixture) {
        assert_eq!(results.len(), fixture.steps.len(), "{driver}");
    }
}

// Every step (the initial create, the add, the no-op re-apply and the drop)
// must succeed on EVERY driver. A VariantMismatch here means one interface
// reported the unique_together migration as unsupported (or errored) while
// another applied it: the exact regression PRD 00184 fixes.
#[test]
fn index_evolution_migration_no_step_has_variant_mismatch() {
    assert_no_variant_mismatch(&run_on_all_drivers(&workflows::index_evolution_migration()));
}

#[test]
fn index_evolution_migration_all_steps_succeed_on_every_driver() {
    for (driver, results) in run_on_all_drivers(&workflows::index_evolution_migration()) {
        for (i, result) in results.iter().enumerate() {
            assert!(
                matches!(result, ConformanceResult::Ok { .. }),
                "step {i} failed on {driver}: {result:?}"
            );
        }
    }
}

// Regression (PRD 00184 task 7, BLAKE): assert `applied`/op-kind value-level
// outcomes, not just "every step is Ok", on every driver. A buggy
// implementation that always returns applied=true (or never reports
// drop_unique_constraint) passed the variant-level checks above but must
// fail this one.
#[test]
fn index_evolution_migration_reports_applied_and_op_kinds_on_every_driver() {
    for (driver, results) in run_on_all_drivers(&workflows::index_evolution_migration()) {
        assert!(
            schema_apply_applied(&results[0])
                && schema_apply_has_op_kind(&results[0], "create_type"),
            "{driver} step 0 (create) must report applied=true with a create_type op: {:?}",
            results[0]
        );
        assert!(
            schema_apply_applied(&results[1])
                && schema_apply_has_op_kind(&results[1], "add_unique_constraint"),
            "{driver} step 1 (migrate) must report applied=true with an add_unique_constraint op: {:?}",
            results[1]
        );
        assert!(
            !schema_apply_applied(&results[2]),
            "{driver} step 2 (re-apply) must report applied=false (converged no-op): {:?}",
            results[2]
        );
        assert!(
            schema_apply_applied(&results[3])
                && schema_apply_has_op_kind(&results[3], "drop_unique_constraint"),
            "{driver} step 3 (drop) must report applied=true with a drop_unique_constraint op: {:?}",
            results[3]
        );
    }
}

// Regression (PRD 00184 task 7, BLAKE/BOB): the migration fixture's "every
// step is Ok" assertions cannot see whether the unique constraint is
// actually enforced, or whether a drop actually lifts it (as opposed to
// just updating the typedef). This fixture's step 3 (duplicate create right
// after the migration) must error on EVERY driver, and step 5 (the same
// create, after the drop) must succeed on EVERY driver, with no variant
// mismatch at either point.
#[test]
fn index_evolution_duplicate_enforcement_and_drop_no_step_has_variant_mismatch() {
    assert_no_variant_mismatch(&run_on_all_drivers(
        &workflows::index_evolution_duplicate_enforcement_and_drop(),
    ));
}

#[test]
fn index_evolution_duplicate_enforcement_and_drop_duplicate_is_rejected_then_allowed() {
    let fixture = workflows::index_evolution_duplicate_enforcement_and_drop();
    for (driver, results) in run_on_all_drivers(&fixture) {
        for i in [0usize, 1, 2, 4] {
            assert!(
                matches!(results[i], ConformanceResult::Ok { .. }),
                "{driver} step {i} must succeed: {:?}",
                results[i]
            );
        }
        let ConformanceResult::Err(error) = &results[3] else {
            panic!(
                "{driver} step 3 (duplicate create post-migration) must be rejected: {:?}",
                results[3]
            );
        };
        // The CLI has text errors only (decision D-CLI-1), so its message
        // must name the violation; GraphQL and REST carry the stable code.
        if driver == "CLI" {
            assert_eq!(error.code, "CLI_ERROR");
            assert!(
                error
                    .message
                    .contains("UNIQUE constraint failed: ie_widget.ie_label"),
                "CLI step 3 must name the unique violation: {error:?}"
            );
        } else {
            assert_eq!(error.code, "UNIQUE_VIOLATION", "{driver}: {error:?}");
        }
        assert!(
            matches!(results[5], ConformanceResult::Ok { .. }),
            "{driver} step 5 (duplicate create post-drop) must succeed now the constraint is gone: {:?}",
            results[5]
        );
    }
}
