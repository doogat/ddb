//! `apply_schema` service verb + `describe_type` (PRD 00161 Phase 1).
//!
//! Declarative schema apply: parse a desired-schema YAML doc, diff it against
//! the live typedefs, and apply the resulting plan inside a single transaction.
//! The whole plan flushes as one git commit on success; a mid-plan failure rolls
//! the transaction back so nothing reaches git (PRD 00161 task 10 + task 11).

use crate::app_contract::{
    summarize_reindex_warnings, AppOutput, AppWarning, ApplySchemaCommand,
    SCHEMA_UNSUPPORTED_CHANGE,
};
use crate::error::{codes, DoogatError, ErrorValue, Result};
use crate::schema_diff::{self, plan::SchemaApplyReport};
use crate::sql_engine::SqlEngine;
use crate::traits::{GitBackend, IndexPort};
use crate::types::TableSchema;

use super::DoogatService;

impl<G: GitBackend, I: IndexPort> DoogatService<G, I> {
    /// Describe a type's live schema, or `None` if the type is not registered.
    ///
    /// Builds a fresh `SqlEngine` over the live index (refreshing it the same
    /// way `execute_sql` does when no transaction is open), then loads the
    /// typedef. Only the `table not found:` sentinel maps to `Ok(None)`; any
    /// other error propagates.
    pub fn describe_type(&mut self, type_name: &str) -> Result<Option<TableSchema>> {
        if self.txn.is_none() {
            self.ensure_fresh()?;
        }
        let mut engine = SqlEngine::new(&self.index, &self.repo);
        match engine.load_schema(type_name) {
            Ok(schema) => Ok(Some(schema)),
            Err(DoogatError::SqlEngine(msg)) if msg.starts_with("table not found:") => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// Apply a declarative desired-schema document.
    ///
    /// Atomic, not forward-recovery: the whole plan runs inside one transaction
    /// (task 10 + task 11). On success every op's git write — including a column
    /// rename's typedef + row moves — flushes as a single commit. On any op's
    /// failure the transaction rolls back, git HEAD is unchanged, and the error
    /// carries `SCHEMA_APPLY_PARTIAL` naming the ops that ran before the failure
    /// (now undone). Recovery is a clean re-apply.
    pub fn apply_schema(
        &mut self,
        cmd: ApplySchemaCommand,
    ) -> Result<AppOutput<SchemaApplyReport>> {
        let reindex_warnings = self.ensure_fresh()?;
        let doc = schema_diff::desired::SchemaDoc::from_yaml(&cmd.schema_doc)?;
        let live: Vec<Option<TableSchema>> = doc
            .types
            .iter()
            .map(|t| self.describe_type(&t.table_name))
            .collect::<Result<Vec<_>>>()?;
        let plan = schema_diff::diff(&doc, &live);

        let mut warnings: Vec<AppWarning> = plan
            .unsupported
            .iter()
            .map(|m| AppWarning {
                code: SCHEMA_UNSUPPORTED_CHANGE,
                message: m.clone(),
            })
            .collect();
        warnings.extend(summarize_reindex_warnings(reindex_warnings));

        if cmd.dry_run {
            return Ok(AppOutput {
                value: SchemaApplyReport::from_plan(&plan, true, false),
                warnings,
            });
        }

        if plan.is_empty() {
            return Ok(AppOutput {
                value: SchemaApplyReport::from_plan(&plan, false, false),
                warnings,
            });
        }

        if plan.has_destructive() && !cmd.allow_destructive {
            return Err(DoogatError::Structured {
                code: codes::SCHEMA_DESTRUCTIVE_BLOCKED,
                message:
                    "schema plan contains destructive operations (drop/rename); re-run with allow_destructive"
                        .to_string(),
                context: vec![],
            });
        }

        // Apply atomically (PRD 00161 task 10): buffer every DDL op's typedef
        // write in one transaction and flush them as a single git commit on
        // success. A mid-plan failure rolls the whole transaction back, so a
        // partially-applied plan never reaches git — superseding the Phase-1
        // per-op forward-recovery semantics.
        self.begin_transaction()?;
        let mut applied_kinds: Vec<String> = Vec::new();
        for op in &plan.ops {
            match self.execute_sql(&op.render_sql()) {
                Ok(_) => applied_kinds.push(op.kind().to_string()),
                Err(e) => {
                    // Discard the buffered writes and roll the SAVEPOINT back so
                    // nothing from this plan lands in git. The original op error
                    // is the meaningful one, but surface the rollback outcome too
                    // rather than asserting it succeeded: if the rollback itself
                    // fails the message must not claim a clean rollback (Drop is
                    // the backstop, reported here so the caller can react).
                    let rollback_outcome = match self.rollback_transaction() {
                        Ok(()) => "rolled back".to_string(),
                        Err(re) => {
                            format!("rollback ALSO failed ({re}); relying on Drop backstop")
                        }
                    };
                    return Err(DoogatError::Structured {
                        code: codes::SCHEMA_APPLY_PARTIAL,
                        message: format!(
                            "schema apply failed after {} of {} operations and {}: {}",
                            applied_kinds.len(),
                            plan.ops.len(),
                            rollback_outcome,
                            e
                        ),
                        context: vec![
                            (
                                "applied_ops".to_string(),
                                ErrorValue::List(applied_kinds.clone()),
                            ),
                            (
                                "failed_op".to_string(),
                                ErrorValue::String(op.kind().to_string()),
                            ),
                        ],
                    });
                }
            }
        }
        self.commit_transaction()?;

        Ok(AppOutput {
            value: SchemaApplyReport::from_plan(&plan, false, true),
            warnings,
        })
    }
}

#[cfg(test)]
mod tests {
    use tempfile::TempDir;

    fn fresh_svc() -> (TempDir, crate::service::DoogatService) {
        let tmp = TempDir::new().unwrap();
        let svc = crate::service::DoogatService::init(tmp.path()).unwrap();
        svc.reindex().unwrap();
        (tmp, svc)
    }

    /// Desired-schema YAML for type `widget` with a single frontmatter
    /// column `label`.
    const WIDGET_ONE_COLUMN: &str = "\
types:
  - name: widget
    columns:
      - name: label
        data_type: VARCHAR(255)
        zone: frontmatter
        required: true
";

    /// Desired-schema YAML for type `widget` with two columns: `label`
    /// (frontmatter) and `note` (body).
    const WIDGET_TWO_COLUMNS: &str = "\
types:
  - name: widget
    columns:
      - name: label
        data_type: VARCHAR(255)
        zone: frontmatter
        required: true
      - name: note
        data_type: TEXT
        zone: body
";

    /// Desired-schema YAML for type `widget` with THREE columns: `label`
    /// (frontmatter), `note` (body), and `extra` (body). Applying this over a
    /// live `widget` that has only `label` plans TWO `add_column` ops on the
    /// same existing type in one apply — the read-your-writes exerciser.
    const WIDGET_THREE_COLUMNS: &str = "\
types:
  - name: widget
    columns:
      - name: label
        data_type: VARCHAR(255)
        zone: frontmatter
        required: true
      - name: note
        data_type: TEXT
        zone: body
      - name: extra
        data_type: TEXT
        zone: body
";

    /// Desired-schema YAML for a DISTINCTIVE type `gadget` with a single
    /// body column `serial`. The distinctive names defeat a hardcoded
    /// `widget`/`label` literal: only a real parse of this doc yields them.
    const GADGET_ONE_COLUMN: &str = "\
types:
  - name: gadget
    columns:
      - name: serial
        data_type: TEXT
        zone: body
";

    /// Desired-schema YAML whose `types:` list contains the SAME type name
    /// (`widget`) twice — two CREATE entries for one type.
    const WIDGET_DUPLICATED: &str = "\
types:
  - name: widget
    columns:
      - name: label
        data_type: VARCHAR(255)
        zone: frontmatter
        required: true
  - name: widget
    columns:
      - name: label
        data_type: VARCHAR(255)
        zone: frontmatter
        required: true
";

    /// Desired-schema YAML for an existing `widget` (which starts with `label`)
    /// that renames `label` -> `caption` AND adds a `note` body column in ONE
    /// apply. The differ emits `RenameColumn` (additive partition, kept in doc
    /// order) followed by `AddColumn`, so this exercises a rename plus a second
    /// op flushing in a single transaction.
    const WIDGET_RENAME_AND_ADD: &str = "\
types:
  - name: widget
    columns:
      - name: caption
        data_type: VARCHAR(255)
        zone: frontmatter
        required: true
        rename_from: label
      - name: note
        data_type: TEXT
        zone: body
";

    /// Desired-schema YAML whose `types:` list FIRST renames `widget.label` ->
    /// `caption` (a valid `RenameColumn`) and THEN declares a DISTINCT type
    /// `gadget` TWICE. The differ emits, in order:
    ///   RenameColumn(widget) , CreateType(gadget) , CreateType(gadget)
    /// `RenameColumn` is not a DropColumn, so it stays in the additive partition
    /// at its doc position — BEFORE the duplicate `CreateType` that fails (the
    /// type already exists after the first create). The mid-plan failure lands
    /// AFTER the rename has run inside the transaction, so it proves the rename
    /// rolls back atomically with the rest of the plan.
    const WIDGET_RENAME_THEN_DUP_CREATE: &str = "\
types:
  - name: widget
    columns:
      - name: caption
        data_type: VARCHAR(255)
        zone: frontmatter
        required: true
        rename_from: label
  - name: gadget
    columns:
      - name: serial
        data_type: TEXT
        zone: body
  - name: gadget
    columns:
      - name: serial
        data_type: TEXT
        zone: body
";

    /// Desired-schema YAML for a HYPHENATED type `meeting-minutes` with a
    /// single HYPHENATED body column `long-desc`. Both names pass `SchemaDoc`
    /// validation (the validator deliberately accepts hyphens), so the apply
    /// must render quoted DDL the engine accepts and round-trips. With bare
    /// identifiers the SQL parser chokes on the `-`, the transactional apply
    /// rolls back, and the error is SCHEMA_APPLY_PARTIAL.
    const HYPHENATED_TYPE_AND_COLUMN: &str = "\
types:
  - name: meeting-minutes
    columns:
      - name: long-desc
        data_type: TEXT
        zone: body
";

    /// The same hyphenated `meeting-minutes` type plus a SECOND hyphenated body
    /// column `extra-notes`. Applied over the live one-column type it plans a
    /// single `add_column` op carrying hyphenated identifiers (table + column)
    /// into an `ALTER TABLE ... ADD COLUMN`.
    const HYPHENATED_TYPE_ADD_COLUMN: &str = "\
types:
  - name: meeting-minutes
    columns:
      - name: long-desc
        data_type: TEXT
        zone: body
      - name: extra-notes
        data_type: TEXT
        zone: body
";

    /// Renames `meeting-minutes.long-desc` -> `short-desc` via `rename_from`.
    /// Applied over the live hyphenated type it plans a destructive
    /// `rename_column` op whose table name AND both from/to column names are
    /// hyphenated identifiers.
    const HYPHENATED_RENAME: &str = "\
types:
  - name: meeting-minutes
    columns:
      - name: short-desc
        data_type: TEXT
        zone: body
        rename_from: long-desc
";

    /// A hyphenated type with two hyphenated columns and a `unique_together`
    /// over BOTH of them. The constraint renders inside the CreateType as
    /// `UNIQUE(\"long-desc\", \"extra-notes\")`; if those constraint columns are
    /// not quoted the parser rejects the `-` and the apply rolls back.
    const HYPHENATED_UNIQUE_TOGETHER: &str = "\
types:
  - name: meeting-minutes
    columns:
      - name: long-desc
        data_type: TEXT
        zone: body
      - name: extra-notes
        data_type: TEXT
        zone: body
    unique_together: [[long-desc, extra-notes]]
";

    /// Desired-schema YAML for a NORMAL (non-hyphenated, non-allowlisted) type
    /// `ledger` whose single body column name is the SQL reserved word `primary`.
    /// `primary` is a clean identifier character-wise (so `SchemaDoc` validation
    /// accepts it), but a BARE `primary` is rejected by the engine's SQL parser
    /// — it reads as the start of a `PRIMARY KEY` constraint, not a column name —
    /// so the apply only round-trips if the renderer double-quotes the
    /// identifier (forcing identifier interpretation). The name is neither
    /// hyphenated nor in any plausible allowlist, so this kills both a
    /// hyphen-only and a hardcoded-name-allowlist quoting impl: only a renderer
    /// that quotes EVERY identifier survives.
    const RESERVED_WORD_COLUMN: &str = "\
types:
  - name: ledger
    columns:
      - name: primary
        data_type: TEXT
        zone: body
";

    fn cmd(
        doc: &str,
        dry_run: bool,
        allow_destructive: bool,
    ) -> crate::app_contract::ApplySchemaCommand {
        crate::app_contract::ApplySchemaCommand {
            schema_doc: doc.to_string(),
            dry_run,
            allow_destructive,
        }
    }

    /// True iff `schema` declares a column named `name`.
    fn has_column(schema: &crate::types::TableSchema, name: &str) -> bool {
        schema.columns.iter().any(|c| c.name == name)
    }

    #[test]
    fn describe_type_returns_none_for_absent_type() {
        // A type that was never declared must describe as None, not an
        // empty-but-Some schema. Pins the absence signal.
        let (_tmp, mut svc) = fresh_svc();
        assert!(svc.describe_type("nope").unwrap().is_none());
    }

    #[test]
    fn dry_run_returns_plan_without_mutating() {
        // dry_run=true returns the plan it WOULD apply (dry_run flag set,
        // applied=false, ops present because there is work) and creates
        // nothing. An impl that ignores dry_run and applies anyway would be
        // caught by the post-condition: describe_type must still be None.
        let (_tmp, mut svc) = fresh_svc();
        let report = svc
            .apply_schema(cmd(WIDGET_ONE_COLUMN, true, false))
            .unwrap();
        assert!(report.value.dry_run);
        assert!(!report.value.applied);
        // The plan must be the real diff: exactly one create_type op for
        // `widget`, parsed from the doc — not a fabricated garbage op.
        assert_eq!(
            report.value.ops.len(),
            1,
            "creating one new type must plan exactly one op, got: {:?}",
            report.value.ops
        );
        assert_eq!(report.value.ops[0].kind, "create_type");
        assert_eq!(report.value.ops[0].table, "widget");
        // Nothing was created.
        assert!(svc.describe_type("widget").unwrap().is_none());
    }

    #[test]
    fn apply_creates_declared_type() {
        // dry_run=false applies the plan: applied=true, the plan is the real
        // diff (one create_type op for `gadget`), and afterwards the type
        // exists with its declared `serial` column present. The distinctive
        // `gadget`/`serial` names force a real parse of the doc — a hardcoded
        // `widget`/`label` literal cannot satisfy this.
        let (_tmp, mut svc) = fresh_svc();
        let report = svc
            .apply_schema(cmd(GADGET_ONE_COLUMN, false, false))
            .unwrap();
        assert!(report.value.applied);
        assert_eq!(
            report.value.ops.len(),
            1,
            "creating one new type must apply exactly one op, got: {:?}",
            report.value.ops
        );
        assert_eq!(report.value.ops[0].kind, "create_type");
        assert_eq!(report.value.ops[0].table, "gadget");

        let schema = svc
            .describe_type("gadget")
            .unwrap()
            .expect("gadget must exist after a non-dry-run apply");
        assert!(
            has_column(&schema, "serial"),
            "applied schema is missing declared column `serial`: {:?}",
            schema.columns
        );

        // Persistence cross-check, independent of describe_type (which is part
        // of the unit under test): a really-created type is a queryable table
        // in the live index. An impl that fakes apply/describe in process
        // memory without persisting the typedef cannot answer this — a SELECT
        // against an unregistered type errors.
        assert!(
            svc.execute_sql("SELECT serial FROM gadget").is_ok(),
            "an applied type must be a real, queryable table (persisted, not faked in memory)"
        );
    }

    #[test]
    fn add_only_drift_applies_without_allow_destructive() {
        // Adding a column to an existing type is NON-destructive: it must
        // apply even with allow_destructive=false. This defeats a blanket
        // "schema changed -> block" heuristic AND a blanket "existing type ->
        // empty no-op" heuristic, and proves convergence WITH pending work.
        let (_tmp, mut svc) = fresh_svc();
        svc.apply_schema(cmd(WIDGET_ONE_COLUMN, false, false))
            .unwrap();

        // Second apply: same type, one extra column. Non-destructive add.
        let report = svc
            .apply_schema(cmd(WIDGET_TWO_COLUMNS, false, false))
            .unwrap();
        assert!(
            report.value.applied,
            "adding a column must apply without allow_destructive"
        );
        assert!(
            report
                .value
                .ops
                .iter()
                .any(|op| op.kind == "add_column" && op.table == "widget"),
            "adding a column must plan an add_column op on widget, got: {:?}",
            report.value.ops
        );

        // The live schema now carries BOTH the original and the added column.
        let schema = svc
            .describe_type("widget")
            .unwrap()
            .expect("widget must exist after the add-column apply");
        assert!(
            has_column(&schema, "label"),
            "add-column apply must keep `label`: {:?}",
            schema.columns
        );
        assert!(
            has_column(&schema, "note"),
            "add-column apply must add `note`: {:?}",
            schema.columns
        );

        // Re-applying the same 2-column doc converges: nothing left to do.
        let report = svc
            .apply_schema(cmd(WIDGET_TWO_COLUMNS, false, false))
            .unwrap();
        assert!(
            !report.value.applied,
            "re-applying the converged 2-column doc must not report applied"
        );
        assert!(
            report.value.ops.is_empty(),
            "re-applying the converged 2-column doc must produce no ops, got: {:?}",
            report.value.ops
        );
    }

    #[test]
    fn reapply_same_doc_is_idempotent_noop() {
        // Re-applying a doc that already matches the live schema is a no-op:
        // applied=false and an empty ops list (nothing left to do). Guards an
        // impl that recreates the type or reports phantom ops on convergence.
        let (_tmp, mut svc) = fresh_svc();
        svc.apply_schema(cmd(WIDGET_ONE_COLUMN, false, false))
            .unwrap();

        let report = svc
            .apply_schema(cmd(WIDGET_ONE_COLUMN, false, false))
            .unwrap();
        assert!(
            !report.value.applied,
            "re-applying an already-matching doc must not report applied"
        );
        assert!(
            report.value.ops.is_empty(),
            "re-applying an already-matching doc must produce no ops, got: {:?}",
            report.value.ops
        );
    }

    #[test]
    fn destructive_drop_without_allow_destructive_is_blocked_and_mutates_nothing() {
        // Live `widget` has `label` + `note`. A desired doc with only `label`
        // implies dropping `note` (destructive). Without allow_destructive,
        // the apply must fail with SCHEMA_DESTRUCTIVE_BLOCKED and leave the
        // live schema untouched (note still present).
        let (_tmp, mut svc) = fresh_svc();
        svc.apply_schema(cmd(WIDGET_TWO_COLUMNS, false, false))
            .unwrap();

        let err = svc
            .apply_schema(cmd(WIDGET_ONE_COLUMN, false, false))
            .expect_err("dropping a column without allow_destructive must error");
        match err {
            crate::error::DoogatError::Structured { code, .. } => {
                assert_eq!(code, crate::error::codes::SCHEMA_DESTRUCTIVE_BLOCKED);
            }
            other => panic!("expected Structured SCHEMA_DESTRUCTIVE_BLOCKED, got: {other:?}"),
        }

        // No mutation: `note` must still be there.
        let schema = svc
            .describe_type("widget")
            .unwrap()
            .expect("widget must still exist after a blocked destructive apply");
        assert!(
            has_column(&schema, "note"),
            "blocked destructive apply must not drop `note`: {:?}",
            schema.columns
        );
    }

    #[test]
    fn partial_apply_rolls_back_atomically_then_reapply_creates() {
        // PRD 00161 Phase 2 (task 10): apply is now ATOMIC. A doc that declares
        // `widget` twice creates it on the first op and fails on the second
        // (the type now exists). Under transactional apply the WHOLE plan rolls
        // back: the error is still SCHEMA_APPLY_PARTIAL, but the first op's
        // create is UNDONE — `widget` must be ABSENT afterwards (git unchanged),
        // superseding the Phase-1 forward-recovery behavior where the first op
        // persisted. A fresh single-`widget` apply then creates it cleanly.
        let (_tmp, mut svc) = fresh_svc();

        let err = svc
            .apply_schema(cmd(WIDGET_DUPLICATED, false, false))
            .expect_err("a doc declaring the same type twice must fail mid-plan");
        match err {
            crate::error::DoogatError::Structured { code, context, .. } => {
                assert_eq!(code, crate::error::codes::SCHEMA_APPLY_PARTIAL);
                // The error still reports which ops ran before the failure
                // (now rolled back), keyed `applied_ops`. A fabricated
                // empty-context error fails this.
                let applied_ops = context
                    .iter()
                    .find(|(k, _)| k == "applied_ops")
                    .map(|(_, v)| v)
                    .expect("SCHEMA_APPLY_PARTIAL must carry an `applied_ops` context entry");
                match applied_ops {
                    crate::error::ErrorValue::List(list) => assert!(
                        !list.is_empty(),
                        "`applied_ops` must list the ops that ran before the failure"
                    ),
                    other => {
                        panic!("`applied_ops` must be an ErrorValue::List, got: {other:?}")
                    }
                }
            }
            other => panic!("expected Structured SCHEMA_APPLY_PARTIAL, got: {other:?}"),
        }

        // ATOMIC ROLLBACK: the first op's create is undone — `widget` is ABSENT.
        // The Phase-1 forward-recovery code left it persisted; this assertion is
        // the behavioral pin that the apply is now transactional.
        assert!(
            svc.describe_type("widget").unwrap().is_none(),
            "atomic apply must roll the partial create back — widget must be absent"
        );

        // A fresh single-widget apply now creates it from scratch.
        let report = svc
            .apply_schema(cmd(WIDGET_ONE_COLUMN, false, false))
            .unwrap();
        assert!(report.value.applied, "fresh re-apply must create widget");
        assert!(
            svc.describe_type("widget").unwrap().is_some(),
            "widget must exist after the clean re-apply"
        );
    }

    #[test]
    fn apply_failure_leaves_git_head_unchanged() {
        // The atomicity contract at the git layer: a mid-plan failure must
        // leave the repository's HEAD commit exactly where it was — no typedef
        // from the partially-applied plan may survive in git. Captures the
        // HEAD oid before/after the failing apply and asserts equality.
        let (_tmp, mut svc) = fresh_svc();
        let head_before = svc.repo.head_oid().unwrap().0;

        let err = svc
            .apply_schema(cmd(WIDGET_DUPLICATED, false, false))
            .expect_err("the duplicated-type doc must fail mid-plan");
        assert!(
            matches!(err, crate::error::DoogatError::Structured { .. }),
            "expected a Structured error, got: {err:?}"
        );

        let head_after = svc.repo.head_oid().unwrap().0;
        assert_eq!(
            head_before, head_after,
            "atomic apply must leave git HEAD unchanged on a mid-plan failure"
        );
    }

    #[test]
    fn multi_add_column_one_apply_preserves_every_column() {
        // Two `add_column` ops on the SAME existing type in ONE apply must BOTH
        // survive. Under transactional apply each op's typedef write is buffered
        // (not committed), so the second op's schema read must see the first
        // op's buffered column (read-your-writes) — otherwise the second op
        // reads the stale pre-buffer typedef and overwrites the first, silently
        // losing a column. Live `widget` starts with `label`; the 3-column doc
        // adds `note` and `extra` in one apply.
        let (_tmp, mut svc) = fresh_svc();
        svc.apply_schema(cmd(WIDGET_ONE_COLUMN, false, false))
            .unwrap();

        let report = svc
            .apply_schema(cmd(WIDGET_THREE_COLUMNS, false, false))
            .unwrap();
        assert!(report.value.applied, "adding two columns must apply");
        let add_ops = report
            .value
            .ops
            .iter()
            .filter(|op| op.kind == "add_column" && op.table == "widget")
            .count();
        assert_eq!(
            add_ops, 2,
            "adding two new columns must plan two add_column ops, got: {:?}",
            report.value.ops
        );

        // Every column survives in the persisted typedef — the read-your-writes
        // guarantee. A buffer-blind second op would drop `note`.
        let schema = svc
            .describe_type("widget")
            .unwrap()
            .expect("widget must exist after the multi-add apply");
        for col in ["label", "note", "extra"] {
            assert!(
                has_column(&schema, col),
                "multi-add apply must preserve `{col}`: {:?}",
                schema.columns
            );
        }

        // The materialized table is consistent too: both added columns are
        // queryable (proves the deferred rematerialize ran against the
        // committed typedef, not a stale one).
        assert!(
            svc.execute_sql("SELECT note, extra FROM widget").is_ok(),
            "both added columns must be queryable on the materialized table"
        );
    }

    #[test]
    fn apply_with_rename_then_failure_rolls_back_atomically() {
        // The bug this PRD 00161 cycle-1 rework fixes: a column rename used to
        // commit IMMEDIATELY (its own git commit), ignoring the open apply
        // transaction, so a mid-plan failure AFTER the rename stranded a
        // half-applied migration in git. With the rename routed through the
        // transaction buffer, a plan that renames `widget.label` -> `caption`
        // and THEN fails (duplicate `gadget` create) must leave git HEAD exactly
        // where it was AND leave the rename un-applied: `label` still present,
        // `caption` absent.
        let (_tmp, mut svc) = fresh_svc();
        svc.apply_schema(cmd(WIDGET_ONE_COLUMN, false, false))
            .unwrap();
        // Sanity: pre-state has `label`, not `caption`.
        let before = svc.describe_type("widget").unwrap().unwrap();
        assert!(has_column(&before, "label"));
        assert!(!has_column(&before, "caption"));

        let head_before = svc.repo.head_oid().unwrap().0;

        let err = svc
            // allow_destructive=true: a rename is destructive, so the plan would
            // otherwise be blocked before any op runs.
            .apply_schema(cmd(WIDGET_RENAME_THEN_DUP_CREATE, false, true))
            .expect_err("rename + duplicate-create must fail mid-plan");
        assert!(
            matches!(err, crate::error::DoogatError::Structured { .. }),
            "expected a Structured error, got: {err:?}"
        );
        // The partial-apply error surfaces the rollback outcome rather than
        // swallowing it (cycle-1 finding C): on the success path the message
        // reports a clean rollback.
        if let crate::error::DoogatError::Structured { message, .. } = &err {
            assert!(
                message.contains("rolled back"),
                "partial-apply error must surface the rollback outcome: {message}"
            );
        }

        // GIT ATOMICITY: HEAD is unchanged — no commit from the rolled-back plan
        // (the pre-fix immediate rename commit would have advanced HEAD here).
        let head_after = svc.repo.head_oid().unwrap().0;
        assert_eq!(
            head_before, head_after,
            "a rename inside a failed apply must leave git HEAD unchanged"
        );

        // THE RENAME DID NOT LAND: `label` is still there, `caption` is absent.
        let after = svc
            .describe_type("widget")
            .unwrap()
            .expect("widget must still exist after the rolled-back apply");
        assert!(
            has_column(&after, "label"),
            "rolled-back rename must keep the old column `label`: {:?}",
            after.columns
        );
        assert!(
            !has_column(&after, "caption"),
            "rolled-back rename must NOT have applied `caption`: {:?}",
            after.columns
        );
    }

    #[test]
    fn apply_renaming_and_adding_produces_single_commit() {
        // A success plan that renames a column AND adds another in one apply must
        // produce EXACTLY ONE new git commit, not two. Before the fix the rename
        // committed immediately and the buffered transaction committed the add
        // separately -> two commits. We assert HEAD advanced by exactly one
        // commit: the new HEAD's first parent is the pre-apply HEAD.
        use crate::traits::GitHistory;

        let (_tmp, mut svc) = fresh_svc();
        svc.apply_schema(cmd(WIDGET_ONE_COLUMN, false, false))
            .unwrap();

        let head_before = svc.repo.head_oid().unwrap().0;

        let report = svc
            // allow_destructive=true because a rename is destructive.
            .apply_schema(cmd(WIDGET_RENAME_AND_ADD, false, true))
            .unwrap();
        assert!(report.value.applied, "the rename+add plan must apply");
        assert!(
            report
                .value
                .ops
                .iter()
                .any(|op| op.kind == "rename_column" && op.table == "widget"),
            "the plan must contain a rename_column op, got: {:?}",
            report.value.ops
        );
        assert!(
            report
                .value
                .ops
                .iter()
                .any(|op| op.kind == "add_column" && op.table == "widget"),
            "the plan must contain an add_column op, got: {:?}",
            report.value.ops
        );

        let head_after = svc.repo.head_oid().unwrap().0;
        assert_ne!(
            head_before, head_after,
            "a non-empty apply must advance HEAD"
        );
        // Exactly one commit added: the new HEAD's first parent is the old HEAD.
        let parent = svc.repo.commit_parent_oid(&head_after, 0).unwrap();
        assert_eq!(
            parent, head_before,
            "rename+add must flush as ONE commit (new HEAD parent == pre-apply HEAD), not two"
        );

        // Both the rename and the add landed: `caption` (renamed) and `note`
        // (added) are present, `label` (old name) is gone.
        let schema = svc.describe_type("widget").unwrap().unwrap();
        assert!(has_column(&schema, "caption"), "{:?}", schema.columns);
        assert!(has_column(&schema, "note"), "{:?}", schema.columns);
        assert!(!has_column(&schema, "label"), "{:?}", schema.columns);
        // Materialized table is consistent: the renamed + added columns query.
        assert!(
            svc.execute_sql("SELECT caption, note FROM widget").is_ok(),
            "renamed and added columns must be queryable on the materialized table"
        );
    }

    #[test]
    fn apply_hyphenated_type_and_column_succeeds_and_is_idempotent() {
        // Regression for the schema-apply DDL quoting bug. A type and a column
        // whose names contain hyphens pass SchemaDoc validation, so the apply
        // MUST render quoted DDL the engine accepts and round-trips. Before the
        // fix the rendered DDL is bare (`CREATE TABLE meeting-minutes (...)`),
        // the SQL parser rejects the `-`, the transactional apply rolls back,
        // and the error is SCHEMA_APPLY_PARTIAL. dry_run=false drives the real
        // DDL through the engine, so a bare-identifier impl fails here.
        let (_tmp, mut svc) = fresh_svc();

        let report = svc
            .apply_schema(cmd(HYPHENATED_TYPE_AND_COLUMN, false, false))
            .expect("applying a hyphenated type+column must succeed, not fail mid-plan");
        assert!(
            report.value.applied,
            "a hyphenated type+column apply must report applied=true (no SCHEMA_APPLY_PARTIAL)"
        );
        assert_eq!(
            report.value.ops.len(),
            1,
            "creating one hyphenated type must plan exactly one op, got: {:?}",
            report.value.ops
        );
        assert_eq!(report.value.ops[0].kind, "create_type");
        assert_eq!(report.value.ops[0].table, "meeting-minutes");

        // The type really exists with its hyphenated column: proof the quoted
        // DDL round-tripped and the engine stored the unquoted inner names.
        let schema = svc
            .describe_type("meeting-minutes")
            .unwrap()
            .expect("meeting-minutes must exist after a non-dry-run apply");
        assert!(
            has_column(&schema, "long-desc"),
            "applied schema is missing the declared hyphenated column `long-desc`: {:?}",
            schema.columns
        );

        // Re-applying the identical doc converges to a no-op: empty plan,
        // applied=false. Guards against a non-idempotent re-render.
        let report = svc
            .apply_schema(cmd(HYPHENATED_TYPE_AND_COLUMN, false, false))
            .unwrap();
        assert!(
            !report.value.applied,
            "re-applying the converged hyphenated doc must not report applied"
        );
        assert!(
            report.value.ops.is_empty(),
            "re-applying the converged hyphenated doc must produce no ops, got: {:?}",
            report.value.ops
        );
    }

    #[test]
    fn apply_adds_hyphenated_column_to_existing_hyphenated_type() {
        // ALTER path: a hyphenated column added to an existing hyphenated type
        // renders `ALTER TABLE "meeting-minutes" ADD COLUMN "extra-notes" TEXT`.
        // Both identifiers must be quoted or the parser rejects the `-` and the
        // apply rolls back with SCHEMA_APPLY_PARTIAL. Non-destructive, so it
        // must apply without allow_destructive.
        let (_tmp, mut svc) = fresh_svc();
        svc.apply_schema(cmd(HYPHENATED_TYPE_AND_COLUMN, false, false))
            .unwrap();

        let report = svc
            .apply_schema(cmd(HYPHENATED_TYPE_ADD_COLUMN, false, false))
            .expect("adding a hyphenated column must succeed, not fail mid-plan");
        assert!(
            report.value.applied,
            "adding a hyphenated column must apply"
        );
        assert!(
            report
                .value
                .ops
                .iter()
                .any(|op| op.kind == "add_column" && op.table == "meeting-minutes"),
            "must plan an add_column op on the hyphenated type, got: {:?}",
            report.value.ops
        );

        let schema = svc
            .describe_type("meeting-minutes")
            .unwrap()
            .expect("meeting-minutes must exist after the add-column apply");
        for col in ["long-desc", "extra-notes"] {
            assert!(
                has_column(&schema, col),
                "add-column apply must keep/add hyphenated column `{col}`: {:?}",
                schema.columns
            );
        }
    }

    #[test]
    fn apply_renames_hyphenated_column_on_hyphenated_type() {
        // Destructive rename path: `meeting-minutes.long-desc` -> `short-desc`
        // renders `ALTER TABLE "meeting-minutes" RENAME COLUMN "long-desc" TO
        // "short-desc"`. The table name and BOTH column names are hyphenated, so
        // all three must be quoted for the rename to apply. allow_destructive
        // because a rename is destructive.
        let (_tmp, mut svc) = fresh_svc();
        svc.apply_schema(cmd(HYPHENATED_TYPE_AND_COLUMN, false, false))
            .unwrap();

        let report = svc
            .apply_schema(cmd(HYPHENATED_RENAME, false, true))
            .expect("renaming a hyphenated column must succeed, not fail mid-plan");
        assert!(report.value.applied, "the hyphenated rename must apply");
        assert!(
            report
                .value
                .ops
                .iter()
                .any(|op| op.kind == "rename_column" && op.table == "meeting-minutes"),
            "must plan a rename_column op on the hyphenated type, got: {:?}",
            report.value.ops
        );

        let schema = svc
            .describe_type("meeting-minutes")
            .unwrap()
            .expect("meeting-minutes must exist after the rename apply");
        assert!(
            has_column(&schema, "short-desc"),
            "rename must produce the new hyphenated column `short-desc`: {:?}",
            schema.columns
        );
        assert!(
            !has_column(&schema, "long-desc"),
            "rename must remove the old hyphenated column `long-desc`: {:?}",
            schema.columns
        );
    }

    #[test]
    fn apply_hyphenated_unique_together_succeeds() {
        // unique_together over hyphenated columns renders inside the CreateType
        // as `UNIQUE("long-desc", "extra-notes")`. Those constraint column names
        // are identifiers and must be quoted independently of the column
        // definitions; an unquoted `UNIQUE(long-desc, ...)` makes the parser
        // reject the `-` and the apply rolls back with SCHEMA_APPLY_PARTIAL.
        // Apply success is the signal that the UNIQUE() identifiers rendered
        // quoted.
        let (_tmp, mut svc) = fresh_svc();

        let report = svc
            .apply_schema(cmd(HYPHENATED_UNIQUE_TOGETHER, false, false))
            .expect("a hyphenated unique_together create must succeed, not fail mid-plan");
        assert!(
            report.value.applied,
            "a hyphenated unique_together create must apply"
        );

        let schema = svc
            .describe_type("meeting-minutes")
            .unwrap()
            .expect("meeting-minutes must exist after the unique_together apply");
        for col in ["long-desc", "extra-notes"] {
            assert!(
                has_column(&schema, col),
                "unique_together create must declare hyphenated column `{col}`: {:?}",
                schema.columns
            );
        }
    }

    #[test]
    fn apply_reserved_word_column_succeeds_and_is_idempotent() {
        // The ROBUST kill for the DDL-quoting contract. A column named with a SQL
        // reserved word (`primary`) on a NORMAL, non-hyphenated, non-allowlisted
        // type (`ledger`). The engine's SQL parser rejects a BARE `primary` (it
        // reads as the start of a `PRIMARY KEY` constraint, not a column name),
        // so the only way this apply round-trips is if the renderer double-quotes
        // the identifier. Because the name is neither hyphenated nor in any
        // plausible allowlist, this fails against BOTH a hyphen-only quoting impl
        // and a hardcoded-name-allowlist impl — only a renderer that quotes EVERY
        // identifier passes. Unlike a render golden, this exercises the real
        // engine parser, so no allowlist memorization can fake the pass.
        // dry_run=false drives the real DDL through the engine.
        let (_tmp, mut svc) = fresh_svc();

        let report = svc
            .apply_schema(cmd(RESERVED_WORD_COLUMN, false, false))
            .expect("applying a reserved-word column must succeed, not fail mid-plan");
        assert!(
            report.value.applied,
            "a reserved-word column apply must report applied=true (no SCHEMA_APPLY_PARTIAL)"
        );
        assert_eq!(
            report.value.ops.len(),
            1,
            "creating one type must plan exactly one op, got: {:?}",
            report.value.ops
        );
        assert_eq!(report.value.ops[0].kind, "create_type");
        assert_eq!(report.value.ops[0].table, "ledger");

        // The reserved-word column persists: proof the quoted DDL round-tripped
        // and the engine stored the unquoted inner name.
        let schema = svc
            .describe_type("ledger")
            .unwrap()
            .expect("ledger must exist after a non-dry-run apply");
        assert!(
            has_column(&schema, "primary"),
            "applied schema is missing the reserved-word column `primary`: {:?}",
            schema.columns
        );

        // Re-applying the identical doc converges to a no-op: empty plan,
        // applied=false. Guards against a non-idempotent re-render.
        let report = svc
            .apply_schema(cmd(RESERVED_WORD_COLUMN, false, false))
            .unwrap();
        assert!(
            !report.value.applied,
            "re-applying the converged reserved-word doc must not report applied"
        );
        assert!(
            report.value.ops.is_empty(),
            "re-applying the converged reserved-word doc must produce no ops, got: {:?}",
            report.value.ops
        );
    }

    /// Desired-schema YAML for `widget` with one `unique_together` constraint
    /// over `label`.
    const WIDGET_UNIQUE_LABEL: &str = "\
types:
  - name: widget
    columns:
      - name: label
        data_type: VARCHAR(255)
        zone: frontmatter
        required: true
    unique_together: [[label]]
";

    /// Desired-schema YAML that, applied over `WIDGET_ONE_COLUMN`, adds a new
    /// `code` column AND a `unique_together` over that SAME new column in one
    /// apply. The differ orders `AddColumn` before `AddUniqueConstraint`
    /// (schema_diff/differ.rs), so this exercises the in-transaction ordering
    /// where the unique-constraint handler's duplicate-check SELECT must see
    /// a column the live materialized table does not have yet (rematerialize
    /// is deferred to commit inside a transaction).
    const WIDGET_ADD_COLUMN_WITH_UNIQUE: &str = "\
types:
  - name: widget
    columns:
      - name: label
        data_type: VARCHAR(255)
        zone: frontmatter
        required: true
      - name: code
        data_type: VARCHAR(255)
        zone: frontmatter
    unique_together: [[code]]
";

    /// Desired-schema YAML that, applied over `WIDGET_UNIQUE_LABEL`, renames
    /// the constrained column `label` -> `caption` AND keeps a
    /// `unique_together` over the renamed column, in one apply. The differ
    /// compares `unique_together` by column NAME set, so renaming the
    /// constrained column makes the desired and current constraint sets
    /// disjoint (`[caption]` vs `[label]`): the differ emits BOTH a
    /// `DropUniqueConstraint([label])` and an `AddUniqueConstraint([caption])`,
    /// after the `RenameColumn` that `apply_renames` already queued first.
    const WIDGET_RENAME_LABEL_TO_CAPTION_KEEP_UNIQUE: &str = "\
types:
  - name: widget
    columns:
      - name: caption
        data_type: VARCHAR(255)
        zone: frontmatter
        required: true
        rename_from: label
    unique_together: [[caption]]
";

    #[test]
    fn apply_renames_unique_constrained_column_and_keeps_constraint_in_one_apply() {
        // Regression (PRD 00184 task 8, BOB): the documented planner
        // postpones a RenameColumn's rematerialize to commit, while
        // AddUniqueConstraint validates its destination column against the
        // BUFFERED typedef immediately. Renaming a unique-constrained column
        // and re-declaring the constraint under the new name, in one apply,
        // must converge, preserve the pre-existing row, commit as ONE
        // commit, and still enforce uniqueness on the renamed column
        // afterward.
        use crate::traits::GitHistory;

        let (_tmp, mut svc) = fresh_svc();
        svc.apply_schema(cmd(WIDGET_ONE_COLUMN, false, false))
            .unwrap();
        svc.execute_sql("INSERT INTO widget (label) VALUES ('alpha')")
            .unwrap();
        svc.apply_schema(cmd(WIDGET_UNIQUE_LABEL, false, false))
            .unwrap();

        let head_before = svc.repo.head_oid().unwrap().0;
        let report = svc
            .apply_schema(cmd(WIDGET_RENAME_LABEL_TO_CAPTION_KEEP_UNIQUE, false, true))
            .expect(
                "renaming a unique-constrained column and keeping the constraint must converge, not fail mid-plan",
            );
        assert!(
            report.value.applied,
            "the rename-plus-reconstrain apply must apply"
        );
        assert!(
            report
                .value
                .ops
                .iter()
                .any(|op| op.kind == "rename_column" && op.table == "widget"),
            "the plan must contain a rename_column op, got: {:?}",
            report.value.ops
        );
        assert!(
            report
                .value
                .ops
                .iter()
                .any(|op| op.kind == "add_unique_constraint" && op.table == "widget"),
            "the plan must contain an add_unique_constraint op, got: {:?}",
            report.value.ops
        );

        // One commit: rename + drop/add unique constraint flush atomically.
        let head_after = svc.repo.head_oid().unwrap().0;
        assert_ne!(
            head_before, head_after,
            "a non-empty apply must advance HEAD"
        );
        let parent = svc.repo.commit_parent_oid(&head_after, 0).unwrap();
        assert_eq!(
            parent, head_before,
            "the rename-plus-reconstrain apply must flush as ONE commit"
        );

        // The pre-existing row survives the rename, under the new name.
        match svc
            .execute_sql("SELECT caption FROM widget")
            .expect("querying widget by its new column name must succeed")
        {
            crate::sql_engine::SqlResult::Rows { rows, .. } => {
                assert_eq!(
                    rows,
                    vec![vec!["alpha".to_string()]],
                    "the pre-existing row must survive the rename intact, got: {rows:?}"
                );
            }
            other => panic!("expected Rows from a SELECT, got: {other:?}"),
        }

        let schema = svc
            .describe_type("widget")
            .unwrap()
            .expect("widget must exist after the apply");
        assert_eq!(
            schema.unique_together,
            Some(vec![vec!["caption".to_string()]]),
            "typedef must record the constraint under the renamed column"
        );

        // The constraint is enforced on the renamed column afterward.
        assert!(
            svc.execute_sql("INSERT INTO widget (caption) VALUES ('alpha')")
                .is_err(),
            "the live unique index must reject a duplicate `caption` after the rename"
        );
    }

    #[test]
    fn apply_rename_with_unique_over_existing_duplicate_data_still_rejects() {
        // Companion to the convergence test above: renaming a column into a
        // unique_together re-add must NOT let a pre-existing duplicate slip
        // through just because the rename defers rematerialize (the same
        // live-column-absent signal task 6's fix reads to skip the
        // duplicate-check SELECT for a brand-new column). Two existing rows
        // share `label='dup'` BEFORE the rename; the renamed-and-reconstrained
        // apply must still error, not silently accept the duplicate.
        let (_tmp, mut svc) = fresh_svc();
        svc.apply_schema(cmd(WIDGET_ONE_COLUMN, false, false))
            .unwrap();
        svc.execute_sql("INSERT INTO widget (label) VALUES ('dup')")
            .unwrap();
        svc.execute_sql("INSERT INTO widget (label) VALUES ('dup')")
            .unwrap();

        let err = svc
            .apply_schema(cmd(WIDGET_RENAME_LABEL_TO_CAPTION_KEEP_UNIQUE, false, true))
            .expect_err(
                "renaming a column with pre-existing duplicate data into a unique_together re-add must error",
            );
        match err {
            crate::error::DoogatError::Structured { code, .. } => {
                assert_eq!(code, crate::error::codes::SCHEMA_APPLY_PARTIAL);
            }
            other => panic!("expected Structured SCHEMA_APPLY_PARTIAL, got: {other:?}"),
        }

        let schema = svc
            .describe_type("widget")
            .unwrap()
            .expect("widget must still exist after a failed apply");
        assert_eq!(
            schema.unique_together, None,
            "a failed apply must not partially record the constraint"
        );
    }

    #[test]
    fn apply_adds_column_and_unique_together_over_it_in_one_apply() {
        // Regression (PRD 00184 task 6, ALICE): AddColumn only buffers the
        // typedef and defers the table rebuild to commit
        // (ddl/alter.rs rematerialize_or_defer). A unique constraint added
        // over that SAME new column, in the same apply, must not fail with
        // SCHEMA_APPLY_PARTIAL from a duplicate-check SELECT against the
        // not-yet-rematerialized live table.
        let (_tmp, mut svc) = fresh_svc();
        svc.apply_schema(cmd(WIDGET_ONE_COLUMN, false, false))
            .unwrap();
        svc.execute_sql("INSERT INTO widget (label) VALUES ('alpha')")
            .unwrap();

        let report = svc
            .apply_schema(cmd(WIDGET_ADD_COLUMN_WITH_UNIQUE, false, false))
            .expect(
                "adding a column and a unique_together over it in one apply must succeed, not fail mid-plan",
            );
        assert!(
            report.value.applied,
            "adding a column plus unique_together over it must apply"
        );
        assert!(
            report
                .value
                .ops
                .iter()
                .any(|op| op.kind == "add_column" && op.table == "widget"),
            "the plan must contain an add_column op, got: {:?}",
            report.value.ops
        );
        assert!(
            report
                .value
                .ops
                .iter()
                .any(|op| op.kind == "add_unique_constraint" && op.table == "widget"),
            "the plan must contain an add_unique_constraint op, got: {:?}",
            report.value.ops
        );

        let schema = svc
            .describe_type("widget")
            .unwrap()
            .expect("widget must exist after the apply");
        assert!(
            has_column(&schema, "code"),
            "the new `code` column must be recorded in the typedef"
        );
        assert_eq!(
            schema.unique_together,
            Some(vec![vec!["code".to_string()]]),
            "typedef must record the new unique_together constraint over `code`"
        );

        // The constraint is enforced on the live (now rematerialized) table.
        svc.execute_sql("INSERT INTO widget (label, code) VALUES ('beta', 'x')")
            .unwrap();
        assert!(
            svc.execute_sql("INSERT INTO widget (label, code) VALUES ('gamma', 'x')")
                .is_err(),
            "the live unique index over the new column must reject a duplicate `code`"
        );
    }

    #[test]
    fn apply_adds_unique_together_to_existing_type_and_enforces_it() {
        // Happy path (PRD 00184 task 3): a unique_together added to an
        // EXISTING type (not at CREATE time, which 00161 already covers)
        // migrates the live table and the constraint is actually enforced
        // afterward -- not just recorded in the typedef.
        use crate::traits::GitHistory;

        let (_tmp, mut svc) = fresh_svc();
        svc.apply_schema(cmd(WIDGET_ONE_COLUMN, false, false))
            .unwrap();
        svc.execute_sql("INSERT INTO widget (label) VALUES ('alpha')")
            .unwrap();

        let head_before = svc.repo.head_oid().unwrap().0;
        let report = svc
            .apply_schema(cmd(WIDGET_UNIQUE_LABEL, false, false))
            .expect("adding a unique_together to an existing type must succeed, not fail mid-plan");
        assert!(report.value.applied, "adding a unique_together must apply");
        assert!(
            report
                .value
                .ops
                .iter()
                .any(|op| op.kind == "add_unique_constraint" && op.table == "widget"),
            "the plan must contain an add_unique_constraint op, got: {:?}",
            report.value.ops
        );

        // Single-commit atomic (PRD 00161 apply contract): one new commit,
        // not a stray git write ahead of the buffered transaction.
        let head_after = svc.repo.head_oid().unwrap().0;
        assert_ne!(
            head_before, head_after,
            "a non-empty apply must advance HEAD"
        );
        let parent = svc.repo.commit_parent_oid(&head_after, 0).unwrap();
        assert_eq!(
            parent, head_before,
            "add_unique_constraint must flush as ONE commit (new HEAD parent == pre-apply HEAD)"
        );

        let schema = svc
            .describe_type("widget")
            .unwrap()
            .expect("widget must exist after the unique_together apply");
        assert_eq!(
            schema.unique_together,
            Some(vec![vec!["label".to_string()]]),
            "typedef must record the new unique_together constraint"
        );

        // The constraint is enforced on the live materialized table: a
        // duplicate `label` insert must now be rejected, not silently kept.
        assert!(
            svc.execute_sql("INSERT INTO widget (label) VALUES ('alpha')")
                .is_err(),
            "the live unique index must reject a duplicate `label` after the migration"
        );
    }

    #[test]
    fn reapply_unique_together_doc_is_idempotent_noop() {
        // Edge case: re-applying the same desired schema after the
        // constraint already landed converges to an empty plan.
        let (_tmp, mut svc) = fresh_svc();
        svc.apply_schema(cmd(WIDGET_ONE_COLUMN, false, false))
            .unwrap();
        svc.apply_schema(cmd(WIDGET_UNIQUE_LABEL, false, false))
            .unwrap();

        let report = svc
            .apply_schema(cmd(WIDGET_UNIQUE_LABEL, false, false))
            .unwrap();
        assert!(
            !report.value.applied,
            "re-applying the converged unique_together doc must not report applied"
        );
        assert!(
            report.value.ops.is_empty(),
            "re-applying the converged unique_together doc must produce no ops, got: {:?}",
            report.value.ops
        );
    }

    #[test]
    fn apply_unique_together_on_existing_duplicate_data_fails_clearly_and_mutates_nothing() {
        // Error case: adding a unique_together to a type that already holds
        // duplicate rows must fail with a structured, non-silent error (not
        // a panic, not a silently-skipped op), and leave the typedef's
        // unique_together untouched -- no partial write.
        let (_tmp, mut svc) = fresh_svc();
        svc.apply_schema(cmd(WIDGET_ONE_COLUMN, false, false))
            .unwrap();
        svc.execute_sql("INSERT INTO widget (label) VALUES ('dup')")
            .unwrap();
        svc.execute_sql("INSERT INTO widget (label) VALUES ('dup')")
            .unwrap();

        let err = svc
            .apply_schema(cmd(WIDGET_UNIQUE_LABEL, false, false))
            .expect_err("adding a unique_together over existing duplicate rows must error");
        // apply_schema wraps every mid-plan op failure as SCHEMA_APPLY_PARTIAL
        // (see the atomic-apply rollback above); the handler's own
        // UNIQUE_VIOLATION message is folded into this error's text.
        match err {
            crate::error::DoogatError::Structured { code, message, .. } => {
                assert_eq!(code, crate::error::codes::SCHEMA_APPLY_PARTIAL);
                assert!(
                    message.contains("duplicate"),
                    "error message must name the duplicate-data cause, got: {message}"
                );
            }
            other => panic!("expected Structured SCHEMA_APPLY_PARTIAL, got: {other:?}"),
        }

        let schema = svc
            .describe_type("widget")
            .unwrap()
            .expect("widget must still exist after a failed unique_together apply");
        assert_eq!(
            schema.unique_together, None,
            "a failed unique_together apply must not partially record the constraint"
        );
    }

    /// Desired-schema YAML for `widget` with a TEXT `code` column, no
    /// uniqueness yet -- the baseline before the combined type-narrowing +
    /// unique_together apply below.
    const WIDGET_TEXT_CODE: &str = "\
types:
  - name: widget
    columns:
      - name: label
        data_type: VARCHAR(255)
        zone: frontmatter
        required: true
      - name: code
        data_type: TEXT
        zone: frontmatter
";

    /// Same `widget`, but `code` is now declared INTEGER AND carries a
    /// `unique_together` over it in the SAME apply -- an unsupported
    /// TEXT -> INTEGER conversion combined with a constraint add.
    const WIDGET_CODE_TO_INTEGER_WITH_UNIQUE: &str = "\
types:
  - name: widget
    columns:
      - name: label
        data_type: VARCHAR(255)
        zone: frontmatter
        required: true
      - name: code
        data_type: INTEGER
        zone: frontmatter
    unique_together: [[code]]
";

    #[test]
    fn apply_unsupported_type_narrowing_combined_with_unique_rejects_atomically() {
        // Regression (PRD 00184 task 6, BOB): a preflight for a lossy type
        // change reads live SQLite values, but rematerialization after a
        // combined transformation happens only at commit. Guard that an
        // unsupported conversion (TEXT -> INTEGER) combined with a
        // unique_together add in the SAME apply is rejected BEFORE HEAD
        // moves, with no partial typedef write and both pre-existing
        // TEXT values ('01' and '1', distinct as strings) preserved intact.
        let (_tmp, mut svc) = fresh_svc();
        svc.apply_schema(cmd(WIDGET_TEXT_CODE, false, false))
            .unwrap();
        svc.execute_sql("INSERT INTO widget (label, code) VALUES ('alpha', '01')")
            .unwrap();
        svc.execute_sql("INSERT INTO widget (label, code) VALUES ('beta', '1')")
            .unwrap();

        let head_before = svc.repo.head_oid().unwrap().0;
        let err = svc
            .apply_schema(cmd(WIDGET_CODE_TO_INTEGER_WITH_UNIQUE, false, false))
            .expect_err(
                "an unsupported TEXT -> INTEGER conversion combined with unique_together must error",
            );
        // The op fails before it can be applied -- today via a SQL-parser
        // error on the renderer's `ALTER COLUMN c TYPE t` syntax (a separate,
        // pre-existing renderer defect: the engine's own parser requires
        // `SET DATA TYPE`, tracked outside this task), and if that renderer
        // bug is ever fixed, via `handle_alter_column_type`'s own
        // "not supported" rejection instead. Either way the op never
        // reaches the preflight or the commit, which is the guarantee this
        // regression test exists to pin.
        match err {
            crate::error::DoogatError::Structured { code, .. } => {
                assert_eq!(code, crate::error::codes::SCHEMA_APPLY_PARTIAL);
            }
            other => panic!("expected Structured SCHEMA_APPLY_PARTIAL, got: {other:?}"),
        }

        let head_after = svc.repo.head_oid().unwrap().0;
        assert_eq!(
            head_before, head_after,
            "a rejected combined apply must not advance HEAD"
        );

        let schema = svc
            .describe_type("widget")
            .unwrap()
            .expect("widget must still exist after a failed combined apply");
        assert_eq!(
            schema.unique_together, None,
            "a failed apply must not partially record the unique_together constraint"
        );
        let code_col = schema
            .columns
            .iter()
            .find(|c| c.name == "code")
            .expect("code column must still exist");
        assert!(
            code_col.data_type.eq_ignore_ascii_case("text"),
            "code column type must be unchanged (still TEXT), got: {}",
            code_col.data_type
        );

        match svc
            .execute_sql("SELECT code FROM widget ORDER BY code")
            .expect("querying widget after a failed combined apply must succeed")
        {
            crate::sql_engine::SqlResult::Rows { rows, .. } => {
                let codes: Vec<&str> = rows.iter().map(|r| r[0].as_str()).collect();
                assert_eq!(
                    codes,
                    vec!["01", "1"],
                    "both pre-existing distinct TEXT rows ('01' and '1') must survive the rejected apply, got: {codes:?}"
                );
            }
            other => panic!("expected Rows from a SELECT, got: {other:?}"),
        }
    }

    /// Desired schema repeating, as SQL literals, every default that
    /// `PROBE_CREATE_TABLE` declares.
    const PROBE_SAME_DEFAULTS: &str = r#"
types:
  - name: probe
    columns:
      - { name: project, data_type: TEXT }
      - { name: quoted, data_type: TEXT, default_value: "'Bob''s Battlestation'" }
      - { name: plain, data_type: TEXT, default_value: "'active'" }
      - { name: num, data_type: INTEGER, default_value: "7" }
      - { name: flag, data_type: BOOLEAN, default_value: "true" }
      - { name: stamp, data_type: TEXT, default_value: "CURRENT_TIMESTAMP" }
      - { name: seq, data_type: INTEGER, default_value: "NEXT" }
      - { name: scoped, data_type: INTEGER, default_value: "NEXT(project)" }
"#;

    const PROBE_CREATE_TABLE: &str = "CREATE TABLE probe (project TEXT, \
        quoted TEXT DEFAULT 'Bob''s Battlestation', plain TEXT DEFAULT 'active', \
        num INTEGER DEFAULT 7, flag BOOLEAN DEFAULT true, \
        stamp TEXT DEFAULT CURRENT_TIMESTAMP, seq INTEGER DEFAULT NEXT, \
        scoped INTEGER DEFAULT NEXT(project))";

    #[test]
    fn apply_reports_no_change_for_defaults_written_by_create_table() {
        let (_tmp, mut svc) = fresh_svc();
        svc.execute_sql(PROBE_CREATE_TABLE).unwrap();

        let report = svc
            .apply_schema(cmd(PROBE_SAME_DEFAULTS, true, false))
            .unwrap();
        assert!(report.value.ops.is_empty(), "{:?}", report.value.ops);
        assert!(
            report.value.unsupported.is_empty(),
            "{:?}",
            report.value.unsupported
        );

        // Same table, one default really changed: only that column warns.
        let changed = PROBE_SAME_DEFAULTS.replace("'active'", "'archived'");
        let report = svc.apply_schema(cmd(&changed, true, false)).unwrap();
        assert!(report.value.ops.is_empty(), "{:?}", report.value.ops);
        assert_eq!(
            report.value.unsupported,
            vec!["column probe.plain: default_value change is unsupported".to_string()]
        );
    }

    #[test]
    fn drop_then_readd_unique_together_round_trips() {
        // Additional case: dropping a unique_together then re-adding it
        // round-trips correctly through two more applies.
        let (_tmp, mut svc) = fresh_svc();
        svc.apply_schema(cmd(WIDGET_ONE_COLUMN, false, false))
            .unwrap();
        svc.apply_schema(cmd(WIDGET_UNIQUE_LABEL, false, false))
            .unwrap();

        // Drop is destructive.
        let report = svc
            .apply_schema(cmd(WIDGET_ONE_COLUMN, false, true))
            .expect("dropping the unique_together must succeed with allow_destructive");
        assert!(
            report.value.applied,
            "dropping the unique_together must apply"
        );
        assert!(
            report
                .value
                .ops
                .iter()
                .any(|op| op.kind == "drop_unique_constraint" && op.table == "widget"),
            "the plan must contain a drop_unique_constraint op, got: {:?}",
            report.value.ops
        );
        let schema = svc.describe_type("widget").unwrap().unwrap();
        assert_eq!(
            schema.unique_together, None,
            "constraint must be gone after drop"
        );

        // The constraint being gone means a duplicate insert now succeeds.
        svc.execute_sql("INSERT INTO widget (label) VALUES ('beta')")
            .unwrap();
        svc.execute_sql("INSERT INTO widget (label) VALUES ('beta')")
            .unwrap();

        // Re-add fails while the duplicate from the drop window exists --
        // proof the round-trip re-enforces the check, not just the record.
        let readd_err = svc
            .apply_schema(cmd(WIDGET_UNIQUE_LABEL, false, false))
            .expect_err("re-adding the unique_together over duplicates must error");
        assert!(
            matches!(readd_err, crate::error::DoogatError::Structured { .. }),
            "expected a structured error, got: {readd_err:?}"
        );
    }

    /// Desired-schema YAML that, applied over `WIDGET_TWO_COLUMNS`, renames
    /// BOTH columns in one apply: `label` -> `caption` (frontmatter) and
    /// `note` -> `remark` (body).
    const WIDGET_RENAME_BOTH_COLUMNS: &str = "\
types:
  - name: widget
    columns:
      - name: caption
        data_type: VARCHAR(255)
        zone: frontmatter
        required: true
        rename_from: label
      - name: remark
        data_type: TEXT
        zone: body
        rename_from: note
";

    #[test]
    fn apply_with_two_renames_keeps_both_values() {
        // Regression: the second rename in one apply must not discard the
        // values the first rename moved. Two rows with distinct values.
        let (_tmp, mut svc) = fresh_svc();
        svc.apply_schema(cmd(WIDGET_TWO_COLUMNS, false, false))
            .unwrap();
        svc.execute_sql("INSERT INTO widget (label, note) VALUES ('alpha', 'first text')")
            .unwrap();
        svc.execute_sql("INSERT INTO widget (label, note) VALUES ('beta', 'second text')")
            .unwrap();

        apply_renames_in_one_plan(&mut svc, WIDGET_RENAME_BOTH_COLUMNS, "widget", 2);

        assert_eq!(
            select_rows(
                &mut svc,
                "SELECT caption, remark FROM widget ORDER BY caption"
            ),
            vec![vec!["alpha", "first text"], vec!["beta", "second text"]],
            "every row must keep the values of both renamed columns"
        );
    }

    /// Applies `doc` and asserts its plan holds exactly `count`
    /// `rename_column` ops on `table`.
    fn apply_renames_in_one_plan(
        svc: &mut crate::service::DoogatService,
        doc: &str,
        table: &str,
        count: usize,
    ) {
        let report = svc
            .apply_schema(cmd(doc, false, true))
            .expect("renaming several columns in one apply must succeed");
        assert!(report.value.applied, "the rename apply must apply");
        let renames = report
            .value
            .ops
            .iter()
            .filter(|op| op.kind == "rename_column" && op.table == table)
            .count();
        assert_eq!(
            renames, count,
            "the plan must contain {count} rename_column ops on {table}, got: {:?}",
            report.value.ops
        );
    }

    fn select_rows(svc: &mut crate::service::DoogatService, sql: &str) -> Vec<Vec<String>> {
        match svc.execute_sql(sql).expect("the SELECT must succeed") {
            crate::sql_engine::SqlResult::Rows { rows, .. } => rows,
            other => panic!("expected Rows from a SELECT, got: {other:?}"),
        }
    }

    /// Type `gadget` with its body column declared BEFORE its frontmatter
    /// column, the reverse of `widget`.
    const GADGET_BODY_THEN_FRONTMATTER: &str = "\
types:
  - name: gadget
    columns:
      - name: memo
        data_type: TEXT
        zone: body
      - name: serial
        data_type: VARCHAR(255)
        zone: frontmatter
";

    /// Renames `memo` -> `detail` and `serial` -> `code` in one apply.
    const GADGET_RENAME_BOTH_COLUMNS: &str = "\
types:
  - name: gadget
    columns:
      - name: detail
        data_type: TEXT
        zone: body
        rename_from: memo
      - name: code
        data_type: VARCHAR(255)
        zone: frontmatter
        rename_from: serial
";

    #[test]
    fn apply_with_two_renames_on_another_type_keeps_both_values() {
        let (_tmp, mut svc) = fresh_svc();
        svc.apply_schema(cmd(GADGET_BODY_THEN_FRONTMATTER, false, false))
            .unwrap();
        svc.execute_sql("INSERT INTO gadget (serial, memo) VALUES ('sn-one', 'left shelf')")
            .unwrap();
        svc.execute_sql("INSERT INTO gadget (serial, memo) VALUES ('sn-two', 'right shelf')")
            .unwrap();

        apply_renames_in_one_plan(&mut svc, GADGET_RENAME_BOTH_COLUMNS, "gadget", 2);

        assert_eq!(
            select_rows(&mut svc, "SELECT code, detail FROM gadget ORDER BY code"),
            vec![vec!["sn-one", "left shelf"], vec!["sn-two", "right shelf"]],
            "every gadget row must keep the values of both renamed columns"
        );
    }

    /// Applied over `WIDGET_THREE_COLUMNS`, renames all three columns.
    const WIDGET_RENAME_THREE_COLUMNS: &str = "\
types:
  - name: widget
    columns:
      - name: caption
        data_type: VARCHAR(255)
        zone: frontmatter
        required: true
        rename_from: label
      - name: remark
        data_type: TEXT
        zone: body
        rename_from: note
      - name: detail
        data_type: TEXT
        zone: body
        rename_from: extra
";

    #[test]
    fn apply_with_three_renames_keeps_every_value() {
        // The third rename must build on the second's result, not the first's.
        let (_tmp, mut svc) = fresh_svc();
        svc.apply_schema(cmd(WIDGET_THREE_COLUMNS, false, false))
            .unwrap();
        svc.execute_sql(
            "INSERT INTO widget (label, note, extra) VALUES ('alpha', 'first text', 'north')",
        )
        .unwrap();
        svc.execute_sql(
            "INSERT INTO widget (label, note, extra) VALUES ('beta', 'second text', 'south')",
        )
        .unwrap();

        apply_renames_in_one_plan(&mut svc, WIDGET_RENAME_THREE_COLUMNS, "widget", 3);

        assert_eq!(
            select_rows(
                &mut svc,
                "SELECT caption, remark, detail FROM widget ORDER BY caption"
            ),
            vec![
                vec!["alpha", "first text", "north"],
                vec!["beta", "second text", "south"],
            ],
            "every row must keep the values of all three renamed columns"
        );
    }

    /// Markdown of every data row in the repo, in id (insertion) order.
    fn row_markdown(repo: &TempDir) -> Vec<String> {
        let mut paths: Vec<_> = std::fs::read_dir(repo.path().join("ddb"))
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .filter(|path| path.extension().is_some_and(|ext| ext == "md"))
            .collect();
        paths.sort();
        paths
            .iter()
            .map(|path| std::fs::read_to_string(path).unwrap())
            .collect()
    }

    /// Asserts a row stores its two values once each, under `present`
    /// (frontmatter key, body heading) and not under `absent`.
    fn assert_stored_once(md: &str, present: [&str; 2], absent: [&str; 2], values: [&str; 2]) {
        for name in present {
            let count = md.lines().filter(|line| line.starts_with(name)).count();
            assert_eq!(count, 1, "`{name}` must appear once in:\n{md}");
        }
        for name in absent {
            assert!(
                !md.lines().any(|line| line.starts_with(name)),
                "`{name}` must not appear in:\n{md}"
            );
        }
        for value in values {
            let count = md.matches(value).count();
            assert_eq!(count, 1, "`{value}` must appear once in:\n{md}");
        }
    }

    #[test]
    fn apply_with_two_renames_moves_values_in_row_markdown() {
        // Git is the source of truth: the values must MOVE to the new names,
        // not be copied and left behind under the old ones.
        let (tmp, mut svc) = fresh_svc();
        svc.apply_schema(cmd(WIDGET_TWO_COLUMNS, false, false))
            .unwrap();
        svc.execute_sql("INSERT INTO widget (label, note) VALUES ('alpha', 'first text')")
            .unwrap();
        svc.execute_sql("INSERT INTO widget (label, note) VALUES ('beta', 'second text')")
            .unwrap();
        let old = ["label:", "## note"];
        let new = ["caption:", "## remark"];
        let values = [["alpha", "first text"], ["beta", "second text"]];

        let before = row_markdown(&tmp);
        assert_eq!(before.len(), 2, "one file per row, got: {before:?}");
        for (md, row) in before.iter().zip(values) {
            assert_stored_once(md, old, new, row);
        }

        apply_renames_in_one_plan(&mut svc, WIDGET_RENAME_BOTH_COLUMNS, "widget", 2);

        let after = row_markdown(&tmp);
        assert_eq!(after.len(), 2, "one file per row, got: {after:?}");
        for (md, row) in after.iter().zip(values) {
            assert_stored_once(md, new, old, row);
        }
    }

    /// `WIDGET_ONE_COLUMN` plus a title template holding a single quote.
    const WIDGET_QUOTED_TITLE_TEMPLATE: &str = "\
types:
  - name: widget
    title_template: \"{label}'s widget\"
    columns:
      - name: label
        data_type: VARCHAR(255)
        zone: frontmatter
        required: true
";

    fn op_kinds(report: &crate::schema_diff::plan::SchemaApplyReport) -> Vec<&str> {
        report.ops.iter().map(|op| &*op.kind).collect()
    }

    #[test]
    fn apply_converges_for_title_template() {
        let (_tmp, mut svc) = fresh_svc();
        let with = cmd(WIDGET_QUOTED_TITLE_TEMPLATE, false, false);
        let first = svc.apply_schema(with).unwrap();
        assert_eq!(
            op_kinds(&first.value),
            ["create_type", "set_title_template"]
        );
        let schema = svc.describe_type("widget").unwrap().unwrap();
        assert_eq!(schema.title_template.as_deref(), Some("{label}'s widget"));

        let second = svc
            .apply_schema(cmd(WIDGET_QUOTED_TITLE_TEMPLATE, false, false))
            .unwrap();
        assert!(second.value.ops.is_empty(), "{:?}", second.value.ops);
        assert!(second.warnings.is_empty(), "{:?}", second.warnings);

        let third = svc
            .apply_schema(cmd(WIDGET_ONE_COLUMN, false, true))
            .unwrap();
        assert_eq!(op_kinds(&third.value), ["drop_title_template"]);

        let fourth = svc
            .apply_schema(cmd(WIDGET_ONE_COLUMN, false, true))
            .unwrap();
        assert!(fourth.value.ops.is_empty(), "{:?}", fourth.value.ops);
    }

    /// Two types whose `title_template`, the last key of each, is a block
    /// scalar: literal on `widget`, folded on `gadget`.
    const BLOCK_TITLE_TEMPLATES: &str = "\
types:
  - name: widget
    columns:
      - name: label
        data_type: VARCHAR(255)
        zone: frontmatter
    title_template: |
      Widget {label}
  - name: gadget
    columns:
      - name: serial
        data_type: TEXT
        zone: frontmatter
    title_template: >
      Gadget {serial}
";

    #[test]
    fn apply_converges_for_block_scalar_title_template() {
        let (_tmp, mut svc) = fresh_svc();
        svc.apply_schema(cmd(BLOCK_TITLE_TEMPLATES, false, false))
            .unwrap();
        for (name, expected) in [("widget", "Widget {label}"), ("gadget", "Gadget {serial}")] {
            let schema = svc.describe_type(name).unwrap().unwrap();
            assert_eq!(schema.title_template.as_deref(), Some(expected));
        }

        let second = svc
            .apply_schema(cmd(BLOCK_TITLE_TEMPLATES, false, false))
            .unwrap();
        assert!(second.value.ops.is_empty(), "{:?}", second.value.ops);
        assert!(second.warnings.is_empty(), "{:?}", second.warnings);

        // A real change to a block template must still be planned.
        let changed = BLOCK_TITLE_TEMPLATES.replace("Gadget {", "Device {");
        let third = svc.apply_schema(cmd(&changed, false, false)).unwrap();
        assert_eq!(op_kinds(&third.value), ["set_title_template"]);
        let schema = svc.describe_type("gadget").unwrap().unwrap();
        assert_eq!(schema.title_template.as_deref(), Some("Device {serial}"));
    }

    /// Type `task` with a REFERENCES column `link` and a template that
    /// dereferences it.
    const TASK_TEMPLATE_OVER_LINK: &str = "\
types:
  - name: person
    columns:
      - name: nickname
        data_type: TEXT
        zone: frontmatter
  - name: task
    title_template: \"{link.title}\"
    columns:
      - name: link
        data_type: TEXT
        zone: reference
        references: person
";

    /// Renames `task.link` -> `ref` and moves the template along with it.
    const TASK_TEMPLATE_OVER_REF: &str = "\
types:
  - name: person
    columns:
      - name: nickname
        data_type: TEXT
        zone: frontmatter
  - name: task
    title_template: \"{ref.title}\"
    columns:
      - name: ref
        data_type: TEXT
        zone: reference
        references: person
        rename_from: link
";

    #[test]
    fn apply_renames_a_column_the_live_title_template_dereferences() {
        let (_tmp, mut svc) = fresh_svc();
        svc.apply_schema(cmd(TASK_TEMPLATE_OVER_LINK, false, false))
            .unwrap();
        let schema = svc.describe_type("task").unwrap().unwrap();
        assert_eq!(schema.title_template.as_deref(), Some("{link.title}"));
        svc.execute_sql("INSERT INTO person (nickname) VALUES ('ada')")
            .unwrap();
        let person = select_rows(&mut svc, "SELECT id FROM person")[0][0].clone();
        svc.execute_sql(&format!("INSERT INTO task (link) VALUES ('{person}')"))
            .unwrap();
        let before = select_rows(&mut svc, "SELECT link FROM task");

        let report = svc
            .apply_schema(cmd(TASK_TEMPLATE_OVER_REF, false, true))
            .expect("renaming a dereferenced column must apply");
        assert!(report.value.applied);
        assert_eq!(
            op_kinds(&report.value),
            ["drop_title_template", "rename_column", "set_title_template"]
        );
        let schema = svc.describe_type("task").unwrap().unwrap();
        assert_eq!(schema.title_template.as_deref(), Some("{ref.title}"));
        assert_eq!(select_rows(&mut svc, "SELECT \"ref\" FROM task"), before);

        let again = svc
            .apply_schema(cmd(TASK_TEMPLATE_OVER_REF, false, true))
            .unwrap();
        assert!(again.value.ops.is_empty(), "{:?}", again.value.ops);
    }
}
