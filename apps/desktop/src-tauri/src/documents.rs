use san_core::documents::{Connection, Documents, Selection};
use tauri::State;

#[tauri::command]
pub async fn connect_documents(docs: State<'_, Documents>) -> Result<Connection, &'static str> {
    docs.connect().await
}
#[tauri::command]
pub fn disconnect_documents(docs: State<Documents>, session: u32) -> Result<(), &'static str> {
    docs.disconnect(session)
}
#[tauri::command]
pub async fn choose_document(
    docs: State<'_, Documents>,
    session: u32,
) -> Result<Option<Selection>, &'static str> {
    docs.check(session)?;
    #[cfg(windows)]
    {
        let chosen = rfd::AsyncFileDialog::new()
            .set_title("Select one document for SAN AI")
            .add_filter("Text and exports", &["txt", "md", "csv", "ics"])
            .pick_file()
            .await;
        match chosen {
            None => Ok(None),
            Some(file) => docs.select(session, file.path()).map(Some),
        }
    }
    #[cfg(not(windows))]
    Err("The document picker requires Windows.")
}
#[tauri::command]
pub async fn read_document_once(
    docs: State<'_, Documents>,
    session: u32,
    token: u32,
) -> Result<String, &'static str> {
    docs.read_once(session, token).await
}
#[tauri::command]
pub fn clear_document(docs: State<Documents>, session: u32) -> Result<(), &'static str> {
    docs.clear(session)
}
