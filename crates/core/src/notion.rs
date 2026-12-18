//! Scoped Notion connection. Only native code knows the token and page IDs.
use reqwest::{Client, RequestBuilder};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::time::Duration;

type Result<T> = std::result::Result<T, &'static str>;
const NETWORK: &str = "Could not confirm the Notion request. Check the page before retrying.";
const INVALID: &str = "Unexpected or oversized Notion response.";
const ACCESS: &str = "Check your Notion token, page capabilities and shared pages.";
const VERSION: &str = "2025-09-03";

#[derive(Serialize, Deserialize)]
pub struct Token(String);

#[cfg(windows)]
pub mod windows {
    use super::*;
    use crate::google::windows::{local_file, Vault};
    use std::path::Path;
    const NAME: &str = "app.sanai.desktop.notion";
    pub fn saved() -> Result<Option<Token>> {
        Vault::new(NAME).read()
    }
    pub fn disconnect() -> Result<()> {
        Vault::new(NAME).clear()
    }
    pub async fn connect(path: &Path) -> Result<()> {
        let bytes = local_file(path, "token", 512)
            .map_err(|_| "Choose a private local .token file up to 512 bytes.")?;
        let token = Token::parse(&bytes)?;
        request(client()?.get("https://api.notion.com/v1/users/me"), &token).await?;
        Vault::new(NAME).save(&token)
    }
}

fn client() -> Result<Client> {
    Client::builder()
        .https_only(true)
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(Duration::from_secs(5))
        .timeout(Duration::from_secs(15))
        .build()
        .map_err(|_| NETWORK)
}
async fn request(req: RequestBuilder, token: &Token) -> Result<Value> {
    let mut res = req
        .header("Notion-Version", VERSION)
        .bearer_auth(&token.0)
        .send()
        .await
        .map_err(|_| NETWORK)?;
    match res.status().as_u16() {
        200 => (),
        401 | 403 | 404 => return Err(ACCESS),
        429 => return Err("Notion is rate limiting requests. Try again later."),
        _ => return Err(NETWORK),
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = res.chunk().await.map_err(|_| NETWORK)? {
        if bytes.len() + chunk.len() > 512 * 1024 {
            return Err(INVALID);
        }
        bytes.extend_from_slice(&chunk);
    }
    serde_json::from_slice(&bytes).map_err(|_| INVALID)
}
fn plain(parts: &Value) -> String {
    parts
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|p| p["plain_text"].as_str())
        .flat_map(str::chars)
        .filter(|c| !c.is_control() && !matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'))
        .take(600)
        .collect()
}
#[derive(Default)]
pub struct Pages {
    serial: u32,
    allowed: Vec<(u32, String)>,
}
#[derive(Serialize)]
pub struct Page {
    key: u32,
    title: String,
}
#[derive(Serialize)]
pub struct Excerpt {
    text: String,
    tasks: Vec<String>,
    partial: bool,
}

impl Token {
    #[cfg(any(windows, test))]
    fn parse(bytes: &[u8]) -> Result<Self> {
        let value = std::str::from_utf8(bytes)
            .map_err(|_| ACCESS)?
            .trim_start_matches('\u{feff}')
            .trim();
        if !(20..=512).contains(&value.len()) || !value.bytes().all(|b| b.is_ascii_graphic()) {
            return Err(ACCESS);
        }
        Ok(Self(value.into()))
    }
}
#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Change {
    Append,
    Todo,
    Rename,
}

fn change_body(action: Change, text: &str) -> Result<Value> {
    let text = text.trim();
    if text.is_empty() || text.chars().count() > 1800 || text.contains('\0') {
        return Err("Enter 1–1,800 characters.");
    }
    let rich = json!([{"type":"text","text":{"content":text}}]);
    Ok(match action {
        Change::Append => {
            json!({"children":[{"object":"block","type":"paragraph","paragraph":{"rich_text":rich}}]})
        }
        Change::Todo => {
            json!({"children":[{"object":"block","type":"to_do","to_do":{"rich_text":rich,"checked":false}}]})
        }
        Change::Rename => {
            if text.chars().count() > 160 || text.chars().any(char::is_control) {
                return Err("Use one title of up to 160 characters.");
            }
            json!({"properties":{"title":{"type":"title","title":rich}}})
        }
    })
}

impl Pages {
    pub async fn change(
        &mut self,
        token: Token,
        key: u32,
        action: Change,
        text: &str,
    ) -> Result<()> {
        let id = self.take(key)?;
        let path = if matches!(action, Change::Rename) {
            format!("pages/{id}")
        } else {
            format!("blocks/{id}/children")
        };
        let body = change_body(action, text)?;
        let req = client()?
            .patch(format!("https://api.notion.com/v1/{path}"))
            .json(&body);
        request(req, &token).await?;
        Ok(())
    }
    pub fn clear(&mut self) {
        self.allowed.clear();
    }
    fn titles(&mut self, data: &Value) -> Result<Vec<Page>> {
        self.clear();
        let mut pages = Vec::new();
        for item in data["results"].as_array().ok_or(INVALID)?.iter().take(5) {
            if item["object"] != "page" || item["in_trash"] == true || item["archived"] == true {
                continue;
            }
            let id = item["id"].as_str().unwrap_or("").replace('-', "");
            if id.len() != 32 || !id.bytes().all(|b| b.is_ascii_hexdigit()) {
                continue;
            }
            let title = item["properties"]
                .as_object()
                .and_then(|p| p.values().find(|v| v["type"] == "title"))
                .map(|v| plain(&v["title"]))
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "Untitled page".into());
            self.serial = self.serial.wrapping_add(1);
            self.allowed.push((self.serial, id));
            pages.push(Page {
                key: self.serial,
                title,
            });
        }
        Ok(pages)
    }
    pub async fn search(&mut self, token: Token, query: &str) -> Result<Vec<Page>> {
        self.clear();
        let query = query.trim();
        if query.is_empty() || query.chars().count() > 100 || query.chars().any(char::is_control) {
            return Err("Use a title of 1 to 100 characters.");
        }
        let req = client()?.post("https://api.notion.com/v1/search").json(
            &json!({"query":query,"page_size":5,"filter":{"property":"object","value":"page"}}),
        );
        self.titles(&request(req, &token).await?)
    }
    fn take(&mut self, key: u32) -> Result<String> {
        std::mem::take(&mut self.allowed)
            .into_iter()
            .find(|(k, _)| *k == key)
            .map(|(_, id)| id)
            .ok_or("Search again to select a page.")
    }
    pub async fn read(&mut self, token: Token, key: u32) -> Result<Excerpt> {
        let id = self.take(key)?;
        let req = client()?.get(format!(
            "https://api.notion.com/v1/blocks/{id}/children?page_size=30"
        ));
        excerpt(&request(req, &token).await?)
    }
}
fn excerpt(data: &Value) -> Result<Excerpt> {
    let mut out = Excerpt {
        text: String::new(),
        tasks: Vec::new(),
        partial: data["has_more"] == true,
    };
    let mut remaining = 8000;
    for block in data["results"].as_array().ok_or(INVALID)?.iter().take(30) {
        let kind = block["type"].as_str().unwrap_or("");
        out.partial |= block["has_children"] == true;
        if !matches!(
            kind,
            "paragraph"
                | "heading_1"
                | "heading_2"
                | "heading_3"
                | "bulleted_list_item"
                | "numbered_list_item"
                | "quote"
                | "to_do"
        ) {
            out.partial = true;
            continue;
        }
        let content = plain(&block[kind]["rich_text"]);
        if content.is_empty() {
            continue;
        }
        if content.chars().count() == 600 {
            out.partial = true;
        }
        let line = if kind == "to_do" {
            if block[kind]["checked"] == false {
                if out.tasks.len() < 5 {
                    out.tasks.push(content.clone());
                }
                format!("[ ] {content}")
            } else {
                format!("[x] {content}")
            }
        } else {
            content
        };
        if line.len() + 1 > remaining {
            out.partial = true;
            break;
        }
        out.text.push_str(&line);
        out.text.push('\n');
        remaining -= line.len() + 1;
    }
    if out.text.is_empty() {
        return Err("No supported top-level text on this page.");
    }
    Ok(out)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn controlled_page_changes() {
        assert!(change_body(Change::Rename, "a\nb").is_err());
        assert!(change_body(Change::Todo, "  ").is_err());
        assert_eq!(
            change_body(Change::Append, "text").unwrap()["children"][0]["type"],
            "paragraph"
        );
        assert!(serde_json::from_str::<Change>("\"delete\"").is_err());
    }
    #[test]
    fn only_latest_page_keys_can_be_used_once() {
        let mut pages = Pages::default();
        let data = json!({"results":[{"object":"page","id":"../other"},{"object":"page","id":"a".repeat(32),"properties":{"Name":{"type":"title","title":[{"plain_text":"Notes"}]}}}]});
        let first = pages.titles(&data).unwrap();
        assert_eq!(first.len(), 1);
        assert_eq!(first[0].title, "Notes");
        let next = pages.titles(&data).unwrap();
        assert_ne!(first[0].key, next[0].key);
        assert!(pages.take(first[0].key).is_err());
        let key = pages.titles(&data).unwrap()[0].key;
        assert!(pages.take(key).is_ok());
        assert!(pages.take(key).is_err());
        assert!(Token::parse(b"bad token\n").is_err());
    }
    #[test]
    fn preview_is_text_with_only_open_task_suggestions() {
        let data = json!({"results":[{"type":"to_do","to_do":{"checked":false,"rich_text":[{"plain_text":"Review"}]}},{"type":"to_do","to_do":{"checked":true,"rich_text":[{"plain_text":"Done"}]}},{"type":"embed","embed":{"url":"https://example.com"}}]});
        let out = excerpt(&data).unwrap();
        assert_eq!(out.tasks, ["Review"]);
        assert!(out.partial && !out.text.contains("https"));
    }
}
