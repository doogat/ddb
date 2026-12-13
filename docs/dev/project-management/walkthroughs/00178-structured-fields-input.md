# Structured fields input (PRD 00178)

*2026-10-18T21:08:06Z by Showboat 0.6.1*
<!-- showboat-id: 5b724842-1c3f-4d01-8a48-51d15fa3d7df -->

GraphQL fields is now a native JSON object. A boolean stays a boolean. The old JSON-encoded string, sent through a String-typed variable, is rejected and writes nothing. This is a direct beta migration with no deprecation window. Set up a repo with a typed table.

```bash
rm -rf /tmp/ddb-wt-00178 && mkdir -p /tmp/ddb-wt-00178 && /Users/bob/git/src/github.com/doogat/ddb/target/debug/ddb --repo /tmp/ddb-wt-00178 init > /dev/null 2>&1 && /Users/bob/git/src/github.com/doogat/ddb/target/debug/ddb --repo /tmp/ddb-wt-00178 query 'CREATE TABLE task (done BOOLEAN, priority INTEGER)' 2>/dev/null
```

```output
table task created
```

Start the server in the background. The PID and log go to fixed paths, since each block runs in its own shell.

```bash
/Users/bob/git/src/github.com/doogat/ddb/target/debug/ddb --repo /tmp/ddb-wt-00178 serve --port 19781 --pg-port 19782 > /dev/null 2> /tmp/ddb-wt-00178.log & echo $! > /tmp/ddb-wt-00178.pid; for i in $(seq 1 50); do grep -q 'pgwire listening on' /tmp/ddb-wt-00178.log && break; sleep 0.2; done; grep -q 'auth token:' /tmp/ddb-wt-00178.log && echo server ready
```

```output
server ready
```

Create a task with fields: { done: true, priority: 3 } passed as a JSON variable. Then read the stored frontmatter: done is an unquoted YAML boolean, priority an unquoted number (core numbers are f64, so 3 prints as 3.0).

```bash
TOKEN=$(cat "$(sed -n '/auth token: /{s/.*auth token: //p;q;}' /tmp/ddb-wt-00178.log)"); ID=$(curl -s http://127.0.0.1:19781/graphql -H 'Content-Type: application/json' -H "Authorization: Bearer $TOKEN" -d '{"query":"mutation($input: CreateDoogatInput!) { createDoogat(input: $input) { id } }","variables":{"input":{"title":"Ship it","type":"task","fields":{"done":true,"priority":3}}}}' | jq -r '.data.createDoogat.id'); sed -n -E '/^(done|priority):/p' /tmp/ddb-wt-00178/ddb/$ID.md
```

```output
done: true
priority: 3.0
```

A legacy client keeps $fields: String and sends the encoded string. The server rejects it with a migration hint, data is null, and no task is written (the count stays 1).

```bash
TOKEN=$(cat "$(sed -n '/auth token: /{s/.*auth token: //p;q;}' /tmp/ddb-wt-00178.log)"); curl -s http://127.0.0.1:19781/graphql -H 'Content-Type: application/json' -H "Authorization: Bearer $TOKEN" -d '{"query":"mutation($fields: String) { createDoogat(input: { title: \"Legacy\", type: \"task\", fields: $fields }) { id } }","variables":{"fields":"{\"done\":true}"}}' | jq -c '{data: .data, error: .errors[0].message}'; /Users/bob/git/src/github.com/doogat/ddb/target/debug/ddb --repo /tmp/ddb-wt-00178 query 'SELECT COUNT(*) FROM task' 2>/dev/null
```

```output
{"data":null,"error":"fields must be a JSON object, not a JSON-encoded string (migrate the GraphQL variable type to JSON)"}
1
```

Stop the server and remove the demo repo.

```bash
kill $(cat /tmp/ddb-wt-00178.pid) && rm -rf /tmp/ddb-wt-00178 /tmp/ddb-wt-00178.pid /tmp/ddb-wt-00178.log && echo stopped
```

```output
stopped
```
