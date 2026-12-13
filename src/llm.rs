use crate::settings::{CatalogModel, Provider, settings_dir};
use reqwest::blocking::Client;
use serde_json::{Value, json};
use std::fs;
use std::io::{BufRead, BufReader};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

pub const DEFAULT_STE100_PROMPT: &str = include_str!("../STE100Prompt.md");

/// Loads the ASD-STE100 system prompt from `%APPDATA%/SimpleMD/STE100Prompt.md` if present,
/// otherwise uses the prompt embedded at compile time.
pub fn load_ste100_prompt() -> String {
    let override_path = settings_dir().join("STE100Prompt.md");
    if let Ok(text) = fs::read_to_string(override_path) {
        let trimmed = text.trim();
        if !trimmed.is_empty() {
            return text;
        }
    }
    DEFAULT_STE100_PROMPT.to_string()
}

#[derive(Clone, Debug)]
pub enum StreamEvent {
    Delta(String),
    Done,
    Cancelled,
    Error(String),
}

fn build_http_client(timeout_secs: u64) -> Result<Client, String> {
    Client::builder()
        .timeout(Duration::from_secs(timeout_secs))
        .connect_timeout(Duration::from_secs(20))
        .build()
        .map_err(|e| format!("Failed to create HTTP client: {e}"))
}

/// Fetches available models from the provider API.
pub fn fetch_provider_models(provider: Provider, api_key: &str) -> Result<Vec<CatalogModel>, String> {
    let client = build_http_client(30)?;
    match provider {
        Provider::OpenRouter => fetch_openrouter_models(&client, api_key),
        Provider::OpenAi => fetch_openai_models(&client, api_key),
        Provider::Claude => fetch_claude_models(&client, api_key),
        Provider::Gemini => fetch_gemini_models(&client, api_key),
    }
}

fn fetch_openrouter_models(client: &Client, api_key: &str) -> Result<Vec<CatalogModel>, String> {
    let mut req = client.get("https://openrouter.ai/api/v1/models");
    let key = api_key.trim();
    if !key.is_empty() {
        req = req.header("Authorization", format!("Bearer {key}"));
    }
    let resp = req
        .send()
        .map_err(|e| format!("OpenRouter models request failed: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("OpenRouter returned HTTP {}", resp.status()));
    }
    let body: Value = resp
        .json()
        .map_err(|e| format!("Invalid OpenRouter models JSON: {e}"))?;

    let mut models = Vec::new();
    if let Some(arr) = body.get("data").and_then(Value::as_array) {
        for item in arr {
            let Some(id) = item.get("id").and_then(Value::as_str) else {
                continue;
            };
            let family = id.split('/').next().unwrap_or("other").to_string();
            let raw_name = item
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or(id)
                .trim();
            // Strip redundant "Family: " prefix if OpenRouter included it
            let label = raw_name
                .split_once(": ")
                .map(|(_, rest)| rest.trim())
                .unwrap_or(raw_name)
                .to_string();
            models.push(CatalogModel {
                id: id.to_string(),
                label,
                family,
            });
        }
    }
    models.sort_by(|a, b| a.family.cmp(&b.family).then(a.label.cmp(&b.label)));
    if models.is_empty() {
        return Err("OpenRouter returned an empty model list".to_string());
    }
    Ok(models)
}

fn fetch_openai_models(client: &Client, api_key: &str) -> Result<Vec<CatalogModel>, String> {
    let key = api_key.trim();
    if key.is_empty() {
        return Err("Enter an OpenAI API key first to refresh models".to_string());
    }
    let resp = client
        .get("https://api.openai.com/v1/models")
        .header("Authorization", format!("Bearer {key}"))
        .send()
        .map_err(|e| format!("OpenAI models request failed: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("OpenAI returned HTTP {}", resp.status()));
    }
    let body: Value = resp
        .json()
        .map_err(|e| format!("Invalid OpenAI JSON: {e}"))?;
    let mut models = Vec::new();
    if let Some(arr) = body.get("data").and_then(Value::as_array) {
        for item in arr {
            let Some(id) = item.get("id").and_then(Value::as_str) else {
                continue;
            };
            if id.starts_with("gpt-")
                || id.starts_with("o1")
                || id.starts_with("o3")
                || id.starts_with("o4")
                || id.starts_with("chatgpt-")
            {
                models.push(CatalogModel {
                    id: id.to_string(),
                    label: id.to_string(),
                    family: "openai".to_string(),
                });
            }
        }
    }
    models.sort_by(|a, b| a.id.cmp(&b.id));
    if models.is_empty() {
        return Err("No chat models returned by OpenAI".to_string());
    }
    Ok(models)
}

fn fetch_claude_models(client: &Client, api_key: &str) -> Result<Vec<CatalogModel>, String> {
    let key = api_key.trim();
    if key.is_empty() {
        return Err("Enter a Claude API key first to refresh models".to_string());
    }
    let resp = client
        .get("https://api.anthropic.com/v1/models")
        .header("x-api-key", key)
        .header("anthropic-version", "2023-06-01")
        .send()
        .map_err(|e| format!("Claude models request failed: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("Claude returned HTTP {}", resp.status()));
    }
    let body: Value = resp
        .json()
        .map_err(|e| format!("Invalid Claude JSON: {e}"))?;
    let mut models = Vec::new();
    if let Some(arr) = body.get("data").and_then(Value::as_array) {
        for item in arr {
            let Some(id) = item.get("id").and_then(Value::as_str) else {
                continue;
            };
            let label = item
                .get("display_name")
                .and_then(Value::as_str)
                .unwrap_or(id)
                .to_string();
            models.push(CatalogModel {
                id: id.to_string(),
                label,
                family: "anthropic".to_string(),
            });
        }
    }
    if models.is_empty() {
        return Err("Claude returned an empty model list".to_string());
    }
    Ok(models)
}

fn fetch_gemini_models(client: &Client, api_key: &str) -> Result<Vec<CatalogModel>, String> {
    let key = api_key.trim();
    if key.is_empty() {
        return Err("Enter a Gemini API key first to refresh models".to_string());
    }
    let resp = client
        .get("https://generativelanguage.googleapis.com/v1beta/models")
        .header("x-goog-api-key", key)
        .send()
        .map_err(|e| format!("Gemini models request failed: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("Gemini returned HTTP {}", resp.status()));
    }
    let body: Value = resp
        .json()
        .map_err(|e| format!("Invalid Gemini JSON: {e}"))?;
    let mut models = Vec::new();
    if let Some(arr) = body.get("models").and_then(Value::as_array) {
        for item in arr {
            let supports_generate = item
                .get("supportedGenerationMethods")
                .and_then(Value::as_array)
                .is_some_and(|m| m.iter().any(|v| v.as_str() == Some("generateContent")));
            if !supports_generate {
                continue;
            }
            let Some(full_name) = item.get("name").and_then(Value::as_str) else {
                continue;
            };
            let id = full_name.strip_prefix("models/").unwrap_or(full_name);
            if !id.starts_with("gemini-") {
                continue;
            }
            let label = item
                .get("displayName")
                .and_then(Value::as_str)
                .unwrap_or(id)
                .to_string();
            models.push(CatalogModel {
                id: id.to_string(),
                label,
                family: "google".to_string(),
            });
        }
    }
    if models.is_empty() {
        return Err("No Gemini generation models returned".to_string());
    }
    Ok(models)
}

/// Starts a background thread that streams the ASD-STE100 rewrite over `async_channel`.
pub fn start_ste100_stream(
    provider: Provider,
    api_key: String,
    model: String,
    document_markdown: String,
    cancel: Arc<AtomicBool>,
) -> async_channel::Receiver<StreamEvent> {
    let (tx, rx) = async_channel::unbounded();
    let system_prompt = load_ste100_prompt();

    std::thread::spawn(move || {
        let res = run_stream_blocking(
            provider,
            &api_key,
            &model,
            &system_prompt,
            &document_markdown,
            &cancel,
            &tx,
        );
        match res {
            Ok(true) => {
                let _ = tx.send_blocking(StreamEvent::Cancelled);
            }
            Ok(false) => {
                let _ = tx.send_blocking(StreamEvent::Done);
            }
            Err(err) => {
                if cancel.load(Ordering::Relaxed) {
                    let _ = tx.send_blocking(StreamEvent::Cancelled);
                } else {
                    let _ = tx.send_blocking(StreamEvent::Error(err));
                }
            }
        }
    });

    rx
}

fn run_stream_blocking(
    provider: Provider,
    api_key: &str,
    model: &str,
    system_prompt: &str,
    document: &str,
    cancel: &AtomicBool,
    tx: &async_channel::Sender<StreamEvent>,
) -> Result<bool, String> {
    let key = api_key.trim();
    if key.is_empty() {
        return Err(format!("No API key configured for {}", provider.display_name()));
    }
    let model = model.trim();
    if model.is_empty() {
        return Err(format!("No model selected for {}", provider.display_name()));
    }

    let client = build_http_client(180)?;
    let body = build_request_body(provider, model, system_prompt, document);

    let req = match provider {
        Provider::OpenRouter => client
            .post("https://openrouter.ai/api/v1/chat/completions")
            .header("Authorization", format!("Bearer {key}"))
            .header("HTTP-Referer", "https://github.com/SoulFireMage/SimpleMD")
            .header("X-Title", "SimpleMD")
            .json(&body),
        Provider::OpenAi => client
            .post("https://api.openai.com/v1/chat/completions")
            .header("Authorization", format!("Bearer {key}"))
            .json(&body),
        Provider::Claude => client
            .post("https://api.anthropic.com/v1/messages")
            .header("x-api-key", key)
            .header("anthropic-version", "2023-06-01")
            .json(&body),
        Provider::Gemini => {
            let url = format!(
                "https://generativelanguage.googleapis.com/v1beta/models/{model}:streamGenerateContent?alt=sse"
            );
            client
                .post(url)
                .header("x-goog-api-key", key)
                .json(&body)
        }
    };

    if cancel.load(Ordering::Relaxed) {
        return Ok(true);
    }

    let resp = req
        .send()
        .map_err(|e| format!("{} request failed: {e}", provider.display_name()))?;

    let status = resp.status();
    if !status.is_success() {
        let err_body = resp.text().unwrap_or_default();
        return Err(format_http_error(provider, status.as_u16(), &err_body));
    }

    let mut reader = BufReader::new(resp);
    let mut line = String::new();
    let mut got_any_delta = false;

    loop {
        if cancel.load(Ordering::Relaxed) {
            return Ok(true);
        }
        line.clear();
        let bytes_read = reader
            .read_line(&mut line)
            .map_err(|e| format!("Stream read error: {e}"))?;
        if bytes_read == 0 {
            break;
        }
        let trimmed = line.trim();
        let Some(data) = trimmed.strip_prefix("data:") else {
            continue;
        };
        let payload = data.trim();
        if payload.is_empty() || payload == "[DONE]" {
            continue;
        }

        if let Some(delta) = extract_sse_delta(provider, payload)?
            && !delta.is_empty()
        {
            got_any_delta = true;
            if tx.send_blocking(StreamEvent::Delta(delta)).is_err() {
                return Ok(true);
            }
        }
    }

    if !got_any_delta {
        return Err(format!(
            "{} returned an empty response. Check the selected model ({model}).",
            provider.display_name()
        ));
    }

    Ok(false)
}

pub fn build_request_body(
    provider: Provider,
    model: &str,
    system_prompt: &str,
    document: &str,
) -> Value {
    match provider {
        Provider::OpenRouter | Provider::OpenAi => json!({
            "model": model,
            "stream": true,
            "messages": [
                { "role": "system", "content": system_prompt },
                { "role": "user", "content": document }
            ]
        }),
        Provider::Claude => json!({
            "model": model,
            "max_tokens": 16384,
            "stream": true,
            "system": system_prompt,
            "messages": [
                { "role": "user", "content": document }
            ]
        }),
        Provider::Gemini => json!({
            "system_instruction": {
                "parts": [{ "text": system_prompt }]
            },
            "contents": [
                {
                    "role": "user",
                    "parts": [{ "text": document }]
                }
            ],
            "generationConfig": {
                "maxOutputTokens": 16384
            }
        }),
    }
}

pub fn extract_sse_delta(provider: Provider, json_payload: &str) -> Result<Option<String>, String> {
    let val: Value = match serde_json::from_str(json_payload) {
        Ok(v) => v,
        Err(_) => return Ok(None),
    };

    // Surface mid-stream error payloads cleanly
    if let Some(err_msg) = val
        .get("error")
        .and_then(|e| e.get("message").and_then(Value::as_str).or_else(|| e.as_str()))
    {
        return Err(format!("{} error: {err_msg}", provider.display_name()));
    }

    match provider {
        Provider::OpenRouter | Provider::OpenAi => {
            let text = val
                .pointer("/choices/0/delta/content")
                .and_then(Value::as_str)
                .map(str::to_string);
            Ok(text)
        }
        Provider::Claude => {
            if val.get("type").and_then(Value::as_str) == Some("content_block_delta") {
                let text = val
                    .pointer("/delta/text")
                    .and_then(Value::as_str)
                    .map(str::to_string);
                return Ok(text);
            }
            Ok(None)
        }
        Provider::Gemini => {
            let Some(parts) = val
                .pointer("/candidates/0/content/parts")
                .and_then(Value::as_array)
            else {
                return Ok(None);
            };
            let mut combined = String::new();
            for p in parts {
                if let Some(t) = p.get("text").and_then(Value::as_str) {
                    combined.push_str(t);
                }
            }
            if combined.is_empty() {
                Ok(None)
            } else {
                Ok(Some(combined))
            }
        }
    }
}

/// Defensively strips a wrapping ```markdown ... ``` fence if a model ignored the output contract.
pub fn strip_outer_markdown_fence(text: &str) -> String {
    let trimmed = text.trim();
    if !trimmed.starts_with("```") {
        return trimmed.to_string();
    }
    let Some(first_nl) = trimmed.find('\n') else {
        return trimmed.to_string();
    };
    let header = trimmed[3..first_nl].trim().to_ascii_lowercase();
    let is_md_fence = header.is_empty() || header == "markdown" || header == "md";
    if !is_md_fence {
        return trimmed.to_string();
    }
    let rest = &trimmed[first_nl + 1..];
    if let Some(stripped) = rest.strip_suffix("```") {
        // Ensure we don't strip when the fence was only an inner code block
        let inner = stripped.trim_end_matches('\n');
        return inner.to_string();
    }
    trimmed.to_string()
}

fn format_http_error(provider: Provider, code: u16, body: &str) -> String {
    let detail = serde_json::from_str::<Value>(body)
        .ok()
        .and_then(|v| {
            v.pointer("/error/message")
                .and_then(Value::as_str)
                .or_else(|| v.get("message").and_then(Value::as_str))
                .map(str::to_string)
        })
        .unwrap_or_else(|| body.chars().take(220).collect());

    let hint = match code {
        401 | 403 => "Check your API key in Settings.",
        429 => "Rate limit or quota exceeded.",
        404 => "Model not found — verify the selected model in Settings.",
        _ => "",
    };

    if hint.is_empty() {
        format!("{} HTTP {code}: {detail}", provider.display_name())
    } else if detail.is_empty() {
        format!("{} HTTP {code}: {hint}", provider.display_name())
    } else {
        format!("{} HTTP {code}: {hint} ({detail})", provider.display_name())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_valid_bodies_for_all_four_providers() {
        let or_body = build_request_body(Provider::OpenRouter, "openai/gpt-4.1", "sys", "doc");
        assert_eq!(or_body["stream"], true);
        assert_eq!(or_body["messages"][0]["role"], "system");

        let claude_body = build_request_body(Provider::Claude, "claude-sonnet-4-5", "sys", "doc");
        assert_eq!(claude_body["system"], "sys");
        assert_eq!(claude_body["max_tokens"], 16384);

        let gemini_body = build_request_body(Provider::Gemini, "gemini-2.5-flash", "sys", "doc");
        assert_eq!(gemini_body["system_instruction"]["parts"][0]["text"], "sys");
        assert_eq!(gemini_body["contents"][0]["parts"][0]["text"], "doc");
    }

    #[test]
    fn parses_sse_deltas_for_all_providers() {
        let oa = r#"{"choices":[{"delta":{"content":"Hello "}}]}"#;
        assert_eq!(
            extract_sse_delta(Provider::OpenAi, oa).unwrap().as_deref(),
            Some("Hello ")
        );
        assert_eq!(
            extract_sse_delta(Provider::OpenRouter, oa).unwrap().as_deref(),
            Some("Hello ")
        );

        let claude = r#"{"type":"content_block_delta","delta":{"type":"text_delta","text":"World"}}"#;
        assert_eq!(
            extract_sse_delta(Provider::Claude, claude).unwrap().as_deref(),
            Some("World")
        );

        let gemini = r#"{"candidates":[{"content":{"parts":[{"text":"STE text"}]}}]}"#;
        assert_eq!(
            extract_sse_delta(Provider::Gemini, gemini).unwrap().as_deref(),
            Some("STE text")
        );
    }

    #[test]
    fn strips_accidental_outer_markdown_fence() {
        let fenced = "```markdown\n# Title\n\nBody.\n```";
        assert_eq!(strip_outer_markdown_fence(fenced), "# Title\n\nBody.");

        let normal = "# Title\n\n```rust\nfn main() {}\n```";
        assert_eq!(strip_outer_markdown_fence(normal), normal);
    }
}
