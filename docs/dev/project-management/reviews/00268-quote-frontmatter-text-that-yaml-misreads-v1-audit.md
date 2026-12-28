# Decision Audit Log: 00268-quote-frontmatter-text-that-yaml-misreads-v1

PRD: `00268-quote-frontmatter-text-that-yaml-misreads-v1.md`
Started: 2026-12-28T14:54:22Z
Completed: 2026-12-28T14:54:22Z
Autonomous: 7  |  Deferred: 2  |  Doubts: 0

### [autonomous] 2026-12-28T14:54:22Z

**Decision**: Stricter quoting alone would let a merge turn nested YAML into strings and lose types

**Choice**: Merge marks non-text and ambiguous values with a private marker; text fields ignore quoting; U+FFFE/U+FFFF escaped; empty title/type keep their bytes

**Rationale**: Keeps value types across merges; the last review fix is pinned by a test but was not re-reviewed

### [autonomous] 2026-12-28T14:54:22Z

**Decision**: A conflicted sync rewrites number-like or bool-like titles, types and tags that no side edited: `1.10` to `1.1`, `1e3` (in the PRD read-back list) to `1000.0`, `True` to `true`, `+5` to `5`, `0x1F` to `31`. `serialize` writes these unquoted, so `value_to_text` sees a Number or Bool and re-formats it, and `"1.10"` against `1.10` still counts as an edit. Reproduced; the pre-change code does the same, but the new docs and CHANGELOG say it is fixed. Fix: take the text fields (`id`, `title`, `date`, `type`, items of `tags`) from a typed String parse, which keeps the source text, and add `1.10`, `1e3` and `True` merge cases for unrelated edits and for quoting-only changes

**Choice**: auto-fixed

**Rationale**: fixed by review-close

### [autonomous] 2026-12-28T14:54:22Z

**Decision**: A marked tag makes the writer reinterpret every other tag as typed YAML. `tags: ["null", "TRUE", "true"]` becomes a list containing two identical booleans, and a quoted tag `"1.10"` becomes 1.1. Construct unmarked tag items as `Value::String` and test that all three original strings survive

**Choice**: auto-fixed

**Rationale**: fixed by review-close

### [autonomous] 2026-12-28T14:54:22Z

**Decision**: An empty list loses its type in a merge: `aliases: []` comes out of `merge_frontmatter` as `aliases:` (null) and out of `resolve_conflicts` as `aliases: ''`. This breaks the PRD must-have "A merge keeps the type of a value" (reproduced, also on the pre-change code). Fix: write `key: []` for an empty list, and test an unchanged empty list and removal of the final item

**Choice**: auto-fixed

**Rationale**: fixed by review-close

### [autonomous] 2026-12-28T14:54:22Z

**Decision**: The sync entry says a merge keeps null and number types and "a sync no longer changes it", but the sync path (`resolve_conflicts`, then `parse_frontmatter` and `serialize`) still writes `due: null` as `due: ''` and `count: 43` as `count: 43.0` (reproduced; the conversion at ddb-core/src/parser/yaml_bridge.rs:73 predates this diff). The new merge tests stop at `merge_frontmatter`, so they miss it. Narrow the CHANGELOG claim or fix the conversion and test through `resolve_conflicts` DECIDED: narrow the claim. Scope the CHANGELOG sync entry, and the 'Values keep their type' line in docs/src/technical/crdt-resolver.md, to what the merge step does; say that the write after the merge still stores null as empty text and a number as a float, as every ddb write does. Do not change `from_serde_yaml` or the public `Value` type.

**Choice**: auto-fixed

**Rationale**: fixed by review-close

### [autonomous] 2026-12-28T14:54:22Z

**Decision**: The test file is 1420 lines, over the 800-line limit, and grew by 107; move the quoting tests to a submodule, as was done with `crdt_resolver/tests/value_types.rs`

**Choice**: auto-fixed

**Rationale**: fixed by review-close

### [autonomous] 2026-12-28T14:54:22Z

**Decision**: The changelog says a conflict no longer falls back to the last writer for the whole file, but it still does for two reproduced inputs. (a) An empty `tags:` key, which the parser reads as no tags: the merge writes `tags: null` and `parse_frontmatter` rejects that ("expected a sequence"). (b) A title, tag or type that is an integer beyond 64 bits, for example 18446744073709551616: `merge_frontmatter` fails with "invalid type: integer as u128". Fix: read a null `tags` as an empty list in `yaml_to_map`, test an unchanged empty `tags:` and one side that removes every tag and leaves `tags:`, both through `resolve_conflicts`, and limit the changelog statement to fallback caused by the values it lists

**Choice**: auto-fixed

**Rationale**: fixed by review-close

### [deferred] 2026-12-28T14:54:22Z

**Decision**: Outside the PRD's title/tag/type scope, same failure: frontmatter keys are written raw. `ddb update <id> --set '@x=1'` commits `@x: '1'`, returns a YAML error, and the document is then "not found". The merge writer also writes keys raw (frontmatter.rs:444 and :463), so a key such as "a: b" makes the merge fail.

**Choice**: deferred

**Rationale**: deferred by review-close

### [deferred] 2026-12-28T14:54:22Z

**Decision**: Outside the PRD's title/tag/type scope: `date` is still written unquoted. With a user column named `date`, SQL INSERT of '@x' fails with a YAML error and '# x' is silently stored as empty. A merged quoted date such as "- x" yields unreadable output, so the sync falls back to the last writer.

**Choice**: deferred

**Rationale**: deferred by review-close
