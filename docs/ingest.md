# JSONL Ingest Format

`gale ingest <file.jsonl>` loads nodes, directed trait edges, and scalar node attributes into the SQLite knowledge graph (`$GALE_HOME/gale.db`). Pass `-` as the filename to read from standard input.

## Overview

- Input is **JSON Lines (UTF-8)**: one JSON object per line, separated by `\n` (or `\r\n`).
- Blank or whitespace-only lines are ignored.
- Each line is tagged with `"type"`: `"node"`, `"edge"`, or `"attr"`.
- **Single revision, atomic batch:** all lines in a file apply inside one SQLite transaction under one monotonically increasing `revision` and one batch timestamp (`--at`, defaulting to current UTC time). If any line fails validation or references an unknown node, the entire batch is rolled back and the error reports the 1-based line number.
- **Idempotent:** re-ingesting the same file is a no-op — nodes are keyed by `external_id`, and open edges/attributes with identical fields are not closed or reopened. When nothing changes, no new revision is allocated.
- **Append-only:** updating an edge or attribute closes the open row (`valid_to` set to the batch timestamp) and inserts a new open row (`valid_from` set to the batch timestamp, `valid_to = null`). Setting `"unset": true` closes the open row without deleting it.
- **Valid time vs. revision:** `--at` is valid time, so a batch can be back-dated: a late correction ingested today with `--at` last week gets a new (higher) revision but an earlier `valid_from`. Reads come in two forms:
  - *As of* a timestamp (`GraphSnapshot::at`, `gale graph show --as-of`) filters on valid time only, so it sees back-dated rows whenever they were ingested.
  - *Known at* a timestamp and revision (`GraphSnapshot::known_at(valid_ts, revision)`, and `list_known_at` on `Edge`, `Attr` and `Node`) answers "what did the store believe at revision `R` about `valid_ts`": rows created after `R` are hidden, and closes recorded after `R` are ignored, so the row still counts as open. Back-tests use this so a fit made as of `R` cannot see the future. At the latest revision it returns the same rows as the as-of read. Nodes are never closed and their labels are updated in place without a revision trail, so a node read this way carries its current label.

## Record Types

### 1. `node`

Creates a node, or verifies/updates an existing node keyed by `external_id`.

```json
{"type": "node", "kind": "applicant", "external_id": "alice", "label": "Alice Rivera"}
```

| Field | Type | Required | Description |
|-------|------|----------|-------------|
| `type` | `"node"` | yes | Record discriminator |
| `kind` | string (non-empty) | yes | Free-text kind (e.g. `applicant`, `employer`, `vacancy`, `credential`, `subject`, `district`) |
| `external_id` | string (non-empty) | yes | Unique external identifier across the graph; idempotency key |
| `label` | string | no | Human-readable display label (defaults to `external_id` when omitted) |

**Idempotency rules:**
- If `external_id` already exists with the same `kind` and `label`: no-op.
- If `external_id` already exists with the same `kind` and a different `label`: updates `label`.
- If `external_id` already exists with a different `kind`: fails the batch (node kinds are immutable).

### 2. `edge`

Sets (or closes) a directed trait edge keyed by `(src, rel, dst)`.

```json
{"type": "edge", "src": "alice", "rel": "prefers", "dst": "ps-11", "weight": 0.9, "value": {"rank": 1}, "source": "applicant-portal"}
```

| Field | Type | Required | Description |
|-------|------|----------|-------------|
| `type` | `"edge"` | yes | Record discriminator |
| `src` | string | yes | `external_id` of the source node |
| `rel` | string (non-empty) | yes | Relation name (e.g. `holds`, `requires`, `prefers`, `located_in`, `has_vacancy`) |
| `dst` | string | yes | `external_id` of the destination node |
| `value` | any JSON value | no | Optional structured payload |
| `weight` | finite number | no | Optional numeric weight (`NaN` and infinities are rejected) |
| `source` | string | no | Provenance string (defaults to `--source`, which defaults to `"ingest"`) |
| `unset` | boolean | no | Defaults to `false`. When `true`, closes any open edge for `(src, rel, dst)` |

**Idempotency & close-and-reopen rules:**
- Both `src` and `dst` must already exist in the store or appear on an earlier `node` line in the same file.
- If an open edge already exists for `(src, rel, dst)` with the same `value` (compared structurally as JSON), `weight`, and `source`: no-op.
- If an open edge exists with different `value`, `weight`, or `source`: closes the open row and opens a new row in the same revision.
- If `"unset": true` and no open edge exists: no-op.

### 3. `attr`

Sets (or closes) a scalar JSON attribute on a node, keyed by `(node, key)`.

```json
{"type": "attr", "node": "alice", "key": "years_experience", "value": 5, "source": "doe-hr"}
```

| Field | Type | Required | Description |
|-------|------|----------|-------------|
| `type` | `"attr"` | yes | Record discriminator |
| `node` | string | yes | `external_id` of the node |
| `key` | string (non-empty) | yes | Attribute key |
| `value` | any JSON value | yes (unless `unset: true`) | Attribute value |
| `source` | string | no | Provenance string (defaults to `--source`, which defaults to `"ingest"`) |
| `unset` | boolean | no | Defaults to `false`. When `true`, closes any open attribute for `(node, key)` |

**Idempotency & close-and-reopen rules:**
- `node` must already exist in the store or appear on an earlier `node` line in the same file.
- Identical `(value, source)` on the open row is a no-op; any difference closes the open row and inserts a new one.

## Complete Example

```jsonl
{"type": "node", "kind": "district", "external_id": "d2", "label": "District 2"}
{"type": "node", "kind": "employer", "external_id": "ps-11", "label": "P.S. 11"}
{"type": "node", "kind": "vacancy", "external_id": "vac-ps11-math", "label": "Math Teacher (P.S. 11)"}
{"type": "node", "kind": "credential", "external_id": "cert-math-7-12", "label": "Mathematics 7-12"}
{"type": "node", "kind": "applicant", "external_id": "alice", "label": "Alice Rivera"}

{"type": "edge", "src": "ps-11", "rel": "located_in", "dst": "d2", "source": "doe-dir"}
{"type": "edge", "src": "ps-11", "rel": "has_vacancy", "dst": "vac-ps11-math", "source": "doe-hr"}
{"type": "edge", "src": "vac-ps11-math", "rel": "requires", "dst": "cert-math-7-12", "source": "doe-hr"}
{"type": "edge", "src": "alice", "rel": "holds", "dst": "cert-math-7-12", "source": "nysed"}
{"type": "edge", "src": "alice", "rel": "prefers", "dst": "ps-11", "weight": 0.9, "value": {"rank": 1}, "source": "portal"}

{"type": "attr", "node": "alice", "key": "years_experience", "value": 4, "source": "doe-hr"}
{"type": "attr", "node": "ps-11", "key": "borough", "value": "Manhattan", "source": "doe-dir"}
```

## CLI Usage

```bash
# 1. Initialize the SQLite store ($GALE_HOME/gale.db)
gale db init

# 2. Ingest a JSONL file as a single revision (free-text node kinds and relations)
gale ingest doe-feed.jsonl

# Validate node kinds, relations, endpoint pairs, and attributes against the NYC DOE schema
gale ingest doe-feed.jsonl --schema doe

# Override default provenance or effective timestamp, and emit JSON output
gale ingest doe-feed.jsonl --schema doe --source doe-hr --at 2026-04-01T09:00:00Z --plain

# Read from stdin
cat doe-feed.jsonl | gale ingest -
```

When `--schema doe` is passed, every node kind, relation (including allowed
source/destination node kinds), and scalar attribute is validated against the
typed NYC DOE vocabulary defined in `gale-doe` (see [`docs/doe.md`](doe.md)).
Any violation reports the 1-based line number and rolls back the entire batch.
