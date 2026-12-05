# How Metering Works

Metering counts the calls organizations make to the data API (`data_api.md`) and bills them through Stripe. Calls are
counted as they're answered, and once an hour the finished hours go to Stripe, which adds up each month and invoices
the organization on a metered price with a free allowance. The decision is in `ADRs/data_api.md`.

## The pieces

| Piece | Where | What it is |
|---|---|---|
| Counting | `application/apis/atlas-data-api/src/keys.rs` | Adds each answered call to its organization's hour in the `atlas-usage` table |
| The schedule | `application/infrastructure/data_api.tf` | An EventBridge rule that runs the usage report at five past each hour |
| The usage report | `application/apis/atlas-jobs/src/jobs/usage_report.rs` | Sends each organization's finished hours to Stripe |
| Billing setup and usage | `application/apis/atlas-data-api/src/organizations.rs` | Stripe Checkout for the metered price, the billing portal, and the usage an owner sees |
| Stripe | Stripe's dashboard | The meter, the metered price and its tiers, and the invoices |

## How a call is billed

```
a call ──▶ atlas-data-api ──+1──▶ atlas-usage (org, hour)     every hour ──▶ atlas-jobs usage report
                                                                             each organization's finished hours
                                                                             ──meter event──▶ Stripe ──monthly──▶ invoice
```

1. **The data API counts each call it answers,** in its organization's hour, which stays in the table's unreported
   index until it's sent. A REST call is counted
   as its key is checked. An MCP tool call is counted when the tool runs, and starting a session or listing the tools
   is free. A call is counted once its key is accepted, whatever it asks for; a call refused for its key isn't.
2. **At five past each hour, the schedule runs the usage report** in atlas-jobs.
3. **The report sends each organization's finished, unsent hours to Stripe,** one meter event per organization and
   hour. The event's identifier is the organization and the hour, so Stripe counts it once
   however often it's sent. It's dated at the hour's last second, which always falls inside the subscription, since
   calls are answered only once billing is set up. An hour a billing period starts in goes to the new period.
4. **Each hour sent is marked reported.** An hour that couldn't be sent stays unsent and goes with the next run.
5. **Stripe adds up the month's events** on the organization's metered price and invoices it, free up to the
   allowance.
6. **Each run then reads every billed organization's subscription from Stripe.** One that's over (canceled, never paid
   at the start, or given up on after Stripe's retries) ends the organization's billing, and the data API stops
   answering its keys. One that's past due keeps its keys while Stripe still tries the card. The owner sets billing up
   again on the data site, with the same Stripe customer.

## What's set up where
- **Stripe holds the price.** A meter for the event `api_calls`, and a monthly price on it with the lookup key
  `api_calls`, whose first tier is free. Changing the allowance or the price is a new price in Stripe with the lookup
  key moved to it.
- **DynamoDB holds the counts.** The data site shows an organization's usage from them, up to the minute.
- **An organization is billed once its owner sets up billing** through Stripe Checkout on the data site. Its keys
  are answered only from then on.
