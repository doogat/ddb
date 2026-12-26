use rusqlite::params_from_iter;

use crate::error::{codes, DoogatError, Result};
use crate::indexer::{extract_column_values, is_core_column, sql_column_type};
use crate::parser;
use crate::sql_engine::{SqlEngine, SqlResult};
use crate::types::TableSchema;

fn column_not_found(col: &str) -> DoogatError {
    DoogatError::SqlEngine(format!("column not found: {col}"))
}

/// Type of `col` in the materialized table. An error for a column that
/// `extract_column_values` does not yield (`type`, or an undeclared one).
fn probe_column_type(schema: &TableSchema, col: &str) -> Result<&'static str> {
    if ["id", "title", "date", "updated_at"]
        .iter()
        .any(|core| core.eq_ignore_ascii_case(col))
    {
        return Ok("TEXT");
    }
    schema
        .columns
        .iter()
        .find(|c| !is_core_column(&c.name) && c.name.eq_ignore_ascii_case(col))
        .map(|c| sql_column_type(&c.data_type))
        .ok_or_else(|| column_not_found(col))
}

/// Split an `ADD/DROP UNIQUE (...)` column list into trimmed, unquoted,
/// lowercase column names.
pub(in crate::sql_engine) fn parse_quoted_column_list(s: &str) -> Vec<String> {
    s.split(',')
        .map(|c| c.trim().trim_matches('"').to_lowercase())
        .collect()
}

fn sorted(columns: &[String]) -> Vec<String> {
    let mut out = columns.to_vec();
    out.sort();
    out
}

impl<'a> SqlEngine<'a> {
    /// Fail with `UNIQUE_VIOLATION` when two documents of the type hold the
    /// same non-NULL values in `columns`, buffered writes included.
    pub(in crate::sql_engine) fn check_unique_tuple(
        &self,
        schema: &TableSchema,
        columns: &[String],
    ) -> Result<()> {
        // Typed like the rebuilt table, so that SQLite compares equal values
        // (`1` and `01` in an INTEGER column) the same way in both.
        let definitions = columns
            .iter()
            .enumerate()
            .map(|(n, col)| Ok(format!("c{n} {}", probe_column_type(schema, col)?)))
            .collect::<Result<Vec<_>>>()?
            .join(", ");
        let conn = self.index.sql_conn();
        conn.execute(
            &format!("CREATE TEMP TABLE _ddb_unique_probe ({definitions})"),
            [],
        )?;
        let counted = self.count_duplicate_groups(schema, columns);
        let dropped = conn.execute("DROP TABLE _ddb_unique_probe", []);
        if let (Err(_), Err(error)) = (&counted, &dropped) {
            tracing::warn!(%error, "unique check: probe table not dropped");
        }
        let dup_count = counted?;
        dropped?;
        if dup_count > 0 {
            return Err(DoogatError::Structured {
                code: codes::UNIQUE_VIOLATION,
                message: format!(
                    "cannot add unique constraint ({}) on {}: {dup_count} duplicate group(s) exist; remove duplicates and retry",
                    columns.join(", "),
                    schema.table_name
                ),
                context: vec![],
            });
        }
        Ok(())
    }

    /// Fill `_ddb_unique_probe` with one tuple per document and count the
    /// groups of equal tuples.
    fn count_duplicate_groups(&self, schema: &TableSchema, columns: &[String]) -> Result<i64> {
        let conn = self.index.sql_conn();
        let documents = conn
            .prepare("SELECT id, path, updated_at FROM doogats WHERE type = ?1 ORDER BY path ASC")?
            .query_map([&schema.table_name], |row| {
                Ok((row.get(0)?, row.get(1)?, row.get(2)?))
            })?
            .collect::<rusqlite::Result<Vec<(String, String, Option<String>)>>>()?;

        let slots: Vec<String> = (1..=columns.len()).map(|n| format!("?{n}")).collect();
        let mut insert = conn.prepare(&format!(
            "INSERT INTO _ddb_unique_probe VALUES ({})",
            slots.join(", ")
        ))?;
        for (id, path, updated_at) in documents {
            // Not `NOT LIKE` in the query: `_` is a wildcard there and would
            // also skip real folders such as `ddb/xconflicts/`.
            if path.starts_with("ddb/_conflicts/") {
                continue;
            }
            let doogat = parser::parse(&self.read_content(&path)?, &path)?;
            let (names, _, values) = extract_column_values(schema, &id, &doogat, updated_at);
            let tuple = columns
                .iter()
                .map(|col| {
                    names
                        .iter()
                        .position(|name| name.trim_matches('"').eq_ignore_ascii_case(col))
                        .and_then(|at| values.get(at))
                        .ok_or_else(|| column_not_found(col))
                })
                .collect::<Result<Vec<_>>>()?;
            insert.execute(params_from_iter(tuple))?;
        }

        let probes: Vec<String> = (0..columns.len()).map(|n| format!("c{n}")).collect();
        Ok(conn.query_row(
            &format!(
                "SELECT COUNT(*) FROM (SELECT 1 FROM _ddb_unique_probe WHERE {} IS NOT NULL GROUP BY {} HAVING COUNT(*) > 1)",
                probes.join(" IS NOT NULL AND "),
                probes.join(", ")
            ),
            [],
            |row| row.get(0),
        )?)
    }

    pub(in crate::sql_engine) fn handle_add_unique_constraint(
        &mut self,
        table_name: &str,
        columns: &[String],
    ) -> Result<SqlResult> {
        let mut schema = self.load_schema(table_name)?;
        let cols = columns.join(", ");
        for col in columns {
            if !schema.columns.iter().any(|c| c.name.to_lowercase() == *col) {
                return Err(column_not_found(col));
            }
        }
        let key = sorted(columns);
        let existing = schema.unique_together.as_deref().unwrap_or_default();
        if existing.iter().any(|c| sorted(c) == key) {
            return Ok(SqlResult::Ok(format!(
                "unique constraint ({cols}) already present on {table_name}"
            )));
        }
        // Checked over the documents: the rebuild writes with INSERT OR REPLACE,
        // so a duplicate would silently drop a row from the index.
        self.check_unique_tuple(&schema, columns)?;
        schema
            .unique_together
            .get_or_insert_with(Vec::new)
            .push(columns.to_vec());
        self.update_typedef(table_name, &schema)?;
        self.rematerialize_or_defer(table_name)?;
        Ok(SqlResult::Ok(format!(
            "unique constraint ({cols}) added on {table_name}"
        )))
    }

    pub(in crate::sql_engine) fn handle_drop_unique_constraint(
        &mut self,
        table_name: &str,
        columns: &[String],
    ) -> Result<SqlResult> {
        let mut schema = self.load_schema(table_name)?;
        let cols = columns.join(", ");
        let key = sorted(columns);
        let mut constraints = schema.unique_together.take().unwrap_or_default();
        let before = constraints.len();
        constraints.retain(|c| sorted(c) != key);
        if constraints.len() == before {
            return Ok(SqlResult::Ok(format!(
                "unique constraint ({cols}) already absent on {table_name}"
            )));
        }
        schema.unique_together = (!constraints.is_empty()).then_some(constraints);
        self.update_typedef(table_name, &schema)?;
        self.rematerialize_or_defer(table_name)?;
        Ok(SqlResult::Ok(format!(
            "unique constraint ({cols}) dropped on {table_name}"
        )))
    }
}
