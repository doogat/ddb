//! Pure differ: turns a desired schema and the live schema into an ordered
//! [`SchemaPlan`]. No I/O, no `&self`; this is the unit-test core of
//! declarative schema apply (PRD 00161 task 3).

use std::borrow::Cow;

use crate::schema_diff::desired::SchemaDoc;
use crate::schema_diff::plan::{PlanOp, SchemaPlan};
use crate::sql_engine::stored_default_form;
use crate::types::{ColumnDef, TableSchema};

/// Diff `desired` against `live`, producing an ordered plan of DDL ops.
///
/// `live[i]` corresponds to `desired.types[i]`; `None` (or an index past the
/// end of `live`) means the type does not exist yet and must be created.
pub fn diff(desired: &SchemaDoc, live: &[Option<TableSchema>]) -> SchemaPlan {
    let mut plan = SchemaPlan {
        ops: Vec::new(),
        unsupported: Vec::new(),
    };
    for (i, desired_type) in desired.types.iter().enumerate() {
        match live.get(i).and_then(Option::as_ref) {
            Some(current) => diff_existing_type(desired_type, current, desired, &mut plan),
            None => {
                plan.ops.push(PlanOp::CreateType(desired_type.clone()));
                if desired_type.search_key.is_some() {
                    plan.ops.push(PlanOp::SetSearchKey {
                        table: desired_type.table_name.clone(),
                        column: desired_type.search_key.clone(),
                    });
                }
                if let Some(template) = &desired_type.title_template {
                    plan.ops.push(PlanOp::SetTitleTemplate {
                        table: desired_type.table_name.clone(),
                        template: template.clone(),
                    });
                }
            }
        }
    }

    // Stable sort: title templates are set after every other op except the
    // column drops, which come last.
    plan.ops.sort_by_key(|op| match op {
        PlanOp::DropColumn { .. } => 2,
        PlanOp::SetTitleTemplate { .. } => 1,
        _ => 0,
    });

    plan
}

/// Append ops to converge one existing type: its renames first, then the diff
/// of `current` against `desired_type`.
fn diff_existing_type(
    desired_type: &TableSchema,
    current: &TableSchema,
    desired: &SchemaDoc,
    plan: &mut SchemaPlan,
) {
    let first_op = plan.ops.len();
    let renamed_cols = apply_renames(desired_type, current, desired, plan);
    let mut current = Cow::Borrowed(current);
    // A template that dereferences a renamed column (`{from.x}`) is dropped
    // before the renames and set again after them.
    if current.title_template.as_ref().is_some_and(|t| {
        renamed_cols
            .iter()
            .any(|(from, _)| t.contains(&format!("{{{from}.")))
    }) {
        plan.ops.insert(
            first_op,
            PlanOp::DropTitleTemplate {
                table: desired_type.table_name.clone(),
            },
        );
        current.to_mut().title_template = None;
    }
    diff_type(desired_type, &current, &renamed_cols, plan);
}

/// Consume `desired.renames` for one existing type. Emit a `RenameColumn` (plus
/// an `AlterColumnType` when the renamed column also retypes) for each valid
/// directive, flag invalid ones as unsupported, and return the set of valid
/// `(from, to)` pairs so `diff_type` can suppress the matching Drop/Add.
fn apply_renames(
    desired_type: &TableSchema,
    current: &TableSchema,
    desired: &SchemaDoc,
    plan: &mut SchemaPlan,
) -> Vec<(String, String)> {
    let table = &desired_type.table_name;
    let mut valid = Vec::new();

    for r in desired.renames.iter().filter(|r| &r.table == table) {
        let from_col = current.columns.iter().find(|c| c.name == r.from);
        let to_in_current = current.columns.iter().any(|c| c.name == r.to);
        let to_in_desired = desired_type.columns.iter().find(|c| c.name == r.to);

        match (from_col, to_in_current, to_in_desired) {
            (Some(from_col), false, Some(to_col)) => {
                plan.ops.push(PlanOp::RenameColumn {
                    table: table.clone(),
                    from: r.from.clone(),
                    to: r.to.clone(),
                });
                if to_col.data_type != from_col.data_type {
                    plan.ops.push(PlanOp::AlterColumnType {
                        table: table.clone(),
                        column: r.to.clone(),
                        new_type: to_col.data_type.clone(),
                    });
                }
                valid.push((r.from.clone(), r.to.clone()));
            }
            _ => {
                let offending = if from_col.is_none() { &r.from } else { &r.to };
                plan.unsupported.push(format!(
                    "column {table}.{offending}: rename {} -> {} is unsupported",
                    r.from, r.to
                ));
            }
        }
    }

    valid
}

/// Append ops to converge `current` toward `desired` for one existing type.
/// `renames` is the set of valid `(from, to)` pairs already handled by
/// [`apply_renames`]; their Drop (`from`) and Add (`to`) are suppressed here.
fn diff_type(
    desired: &TableSchema,
    current: &TableSchema,
    renames: &[(String, String)],
    plan: &mut SchemaPlan,
) {
    diff_columns(desired, current, renames, plan);
    diff_dropped_columns(desired, current, renames, plan);
    diff_type_attributes(desired, current, plan);
    diff_unique_together(desired, current, plan);
}

/// Drop each live unique constraint absent from `desired` and add each desired
/// one absent from `current`. Constraints compare as column sets: column order
/// and list order are not changes.
fn diff_unique_together(desired: &TableSchema, current: &TableSchema, plan: &mut SchemaPlan) {
    let table = &desired.table_name;
    let desired_uc = unique_constraints(desired);
    let current_uc = unique_constraints(current);
    for (key, columns) in &current_uc {
        if !desired_uc.iter().any(|(k, _)| k == key) {
            plan.ops.push(PlanOp::DropUniqueConstraint {
                table: table.clone(),
                columns: columns.to_vec(),
            });
        }
    }
    for (key, columns) in &desired_uc {
        if !current_uc.iter().any(|(k, _)| k == key) {
            plan.ops.push(PlanOp::AddUniqueConstraint {
                table: table.clone(),
                columns: columns.to_vec(),
            });
        }
    }
}

/// `t.unique_together` as `(sorted column set, declared columns)` pairs, empty
/// constraints skipped and duplicate column sets kept once (first declaration).
fn unique_constraints(t: &TableSchema) -> Vec<(Vec<&String>, &[String])> {
    let mut out: Vec<(Vec<&String>, &[String])> = Vec::new();
    for columns in t.unique_together.iter().flatten() {
        let mut key: Vec<&String> = columns.iter().collect();
        key.sort();
        if !columns.is_empty() && !out.iter().any(|(k, _)| *k == key) {
            out.push((key, columns));
        }
    }
    out
}

/// Add-or-compare pass over every desired column (renamed targets skipped):
/// a column missing from `current` is added, a present one is compared.
fn diff_columns(
    desired: &TableSchema,
    current: &TableSchema,
    renames: &[(String, String)],
    plan: &mut SchemaPlan,
) {
    let table = &desired.table_name;
    for desired_col in &desired.columns {
        if renames.iter().any(|(_, to)| to == &desired_col.name) {
            continue;
        }
        match current.columns.iter().find(|c| c.name == desired_col.name) {
            None => diff_added_column(table, desired_col, plan),
            Some(current_col) => diff_existing_column(table, desired_col, current_col, plan),
        }
    }
}

/// Plan the addition of a column absent from `current`.
///
/// `ADD COLUMN` carries no inline ZONE (the engine assigns a column added this
/// way to the zone its `data_type`/`references` infer to). So when the desired
/// column pins a zone the inference would NOT produce, emit a follow-up
/// `SetZone` right after the `AddColumn`; otherwise a single apply leaves the
/// column in the inferred zone and never converges. The check mirrors the
/// existing-column path: clone the desired column with `zone = None`, take its
/// `effective_zone()` (exactly what a ZONE-less ADD COLUMN yields), and emit
/// `SetZone` only when it differs from the desired effective zone.
fn diff_added_column(table: &str, desired_col: &ColumnDef, plan: &mut SchemaPlan) {
    plan.ops.push(PlanOp::AddColumn {
        table: table.to_string(),
        column: desired_col.clone(),
    });

    let mut zoneless = desired_col.clone();
    zoneless.zone = None;
    let desired_zone = desired_col.effective_zone();
    if zoneless.effective_zone() != desired_zone {
        plan.ops.push(PlanOp::SetZone {
            table: table.to_string(),
            column: desired_col.name.clone(),
            zone: desired_zone,
        });
    }
}

/// Compare a desired column against its live counterpart: emit the supported
/// ops (type alter, consequential zone set) and delegate unsupported
/// attribute changes to [`flag_unsupported_column_attrs`].
fn diff_existing_column(
    table: &str,
    desired_col: &ColumnDef,
    current_col: &ColumnDef,
    plan: &mut SchemaPlan,
) {
    if desired_col.data_type != current_col.data_type {
        plan.ops.push(PlanOp::AlterColumnType {
            table: table.to_string(),
            column: desired_col.name.clone(),
            new_type: desired_col.data_type.clone(),
        });
    }

    // Live zone as it will be after the (possible) type alter, so a pure
    // data_type change never emits a consequential SetZone.
    let mut post_alter = current_col.clone();
    post_alter.data_type = desired_col.data_type.clone();
    let desired_zone = desired_col.effective_zone();
    if post_alter.effective_zone() != desired_zone {
        plan.ops.push(PlanOp::SetZone {
            table: table.to_string(),
            column: desired_col.name.clone(),
            zone: desired_zone,
        });
    }

    flag_unsupported_column_attrs(table, desired_col, current_col, plan);
}

/// Compares SQL literal `desired` with stored `live`; `Err(_)` always reports.
/// `Ok(None)` (nothing stored) is unchanged only for `CURRENT_TIMESTAMP` with no live default.
fn default_unchanged(desired: Option<&str>, live: Option<&str>) -> bool {
    match desired {
        None => live.is_none(),
        Some(literal) => match stored_default_form(literal) {
            Ok(Some(stored)) => live == Some(stored.as_str()),
            Ok(None) => live.is_none() && literal.trim().eq_ignore_ascii_case("CURRENT_TIMESTAMP"),
            Err(_) => false,
        },
    }
}

/// Flag every column attribute that has no DDL op to converge it
/// (required/default_value/references/on_delete/search_boost/allowed_values).
/// Each differing attribute records one unsupported-change warning.
fn flag_unsupported_column_attrs(
    table: &str,
    desired_col: &ColumnDef,
    current_col: &ColumnDef,
    plan: &mut SchemaPlan,
) {
    if desired_col.required != current_col.required {
        plan.unsupported.push(format!(
            "column {}.{}: required change is unsupported",
            table, desired_col.name
        ));
    }
    if !default_unchanged(
        desired_col.default_value.as_deref(),
        current_col.default_value.as_deref(),
    ) {
        plan.unsupported.push(format!(
            "column {}.{}: default_value change is unsupported",
            table, desired_col.name
        ));
    }
    if desired_col.references != current_col.references {
        plan.unsupported.push(format!(
            "column {}.{}: references change is unsupported",
            table, desired_col.name
        ));
    }
    if desired_col.on_delete != current_col.on_delete {
        plan.unsupported.push(format!(
            "column {}.{}: on_delete change is unsupported",
            table, desired_col.name
        ));
    }
    if desired_col.search_boost != current_col.search_boost {
        plan.unsupported.push(format!(
            "column {}.{}: search_boost change is unsupported",
            table, desired_col.name
        ));
    }
    if desired_col.allowed_values != current_col.allowed_values {
        plan.unsupported.push(format!(
            "column {}.{}: allowed_values change is unsupported",
            table, desired_col.name
        ));
    }
}

/// Drop every live column absent from `desired` (renamed sources skipped,
/// since [`apply_renames`] already moved their data).
fn diff_dropped_columns(
    desired: &TableSchema,
    current: &TableSchema,
    renames: &[(String, String)],
    plan: &mut SchemaPlan,
) {
    let table = &desired.table_name;
    for current_col in &current.columns {
        if renames.iter().any(|(from, _)| from == &current_col.name) {
            continue;
        }
        if !desired.columns.iter().any(|c| c.name == current_col.name) {
            plan.ops.push(PlanOp::DropColumn {
                table: table.clone(),
                column: current_col.name.clone(),
            });
        }
    }
}

/// Diff the per-type attributes: emit the supported ops (search_key, singleton,
/// title_template) and flag unsupported type-attribute changes. `origin` is never diffed.
fn diff_type_attributes(desired: &TableSchema, current: &TableSchema, plan: &mut SchemaPlan) {
    let table = &desired.table_name;

    if desired.search_key != current.search_key {
        plan.ops.push(PlanOp::SetSearchKey {
            table: table.clone(),
            column: desired.search_key.clone(),
        });
    }
    if desired.singleton != current.singleton {
        plan.ops.push(PlanOp::SetSingleton {
            table: table.clone(),
            on: desired.singleton,
        });
    }
    if desired.title_template != current.title_template {
        plan.ops.push(match &desired.title_template {
            Some(template) => PlanOp::SetTitleTemplate {
                table: table.clone(),
                template: template.clone(),
            },
            None => PlanOp::DropTitleTemplate {
                table: table.clone(),
            },
        });
    }

    // origin is never diffed.
    if desired.crdt_strategy != current.crdt_strategy {
        plan.unsupported
            .push(format!("type {table}: crdt_strategy change is unsupported"));
    }
    if desired.template_sections != current.template_sections {
        plan.unsupported.push(format!(
            "type {table}: template_sections change is unsupported"
        ));
    }
    if desired.folder != current.folder {
        plan.unsupported
            .push(format!("type {table}: folder change is unsupported"));
    }
    if desired.stale_after_days != current.stale_after_days {
        plan.unsupported.push(format!(
            "type {table}: stale_after_days change is unsupported"
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::diff;
    use crate::schema_diff::desired::{ColumnRename, SchemaDoc};
    use crate::schema_diff::plan::PlanOp;
    use crate::types::{ColumnDef, OnDeleteAction, TableSchema, Zone};

    /// Minimal column builder; everything not named is the inert default.
    fn col(name: &str, data_type: &str) -> ColumnDef {
        ColumnDef {
            name: name.into(),
            data_type: data_type.into(),
            references: None,
            zone: None,
            required: false,
            search_boost: None,
            allowed_values: None,
            default_value: None,
            on_delete: OnDeleteAction::Restrict,
        }
    }

    /// Minimal table builder; everything not named is the inert default.
    fn tbl(name: &str, cols: Vec<ColumnDef>) -> TableSchema {
        TableSchema {
            table_name: name.into(),
            columns: cols,
            crdt_strategy: None,
            template_sections: vec![],
            folder: false,
            stale_after_days: None,
            title_template: None,
            origin: None,
            unique_together: None,
            search_key: None,
            singleton: false,
        }
    }

    fn doc(types: Vec<TableSchema>) -> SchemaDoc {
        SchemaDoc {
            types,
            renames: vec![],
        }
    }

    fn doc_with_renames(types: Vec<TableSchema>, renames: Vec<ColumnRename>) -> SchemaDoc {
        SchemaDoc { types, renames }
    }

    /// Convenience for building a ColumnRename in tests.
    fn rename(table: &str, from: &str, to: &str) -> ColumnRename {
        ColumnRename {
            table: table.into(),
            from: from.into(),
            to: to.into(),
        }
    }

    // ---- 1 & 2: creation of new types ----

    #[test]
    fn empty_live_yields_create_type_per_declared_type() {
        let a = tbl("a", vec![col("x", "TEXT")]);
        let b = tbl("b", vec![col("y", "INTEGER")]);
        let plan = diff(&doc(vec![a.clone(), b.clone()]), &[None, None]);

        assert_eq!(
            plan.ops,
            vec![PlanOp::CreateType(a), PlanOp::CreateType(b)],
            "exactly one CreateType per declared type, in declared order"
        );
        assert!(
            plan.unsupported.is_empty(),
            "create path adds nothing to unsupported"
        );
    }

    #[test]
    fn shorter_live_slice_still_creates_trailing_declared_types() {
        let a = tbl("a", vec![]);
        let b = tbl("b", vec![]);
        // live is shorter than declared types: index 1 has no entry.
        let plan = diff(&doc(vec![a.clone(), b.clone()]), &[None]);

        assert_eq!(plan.ops, vec![PlanOp::CreateType(a), PlanOp::CreateType(b)]);
        assert!(plan.unsupported.is_empty());
    }

    #[test]
    fn new_type_with_search_key_emits_set_search_key_right_after_create() {
        let mut t = tbl("c", vec![col("name", "TEXT")]);
        t.search_key = Some("name".into());
        let plan = diff(&doc(vec![t.clone()]), &[None]);

        assert_eq!(
            plan.ops,
            vec![
                PlanOp::CreateType(t),
                PlanOp::SetSearchKey {
                    table: "c".into(),
                    column: Some("name".into())
                },
            ],
            "SetSearchKey must immediately follow the CreateType"
        );
        assert!(plan.unsupported.is_empty());
    }

    #[test]
    fn new_type_without_search_key_emits_only_create() {
        let t = tbl("c", vec![col("name", "TEXT")]);
        let plan = diff(&doc(vec![t.clone()]), &[None]);

        assert_eq!(plan.ops, vec![PlanOp::CreateType(t)]);
        assert!(plan.unsupported.is_empty());
    }

    // ---- 3: no-op / idempotent ----

    #[test]
    fn fully_matching_desired_yields_empty_plan() {
        let live = tbl("a", vec![col("x", "TEXT"), col("y", "INTEGER")]);
        let plan = diff(&doc(vec![live.clone()]), &[Some(live)]);

        assert!(
            plan.is_empty(),
            "identical desired/live contributes zero ops"
        );
        assert!(
            plan.unsupported.is_empty(),
            "identical desired/live contributes zero unsupported"
        );
    }

    // ---- 4: column added ----

    #[test]
    fn column_present_in_desired_only_yields_add_column() {
        let desired = tbl("a", vec![col("x", "TEXT"), col("y", "INTEGER")]);
        let live = tbl("a", vec![col("x", "TEXT")]);
        let plan = diff(&doc(vec![desired]), &[Some(live)]);

        assert_eq!(
            plan.ops,
            vec![PlanOp::AddColumn {
                table: "a".into(),
                column: col("y", "INTEGER"),
            }],
            "added column must surface as exactly one AddColumn carrying the desired ColumnDef"
        );
    }

    /// Adding a column whose explicitly-desired zone differs from what a
    /// ZONE-less `ADD COLUMN` would infer must converge in ONE apply: the plan
    /// emits `AddColumn` immediately followed by `SetZone` carrying the desired
    /// effective zone. Without the follow-up SetZone the engine inserts the
    /// column into its inferred zone (here Frontmatter for INTEGER), so a single
    /// apply does not converge even though it reports applied=true.
    #[test]
    fn added_column_with_non_default_zone_yields_add_then_set_zone() {
        // INTEGER infers to Frontmatter via a ZONE-less ADD COLUMN; desired
        // pins Body, so the inferred zone is wrong and needs a SetZone.
        let mut desired_col = col("count", "INTEGER");
        desired_col.zone = Some(Zone::Body);
        let desired = tbl("a", vec![col("x", "TEXT"), desired_col.clone()]);
        let live = tbl("a", vec![col("x", "TEXT")]);
        let plan = diff(&doc(vec![desired]), &[Some(live)]);

        assert_eq!(
            plan.ops,
            vec![
                PlanOp::AddColumn {
                    table: "a".into(),
                    column: desired_col,
                },
                PlanOp::SetZone {
                    table: "a".into(),
                    column: "count".into(),
                    zone: Zone::Body,
                },
            ],
            "an added column with a non-inferable desired zone must emit AddColumn then SetZone, in that order"
        );
    }

    /// The negative: when the desired column's effective zone EQUALS what a
    /// ZONE-less `ADD COLUMN` would infer, no spurious SetZone is emitted. Here
    /// INTEGER infers to Frontmatter and the desired zone is also Frontmatter,
    /// so AddColumn alone converges.
    #[test]
    fn added_column_with_default_matching_zone_yields_only_add() {
        let mut desired_col = col("count", "INTEGER");
        desired_col.zone = Some(Zone::Frontmatter); // matches INTEGER inference
        let desired = tbl("a", vec![col("x", "TEXT"), desired_col.clone()]);
        let live = tbl("a", vec![col("x", "TEXT")]);
        let plan = diff(&doc(vec![desired]), &[Some(live)]);

        assert_eq!(
            plan.ops,
            vec![PlanOp::AddColumn {
                table: "a".into(),
                column: desired_col,
            }],
            "an added column whose desired zone equals the inferred zone must not emit a SetZone"
        );
    }

    // ---- 5: column removed ----

    #[test]
    fn column_present_in_live_only_yields_drop_column() {
        let desired = tbl("a", vec![col("x", "TEXT")]);
        let live = tbl("a", vec![col("x", "TEXT"), col("gone", "INTEGER")]);
        let plan = diff(&doc(vec![desired]), &[Some(live)]);

        assert_eq!(
            plan.ops,
            vec![PlanOp::DropColumn {
                table: "a".into(),
                column: "gone".into(),
            }],
            "removed column must surface as exactly one DropColumn"
        );
    }

    // ---- 6: data_type changed ----

    #[test]
    fn changed_data_type_yields_alter_column_type_to_desired() {
        let desired = tbl("a", vec![col("x", "VARCHAR(50)")]);
        let live = tbl("a", vec![col("x", "TEXT")]);
        let plan = diff(&doc(vec![desired]), &[Some(live)]);

        assert_eq!(
            plan.ops,
            vec![PlanOp::AlterColumnType {
                table: "a".into(),
                column: "x".into(),
                new_type: "VARCHAR(50)".into(),
            }],
            "AlterColumnType.new_type must be the DESIRED column's data_type, as the sole op"
        );
    }

    // ---- 7: effective-zone changes ----

    #[test]
    fn same_effective_zone_despite_differing_zone_field_yields_no_set_zone() {
        // Desired pins zone explicitly to Body; live leaves it None but its
        // data_type "TEXT" infers to Body. effective_zone() matches -> no op.
        let mut desired_col = col("x", "TEXT");
        desired_col.zone = Some(Zone::Body);
        let desired = tbl("a", vec![desired_col]);
        let live = tbl("a", vec![col("x", "TEXT")]);
        let plan = diff(&doc(vec![desired]), &[Some(live)]);

        assert!(
            !plan
                .ops
                .iter()
                .any(|op| matches!(op, PlanOp::SetZone { .. })),
            "equal effective zones must not produce a SetZone, even if raw zone fields differ"
        );
    }

    #[test]
    fn changed_effective_zone_yields_set_zone_to_desired_zone() {
        // Desired forces Frontmatter; live "TEXT"/None infers to Body.
        let mut desired_col = col("x", "TEXT");
        desired_col.zone = Some(Zone::Frontmatter);
        let desired = tbl("a", vec![desired_col]);
        let live = tbl("a", vec![col("x", "TEXT")]);
        let plan = diff(&doc(vec![desired]), &[Some(live)]);

        assert_eq!(
            plan.ops,
            vec![PlanOp::SetZone {
                table: "a".into(),
                column: "x".into(),
                zone: Zone::Frontmatter,
            }],
            "SetZone.zone must be the desired column's effective_zone(), as the sole op"
        );
    }

    // ---- 8: search_key changed on existing type ----

    #[test]
    fn changed_search_key_on_existing_type_yields_set_search_key() {
        let mut desired = tbl("a", vec![col("name", "TEXT")]);
        desired.search_key = Some("name".into());
        let live = tbl("a", vec![col("name", "TEXT")]); // search_key None
        let plan = diff(&doc(vec![desired]), &[Some(live)]);

        assert_eq!(
            plan.ops,
            vec![PlanOp::SetSearchKey {
                table: "a".into(),
                column: Some("name".into()),
            }],
            "differing search_key on an existing type must yield exactly one SetSearchKey with the desired value"
        );
    }

    #[test]
    fn cleared_search_key_on_existing_type_yields_set_search_key_none() {
        let desired = tbl("a", vec![col("name", "TEXT")]); // search_key None
        let mut live = tbl("a", vec![col("name", "TEXT")]);
        live.search_key = Some("name".into());
        let plan = diff(&doc(vec![desired]), &[Some(live)]);

        assert_eq!(
            plan.ops,
            vec![PlanOp::SetSearchKey {
                table: "a".into(),
                column: None,
            }],
            "clearing search_key must yield exactly one SetSearchKey with column None"
        );
    }

    // ---- 9: singleton changed on existing type ----

    #[test]
    fn changed_singleton_on_existing_type_yields_set_singleton() {
        let mut desired = tbl("a", vec![]);
        desired.singleton = true;
        let live = tbl("a", vec![]); // singleton false
        let plan = diff(&doc(vec![desired]), &[Some(live)]);

        assert_eq!(
            plan.ops,
            vec![PlanOp::SetSingleton {
                table: "a".into(),
                on: true
            }],
            "differing singleton must yield exactly one SetSingleton with the desired flag"
        );
    }

    // ---- 10: non-alterable column attribute ----

    #[test]
    fn changed_required_attribute_records_unsupported_and_emits_no_op() {
        let mut desired_col = col("x", "TEXT");
        desired_col.required = true;
        let desired = tbl("a", vec![desired_col]);
        let live = tbl("a", vec![col("x", "TEXT")]); // required false
        let plan = diff(&doc(vec![desired]), &[Some(live)]);

        assert!(
            plan.ops.is_empty(),
            "no schema-change op exists for a required-flag change"
        );
        assert_eq!(
            plan.unsupported.len(),
            1,
            "exactly one warning for one unsupported change"
        );
        assert!(
            plan.unsupported[0].contains("required"),
            "warning must name the unsupported attribute: {}",
            plan.unsupported[0]
        );
    }

    // ---- 10b: default_value is compared in the writer's stored form ----

    /// Warnings from diffing table `t`, one TEXT column per
    /// `(name, live stored default, desired SQL literal)`. Asserts no ops.
    fn default_warnings(cols: &[(&str, Option<&str>, Option<&str>)]) -> Vec<String> {
        let with_default = |name: &str, value: Option<&str>| {
            let mut c = col(name, "TEXT");
            c.default_value = value.map(Into::into);
            c
        };
        let live = tbl("t", cols.iter().map(|c| with_default(c.0, c.1)).collect());
        let desired = tbl("t", cols.iter().map(|c| with_default(c.0, c.2)).collect());
        let plan = diff(&doc(vec![desired]), &[Some(live)]);
        assert!(plan.ops.is_empty(), "defaults emit no ops: {:?}", plan.ops);
        plan.unsupported
    }

    fn default_warning(column: &str) -> String {
        format!("column t.{column}: default_value change is unsupported")
    }

    #[test]
    fn quoted_string_default_equal_to_stored_form_is_unchanged() {
        let warnings = default_warnings(&[
            (
                "title",
                Some("Bob's Battlestation"),
                Some("'Bob''s Battlestation'"),
            ),
            ("status", Some("active"), Some("'active'")),
            ("flag", Some("true"), Some("TRUE")),
        ]);
        assert!(warnings.is_empty(), "{warnings:?}");
    }

    #[test]
    fn changed_string_default_still_reports_unsupported() {
        let warnings = default_warnings(&[("status", Some("active"), Some("'archived'"))]);
        assert_eq!(warnings, vec![default_warning("status")]);
    }

    #[test]
    fn only_columns_whose_stored_default_differs_are_reported() {
        let warnings = default_warnings(&[
            ("same", Some("active"), Some("'active'")),
            ("prefix", Some("Bob"), Some("'Bob''s'")),
            ("shorter", Some("active"), Some("'activ'")),
            ("case", Some("active"), Some("'Active'")),
        ]);
        assert_eq!(
            warnings,
            vec![
                default_warning("prefix"),
                default_warning("shorter"),
                default_warning("case"),
            ]
        );
    }

    #[test]
    fn next_defaults_compare_in_stored_form() {
        let warnings = default_warnings(&[
            ("upper", Some("NEXT"), Some("NEXT")),
            ("lower", Some("NEXT"), Some("next")),
            ("scoped", Some("NEXT(project)"), Some("NEXT(project)")),
        ]);
        assert!(warnings.is_empty(), "{warnings:?}");

        let warnings = default_warnings(&[
            ("other", Some("NEXT(project)"), Some("NEXT(proj)")),
            ("gained", Some("NEXT"), Some("NEXT(project)")),
        ]);
        assert_eq!(
            warnings,
            vec![default_warning("other"), default_warning("gained")]
        );
    }

    #[test]
    fn one_sided_default_reports_unsupported() {
        let warnings = default_warnings(&[
            ("added", None, Some("'active'")),
            ("removed", Some("active"), None),
            ("neither", None, None),
        ]);
        assert_eq!(
            warnings,
            vec![default_warning("added"), default_warning("removed")]
        );
    }

    #[test]
    fn desired_default_the_writer_cannot_store_reports_unsupported() {
        let warnings = default_warnings(&[
            ("word", None, Some("active")),
            ("neither", None, None),
            ("typo", None, Some("some_typo")),
            ("call", None, Some("NOW()")),
            ("longer", None, Some("CURRENT_TIMESTAMPS")),
            ("suffixed", None, Some("NOT_CURRENT_TIMESTAMP")),
            ("replaced", Some("active"), Some("CURRENT_TIMESTAMP")),
        ]);
        assert_eq!(
            warnings,
            vec![
                default_warning("word"),
                default_warning("typo"),
                default_warning("call"),
                default_warning("longer"),
                default_warning("suffixed"),
                default_warning("replaced"),
            ]
        );
    }

    #[test]
    fn current_timestamp_default_matches_a_live_column_without_default() {
        // The writer stores nothing for CURRENT_TIMESTAMP.
        let warnings = default_warnings(&[
            ("stamp", None, Some("CURRENT_TIMESTAMP")),
            ("lower", None, Some("current_timestamp")),
            ("mixed", None, Some("Current_Timestamp")),
            ("padded", None, Some("  CURRENT_TIMESTAMP  ")),
        ]);
        assert!(warnings.is_empty(), "{warnings:?}");
    }

    #[test]
    fn live_text_that_only_matches_the_raw_literal_reports_unsupported() {
        let warnings = default_warnings(&[
            ("boolish", Some("TRUE"), Some("TRUE")),
            ("quoted", Some("'active'"), Some("'active'")),
            ("bare", Some("backlog"), Some("backlog")),
        ]);
        assert_eq!(
            warnings,
            vec![
                default_warning("boolish"),
                default_warning("quoted"),
                default_warning("bare"),
            ]
        );
    }

    #[test]
    fn invalid_next_default_reports_unsupported_exactly_once() {
        let warnings = default_warnings(&[("seq", None, Some("NEXT()"))]);
        assert_eq!(warnings, vec![default_warning("seq")]);

        // Even identical raw text is not "unchanged": there is no raw fallback.
        let warnings = default_warnings(&[("seq", Some("NEXT()"), Some("NEXT()"))]);
        assert_eq!(warnings, vec![default_warning("seq")]);
    }

    // ---- 11: title_template changes ----

    /// Table with TEXT columns `cols` and the given `title_template`.
    fn ttbl(name: &str, cols: &[&str], template: Option<&str>) -> TableSchema {
        let mut t = tbl(name, cols.iter().map(|c| col(c, "TEXT")).collect());
        t.title_template = template.map(Into::into);
        t
    }

    fn set_tt(table: &str, template: &str) -> PlanOp {
        PlanOp::SetTitleTemplate {
            table: table.into(),
            template: template.into(),
        }
    }

    fn drop_tt(table: &str) -> PlanOp {
        PlanOp::DropTitleTemplate {
            table: table.into(),
        }
    }

    #[test]
    fn added_title_template_emits_set_title_template() {
        for (table, template) in [("contact", "{name}"), ("task", "{name}: it's {state}")] {
            let desired = ttbl(table, &["name", "state"], Some(template));
            let live = ttbl(table, &["name", "state"], None);
            let plan = diff(&doc(vec![desired]), &[Some(live)]);

            assert_eq!(plan.ops, vec![set_tt(table, template)]);
            assert!(plan.unsupported.is_empty(), "{:?}", plan.unsupported);
        }
    }

    #[test]
    fn changed_title_template_emits_set_title_template() {
        // Suffix-only, trailing-space-only and case-only edits are changes:
        // the comparison is exact, not prefix, trimmed or case-folded.
        for (old, new) in [
            ("{name}", "{state}"),
            ("{name}", "{name}!"),
            ("{name}", "{name} "),
            ("Task {name}", "TASK {name}"),
        ] {
            let desired = ttbl("contact", &["name", "state"], Some(new));
            let live = ttbl("contact", &["name", "state"], Some(old));
            let plan = diff(&doc(vec![desired]), &[Some(live)]);

            assert_eq!(plan.ops, vec![set_tt("contact", new)], "{old} -> {new}");
            assert!(plan.unsupported.is_empty(), "{:?}", plan.unsupported);
        }
    }

    #[test]
    fn removed_title_template_emits_drop_title_template() {
        for (table, template) in [("contact", "{name}"), ("task", "{name.title}")] {
            let desired = ttbl(table, &["name"], None);
            let live = ttbl(table, &["name"], Some(template));
            let plan = diff(&doc(vec![desired]), &[Some(live)]);

            assert_eq!(plan.ops, vec![drop_tt(table)]);
            assert!(plan.unsupported.is_empty(), "{:?}", plan.unsupported);
        }
    }

    #[test]
    fn unchanged_title_template_emits_no_op() {
        // `{name.title}` also proves a dotted placeholder alone, with no
        // rename, triggers nothing.
        for template in ["{name}", "{name.title}"] {
            let same = ttbl("contact", &["name"], Some(template));
            let plan = diff(&doc(vec![same.clone()]), &[Some(same)]);

            assert!(plan.is_empty(), "{:?}", plan.ops);
            assert!(plan.unsupported.is_empty(), "{:?}", plan.unsupported);
        }
    }

    #[test]
    fn title_template_change_keeps_the_stale_after_days_warning() {
        let mut desired = ttbl("contact", &["name"], Some("{name}"));
        desired.stale_after_days = Some(30);
        let live = ttbl("contact", &["name"], None);
        let plan = diff(&doc(vec![desired]), &[Some(live)]);

        assert_eq!(plan.ops, vec![set_tt("contact", "{name}")]);
        assert_eq!(plan.unsupported.len(), 1, "{:?}", plan.unsupported);
        assert!(
            plan.unsupported[0].contains("stale_after_days"),
            "{:?}",
            plan.unsupported
        );
    }

    #[test]
    fn created_type_with_title_template_emits_set_after_create() {
        let plain = ttbl("task", &["name"], Some("{name}"));
        let plan = diff(&doc(vec![plain.clone()]), &[None]);
        assert_eq!(
            plan.ops,
            vec![PlanOp::CreateType(plain), set_tt("task", "{name}")]
        );
        assert!(plan.unsupported.is_empty(), "{:?}", plan.unsupported);

        let mut keyed = ttbl("contact", &["email"], Some("<{email}>"));
        keyed.search_key = Some("email".into());
        let plan = diff(&doc(vec![keyed.clone()]), &[None]);
        assert_eq!(
            plan.ops,
            vec![
                PlanOp::CreateType(keyed),
                PlanOp::SetSearchKey {
                    table: "contact".into(),
                    column: Some("email".into()),
                },
                set_tt("contact", "<{email}>"),
            ],
            "SetSearchKey sits between CreateType and SetTitleTemplate"
        );
        assert!(plan.unsupported.is_empty(), "{:?}", plan.unsupported);
    }

    #[test]
    fn created_types_all_precede_the_first_types_set_title_template() {
        let a = ttbl("a", &["name"], Some("{name}"));
        let b = ttbl("b", &["name"], None);
        let plan = diff(&doc(vec![a.clone(), b.clone()]), &[None, None]);

        assert_eq!(
            plan.ops,
            vec![
                PlanOp::CreateType(a),
                PlanOp::CreateType(b),
                set_tt("a", "{name}"),
            ]
        );
    }

    // ---- 12: origin is not diffed ----

    #[test]
    fn origin_only_difference_yields_empty_plan() {
        let desired = tbl("a", vec![col("x", "TEXT")]);
        let mut live = tbl("a", vec![col("x", "TEXT")]);
        live.origin = Some("bundled".into());
        let plan = diff(&doc(vec![desired]), &[Some(live)]);

        assert!(plan.is_empty(), "origin differences must not generate ops");
        assert!(
            plan.unsupported.is_empty(),
            "origin differences must not be flagged unsupported"
        );
    }

    // ---- 13: renames are never inferred ----

    #[test]
    fn removed_plus_added_column_never_infers_rename() {
        let desired = tbl("a", vec![col("new_name", "TEXT")]);
        let live = tbl("a", vec![col("old_name", "TEXT")]);
        let plan = diff(&doc(vec![desired]), &[Some(live)]);

        assert!(
            !plan
                .ops
                .iter()
                .any(|op| matches!(op, PlanOp::RenameColumn { .. })),
            "a remove+add must never be collapsed into a RenameColumn"
        );
        assert!(
            plan.ops.contains(&PlanOp::DropColumn {
                table: "a".into(),
                column: "old_name".into(),
            }) && plan.ops.contains(&PlanOp::AddColumn {
                table: "a".into(),
                column: col("new_name", "TEXT"),
            }),
            "the result must be a DropColumn plus an AddColumn"
        );
        assert_eq!(
            plan.ops.len(),
            2,
            "exactly a DropColumn and an AddColumn, no phantom ops"
        );
    }

    // ---- 14: destructive ordering ----

    #[test]
    fn drop_column_sorts_after_additive_ops() {
        // One type that both gains "added" and loses "gone".
        let desired = tbl("a", vec![col("kept", "TEXT"), col("added", "INTEGER")]);
        let live = tbl("a", vec![col("kept", "TEXT"), col("gone", "INTEGER")]);
        let plan = diff(&doc(vec![desired]), &[Some(live)]);

        let add_idx = plan
            .ops
            .iter()
            .position(|op| matches!(op, PlanOp::AddColumn { .. }))
            .expect("an AddColumn op is expected");
        let drop_idx = plan
            .ops
            .iter()
            .position(|op| matches!(op, PlanOp::DropColumn { .. }))
            .expect("a DropColumn op is expected");

        assert!(
            drop_idx > add_idx,
            "DropColumn must appear after every additive op"
        );
        assert_eq!(
            plan.ops.len(),
            2,
            "exactly one AddColumn and one DropColumn, no phantom ops"
        );
    }

    #[test]
    fn all_drops_sort_after_all_adds_across_types() {
        let desired_a = tbl("a", vec![col("kept", "TEXT"), col("added_a", "INTEGER")]);
        let live_a = tbl("a", vec![col("kept", "TEXT"), col("gone_a", "INTEGER")]);
        let desired_b = tbl("b", vec![col("kept", "TEXT"), col("added_b", "INTEGER")]);
        let live_b = tbl("b", vec![col("kept", "TEXT"), col("gone_b", "INTEGER")]);
        let plan = diff(
            &doc(vec![desired_a, desired_b]),
            &[Some(live_a), Some(live_b)],
        );

        let last_add = plan
            .ops
            .iter()
            .rposition(|op| matches!(op, PlanOp::AddColumn { .. }))
            .expect("AddColumn ops are expected");
        let first_drop = plan
            .ops
            .iter()
            .position(|op| matches!(op, PlanOp::DropColumn { .. }))
            .expect("DropColumn ops are expected");

        assert!(
            first_drop > last_add,
            "every DropColumn must come after every AddColumn, even across types"
        );
        assert_eq!(
            plan.ops.len(),
            4,
            "exactly two AddColumns and two DropColumns across the two types, no phantom ops"
        );
    }

    // ---- 15: explicit column-rename directive ----

    /// A valid rename directive (from IS in live, to is NOT in live, to IS in
    /// desired) emits exactly one RenameColumn and suppresses the DropColumn
    /// of `from` and the AddColumn of `to`. Without the directive this same
    /// shape is a Drop+Add (see removed_plus_added_column_never_infers_rename);
    /// the directive is what turns it into a data-preserving rename.
    #[test]
    fn rename_directive_emits_rename_not_drop_add() {
        let desired = tbl("a", vec![col("owner", "TEXT")]);
        let live = tbl("a", vec![col("assignee", "TEXT")]);
        let plan = diff(
            &doc_with_renames(vec![desired], vec![rename("a", "assignee", "owner")]),
            &[Some(live)],
        );

        assert_eq!(
            plan.ops,
            vec![PlanOp::RenameColumn {
                table: "a".into(),
                from: "assignee".into(),
                to: "owner".into(),
            }],
            "a valid rename directive must yield exactly one RenameColumn"
        );
        assert!(
            !plan
                .ops
                .iter()
                .any(|op| matches!(op, PlanOp::DropColumn { .. } | PlanOp::AddColumn { .. })),
            "a valid rename must not also Drop `from` or Add `to`"
        );
        assert!(plan.unsupported.is_empty());
    }

    /// A rename directive whose `from` is absent in live has nothing to
    /// rename. It must NOT silently no-op: record an unsupported message
    /// naming the offending column and emit no RenameColumn.
    #[test]
    fn rename_directive_with_absent_from_records_unsupported_no_rename() {
        let desired = tbl("a", vec![col("owner", "TEXT")]);
        // live has no `assignee` column.
        let live = tbl("a", vec![col("owner", "TEXT")]);
        let plan = diff(
            &doc_with_renames(vec![desired], vec![rename("a", "assignee", "owner")]),
            &[Some(live)],
        );

        assert!(
            !plan
                .ops
                .iter()
                .any(|op| matches!(op, PlanOp::RenameColumn { .. })),
            "a rename whose `from` is absent must not emit a RenameColumn"
        );
        assert_eq!(
            plan.unsupported.len(),
            1,
            "exactly one warning for the invalid rename"
        );
        assert!(
            plan.unsupported[0].contains("assignee"),
            "warning must name the offending column: {}",
            plan.unsupported[0]
        );
    }

    /// A rename directive whose `to` already exists in live is a target-name
    /// collision. It must NOT silently no-op: record an unsupported message
    /// naming the offending column and emit no RenameColumn.
    #[test]
    fn rename_directive_with_colliding_to_records_unsupported_no_rename() {
        // desired keeps both `owner` and `assignee` so the differ does not try
        // to drop the existing target; the directive itself is the conflict.
        let desired = tbl("a", vec![col("owner", "TEXT"), col("assignee", "TEXT")]);
        // live already has both names: renaming assignee -> owner collides.
        let live = tbl("a", vec![col("owner", "TEXT"), col("assignee", "TEXT")]);
        let plan = diff(
            &doc_with_renames(vec![desired], vec![rename("a", "assignee", "owner")]),
            &[Some(live)],
        );

        assert!(
            !plan
                .ops
                .iter()
                .any(|op| matches!(op, PlanOp::RenameColumn { .. })),
            "a rename whose target already exists must not emit a RenameColumn"
        );
        assert_eq!(
            plan.unsupported.len(),
            1,
            "exactly one warning for the colliding rename"
        );
        assert!(
            plan.unsupported[0].contains("owner"),
            "warning must name the offending target column: {}",
            plan.unsupported[0]
        );
    }

    /// Any RenameColumn op must come before any DropColumn op so the live
    /// data is moved to the new name before unrelated columns are removed.
    #[test]
    fn rename_column_sorts_before_drop_column() {
        // `assignee` -> `owner` rename, plus an unrelated `gone` column drop.
        let desired = tbl("a", vec![col("owner", "TEXT")]);
        let live = tbl("a", vec![col("assignee", "TEXT"), col("gone", "INTEGER")]);
        let plan = diff(
            &doc_with_renames(vec![desired], vec![rename("a", "assignee", "owner")]),
            &[Some(live)],
        );

        let rename_idx = plan
            .ops
            .iter()
            .position(|op| matches!(op, PlanOp::RenameColumn { .. }))
            .expect("a RenameColumn op is expected");
        let drop_idx = plan
            .ops
            .iter()
            .position(|op| matches!(op, PlanOp::DropColumn { .. }))
            .expect("a DropColumn op is expected");

        assert!(
            rename_idx < drop_idx,
            "RenameColumn must appear before DropColumn"
        );
    }

    /// A valid rename that ALSO changes the column's data_type must surface
    /// the type change, not swallow it. The plan emits the RenameColumn AND
    /// an AlterColumnType targeting the NEW column name with the desired type.
    /// This guards against an impl that suppresses the whole column on rename.
    #[test]
    fn rename_with_retype_also_emits_alter_column_type() {
        // live `assignee` is TEXT; desired `owner` is VARCHAR(100).
        let desired = tbl("a", vec![col("owner", "VARCHAR(100)")]);
        let live = tbl("a", vec![col("assignee", "TEXT")]);
        let plan = diff(
            &doc_with_renames(vec![desired], vec![rename("a", "assignee", "owner")]),
            &[Some(live)],
        );

        assert!(
            plan.ops.contains(&PlanOp::RenameColumn {
                table: "a".into(),
                from: "assignee".into(),
                to: "owner".into(),
            }),
            "the rename itself must be emitted"
        );
        assert!(
            plan.ops.contains(&PlanOp::AlterColumnType {
                table: "a".into(),
                column: "owner".into(),
                new_type: "VARCHAR(100)".into(),
            }),
            "the type change must be surfaced against the NEW column name, not dropped: {:?}",
            plan.ops
        );
    }

    // ---- 16: unique_together deltas on existing types ----

    /// Build a `unique_together` value from string literals.
    fn uniq(constraints: &[&[&str]]) -> Option<Vec<Vec<String>>> {
        Some(
            constraints
                .iter()
                .map(|c| c.iter().map(|s| s.to_string()).collect())
                .collect(),
        )
    }

    /// Table with TEXT columns `cols` and the given `unique_together`.
    fn utbl(name: &str, cols: &[&str], unique: Option<Vec<Vec<String>>>) -> TableSchema {
        let mut t = tbl(name, cols.iter().map(|c| col(c, "TEXT")).collect());
        t.unique_together = unique;
        t
    }

    fn add_uc(table: &str, cols: &[&str]) -> PlanOp {
        PlanOp::AddUniqueConstraint {
            table: table.into(),
            columns: cols.iter().map(|c| c.to_string()).collect(),
        }
    }

    fn drop_uc(table: &str, cols: &[&str]) -> PlanOp {
        PlanOp::DropUniqueConstraint {
            table: table.into(),
            columns: cols.iter().map(|c| c.to_string()).collect(),
        }
    }

    /// Only the unique-constraint ops of a plan, in plan order.
    fn unique_ops(ops: &[PlanOp]) -> Vec<&PlanOp> {
        ops.iter()
            .filter(|op| {
                matches!(
                    op,
                    PlanOp::AddUniqueConstraint { .. } | PlanOp::DropUniqueConstraint { .. }
                )
            })
            .collect()
    }

    fn mentions_unique_together(unsupported: &[String]) -> bool {
        unsupported.iter().any(|m| m.contains("unique_together"))
    }

    const MEMBER_COLS: &[&str] = &["person", "person_id", "team"];
    const BOOKING_COLS: &[&str] = &["day", "room"];

    #[test]
    fn added_unique_constraint_on_existing_type_yields_add_not_unsupported() {
        let desired = utbl("membership", MEMBER_COLS, uniq(&[&["person", "team"]]));
        let live = utbl("membership", MEMBER_COLS, None);
        let plan = diff(&doc(vec![desired]), &[Some(live)]);

        assert_eq!(
            plan.ops,
            vec![add_uc("membership", &["person", "team"])],
            "a new constraint on an existing type must be exactly one AddUniqueConstraint"
        );
        assert!(
            !mentions_unique_together(&plan.unsupported),
            "a supported unique_together change must not be flagged unsupported: {:?}",
            plan.unsupported
        );
        assert!(plan.unsupported.is_empty());
    }

    #[test]
    fn added_constraint_beside_existing_prefix_constraint_adds_only_the_new_one() {
        // Live [day] is a prefix of desired [day, room]: a prefix match must
        // not count the new constraint as already present.
        let desired = utbl("booking", BOOKING_COLS, uniq(&[&["day"], &["day", "room"]]));
        let live = utbl("booking", BOOKING_COLS, uniq(&[&["day"]]));
        let plan = diff(&doc(vec![desired]), &[Some(live)]);

        assert_eq!(plan.ops, vec![add_uc("booking", &["day", "room"])]);
        assert!(!mentions_unique_together(&plan.unsupported));
    }

    #[test]
    fn removed_unique_constraint_on_existing_type_yields_drop_not_unsupported() {
        let desired = utbl("membership", MEMBER_COLS, None);
        let live = utbl("membership", MEMBER_COLS, uniq(&[&["person", "team"]]));
        let plan = diff(&doc(vec![desired]), &[Some(live)]);

        assert_eq!(
            plan.ops,
            vec![drop_uc("membership", &["person", "team"])],
            "a constraint gone from desired must be exactly one DropUniqueConstraint"
        );
        assert!(plan.unsupported.is_empty(), "{:?}", plan.unsupported);
    }

    #[test]
    fn removed_one_of_two_constraints_drops_only_that_one() {
        let desired = utbl("booking", BOOKING_COLS, uniq(&[&["day", "room"]]));
        let live = utbl("booking", BOOKING_COLS, uniq(&[&["day"], &["day", "room"]]));
        let plan = diff(&doc(vec![desired]), &[Some(live)]);

        assert_eq!(plan.ops, vec![drop_uc("booking", &["day"])]);
        assert!(!mentions_unique_together(&plan.unsupported));
    }

    #[test]
    fn changed_constraint_columns_yield_drop_old_and_add_new() {
        // `person_id` shares a prefix with `person`: substring matching fails.
        let desired = utbl("membership", MEMBER_COLS, uniq(&[&["person_id", "team"]]));
        let live = utbl("membership", MEMBER_COLS, uniq(&[&["person", "team"]]));
        let plan = diff(&doc(vec![desired]), &[Some(live)]);

        let ops = unique_ops(&plan.ops);
        assert_eq!(ops.len(), 2, "exactly one add and one drop: {:?}", plan.ops);
        assert!(
            ops.contains(&&add_uc("membership", &["person_id", "team"])),
            "{:?}",
            ops
        );
        assert!(
            ops.contains(&&drop_uc("membership", &["person", "team"])),
            "{:?}",
            ops
        );
        assert_eq!(plan.ops.len(), 2, "no phantom ops: {:?}", plan.ops);
        assert!(!mentions_unique_together(&plan.unsupported));
    }

    #[test]
    fn reordered_constraint_columns_are_unchanged() {
        let desired = utbl("membership", MEMBER_COLS, uniq(&[&["team", "person"]]));
        let live = utbl("membership", MEMBER_COLS, uniq(&[&["person", "team"]]));
        let plan = diff(&doc(vec![desired]), &[Some(live)]);

        assert!(
            plan.is_empty(),
            "column order inside a constraint is not a change: {:?}",
            plan.ops
        );
        assert!(plan.unsupported.is_empty(), "{:?}", plan.unsupported);
    }

    #[test]
    fn reordered_constraint_list_is_unchanged() {
        // Set-of-sets: both the constraint order and each constraint's column
        // order differ, yet the constraint sets are equal.
        let desired = utbl("booking", BOOKING_COLS, uniq(&[&["room", "day"], &["day"]]));
        let live = utbl("booking", BOOKING_COLS, uniq(&[&["day"], &["day", "room"]]));
        let plan = diff(&doc(vec![desired]), &[Some(live)]);

        assert!(plan.is_empty(), "{:?}", plan.ops);
        assert!(plan.unsupported.is_empty(), "{:?}", plan.unsupported);
    }

    #[test]
    fn absent_or_identical_unique_together_yields_no_unique_op() {
        let none = utbl("membership", MEMBER_COLS, None);
        let plan = diff(&doc(vec![none.clone()]), &[Some(none)]);
        assert!(plan.is_empty(), "both None: {:?}", plan.ops);
        assert!(plan.unsupported.is_empty());

        let same = utbl(
            "booking",
            BOOKING_COLS,
            uniq(&[&["day", "room"], &["room"]]),
        );
        let plan = diff(&doc(vec![same.clone()]), &[Some(same)]);
        assert!(plan.is_empty(), "identical constraints: {:?}", plan.ops);
        assert!(plan.unsupported.is_empty());
    }

    #[test]
    fn empty_inner_constraint_is_skipped() {
        let desired = utbl("membership", MEMBER_COLS, Some(vec![vec![]]));
        let live = utbl("membership", MEMBER_COLS, None);
        let plan = diff(&doc(vec![desired]), &[Some(live)]);
        assert!(
            plan.is_empty(),
            "an empty constraint emits no op: {:?}",
            plan.ops
        );
        assert!(plan.unsupported.is_empty(), "{:?}", plan.unsupported);

        // An empty constraint beside a real one must not swallow the real one.
        let desired = utbl(
            "booking",
            BOOKING_COLS,
            Some(vec![vec![], vec!["day".into(), "room".into()]]),
        );
        let live = utbl("booking", BOOKING_COLS, None);
        let plan = diff(&doc(vec![desired]), &[Some(live)]);
        assert_eq!(plan.ops, vec![add_uc("booking", &["day", "room"])]);
    }

    #[test]
    fn unique_constraint_ops_carry_their_own_table_across_types() {
        let desired_m = utbl("membership", MEMBER_COLS, uniq(&[&["person", "team"]]));
        let live_m = utbl("membership", MEMBER_COLS, None);
        let desired_b = utbl("booking", BOOKING_COLS, None);
        let live_b = utbl("booking", BOOKING_COLS, uniq(&[&["day", "room"]]));
        let plan = diff(
            &doc(vec![desired_m, desired_b]),
            &[Some(live_m), Some(live_b)],
        );

        assert_eq!(plan.ops.len(), 2, "{:?}", plan.ops);
        assert!(
            plan.ops
                .contains(&add_uc("membership", &["person", "team"])),
            "{:?}",
            plan.ops
        );
        assert!(
            plan.ops.contains(&drop_uc("booking", &["day", "room"])),
            "{:?}",
            plan.ops
        );
        assert!(plan.unsupported.is_empty());
    }

    #[test]
    fn new_type_with_unique_together_emits_only_create_type() {
        let t = utbl("membership", MEMBER_COLS, uniq(&[&["person", "team"]]));
        let plan = diff(&doc(vec![t.clone()]), &[None]);

        assert_eq!(
            plan.ops,
            vec![PlanOp::CreateType(t)],
            "create path is unchanged"
        );
        assert!(plan.unsupported.is_empty());
    }

    #[test]
    fn unique_together_change_coexists_with_other_attribute_changes() {
        let mut desired = utbl("membership", MEMBER_COLS, uniq(&[&["person", "team"]]));
        desired.search_key = Some("person".into());
        desired.title_template = Some("{{person}}".into());
        let live = utbl("membership", MEMBER_COLS, None);
        let plan = diff(&doc(vec![desired]), &[Some(live)]);

        assert!(
            plan.ops.contains(&PlanOp::SetSearchKey {
                table: "membership".into(),
                column: Some("person".into()),
            }),
            "{:?}",
            plan.ops
        );
        assert!(
            plan.ops
                .contains(&add_uc("membership", &["person", "team"])),
            "{:?}",
            plan.ops
        );
        assert_eq!(
            plan.ops.last(),
            Some(&set_tt("membership", "{{person}}")),
            "SetTitleTemplate comes after every other op: {:?}",
            plan.ops
        );
        assert_eq!(plan.ops.len(), 3, "{:?}", plan.ops);
        assert!(plan.unsupported.is_empty(), "{:?}", plan.unsupported);
    }

    #[test]
    fn changed_non_first_constraint_column_yields_drop_old_and_add_new() {
        // Same length, same smallest column (`day`): only the second sorted
        // column differs, so identity must compare the whole column set.
        let cols: &[&str] = &["day", "room", "slot"];
        let desired = utbl("booking", cols, uniq(&[&["day", "slot"]]));
        let live = utbl("booking", cols, uniq(&[&["day", "room"]]));
        let plan = diff(&doc(vec![desired]), &[Some(live)]);

        assert_eq!(
            plan.ops.len(),
            2,
            "exactly one drop and one add: {:?}",
            plan.ops
        );
        assert!(
            plan.ops.contains(&add_uc("booking", &["day", "slot"])),
            "{:?}",
            plan.ops
        );
        assert!(
            plan.ops.contains(&drop_uc("booking", &["day", "room"])),
            "{:?}",
            plan.ops
        );
        assert!(plan.unsupported.is_empty(), "{:?}", plan.unsupported);
    }

    #[test]
    fn constraint_on_column_added_in_same_plan_sorts_after_add_column() {
        // `team` is new in desired and the new constraint depends on it: the
        // AddColumn must come first or the constraint has nothing to cover.
        let desired = utbl(
            "membership",
            &["person", "team"],
            uniq(&[&["person", "team"]]),
        );
        let live = utbl("membership", &["person"], None);
        let plan = diff(&doc(vec![desired]), &[Some(live)]);

        assert_eq!(
            plan.ops,
            vec![
                PlanOp::AddColumn {
                    table: "membership".into(),
                    column: col("team", "TEXT"),
                },
                add_uc("membership", &["person", "team"]),
            ],
            "AddColumn must precede the AddUniqueConstraint that needs it"
        );
        assert!(plan.unsupported.is_empty(), "{:?}", plan.unsupported);
    }

    #[test]
    fn dropped_constraint_sorts_before_drop_of_its_own_column() {
        // `team` and the constraint covering it both leave desired: the
        // constraint must go before the column it references.
        let desired = utbl("membership", &["person"], None);
        let live = utbl(
            "membership",
            &["person", "team"],
            uniq(&[&["person", "team"]]),
        );
        let plan = diff(&doc(vec![desired]), &[Some(live)]);

        assert_eq!(
            plan.ops,
            vec![
                drop_uc("membership", &["person", "team"]),
                PlanOp::DropColumn {
                    table: "membership".into(),
                    column: "team".into(),
                },
            ],
            "DropUniqueConstraint must precede the DropColumn of a column it covers"
        );
        assert!(plan.unsupported.is_empty(), "{:?}", plan.unsupported);
    }

    #[test]
    fn empty_inner_constraint_on_live_side_is_skipped() {
        let desired = utbl("membership", MEMBER_COLS, None);
        let live = utbl("membership", MEMBER_COLS, Some(vec![vec![]]));
        let plan = diff(&doc(vec![desired]), &[Some(live)]);
        assert!(
            plan.is_empty(),
            "a live empty constraint emits no drop: {:?}",
            plan.ops
        );
        assert!(plan.unsupported.is_empty(), "{:?}", plan.unsupported);

        // A live empty constraint beside a real one drops only the real one.
        let desired = utbl("booking", BOOKING_COLS, None);
        let live = utbl(
            "booking",
            BOOKING_COLS,
            Some(vec![vec![], vec!["day".into(), "room".into()]]),
        );
        let plan = diff(&doc(vec![desired]), &[Some(live)]);
        assert_eq!(plan.ops, vec![drop_uc("booking", &["day", "room"])]);
        assert!(plan.unsupported.is_empty(), "{:?}", plan.unsupported);
    }

    #[test]
    fn duplicate_constraint_within_one_side_yields_one_op() {
        // `[day, room]` and `[room, day]` are the same constraint (set-of-sets).
        let dup = uniq(&[&["day", "room"], &["room", "day"]]);

        let desired = utbl("booking", BOOKING_COLS, dup.clone());
        let live = utbl("booking", BOOKING_COLS, None);
        let plan = diff(&doc(vec![desired]), &[Some(live)]);
        assert_eq!(
            plan.ops,
            vec![add_uc("booking", &["day", "room"])],
            "a constraint declared twice in desired is added once"
        );
        assert!(plan.unsupported.is_empty(), "{:?}", plan.unsupported);

        let desired = utbl("booking", BOOKING_COLS, None);
        let live = utbl("booking", BOOKING_COLS, dup.clone());
        let plan = diff(&doc(vec![desired]), &[Some(live)]);
        assert_eq!(
            plan.ops,
            vec![drop_uc("booking", &["day", "room"])],
            "a constraint held twice in live is dropped once"
        );

        let desired = utbl("booking", BOOKING_COLS, dup);
        let live = utbl("booking", BOOKING_COLS, uniq(&[&["day", "room"]]));
        let plan = diff(&doc(vec![desired]), &[Some(live)]);
        assert!(
            plan.is_empty(),
            "duplicate of a present constraint is no change: {:?}",
            plan.ops
        );
    }

    // ---- 17: unique-constraint PlanOp public methods ----

    #[test]
    fn add_unique_constraint_renders_kind_describes_and_is_not_destructive() {
        let two = add_uc("membership", &["person", "team"]);
        assert_eq!(
            two.render_sql(),
            r#"ALTER TABLE "membership" ADD UNIQUE ("person", "team")"#
        );
        let one = add_uc("meeting-minutes", &["long-desc"]);
        assert_eq!(
            one.render_sql(),
            r#"ALTER TABLE "meeting-minutes" ADD UNIQUE ("long-desc")"#
        );

        for op in [&two, &one] {
            assert!(!op.render_sql().ends_with(';'), "{:?}", op);
            assert_eq!(op.kind(), "add_unique_constraint");
            assert!(
                !op.is_destructive(),
                "adding a constraint is not destructive"
            );
        }
        let d = two.describe();
        assert!(
            d.contains("membership") && d.contains("person") && d.contains("team"),
            "{d}"
        );
        let d = one.describe();
        assert!(
            d.contains("meeting-minutes") && d.contains("long-desc"),
            "{d}"
        );
        assert_ne!(
            two.describe(),
            drop_uc("membership", &["person", "team"]).describe()
        );
    }

    #[test]
    fn drop_unique_constraint_renders_kind_describes_and_is_destructive() {
        let two = drop_uc("booking", &["day", "room"]);
        assert_eq!(
            two.render_sql(),
            r#"ALTER TABLE "booking" DROP UNIQUE ("day", "room")"#
        );
        let one = drop_uc("membership", &["person_id"]);
        assert_eq!(
            one.render_sql(),
            r#"ALTER TABLE "membership" DROP UNIQUE ("person_id")"#
        );

        for op in [&two, &one] {
            assert!(!op.render_sql().ends_with(';'), "{:?}", op);
            assert_eq!(op.kind(), "drop_unique_constraint");
            assert!(op.is_destructive(), "dropping a constraint is destructive");
        }
        let d = two.describe();
        assert!(
            d.contains("booking") && d.contains("day") && d.contains("room"),
            "{d}"
        );
        let d = one.describe();
        assert!(d.contains("membership") && d.contains("person_id"), "{d}");
    }

    #[test]
    fn three_column_unique_constraint_renders_every_column_in_order() {
        assert_eq!(
            add_uc("t", &["a", "b", "c"]).render_sql(),
            r#"ALTER TABLE "t" ADD UNIQUE ("a", "b", "c")"#
        );
        assert_eq!(
            drop_uc("t", &["a", "b", "c"]).render_sql(),
            r#"ALTER TABLE "t" DROP UNIQUE ("a", "b", "c")"#
        );
    }

    #[test]
    fn unique_constraint_describe_states_its_own_direction_exactly() {
        assert_eq!(
            add_uc("membership", &["person", "team"]).describe(),
            "add unique constraint (person, team) on membership"
        );
        assert_eq!(
            drop_uc("booking", &["day", "room"]).describe(),
            "drop unique constraint (day, room) on booking"
        );
        assert_eq!(
            add_uc("t", &["a", "b", "c"]).describe(),
            "add unique constraint (a, b, c) on t"
        );
        assert_eq!(
            drop_uc("t", &["a", "b", "c"]).describe(),
            "drop unique constraint (a, b, c) on t"
        );
    }

    // ---- 18: title_template op ordering and rename interplay ----

    fn rename_op(table: &str, from: &str, to: &str) -> PlanOp {
        PlanOp::RenameColumn {
            table: table.into(),
            from: from.into(),
            to: to.into(),
        }
    }

    fn drop_col(table: &str, column: &str) -> PlanOp {
        PlanOp::DropColumn {
            table: table.into(),
            column: column.into(),
        }
    }

    #[test]
    fn set_title_templates_sort_between_other_ops_and_drops_across_types() {
        let add = |table: &str| PlanOp::AddColumn {
            table: table.into(),
            column: col("added", "TEXT"),
        };
        // Declared b-before-a: each group keeps declared order, not name order.
        let desired_b = ttbl("b", &["kept", "added"], Some("{added}"));
        let live_b = ttbl("b", &["kept", "gone"], Some("{gone}"));
        let desired_a = ttbl("a", &["kept", "added"], Some("{kept}"));
        let live_a = ttbl("a", &["kept", "gone"], None);
        let plan = diff(
            &doc(vec![desired_b, desired_a]),
            &[Some(live_b), Some(live_a)],
        );

        assert_eq!(
            plan.ops,
            vec![
                add("b"),
                add("a"),
                set_tt("b", "{added}"),
                set_tt("a", "{kept}"),
                drop_col("b", "gone"),
                drop_col("a", "gone"),
            ]
        );
        assert!(plan.unsupported.is_empty(), "{:?}", plan.unsupported);
    }

    #[test]
    fn set_title_template_sorts_after_every_other_non_drop_column_op() {
        let mut live = ttbl("task", &["name", "note", "gone"], None);
        live.columns[0].zone = Some(Zone::Body);
        live.unique_together = uniq(&[&["name", "note"]]);
        let mut desired = ttbl("task", &["name", "note"], Some("{name}"));
        desired.columns[0].data_type = "VARCHAR(50)".into();
        desired.columns[0].zone = Some(Zone::Body);
        desired.columns[1].zone = Some(Zone::Frontmatter);
        desired.search_key = Some("name".into());
        desired.singleton = true;
        let plan = diff(&doc(vec![desired]), &[Some(live)]);

        // The order inside the first group is not part of this contract; that
        // the whole group precedes the set, and the set the drop, is.
        let (first_group, tail) = plan.ops.split_at(5);
        for op in [
            PlanOp::AlterColumnType {
                table: "task".into(),
                column: "name".into(),
                new_type: "VARCHAR(50)".into(),
            },
            PlanOp::SetZone {
                table: "task".into(),
                column: "note".into(),
                zone: Zone::Frontmatter,
            },
            PlanOp::SetSearchKey {
                table: "task".into(),
                column: Some("name".into()),
            },
            PlanOp::SetSingleton {
                table: "task".into(),
                on: true,
            },
            drop_uc("task", &["name", "note"]),
        ] {
            assert!(first_group.contains(&op), "{op:?} in {:?}", plan.ops);
        }
        assert_eq!(tail, [set_tt("task", "{name}"), drop_col("task", "gone")]);
        assert!(plan.unsupported.is_empty(), "{:?}", plan.unsupported);
    }

    #[test]
    fn dereferenced_rename_on_a_later_type_drops_its_own_template_first() {
        let plan = diff(
            &doc_with_renames(
                vec![
                    ttbl("a", &["name", "added"], None),
                    ttbl("b", &["ref"], Some("{ref.title}")),
                ],
                vec![rename("b", "link", "ref")],
            ),
            &[
                Some(ttbl("a", &["name"], None)),
                Some(ttbl("b", &["link"], Some("{link.title}"))),
            ],
        );

        assert_eq!(
            plan.ops,
            vec![
                PlanOp::AddColumn {
                    table: "a".into(),
                    column: col("added", "TEXT"),
                },
                drop_tt("b"),
                rename_op("b", "link", "ref"),
                set_tt("b", "{ref.title}"),
            ]
        );
        assert!(plan.unsupported.is_empty(), "{:?}", plan.unsupported);
    }

    #[test]
    fn drop_title_template_sorts_before_an_earlier_types_set() {
        let plan = diff(
            &doc(vec![
                ttbl("a", &["name"], Some("{name}")),
                ttbl("b", &["name"], None),
            ]),
            &[
                Some(ttbl("a", &["name"], None)),
                Some(ttbl("b", &["name"], Some("{name}"))),
            ],
        );

        assert_eq!(plan.ops, vec![drop_tt("b"), set_tt("a", "{name}")]);
    }

    #[test]
    fn rename_of_dereferenced_column_drops_template_first_and_sets_it_last() {
        for (old, new) in [("{link.title}", "{ref.title}"), ("{link.fqn}", "{ref.fqn}")] {
            let plan = diff(
                &doc_with_renames(
                    vec![ttbl("task", &["ref"], Some(new))],
                    vec![rename("task", "link", "ref")],
                ),
                &[Some(ttbl("task", &["link", "gone"], Some(old)))],
            );

            assert_eq!(
                plan.ops,
                vec![
                    drop_tt("task"),
                    rename_op("task", "link", "ref"),
                    set_tt("task", new),
                    drop_col("task", "gone"),
                ],
                "live template {old}"
            );
            assert!(plan.unsupported.is_empty(), "{:?}", plan.unsupported);
        }
    }

    #[test]
    fn rename_of_dereferenced_column_sets_even_an_identical_template() {
        let template = "{link.title}";
        let plan = diff(
            &doc_with_renames(
                vec![ttbl("task", &["ref"], Some(template))],
                vec![rename("task", "link", "ref")],
            ),
            &[Some(ttbl("task", &["link"], Some(template)))],
        );

        assert_eq!(
            plan.ops,
            vec![
                drop_tt("task"),
                rename_op("task", "link", "ref"),
                set_tt("task", template),
            ]
        );
    }

    #[test]
    fn rename_of_dereferenced_column_with_template_removed_drops_it_once() {
        let plan = diff(
            &doc_with_renames(
                vec![ttbl("task", &["ref"], None)],
                vec![rename("task", "link", "ref")],
            ),
            &[Some(ttbl("task", &["link"], Some("{link.title}")))],
        );

        assert_eq!(
            plan.ops,
            vec![drop_tt("task"), rename_op("task", "link", "ref")]
        );
    }

    #[test]
    fn dereference_by_only_the_second_rename_drops_template_before_both() {
        let plan = diff(
            &doc_with_renames(
                vec![ttbl("task", &["label", "ref"], Some("{ref.title}"))],
                vec![
                    rename("task", "name", "label"),
                    rename("task", "link", "ref"),
                ],
            ),
            &[Some(ttbl(
                "task",
                &["name", "link"],
                Some("{name} {link.title}"),
            ))],
        );

        assert_eq!(
            plan.ops,
            vec![
                drop_tt("task"),
                rename_op("task", "name", "label"),
                rename_op("task", "link", "ref"),
                set_tt("task", "{ref.title}"),
            ]
        );
    }

    #[test]
    fn dereference_by_first_or_both_renames_drops_template_exactly_once() {
        for (old, new) in [
            ("{link.title} {owner}", "{ref.title} {holder}"),
            ("{link.title} {owner.title}", "{ref.title} {holder.title}"),
        ] {
            let plan = diff(
                &doc_with_renames(
                    vec![ttbl("task", &["ref", "holder"], Some(new))],
                    vec![
                        rename("task", "link", "ref"),
                        rename("task", "owner", "holder"),
                    ],
                ),
                &[Some(ttbl("task", &["link", "owner"], Some(old)))],
            );

            assert_eq!(
                plan.ops,
                vec![
                    drop_tt("task"),
                    rename_op("task", "link", "ref"),
                    rename_op("task", "owner", "holder"),
                    set_tt("task", new),
                ],
                "live template {old}"
            );
        }
    }

    #[test]
    fn rename_with_unchanged_unrelated_template_emits_only_the_rename() {
        let plan = diff(
            &doc_with_renames(
                vec![ttbl("task", &["name", "ref"], Some("{name}"))],
                vec![rename("task", "link", "ref")],
            ),
            &[Some(ttbl("task", &["name", "link"], Some("{name}")))],
        );

        assert_eq!(plan.ops, vec![rename_op("task", "link", "ref")]);
        assert!(plan.unsupported.is_empty(), "{:?}", plan.unsupported);
    }

    #[test]
    fn invalid_rename_beside_a_valid_one_keeps_the_template_drop() {
        // `ghost` is absent from live; `link` is the valid, dereferenced one.
        let plan = diff(
            &doc_with_renames(
                vec![ttbl("task", &["ref"], Some("{ref.title}"))],
                vec![
                    rename("task", "ghost", "ref"),
                    rename("task", "link", "ref"),
                ],
            ),
            &[Some(ttbl("task", &["link"], Some("{link.title}")))],
        );

        assert_eq!(
            plan.ops,
            vec![
                drop_tt("task"),
                rename_op("task", "link", "ref"),
                set_tt("task", "{ref.title}"),
            ]
        );
        assert_eq!(plan.unsupported.len(), 1, "{:?}", plan.unsupported);
        assert!(
            plan.unsupported[0].contains("ghost"),
            "{:?}",
            plan.unsupported
        );
    }

    #[test]
    fn rename_without_live_dereference_of_from_emits_no_drop_title_template() {
        // Bare placeholder, longer and suffix-sharing column names, and dotted
        // text outside a placeholder are all near misses of `{link.`.
        for old in ["{link}", "{linked.title}", "{uplink.title}", "link.title"] {
            // Only the DESIRED template dereferences; the live one decides.
            let plan = diff(
                &doc_with_renames(
                    vec![ttbl("task", &["ref"], Some("{ref.title}{link.title}"))],
                    vec![rename("task", "link", "ref")],
                ),
                &[Some(ttbl("task", &["link"], Some(old)))],
            );

            assert_eq!(
                plan.ops,
                vec![
                    rename_op("task", "link", "ref"),
                    set_tt("task", "{ref.title}{link.title}"),
                ],
                "live template {old}"
            );
        }
    }

    #[test]
    fn invalid_or_foreign_rename_emits_no_drop_title_template() {
        // `ref` already exists in live, so the directive is invalid.
        let plan = diff(
            &doc_with_renames(
                vec![ttbl("task", &["link", "ref"], Some("{ref.title}"))],
                vec![rename("task", "link", "ref")],
            ),
            &[Some(ttbl("task", &["link", "ref"], Some("{link.title}")))],
        );
        assert_eq!(plan.ops, vec![set_tt("task", "{ref.title}")]);
        assert_eq!(plan.unsupported.len(), 1, "{:?}", plan.unsupported);

        // A valid rename on `note` must not touch the template of `task`.
        let task = ttbl("task", &["link"], Some("{link.title}"));
        let plan = diff(
            &doc_with_renames(
                vec![task.clone(), ttbl("note", &["ref"], None)],
                vec![rename("note", "link", "ref")],
            ),
            &[Some(task), Some(ttbl("note", &["link"], None))],
        );
        assert_eq!(plan.ops, vec![rename_op("note", "link", "ref")]);
    }
}
