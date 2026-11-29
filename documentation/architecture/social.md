# How Your People Works

Your People maps the people in a person's life and how they know them: friends, family and the people they work with,
and where each works. A person brings them in from an export of their contacts, or adds them one by one, and draws the
links between them: how they know each person, and how their people know each other. The data model is in
`documentation/data_model/social/social.md`.

## The pieces

| Piece | Where | What it does |
|---|---|---|
| UI | `application/ui/atlas-of-us-ui/src/social/` | The Your People page at `/people`: the map, the list, a person's card and links, and the import |
| API | `application/apis/atlas-api/src/social/` | Reading their people, adding, changing and removing people, links and jobs (`mod.rs`), and the import (`import.rs`) |
| Job | `application/apis/atlas-jobs/src/jobs/social_import.rs` | Reads an export for the people in it and how they likely know each |
| Shared | `application/apis/atlas-shared/src/social.rs` | The kinds of link, what the job finds, and how emails, phones, profiles and organizations are matched |
| Signup | `application/apis/atlas-api/src/auth/mod.rs` | A new account becomes the Person already in other people's people at its email or phone |
| Storage | The evidence bucket (`infrastructure/evidence.tf`) | The export, until it's confirmed or discarded |

## One Person each
Everyone is a Person, matched on the Handles they're reached at: an email, a phone or a LinkedIn profile. Adding
someone at a Handle that already reaches a Person adds that Person, so when two people both know someone, they know
the same Person. Someone without an account is a Person without a `username`, and when they make an account with an
email or phone one of their Handles is, that Person becomes their account, and everyone who had them in their people
now has them.

Phones are matched in +E.164. One written without a country code is taken to be North American when it has the digits
for it (10, or 11 starting with 1), and otherwise is kept on the card but not matched on.

## Nobody sees another's address book
What a person knows about someone is on their own HAS_CONTACT: their name for them, the emails and phones they have,
their profile and a note. The Person has only the name the first person to add them gave, and Handles are only matched
on, never shown. Every link and job carries who drew it as `by`, and a person reads only their own. Someone on the
Atlas is shown as such on a card only when their profile is public.

## Importing contacts
1. The browser uploads the export straight to the evidence bucket through a url the api presigns: LinkedIn's data
   export (the zip, or its Connections.csv), a vCard file (.vcf) from a phone or a mail app, or Google Contacts' csv.
2. Asking for it to be read costs a credit (see `credits.md`). The api keeps the upload on the Person and queues the
   `social_import` job.
3. The job tells the export by what's in it: a zip is LinkedIn's, with Connections.csv and, when they asked for it,
   Positions.csv, their own jobs. A file that starts `BEGIN:VCARD` is vCards, and a csv is LinkedIn's by its header
   or otherwise Google's (Outlook's reads the same way). It reads each card's name, emails, phones, LinkedIn
   profile, organization and title, and what it says about how they're related: a relation (iOS's related names,
   Google's relations), a nickname and labels.
4. Cards that share an email, phone or profile are one person, as are cards with the same name and none of those.
   Their own card is left out, and each card is matched to their people by a Handle, or by name when it has none.
   At most 10,000 people are read.
5. It suggests how they know each of the rest. A LinkedIn connection is through work: a colleague when they share an
   organization the person has worked at (from Positions.csv or their jobs), and otherwise a professional contact.
   For a vCard or Google export, Sonnet reads each card's relations, nickname, labels and work, in batches of 150, and
   suggests family, work or a friend only where they show it. A shared surname is never enough. A card with nothing to
   go on isn't asked about, and at most 3,000 are. A batch that fails leaves its people without a suggestion, and
   every batch failing fails the read.
6. What it found is kept on the Person as one JSON property until they confirm or discard it. A read that fails gives
   the credit back.

## Confirming it
The person sends back who they're adding, each with the link they chose, or none yet.

- **Each is added** the way adding someone by hand is, so one already in their people gets the new emails and phones
  on their card and keeps its name.
- **The link** is drawn from them to each, with when they connected on LinkedIn as its `since`.
- **Where each works** is recorded from the export's organization and title, and their own jobs from Positions.csv
  when they tick them.
- **Discarding** forgets what was found, and confirming or discarding deletes the export. Every read costs a credit,
  and a new read replaces one that wasn't confirmed.

## The map
The Map view draws their people on one canvas with `d3-force`, so thousands stay smooth: them in the middle, the people
they've drawn links to around them, and the links colored by kind. People they haven't sorted yet hang off them in
grey, shown at first only when they have 400 people or fewer, and where people work can be shown as squares they link
to. Each kind of line turns on and off from the legend. Clicking someone opens their card beside the map, where they
change it, draw links from themselves or another of their people to them, and record where they work.

## Events
Your People publishes no events yet.
