use super::*;
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use serde_json::Value;
use time::{format_description::well_known::Rfc3339, OffsetDateTime};

const MAIL: &str = "https://gmail.googleapis.com/gmail/v1/users/me/messages";
const EVENTS: &str = "https://www.googleapis.com/calendar/v3/calendars/primary/events";

#[derive(Serialize, Deserialize)]
pub struct Mail {
    pub id: String,
    pub(super) subject: String,
    pub(super) sender: String,
}

#[derive(Serialize, Deserialize)]
pub struct Preview {
    pub(super) received: Option<String>,
    pub(super) text: String,
    pub(super) snippet: bool,
    pub(super) truncated: bool,
}

#[derive(Serialize, Deserialize)]
pub struct Event {
    pub(super) title: String,
    pub(super) start: String,
    #[serde(rename = "allDay")]
    pub(super) all_day: bool,
}

fn clean(s: &str, max: usize) -> String {
    s.chars()
        .filter(|c| !matches!(c,'\0'|'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'))
        .take(max)
        .collect()
}
fn items<'a>(data: &'a Value, key: &str) -> Result<&'a [Value]> {
    if !data.is_object() {
        return Err(INVALID);
    }
    match data.get(key) {
        Some(Value::Array(values)) => Ok(values),
        None => Ok(&[]),
        _ => Err(INVALID),
    }
}
fn header(part: &Value, name: &str) -> Option<String> {
    let field = part["headers"].as_array()?.iter().find(|h| {
        h["name"]
            .as_str()
            .is_some_and(|v| v.eq_ignore_ascii_case(name))
    })?;
    Some(clean(field["value"].as_str()?, 256))
}
fn id(value: &str) -> Result<&str> {
    if value.is_empty()
        || value.len() > 64
        || !value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    {
        return Err(INVALID);
    }
    Ok(value)
}

pub(super) async fn mail(
    client: &Client,
    bearer: &str,
    query: &str,
    unread: bool,
    inbox: bool,
    limit: usize,
) -> Result<Vec<Mail>> {
    let limit = limit.clamp(1, 5);
    let mut req = client
        .get(MAIL)
        .bearer_auth(bearer)
        .query(&[("maxResults", limit)])
        .query(&[("fields", "messages(id)")]);
    if inbox {
        req = req.query(&[("labelIds", "INBOX")]);
    }
    if unread {
        req = req.query(&[("labelIds", "UNREAD")]);
    }
    if !query.is_empty() {
        req = req.query(&[("q", query)]);
    }
    let data: Value = request(req, 16384).await?;
    let mut messages = Vec::new();
    for item in items(&data, "messages")?.iter().take(limit) {
        let key = id(item["id"].as_str().ok_or(INVALID)?)?;
        let message: Value = request(
            client
                .get(format!("{MAIL}/{key}"))
                .bearer_auth(bearer)
                .query(&[
                    ("format", "metadata"),
                    ("metadataHeaders", "From"),
                    ("metadataHeaders", "Subject"),
                    ("fields", "payload(headers)"),
                ]),
            65536,
        )
        .await?;
        let payload = &message["payload"];
        messages.push(Mail {
            id: key.into(),
            subject: header(payload, "Subject").unwrap_or_default(),
            sender: header(payload, "From").unwrap_or_default(),
        });
    }
    Ok(messages)
}

fn plain(part: &Value, depth: u8) -> Option<String> {
    if depth > 12
        || part["filename"].as_str().is_some_and(|s| !s.is_empty())
        || part["body"]["attachmentId"].is_string()
        || header(part, "Content-Disposition")
            .is_some_and(|d| d.trim().to_ascii_lowercase().starts_with("attachment"))
    {
        return None;
    }
    let mime = part["mimeType"].as_str()?.to_ascii_lowercase();
    if mime.starts_with("multipart/") {
        return part["parts"]
            .as_array()?
            .iter()
            .find_map(|p| plain(p, depth + 1));
    }
    if mime != "text/plain" {
        return None;
    }
    let value = part["body"]["data"].as_str()?;
    let text = String::from_utf8(URL_SAFE_NO_PAD.decode(value.trim_end_matches('=')).ok()?).ok()?;
    (!text.trim().is_empty()).then_some(text)
}

fn extract(data: &Value) -> Result<Preview> {
    let body = plain(&data["payload"], 0);
    let snippet = body.is_none();
    let value = body
        .as_deref()
        .or_else(|| data["snippet"].as_str())
        .unwrap_or("")
        .trim();
    if value.is_empty() {
        return Err("No readable text in this email.");
    }
    let text = clean(value, 2400);
    let received = data["internalDate"]
        .as_str()
        .and_then(|ms| ms.parse::<i64>().ok())
        .and_then(|ms| OffsetDateTime::from_unix_timestamp(ms / 1000).ok())
        .and_then(|date| date.format(&Rfc3339).ok());
    Ok(Preview {
        received,
        truncated: text.len() < value.len(),
        text,
        snippet,
    })
}

pub(super) async fn preview(client: &Client, bearer: &str, key: &str) -> Result<Preview> {
    let url = format!("{MAIL}/{}", id(key)?);
    let data: Value = request(
        client.get(url).bearer_auth(bearer).query(&[
            ("format", "full"),
            ("fields", "snippet,payload,internalDate"),
        ]),
        2 * 1024 * 1024,
    )
    .await?;
    extract(&data)
}

fn event(item: &Value) -> Option<Event> {
    if item["status"] == "cancelled" {
        return None;
    }
    let start = &item["start"];
    let timed = start["dateTime"].as_str();
    let date = timed.or_else(|| start["date"].as_str())?;
    Some(Event {
        title: clean(item["summary"].as_str().unwrap_or("Busy"), 256),
        start: clean(date, 64),
        all_day: timed.is_none(),
    })
}

pub(super) async fn events(
    client: &Client,
    bearer: &str,
    day: Option<(i64, i64)>,
    limit: usize,
) -> Result<Vec<Event>> {
    let limit = limit.clamp(1, 10);
    let mut req = client
        .get(EVENTS)
        .bearer_auth(bearer)
        .query(&[("maxResults", limit)]);
    let start = if let Some((start, end)) = day {
        let end = OffsetDateTime::from_unix_timestamp(end)
            .map_err(|_| INVALID)?
            .format(&Rfc3339)
            .map_err(|_| INVALID)?;
        req = req.query(&[("timeMax", end)]);
        OffsetDateTime::from_unix_timestamp(start).map_err(|_| INVALID)?
    } else {
        OffsetDateTime::now_utc()
    };
    let min = start.format(&Rfc3339).map_err(|_| INVALID)?;
    let data: Value = request(
        req.query(&[
            ("timeMin", min.as_str()),
            ("orderBy", "startTime"),
            ("singleEvents", "true"),
            ("fields", "items(status,summary,start)"),
        ]),
        131072,
    )
    .await?;
    Ok(items(&data, "items")?
        .iter()
        .take(limit)
        .filter_map(event)
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn nested_text_ignores_attachments_and_markup() {
        let mail = json!({"snippet":"fallback","payload":{"mimeType":"multipart/mixed","parts":[
            {"mimeType":"text/plain","filename":"file.txt","body":{"data":"YmFk"}},
            {"mimeType":"text/plain","headers":[{"name":"content-disposition","value":"attachment"}],"body":{"data":"YmFk"}},
            {"mimeType":"multipart/alternative","parts":[
                {"mimeType":"text/html","body":{"data":"YmFk"}},
                {"mimeType":"text/plain","body":{"data":"aGVsbG8="}}
            ]}
        ]}});
        let p = extract(&mail).unwrap();
        assert_eq!(p.text, "hello");
        assert!(!p.truncated && !p.snippet);
        assert!(extract(&json!({})).is_err());
        assert_eq!(
            extract(&json!({"snippet":"test","internalDate":"1000"}))
                .unwrap()
                .received
                .as_deref(),
            Some("1970-01-01T00:00:01Z")
        );
        let p = extract(&json!({"snippet":"🌍".repeat(2401)})).unwrap();
        assert!(p.snippet && p.truncated);
        assert_eq!(p.text.chars().count(), 2400);
    }
    #[test]
    fn only_message_ids_and_plain_dates() {
        for bad in ["", "../token", "?query", "a%20b", "http://other"] {
            assert!(id(bad).is_err());
        }
        let day = event(&json!({"start":{"date":"2026-01-03"}})).unwrap();
        assert!(day.all_day);
        assert_eq!(day.start, "2026-01-03");
        assert!(
            !event(&json!({"start":{"dateTime":"2026-01-03T12:00:00+05:30"}}))
                .unwrap()
                .all_day
        );
        assert!(event(&json!({"status":"cancelled","start":{"date":"2026-01-03"}})).is_none());
    }
}
