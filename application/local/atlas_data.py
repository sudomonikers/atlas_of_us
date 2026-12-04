"""Production's graph, copied to the local Neo4j over Cypher. compose.yaml runs it in two ways:

    export   reads every node, relationship, constraint and index from Aura (NEO4J_URI, NEO4J_USER and NEO4J_PASSWORD from
             apis/atlas-api/.env.prod) in read sessions, and writes them to atlas-export/ in this folder
    import   replaces everything in the local Neo4j with atlas-export/, once for each export

An export is a folder of nodes.jsonl.gz, relationships.jsonl.gz and schema.json, and export.json, written last, says when
it was made. Property values keep their types: dates and datetimes are tagged, and the rest are plain JSON.
"""
import gzip
import json
import os
import shutil
import sys
import time
from collections import defaultdict

import neo4j
from neo4j.time import Date, DateTime

HERE = "/local"
EXPORT = f"{HERE}/atlas-export"
LOADED = "/data/atlas-export.loaded"  # in the Neo4j data volume, the export.json last imported
BATCH = 1000


def encode(value):
    if isinstance(value, DateTime):
        return {"$datetime": value.iso_format()}
    if isinstance(value, Date):
        return {"$date": value.iso_format()}
    if isinstance(value, list):
        return [encode(v) for v in value]
    if value is None or isinstance(value, (str, int, float, bool)):
        return value
    raise TypeError(f"a {type(value).__name__} property, which the export doesn't carry yet")


def decode(value):
    if isinstance(value, dict):
        if "$datetime" in value:
            return DateTime.from_iso_format(value["$datetime"])
        if "$date" in value:
            return Date.from_iso_format(value["$date"])
    if isinstance(value, list):
        return [decode(v) for v in value]
    return value


def props(properties):
    return {k: encode(v) for k, v in properties.items()}


def name(identifier):
    return "`" + identifier.replace("`", "``") + "`"


def export():
    driver = neo4j.GraphDatabase.driver(os.environ["NEO4J_URI"], auth=(os.environ["NEO4J_USER"], os.environ["NEO4J_PASSWORD"]))
    partial = EXPORT + ".partial"
    shutil.rmtree(partial, ignore_errors=True)
    os.makedirs(partial)
    counts = {}
    with driver.session(default_access_mode=neo4j.READ_ACCESS) as session:
        def nodes(tx):
            n = 0
            with gzip.open(f"{partial}/nodes.jsonl.gz", "wt") as out:
                for row in tx.run("MATCH (n) RETURN elementId(n) AS id, labels(n) AS labels, properties(n) AS props"):
                    out.write(json.dumps({"id": row["id"], "labels": row["labels"], "props": props(row["props"])}) + "\n")
                    n += 1
            return n

        def relationships(tx):
            n = 0
            with gzip.open(f"{partial}/relationships.jsonl.gz", "wt") as out:
                for row in tx.run("MATCH (a)-[r]->(b) RETURN elementId(a) AS start, elementId(b) AS end, type(r) AS type, properties(r) AS props"):
                    out.write(json.dumps({"start": row["start"], "end": row["end"], "type": row["type"], "props": props(row["props"])}) + "\n")
                    n += 1
            return n

        def schema(tx):
            constraints = [r["statement"] for r in tx.run("SHOW CONSTRAINTS YIELD createStatement AS statement")]
            indexes = [r["statement"] for r in tx.run(
                "SHOW INDEXES YIELD type, owningConstraint, createStatement AS statement "
                "WHERE type <> 'LOOKUP' AND owningConstraint IS NULL RETURN statement")]
            return {"constraints": constraints, "indexes": indexes}

        counts["nodes"] = session.execute_read(nodes)
        print(f"{counts['nodes']} nodes", flush=True)
        counts["relationships"] = session.execute_read(relationships)
        print(f"{counts['relationships']} relationships", flush=True)
        with open(f"{partial}/schema.json", "w") as out:
            json.dump(session.execute_read(schema), out, indent=1)
    driver.close()

    with open(f"{partial}/export.json", "w") as out:
        json.dump({"exportedAt": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()), **counts}, out)
    shutil.rmtree(EXPORT, ignore_errors=True)
    os.rename(partial, EXPORT)
    print(f"wrote {EXPORT}")


def batches(path):
    with gzip.open(path, "rt") as f:
        batch = []
        for line in f:
            batch.append(json.loads(line))
            if len(batch) == BATCH:
                yield batch
                batch = []
        if batch:
            yield batch


def import_():
    try:
        with open(f"{EXPORT}/export.json") as f:
            stamp = f.read()
    except FileNotFoundError:
        print("there's no atlas-export to import")
        return
    try:
        with open(LOADED) as f:
            if f.read() == stamp:
                print(f"the export from {json.loads(stamp)['exportedAt']} is imported")
                return
    except FileNotFoundError:
        pass

    driver = neo4j.GraphDatabase.driver("bolt://localhost:7687", auth=("neo4j", "atlas-local"))
    with driver.session() as session:
        # empty the database, its schema included
        for r in list(session.run("SHOW CONSTRAINTS YIELD name")):
            session.run(f"DROP CONSTRAINT {name(r['name'])}").consume()
        for r in list(session.run("SHOW INDEXES YIELD name, type, owningConstraint WHERE type <> 'LOOKUP' AND owningConstraint IS NULL RETURN name")):
            session.run(f"DROP INDEX {name(r['name'])}").consume()
        session.run("MATCH (n) CALL (n) { DETACH DELETE n } IN TRANSACTIONS OF 10000 ROWS").consume()

        # nodes carry their export id while relationships are made, under an index
        session.run("CREATE INDEX atlas_import IF NOT EXISTS FOR (n:AtlasImport) ON (n.atlasImportId)").consume()
        session.run("CALL db.awaitIndexes()").consume()
        n = 0
        for batch in batches(f"{EXPORT}/nodes.jsonl.gz"):
            by_labels = defaultdict(list)
            for row in batch:
                by_labels[tuple(sorted(row["labels"]))].append({"id": row["id"], "props": {k: decode(v) for k, v in row["props"].items()}})
            for labels, rows in by_labels.items():
                label_list = "".join(":" + name(l) for l in ("AtlasImport", *labels))
                session.run(f"UNWIND $rows AS row CREATE (n{label_list}) SET n = row.props, n.atlasImportId = row.id", rows=rows).consume()
            n += len(batch)
        print(f"{n} nodes", flush=True)

        n = 0
        for batch in batches(f"{EXPORT}/relationships.jsonl.gz"):
            by_type = defaultdict(list)
            for row in batch:
                by_type[row["type"]].append({"start": row["start"], "end": row["end"], "props": {k: decode(v) for k, v in row["props"].items()}})
            for rel_type, rows in by_type.items():
                session.run(
                    "UNWIND $rows AS row "
                    "MATCH (a:AtlasImport {atlasImportId: row.start}), (b:AtlasImport {atlasImportId: row.end}) "
                    f"CREATE (a)-[r:{name(rel_type)}]->(b) SET r = row.props", rows=rows).consume()
            n += len(batch)
        print(f"{n} relationships", flush=True)

        session.run("MATCH (n:AtlasImport) CALL (n) { REMOVE n:AtlasImport, n.atlasImportId } IN TRANSACTIONS OF 10000 ROWS").consume()
        session.run("DROP INDEX atlas_import").consume()

        with open(f"{EXPORT}/schema.json") as f:
            schema = json.load(f)
        for statement in schema["constraints"] + schema["indexes"]:
            session.run(statement).consume()
        session.run("CALL db.awaitIndexes(600)").consume()
        print(f"{len(schema['constraints'])} constraints, {len(schema['indexes'])} indexes", flush=True)
    driver.close()

    with open(LOADED, "w") as f:
        f.write(stamp)
    print(f"imported the export from {json.loads(stamp)['exportedAt']}")


if __name__ == "__main__":
    {"export": export, "import": import_}[sys.argv[1]]()
