---
design: skip
default_model: sonnet
model_tier_rationale: one enum form and two conversions modeled on the cited REST functions; each rule has a named test that fails loudly; the 13 existing test call sites that gain unwrap are pinned by a count
eligibility: git rev-parse -q --verify refs/tags/v0.2.8
---

# FFI Field Value Carries a Nested Value as JSON Text

Source: `docs/dev/project-management/intake/processed/00253-ffi-field-value-json-form/discovery.md`
Scope: repo

## Overview

### Problem Statement
The FFI type `FieldValue` has four forms: `Str`, `Num`, `Bool` and `List` (`ddb-core/src/ffi/records.rs:377-384`). A `List` holds `FieldScalar` values only, because UniFFI 0.29 cannot express a type that contains itself through a list (`ddb-core/src/ffi/records.rs:367-375`). So `FieldValue` has no map and no nested list:

- **Read loses data.** `core_to_field_value` turns a map into an empty list and drops a list or a map inside a list (`ddb-core/src/ffi/records.rs:422-446`). Only a `tracing::warn!` records it. The `extra` list of `CreateResultRecord` and `UpdateResultRecord` uses this conversion (`extra_to_fields`, `ddb-core/src/ffi/records.rs:455-463`), so `update_structured` reports a wrong value, not an absent one (hold stub 00235).
- **Write is not possible.** `field_value_to_core` has no form for a map (`ddb-core/src/ffi/records.rs:411-420`).

REST carries the same values as JSON without loss (`ddb_value_to_json`, `ddb-server/src/rest.rs:171-185`; `json_scalar_to_value_strict`, `ddb-server/src/rest.rs:242-263`). FFI cannot.

The docs state this as a known limit of `FieldValue` (`docs/src/technical/ffi.md:124-129`). The maintainer decided on 2026-12-13 to close it with one form that carries the value as JSON text.

### Target Users
Apps that embed ddb through the Swift or Kotlin bindings and store a map or a nested list in frontmatter.

### Success Metrics
- A value that goes from the core to `FieldValue` and back is equal, for each value whose numbers are finite. The test `json_field_value_round_trips_nested_values` passes.
- A map written through FFI is stored as a YAML map, and a map written through REST arrives through FFI with all its content. The two e2e tests named in Phase 2 pass.
- `cargo build -p ddb-core` passes with default features.

## Functional Decomposition

### Capability: JSON form of a field value
One new form of `FieldValue` carries what the other four cannot.

#### Feature: Json form
- **Description**: `FieldValue` gets a fifth form, `Json(String)`, that holds the JSON text of one value.
- **Inputs**: none.
- **Outputs**: the form is part of the public FFI enum, after `List`.
- **Behavior**: `FieldValue::Str` is never decoded as JSON; the test `field_value_to_core_never_decodes_tagged_looking_strings` stays unchanged. `FieldScalar` does not change.

#### Feature: Read rule (core to FFI)
- **Description**: `core_to_field_value` returns `Json` for each value that the native forms cannot carry.
- **Inputs**: a core `Value`.
- **Outputs**: a `FieldValue`.
- **Behavior**: `Value::String`, `Value::Number` and `Value::Bool` give `Str`, `Num` and `Bool`, as today. A `Value::List` whose elements are all of these three gives `List`, as today. A `Value::Map`, and a `Value::List` with one or more `Value::List` or `Value::Map` elements, give `Json` with the compact JSON text of the whole value. No element is dropped, and the two `tracing::warn!` calls for dropped values are removed. The text has the keys of each object in sorted order (the core map is a `BTreeMap`). A number renders as `serde_json::json!` renders an `f64` (unverified library claim): `3.0` for three, and `null` for a number that is not finite. The conversion logs one `tracing::warn!` for each number that is not finite.

#### Feature: Write rule (FFI to core)
- **Description**: `field_value_to_core` accepts `Json` and can fail.
- **Inputs**: a `FieldValue`.
- **Outputs**: `Result<Value>`; the error is `DoogatError::Validation`.
- **Behavior**: The four old forms convert as today and never fail. For `Json`, the text is parsed with `serde_json::from_str` (unverified library claim). An object gives `Value::Map`, an array gives `Value::List`, text gives `Value::String`, a boolean gives `Value::Bool`, and a number gives `Value::Number` through `as_f64`. A `null` at any depth is refused with the message `null is not allowed in a JSON field value`. Text that is not JSON is refused with a message that starts with `field value is not valid JSON`. `fields_to_core` returns `Result<BTreeMap<String, Value>>` and puts the key in front of the message: `field '<key>': <message>`. `create_structured` and `update_structured` pass the error on with `map_err(DdbError::from)` before they build the command, so a refused value writes nothing. The one error policy table maps `DoogatError::Validation` to `DdbError::Validation`; this PRD adds no error code.

### Capability: Contract documentation
#### Feature: Docs and changelog
- **Description**: The docs state the rule and the changelog names the source break.
- **Inputs**: none.
- **Outputs**: `docs/src/technical/ffi.md` and `CHANGELOG.md`.
- **Behavior**: In `docs/src/technical/ffi.md`, the paragraph that starts with `Known limit:` is replaced by the read rule and the write rule above, with one example of the text for a map. It also says: an app that matches each form of `FieldValue` must add the `Json` case after it regenerates its bindings, and a number that is not finite inside a nested value arrives as `null`. `CHANGELOG.md` gets one entry under `Changed` with the scope `ffi`.

## Structural Decomposition

### Repository Structure

```
ddb-core/Cargo.toml                                   # serde_json becomes a normal dependency
ddb-core/src/ffi/mod.rs                               # registers the new module
ddb-core/src/ffi/field_json.rs                        # NEW. Maps to: Read rule, Write rule (JSON text conversion)
ddb-core/src/ffi/records.rs                           # Maps to: Json form, Read rule, Write rule
ddb-core/src/ffi/driver.rs                            # Maps to: Write rule (pass the error on)
ddb-core/src/ffi/tests.rs                             # registers the new test module
ddb-core/src/ffi/tests/field_json_tests.rs            # NEW. Unit tests and driver tests
ddb-core/src/ffi/tests/records_tests.rs               # two old tests removed; 13 call sites gain unwrap
tests/e2e/integration_structured_fields_input.rs      # Maps to: cross-interface e2e tests
docs/src/technical/ffi.md                             # Maps to: Docs and changelog
CHANGELOG.md                                          # Maps to: Docs and changelog
```

### Module: field_json
- **Maps to capability**: JSON form of a field value
- **Location**: `ddb-core/src/ffi/field_json.rs`, registered in `ddb-core/src/ffi/mod.rs`; `ddb-core/Cargo.toml`
- **Responsibility**: convert a core `Value` to JSON text and back, with the rules above. It lives in its own file because `ddb-core/src/ffi/records.rs` has 698 lines and the limit is 800.
- **Exports**: `value_to_json_text(&Value) -> String` and `value_from_json_text(&str) -> Result<Value>`, both `pub(super)`.
- **New symbols**: `field_json`, `value_to_json_text`, `value_from_json_text`

### Module: records and driver
- **Maps to capability**: JSON form of a field value
- **Location**: `ddb-core/src/ffi/records.rs`, `ddb-core/src/ffi/driver.rs`
- **Responsibility**: the `Json` form; the read rule in `core_to_field_value`; the write rule in `field_value_to_core` and `fields_to_core`; the two callers in the driver. The doc comments of `core_to_field_value`, `CreateResultRecord` and `UpdateResultRecord` no longer say that nested values degrade.
- **Exports**: `FieldValue` (one more form). `core_to_field_value` keeps its signature. `field_value_to_core` and `fields_to_core` return a `Result`.
- **New symbols**: `Json`

### Module: tests
- **Maps to capability**: JSON form of a field value
- **Location**: `ddb-core/src/ffi/tests/field_json_tests.rs`, registered in `ddb-core/src/ffi/tests.rs`; `ddb-core/src/ffi/tests/records_tests.rs`; `tests/e2e/integration_structured_fields_input.rs`
- **Responsibility**: pin each rule. The new unit tests go in a new file because `ddb-core/src/ffi/tests/records_tests.rs` has 868 lines.
- **Exports**: none.
- **New symbols**: `field_json_tests`, `core_map_arrives_as_json_text`, `core_list_with_a_nested_value_arrives_whole_as_json_text`, `json_field_value_round_trips_nested_values`, `json_field_value_stores_the_same_value_as_the_native_form`, `json_field_value_refuses_null_at_any_depth`, `json_field_value_refuses_text_that_is_not_json`, `json_text_writes_a_number_that_is_not_finite_as_null`, `fields_to_core_names_the_key_of_a_refused_value`, `create_structured_stores_a_json_map_and_update_returns_it`, `structured_write_with_bad_json_is_refused_and_commits_nothing`, `ffi_json_field_is_stored_as_a_nested_map`, `rest_nested_map_arrives_through_ffi_as_json_text`

### Module: docs
- **Maps to capability**: Contract documentation
- **Location**: `docs/src/technical/ffi.md`, `CHANGELOG.md`
- **Responsibility**: state the rule and the source break.
- **Exports**: none.

## Dependency Graph

### Foundation Layer (Phase 0)
No dependencies - built first.

- **field_json**: the JSON text conversion and the `serde_json` dependency.
- **records and driver**: built in the same task as field_json, so that no function is unused at the end of a task.

### Core Layer (Phase 1)
- **tests** (unit and driver tests): Depends on [field_json, records and driver]

### Integration Layer (Phase 2)
- **tests** (e2e): Depends on [records and driver]
- **docs**: Depends on [records and driver]

## Implementation Phases

### Phase 0: Foundation
**Goal**: `FieldValue` carries a nested value in both directions, and the crate builds without the `nosql` feature.

**Tasks**:
- [ ] In `ddb-core/Cargo.toml`, change the dependency line to `serde_json = "1"` and the feature line to `nosql = ["redb"]`. Create `ddb-core/src/ffi/field_json.rs` with `value_to_json_text` and `value_from_json_text` as the Read rule and the Write rule say, modeled on `ddb_value_to_json` and `json_scalar_to_value_strict` in `ddb-server/src/rest.rs`, and register it with `mod field_json;` in `ddb-core/src/ffi/mod.rs`. In `ddb-core/src/ffi/records.rs`, add `Json(String)` to `FieldValue` after `List`, with a doc comment; change `core_to_field_value` to the Read rule; change `field_value_to_core` to return `Result<Value>` and `fields_to_core` to return `Result<BTreeMap<String, Value>>` as the Write rule says; update the three doc comments named in the module block. In `ddb-core/src/ffi/driver.rs`, pass the error of `fields_to_core` on in `create_structured` and `update_structured`. In `ddb-core/src/ffi/tests/records_tests.rs`, delete `core_top_level_map_degrades_without_panicking` and `core_map_inside_list_is_dropped_not_panicked`, and add `.unwrap()` to each call of the two functions that now return a `Result`. Premise: `rg -c "field_value_to_core\(|fields_to_core\(" ddb-core/src/ffi/tests/records_tests.rs` prints 13 before the edit. Re-check at execution; if the count differs, apply the same edit to each call that the compiler reports and record the count. All of this is one task: after it, each new function has a caller in production code, so the lint gate passes without a suppression marker (no deps) - Acceptance: `cargo build -p ddb-core` passes; `cargo test -p ddb-core --lib ffi::tests::records_tests` passes; `rg -n "degrades|dropped_not_panicked" ddb-core/src/ffi/tests/records_tests.rs` finds nothing; no other test of that file is deleted (`rg -c "^fn " ddb-core/src/ffi/tests/records_tests.rs` is lower by two).

**Exit Criteria**: The crate builds with default features and the old conversion tests pass, except the two that pinned the loss.

### Phase 1: Core
**Goal**: Each rule has a test that fails when the rule breaks.

**Tasks**:
- [ ] Create `ddb-core/src/ffi/tests/field_json_tests.rs` and register it with `mod field_json_tests;` in `ddb-core/src/ffi/tests.rs`. Write the unit tests `core_map_arrives_as_json_text` (a map with one boolean gives `Json` with the text `{"nested":true}`), `core_list_with_a_nested_value_arrives_whole_as_json_text` (the list `["keep", {"nested":"x"}, 1.0]` gives one `Json` whose parsed text has three elements), `json_field_value_round_trips_nested_values` (a map that holds a list that holds a map goes core to FFI to core and is equal), `json_field_value_stores_the_same_value_as_the_native_form` (`Json` with the text `3` gives `Value::Number(3.0)`, and `Json` with `["a",true]` gives the same core list as `List`), `json_field_value_refuses_null_at_any_depth` (the texts `null`, `[1,null]` and `{"a":{"b":null}}` each give `DoogatError::Validation`), `json_field_value_refuses_text_that_is_not_json` (the text `{not json` gives `DoogatError::Validation`), `json_text_writes_a_number_that_is_not_finite_as_null` (a map with a NaN number gives text that contains `null`), and `fields_to_core_names_the_key_of_a_refused_value` (the message starts with `field 'meta': `). Write the driver tests on a doogat with no type, because a typed create checks each key against the typedef and refuses a map on a declared column (`stringify_typed_input_fields`, `ddb-core/src/service/write_helpers.rs:268-301`): `create_structured_stores_a_json_map_and_update_returns_it` (create with a `Json` map; the file read with `read_doogat` holds the YAML map; an `update_structured` that changes the title returns the key in `extra` as `Json` whose parsed text equals the input) and `structured_write_with_bad_json_is_refused_and_commits_nothing` (create and update each give `DdbError::Validation`; the `HEAD` commit of the repository is the same before and after) (depends on: Phase 0) - Acceptance: `cargo test -p ddb-core --lib field_json_tests` passes with the ten tests of that file.

**Exit Criteria**: `cargo test -p ddb-core --lib ffi::` passes.

### Phase 2: Integration
**Goal**: The same stored value is proven across two interfaces, and the contract is documented.

**Tasks**:
- [ ] In `tests/e2e/integration_structured_fields_input.rs`, add two tests on a doogat with no type (the helper `ffi_create` uses the type `sfi_task`, so these tests call `create_structured` with no type, and the REST body has no `type` member): `ffi_json_field_is_stored_as_a_nested_map` (an FFI create with `FieldValue::Json` of the text `{"owner":{"name":"a"},"steps":[1,2]}` under the key `meta`; the stored file holds `meta` as a YAML map with the nested key `owner`) and `rest_nested_map_arrives_through_ffi_as_json_text` (a REST create with the same object under `fields.meta`; an FFI `update_structured` that changes the title returns `meta` in `extra` as `FieldValue::Json`, and its parsed text equals the object). Change line 8 of the file's module comment: FFI now has one form that can be refused (depends on: Phase 1) - Acceptance: after `cargo build -p ddb-cli`, `cargo test -p ddb-e2e integration_structured_fields_input` passes with both new tests.
- [ ] Update `docs/src/technical/ffi.md` and `CHANGELOG.md` as the feature "Docs and changelog" says (depends on: Phase 1) - Acceptance: `rg -n "Known limit" docs/src/technical/ffi.md` finds nothing; `rg -n "FieldValue::Json|Json\(" docs/src/technical/ffi.md` finds the new form; `rg -n "\*\*ffi\*\*.*Json" CHANGELOG.md` finds the entry; `cd docs && mdbook build` succeeds.

**Exit Criteria**: `cargo build`, `cargo clippy --workspace --all-targets` and `cargo test-ci` pass; `cargo test -p ddb-e2e` passes (this PRD replaces a code path); `master` is pushed. No walkthrough: the change is reachable only through the FFI driver, which showboat cannot run; the driver tests and the two e2e tests are the proof.

## Test Strategy

### Critical Scenarios
- **Happy path**: an app writes a map as `Json` and reads it back from `extra` → Expected: the parsed text is equal to what it wrote.
- **Happy path**: a list of text, numbers and booleans → Expected: the form `List`, as before this PRD.
- **Edge case**: a list that holds one map → Expected: one `Json` value with each element; nothing dropped.
- **Edge case**: `Json` with the text `3` → Expected: the same core value as `Num(3.0)`.
- **Edge case**: a number that is not finite inside a map → Expected: `null` in the text and one log line.
- **Error case**: `Json` with `null` at any depth, or text that is not JSON → Expected: `DdbError::Validation`; no commit.

## Risks

- **An app that matches each form of `FieldValue` no longer compiles**: the new form is a source break for Swift and Kotlin code with a full `switch`. Mitigation: the `Changed` entry and the note in `ffi.md`.
- **A map that arrived as an empty list now arrives as `Json`**: an app that relied on the empty list sees a new form. Mitigation: the same entry names it; the old value was wrong.
- **Three JSON decoders can differ**: REST, GraphQL and FFI each have one. Mitigation: the FFI tests use the cases of the REST rule (number as `f64`, nested `null` refused), and `rest_nested_map_arrives_through_ffi_as_json_text` compares the two interfaces on one stored value. One shared decoder is out of scope.
- **The generated bindings in git stay old**: the tracked Kotlin file has no `FieldValue` at all, and the tracked Swift file is named in `.gitignore`. Mitigation: out of scope here; backlog PRD 00194 regenerates both in CI.

## Transport Impact

- **FFI**: Guaranteed - `create_structured` and `update_structured` accept `FieldValue::Json`; the `extra` list of both result records returns it for a map and for a list with a nested value. Source break for a full match over `FieldValue`.
- **CLI**: no change.
- **GraphQL**: no change. Its `fields` input accepts a nested object already (`gql_to_value_strict`, `ddb-server/src/schema/base_types/to_gql.rs:30-62`).
- **REST**: no change. It carries nested values as JSON in both directions.
- **PgWire**: no change.
- **NoSQL HTTP**: no change.
- **Cross-interface conformance plan**: `ffi_json_field_is_stored_as_a_nested_map` proves that the FFI write stores the value that the other interfaces store, and `rest_nested_map_arrives_through_ffi_as_json_text` proves that a REST write arrives through FFI without loss.
- **Errors, setup, performance, release**: no new error code (`VALIDATION_ERROR` through the policy table). No setup change. The conversion costs one JSON encode or decode for each nested value. Release note: the `Changed` entry; apps regenerate their bindings.
