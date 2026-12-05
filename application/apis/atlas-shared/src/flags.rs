//Switches the whole Atlas reads, each an item in the atlas-flags table by its name, there while it's on
use aws_sdk_dynamodb::Client;

use crate::{BoxError, store::{self, FLAGS, error, now, s}};

//on while Bedrock turns calls away because the budget cutoff is on (infrastructure/budget.tf). atlas-jobs turns it on
//when a call is refused and off when one gets through, and the app tells people their writing is waiting
pub const BEDROCK_CUTOFF: &str = "bedrockCutoff";

pub async fn is_on(db: &Client, name: &str) -> Result<bool, BoxError> {
    Ok(store::get(db, FLAGS, &[("name", s(name))]).await?.is_some())
}

pub async fn set(db: &Client, name: &str, on: bool) -> Result<(), BoxError> {
    match on {
        true => db.put_item().table_name(FLAGS).item("name", s(name)).item("since", s(now())).send().await.map(|_| ()).map_err(error),
        false => db.delete_item().table_name(FLAGS).key("name", s(name)).send().await.map(|_| ()).map_err(error),
    }
}
