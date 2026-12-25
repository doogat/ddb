# Decision Audit Log: 00250-schema-apply-string-default-round-trips-v1

PRD: `00250-schema-apply-string-default-round-trips-v1.md`
Started: 2026-12-25T05:45:51Z
Completed: 2026-12-25T05:45:51Z
Autonomous: 9  |  Deferred: 1  |  Doubts: 0

### [autonomous] 2026-12-25T05:45:51Z

**Decision**: design for 00250 schema-apply default comparison

**Choice**: stored_default_form beside extract_default; differ compares Option reductions with no raw-string fallback; reduction errors always report

**Rationale**: PRD pins comparison in stored form; codex blocker on raw equality fixed and verified. A desired bare word against an identical live bare word now warns. Follow-ups: unquoted YAML scalar defaults are dropped; DEFAULT NULL stores an empty string

### [autonomous] 2026-12-25T05:45:51Z

**Decision**: A default that only the desired side has is silently treated as unchanged when the writer stores nothing for it (bare word `active`, typo `some_typo`, `NOW()`): `stored_default_form` returns `Ok(None)`, which equals a live `None`. This breaks the PRD must-have "A default that only one side has still reports it". `CURRENT_TIMESTAMP` is the one case the spec requires to stay equal; no test covers the other silent ones. DECIDED FIX: in `default_unchanged`, when `stored_default_form(literal)` is `Ok(None)`, return true only if live is `None` AND the trimmed literal equals `CURRENT_TIMESTAMP` ignoring ASCII case; every other `Ok(None)` literal reports the change. This replaces the design table's `Ok(r)` row for `r == None`; `Ok(Some(_))` and `Err(_)` rows do not change. Do not change the writer, `extract_default`, `validate_default_value` or `stored_default_form`. Add a differ test (live `None` with desired `active`, `some_typo` and `NOW()` each warn once; it must fail against the current code) and keep `current_timestamp_default_matches_a_live_column_without_default` green, extended with lowercase `current_timestamp`. In docs/src/technical/schema-apply.md:113 and the existing CHANGELOG.md entry for this fix, say that a desired default the engine cannot store (a bare word or a function call such as `NOW()`) reports a `default_value` change, and that `CURRENT_TIMESTAMP` is the exception.

**Choice**: auto-fixed

**Rationale**: fixed by review-close

### [autonomous] 2026-12-25T05:45:51Z

**Decision**: No test covers the PRD must-have "desired `TRUE` against stored `true`", which the diff newly makes converge: the service test writes and desires lowercase `true`, and the only `TRUE` differ case is live `TRUE`. Add `("flag", Some("true"), Some("TRUE"))` to an expect-no-warning differ test

**Choice**: auto-fixed

**Rationale**: fixed by review-close

### [autonomous] 2026-12-25T05:45:51Z

**Decision**: No test pins the documented bare-word behavior. Add `("bare", Some("backlog"), Some("backlog"))` expecting a warning, to pin the CHANGELOG's bare-word claim

**Choice**: auto-fixed

**Rationale**: fixed by review-close

### [autonomous] 2026-12-25T05:45:51Z

**Decision**: The `default_unchanged` comment says a literal with no stored form always counts as changed. That is false for `Ok(None)`, which matches an absent live default. Correct the comment to distinguish `Ok(None)` from `Err(_)`, which always warns (match the comment to the R1 fix)

**Choice**: auto-fixed

**Rationale**: fixed by review-close

### [autonomous] 2026-12-25T05:45:51Z

**Decision**: Desired default the writer cannot store is silent against a live column with no default (review cycle 1, R1)

**Choice**: Rework: Ok(None) counts as unchanged only for CURRENT_TIMESTAMP; every other non-stored literal warns. R2-R4 (tests, comment) go in the same rework

**Rationale**: The PRD says a one-sided default still reports, and names only CURRENT_TIMESTAMP as equal. The approved design accepted the silent case; the PRD outranks it. Internal function, no signature change

### [autonomous] 2026-12-25T05:45:51Z

**Decision**: Review cycle 1 findings R5, R7, R8, R9

**Choice**: Discarded, recorded in the review ledger

**Rationale**: Single-voice, or already over the size limit before this PRD, or required by the PRD and design

### [autonomous] 2026-12-25T05:45:51Z

**Decision**: The timestamp tests leave both `live.is_none()` and `trim()` in the `Ok(None)` arm unguarded. If `live.is_none() &&` is removed, every test still passes, and a live default replaced by desired `CURRENT_TIMESTAMP` then goes unreported. Add `("replaced", Some("active"), Some("CURRENT_TIMESTAMP"))` to a differ test expecting one warning, and a whitespace-padded `CURRENT_TIMESTAMP` against no live default expecting no warning

**Choice**: auto-fixed

**Rationale**: fixed by review-close

### [autonomous] 2026-12-25T05:45:51Z

**Decision**: Review cycle 2 findings R2, R3, R4 (all Blake only)

**Choice**: Discarded, recorded in the review ledger; R1 (2 voices) goes to the tail sweep

**Rationale**: Single-voice. R2 repeats the cycle 1 decision that only CURRENT_TIMESTAMP compares equal to an absent default; R3 needs a writer change the PRD forbids; R4 is already covered by the SQL-literal sentence

### [deferred] 2026-12-25T05:45:51Z

**Decision**: Unquoted YAML scalar defaults (`default_value: 7`, `default_value: TRUE`) are dropped to `None` when parsed, because only strings are read. Against live `7` and `true`, the dry-run reports two false `default_value change is unsupported` warnings; by the same code path, a type created from such YAML would get no default.

**Choice**: deferred

**Rationale**: deferred by review-close
