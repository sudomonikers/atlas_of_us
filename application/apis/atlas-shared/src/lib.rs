//code more than one of atlas-api, atlas-jobs and atlas-data-api run, so there is one copy of it. See
//documentation/architecture/ADRs/atlas_shared_crate.md
pub mod accounts;
pub mod auth;
pub mod bedrock;
pub mod events;
pub mod flags;
pub mod graph;
pub mod judge;
pub mod occupations;
pub mod resume;
pub mod skills;
pub mod social;
pub mod storage;
pub mod store;
pub mod stripe;
pub mod telemetry;
pub mod topics;

pub type BoxError = Box<dyn std::error::Error + Send + Sync>;
