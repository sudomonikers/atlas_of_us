//calls to models on bedrock: a fast model answering through a tool, and embeddings for the vector indexes
use aws_sdk_bedrockruntime::{error::DisplayErrorContext, primitives::Blob};
use serde_json::{Value, json};

use crate::BoxError;

pub const SMALL_MODEL: &str = "us.anthropic.claude-haiku-4-5-20251001-v1:0";
const EMBEDDING_MODEL: &str = "amazon.titan-embed-text-v2:0";
pub const EMBEDDING_DIMENSIONS: usize = 1024;

async fn invoke(client: &aws_sdk_bedrockruntime::Client, model: &str, body: Value) -> Result<Value, BoxError> {
    let output = client.invoke_model()
        .model_id(model)
        .content_type("application/json")
        .body(Blob::new(serde_json::to_vec(&body)?))
        .send().await
        .map_err(|e| DisplayErrorContext(e).to_string())?;
    Ok(serde_json::from_slice(output.body().as_ref())?)
}

//has the model answer by calling `tool`, whose input_schema is the shape of the answer, and returns that answer for the
//caller to deserialize, which checks its shape. The tool isn't strict: strict mode garbles short strings on Haiku 4.5.
//Temperature 0, so the same request gets the same answer
pub async fn answer(client: &aws_sdk_bedrockruntime::Client, model: &str, system: &str, tool: Value, content: String) -> Result<Value, BoxError> {
    let name = tool["name"].clone();
    let response = invoke(client, model, json!({
        "anthropic_version": "bedrock-2023-05-31",
        "max_tokens": 2048,
        "temperature": 0,
        "system": system,
        "tools": [tool],
        "tool_choice": {"type": "tool", "name": name},
        "messages": [{"role": "user", "content": content}],
    })).await?;
    let usage = &response["usage"];
    tracing::info!(
        model, input_tokens = usage["input_tokens"].as_u64(), output_tokens = usage["output_tokens"].as_u64(),
        stop_reason = response["stop_reason"].as_str(), "bedrock responded"
    );
    tokens(model, usage["input_tokens"].as_u64(), usage["output_tokens"].as_u64());
    if response["stop_reason"] == "max_tokens" {
        return Err("bedrock ran out of tokens".into());
    }
    Ok(response["content"].as_array()
        .and_then(|content| content.iter().find(|block| block["type"] == "tool_use"))
        .ok_or("bedrock didn't call its tool")?["input"].clone())
}

//a unit length embedding of `text`, for the vector indexes
pub async fn embed(client: &aws_sdk_bedrockruntime::Client, text: &str) -> Result<Vec<f64>, BoxError> {
    let response = invoke(client, EMBEDDING_MODEL, json!({"inputText": text, "dimensions": EMBEDDING_DIMENSIONS, "normalize": true})).await?;
    tokens(EMBEDDING_MODEL, response["inputTextTokenCount"].as_u64(), Some(0));
    let vector: Vec<f64> = serde_json::from_value(response["embedding"].clone())?;
    if vector.len() != EMBEDDING_DIMENSIONS {
        return Err(format!("expected a {EMBEDDING_DIMENSIONS} dimension embedding, got {}", vector.len()).into());
    }
    Ok(vector)
}

//the tokens a call used, as the BedrockInputTokens and BedrockOutputTokens metrics by model
pub fn tokens(model: &str, input: Option<u64>, output: Option<u64>) {
    crate::telemetry::metrics(&[("Model", model)], &[
        ("BedrockInputTokens", "Count", input.unwrap_or(0) as f64),
        ("BedrockOutputTokens", "Count", output.unwrap_or(0) as f64),
    ]);
}
