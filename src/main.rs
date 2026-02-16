mod config;
mod crawler;
mod extractor;
mod models;
mod robots;
mod storage;

use anyhow::Result;
use config::CrawlConfig;
use crawler::Crawler;
use reqwest::Client;
use robots::RobotsService;
use storage::StorageManager;
use std::sync::Arc;

#[tokio::main]
async fn main() -> Result<()> {
    // 1. 설정 로드
    let config = CrawlConfig::default();

    // 2. 공용 자원 초기화
    let client = Client::builder()
        .user_agent(&config.user_agent)
        .timeout(std::time::Duration::from_secs(10))
        .build()?;

    let robots_service = RobotsService::new(client.clone(), config.user_agent.clone());
    let storage = Arc::new(StorageManager::new(config.output_file.clone(), config.state_file.clone()));

    // 3. 크롤러 생성 및 실행
    let crawler = Crawler::new(config, client, robots_service, storage);

    crawler.run().await?;

    Ok(())
}