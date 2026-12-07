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

## The Three Parts
Every node carries one of three labels beside its own, which says what part of the Atlas it is:

| Label | What it is | Nodes |
|---|---|---|
| `Atlas` | The model of what any person can be, and the world they live in | Topic, Idea, BloomLevel, Skill, DreyfusLevel, Ability, BodyFunction, BodyPart, Condition, Characteristic, PersonalityDomain, PersonalityTrait, Occupation, WorkDemand, Organization |
| `Profile` | What is known about one person | Person, Evidence, Achievement |
| `Instrument` | How the Atlas measures people | PersonalityScenario, PersonalityScenarioQuestion, QuizQuestion, Collection, Measurement, MeasurementNorm, AbilityTip |

`MATCH (n:Atlas)` is the model alone, and the relationships among Atlas nodes are the model's. A relationship that
touches a Profile node is that person's: their level in a skill, their score on a trait, the people they know. Every
write that makes a node gives it its part.

```cypher
(:Skill:Atlas {name: "Bread Baking"})-[:HAS_LEVEL]->(:DreyfusLevel:Novice:Atlas {rank: 1})
(andrew:Person:Profile)-[:REACHED]->(:DreyfusLevel:Novice:Atlas {rank: 1})
(:QuizQuestion:Instrument)-[:TESTS]->(:BloomLevel:Apply:Atlas {rank: 3})
```

Records about running the Atlas live beside the graph, in DynamoDB tables (`application/infrastructure/dynamodb_tables.json`):
each person's account, one-time phone codes, checkouts, API keys, switches, feedback, email replies, and the data API's
organization accounts, keys and usage. Each refers to the graph by an `id`, such as a Person's or an Organization's. See
`documentation/architecture/ADRs/hub_and_spokes.md`.
EOF

text <<'EOF'
## Individual Possibilities Graphs
The following sections are the core graphs related to all a human can be individually. In each of the graphs we will follow several People to see how they interact with the graph. Here is each person's node, which we will reference for the rest of this document:
```cypher
CREATE (andrew:Person {id: "0b6f3c1e-2d4a-4c8e-9f1a-7e5d2b8c4a10", name: "Andrew Link", username: "sudomoniker"});
CREATE (lulu:Person {id: "9c2e7a4b-5f1d-4e3a-8b6c-1d0f9e8a7b23", name: "Lulu Li", username: "lzy7717"});
```

A Person with an account has a `username`, which only an account has, their `phone` and `email` (each unique),
`firstName`, `lastName`, `birthday`, and `public`, whether anyone can see their profile. They sign in as a user in the
Atlas's Cognito user pool (`infrastructure/cognito.tf`), which holds their password. Their account, in the
atlas-accounts table, holds that user's `sub`, their credits and subscription, their settings in the app, and where
each paid write is.

A Person without an account is one someone imported into their people (see the Social graph). They have a `name`, and
the `emails`, `phones` and `linkedin` address imported for them.
EOF

subgraph personality/personality.md
subgraph topics/topics.md
subgraph skills/skills.md
subgraph abilities/abilities.md
subgraph characteristics/characteristics.md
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
