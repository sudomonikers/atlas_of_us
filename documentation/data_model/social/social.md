# Social Graph
The Social graph is the people in a person's life and how they know them: friends, family and the people they work
with, and where each has worked. People come in from an export of their contacts or one by one (see
`documentation/architecture/social.md`).

Everyone is a Person, once, however many people know them. Someone who isn't on the Atlas is a Person without a
`username`, with only `id`, `name` (the name the first person to add them gave) and `createdAt`. They're matched on the
Handles they're reached at, so two people who both have them in their contacts have the same Person. When they make an
account with an email or phone one of their Handles is, that Person becomes their account.

What a person knows about someone is theirs alone: their name for them, how to reach them and a note are on their own
HAS_CONTACT, never on the Person. Every link a person draws carries them as `by`, and a person sees only the links they
drew.

## Nodes

| Label | Key properties | What it is |
|---|---|---|
| Handle | `key` (unique), `kind` | An email, phone or LinkedIn profile someone is reached at, as `email:<lowercased>`, `phone:<+E.164>` or `linkedin:<the name in its url>`. Each reaches one Person |
| Organization | `id` (unique), `key` (unique), `name`, `createdAt` | Somewhere people work. `key` is its name without case, punctuation or a legal ending, so Acme, Inc. and ACME are one |

## Relationships

| Relationship | From → To | Properties | Meaning |
|---|---|---|---|
| REACHED_AT | Person → Handle | | How they can be reached. An account is reached at its email and phone |
| HAS_CONTACT | Person → Person | `name`, `emails`, `phones`, `linkedin`, `note`, `source`, `addedAt`, `updatedAt` | Someone in their people, as their card has them. `source` is where they came from: `manual`, `linkedin`, `vcard` or `google` |
| FRIEND_OF | Person → Person | `id`, `by`, `kind`, `closeness`, `since`, `note`, `source`, `updatedAt` | They're friends. `kind` is `acquaintance`, `friend`, `close_friend` or `best_friend` |
| FAMILY_OF | Person → Person | the same | The end is family of the start. `kind` is what the end is to the start: `parent`, `child`, `sibling`, `partner`, `grandparent`, `grandchild`, `aunt_uncle`, `niece_nephew`, `cousin`, `in_law` or `other` |
| WORKS_WITH | Person → Person | the same | They know each other through work. `kind` is what the end is to the start: `colleague`, `manager`, `report`, `mentor`, `mentee`, `client` or `contact` |
| WORKED_AT | Person → Organization | `id`, `by`, `title`, `from`, `to`, `source`, `createdAt`, `updatedAt` | Somewhere they worked, as `by` says. `to` is missing while it's where they work now |

`by` is the id of the person who drew the link. `closeness` is from 1 to 5, and `since`, `from` and `to` are a year, a
month or a day (`2019`, `2019-03`, `2019-03-12`).

## Rules
- **One Person each.** A Handle reaches one Person, and adding someone at a Handle that reaches a Person adds that Person.
- **Cards are private.** Nothing on a HAS_CONTACT is shown to anyone but the person whose card it is. Someone's Atlas
  profile is shown on their card only when it's public.
- **Links are one per kind.** A person draws at most one FRIEND_OF, one FAMILY_OF and one WORKS_WITH between two people,
  either way round, and drawing another replaces it. Two people can be friends and colleagues at once.
- **Links stay within their people.** A link's ends are the person who drew it or people in their people, and taking
  someone out of their people takes away every link they drew to them.
- **Someone nobody knows is forgotten.** A Person without an account that's in nobody's people is deleted, with their
  Handles. An Organization nobody has worked at is deleted.

`Handle.key`, `Organization.id` and `Organization.key` are unique, and every link's `id` and `by` are indexed
(migration `029_social.cypher`).

## Example
```cypher
(andrew)-[:REACHED_AT]->(:Handle {key: "email:andrew@example.com", kind: "email"})

// Andrew's mother isn't on the Atlas. Lulu works with Andrew
(mom:Person {id: "3f0a...", name: "Mom", createdAt: datetime()})-[:REACHED_AT]->(:Handle {key: "phone:+15551234567", kind: "phone"})
(andrew)-[:HAS_CONTACT {name: "Mom", phones: ["+15551234567"], source: "vcard"}]->(mom)
(andrew)-[:FAMILY_OF {id: "8d2c...", by: andrew.id, kind: "parent", since: "1993"}]->(mom)
(andrew)-[:HAS_CONTACT {name: "Lulu Li", source: "linkedin"}]->(lulu)
(andrew)-[:WORKS_WITH {id: "c71e...", by: andrew.id, kind: "colleague", closeness: 3, since: "2021-03-12"}]->(lulu)

// both work at Northwind, as Andrew says
(acme:Organization {key: "northwind analytics", name: "Northwind Analytics"})
(andrew)-[:WORKED_AT {id: "1b9f...", by: andrew.id, title: "Data Engineer", from: "2020-06"}]->(acme)
(lulu)-[:WORKED_AT {id: "a40d...", by: andrew.id, title: "Engineering Manager"}]->(acme)
```
