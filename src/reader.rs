//! Asks the model on Workers AI what is on a photo.
use crate::bill::PROMPT;
use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::{Value, json};
use worker::{Env, Error, Result};

pub async fn read(env: &Env, photo: &[u8]) -> Result<String> {
    let input = json!({
        "messages": [{ "role": "user", "content": [
            { "type": "text", "text": PROMPT },
            { "type": "image_url", "image_url": { "url": format!("data:image/jpeg;base64,{}", STANDARD.encode(photo)) } },
        ] }],
        "max_tokens": 4000,
        "temperature": 0,
        "chat_template_kwargs": { "enable_thinking": false }, // thinking costs neurons and did not read better
    });
    let answer: Value = env.ai("AI")?.run(env.var("MODEL")?.to_string(), input).await?;
    let text = answer["choices"][0]["message"]["content"].as_str().or_else(|| answer["response"].as_str());
    text.map(str::to_string).ok_or_else(|| Error::RustError("the model gave no text".into()))
}
