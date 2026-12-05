# Social Graph
The Social graph is the people in a person's life and how they know them: friends, family and the people they work
with, and where each has worked. People come in from an export of their contacts or one by one (see
`documentation/architecture/social.md`).

Everyone is a Person, once, however many people know them. Someone who isn't on the Atlas is a stub: a Person without
a `username`, with `id`, `name` and `createdAt`, and the emails, phones and LinkedIn profile they're reached at. A stub
holds what was imported or added about them, and everyone who has them in their people shares it.
They're matched on those, and an account on its own `email` and `phone`, so two people who both have them in their
contacts have the same Person. When they make an account with an email or phone their stub has, the stub becomes their
account and what they set replaces what was imported.

A person's people, the links they drew and the jobs they recorded are seen by anyone when their profile is public, and
only by them when it's private.

## Nodes

| Label | Key properties | What it is |
|---|---|---|
| Organization | `id` (unique), `key` (unique), `name`, `createdAt` | Somewhere people work. `key` is its name without case, punctuation or a legal ending, so Acme, Inc. and ACME are one |

A stub's contact details are on its Person:

| Property | Meaning |
|---|---|
| `emails` | The emails they're reached at, lowercased |
| `phones` | The phones they're reached at, in +E.164 where they can be |
| `linkedin` | Their LinkedIn profile, as `https://www.linkedin.com/in/<name>` |

## Relationships

| Relationship | From → To | Properties | Meaning |
|---|---|---|---|
| HAS_CONTACT | Person → Person | `note`, `source`, `addedAt`, `updatedAt` | Someone in their people. `note` is theirs about them, and `source` is where they came from: `manual`, `linkedin`, `vcard` or `google` |
| PARTNER_OF | Person → Person | `id`, `by`, `closeness`, `since`, `note`, `source`, `updatedAt` | They're partners |
| FAMILY_OF | Person → Person | the same | They're family |
| FRIEND_OF | Person → Person | the same | They're friends |
| ACQUAINTANCE_OF | Person → Person | the same | They're acquaintances |
| COLLEAGUE_OF | Person → Person | the same | They know each other through work |

Each of these goes both ways, so which end a link starts at carries no meaning.
| WORKED_AT | Person → Organization | `id`, `by`, `title`, `from`, `to`, `source`, `createdAt`, `updatedAt` | Somewhere they worked, as `by` says. `to` is missing while it's where they work now |

`by` is the id of the person who drew the link. `closeness` is from 1 to 5, and `since`, `from` and `to` are a year, a
month or a day (`2019`, `2019-03`, `2019-03-12`).

## Rules
- **One Person each.** An email, phone or profile reaches one Person, and adding someone at one that reaches a Person
  adds that Person.
- **A stub is shared until it's claimed.** Anyone with a stub in their people can change its name, emails, phones and
  profile. An account's are its own.
- **A stub is named by whoever adds it.** Adding a stub, by hand or from an import, gives it the name that person
  confirmed. Claiming it gives it the account's name.
- **Links are one per kind.** A person draws at most one link of each kind between two people, either way round, and
  drawing another of that kind replaces it. Two people can be friends and colleagues at once.
- **Links stay within their people.** A link's ends are the person who drew it or people in their people, and taking
  someone out of their people takes away every link they drew to them.

`Organization.id` and `Organization.key` are unique, and every link's `id` and `by` are indexed (migration
`029_social.cypher`).

## Example
```cypher
// Andrew's mother isn't on the Atlas. Lulu works with Andrew
(mom:Person:Profile {id: "3f0a...", name: "Mom", createdAt: datetime(), phones: ["+15551234567"]})
(andrew)-[:HAS_CONTACT {source: "vcard"}]->(mom)
(andrew)-[:FAMILY_OF {id: "8d2c...", by: andrew.id, since: "1993"}]->(mom)
(andrew)-[:HAS_CONTACT {source: "linkedin", note: "met at the 2021 offsite"}]->(lulu)
(andrew)-[:COLLEAGUE_OF {id: "c71e...", by: andrew.id, closeness: 3, since: "2021-03-12"}]->(lulu)

// both work at Northwind, as Andrew says
(northwind:Organization:Atlas {key: "northwind analytics", name: "Northwind Analytics"})
(andrew)-[:WORKED_AT {id: "1b9f...", by: andrew.id, title: "Data Engineer", from: "2020-06"}]->(northwind)
(lulu)-[:WORKED_AT {id: "a40d...", by: andrew.id, title: "Engineering Manager"}]->(northwind)
```

## Organizations as accounts
An Organization can hold an account on the data API (`documentation/architecture/data_api.md`). The account, its keys
and its calls are records of the data spoke, in DynamoDB, keyed by the Organization's `id`, so the Organization in the
graph is the same whether or not it has one.
