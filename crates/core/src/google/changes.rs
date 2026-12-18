//! The only permitted Gmail mutations are a new unsent draft or one label change.
use super::*;
use base64::{
    engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD},
    Engine,
};
use serde_json::{json, Value};

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Label {
    MarkRead,
    MarkUnread,
    Star,
    Unstar,
}

fn label(action: Label) -> Value {
    let (add, name) = match action {
        Label::MarkRead => (false, "UNREAD"),
        Label::MarkUnread => (true, "UNREAD"),
        Label::Star => (true, "STARRED"),
        Label::Unstar => (false, "STARRED"),
    };
    if add {
        json!({"addLabelIds":[name]})
    } else {
        json!({"removeLabelIds":[name]})
    }
}

async fn post(account: Account, path: &str, body: Value) -> Result<()> {
    if !account.access.gmail || !account.access.modify {
        return Err("Reconnect Google with Gmail changes enabled in Integrations.");
    }
    let client = http()?;
    let token = account.bearer(&client).await?;
    let res: Value = request(
        client
            .post(format!(
                "https://gmail.googleapis.com/gmail/v1/users/me/{path}"
            ))
            .bearer_auth(token)
            .json(&body),
        65536,
    )
    .await?;
    res["id"].as_str().ok_or(INVALID)?;
    Ok(())
}

pub async fn change(account: Account, id: &str, action: Label) -> Result<()> {
    if id.is_empty()
        || id.len() > 64
        || !id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b))
    {
        return Err(INVALID);
    }
    post(account, &format!("messages/{id}/modify"), label(action)).await
}

fn message(subject: &str, body: &str) -> Result<Value> {
    if subject.trim().is_empty()
        || subject.len() > 160
        || subject.chars().any(char::is_control)
        || body.trim().is_empty()
        || body.len() > 12000
        || body.contains('\0')
    {
        return Err("Enter a single-line subject (160 bytes) and a draft (12,000 bytes maximum).");
    }
    let subject = subject
        .chars()
        .fold(vec![String::new()], |mut parts, c| {
            if parts.last().unwrap().len() + c.len_utf8() > 42 {
                parts.push(String::new());
            }
            parts.last_mut().unwrap().push(c);
            parts
        })
        .iter()
        .map(|s| format!("=?UTF-8?B?{}?=", STANDARD.encode(s)))
        .collect::<Vec<_>>()
        .join("\r\n ");
    let encoded = STANDARD
        .encode(body)
        .as_bytes()
        .chunks(76)
        .map(|chunk| String::from_utf8_lossy(chunk).into_owned())
        .collect::<Vec<_>>()
        .join("\r\n");
    let raw=format!("Subject: {subject}\r\nMIME-Version: 1.0\r\nContent-Type: text/plain; charset=UTF-8\r\nContent-Transfer-Encoding: base64\r\n\r\n{encoded}");
    Ok(json!({"message":{"raw":URL_SAFE_NO_PAD.encode(raw)}}))
}
pub async fn draft(account: Account, subject: &str, body: &str) -> Result<()> {
    post(account, "drafts", message(subject, body)?).await
}

pub async fn recent(account: Account) -> std::result::Result<Vec<Mail>, String> {
    tools::run(
        account,
        tools::Read::List(chat::Filter::Mail {
            query: String::new(),
            unread: false,
            inbox: true,
            limit: 5,
        }),
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bounded_changes() {
        assert_eq!(label(Label::MarkRead), json!({"removeLabelIds":["UNREAD"]}));
        assert!(serde_json::from_str::<Label>("\"trash\"").is_err());
        assert!(message("Hello\r\nBcc: bad", "ok").is_err());
        let raw = message("Subject", "To: anyone").unwrap();
        let decoded = URL_SAFE_NO_PAD
            .decode(raw["message"]["raw"].as_str().unwrap())
            .unwrap();
        assert!(!String::from_utf8(decoded).unwrap().contains("To:"));
    }
}
