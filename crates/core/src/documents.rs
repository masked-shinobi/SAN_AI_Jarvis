//! A private MCP client and server. Only the native picker supplies a file.
//! The tool accepts no paths and receives a read-only handle for exactly one call.
use rmcp::{
    model::{
        CallToolRequestParams, CallToolResponse, CallToolResult, ContentBlock, ListToolsResult,
        PaginatedRequestParams, ServerCapabilities, ServerConfig, Tool, ToolAnnotations,
    },
    service::{RequestContext, RunningService},
    ErrorData, RoleClient, RoleServer, ServerHandler, ServiceExt,
};
use serde::Serialize;
use serde_json::json;
use std::{
    fs::File,
    io::Read,
    path::Path,
    sync::{
        atomic::{AtomicU32, Ordering},
        Arc, Mutex,
    },
    time::Duration,
};
use tokio::time::timeout;

const TOOL: &str = "read_document";
const MAX: u64 = 128 * 1024;
const WAIT: Duration = Duration::from_secs(8);
const STALE: &str = "Access expired. Connect and select the file again.";
const UNAVAILABLE: &str = "Document connector unavailable. Reconnect and try again.";
const INVALID: &str = "Choose a regular UTF-8 text, Markdown, CSV or ICS file up to 128 KiB.";
const FAILED: &str = "Read failed. Check the file size and UTF-8 encoding, then choose it again.";
type Result<T> = std::result::Result<T, &'static str>;
type Grant = Arc<Mutex<Option<File>>>;

struct LocalDocuments {
    grant: Grant,
}

fn tool() -> Tool {
    let schema = json!({"type":"object","properties":{},"additionalProperties":false});
    Tool::new(
        TOOL,
        "Read the single document approved in SAN AI.",
        schema.as_object().unwrap().clone(),
    )
    .with_annotations(
        ToolAnnotations::new()
            .read_only(true)
            .destructive(false)
            .open_world(false),
    )
}

#[cfg(windows)]
pub(crate) fn local_drive(path: &Path) -> Result<()> {
    use std::path::{Component, Prefix};
    use windows_sys::Win32::{
        Storage::FileSystem::GetDriveTypeW,
        System::WindowsProgramming::{DRIVE_FIXED, DRIVE_RAMDISK, DRIVE_REMOVABLE},
    };
    let Some(Component::Prefix(prefix)) = path.components().next() else {
        return Err(INVALID);
    };
    let (Prefix::Disk(drive) | Prefix::VerbatimDisk(drive)) = prefix.kind() else {
        return Err(INVALID);
    };
    let root = [drive as u16, b':' as u16, b'\\' as u16, 0];
    // SAFETY: root is a live NUL-terminated UTF-16 drive root for this call.
    match unsafe { GetDriveTypeW(root.as_ptr()) } {
        DRIVE_FIXED | DRIVE_REMOVABLE | DRIVE_RAMDISK => Ok(()),
        _ => Err(INVALID),
    }
}

fn read_utf8(file: File) -> Result<String> {
    let mut text = String::new();
    file.take(MAX + 1)
        .read_to_string(&mut text)
        .map_err(|_| FAILED)?;
    if text.len() as u64 > MAX || text.contains('\0') {
        return Err(FAILED);
    }
    if text.starts_with('\u{feff}') {
        text.remove(0);
    }
    Ok(text)
}

impl ServerHandler for LocalDocuments {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
    }
    async fn list_tools(
        &self,
        _: Option<PaginatedRequestParams>,
        _: RequestContext<RoleServer>,
    ) -> std::result::Result<ListToolsResult, ErrorData> {
        Ok(ListToolsResult::with_all_items(vec![tool()]))
    }
    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        _: RequestContext<RoleServer>,
    ) -> std::result::Result<CallToolResponse, ErrorData> {
        if request.name != TOOL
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
        let file = self
            .grant
            .lock()
            .map_err(|_| ErrorData::internal_error(UNAVAILABLE, None))?
            .take()
            .ok_or_else(|| ErrorData::invalid_params(STALE, None))?;
        let text = tokio::task::spawn_blocking(move || read_utf8(file))
            .await
            .ok()
            .and_then(|v| v.ok())
            .ok_or_else(|| ErrorData::internal_error(FAILED, None))?;
        Ok(CallToolResult::success(vec![ContentBlock::text(text)]).into())
    }
}

#[derive(Serialize)]
pub struct Connection {
    pub session: u32,
    pub tool: String,
}
#[derive(Serialize)]
pub struct Selection {
    pub id: u32,
    pub name: String,
    pub bytes: u64,
}
struct Session {
    id: u32,
    client: RunningService<RoleClient, ()>,
    _server: RunningService<RoleServer, LocalDocuments>,
    selection: Option<(u32, File)>,
    grant: Grant,
    reading: bool,
}
impl Drop for Session {
    fn drop(&mut self) {
        if let Ok(mut grant) = self.grant.lock() {
            grant.take();
        }
    }
}
#[derive(Default)]
pub struct Documents {
    serial: AtomicU32,
    current: Mutex<Option<Session>>,
}
impl Documents {
    fn next(&self) -> u32 {
        self.serial.fetch_add(1, Ordering::Relaxed) + 1
    }
    fn access<T>(&self, id: u32, f: impl FnOnce(&mut Session) -> Result<T>) -> Result<T> {
        let mut current = self.current.lock().map_err(|_| UNAVAILABLE)?;
        f(current.as_mut().filter(|s| s.id == id).ok_or(STALE)?)
    }

    pub async fn connect(&self) -> Result<Connection> {
        timeout(WAIT, async {
            let grant = Grant::default();
            let server = LocalDocuments {
                grant: grant.clone(),
            };
            let (a, b) = tokio::io::duplex(16 * 1024);
            let (client, server) = tokio::join!(().serve(a), server.serve(b));
            let client = client.map_err(|_| UNAVAILABLE)?;
            let server = server.map_err(|_| UNAVAILABLE)?;
            let tools = client.list_tools(None).await.map_err(|_| UNAVAILABLE)?;
            let [only] = tools.tools.as_slice() else {
                return Err(UNAVAILABLE);
            };
            if only.name != TOOL
                || only.annotations.as_ref().and_then(|a| a.read_only_hint) != Some(true)
                || tools.next_cursor.is_some()
            {
                return Err(UNAVAILABLE);
            }
            let id = self.next();
            *self.current.lock().map_err(|_| UNAVAILABLE)? = Some(Session {
                id,
                client,
                _server: server,
                selection: None,
                grant,
                reading: false,
            });
            Ok(Connection {
                session: id,
                tool: only.name.to_string(),
            })
        })
        .await
        .map_err(|_| UNAVAILABLE)?
    }
    pub fn disconnect(&self, id: u32) -> Result<()> {
        let mut state = self.current.lock().map_err(|_| UNAVAILABLE)?;
        if state.as_ref().is_some_and(|s| s.id == id) {
            state.take();
        }
        Ok(())
    }
    pub fn check(&self, id: u32) -> Result<()> {
        self.access(id, |s| if s.reading { Err(STALE) } else { Ok(()) })
    }
    // This takes a native picker result. Do not expose a Tauri command accepting a path.
    pub fn select(&self, id: u32, path: &Path) -> Result<Selection> {
        self.check(id)?;
        if !path.is_absolute() {
            return Err(INVALID);
        }
        #[cfg(windows)]
        local_drive(path)?;
        let name = path.file_name().and_then(|v| v.to_str()).ok_or(INVALID)?;
        let ext = path
            .extension()
            .and_then(|v| v.to_str())
            .ok_or(INVALID)?
            .to_ascii_lowercase();
        if !matches!(ext.as_str(), "txt" | "md" | "csv" | "ics") || name.contains(':') {
            return Err(INVALID);
        }
        let meta = path.symlink_metadata().map_err(|_| INVALID)?;
        if !meta.is_file() || meta.len() > MAX {
            return Err(INVALID);
        }
        let mut options = File::options();
        options.read(true);
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            use windows_sys::Win32::Storage::FileSystem::FILE_FLAG_OPEN_REPARSE_POINT;
            options.custom_flags(FILE_FLAG_OPEN_REPARSE_POINT);
        }
        let file = options.open(path).map_err(|_| INVALID)?;
        let info = file.metadata().map_err(|_| INVALID)?;
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            use windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT;
            if info.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
                return Err(INVALID);
            }
        }
        if !info.is_file() || info.len() > MAX {
            return Err(INVALID);
        }
        self.access(id, |s| {
            if s.reading {
                return Err(STALE);
            }
            let token = self.next();
            s.selection = Some((token, file));
            Ok(Selection {
                id: token,
                name: name.into(),
                bytes: info.len(),
            })
        })
    }
    pub fn clear(&self, id: u32) -> Result<()> {
        self.access(id, |s| {
            s.selection = None;
            Ok(())
        })
    }
    pub async fn read_once(&self, id: u32, token: u32) -> Result<String> {
        let peer = self.access(id, |s| {
            if s.reading || s.selection.as_ref().map(|(n, _)| *n) != Some(token) {
                return Err(STALE);
            }
            let (_, file) = s.selection.take().ok_or(STALE)?;
            *s.grant.lock().map_err(|_| UNAVAILABLE)? = Some(file);
            s.reading = true;
            Ok(s.client.peer().clone())
        })?;
        let response = timeout(WAIT, peer.call_tool(CallToolRequestParams::new(TOOL))).await;
        if response.is_err() {
            self.disconnect(id)?;
            return Err(UNAVAILABLE);
        }
        // Discard late responses if the user left Integrations during a read.
        self.access(id, |s| {
            s.reading = false;
            s.grant.lock().map_err(|_| UNAVAILABLE)?.take();
            Ok(())
        })?;
        let reply = response.map_err(|_| UNAVAILABLE)?.map_err(|_| FAILED)?;
        if reply.is_error == Some(true) || reply.content.len() != 1 {
            return Err(FAILED);
        }
        let text = reply.content[0].as_text().ok_or(FAILED)?.text.clone();
        if text.len() as u64 > MAX {
            return Err(FAILED);
        }
        Ok(text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, path::PathBuf};

    struct Example(PathBuf);
    impl Example {
        fn create(ext: &str, data: &[u8]) -> Self {
            static SEQ: AtomicU32 = AtomicU32::new(1);
            let name = format!(
                "san-docs-{}-{}.{}",
                std::process::id(),
                SEQ.fetch_add(1, Ordering::Relaxed),
                ext
            );
            let path = std::env::temp_dir().join(name);
            fs::write(&path, data).unwrap();
            Self(path)
        }
    }
    impl Drop for Example {
        fn drop(&mut self) {
            let _ = fs::remove_file(&self.0);
        }
    }

    #[tokio::test]
    async fn mcp_discovery_and_read_consume_the_handle_once() {
        fn assert_state<T: Send + Sync>() {}
        assert_state::<Documents>();
        let file = Example::create("MD", "\u{feff}# Test\nதமிழ் <b>text</b>".as_bytes());
        let docs = Documents::default();
        let info = docs.connect().await.unwrap();
        let id = info.session;
        assert_eq!(info.tool, "read_document");
        let selected = docs.select(id, &file.0).unwrap();
        assert!(!serde_json::to_string(&selected).unwrap().contains("தமிழ்"));
        assert_eq!(docs.read_once(id, selected.id + 1).await, Err(STALE));
        assert_eq!(
            docs.read_once(id, selected.id).await.unwrap(),
            "# Test\nதமிழ் <b>text</b>"
        );
        assert_eq!(docs.read_once(id, selected.id).await, Err(STALE));
        assert!(fs::read_to_string(&file.0).unwrap().starts_with('\u{feff}'));
        docs.disconnect(id).unwrap();
    }

    #[tokio::test]
    async fn reject_unapproved_calls_other_tools_and_path_arguments() {
        let file = Example::create("txt", b"private");
        let docs = Documents::default();
        let id = docs.connect().await.unwrap().session;
        let selected = docs.select(id, &file.0).unwrap();
        let peer = docs.access(id, |s| Ok(s.client.peer().clone())).unwrap();
        assert!(peer
            .call_tool(CallToolRequestParams::new(TOOL))
            .await
            .is_err());
        assert!(peer
            .call_tool(CallToolRequestParams::new("write_document"))
            .await
            .is_err());
        let args = json!({"path":"other.txt"}).as_object().unwrap().clone();
        assert!(peer
            .call_tool(CallToolRequestParams::new(TOOL).with_arguments(args))
            .await
            .is_err());
        docs.clear(id).unwrap();
        assert_eq!(docs.read_once(id, selected.id).await, Err(STALE));
    }

    #[tokio::test]
    async fn revoke_and_reconnect_invalidate_old_choices() {
        let file = Example::create("ics", b"BEGIN:VCALENDAR");
        let docs = Documents::default();
        let id = docs.connect().await.unwrap().session;
        let original = docs.select(id, &file.0).unwrap();
        let new = docs.select(id, &file.0).unwrap();
        assert_eq!(docs.read_once(id, original.id).await, Err(STALE));
        docs.disconnect(id).unwrap();
        assert!(docs.select(id, &file.0).is_err());
        assert_eq!(docs.read_once(id, new.id).await, Err(STALE));
        let fresh = docs.connect().await.unwrap().session;
        docs.disconnect(id).unwrap();
        assert_eq!(docs.read_once(fresh, new.id).await, Err(STALE));
        assert!(docs.check(fresh).is_ok());
    }

    #[tokio::test]
    async fn size_is_checked_again_when_a_selected_file_grows() {
        let file = Example::create("txt", b"small");
        let docs = Documents::default();
        let id = docs.connect().await.unwrap().session;
        let item = docs.select(id, &file.0).unwrap();
        fs::write(&file.0, vec![65; MAX as usize + 1]).unwrap();
        assert_eq!(docs.read_once(id, item.id).await, Err(FAILED));
    }

    #[tokio::test]
    async fn bounded_utf8_only_and_no_automatic_retries() {
        let docs = Documents::default();
        let id = docs.connect().await.unwrap().session;
        for file in [
            Example::create("exe", b"not allowed"),
            Example::create("txt", &vec![65; MAX as usize + 1]),
        ] {
            assert!(docs.select(id, &file.0).is_err());
        }
        for file in [
            Example::create("txt", &[0xff]),
            Example::create("md", b"a\0b"),
        ] {
            let item = docs.select(id, &file.0).unwrap();
            assert_eq!(docs.read_once(id, item.id).await, Err(FAILED));
            assert_eq!(docs.read_once(id, item.id).await, Err(STALE));
        }
        let file = Example::create("csv", &vec![65; MAX as usize]);
        let item = docs.select(id, &file.0).unwrap();
        assert_eq!(docs.read_once(id, item.id).await.unwrap().len() as u64, MAX);
    }
}
