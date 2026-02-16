use crate::models::{CrawlerState, PageData};
use anyhow::Result;
use tokio::fs::{self, OpenOptions};
use tokio::io::AsyncWriteExt;

pub struct StorageManager {
    output_file: String,
    state_file: String,
}

impl StorageManager {
    pub fn new(output_file: String, state_file: String) -> Self {
        Self { output_file, state_file }
    }

    pub async fn clear_output_file(&self) -> Result<()> {
        fs::write(&self.output_file, "").await?;
        Ok(())
    }

    pub async fn append_data(&self, data: &PageData) -> Result<()> {
        let mut file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.output_file)
            .await?;

        let json = serde_json::to_string(data)?;
        file.write_all(format!("{}\n", json).as_bytes()).await?;
        Ok(())
    }

    pub async fn save_state(&self, state: &CrawlerState) -> Result<()> {
        let json = serde_json::to_string(state)?;
        fs::write(&self.state_file, json).await?;
        Ok(())
    }

    pub async fn load_state(&self) -> Result<CrawlerState> {
        let content = fs::read_to_string(&self.state_file).await?;
        let state: CrawlerState = serde_json::from_str(&content)?;
        Ok(state)
    }

    pub async fn remove_state_file(&self) -> Result<()> {
        let _ = fs::remove_file(&self.state_file).await;
        Ok(())
    }
}