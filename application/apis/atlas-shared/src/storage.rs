//the evidence bucket, where files people give as evidence go. It's S3 in us-east-1, or, when EVIDENCE_S3_URL is set,
//the S3-compatible store at that address (MinIO on a laptop), signed in with EVIDENCE_S3_KEY and EVIDENCE_S3_SECRET
use std::env;

use aws_sdk_s3::config::{Credentials, Region};

pub async fn evidence_s3() -> aws_sdk_s3::Client {
    let config = aws_config::defaults(aws_config::BehaviorVersion::latest()).region(Region::new("us-east-1")).load().await;
    let Ok(url) = env::var("EVIDENCE_S3_URL") else {
        return aws_sdk_s3::Client::new(&config);
    };
    let credentials = Credentials::new(
        env::var("EVIDENCE_S3_KEY").unwrap_or_default(),
        env::var("EVIDENCE_S3_SECRET").unwrap_or_default(),
        None,
        None,
        "evidence-s3",
    );
    let s3 = aws_sdk_s3::config::Builder::from(&config)
        .endpoint_url(url)
        .force_path_style(true)
        .credentials_provider(credentials)
        .build();
    aws_sdk_s3::Client::from_conf(s3)
}
