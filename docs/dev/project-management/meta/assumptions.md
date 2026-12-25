# Assumptions ledger

## Task 1 - Engine: SET TITLE TEMPLATE accepts a doubled quote

- Tess: unpaired-quote and empty-literal cases must error and leave the stored template unchanged (from the design doc, not the acceptance criteria).
- Tess: a literal made only of doubled quotes (`''''`) stores a single `'`.
