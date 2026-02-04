use serde::Deserialize;
use std::fs;
use std::path::Path;

#[derive(Deserialize, Debug, Clone)]
pub struct AppConfig {
    pub asr_api_url: String,
    pub asr_api_key: String,
    pub asr_model: String,
    pub llm_api_url: String,
    pub llm_api_key: String,
    pub llm_model: String,
    pub system_prompt: String,
}

impl AppConfig {
    pub fn load() -> Result<Self, anyhow::Error> {
        let path = Path::new("config.json");
        if !path.exists() {
            return Err(anyhow::anyhow!("config.json not found"));
        }
        let content = fs::read_to_string(path)?;
        let config: AppConfig = serde_json::from_str(&content)?;
        Ok(config)
    }
}
