# Read and delete through the contract (PRD 00175)

*2026-12-26T11:05:44Z by Showboat 0.6.1*
<!-- showboat-id: 2b7294ec-f838-4178-93c2-cab9851c5431 -->

Read and delete give the same result on each interface. A delete that leaves a broken link succeeds and reports the link as a warning. Set up three targets, one linker for each target, and one doogat without links. The ids go to files, since each block runs in its own shell.

```bash
WD=/tmp/ddb-wt-00175; DDB="/Users/bob/git/src/github.com/doogat/ddb/target/debug/ddb --repo $WD"
mkdir $WD && $DDB init > /dev/null 2>&1 && mkdir $WD/ids
for N in cli rest graphql; do
  $DDB create --title "Target $N" --body "Target for $N." 2>/dev/null > $WD/ids/target-$N
  $DDB create --title "Linker $N" --body "See [[$(cat $WD/ids/target-$N)]]." 2>/dev/null > $WD/ids/linker-$N
done
$DDB create --title "No links" --body "Nothing links here." 2>/dev/null > $WD/ids/clean
$DDB reindex 2>/dev/null
ls $WD/ids; ls $WD/ddb/*.md | wc -l | tr -d " "
```

```output
indexed 7 doogats
clean
linker-cli
linker-graphql
linker-rest
target-cli
target-graphql
target-rest
7
```

Read the first target on the CLI. Stdout is the exact stored file, and stderr has no warning. The sed command replaces the id and the date, which change between runs.

```bash
WD=/tmp/ddb-wt-00175; DDB="/Users/bob/git/src/github.com/doogat/ddb/target/debug/ddb --repo $WD"; ID=$(cat $WD/ids/target-cli)
$DDB read $ID > $WD/read.out 2> $WD/read.err; echo "exit $?"
sed -e "s/$ID/<target>/g" -e "s/^date: .*/date: <date>/" $WD/read.out; echo
cmp $WD/read.out $WD/ddb/$ID.md && echo "same bytes as the stored file"
echo "warnings on stderr: $(grep -c "^warning:" $WD/read.err)"
```

```output
exit 0
---
id: <target>
title: Target cli
date: <date>
---
Target for cli.
same bytes as the stored file
warnings on stderr: 0
```

Delete the same target on the CLI. The delete succeeds and stdout is empty. Stderr has one warning that names the linker.

```bash
WD=/tmp/ddb-wt-00175; DDB="/Users/bob/git/src/github.com/doogat/ddb/target/debug/ddb --repo $WD"; ID=$(cat $WD/ids/target-cli); LINKER=$(cat $WD/ids/linker-cli)
$DDB delete $ID > $WD/delete.out 2> $WD/delete.err; echo "exit $?"
echo "bytes on stdout: $(wc -c < $WD/delete.out | tr -d " ")"
grep "^warning:" $WD/delete.err | sed "s/$LINKER/<linker>/g"
test -e $WD/ddb/$ID.md || echo "target file is gone"
```

```output
exit 0
bytes on stdout: 0
warning: BROKEN_BACKLINK: <linker> (ddb/<linker>.md) still references the deleted doogat
target file is gone
```

Start the server in the background for the REST and GraphQL blocks. The PID and the log go to fixed paths. The loop waits until the server listens.

```bash
WD=/tmp/ddb-wt-00175
/Users/bob/git/src/github.com/doogat/ddb/target/debug/ddb --repo $WD serve --port 19751 --pg-port 19752 > /dev/null 2> $WD/server.log & echo $! > /tmp/ddb-wt-00175/server.pid
for i in $(seq 1 50); do grep -q "pgwire listening on" /tmp/ddb-wt-00175/server.log && break; sleep 0.2; done
grep -q "auth token:" /tmp/ddb-wt-00175/server.log && echo server ready
```

```output
server ready
```

Delete the second target on REST. The status is 200. The body has the broken link in data.broken_backlinks and the same warning in warnings.

```bash
WD=/tmp/ddb-wt-00175; ID=$(cat $WD/ids/target-rest); LINKER=$(cat $WD/ids/linker-rest)
TOKEN=$(cat "$(sed -n "/auth token: /{s/.*auth token: //p;q;}" $WD/server.log)")
curl -s -o $WD/rest.json -w "status %{http_code}\n" -X DELETE -H "Authorization: Bearer $TOKEN" http://127.0.0.1:19751/rest/doogats/$ID
jq -c . $WD/rest.json | sed "s/$LINKER/<linker>/g"
```

```output
status 200
{"data":{"broken_backlinks":[{"source_id":"<linker>","source_path":"ddb/<linker>.md"}]},"warnings":[{"code":"BROKEN_BACKLINK","message":"<linker> (ddb/<linker>.md) still references the deleted doogat"}]}
```

Delete the third target on GraphQL. The mutation returns the broken link in brokenBacklinks. The warning is in extensions.warnings.

```bash
WD=/tmp/ddb-wt-00175; ID=$(cat $WD/ids/target-graphql); LINKER=$(cat $WD/ids/linker-graphql)
TOKEN=$(cat "$(sed -n "/auth token: /{s/.*auth token: //p;q;}" $WD/server.log)")
QUERY="mutation(\$id: ID!) { deleteDoogat(id: \$id) { brokenBacklinks { sourceId sourcePath } } }"
jq -n --arg q "$QUERY" --arg id "$ID" "{query: \$q, variables: {id: \$id}}" | curl -s http://127.0.0.1:19751/graphql -H "Content-Type: application/json" -H "Authorization: Bearer $TOKEN" -d @- | jq -c "{data, warnings: .extensions.warnings, errors}" | sed "s/$LINKER/<linker>/g"
```

```output
{"data":{"deleteDoogat":{"brokenBacklinks":[{"sourceId":"<linker>","sourcePath":"ddb/<linker>.md"}]}},"warnings":[{"code":"BROKEN_BACKLINK","message":"<linker> (ddb/<linker>.md) still references the deleted doogat"}],"errors":null}
```

Delete the doogat without links on REST. The status is also 200. Both lists are present and empty.

```bash
WD=/tmp/ddb-wt-00175; ID=$(cat $WD/ids/clean)
TOKEN=$(cat "$(sed -n "/auth token: /{s/.*auth token: //p;q;}" $WD/server.log)")
curl -s -o $WD/clean.json -w "status %{http_code}\n" -X DELETE -H "Authorization: Bearer $TOKEN" http://127.0.0.1:19751/rest/doogats/$ID
jq -c . $WD/clean.json
```

```output
status 200
{"data":{"broken_backlinks":[]},"warnings":[]}
```

Stop the server and move the demo directory aside. This frees the fixed path for the next run. The moved directory stays in /tmp and is safe to delete.

```bash
WD=/tmp/ddb-wt-00175; PID=$(cat $WD/server.pid)
kill $PID && for i in $(seq 1 50); do kill -0 $PID 2>/dev/null || break; sleep 0.2; done
kill -0 $PID 2>/dev/null || echo server stopped
mv $WD $WD.done-$(date +%s) && echo demo directory moved
```

```output
server stopped
demo directory moved
```
