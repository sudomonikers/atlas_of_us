#!/usr/bin/env bash
# Rebuilds data_model.md (next to this script) from the sub-graph files in this folder.
#
# Sub-graph files (<name>/<name>.md) are written with `#` as their top heading;
# every heading in them is demoted two levels (# -> ###) so they nest correctly in the full doc.
# The connecting text between sub-graphs lives inline below.
#
# To add a new sub-graph, create its file and add a `subgraph` line below where it should appear.
set -euo pipefail

SRC_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
OUT="$SRC_DIR/data_model.md"

tmp="$(mktemp)"
trap 'rm -f "$tmp"' EXIT

included=()
first=1

separator() {
  [[ $first -eq 1 ]] || echo >> "$tmp"
  first=0
}

# Append literal text from stdin.
text() {
  separator
  cat >> "$tmp"
}

# Append a sub-graph file, demoting its headings by two levels (ignoring ``` code fences).
subgraph() {
  local file="$SRC_DIR/$1"
  if [[ ! -f "$file" ]]; then
    echo "Missing sub-graph file: $file" >&2
    exit 1
  fi
  separator
  awk '
    /^```/ { in_fence = !in_fence }
    !in_fence && /^#+ / { print "##" $0; next }
    { print }
  ' "$file" >> "$tmp"
  included+=("$1")
}

text <<'EOF'
# Data Specification For The Atlas Of Us
This is the big one. Most of the app is inside the data. The core idea is that this is a graph database with a huge monstrous-level graph database containing many sub graphs. All that a human can be in contained within this data, as well as all that many many different people are. Because all the data is so interwoven, this is a monolithic database. The rest of this document is broken up into explanations of the various sub graphs and their individual business rules. After each sub graph explanation will be a section on how the various subgraphs interact.

## Ids
Every node or relationship referred to from outside the database (in the UI, a URL, a job or an event) has an `id`: a uuid set when it's created, unique for its label. Seeded nodes are matched on their natural key, such as a trait's `name`, and keep their `id` when the seed is re-run.
EOF

text <<'EOF'
## Individual Possibilities Graphs
The following sections are the core graphs related to all a human can be individually. In each of the graphs we will follow several People to see how they interact with the graph. Here is each person's node, which we will reference for the rest of this document:
```cypher
CREATE (andrew:Person {id: "0b6f3c1e-2d4a-4c8e-9f1a-7e5d2b8c4a10", name: "Andrew Link", username: "sudomoniker"});
CREATE (lulu:Person {id: "9c2e7a4b-5f1d-4e3a-8b6c-1d0f9e8a7b23", name: "Lulu Li", username: "lzy7717"});
```

A Person with an account signs in as a user in the Atlas's Cognito user pool (`infrastructure/cognito.tf`), which holds
their password. `cognitoSub` (unique) is that user's `sub`, the subject of every access token they're given, and is how
the api finds who's calling.

A Person's settings in the app are on their PersonConfig, made the first time they change one. A setting that isn't there is at its default, false.

| Property | Meaning |
|---|---|
| `abilitiesIntroSeen` | They've been through the story that opens Abilities |
| `personalityIntroSeen` | They've been through the story that opens Personality |
| `sceneStartNoteHidden` | They've turned off the note on getting the most out of a scene |

```cypher
(andrew)-[:HAS_CONFIG]->(:PersonConfig {abilitiesIntroSeen: true})
```

A Person's credits pay for Atlas's written summaries (`documentation/architecture/credits.md`). `credits` is how many
they have left, starting at 3. While they're subscribed, `subscribedUntil` is when the period they've paid for ends,
and `stripeSubscriptionId` is their subscription. `stripeCustomerId` is who they are at Stripe once they've bought
anything. Each Stripe checkout they start is a Checkout, with `settledAt` once what it bought has been added.

| Label | Key properties | What it is |
|---|---|---|
| Checkout | `id` (unique, the Stripe Checkout Session's), `kind` (`pack` or `subscription`), `createdAt`, `settledAt` | A purchase they started |

```cypher
(andrew)-[:CHECKED_OUT]->(:Checkout {id: "cs_test_a1B2c3", kind: "pack", settledAt: datetime()})
```

A person signs up, and resets a forgotten password, with a one-time code texted to their phone. The code is on a
PhoneCode for the number, which stands on its own and is deleted when the account is made or the password reset. Each
number has one, holding the last code sent to it.

| Label | Key properties | What it is |
|---|---|---|
| PhoneCode | `phone` (unique, +E.164), `code`, `expiresAt`, `tries` (wrong codes entered), `sentAt`, `dayStart`, `sendsToday` | The code that shows a person has the phone they're signing up or resetting a password with |

```cypher
(:PhoneCode {phone: "+15555550123", code: "482913", expiresAt: datetime() + duration({minutes: 10}), tries: 0})
```

A person's agents read their Atlas through the MCP server (`documentation/architecture/mcp.md`) with an API key the
person makes. The key itself is shown to them once; its ApiKey holds a SHA-256 hash of it, which is how the api finds
the key a call presents. Revoking a key deletes its ApiKey.

| Label | Key properties | What it is |
|---|---|---|
| ApiKey | `id`, `hash` (unique), `name`, `prefix` (the key's first characters, to tell keys apart), `createdAt`, `lastUsedAt` | A key one of their agents calls with |

```cypher
(andrew)-[:HAS_API_KEY]->(:ApiKey {id: "5d1e...", name: "Claude Code on my laptop", prefix: "atlas_sk_7Hq2", createdAt: datetime()})
```
EOF

subgraph personality/personality.md
subgraph topics/topics.md
subgraph skills/skills.md
subgraph abilities/abilities.md
subgraph occupations/occupations.md
subgraph achievements/achievements.md

text <<'EOF'
# Beyond The Individual
The following sub-graphs are how people interact together and with their environment. It is less related to their individuality and more how they fit into society and their environment. The Social graph is documented below, and the rest are planned
EOF

subgraph social/social.md
subgraph things/things.md
subgraph events/events.md
subgraph places/places.md
subgraph works/works.md

text <<'EOF'
## How The Graphs Interact
EOF

# Warn about sub-graph files that exist but weren't included above.
while IFS= read -r f; do
  rel="${f#"$SRC_DIR"/}"
  listed=0
  for section in "${included[@]}"; do
    [[ "$section" == "$rel" ]] && listed=1 && break
  done
  [[ $listed -eq 1 ]] || echo "Warning: $rel was not included in the build" >&2
done < <(find "$SRC_DIR" -mindepth 2 -name '*.md' -type f | sort)

mv "$tmp" "$OUT"
trap - EXIT
echo "Wrote $OUT"
