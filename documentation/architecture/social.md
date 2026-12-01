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
| Signup | `application/apis/atlas-api/src/auth/mod.rs` | A new account claims the stub already in other people's people at its email or phone |
| Storage | The evidence bucket (`infrastructure/evidence.tf`) | The export, until it's confirmed or discarded |

## One Person each
Everyone is a Person, matched on the emails, phones and LinkedIn profile they're reached at. An account is reached at
its own email and phone. Someone without an account is a stub, which holds what was imported or added about them: a
name, and the emails, phones and profile on its PersonConfig. Adding someone at an email, phone or profile that already
reaches a Person adds that Person, so when two people both know someone, they know the same Person, and share the stub.
When they make an account with an email or phone their stub has, the stub becomes their account: what they set
replaces what was imported, and everyone who had them in their people now has them.

Phones are matched in +E.164. One written without a country code is taken to be North American when it has the digits
for it (10, or 11 starting with 1), and otherwise is kept on the card but not matched on.

## Who sees what
A person's people follow their profile: when it's public, anyone signed in sees them at `/people/<username>`, with the
links they drew, the jobs they recorded and their notes; when it's private, only they do. A stub's name, emails, phones
and profile are shown with it, and anyone who has it in their people can change them. An account in someone's people
shows its own name, and its email and phone stay its own. Every link and job carries who drew it as `by`, and a
person's people show the ones they drew. Someone on the Atlas links to their profile only when it's public.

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
   Their own card is left out, and each card is matched to their people by an email, phone or profile, or by name when it has none of those.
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

- **Each is added** the way adding someone by hand is, so a stub already on the Atlas gets the new emails and phones
  and keeps its name, and an account keeps what it set.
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
