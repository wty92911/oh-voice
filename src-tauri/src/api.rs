use crate::config::AppConfig;
use base64::{engine::general_purpose, Engine as _};
use serde_json::json;
use std::path::Path;

pub async fn transcribe_audio(
    config: &AppConfig,
    file_path: &Path,
) -> Result<String, anyhow::Error> {
    let client = reqwest::Client::new();

    let file_bytes = tokio::fs::read(file_path).await?;
    let raw_size_kb = file_bytes.len() as f64 / 1024.0;
    
    let base64_str = general_purpose::STANDARD.encode(&file_bytes);
    let base64_size_kb = base64_str.len() as f64 / 1024.0;
    
    println!(
        "Audio payload: {:.1} KB raw -> {:.1} KB base64",
        raw_size_kb, base64_size_kb
    );
    
    let data_uri = format!("data:audio/wav;base64,{}", base64_str);

    let payload = json!({
        "model": config.asr_model,
        "messages": [
            // {
            //     "role": "system",
            //     "content": "You are an automatic speech recognition engine. Please transcribe the following audio verbatim. Output ONLY the text content. Do not add any conversational filler, greeting, or explanation."
            // },
            {
                "role": "user",
                "content": [
                    {
                        "type": "input_audio",
                        "input_audio": {
                            "data": data_uri
                        }
                    }
                ]
            }
        ]
    });

    let res = client
        .post(&config.asr_api_url)
        .header("Authorization", format!("Bearer {}", config.asr_api_key))
        .json(&payload)
        .send()
        .await?;

    if !res.status().is_success() {
        let error_text = res.text().await?;
        return Err(anyhow::anyhow!("ASR API Error: {}", error_text));
    }

    let json: serde_json::Value = res.json().await?;

    let text = json["choices"][0]["message"]["content"]
        .as_str()
        .ok_or_else(|| anyhow::anyhow!("Invalid ASR response format"))?;
    println!("ASR result: {}", text);
    Ok(text.to_string())
}

pub async fn refine_text(config: &AppConfig, text: &str) -> Result<String, anyhow::Error> {
    let client = reqwest::Client::new();

    let messages = json!([
        {"role": "system", "content": config.system_prompt},
        {"role": "user", "content": "那个，我想去，我想去吃饭。"},
        {"role": "assistant", "content": "{\"text\": \"我想去吃饭。\"}"},
        {"role": "user", "content": "把这个，这个文件删了，啊不对是移动。"},
        {"role": "assistant", "content": "{\"text\": \"把这个文件移动。\"}"},
        {"role": "user", "content": "嗯。"},
        {"role": "assistant", "content": "{\"text\": \"\"}"},
        {"role": "user", "content": "啊，那个，嗯..."},
        {"role": "assistant", "content": "{\"text\": \"\"}"},
        {"role": "user", "content": text}
    ]);

    let payload = json!({
        "model": config.llm_model,
        "temperature": 0.0,
        "messages": messages
    });

    let res = client
        .post(&config.llm_api_url)
        .header("Authorization", format!("Bearer {}", config.llm_api_key))
        .json(&payload)
        .send()
        .await?;

    if !res.status().is_success() {
        let error_text = res.text().await?;
        return Err(anyhow::anyhow!("LLM API Error: {}", error_text));
    }

    let json: serde_json::Value = res.json().await?;
    let content = json["choices"][0]["message"]["content"]
        .as_str()
        .ok_or_else(|| anyhow::anyhow!("Invalid LLM response format"))?;
    println!("LLM raw response: {}", content);
    
    let parsed: serde_json::Value = serde_json::from_str(content)
        .unwrap_or_else(|_| json!({"text": content.trim()}));
    
    let refined_text = parsed["text"]
        .as_str()
        .unwrap_or(content.trim())
        .to_string();
    
    println!("LLM refined: \"{}\"", refined_text);
    
    Ok(refined_text)
}
