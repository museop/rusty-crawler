use reqwest::Client;
use robotstxt::DefaultMatcher;
use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::Mutex;
use url::Url;

#[derive(Clone)]
pub struct RobotsService {
    client: Client,
    cache: Arc<Mutex<HashMap<String, String>>>,
    user_agent: String,
}

impl RobotsService {
    pub fn new(client: Client, user_agent: String) -> Self {
        Self {
            client,
            cache: Arc::new(Mutex::new(HashMap::new())),
            user_agent,
        }
    }

    pub async fn is_allowed(&self, url_str: &str) -> bool {
        let url = match Url::parse(url_str) {
            Ok(u) => u,
            Err(_) => return false,
        };

        let host = match url.host_str() {
            Some(h) => h.to_string(),
            None => return false,
        };

        // robots.txt는 웹사이트 소유자가 "내 사이트에 들어오는 로봇(크롤러)들에게 주는 지침서"
        // 검색 엔진 크롤러(Googlebot 등)나 우리가 만든 크롤러에게 크롤링 가능 여부를 알려줌
        // 법적인 강제성은 없음
        let robots_url = format!("{}://{}/robots.txt", url.scheme(), host);

        // 1. 캐시 확인 (Lock)
        // 내용이 있으면 바로 가져오고, 없으면 None 반환
        let cached_content = {
            let cache = self.cache.lock().await;
            cache.get(&host).cloned()
        };

        // 2. 내용 가져오기 (캐시에 없으면 다운로드)
        let content = match cached_content {
            Some(c) => c,
            None => {
                println!("🤖 Fetching robots.txt for: {}", host);
                let text = match self.client.get(&robots_url).send().await {
                    Ok(res) if res.status().is_success() => res.text().await.unwrap_or_default(),
                    _ => "".to_string(), // 실패하면 빈 문자열(모두 허용)
                };

                // 다운받은 내용 저장
                let mut cache = self.cache.lock().await;
                cache.insert(host.clone(), text.clone());
                text
            }
        };

        // 3. 검사 (Matcher 생성 -> 검사)
        // DefaultMatcher는 가벼운 구조체라 생성 비용이 매우 적습니다.
        let mut matcher = DefaultMatcher::default();

        // one_agent_allowed_by_robots 함수는 (UserAgent, URL, Robots.txt내용)을 받습니다.
        matcher.one_agent_allowed_by_robots(&self.user_agent, url_str, &content)
    }
}