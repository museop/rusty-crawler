use anyhow::Result;
use reqwest::Client;
use scraper::{Html, Selector};
use serde::{Serialize, Deserialize}; // 직렬화 도구
use std::collections::{HashSet, VecDeque};
use tokio::fs::OpenOptions;
use tokio::io::AsyncWriteExt; // 비동기 파일 쓰기
use tokio::sync::mpsc;
use url::Url;

// robots.rs 모듈 사용
mod robots;
use robots::RobotsService;

const MAX_CONCURRENT_REQUESTS: usize = 20;
const MAX_PAGES_TO_CRAWL: usize = 50;
const USER_AGENT: &str = "RustyCrawler/1.0";
const OUTPUT_FILE: &str = "crawled_data.jsonl"; // 저장할 파일명

// 🔥 [1] 저장할 데이터 구조체 정의 (Serialize 필수)
#[derive(Debug, Serialize, Clone)]
struct PageData {
    url: String,
    title: String,
    description: String,
    found_links_count: usize,
}

// 스레드 간 통신 메시지
#[derive(Debug)]
struct CrawlResult {
    original_url: String,
    found_links: Vec<String>,
    data: Option<PageData>, // 실패하면 None일 수 있음
}

#[tokio::main]
async fn main() -> Result<()> {
    // 파일 초기화 (기존 파일이 있으면 비움)
    tokio::fs::write(OUTPUT_FILE, "").await?;

    let start_url = "https://www.rust-lang.org";
    let mut visited = HashSet::new();
    let mut queue = VecDeque::new();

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

    println!("🚀 데이터 수집 크롤러 시작: {}", start_url);

    // 파일 핸들 열기 (Append 모드)
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(OUTPUT_FILE)
        .await?;

    loop {
        while !queue.is_empty()
            && active_tasks < MAX_CONCURRENT_REQUESTS
            && (pages_crawled + active_tasks) < MAX_PAGES_TO_CRAWL
        {
            let url = queue.pop_front().unwrap();

            // Robots.txt 검사
            if !robots_service.is_allowed(&url).await {
                // println!("⛔ Disallowed: {}", url); // 너무 시끄러우면 주석 처리
                continue;
            }

            let client_clone = client.clone();
            let tx_clone = tx.clone();
            active_tasks += 1;

            tokio::spawn(async move {
                // 🔥 [2] fetch_links 대신 process_page 호출
                let result = process_page(&client_clone, &url).await;

                let (links, data) = match result {
                    Ok((l, d)) => (l, Some(d)),
                    Err(_) => (Vec::new(), None),
                };

                let _ = tx_clone.send(CrawlResult {
                    original_url: url,
                    found_links: links,
                    data,
                }).await;
            });
        }

        if active_tasks == 0 {
            println!("🛑 모든 작업 완료.");
            break;
        }

        if let Some(result) = rx.recv().await {
            active_tasks -= 1;

            // 데이터 수집 성공 시에만 카운트 증가 및 저장
            if let Some(data) = result.data {
                pages_crawled += 1;
                println!("✅ [{}/{}] Saved: {} ({})",
                         pages_crawled, MAX_PAGES_TO_CRAWL, data.title, data.url);

                // 🔥 [3] 파일에 JSON 포맷으로 저장 (Main Thread가 담당)
                // serde_json으로 구조체를 JSON 문자열로 변환
                if let Ok(json_line) = serde_json::to_string(&data) {
                    // 파일 쓰기 (비동기) + 줄바꿈
                    if let Err(e) = file.write_all(format!("{}\n", json_line).as_bytes()).await {
                        eprintln!("❌ 파일 저장 실패: {}", e);
                    }
                }

                if pages_crawled >= MAX_PAGES_TO_CRAWL { continue; }

                // 링크 처리 (BFS)
                let base_url = match Url::parse(&result.original_url) {
                    Ok(u) => u,
                    Err(_) => continue,
                };

                for link in result.found_links {
                    if let Ok(abs_url) = base_url.join(&link) {
                        let url_string = abs_url.to_string();
                        // 도메인 제한 + 중복 방지
                        if abs_url.domain() == base_url.domain() && !visited.contains(&url_string) {
                            visited.insert(url_string.clone());
                            queue.push_back(url_string);
                        }
                    }
                }
            }
        }
    }
    println!("🎉 크롤링 종료! 결과 파일: {}", OUTPUT_FILE);
    Ok(())
}

// 페이지를 다운로드하고, 데이터(Title, Desc)와 링크를 추출하는 함수
async fn process_page(client: &Client, url: &str) -> Result<(Vec<String>, PageData)> {
    let res = client.get(url).send().await?;
    let html = res.text().await?;
    let document = Html::parse_document(&html);

    // 1. Title 추출
    let title_selector = Selector::parse("title").unwrap();
    let title = document
        .select(&title_selector)
        .next()
        .map(|element| element.text().collect::<String>())
        .unwrap_or_else(|| "No Title".to_string());

    // 2. Meta Description 추출
    let meta_selector = Selector::parse("meta[name='description']").unwrap();
    let description = document
        .select(&meta_selector)
        .next()
        .and_then(|element| element.value().attr("content"))
        .unwrap_or("")
        .to_string();

    // 3. 링크 추출
    let link_selector = Selector::parse("a").unwrap();
    let mut links = Vec::new();
    for element in document.select(&link_selector) {
        if let Some(href) = element.value().attr("href") {
            if !href.is_empty() && !href.starts_with('#') {
                links.push(href.to_string());
            }
        }
    }

    // 4. 데이터 구조체 생성
    let page_data = PageData {
        url: url.to_string(),
        title: title.trim().to_string(), // 앞뒤 공백 제거
        description,
        found_links_count: links.len(),
    };

    Ok((links, page_data))
}