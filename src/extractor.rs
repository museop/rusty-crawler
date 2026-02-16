use anyhow::Result;
use reqwest::Client;
use scraper::{Html, Selector};
use crate::models::PageData;

pub async fn process_page(client: &Client, url: &str) -> Result<(Vec<String>, PageData)> {
    let res = client.get(url).send().await?;
    let html = res.text().await?;
    let document = Html::parse_document(&html);

    // Extract Title
    let title_selector = Selector::parse("title").unwrap();
    let title = document
        .select(&title_selector)
        .next()
        .map(|e| e.text().collect::<String>())
        .unwrap_or_else(|| "No Title".to_string());

    // Extract Meta Description
    let meta_selector = Selector::parse("meta[name='description']").unwrap();
    let description = document
        .select(&meta_selector)
        .next()
        .and_then(|e| e.value().attr("content"))
        .unwrap_or("")
        .to_string();

    // Extract Links
    let link_selector = Selector::parse("a").unwrap();
    let mut links = Vec::new();
    for element in document.select(&link_selector) {
        if let Some(href) = element.value().attr("href") {
            if !href.is_empty() && !href.starts_with('#') {
                links.push(href.to_string());
            }
        }
    }

    Ok((links, PageData {
        url: url.to_string(),
        title: title.trim().to_string(),
        description,
    }))
}