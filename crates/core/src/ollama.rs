// Only the Rust process can address Ollama. Neither a prompt nor the webview
// can choose an endpoint, run a command, pull a model or authorize a tool.
use reqwest::{redirect::Policy, Client};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::{sync::Mutex, time::Duration};
use tokio::sync::oneshot;

const LOCAL: [&str; 4] = ["qwen3.5:2b", "gemma3:1b", "qwen3.5:0.8b", "llama3.2:1b"];
const OFFLINE: &str = "Ollama is unavailable. Start Ollama and refresh the model list.";
#[derive(Deserialize)]
struct Tags {
    models: Vec<Tag>,
}
#[derive(Deserialize)]
struct Tag {
    name: String,
    remote_host: Option<String>,
    remote_model: Option<String>,
}

#[derive(Serialize, Deserialize)]
pub struct Message {
    role: String,
    content: String,
}

pub struct Ollama {
    client: Client,
    endpoint: String,
    current: Mutex<Option<oneshot::Sender<()>>>,
}
impl Ollama {
    pub fn new() -> reqwest::Result<Self> {
        let client = Client::builder()
            .no_proxy()
            .redirect(Policy::none())
            .connect_timeout(Duration::from_secs(2))
            .build()?;
        Ok(Self {
            client,
            endpoint: "http://127.0.0.1:11434/api".into(),
            current: Mutex::new(None),
        })
    }
    pub async fn models(&self) -> Result<Vec<String>, String> {
        let response = self
            .client
            .get(format!("{}/tags", self.endpoint))
            .timeout(Duration::from_secs(5))
            .send()
            .await
            .map_err(|_| OFFLINE)?
            .error_for_status()
            .map_err(|_| OFFLINE)?;
        let tags = response
            .json::<Tags>()
            .await
            .map_err(|_| "Invalid model list from Ollama.")?;
        Ok(LOCAL
            .iter()
            .filter(|name| {
                tags.models.iter().any(|model| {
                    model.name == **name
                        && model.remote_model.is_none()
                        && model.remote_host.is_none()
                })
            })
            .map(|name| name.to_string())
            .collect())
    }
    pub fn stop(&self) {
        if let Some(cancel) = self.current.lock().unwrap().take() {
            let _ = cancel.send(());
        }
    }
    pub async fn chat(
        &self,
        model: String,
        messages: Vec<Message>,
        plan: bool,
        emit: impl Fn(&str) -> bool,
    ) -> Result<(), String> {
        if !LOCAL.contains(&model.as_str())
            || messages.len() > 9
            || messages.last().map(|m| m.role.as_str()) != Some("user")
            || messages.iter().any(|m| {
                !matches!(m.role.as_str(), "user" | "assistant")
                    || m.content.trim().is_empty()
                    || m.content.len() > 12000
            })
            || messages.iter().map(|m| m.content.len()).sum::<usize>() > 18000
        {
            return Err("Invalid model or message history. Start a new chat.".into());
        }
        let (tx, rx) = oneshot::channel();
        {
            let mut active = self.current.lock().unwrap();
            if active.is_some() {
                return Err("A reply is already in progress.".into());
            }
            *active = Some(tx);
        }
        let result = tokio::select! {
            biased;
            _=rx=>Err("Reply stopped.".into()),
            result=self.generate(model,messages,plan,emit)=>result
        };
        // A stopped request must never remove a newer request's cancellation handle.
        let mut active = self.current.lock().unwrap();
        if active.as_ref().is_some_and(|sender| sender.is_closed()) {
            active.take();
        }
        result
    }
    async fn generate(
        &self,
        model: String,
        mut messages: Vec<Message>,
        plan: bool,
        emit: impl Fn(&str) -> bool,
    ) -> Result<(), String> {
        if !self.models().await?.contains(&model) {
            return Err("Select an installed local model.".into());
        }
        let instruction = if plan {
            "Draft a concise numbered plan. Put approval before any external changes."
        } else {
            "Answer directly and concisely."
        };
        messages.insert(0,Message{role:"system".into(),content:format!("You are SAN AI, an offline chat assistant. You cannot access apps, files or tools and cannot perform actions. Never claim to have done so. {instruction}")});
        let mut body = json!({"model":model,"messages":messages,"stream":true,"keep_alive":"2m","options":{"num_ctx":4096,"num_predict":512}});
        if model.starts_with("qwen3.5:") {
            body["think"] = json!(false);
        }
        let mut response = self
            .client
            .post(format!("{}/chat", self.endpoint))
            .json(&body)
            .timeout(Duration::from_secs(120))
            .send()
            .await
            .map_err(|_| OFFLINE)?
            .error_for_status()
            .map_err(|_| "Ollama rejected this request. Refresh models or try a smaller one.")?;
        let mut buffer = Vec::new();
        let mut size = 0;
        let mut output = false;
        loop {
            let chunk = response
                .chunk()
                .await
                .map_err(|_| "Reply interrupted or timed out.")?;
            if let Some(bytes) = &chunk {
                size += bytes.len();
                if size > 2_000_000 {
                    return Err("Reply exceeded the local limit.".into());
                }
                buffer.extend_from_slice(bytes);
            } else {
                buffer.push(b'\n');
            }
            while let Some(end) = buffer.iter().position(|&b| b == b'\n') {
                let line: Vec<_> = buffer.drain(..=end).collect();
                if line.iter().all(u8::is_ascii_whitespace) {
                    continue;
                }
                let frame: serde_json::Value =
                    serde_json::from_slice(&line).map_err(|_| "Malformed reply from Ollama.")?;
                if frame.get("error").is_some() {
                    return Err("Ollama could not complete this request.".into());
                }
                if let Some(text) = frame["message"]["content"]
                    .as_str()
                    .filter(|t| !t.is_empty())
                {
                    output = true;
                    if !emit(text) {
                        return Err("Chat closed.".into());
                    }
                }
                if frame["done"] == true {
                    if !output {
                        return Err("No answer received. Try another model.".into());
                    }
                    if frame["done_reason"] == "length" {
                        emit("\n\n[Reply limit reached]");
                    }
                    return Ok(());
                }
            }
            if chunk.is_none() {
                return Err("Ollama closed the stream early.".into());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpListener;

    fn thread() -> Vec<Message> {
        vec![Message {
            role: "user".into(),
            content: "Hi".into(),
        }]
    }

    #[tokio::test]
    async fn rejects_cloud_models_and_injected_roles() {
        let client = Ollama::new().unwrap();
        assert!(client
            .chat("kimi:cloud".into(), thread(), false, |_| true)
            .await
            .is_err());
        let mut input = thread();
        input[0].role = "system".into();
        assert!(client
            .chat(LOCAL[0].into(), input, false, |_| true)
            .await
            .is_err());
    }
    #[tokio::test]
    async fn cancellation_releases_slot() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let mut client = Ollama::new().unwrap();
        client.endpoint = format!("http://{}", listener.local_addr().unwrap());
        let (result, ()) = tokio::join!(
            client.chat(LOCAL[0].into(), thread(), false, |_| true),
            async {
                tokio::task::yield_now().await;
                let second = client
                    .chat(LOCAL[0].into(), thread(), false, |_| true)
                    .await;
                assert!(second.unwrap_err().contains("already"));
                client.stop();
            }
        );
        assert_eq!(result.unwrap_err(), "Reply stopped.");
        assert!(client.current.lock().unwrap().is_none());
    }
    #[tokio::test]
    async fn only_local_models_and_bounded_streaming() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let mut client = Ollama::new().unwrap();
        client.endpoint = format!("http://{}/api", listener.local_addr().unwrap());
        let tags = r#"{"models":[{"name":"qwen3.5:2b"},{"name":"gemma3:1b","remote_host":"remote"},{"name":"other:cloud"}]}"#;
        let frames = r#"{"message":{"content":"Hel"}}
{"message":{"content":"lo"},"done":true}"#;
        let server = std::thread::spawn(move || {
            for response in [tags, tags, frames] {
                let (mut socket, _) = listener.accept().unwrap();
                let mut reader = BufReader::new(&socket);
                let mut length = 0;
                loop {
                    let mut line = String::new();
                    reader.read_line(&mut line).unwrap();
                    if line.trim().is_empty() {
                        break;
                    }
                    if let Some(v) = line.to_lowercase().strip_prefix("content-length:") {
                        length = v.trim().parse().unwrap();
                    }
                }
                if response == frames {
                    let mut data = vec![0; length];
                    reader.read_exact(&mut data).unwrap();
                    let body: serde_json::Value = serde_json::from_slice(&data).unwrap();
                    assert_eq!(body["think"], false);
                    assert_eq!(body["options"]["num_predict"], 512);
                    assert!(body.get("tools").is_none());
                }
                write!(
                    socket,
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    response.len(),
                    response
                )
                .unwrap();
            }
        });
        assert_eq!(client.models().await.unwrap(), [LOCAL[0]]);
        let output = Mutex::new(String::new());
        client
            .chat(LOCAL[0].into(), thread(), false, |text| {
                output.lock().unwrap().push_str(text);
                true
            })
            .await
            .unwrap();
        assert_eq!(output.into_inner().unwrap(), "Hello");
        assert!(client.current.lock().unwrap().is_none());
        server.join().unwrap();
    }
}
