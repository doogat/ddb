# Discovery: FFI field value carries a nested value as JSON text

## Classification
Depth: standard | Date: 2026-12-23

Source: `idea.md` beside this file.

## Problem
The FFI type `FieldValue` has four forms: text, number, boolean, and a list of these three. UniFFI 0.29 cannot express a type that contains itself through a list, so `FieldValue` has no map and no nested list. When a stored frontmatter value crosses the FFI boundary outward, a map arrives as an empty list and a list or map inside a list is dropped. Only a log line records it. An app cannot send a map inward at all. REST carries the same values as JSON without loss in both directions. FFI loses them.

## Requirements

### Must have
- `FieldValue` gets one new form, `Json`, that holds the JSON text of one value.
- Read rule (core to FFI): text, number and boolean keep their native form. A list of only these three keeps the form `List`. A map, and a list that holds a list or a map, arrive as `Json` with the text of the whole value. No element is dropped.
- Write rule (FFI to core): the text of a `Json` value is parsed. An object, array, text, number or boolean becomes the matching core value, with a number as `f64`. A `null` at any depth is refused. Text that is not JSON is refused. A refused value gives a validation error and writes nothing.
- A value that goes core to FFI to core comes back equal, for each value whose numbers are finite.
- The rule applies to the `fields` input of `create_structured` and `update_structured` and to the `extra` list of both result records.
- `docs/src/technical/ffi.md` states the rule in place of the "Known limit" paragraph. `CHANGELOG.md` gets a `Changed` entry.

### Out of scope
- A recursive `FieldValue`. UniFFI cannot express it.
- One shared JSON decoder for REST, GraphQL and FFI. Each keeps its own.
- A change to any other interface.
- A new way to unset a field. `unset_fields` stays the only one.
- The generated Swift and Kotlin files. PRD 00194 regenerates them in CI.

## Constraints
- `FieldValue::Str` is never decoded as JSON. The test `field_value_to_core_never_decodes_tagged_looking_strings` pins this and stays.
- No panic in FFI code.
- `serde_json` is an optional dependency of `ddb-core` today (feature `nosql`). The FFI code is always compiled, so `serde_json` becomes a normal dependency.
- The app contract does not change. The conversion stays at the FFI boundary.

## Codebase Context
- **Relevant code**: `ddb-core/src/ffi/records.rs` (`FieldScalar`, `FieldValue`, `field_value_to_core`, `core_to_field_value`, `fields_to_core`, `extra_to_fields`), `ddb-core/src/ffi/driver.rs` (`create_structured`, `update_structured`), `ddb-core/src/types/value.rs` (core `Value`).
- **Conventions**: a core error `DoogatError::Validation` becomes `DdbError::Validation` through the one error policy table. Unit tests live in `ddb-core/src/ffi/tests/records_tests.rs` (conversion) and `ddb-core/src/ffi/tests/structured_crud_tests.rs` (through the driver).
- **Integration points**: `fields_to_core` cannot fail today; it must return an error for a refused `Json` value, and its two callers in `driver.rs` must pass the error on. The REST decoder `json_scalar_to_value_strict` and encoder `ddb_value_to_json` in `ddb-server/src/rest.rs` are the model for the rule.
- **Tests that change**: `core_top_level_map_degrades_without_panicking` and `core_map_inside_list_is_dropped_not_panicked` pin the old loss.

## Success Criteria
- A map written through `create_structured` as `Json` is stored as a YAML map, and `update_structured` returns it in `extra` as `Json` with equal content.
- A stored list that holds a map arrives as one `Json` value with all elements.
- `Json` text that is not JSON, or that holds `null`, gives `DdbError::Validation`, and the repository has no new commit.
- `cargo build -p ddb-core` passes with default features (no `nosql`).

## Risks
- **An app that matches every form of `FieldValue` no longer compiles**: the new form is a source break for Swift and Kotlin code with a full `switch`. Mitigation: the `Changed` entry in the changelog and a note in `ffi.md` say so.
- **A map that arrived as an empty list now arrives as `Json`**: an app that relied on the empty list sees a new form. Mitigation: the same changelog entry names it; the old value was wrong.
- **A number that is not finite inside a nested value has no JSON form**: `serde_json` writes it as `null`, and that text is refused on write. Mitigation: the PRD pins the output with a test and keeps one log line for this case. REST has the same limit.
- **Three JSON decoders can differ**: REST, GraphQL and FFI each have one. Mitigation: the FFI tests use the same cases as the REST rule (number as `f64`, nested `null` refused).

## Open Questions
- None.

## Discovery Log

No question was asked. The maintainer decided the form on 2026-12-13, and the code answers the rest.

### Q1: Which form carries the nested value: a new enum form, a new record member, or tagged text in `Str`?
**Answer** (inferred): a new enum form. The maintainer decision of 2026-12-13 says "one form that carries a nested value as JSON text". Tagged text is not possible: `field_value_to_core_never_decodes_tagged_looking_strings` forbids it.

### Q2: Which values use the new form on read?
**Answer** (inferred): only the values that the native forms cannot carry. The reads of text, number, boolean and plain lists then stay as they are for current apps.

### Q3: What happens to `null` in the JSON text?
**Answer** (inferred): it is refused at any depth, as in the REST decoder (`json_scalar_to_value_strict`). The core `Value` has no null form, and `unset_fields` removes a field.

### Q4: Which error does a refused value give?
**Answer** (inferred): `DoogatError::Validation`, as `normalize_update_fields` gives for bad field input. The policy table maps it to `DdbError::Validation`.

### Q5: Must this PRD regenerate the Swift and Kotlin files in git?
**Answer** (inferred): no. The tracked Kotlin file has no `FieldValue` at all (it is older than PRD 00177), and the tracked Swift file is named in `.gitignore`. PRD 00194 overwrites both with fresh output in CI.
