# FFI field value carries a nested value as JSON text

Status: processed, specced as PRD 00253. Recorded 2026-12-23.

## Idea (from the follow-up pass)

Source: hold stub `docs/dev/project-management/prds/hold/00235-triage-r2-cycle-2-the-result-records-extra-fiel-v1.md` and the maintainer decision of 2026-12-13 (plan `docs/dev/project-management/plans/next-master.md`, step "Write PRD: FFI field value carries a nested value as JSON text").

The FFI `FieldValue` gets one form that carries a nested value (a map, and a list with nested values) as JSON text, for read and for write. Today `core_to_field_value` in `ddb-core/src/ffi/records.rs` turns a map into an empty list and drops a nested element of a list. The test `core_top_level_map_degrades_without_panicking` pins that, and `docs/src/technical/ffi.md` documents it as a "Known limit".
