# Anchor the frontmatter opening delimiter to the first non-blank line

Status: processed, specced as PRD 00254. Recorded 2026-12-23.

## Idea (from the follow-up pass)

Source: done PRD `docs/dev/project-management/prds/done/00204-sync-collision-loser-without-frontmatter-v1.md`, section "Deferred work", hold stub `docs/dev/project-management/prds/hold/00207-triage-malformed-loser-wedges-sync-v1.md`, and the maintainer decision of 2026-12-13 (plan `docs/dev/project-management/plans/next-master.md`: a PRD for the horizontal-rule case only).

Anchor the opening `---` of the frontmatter to the first non-blank line, in the parser (`find_frontmatter`) and in the predicate (`has_frontmatter`) together. A body with two horizontal rules is then no longer read as a frontmatter block. The pinned test `has_frontmatter_counts_paired_horizontal_rules_as_a_block` changes. A collision loser whose frontmatter block holds invalid YAML stays a loud stop.
