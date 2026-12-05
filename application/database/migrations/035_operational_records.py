"""Atlas of Us — Migration 035: the operational records, copied from the graph into DynamoDB

Accounts, checkouts, keys, settings, the Bedrock switch, feedback, email replies, and the data API's organization
accounts, keys and usage live in DynamoDB (documentation/architecture/ADRs/hub_and_spokes.md). This reads them from the
graph, in read sessions, and writes each to its table (infrastructure/dynamodb_tables.json), which must exist. One-time
phone codes run out within minutes, so they start fresh. Run it after 034_graph_parts.cypher and before deploying the
code that reads DynamoDB; 036_operational_records_cleanup.cypher removes them from the graph after the deploy.

    NEO4J_URI, NEO4J_USER, NEO4J_PASSWORD   the graph to read, such as apis/atlas-api/.env.prod's
    AWS_PROFILE, AWS_REGION                 the account and region the tables are in
    DYNAMODB_ENDPOINT                       DynamoDB Local's address instead, such as http://localhost:8000

    pip install neo4j boto3
    set -a; . apis/atlas-api/.env.prod; set +a; python3 database/migrations/035_operational_records.py

Idempotent: safe to re-run. Each item is written whole, so a second run writes the same items again.
"""
import os
from collections import defaultdict

import boto3
import neo4j
from boto3.dynamodb.types import TypeSerializer
from neo4j.time import DateTime

# the paid writes and other work whose state is kept on the account, by the prefix of its properties
WORK = ["abilitiesSummary", "overallSummary", "personalityReport", "resumeImport", "socialImport"]
SETTINGS = ["abilitiesIntroSeen", "personalityIntroSeen", "sceneStartNoteHidden"]


def stamp(value):
    """a time as the tables keep it: UTC text to the millisecond, such as 2026-12-04T15:20:01.123Z"""
    if value is None:
        return None
    if isinstance(value, str):
        value = DateTime.from_iso_format(value.replace("Z", "+00:00"))
    native = value.to_native().astimezone(__import__("datetime").timezone.utc)
    return native.strftime("%Y-%m-%dT%H:%M:%S.") + f"{native.microsecond // 1000:03d}Z"


def hour(value):
    native = value.to_native().astimezone(__import__("datetime").timezone.utc)
    return native.strftime("%Y-%m-%dT%H:00:00Z")


def clean(item):
    """an item without its empty attributes"""
    return {k: v for k, v in item.items() if v is not None}


def main():
    endpoint = os.environ.get("DYNAMODB_ENDPOINT")
    db = boto3.client("dynamodb", endpoint_url=endpoint, region_name=os.environ.get("AWS_REGION", "us-east-1"),
                      **({"aws_access_key_id": "local", "aws_secret_access_key": "local"} if endpoint else {}))
    serialize = TypeSerializer().serialize
    written = defaultdict(int)

    def put(table, item):
        db.put_item(TableName=table, Item={k: serialize(v) for k, v in clean(item).items()})
        written[table] += 1

    # a graph may have none of a kind of record, which Neo4j notes for each query, so its notices are off
    driver = neo4j.GraphDatabase.driver(os.environ["NEO4J_URI"], auth=(os.environ["NEO4J_USER"], os.environ["NEO4J_PASSWORD"]),
                                        notifications_min_severity="OFF")
    with driver.session(default_access_mode=neo4j.READ_ACCESS) as session:
        # accounts: every Person who signs in, with their settings, keys and running scoring job
        for row in session.run("""
            MATCH (p:Person) WHERE p.cognitoSub IS NOT NULL
            OPTIONAL MATCH (p)-[:HAS_CONFIG]->(c:PersonConfig)
            OPTIONAL MATCH (p)-[:HAS_JOB]->(j:JobRunning {kind: 'personality_scoring'})
            RETURN p AS p, c AS c, j AS j, COUNT { (p)-[:HAS_API_KEY]->(:ApiKey) } AS keys
        """):
            p, c, j = row["p"], row["c"], row["j"]
            item = {
                "personId": p["id"],
                "cognitoSub": p["cognitoSub"],
                "createdAt": stamp(p.get("createdDate")),
                "admin": bool(p.get("admin")) or None,
                "credits": p.get("credits") or 0,
                "subscribedUntil": stamp(p.get("subscribedUntil")),
                "stripeCustomerId": p.get("stripeCustomerId"),
                "stripeSubscriptionId": p.get("stripeSubscriptionId"),
                "apiKeys": row["keys"] or None,
            }
            for feature in WORK:
                item[f"{feature}AskedAt"] = stamp(p.get(f"{feature}AskedAt"))
                item[f"{feature}FailedAt"] = stamp(p.get(f"{feature}FailedAt"))
                item[f"{feature}Charged"] = p.get(f"{feature}Charged")
            for setting in SETTINGS:
                item[setting] = (c or {}).get(setting)
            if j is not None:
                item["personalityScoringJobId"] = j.get("id")
                item["personalityScoringStartedAt"] = stamp(j.get("startedAt"))
            put("atlas-accounts", item)

        for row in session.run("MATCH (p:Person)-[:CHECKED_OUT]->(c:Checkout) RETURN p.id AS person, c AS c"):
            c = row["c"]
            put("atlas-checkouts", {
                "id": c["id"], "personId": row["person"], "kind": c.get("kind"), "createdAt": stamp(c.get("createdAt")),
                "settledAt": stamp(c.get("settledAt")), "openFor": row["person"] if c.get("settledAt") is None else None,
            })

        for row in session.run("MATCH (p:Person)-[:HAS_API_KEY]->(k:ApiKey) RETURN p.id AS person, k AS k"):
            k = row["k"]
            put("atlas-api-keys", {
                "hash": k["hash"], "id": k["id"], "personId": row["person"], "name": k.get("name"), "prefix": k.get("prefix"),
                "createdAt": stamp(k.get("createdAt")), "lastUsedAt": stamp(k.get("lastUsedAt")),
            })

        if session.run("MATCH (c:BedrockCutoff) RETURN count(c) AS n").single()["n"]:
            put("atlas-flags", {"name": "bedrockCutoff", "since": stamp(DateTime.now())})

        for row in session.run("MATCH (f:Feedback) OPTIONAL MATCH (p:Person)-[:SUBMITTED_BY]->(f) RETURN p.id AS person, f AS f, elementId(f) AS element"):
            f = row["f"]
            put("atlas-feedback", {
                "id": f.get("id") or row["element"], "personId": row["person"], "description": f.get("description"),
                "url": f.get("url"), "submittedAt": stamp(f.get("submittedDate")),
            })

        for row in session.run("MATCH (r:EmailReply) OPTIONAL MATCH (r)-[:SENT_BY]->(p:Person) RETURN r AS r, p.id AS person"):
            r = row["r"]
            put("atlas-email-replies", {
                "emailId": r["emailId"], "sentAt": stamp(r.get("sentDate")), "sesMessageId": r.get("sesMessageId"),
                "from": r.get("from"), "to": r.get("to"), "subject": r.get("subject"), "body": r.get("body"),
                "sentBy": row["person"],
            })

        # the data API's organization accounts, keys and usage
        for row in session.run("""
            MATCH (o:Organization) WHERE o.status IS NOT NULL
            OPTIONAL MATCH (owner:Person)-[:MEMBER_OF {role: 'owner'}]->(o)
            RETURN o AS o, owner.id AS owner, COUNT { (o)-[:HAS_API_KEY]->(:OrganizationKey) } AS keys
        """):
            o = row["o"]
            put("atlas-organization-accounts", {
                "organizationId": o["id"], "ownerId": row["owner"], "status": o["status"],
                "requestedAt": stamp(o.get("requestedAt")), "verifiedAt": stamp(o.get("verifiedAt")),
                "stripeCustomerId": o.get("stripeCustomerId"), "stripeSubscriptionId": o.get("stripeSubscriptionId"),
                "stripeSubscriptionItemId": o.get("stripeSubscriptionItemId"), "keys": row["keys"] or None,
            })

        for row in session.run("MATCH (o:Organization)-[:HAS_API_KEY]->(k:OrganizationKey) RETURN o.id AS organization, k AS k"):
            k = row["k"]
            put("atlas-organization-keys", {
                "hash": k["hash"], "id": k["id"], "organizationId": row["organization"], "name": k.get("name"),
                "prefix": k.get("prefix"), "createdAt": stamp(k.get("createdAt")), "lastUsedAt": stamp(k.get("lastUsedAt")),
            })

        hours = defaultdict(lambda: {"calls": 0, "reported": True})
        for row in session.run("MATCH (o:Organization)-[:HAD_USAGE]->(u:Usage) RETURN o.id AS organization, u AS u"):
            u = row["u"]
            h = hours[(row["organization"], hour(u["hour"]))]
            h["calls"] += u.get("calls") or 0
            h["reported"] = h["reported"] and u.get("reportedAt") is not None
        for (organization, h), counted in hours.items():
            put("atlas-usage", {
                "organizationId": organization, "hour": h, "calls": counted["calls"],
                "unreported": None if counted["reported"] else "yes",
            })
    driver.close()

    for table, n in sorted(written.items()):
        print(f"{n} items in {table}")


if __name__ == "__main__":
    main()
