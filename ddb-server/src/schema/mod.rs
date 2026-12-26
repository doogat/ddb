mod base_types;
mod discovery_queries;
mod input;
mod mutations;
mod per_type_queries;
mod queries;
mod subscriptions;
mod type_defs;
use base_types::TypeSchemaMap;
pub(crate) use base_types::{
    pluralize_preserving_case, resolve_column, sanitize_field_name, sanitize_type_name,
};

use async_graphql::dynamic::*;
use ddb_core::types::TableSchema;

use crate::warning_extension::WarningExtensionFactory;

use std::collections::HashSet;
use std::sync::Arc;

use crate::actor::ActorHandle;
use crate::read_pool::ReadPool;
use crate::reload::SchemaReloader;

/// Fixed object types whose typedef list field also hits a fixed query field.
/// Such a typedef never built; it is skipped instead of replacing the type.
const RESERVED_OBJECT_TYPE_NAMES: &[&str] = &[
    "Doogat",
    "TypeDef",
    "CheckboxItem",
    "UnlinkedMention",
    "Suggestion",
    "StaleDoogat",
    "OrphanDoogat",
    "BrokenSequence",
    "TagEntry",
];

// -- Schema builder --

pub fn build_schema(
    actor: ActorHandle,
    read_pool: ReadPool,
    type_schemas: Vec<TableSchema>,
    reloader: Option<Arc<SchemaReloader>>,
) -> Result<Schema, String> {
    let (type_schemas, skipped_schemas) =
        split_off_reserved_typedefs(drop_duplicate_typedefs(type_schemas));

    let mut type_defs = type_defs::build_type_defs();
    let q = queries::build_query_fields(&type_schemas)?;
    let m = mutations::build_mutation_fields(&type_schemas);
    let s = subscriptions::build_subscription_fields(&q.known_types, &type_schemas);

    // PRD 00129 §4 (Option B): extend the base `Doogat` GraphQL object
    // with one nested accessor per registered typedef. e.g. `Doogat.link`
    // resolves to the `Link` typed object when the row's type is `link`,
    // and null otherwise. Available on every mutation response and read
    // path that returns a Doogat — eliminates the round-trip jink does
    // today through `links(where:{id:eq:...})` after every mutation.
    type_defs.doogat_type = base_types::add_typed_doogat_accessors(
        type_defs.doogat_type,
        &type_schemas,
        &q.known_types,
    );

    let mut dynamic_inputs = q.dynamic_inputs;
    dynamic_inputs.push(m.attach_input);

    let mut builder = Schema::build(
        q.query.type_name(),
        Some(m.mutation.type_name()),
        Some(s.subscription.type_name()),
    );

    builder = register_shared_types(builder, type_defs)
        .register(q.sequence_node_type)
        .register(q.sequence_info_type)
        .register(q.broken_sequence_type)
        .register(s.change_event_type)
        .register(m.sync_result_type)
        .register(m.delete_result_type)
        .register(m.broken_backlink_type)
        .register(m.singleton_conflict_type)
        .register(m.collision_loser_kept_verbatim_type)
        .register(m.compact_result_type)
        .register(m.git_maintenance_result_type)
        .register(m.upsert_result_type)
        .register(m.schema_apply_report_type)
        .register(m.plan_op_report_type)
        .register(q.query)
        .register(m.mutation)
        .register(s.subscription)
        .data(actor)
        .data(read_pool)
        .data(TypeSchemaMap(Arc::new(
            type_schemas
                .iter()
                .chain(&skipped_schemas)
                .map(|ts| (ts.table_name.clone(), ts.clone()))
                .collect(),
        )));

    for typed_obj in q.dynamic_types {
        builder = builder.register(typed_obj);
    }
    for input in dynamic_inputs {
        builder = builder.register(input);
    }
    if let Some(reloader) = reloader {
        builder = builder.data(reloader);
    }

    builder
        .extension(WarningExtensionFactory)
        .finish()
        .map_err(|e| e.to_string())
}

/// Keep only the first typedef of each table name.
fn drop_duplicate_typedefs(type_schemas: Vec<TableSchema>) -> Vec<TableSchema> {
    let mut seen = HashSet::new();
    type_schemas
        .into_iter()
        .filter(|s| {
            let is_first = seen.insert(s.table_name.clone());
            if !is_first {
                tracing::warn!(
                    typedef = %s.table_name,
                    "duplicate typedef table name; keeping the first typedef in the GraphQL schema"
                );
            }
            is_first
        })
        .collect()
}

/// Split into the typedefs to expose and those whose generated object type
/// name is in `RESERVED_OBJECT_TYPE_NAMES`.
fn split_off_reserved_typedefs(
    type_schemas: Vec<TableSchema>,
) -> (Vec<TableSchema>, Vec<TableSchema>) {
    type_schemas.into_iter().partition(|s| {
        let type_name = sanitize_type_name(&s.table_name);
        let is_reserved = RESERVED_OBJECT_TYPE_NAMES.contains(&type_name.as_str());
        if is_reserved {
            tracing::warn!(
                typedef = %s.table_name,
                fixed_type = %type_name,
                "typedef generates the name of a fixed GraphQL type; skipping it in the GraphQL schema"
            );
        }
        !is_reserved
    })
}

/// Render the GraphQL SDL for the repo at `repo_path` without serving it:
/// builds the same schema the live server builds and binds no listener.
/// Refreshes the derived index from HEAD first; a failed refresh is an error.
pub async fn render_sdl(repo_path: std::path::PathBuf) -> Result<String, String> {
    use crate::events::EventBus;
    use ddb_core::service::DoogatService;

    let svc = DoogatService::open(&repo_path).map_err(|e| e.to_string())?;
    svc.rebuild_if_stale().map_err(|e| e.to_string())?;
    let type_schemas = svc.list_type_schemas().map_err(|e| e.to_string())?;
    drop(svc);

    let event_bus = EventBus::new();
    let actor = ActorHandle::spawn(
        repo_path.clone(),
        event_bus,
        ddb_core::git_ops::DEFAULT_REMOTE_TIMEOUT,
    )
    .map_err(|e| e.to_string())?;
    let read_pool = ReadPool::new(repo_path, 1).map_err(|e| e.to_string())?;

    let schema = build_schema(actor, read_pool, type_schemas, None)?;
    Ok(schema.sdl())
}

/// Register core type definitions and shared filter types onto the schema builder.
fn register_shared_types(builder: SchemaBuilder, td: type_defs::TypeDefs) -> SchemaBuilder {
    builder
        .register(Scalar::new("JSON"))
        .register(td.doogat_type)
        .register(td.inline_field_type)
        .register(td.link_type)
        .register(td.search_hit_type)
        .register(td.search_connection_type)
        .register(td.column_info_type)
        .register(td.typedef_type)
        .register(td.sql_result_type)
        .register(td.create_input)
        .register(td.create_many_item_input)
        .register(td.update_input)
        .register(td.search_field_filter_input)
        .register(td.conflict_action_enum)
        .register(td.attachment_type)
        .register(td.checkbox_item_type)
        .register(td.unlinked_mention_type)
        .register(td.suggestion_type)
        .register(td.stale_doogat_type)
        .register(td.orphan_doogat_type)
        .register(td.tag_info_type)
        .register(td.tag_entry_type)
        .register(td.tag_entries_connection_type)
        .register(td.tag_entries_where_input)
        .register(crate::filter::string_filter())
        .register(crate::filter::int_filter())
        .register(crate::filter::float_filter())
        .register(crate::filter::bool_filter())
        .register(crate::filter::id_filter())
        .register(crate::filter::tags_filter())
        .register(crate::filter::sort_order_enum())
}

#[cfg(test)]
mod tests;
