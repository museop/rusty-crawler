use serde::{Deserialize, Serialize};
use std::collections::{HashSet, VecDeque};

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct CrawlerState {
    pub visited: HashSet<String>,
    pub queue: VecDeque<String>,
    pub pages_crawled: usize,
}

#[derive(Debug, Serialize, Clone)]
pub struct PageData {
    pub url: String,
    pub title: String,
    pub description: String,
}

#[derive(Debug)]
pub struct CrawlResult {
    pub original_url: String,
    pub found_links: Vec<String>,
    pub data: Option<PageData>,
}