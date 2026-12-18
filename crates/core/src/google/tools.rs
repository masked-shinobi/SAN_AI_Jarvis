//! Each private MCP session exposes only the single operation the user chose.
//! No arguments or credentials cross the MCP stream.
use super::*;
use rmcp::{
    model::{
        CallToolRequestParams, CallToolResponse, CallToolResult, ContentBlock, ListToolsResult,
        PaginatedRequestParams, ServerCapabilities, ServerConfig, Tool, ToolAnnotations,
    },
    service::RequestContext,
    ErrorData, RoleServer, ServerHandler, ServiceExt,
};
use serde_json::json;
use std::sync::Mutex;

use super::chat::Filter;

pub(super) enum Read {
    List(Filter),
    Digest(Filter),
    Preview(String),
}
impl Read {
    fn name(&self) -> &'static str {
        match self {
            Self::List(filter) => filter.name(),
            Self::Digest(_) => "gmail_digest",
            Self::Preview(_) => "gmail_preview",
        }
    }
    async fn fetch(self, account: Account) -> Result<String> {
        let allowed = match &self {
            Self::List(Filter::Calendar { .. }) => account.access.calendar,
            _ => account.access.gmail,
        };
        if !allowed {
            return Err("This service was not authorized.");
        }
        let client = http()?;
        let token = account.bearer(&client).await?;
        match self {
            Self::Digest(Filter::Mail {
                query,
                unread,
                inbox,
                limit,
            }) => {
                let mail = reads::mail(&client, &token, &query, unread, inbox, limit).await?;
                let mut previews = Vec::new();
                for row in &mail {
                    let text = match reads::preview(&client, &token, &row.id).await {
                        Ok(p) => {
                            let partial = p.truncated || p.text.chars().count() > 900;
                            let kind = if p.snippet {
                                "Snippet"
                            } else if partial {
                                "Partial text"
                            } else {
                                "Message"
                            };
                            format!(
                                "{kind} · {}\n{}",
                                p.received.as_deref().unwrap_or("Time unavailable"),
                                p.text.chars().take(900).collect::<String>()
                            )
                        }
                        Err(_) => "Preview unavailable. Open in Gmail to check details.".to_owned(),
                    };
                    previews.push(text);
                }
                serde_json::to_string(&(mail, previews))
            }
            Self::Digest(_) => return Err(INVALID),
            Self::List(Filter::Mail {
                query,
                unread,
                inbox,
                limit,
            }) => serde_json::to_string(
                &reads::mail(&client, &token, &query, unread, inbox, limit).await?,
            ),
            Self::Preview(key) | Self::List(Filter::Preview { key, .. }) => {
                serde_json::to_string(&reads::preview(&client, &token, &key).await?)
            }
            Self::List(Filter::Calendar { day, limit }) => {
                serde_json::to_string(&reads::events(&client, &token, day, limit).await?)
            }
        }
        .map_err(|_| INVALID)
    }
}

struct GoogleTool {
    name: &'static str,
    grant: Mutex<Option<(Read, Account)>>,
}
impl ServerHandler for GoogleTool {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
    }
    async fn list_tools(
        &self,
        _: Option<PaginatedRequestParams>,
        _: RequestContext<RoleServer>,
    ) -> std::result::Result<ListToolsResult, ErrorData> {
        let schema = json!({"type":"object","properties":{},"additionalProperties":false});
        let tool = Tool::new(
            self.name,
            "Read the approved Google data once.",
            schema.as_object().unwrap().clone(),
        )
        .with_annotations(
            ToolAnnotations::new()
                .read_only(true)
                .destructive(false)
                .open_world(true),
        );
        Ok(ListToolsResult::with_all_items(vec![tool]))
    }
    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        _: RequestContext<RoleServer>,
    ) -> std::result::Result<CallToolResponse, ErrorData> {
        if request.name != self.name
            || request
                .arguments
                .as_ref()
                .is_some_and(|args| !args.is_empty())
        {
            return Err(ErrorData::invalid_params(
                "Unsupported tool or arguments",
                None,
            ));
        }
        let (read, account) = self
            .grant
            .lock()
            .ok()
            .and_then(|mut g| g.take())
            .ok_or_else(|| ErrorData::invalid_params("Read expired", None))?;
        Ok(match read.fetch(account).await {
            Ok(text) => CallToolResult::success(vec![ContentBlock::text(text)]),
            Err(msg) => CallToolResult::error(vec![ContentBlock::text(msg)]),
        }
        .into())
    }
}

pub(super) async fn run<T: serde::de::DeserializeOwned>(
    account: Account,
    read: Read,
) -> std::result::Result<T, String> {
    let name = read.name();
    let server = GoogleTool {
        name,
        grant: Mutex::new(Some((read, account))),
    };
    tokio::time::timeout(Duration::from_secs(45), async {
        let (a, b) = tokio::io::duplex(16384);
        let (client, server) = tokio::join!(().serve(a), server.serve(b));
        let client = client.map_err(|_| INVALID)?;
        let _server = server.map_err(|_| INVALID)?;
        let reply = client
            .call_tool(CallToolRequestParams::new(name))
            .await
            .map_err(|_| INVALID)?;
        let text = &reply
            .content
            .first()
            .and_then(|v| v.as_text())
            .ok_or(INVALID)?
            .text;
        if reply.is_error == Some(true) {
            return Err(text.clone());
        }
        serde_json::from_str(text).map_err(|_| INVALID.to_owned())
    })
    .await
    .map_err(|_| "Google read timed out. Try again.")?
}

pub async fn unread(account: Account) -> std::result::Result<Vec<Mail>, String> {
    run(
        account,
        Read::List(Filter::Mail {
            query: String::new(),
            unread: true,
            inbox: true,
            limit: 5,
        }),
    )
    .await
}
pub async fn preview(account: Account, key: String) -> std::result::Result<Preview, String> {
    run(account, Read::Preview(key)).await
}
pub async fn events(account: Account) -> std::result::Result<Vec<Event>, String> {
    run(
        account,
        Read::List(Filter::Calendar {
            day: None,
            limit: 10,
        }),
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn private_mcp_rejects_missing_scopes_before_network() {
        fn blocked() -> Account {
            serde_json::from_value(json!({"client":{"client_id":"","client_secret":""},
                "refresh_token":"","access":{"gmail":false,"calendar":false}}))
            .unwrap()
        }
        let error = "This service was not authorized.";
        assert_eq!(unread(blocked()).await.err().unwrap(), error);
        assert_eq!(events(blocked()).await.err().unwrap(), error);
        assert_eq!(preview(blocked(), "1".into()).await.err().unwrap(), error);
    }
}
