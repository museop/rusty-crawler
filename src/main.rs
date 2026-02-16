use anyhow::Result;
use reqwest::Client;
use scraper::{Html, Selector};
use serde::{Deserialize, Serialize};
use std::collections::{HashSet, VecDeque};
use tokio::fs::{self, OpenOptions};
use tokio::io::AsyncWriteExt;
use tokio::sync::mpsc;
use url::Url;

mod robots;
use robots::RobotsService;

const MAX_CONCURRENT_REQUESTS: usize = 20;
const MAX_PAGES_TO_CRAWL: usize = 100;
const USER_AGENT: &str = "RustyCrawler/1.0";
const OUTPUT_FILE: &str = "crawled_data.jsonl"; // 수집 데이터
const STATE_FILE: &str = "crawler_state.json";    // 상태 저장 파일 (체크포인트)
const SAVE_INTERVAL: usize = 10;                  // 10개 수집할 때마다 자동 저장

// 🔥 [1] 상태 저장을 위한 구조체 (Serialize/Deserialize 필수)
#[derive(Serialize, Deserialize, Debug)]
struct CrawlerState {
    visited: HashSet<String>,
    queue: VecDeque<String>,
    pages_crawled: usize,
}

#[derive(Debug, Serialize, Clone)]
struct PageData {
    url: String,
    title: String,
    description: String,
}

#[derive(Debug)]
struct CrawlResult {
    original_url: String,
    found_links: Vec<String>,
    data: Option<PageData>,
}

#[tokio::main]
async fn main() -> Result<()> {
    // 1. 상태 복구 시도 (이어하기)
    let (mut visited, mut queue, mut pages_crawled) = match load_state().await {
        Ok(state) => {
            println!("🔄 저장된 상태를 불러왔습니다. (진행률: {})", state.pages_crawled);
            (state.visited, state.queue, state.pages_crawled)
        }
        Err(_) => {
            println!("🚀 새로운 크롤링을 시작합니다.");
            // 초기화
            let start_url = "https://www.rust-lang.org";
            let mut v = HashSet::new();
            let mut q = VecDeque::new();

            // 데이터 파일 초기화 (새로 시작할 때만)
            fs::write(OUTPUT_FILE, "").await?;

            v.insert(start_url.to_string());
            q.push_back(start_url.to_string());
            (v, q, 0)
        }
    };

    let client = Client::builder()
        .user_agent(USER_AGENT)
        .timeout(std::time::Duration::from_secs(10))
        .build()?;

    let robots_service = RobotsService::new(client.clone(), USER_AGENT.to_string());
    let (tx, mut rx) = mpsc::channel::<CrawlResult>(32);

    // 데이터 저장용 파일 핸들 (Append 모드)
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(OUTPUT_FILE)
        .await?;

    let mut active_tasks = 0;

    println!("▶ 크롤러 가동! (목표: {} 페이지)", MAX_PAGES_TO_CRAWL);

    // --- Main Loop ---
    loop {
        // [A] 작업 할당 (Spawn)
        while !queue.is_empty()
            && active_tasks < MAX_CONCURRENT_REQUESTS
            && (pages_crawled + active_tasks) < MAX_PAGES_TO_CRAWL
        {
            let url = queue.pop_front().unwrap();

            // Robots.txt 체크
            if !robots_service.is_allowed(&url).await {
                continue;
            }

            let client_clone = client.clone();
            let tx_clone = tx.clone();
            active_tasks += 1;

            tokio::spawn(async move {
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

        // [B] 종료 조건
        if active_tasks == 0 && queue.is_empty() {
            println!("🛑 더 이상 할 작업이 없습니다.");
            // 작업이 다 끝났으니 상태 파일 삭제 (선택 사항)
            let _ = fs::remove_file(STATE_FILE).await;
            break;
        }

        // 목표 달성 시 종료
        if active_tasks == 0 && pages_crawled >= MAX_PAGES_TO_CRAWL {
            println!("🎉 목표 페이지 수 달성!");
            let _ = fs::remove_file(STATE_FILE).await;
            break;
        }

        // 🔥 [C] 비동기 선택 (결과 수신 vs Ctrl+C 감지)
        tokio::select! {
            // 1. 크롤링 결과 수신
            Some(result) = rx.recv() => {
                active_tasks -= 1;

                if let Some(data) = result.data {
                    pages_crawled += 1;
                    println!("✅ [{}/{}] Saved: {}", pages_crawled, MAX_PAGES_TO_CRAWL, data.title);

                    // JSONL 저장
                    if let Ok(json) = serde_json::to_string(&data) {
                        let _ = file.write_all(format!("{}\n", json).as_bytes()).await;
                    }

                    // 주기적 상태 저장 (Checkpoint)
                    if pages_crawled % SAVE_INTERVAL == 0 {
                        save_state(&visited, &queue, pages_crawled).await;
                    }

                    // 링크 추가 로직
                    if pages_crawled < MAX_PAGES_TO_CRAWL {
                        if let Ok(base) = Url::parse(&result.original_url) {
                            for link in result.found_links {
                                if let Ok(abs) = base.join(&link) {
                                    let s = abs.to_string();
                                    if abs.domain() == base.domain() && !visited.contains(&s) {
                                        visited.insert(s.clone());
                                        queue.push_back(s);
                                    }
                                }
                            }
                        }
                    }
                }
            }

            // 2. Ctrl+C 시그널 감지 (Graceful Shutdown)
            _ = tokio::signal::ctrl_c() => {
                println!("\n⚠️  종료 신호 감지! 현재 상태를 저장하고 종료합니다...");
                save_state(&visited, &queue, pages_crawled).await;
                println!("💾 상태 저장 완료. 안녕히 가세요!");
                break;
            }
        }
    }

    Ok(())
}

// 🔥 상태 저장 함수
async fn save_state(visited: &HashSet<String>, queue: &VecDeque<String>, count: usize) {
    let state = CrawlerState {
        visited: visited.clone(),
        queue: queue.clone(),
        pages_crawled: count,
    };
    // serde_json으로 파일에 씀
    if let Ok(json) = serde_json::to_string(&state) {
        let _ = fs::write(STATE_FILE, json).await;
        // println!("(Checkpoint Saved)");
    }
}

// 🔥 상태 로드 함수
async fn load_state() -> Result<CrawlerState> {
    let content = fs::read_to_string(STATE_FILE).await?;
    let state: CrawlerState = serde_json::from_str(&content)?;
    Ok(state)
}

async fn process_page(client: &Client, url: &str) -> Result<(Vec<String>, PageData)> {
    // 이전 단계와 동일한 로직
    let res = client.get(url).send().await?;
    let html = res.text().await?;
    let document = Html::parse_document(&html);

    let title = document.select(&Selector::parse("title").unwrap()).next()
        .map(|e| e.text().collect::<String>()).unwrap_or("No Title".into());

    let description = document.select(&Selector::parse("meta[name='description']").unwrap()).next()
        .and_then(|e| e.value().attr("content")).unwrap_or("").to_string();

    let mut links = Vec::new();
    let selector = Selector::parse("a").unwrap();
    for element in document.select(&selector) {
        if let Some(href) = element.value().attr("href") {
            if !href.is_empty() && !href.starts_with('#') {
                links.push(href.to_string());
            }
        }
    }

    Ok((links, PageData { url: url.to_string(), title: title.trim().to_string(), description }))
}