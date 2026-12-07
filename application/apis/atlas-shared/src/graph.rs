//the graph: Neo4j through neo4rs, with a span for each query, so its time shows in the request's or job's trace as Neo4j
//(crate::telemetry, and documentation/architecture/ADRs/observability.md)
use neo4rs::{DetachedRowStream, Query, RunResult};
use tracing::{Instrument, Span, field::Empty};

#[derive(Clone)]
pub struct Graph(neo4rs::Graph);

impl Graph {
    pub fn new(uri: impl Into<String>, user: impl Into<String>, password: impl Into<String>) -> Result<Self, neo4rs::Error> {
        neo4rs::Graph::new(uri, user, password).map(Graph)
    }

    //runs a query and returns its rows
    pub async fn execute(&self, q: impl Into<Query>) -> Result<DetachedRowStream, neo4rs::Error> {
        let q = q.into();
        let span = span(&q);
        let rows = self.0.execute(q).instrument(span.clone()).await;
        span.record("error", rows.is_err());
        rows
    }

    //runs a query whose rows aren't needed
    pub async fn run(&self, q: impl Into<Query>) -> Result<RunResult, neo4rs::Error> {
        let q = q.into();
        let span = span(&q);
        let summary = self.0.run(q).instrument(span.clone()).await;
        span.record("error", summary.is_err());
        summary
    }
}

//the query's text on one line and cut short, without its parameters
fn span(q: &Query) -> Span {
    let statement: String = q.query().split_whitespace().collect::<Vec<_>>().join(" ").chars().take(300).collect();
    tracing::info_span!("Neo4j", statement, error = Empty)
}
