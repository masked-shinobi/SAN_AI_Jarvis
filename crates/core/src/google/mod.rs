//! Scoped, user-initiated Google operations. No model or WebView supplied URLs.
pub mod briefing;
pub mod changes;
pub mod chat;
mod conversation;
pub use conversation::MailContext;
mod oauth;
mod reads;
mod tools;
#[cfg(windows)]
pub mod windows;

use reqwest::{Client, RequestBuilder};
use serde::{Deserialize, Serialize};
use std::time::Duration;

pub use oauth::{authorize, Account};
pub use reads::{Event, Mail, Preview};
pub use tools::{events, preview, unread};

type Result<T> = std::result::Result<T, &'static str>;
const NETWORK: &str = "Could not reach Google. Check your internet connection and try again.";
const AUTH: &str =
    "Google authorization failed or expired. Check your desktop client, disconnect and reconnect.";
const INVALID: &str = "Unexpected response from Google. Try again.";
const LIMITED: &str = "Google response too large for this preview.";

#[derive(Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub struct Access {
    pub gmail: bool,
    #[serde(default)]
    pub modify: bool,
    pub calendar: bool,
}

fn http() -> Result<Client> {
    Client::builder()
        .https_only(true)
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(Duration::from_secs(6))
        .timeout(Duration::from_secs(15))
        .build()
        .map_err(|_| NETWORK)
}

// Never propagate network errors, request URLs or remote response text to IPC.
async fn request<T: serde::de::DeserializeOwned>(builder: RequestBuilder, max: usize) -> Result<T> {
    let mut response = builder.send().await.map_err(|_| NETWORK)?;
    match response.status().as_u16() {
        200 => (),
        400 | 401 => return Err(AUTH),
        403 => return Err("Access denied. Check the enabled Google APIs and granted permissions."),
        404 => return Err("Item unavailable. Refresh the list and try again."),
        429 => return Err("Google request limit reached. Try again later."),
        _ => return Err(NETWORK),
    }
    if response
        .content_length()
        .is_some_and(|size| size > max as u64)
    {
        return Err(LIMITED);
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|_| NETWORK)? {
        if bytes.len() + chunk.len() > max {
            return Err(LIMITED);
        }
        bytes.extend_from_slice(&chunk);
    }
    serde_json::from_slice(&bytes).map_err(|_| INVALID)
}
