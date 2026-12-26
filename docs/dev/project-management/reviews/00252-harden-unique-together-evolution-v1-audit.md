# Decision Audit Log: 00252-harden-unique-together-evolution-v1

PRD: `00252-harden-unique-together-evolution-v1.md`
Started: 2026-12-26T15:31:16Z
Completed: 2026-12-26T15:31:16Z
Autonomous: 2  |  Deferred: 1  |  Doubts: 0

### [autonomous] 2026-12-26T15:31:16Z

**Decision**: The new failure atomicity in `update_typedef` (index before buffering) has no test, although the design asks for one if the failure can be provoked. It can: create a TEMP TRIGGER on `doogats` through `svc.index.sql_conn()` that raises on the typedef write, run `ADD UNIQUE` in a transaction, drop the trigger, COMMIT, and assert the typedef is unchanged

**Choice**: auto-fixed

**Rationale**: fixed by review-close

### [autonomous] 2026-12-26T15:31:16Z

**Decision**: Review cycle 1: 17 single-voice medium/low findings (R2-R5, R7-R19) discarded; each is in the PRD 00252 ledger with its reason

**Choice**: discarded

**Rationale**: single-voice rule; R7 and R14 are also refuted by existing tests and by the recorded timings

### [deferred] 2026-12-26T15:31:16Z

**Decision**: A transaction can still publish a violated constraint through a reused column name when the constraint predates the transaction. With a committed `UNIQUE (a)`, run `BEGIN; RENAME COLUMN a TO z; RENAME COLUMN b TO a; COMMIT`. The column guard and the commit check look only at `unique_adds`, and the rename does not rewrite `unique_together`, so the rebuild indexes the old `b` data and `INSERT OR REPLACE` silently drops rows with duplicate values from the index. Found by reading the code, not run. The design calls the missing rewrite pre-existing and out of scope, but it is not among the three deferred records that the PRD exit criteria list.

**Choice**: deferred

**Rationale**: deferred by review-close
