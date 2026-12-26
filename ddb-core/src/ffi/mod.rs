//! UniFFI facade for the Doogat driver (Swift/Kotlin bindings).
//!
//! Split into `records` (uniffi `Record`/`Error` types + conversions),
//! `driver` (the `DoogatDriver` object and its exported methods), and `tests`.
//! Re-exports keep `ddb_core::ffi::<Item>` paths stable. PRD 00156.

mod driver;
mod records;

#[cfg(test)]
mod tests;

pub use driver::DoogatDriver;
pub use records::{
    AttachmentInfo, BrokenBacklinkRecord, ColumnDefRecord, ConflictActionRecord,
    CreateResultRecord, DdbError, DdbErrorContextEntry, DeleteResultRecord, FieldEntry,
    FieldEntryValue, FieldScalar, FieldValue, LinkKindRecord, LinkRecord, PaginatedSearchResult,
    ReadResultRecord, RebuildReport, RebuildWarningRecord, SchemaApplyReportRecord,
    SchemaPlanOpRecord, SchemaWarningRecord, SearchResult, SectionRecord, SqlResultRecord,
    TypeSchemaRecord, UpdateResultRecord, UpdateStructuredInput, ZoneRecord,
};
