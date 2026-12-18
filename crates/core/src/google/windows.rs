//! Current Windows user, local-machine persistence. No plaintext fallback.
use super::*;
use std::{
    io::Read,
    os::windows::fs::{MetadataExt, OpenOptionsExt},
    path::Path,
    ptr,
};
use windows_sys::Win32::{
    Foundation::{GetLastError, ERROR_NOT_FOUND},
    Security::Credentials::*,
    Storage::FileSystem::{FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_OPEN_REPARSE_POINT},
    UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL},
};

const VAULT: &str =
    "Windows Credential Manager is unavailable. Check your Windows account and retry.";
const BAD_FILE: &str = "Select a local Google Desktop client JSON file up to 32 KiB.";
const NAME: &str = "app.sanai.desktop.google";

fn wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(Some(0)).collect()
}

pub(crate) struct Vault(Vec<u16>);
impl Vault {
    pub(crate) fn new(name: &str) -> Self {
        Self(wide(name))
    }
    pub(crate) fn read<T: serde::de::DeserializeOwned>(&self) -> Result<Option<T>> {
        let mut raw = ptr::null_mut();
        // SAFETY: the target is NUL terminated. CredRead allocates one buffer on success.
        unsafe {
            if CredReadW(self.0.as_ptr(), CRED_TYPE_GENERIC, 0, &mut raw) == 0 {
                return if GetLastError() == ERROR_NOT_FOUND {
                    Ok(None)
                } else {
                    Err(VAULT)
                };
            }
            let size = (*raw).CredentialBlobSize;
            let blob = (*raw).CredentialBlob;
            let result = if blob.is_null() || size == 0 || size > CRED_MAX_CREDENTIAL_BLOB_SIZE {
                Err(VAULT)
            } else {
                serde_json::from_slice(std::slice::from_raw_parts(blob, size as usize))
                    .map(Some)
                    .map_err(|_| VAULT)
            };
            CredFree(raw.cast());
            result
        }
    }
    pub(crate) fn save(&mut self, account: &impl Serialize) -> Result<()> {
        let mut bytes = serde_json::to_vec(account).map_err(|_| VAULT)?;
        if bytes.len() > CRED_MAX_CREDENTIAL_BLOB_SIZE as usize {
            return Err(VAULT);
        }
        let mut name = wide("SAN AI");
        let credential = CREDENTIALW {
            Type: CRED_TYPE_GENERIC,
            TargetName: self.0.as_mut_ptr(),
            UserName: name.as_mut_ptr(),
            CredentialBlob: bytes.as_mut_ptr(),
            CredentialBlobSize: bytes.len() as u32,
            Persist: CRED_PERSIST_LOCAL_MACHINE,
            ..Default::default()
        };
        // SAFETY: both strings and the bounded byte buffer live through the synchronous write.
        if unsafe { CredWriteW(&credential, 0) } == 0 {
            return Err(VAULT);
        }
        Ok(())
    }
    pub(crate) fn clear(&self) -> Result<()> {
        // SAFETY: the target is a live NUL-terminated string.
        unsafe {
            if CredDeleteW(self.0.as_ptr(), CRED_TYPE_GENERIC, 0) == 0
                && GetLastError() != ERROR_NOT_FOUND
            {
                return Err(VAULT);
            }
        }
        Ok(())
    }
}

pub fn saved() -> Result<Option<Account>> {
    Vault(wide(NAME)).read()
}
pub fn forget() -> Result<()> {
    Vault(wide(NAME)).clear()
}

fn open_login(url: &str) -> bool {
    if !url.starts_with("https://accounts.google.com/o/oauth2/v2/auth?") {
        return false;
    }
    let url = wide(url);
    // SAFETY: fixed HTTPS destination, no arguments, no shell command or user-supplied path.
    let result = unsafe {
        ShellExecuteW(
            ptr::null_mut(),
            ptr::null(),
            url.as_ptr(),
            ptr::null(),
            ptr::null(),
            SW_SHOWNORMAL,
        )
    };
    result as isize > 32
}

pub(crate) fn local_file(path: &Path, extension: &str, limit: u64) -> Result<Vec<u8>> {
    crate::documents::local_drive(path).map_err(|_| BAD_FILE)?;
    if !path
        .extension()
        .is_some_and(|s| s.eq_ignore_ascii_case(extension))
    {
        return Err(BAD_FILE);
    }
    let file = std::fs::File::options()
        .read(true)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)
        .map_err(|_| BAD_FILE)?;
    let meta = file.metadata().map_err(|_| BAD_FILE)?;
    if !meta.is_file()
        || meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
        || meta.len() > limit
    {
        return Err(BAD_FILE);
    }
    let mut data = Vec::new();
    file.take(limit + 1)
        .read_to_end(&mut data)
        .map_err(|_| BAD_FILE)?;
    if data.len() as u64 > limit {
        return Err(BAD_FILE);
    }
    Ok(data)
}

pub async fn connect(path: &Path, access: Access) -> Result<Access> {
    let data = local_file(path, "json", 32768)?;
    let account = authorize(&data, access, open_login).await?;
    Vault(wide(NAME)).save(&account)?;
    Ok(access)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn windows_private_credential_round_trip() {
        let mut nonce = [0u8; 16];
        getrandom::fill(&mut nonce).unwrap();
        let mut vault = Vault(wide(&format!("{NAME}.test.{nonce:x?}")));
        let example: Account = serde_json::from_value(serde_json::json!({
            "client":{"client_id":"fixture","client_secret":"fixture"},
            "refresh_token":"fixture","access":{"gmail":true,"calendar":false}
        }))
        .unwrap();
        assert!(vault.read::<Account>().unwrap().is_none());
        vault.save(&example).unwrap();
        let loaded = vault.read::<Account>();
        vault.clear().unwrap();
        assert!(loaded.unwrap().unwrap().access.gmail);
        assert!(vault.read::<Account>().unwrap().is_none());
    }
}
