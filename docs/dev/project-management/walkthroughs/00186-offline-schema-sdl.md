# Offline schema export: ddb schema sdl

*2026-12-25T02:47:58Z by Showboat 0.6.1*
<!-- showboat-id: 7264b556-7797-45bc-bd20-54e1255b7c9d -->

ddb schema sdl prints the GraphQL SDL for a repo's installed typedefs without starting a server: no listener, no auth token, no network port. Use it to generate a typed GraphQL client offline. Every block below is self-contained: it makes its own scratch directory with mktemp, removes only that directory on exit, and calls the workspace build at target/debug/ddb.

Write a small desired-schema file with one type, task, and one integer column, then apply it.

```bash
set -e; d=$(mktemp -d); trap "rm -rf \"$d\"" EXIT; cd "$d"; ddb=/Users/bob/git/src/github.com/doogat/ddb/target/debug/ddb; $ddb --log-level error init; printf "types:\n  - name: task\n    columns:\n      - name: priority\n        data_type: integer\n" > schema.yaml; cat schema.yaml; $ddb --log-level error schema apply schema.yaml
```

```output
initialized ddb at .
types:
  - name: task
    columns:
      - name: priority
        data_type: integer
create_type task destructive=false -- create type task -- CREATE TABLE "task" ("priority" integer)
```

Print the SDL to stdout. No server runs. The full SDL is long, so this block keeps only the generated Task type, which carries the new priority column.

```bash
set -eo pipefail; d=$(mktemp -d); trap "rm -rf \"$d\"" EXIT; cd "$d"; ddb=/Users/bob/git/src/github.com/doogat/ddb/target/debug/ddb; $ddb --log-level error init >/dev/null; printf "types:\n  - name: task\n    columns:\n      - name: priority\n        data_type: integer\n" > schema.yaml; $ddb --log-level error schema apply schema.yaml >/dev/null; $ddb --log-level error schema sdl | sed -n "/^type Task {/,/^}/p"
```

```output
type Task {
	id: ID!
	title: String
	date: String
	type: String
	tags: [String!]!
	body: String!
	path: String!
	fields: [InlineField!]!
	links: [Link!]!
	attachments: [Attachment!]!
	updated_at: String
	created_at: String
	priority: Int
}
```

Write the SDL to a file with --out. Stdout stays empty. Then show the file's contents. This is the file a codegen tool reads.

```bash
set -e; d=$(mktemp -d); trap "rm -rf \"$d\"" EXIT; cd "$d"; ddb=/Users/bob/git/src/github.com/doogat/ddb/target/debug/ddb; $ddb --log-level error init >/dev/null; printf "types:\n  - name: task\n    columns:\n      - name: priority\n        data_type: integer\n" > schema.yaml; $ddb --log-level error schema apply schema.yaml >/dev/null; $ddb --log-level error schema sdl --out schema.graphql; cat schema.graphql
```

```output
"""
Input for attaching a file to a doogat.
"""
input AttachFileInput {
	doogatId: ID!
	filename: String!
	dataBase64: String!
	mime: String
}

"""
A file attached to a doogat.
"""
type Attachment {
	name: String!
	mime: String!
	size: Int!
	url: String!
}

input BoolFilter {
	eq: Boolean
	notIn: [Boolean]
	nin: [Boolean]
	isNull: Boolean
}

"""
A doogat whose sequence parent reference points to a non-existent doogat.
"""
type BrokenSequence {
	doogatId: ID!
	brokenParentId: ID!
}

"""
A checkbox or task item extracted from a doogat's body.
"""
type CheckboxItem {
	doogatId: ID!
	doogatTitle: String
	state: String!
	content: String!
	date: String
	dueDate: String
	lineNumber: Int
	indentLevel: Int
}

"""
A collision loser with no frontmatter block: its bytes landed unchanged at `newPath`; `oldPath` now holds the winner.
"""
type CollisionLoserKeptVerbatim {
	oldId: String!
	oldPath: String!
	newPath: String!
}

"""
Schema definition for a single column in a type definition.
"""
type ColumnInfo {
	name: String!
	dataType: String!
	zone: String
	required: Boolean!
	references: String
	allowedValues: [String]
	defaultValue: String
}

"""
Result of CRDT compaction and git garbage collection.
"""
type CompactResult {
	filesRemoved: Int!
	crdtDocsCompacted: Int!
	gcSuccess: Boolean!
	crdtTempBytesBefore: String!
	crdtTempBytesAfter: String!
	crdtTempFilesBefore: Int!
	crdtTempFilesAfter: Int!
	repoBytesBefore: String!
	repoBytesAfter: String!
	backupPath: String
}

"""
Action to take when a unique constraint violation occurs during creation.
"""
enum ConflictAction {
	"""
	Fail with an error (default).
	"""
	ERROR
	"""
	Skip creation and return the existing doogat.
	"""
	IGNORE
}

"""
Input for creating a new doogat.
"""
input CreateDoogatInput {
	"""
	Title for the new doogat. Omit (or pass null) to render server-side from the typedef's title_template; rejected with NOT_NULL_VIOLATION when no template is declared.
	"""
	title: String
	content: String
	tags: [String]
	type: String
	"""
	JSON object of frontmatter key-value pairs for typed columns.
	"""
	fields: JSON
}

"""
Input for a single item in a batch create operation.
"""
input CreateManyItemInput {
	"""
	Title for the new doogat. Omit (or pass null) to render server-side from the typedef's title_template; rejected with NOT_NULL_VIOLATION when no template is declared.
	"""
	title: String
	content: String
	tags: [String]
	type: String
	"""
	JSON object of frontmatter key-value pairs for typed columns.
	"""
	fields: JSON
}

"""
A doogat (document/note) with metadata, content, and relationships.
"""
type Doogat {
	id: ID!
	title: String
	date: String
	type: String
	tags: [String!]!
	body: String!
	path: String!
	fields: [InlineField!]!
	links: [Link!]!
	attachments: [Attachment!]!
	updated_at: String
	created_at: String
	task: Task
}

"""
Real-time event emitted when a doogat is created, updated, or deleted.
"""
type DoogatChangeEvent {
	action: String!
	doogat: Doogat
	doogatId: ID!
}

input FloatFilter {
	eq: Float
	neq: Float
	gt: Float
	gte: Float
	lt: Float
	lte: Float
	in: [Float]
	notIn: [Float]
	nin: [Float]
	isNull: Boolean
}

"""
Result of git maintenance tasks (gc, repack, commit-graph).
"""
type GitMaintenanceResult {
	success: Boolean!
	durationMs: Int!
	fallbackUsed: Boolean!
	tasksRun: [String!]!
}

input IDFilter {
	eq: ID
	in: [ID]
	notIn: [ID]
	nin: [ID]
	isNull: Boolean
}

"""
A key-value pair from a doogat's frontmatter, body, or reference zone.
"""
type InlineField {
	key: String!
	value: String!
	zone: String!
}

input IntFilter {
	eq: Int
	neq: Int
	gt: Int
	gte: Int
	lt: Int
	lte: Int
	in: [Int]
	notIn: [Int]
	nin: [Int]
	isNull: Boolean
}

scalar JSON

"""
A wikilink or reference from one doogat to another.
"""
type Link {
	target: String!
	display: String
	zone: String!
	kind: String!
	section: String
}

type Mutation {
	"""
	Create a new doogat with a title, optional content, tags, and type.
	"""
	createDoogat(
		"""
		The doogat to create.
		"""
		input: CreateDoogatInput!,
		"""
		Action on unique constraint conflict. Defaults to ERROR.
		"""
		onConflict: ConflictAction
	): Doogat!
	"""
	Update an existing doogat. Omitted fields are left unchanged.
	"""
	updateDoogat(
		"""
		Fields to update on the doogat.
		"""
		input: UpdateDoogatInput!
	): Doogat!
	"""
	Update multiple doogats atomically in a single git commit. All succeed or none.
	"""
	batchUpdate(
		"""
		List of doogats to update atomically.
		"""
		updates: [UpdateDoogatInput!]!
	): [Doogat!]!
	"""
	Create multiple doogats atomically in a single git commit. All succeed or none.
	"""
	createMany(
		"""
		List of doogats to create atomically.
		"""
		inputs: [CreateManyItemInput!]!,
		"""
		Action on unique constraint conflict. Defaults to ERROR.
		"""
		onConflict: ConflictAction
	): [Doogat!]!
	"""
	Delete a doogat by ID. Cascades: removes junction table rows referencing this ID and cleans dangling wikilinks. All changes in a single atomic commit.
	"""
	deleteDoogat(
		"""
		The ID of the doogat to delete.
		"""
		id: ID!
	): Boolean!
	"""
	Attach a file to a doogat. Provide base64-encoded data. MIME type is auto-detected from filename if omitted.
	"""
	attachFile(
		"""
		File attachment details.
		"""
		input: AttachFileInput!
	): Attachment!
	"""
	Remove an attached file from a doogat.
	"""
	detachFile(
		"""
		The doogat to remove the file from.
		"""
		doogatId: ID!,
		"""
		Name of the file to detach.
		"""
		filename: String!
	): Boolean!
	"""
	Execute a single SQL statement (DDL or DML). DDL triggers schema reload. BEGIN/COMMIT/ROLLBACK are rejected with TRANSACTION_NOT_SUPPORTED because every client shares this surface; use executeBatch for atomic DML within one request.
	"""
	executeSql(
		"""
		SQL statement to execute.
		"""
		sql: String!,
		"""
		Response format: 'array' (default) or 'objects'.
		"""
		format: String
	): SqlResult!
	"""
	Execute SQL statements in one request. Without explicit transaction control, multiple statements use an implicit transaction and buffered writes roll back together on failure. CREATE TABLE and column/typedef alterations join the transaction; DROP TABLE and table renames commit immediately and cannot be rolled back. DDL triggers schema reload. A batch that opens its own BEGIN must close it with COMMIT or ROLLBACK in the same call; one left open has its buffered writes rolled back and is rejected with TRANSACTION_NOT_SUPPORTED.
	"""
	executeBatch(
		"""
		SQL statements to execute in one request.
		"""
		statements: [String!]!,
		"""
		Response format: 'array' (default) or 'objects'.
		"""
		format: String
	): [SqlResult!]!
	"""
	Sync with a remote git repository. Pushes local commits, pulls remote changes, and resolves conflicts via CRDT.
	"""
	sync(
		"""
		Git remote name. Default 'origin'.
		"""
		remote: String,
		"""
		Branch name. Default 'master'.
		"""
		branch: String
	): SyncResult!
	"""
	Run CRDT compaction and git garbage collection. Reduces repository size by merging CRDT temp files and pruning unreachable objects.
	"""
	compact(
		"""
		Force compaction even if below thresholds.
		"""
		force: Boolean,
		"""
		Skip creating a backup before compaction.
		"""
		noBackup: Boolean,
		"""
		Custom backup directory path.
		"""
		backupPath: String
	): CompactResult!
	"""
	Run git maintenance tasks (gc, repack, commit-graph). Optionally specify a single task to run.
	"""
	maintenance(
		"""
		Specific maintenance task to run. Omit to run all.
		"""
		task: String
	): GitMaintenanceResult!
	"""
	Apply a declarative desired-schema document, diffing it against the live typedefs and applying the resulting plan.
	"""
	applySchema(
		"""
		Declarative desired-schema document (YAML).
		"""
		schema: String!,
		"""
		Plan only without mutating. Defaults to false.
		"""
		dryRun: Boolean,
		"""
		Permit destructive ops (drop/rename column). Defaults to false.
		"""
		allowDestructive: Boolean
	): SchemaApplyReport!
}

"""
A typed doogat with no inbound links from other doogats.
"""
type OrphanDoogat {
	id: ID!
	title: String!
	doogatType: String!
	outgoingLinks: Int!
}

"""
A single planned schema-diff operation with its rendered DDL.
"""
type PlanOpReport {
	kind: String!
	table: String!
	detail: String!
	destructive: Boolean!
	sql: String!
}

type Query {
	"""
	Fetch a single doogat by its 14-digit timestamp ID.
	"""
	doogat(
		"""
		The 14-digit timestamp ID of the doogat to fetch.
		"""
		id: ID!
	): Doogat
	"""
	List doogats with optional type, tag, and backlink filters.
	"""
	doogats(
		"""
		Filter by doogat type name.
		"""
		type: String,
		"""
		Filter by tag name.
		"""
		tag: String,
		"""
		Return doogats that link to this ID.
		"""
		backlinksOf: ID,
		"""
		Maximum results to return. 1-10000. Default 50.
		"""
		limit: Int,
		"""
		Number of results to skip for pagination. Default 0.
		"""
		offset: Int
	): [Doogat!]!
	"""
	Full-text search with optional structured where filters. Returns paginated hits with BM25 ranking.
	"""
	search(
		"""
		FTS5 query string. Supports AND, OR, NOT, quoted phrases, and field:value syntax.
		"""
		query: String!,
		"""
		Restrict results to these doogat types. Also limits where filter column resolution to matching type schemas.
		"""
		types: [String],
		"""
		Shorthand for where: [{field: "tag", eq: value}].
		"""
		tag: String,
		"""
		Structured field filters. Each entry specifies a field name and an eq, contains, or in operator.
		"""
		where: [SearchFieldFilter],
		"""
		Maximum results to return (1-10000). Default 50.
		"""
		limit: Int,
		"""
		Number of results to skip for pagination. Default 0.
		"""
		offset: Int
	): SearchConnection!
	"""
	Return the canonical form of a search query without executing it. Useful for deduplication and saved searches. Rejects the same malformed inputs as search() so the two endpoints agree on validity.
	"""
	normalizeSearchQuery(
		"""
		The search query string to normalize.
		"""
		query: String!
	): String!
	"""
	List all registered type definitions with their column schemas.
	"""
	typeDefs: [TypeDef!]!
	"""
	Execute a read-only SQL SELECT query. Non-SELECT statements route through the mutation actor.
	"""
	sql(
		"""
		SQL SELECT query to execute.
		"""
		query: String!,
		"""
		Response format: 'array' (default) or 'objects'.
		"""
		format: String
	): SqlResult!
	"""
	Current schema version counter. Increments on typedef creation, modification, or deletion.
	"""
	schemaVersion: Int!
	"""
	Query checkbox/task items across doogats. Filter by state (open/done/cancelled) or doogat ID.
	"""
	checkboxItems(
		"""
		Filter by checkbox state (open, done, cancelled).
		"""
		state: String,
		"""
		Filter to a specific doogat's checkboxes.
		"""
		doogatId: ID,
		"""
		Maximum results to return.
		"""
		limit: Int,
		"""
		Number of results to skip.
		"""
		offset: Int
	): [CheckboxItem!]!
	"""
	Shorthand for checkboxItems(state: "open"). Returns uncompleted action items.
	"""
	openActions(
		"""
		Maximum results to return.
		"""
		limit: Int
	): [CheckboxItem!]!
	"""
	Server version and capability flags for client handshake.
	"""
	capabilities: ServerCapabilities!
	"""
	Find doogats that mention this doogat's title as plain text without a wikilink.
	"""
	unlinkedMentions(
		"""
		The doogat ID to find unlinked mentions for.
		"""
		id: ID!
	): [UnlinkedMention!]!
	"""
	Suggest doogats to link based on shared tags and content similarity.
	"""
	suggestions(
		"""
		The doogat ID to get link suggestions for.
		"""
		id: ID!,
		"""
		Maximum suggestions to return. Default 10.
		"""
		limit: Int
	): [Suggestion!]!
	"""
	Find typed doogats not updated within their type's staleness threshold.
	"""
	staleDoogats(
		"""
		Filter to a specific doogat type.
		"""
		type: String
	): [StaleDoogat!]!
	"""
	Find typed doogats with no inbound links from other doogats.
	"""
	orphanDoogats(
		"""
		Filter to a specific doogat type.
		"""
		type: String
	): [OrphanDoogat!]!
	"""
	Get parent, children, and breadcrumb for a doogat in a sequence hierarchy.
	"""
	sequenceInfo(
		"""
		The doogat ID to get sequence info for.
		"""
		id: ID!
	): SequenceInfo!
	"""
	List direct children of a doogat in a sequence hierarchy.
	"""
	sequenceChildren(
		"""
		The doogat ID to list children of.
		"""
		id: ID!
	): [SequenceNode!]!
	"""
	Get ancestor chain from root to the given doogat in a sequence hierarchy.
	"""
	sequenceBreadcrumb(
		"""
		The doogat ID to get breadcrumb for.
		"""
		id: ID!
	): [SequenceNode!]!
	"""
	Find doogats whose sequence parent reference points to a non-existent doogat.
	"""
	brokenSequences: [BrokenSequence!]!
	"""
	List all Task doogats with optional where, orderBy, tag, and pagination filters.
	"""
	tasks(
		"""
		Filter conditions.
		"""
		where: TaskWhere,
		"""
		Sort order specification.
		"""
		orderBy: TaskOrderBy,
		"""
		Filter by tag name.
		"""
		tag: String,
		"""
		Maximum results to return.
		"""
		limit: Int,
		"""
		Number of results to skip.
		"""
		offset: Int,
		"""
		Column to deduplicate results by.
		"""
		distinct: String
	): TaskConnection!
	"""
	Aggregate Task doogats. Returns count with optional groupBy breakdown.
	"""
	tasksAggregate(
		"""
		Filter conditions for aggregation.
		"""
		where: TaskWhere,
		"""
		Column to group results by.
		"""
		groupBy: String
	): TaskAggregate!
	"""
	List all tags with their usage counts.
	"""
	tags: [TagInfo!]!
	"""
	Query individual tag assignments with where filters on doogatId and tag name.
	"""
	tagEntries(
		"""
		Filter conditions for tag entries.
		"""
		where: TagEntriesWhere
	): TagEntryConnection!
}

"""
Result of applying a declarative desired-schema document.
"""
type SchemaApplyReport {
	dryRun: Boolean!
	applied: Boolean!
	ops: [PlanOpReport!]!
	unsupported: [String!]!
}

"""
Paginated search results with total count and normalized query.
"""
type SearchConnection {
	hits: [SearchHit!]!
	totalCount: Int!
	"""
	Canonical form of the search query. Use for deduplication and saved search comparison.
	"""
	queryNormalized: String!
}

"""
Filter condition for structured field-based search filtering.
"""
input SearchFieldFilter {
	"""
	Field name to filter on. Resolution order: 'tag' routes to tag index, then materialized type columns, then frontmatter key-value store fallback.
	"""
	field: String!
	"""
	Exact match. For tags, matches the tag name exactly.
	"""
	eq: String
	"""
	Case-insensitive substring match (SQL LIKE %value%).
	"""
	contains: String
	"""
	Set membership filter. Matches if field value equals any of the provided strings.
	"""
	in: [String]
}

"""
A single search result with metadata and relevance score.
"""
type SearchHit {
	id: ID!
	title: String!
	path: String!
	"""
	FTS5-generated snippet with <b> highlight tags. Empty string for all-negative queries.
	"""
	snippet: String!
	"""
	BM25 relevance score. Lower values indicate better matches. 0.0 for non-FTS queries.
	"""
	rank: Float!
	updated_at: String
	tags: [String!]!
	type: String
	"""
	Type-specific frontmatter fields as a JSON object (key-value pairs). Null for untyped doogats.
	"""
	fields: JSON
	created_at: String
}

"""
Full sequence context for a doogat: parent, children, and breadcrumb.
"""
type SequenceInfo {
	parent: SequenceNode
	children: [SequenceNode!]!
	breadcrumb: [SequenceNode!]!
}

"""
A node in a sequence hierarchy (parent-child relationship).
"""
type SequenceNode {
	id: ID!
	title: String!
}

"""
Server version and supported capability flags.
"""
type ServerCapabilities {
	"""
	Server version.
	"""
	version: String!
	"""
	Supported capability flag names, in stable order.
	"""
	flags: [String!]!
}

"""
One SINGLETON conflict resolved by the post-merge sweep. `winner` materializes in the typed table; each `losers` id is moved to ddb/_conflicts/<id>.md.
"""
type SingletonConflictResolution {
	table: String!
	winner: String!
	losers: [String!]
}

enum SortOrder {
	ASC
	DESC
}

"""
Result of a SQL query or statement execution.
"""
type SqlResult {
	columns: [String!]
	rows: [String!]
	affected: Int
	message: String
}

"""
A typed doogat that hasn't been updated within its staleness threshold.
"""
type StaleDoogat {
	id: ID!
	title: String!
	doogatType: String!
	lastUpdated: String!
	dateSource: String!
	daysStale: Int!
	thresholdDays: Int!
}

input StringFilter {
	eq: String
	neq: String
	contains: String
	startsWith: String
	in: [String]
	notIn: [String]
	nin: [String]
	isNull: Boolean
}

type Subscription {
	doogatChanged: DoogatChangeEvent!
	doogatCreated: Doogat!
	doogatUpdated: Doogat!
	doogatDeleted: ID!
	taskChanged: DoogatChangeEvent!
}

"""
A suggested doogat to link based on shared tags and content similarity.
"""
type Suggestion {
	id: ID!
	title: String!
	score: Float!
	sharedTags: [String!]!
}

"""
Result of a sync operation with a remote repository.
"""
type SyncResult {
	direction: String!
	commitsTransferred: Int!
	conflictsResolved: Int!
	resurrected: Int!
	collisionsReassigned: Int!
	singletonConflictsResolved: Int!
	singletonConflicts: [SingletonConflictResolution!]
	collisionLosersKeptVerbatim: [CollisionLoserKeptVerbatim!]!
}

"""
Filter conditions for querying tag entries.
"""
input TagEntriesWhere {
	doogatId: StringFilter
	tag: StringFilter
}

"""
A single tag-to-doogat assignment with its source (frontmatter or body).
"""
type TagEntry {
	doogatId: ID!
	tag: String!
	source: String!
}

type TagEntryConnection {
	items: [TagEntry!]!
	totalCount: Int!
}

"""
A tag with its usage count across all doogats.
"""
type TagInfo {
	name: String!
	count: Int!
}

"""
Filter doogats by tag set. Supply at least one of: `contains` (single tag), `containsAll` (every listed tag), `containsAny` (any one of the listed tags). Empty filter or empty `containsAll` / `containsAny` arrays are rejected.
"""
input TagsFilter {
	contains: String
	containsAll: [String!]
	containsAny: [String!]
}

type Task {
	id: ID!
	title: String
	date: String
	type: String
	tags: [String!]!
	body: String!
	path: String!
	fields: [InlineField!]!
	links: [Link!]!
	attachments: [Attachment!]!
	updated_at: String
	created_at: String
	priority: Int
}

type TaskAggregate {
	count: Int!
	minPriority: Float
	maxPriority: Float
	sumPriority: Float
	avgPriority: Float
	groups: [TaskAggregateGroup]!
}

type TaskAggregateGroup {
	key: String!
	count: Int!
	minPriority: Float
	maxPriority: Float
	sumPriority: Float
	avgPriority: Float
}

type TaskConnection {
	items: [Task!]!
	totalCount: Int!
}

input TaskOrderBy {
	priority: SortOrder
	id: SortOrder
	created_at: SortOrder
	updated_at: SortOrder
}

input TaskWhere {
	priority: IntFilter
	id: IDFilter
	title: StringFilter
	tags: TagsFilter
	_and: [TaskWhere]
	_or: [TaskWhere]
}

"""
A registered type definition with its column schema and CRDT strategy.
"""
type TypeDef {
	name: String!
	columns: [ColumnInfo!]!
	crdtStrategy: String
	templateSections: [String!]!
}

"""
A doogat that mentions another doogat's title as plain text without a wikilink.
"""
type UnlinkedMention {
	sourceId: ID!
	sourceTitle: String!
	snippet: String!
}

"""
Input for updating an existing doogat. Omitted fields are left unchanged.
"""
input UpdateDoogatInput {
	id: ID!
	title: String
	content: String
	tags: [String]
	type: String
	"""
	JSON object of type-specific field key-value pairs to set.
	"""
	fields: JSON
	"""
	Type-specific field names to remove.
	"""
	unsetFields: [String]
}

"""
Result of a singleton upsert operation.
"""
type UpsertResult {
	id: ID!
	created: Boolean!
}

"""
Directs the executor to include this field or fragment only when the `if` argument is true.
"""
directive @include(if: Boolean!) on FIELD | FRAGMENT_SPREAD | INLINE_FRAGMENT
"""
Directs the executor to skip this field or fragment when the `if` argument is true.
"""
directive @skip(if: Boolean!) on FIELD | FRAGMENT_SPREAD | INLINE_FRAGMENT
schema {
	query: Query
	mutation: Mutation
	subscription: Subscription
}
```
