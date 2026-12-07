# How the Characteristics Module Works

This explains how the characteristics sub-graph gets filled out and how it connects to the rest of the Atlas. For the
graph itself, read `../data_model/characteristics/characteristics.md`.

## The pieces

| Piece | Where | What it does |
|---|---|---|
| UI | `application/ui/atlas-of-us-ui/src/characteristics/` | Characteristics: answering each characteristic, and a guide to what each one is |
| API | `application/apis/atlas-api/src/characteristics/` | A person's answers: reading, changing and taking them back, and the ones their profile shows |
| MCP | `get_characteristics` (see `mcp.md`) | A person's characteristics, for their own agents |
| Seed | `application/database/characteristics_seed.cypher` | The characteristics, with Atlas's question, a description and the choices of each |

## What we record
Characteristics are facts about a person that are one of a few choices rather than a number: their sex, which hand they
use, their eye color, their hair color and their blood type. A person answers each once, and can change an answer or
take it back.

## What the user sees
Characteristics has two tabs: Yours and Explore. Yours shows every characteristic as a card, with Atlas's question and
the choices to answer it with, and how many are answered. An answer is saved as soon as it's picked. Compare with
everyone shows under each one how everyone in the Atlas answered it: the share giving each choice, with the person's own
answer marked. Explore shows what
each characteristic is, its choices with the person's own answer marked, and where in the Atlas the answer is used, with
a way to get there. The tab is kept in the url. Their profile shows the ones they've answered, in its own tab and as a
card on its Overall view, which others see only when they make it public.

## How the rest of the Atlas uses them
Abilities reads two of them (see `abilities.md`):
- **Sex** decides who a person's readings are compared with: the norms for people of that sex and their age, or for
  everyone their age when they haven't said. Changing it moves every reading's percentile, so the api works out their
  abilities again in the same request and returns them with the answers.
- **Handedness** names the hand in the steps of the tests done with one, where the steps would otherwise say the
  stronger or weaker hand.

Atlas's abilities summary is written with a person's characteristics beside their readings, abilities and conditions.
