// src/main.rs

use anyhow::Result;
use reqwest::Client;
use scraper::{Html, Selector};
use std::collections::{HashSet, VecDeque};
use tokio::sync::mpsc;
use url::Url;

// 🔥 모듈 불러오기 (robots.rs 파일을 찾음)
mod robots;
use robots::RobotsService;

const MAX_CONCURRENT_REQUESTS: usize = 20;
const MAX_PAGES_TO_CRAWL: usize = 50;
const USER_AGENT: &str = "RustyCrawler/1.0";

#[derive(Debug)]
struct CrawlResult {
    original_url: String,
    found_links: Vec<String>,
}

#[tokio::main]
async fn main() -> Result<()> {
    let start_url = "https://www.rust-lang.org";
    let mut visited = HashSet::new();
    let mut queue = VecDeque::new();

    // HTTP Client 생성
    let client = Client::builder()
        .user_agent(USER_AGENT)
        .timeout(std::time::Duration::from_secs(10))
        .build()?;

    let robots_service = RobotsService::new(client.clone(), USER_AGENT.to_string());

    let (tx, mut rx) = mpsc::channel::<CrawlResult>(32);

    queue.push_back(start_url.to_string());
    visited.insert(start_url.to_string());

    let mut active_tasks = 0;
    let mut pages_crawled = 0;

    println!("🚀 Robots.txt 준수 크롤러 시작: {}", start_url);

    loop {
        while !queue.is_empty()
            && active_tasks < MAX_CONCURRENT_REQUESTS
            && (pages_crawled + active_tasks) < MAX_PAGES_TO_CRAWL
        {
            let url = queue.pop_front().unwrap();

            // 🔥 Robots.txt 검사
            if !robots_service.is_allowed(&url).await {
                println!("⛔ Disallowed by robots.txt: {}", url);
                continue;
            }

            let client_clone = client.clone();
            let tx_clone = tx.clone();

            active_tasks += 1;

            tokio::spawn(async move {
                let links = fetch_links(&client_clone, &url).await.unwrap_or_default();
                let _ = tx_clone.send(CrawlResult {
                    original_url: url,
                    found_links: links,
                }).await;
            });
        }

        if active_tasks == 0 {
            println!("🛑 모든 작업 완료.");
            break;
        }

        if let Some(result) = rx.recv().await {
            active_tasks -= 1;
            pages_crawled += 1;

            println!("✅ [{}/{}] Finished: {} (Found {})",
                     pages_crawled, MAX_PAGES_TO_CRAWL, result.original_url, result.found_links.len());

            if pages_crawled >= MAX_PAGES_TO_CRAWL { continue; }

            let base_url = match Url::parse(&result.original_url) {
                Ok(u) => u,
                Err(_) => continue,
            };

            for link in result.found_links {
                if let Ok(abs_url) = base_url.join(&link) {
                    let url_string = abs_url.to_string();
                    if abs_url.domain() == base_url.domain() && !visited.contains(&url_string) {
                        visited.insert(url_string.clone());
                        queue.push_back(url_string);
                    }
                }
            }
        }
    }
    Ok(())
}

async fn fetch_links(client: &Client, url: &str) -> Result<Vec<String>> {
    let res = client.get(url).send().await?;
    if !res.status().is_success() { return Ok(Vec::new()); }

    let html = res.text().await?;
    let document = Html::parse_document(&html);
    let selector = Selector::parse("a").unwrap();

    let mut links = Vec::new();
    for element in document.select(&selector) {
        if let Some(href) = element.value().attr("href") {
            if !href.is_empty() && !href.starts_with('#') {
                links.push(href.to_string());
            }
        }
    }
    Ok(links)
}