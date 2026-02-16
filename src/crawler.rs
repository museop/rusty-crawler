use crate::config::CrawlConfig;
use crate::extractor::process_page;
use crate::models::{CrawlResult, CrawlerState};
use crate::robots::RobotsService;
use crate::storage::StorageManager;
use anyhow::Result;
use reqwest::Client;
use std::collections::{HashSet, VecDeque};
use std::sync::Arc;
use tokio::sync::mpsc;
use url::Url;

pub struct Crawler {
    config: CrawlConfig,
    client: Client,
    robots: RobotsService,
    storage: Arc<StorageManager>,
}

impl Crawler {
    pub fn new(config: CrawlConfig, client: Client, robots: RobotsService, storage: Arc<StorageManager>) -> Self {
        Self { config, client, robots, storage }
    }

    pub async fn run(&self) -> Result<()> {
        // 1. 상태 로드 시도
        let (mut visited, mut queue, mut pages_crawled) = match self.storage.load_state().await {
            Ok(state) => {
                println!("🔄 상태 복구 성공! (진행률: {})", state.pages_crawled);
                (state.visited, state.queue, state.pages_crawled)
            }
            Err(_) => {
                println!("🚀 새로운 크롤링 시작.");
                self.storage.clear_output_file().await?; // 새로 시작하면 결과 파일 초기화
                let mut v = HashSet::new();
                let mut q = VecDeque::new();
                v.insert(self.config.start_url.clone());
                q.push_back(self.config.start_url.clone());
                (v, q, 0)
            }
        };

        let (tx, mut rx) = mpsc::channel::<CrawlResult>(32);
        let mut active_tasks = 0;

        println!("▶ 크롤러 가동! (목표: {})", self.config.max_pages);

        loop {
            // [A] 작업 스폰
            while !queue.is_empty()
                && active_tasks < self.config.max_concurrent_requests
                && (pages_crawled + active_tasks) < self.config.max_pages
            {
                let url = queue.pop_front().unwrap();

                // Robots Check
                if !self.robots.is_allowed(&url).await {
                    continue;
                }

                let client = self.client.clone();
                let tx = tx.clone();
                active_tasks += 1;

                tokio::spawn(async move {
                    let result = process_page(&client, &url).await;
                    let (links, data) = match result {
                        Ok((l, d)) => (l, Some(d)),
                        Err(_) => (Vec::new(), None),
                    };
                    let _ = tx.send(CrawlResult { original_url: url, found_links: links, data }).await;
                });
            }

            // [B] 종료 조건
            if active_tasks == 0 && queue.is_empty() {
                println!("🛑 큐 소진. 종료합니다.");
                self.storage.remove_state_file().await?;
                break;
            }
            if active_tasks == 0 && pages_crawled >= self.config.max_pages {
                println!("🎉 목표 달성 완료!");
                self.storage.remove_state_file().await?;
                break;
            }

            // [C] 이벤트 루프 (결과 수신 or 종료 시그널)
            tokio::select! {
                Some(res) = rx.recv() => {
                    active_tasks -= 1;
                    if let Some(data) = res.data {
                        pages_crawled += 1;
                        println!("✅ [{}/{}] Saved: {}", pages_crawled, self.config.max_pages, data.title);

                        // 결과 저장
                        if let Err(e) = self.storage.append_data(&data).await {
                            eprintln!("❌ 저장 실패: {}", e);
                        }

                        // 체크포인트 저장
                        if pages_crawled % self.config.save_interval == 0 {
                            let state = CrawlerState { visited: visited.clone(), queue: queue.clone(), pages_crawled };
                            self.storage.save_state(&state).await?;
                        }

                        // 링크 추가
                        if pages_crawled < self.config.max_pages {
                            if let Ok(base) = Url::parse(&res.original_url) {
                                for link in res.found_links {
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
                _ = tokio::signal::ctrl_c() => {
                    println!("\n⚠️ 종료 시그널! 상태 저장 중...");
                    let state = CrawlerState { visited, queue, pages_crawled };
                    self.storage.save_state(&state).await?;
                    println!("💾 저장 완료. 종료합니다.");
                    break;
                }
            }
        }
        Ok(())
    }
}