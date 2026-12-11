//! Forward relation sub-filters for the GraphQL typed `where:` filter.
//!
//! A REFERENCES column can be filtered by a related entity's properties
//! (`{ category: { title: { eq: "X" } } }`), compiled to an EXISTS-over-join
//! against the auto-junction table. id-ops on the same field stay a direct
//! stored-column compare (back-compat). Junction names come from the
//! single-source-of-truth helpers in `ddb_core::indexer`.

use async_graphql::dynamic::{InputObject, InputValue, TypeRef};
use async_graphql::{Name, Value as GqlValue};
use ddb_core::indexer::{junction_parent_id_column, junction_ref_id_column, junction_table_name};
use ddb_core::types::TableSchema;
use indexmap::IndexMap;
use std::collections::HashMap;

use crate::filter::{
    build_conditions_into, build_operator_condition, filter_type_for_column, WhereCtx,
};
use crate::schema::{sanitize_field_name, sanitize_type_name};

/// id-ops that compare the parent's stored REFERENCES column directly,
/// preserving today's `category: { eq: id }` semantics.
const ID_OPS: &[&str] = &[
    "eq",
    "neq",
    "gt",
    "gte",
    "lt",
    "lte",
    "contains",
    "startsWith",
    "in",
    "notIn",
    "nin",
    "isNull",
];

/// Quantifier keys that traverse the junction with an EXISTS sub-filter.
const QUANTIFIERS: &[&str] = &["some", "none", "every"];

/// Reserved keys that must not be inlined as target columns in the relation
/// filter input (reachable via `some:`/`none:`/`every:` instead).
///
/// Derived as `ID_OPS` ∪ `QUANTIFIERS` so it can never drift from those two
/// sources: an operator-named target column must never be inlined (it would be
/// shadowed by the id-ops branch), nor a quantifier key.
fn reserved_relation_keys() -> std::collections::HashSet<&'static str> {
    ID_OPS.iter().chain(QUANTIFIERS).copied().collect()
}

/// Forward-relation emitter for a REFERENCES column `parent_col` on the
/// current row type, pointing at registered `target_table`.
///
/// Per key in the REFERENCES filter object:
/// - id-ops -> direct stored-column compare (no junction).
/// - `some`/`none`/`every` -> quantifier EXISTS over the junction.
/// - any other key -> implicit `some` over `{ <key>: <val> }`.
pub(crate) fn build_forward_relation(
    parent_col: &str,
    target_table: &str,
    value: &GqlValue,
    ctx: &mut WhereCtx,
) -> Result<Vec<String>, String> {
    let GqlValue::Object(filter_obj) = value else {
        return Ok(Vec::new());
    };

    let mut conditions = Vec::new();
    for (key, val) in filter_obj {
        let key = key.as_str();
        if ID_OPS.contains(&key) {
            let col_ref = match ctx.qualifier {
                None => format!("\"{parent_col}\""),
                Some(a) => format!("\"{a}\".\"{parent_col}\""),
            };
            if let Some(cond) = build_operator_condition(&col_ref, key, val, ctx.params) {
                conditions.push(cond);
            }
        } else if QUANTIFIERS.contains(&key) {
            conditions.push(emit_quantifier_exists(
                parent_col,
                target_table,
                key,
                val,
                ctx,
            )?);
        } else {
            // Inline target column -> implicit `some` over `{ key: val }`.
            let mut sub = IndexMap::new();
            sub.insert(Name::new(key), val.clone());
            let sub_obj = GqlValue::Object(sub);
            conditions.push(emit_quantifier_exists(
                parent_col,
                target_table,
                "some",
                &sub_obj,
                ctx,
            )?);
        }
    }
    Ok(conditions)
}

/// Forward quantifier EXISTS over the junction for a REFERENCES column on the
/// current row type: the current row is the parent (correlation on
/// `{table}_id`), the related target is reached via `{parent_col}_id`.
fn emit_quantifier_exists(
    parent_col: &str,
    target_table: &str,
    quantifier: &str,
    sub_value: &GqlValue,
    ctx: &mut WhereCtx,
) -> Result<String, String> {
    let junction = junction_table_name(&ctx.schema.table_name, parent_col);
    let correlation_col = junction_parent_id_column(&ctx.schema.table_name);
    let join_col = junction_ref_id_column(parent_col);
    emit_membership_exists(
        &junction,
        &correlation_col,
        &join_col,
        target_table,
        quantifier,
        sub_value,
        ctx,
    )
}

/// Emit a single quantifier EXISTS (`some`/`none`/`every`) over a junction
/// table, correlating `{correlation_col}` against the current row and joining
/// the target table on `{join_col}`. Consumes one alias for both `_j{n}` and
/// `_r{n}`, then compiles the sub-`where` object against the target schema with
/// a child ctx (alias `_r{n}`, depth+1). Shared by the forward and reverse
/// emitters, which differ only in which junction columns correlate vs. join.
fn emit_membership_exists(
    junction: &str,
    correlation_col: &str,
    join_col: &str,
    target_table: &str,
    quantifier: &str,
    sub_value: &GqlValue,
    ctx: &mut WhereCtx,
) -> Result<String, String> {
    let n = *ctx.alias_seq;
    *ctx.alias_seq += 1;
    let j_alias = format!("_j{n}");
    let r_alias = format!("_r{n}");

    let row_ref = ctx.row_ref().to_string();
    let correlation = format!("\"{j_alias}\".\"{correlation_col}\" = \"{row_ref}\".id");

    // Compile sub-conditions FIRST so the depth check at the top of
    // `build_conditions_into` always runs (even for an empty terminal), then
    // branch on whether the COMPILED conditions are empty.
    let sub_conditions = compile_membership_sub_conditions(target_table, &r_alias, sub_value, ctx)?;

    // Empty compiled sub-`where`: no JOIN needed; the quantifier reduces to
    // junction presence/absence (a junction row implies a related row, same
    // basis as the empty-`none` "uncategorized" form). Avoids emitting `AND ()`.
    if sub_conditions.is_empty() {
        return Ok(no_join_membership_sql(
            junction,
            &j_alias,
            &correlation,
            quantifier,
        ));
    }

    let sub_sql = sub_conditions.join(" AND ");

    let join_and_where = format!(
        "SELECT 1 FROM \"{junction}\" \"{j_alias}\" \
         JOIN \"{target_table}\" \"{r_alias}\" ON \"{r_alias}\".id = \"{j_alias}\".\"{join_col}\" \
         WHERE {correlation}"
    );

    let sql = match quantifier {
        "none" => format!("NOT EXISTS ({join_and_where} AND ({sub_sql}))"),
        "every" => format!("NOT EXISTS ({join_and_where} AND NOT ({sub_sql}))"),
        _ => format!("EXISTS ({join_and_where} AND ({sub_sql}))"),
    };
    Ok(sql)
}

/// Compile the target's sub-`where` object against `target_table`'s schema with
/// a child ctx (alias `r_alias`, depth+1). Returns the compiled sub-conditions,
/// or `Err` when the target schema is absent from the lookup. Split out of
/// `emit_membership_exists` to keep that function under the size limit; the
/// emitted SQL and bound params are unchanged.
fn compile_membership_sub_conditions(
    target_table: &str,
    r_alias: &str,
    sub_value: &GqlValue,
    ctx: &mut WhereCtx,
) -> Result<Vec<String>, String> {
    let target_schema = ctx
        .schemas
        .get(target_table)
        .ok_or_else(|| "relation target schema missing".to_string())?
        .clone();

    let mut sub_conditions = Vec::new();
    let mut child = WhereCtx {
        schema: &target_schema,
        schemas: ctx.schemas,
        qualifier: Some(r_alias),
        depth: ctx.depth + 1,
        alias_seq: &mut *ctx.alias_seq,
        params: &mut *ctx.params,
    };
    build_conditions_into(sub_value, &mut child, &mut sub_conditions)?;
    Ok(sub_conditions)
}

/// No-JOIN membership form for an empty (compiled) sub-`where`: the quantifier
/// reduces to junction presence/absence, with no `AND (...)` tail.
fn no_join_membership_sql(
    junction: &str,
    j_alias: &str,
    correlation: &str,
    quantifier: &str,
) -> String {
    match quantifier {
        // No related row at all ("uncategorized").
        "none" => {
            format!("NOT EXISTS (SELECT 1 FROM \"{junction}\" \"{j_alias}\" WHERE {correlation})")
        }
        // Every related row matches the empty (always-true) filter -> vacuously true.
        "every" => "1".to_string(),
        // Some related row matches the empty filter -> any related row exists.
        _ => format!("EXISTS (SELECT 1 FROM \"{junction}\" \"{j_alias}\" WHERE {correlation})"),
    }
}

/// Reverse-relation emitter: the current row is the REFERENCED type, and
/// `ref_type`'s `ref_col` REFERENCES it. Emits one quantifier EXISTS per
/// `some`/`none`/`every` key in the MembershipFilter object (other keys
/// ignored). The junction is `{ref_type}_{ref_col}`; correlation is on the
/// ref-id column (`{ref_col}_id`, holding the current row id), and the JOIN
/// reaches `ref_type` via its parent-id column (`{ref_type}_id`).
pub(crate) fn build_reverse_relation(
    ref_type: &str,
    ref_col: &str,
    value: &GqlValue,
    ctx: &mut WhereCtx,
) -> Result<Vec<String>, String> {
    let GqlValue::Object(filter_obj) = value else {
        return Ok(Vec::new());
    };

    let junction = junction_table_name(ref_type, ref_col);
    let correlation_col = junction_ref_id_column(ref_col);
    let join_col = junction_parent_id_column(ref_type);

    let mut conditions = Vec::new();
    for (key, val) in filter_obj {
        let key = key.as_str();
        if !QUANTIFIERS.contains(&key) {
            continue;
        }
        conditions.push(emit_membership_exists(
            &junction,
            &correlation_col,
            &join_col,
            ref_type,
            key,
            val,
            ctx,
        )?);
    }
    Ok(conditions)
}

// -- Input-type generation --

/// `{TargetTypeName}RelationFilter` input: id-ops on the parent's stored
/// column, quantifiers over the junction, and inlined target columns.
pub(crate) fn relation_filter_input(
    target_type_name: &str,
    target_schema: &TableSchema,
) -> InputObject {
    let mut input = InputObject::new(format!("{target_type_name}RelationFilter"));

    // id-ops on the parent stored column (back-compat with the old IDFilter).
    input = input
        .field(InputValue::new("eq", TypeRef::named(TypeRef::ID)))
        .field(InputValue::new("in", TypeRef::named_list(TypeRef::ID)))
        .field(InputValue::new("notIn", TypeRef::named_list(TypeRef::ID)))
        .field(InputValue::new("nin", TypeRef::named_list(TypeRef::ID)))
        .field(InputValue::new("isNull", TypeRef::named(TypeRef::BOOLEAN)));

    // Quantifiers over the junction, reusing the target's Where input.
    let where_type = format!("{target_type_name}Where");
    input = input
        .field(InputValue::new("some", TypeRef::named(&where_type)))
        .field(InputValue::new("none", TypeRef::named(&where_type)))
        .field(InputValue::new("every", TypeRef::named(&where_type)));

    // Inlined target columns (implicit `some`), skipping reserved-op names.
    let reserved = reserved_relation_keys();
    for col in &target_schema.columns {
        let gql_name = sanitize_field_name(&col.name);
        if reserved.contains(gql_name.as_str()) {
            continue;
        }
        let filter_type = filter_type_for_column(col);
        input = input.field(InputValue::new(&gql_name, TypeRef::named(filter_type)));
    }

    input
}

/// `{TypeName}MembershipFilter` input for the reverse relation: exposes only
/// the `some`/`none`/`every` quantifiers, each typed `{TypeName}Where`. No
/// id-ops or inlined columns (a reverse relation has no stored parent column).
pub(crate) fn membership_filter_input(type_name: &str) -> InputObject {
    let where_type = format!("{type_name}Where");
    InputObject::new(format!("{type_name}MembershipFilter"))
        .field(InputValue::new("some", TypeRef::named(&where_type)))
        .field(InputValue::new("none", TypeRef::named(&where_type)))
        .field(InputValue::new("every", TypeRef::named(&where_type)))
}

/// Every forward `RelationFilter` and reverse `MembershipFilter` input object
/// to register, each deduped by name. Keyed off `known_types` so it agrees
/// with `build_where_input` on which targets get a filter input.
pub(crate) fn relation_input_objects(
    type_schemas: &[TableSchema],
    known_types: &HashMap<String, String>,
) -> Vec<InputObject> {
    let mut objects = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let mut seen_membership = std::collections::HashSet::new();
    let by_name: HashMap<&str, &TableSchema> = type_schemas
        .iter()
        .map(|s| (s.table_name.as_str(), s))
        .collect();

    for schema in type_schemas {
        for col in &schema.columns {
            let Some(target) = col.references.as_ref() else {
                continue;
            };
            let Some(target_type_name) = known_types.get(target) else {
                continue;
            };
            let Some(target_schema) = by_name.get(target.as_str()) else {
                continue;
            };
            if seen.insert(target_type_name.clone()) {
                objects.push(relation_filter_input(target_type_name, target_schema));
            }
            // Reverse `MembershipFilter` for the referencing type `schema`,
            // emitted only when `schema` itself is a registered target.
            if known_types.get(&schema.table_name).is_some() {
                let ref_type_name = sanitize_type_name(&schema.table_name);
                if seen_membership.insert(ref_type_name.clone()) {
                    objects.push(membership_filter_input(&ref_type_name));
                }
            }
        }
    }
    objects
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::filter::SchemaLookup;
    use ddb_core::types::ColumnDef;

    /// Minimal current-row schema (`bookmark`); only `table_name` feeds the
    /// EXISTS correlation via `row_ref()`, so columns can stay empty.
    fn current_schema() -> TableSchema {
        TableSchema {
            table_name: "bookmark".into(),
            columns: Vec::<ColumnDef>::new(),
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

    /// `{ title: { eq: "X" } }` sub-`where`, non-empty so the emitter must
    /// resolve the target schema before compiling it.
    fn sub_where() -> GqlValue {
        let mut title_op = IndexMap::new();
        title_op.insert(Name::new("eq"), GqlValue::String("X".into()));
        let mut sub = IndexMap::new();
        sub.insert(Name::new("title"), GqlValue::Object(title_op));
        GqlValue::Object(sub)
    }

    // ── The membership EXISTS emitter must ERROR (not panic, not silently
    //    drop) when the relation's target table is absent from the lookup.
    //    The public forward path guards this case out via
    //    `resolve_reference_target`, so the emitter's `ok_or_else` is reachable
    //    only by calling it directly with a target missing from `schemas`. ──
    #[test]
    fn membership_emitter_errors_when_target_schema_absent() {
        let schema = current_schema();
        let schemas = SchemaLookup::new(); // empty -> `category` is absent
        let mut alias_seq = 0u32;
        let mut params = Vec::new();
        let mut ctx = WhereCtx {
            schema: &schema,
            schemas: &schemas,
            qualifier: None,
            depth: 0,
            alias_seq: &mut alias_seq,
            params: &mut params,
        };

        let result = emit_membership_exists(
            "bookmark_category",
            "bookmark_id",
            "category_id",
            "category",
            "some",
            &sub_where(),
            &mut ctx,
        );
        assert!(
            result.is_err(),
            "absent relation target schema must error, got: {result:?}"
        );
    }
}
