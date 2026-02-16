pub struct CrawlConfig {
    pub start_url: String,
    pub max_concurrent_requests: usize,
    pub max_pages: usize,
    pub user_agent: String,
    pub output_file: String,
    pub state_file: String,
    pub save_interval: usize,
}

impl Default for CrawlConfig {
    fn default() -> Self {
        Self {
            start_url: "https://www.rust-lang.org".to_string(),
            max_concurrent_requests: 20,
            max_pages: 100,
            user_agent: "RustyCrawler/1.0".to_string(),
            output_file: "crawled_data.jsonl".to_string(),
            state_file: "crawler_state.json".to_string(),
            save_interval: 10,
        }
    }
}