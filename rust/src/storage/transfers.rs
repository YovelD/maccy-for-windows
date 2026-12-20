use super::{Result, files, invalid};
use sha2::{Digest, Sha256};
use std::{
    fs,
    path::{Path, PathBuf},
    time::Duration,
};
use uuid::Uuid;

/// Short-lived, explicitly requested exports for apps that accept only files.
/// The clipboard history itself never uses this unencrypted directory.
pub struct TransferFiles(PathBuf);

impl TransferFiles {
    pub(super) fn for_profile(path: &Path) -> Self {
        let hash = Sha256::digest(path.to_string_lossy().to_uppercase().as_bytes());
        let suffix = hash[..12]
            .iter()
            .map(|b| format!("-{b:02X}"))
            .collect::<String>();
        Self(std::env::temp_dir().join(format!("Maccy-Transfers{suffix}")))
    }

    pub fn create(&self, bytes: &[u8], extension: &str) -> Result<PathBuf> {
        if !matches!(extension, ".png" | ".txt") {
            return Err(invalid());
        }
        fs::create_dir_all(&self.0)?;
        let path = self
            .0
            .join(format!("Maccy-{}{extension}", Uuid::new_v4().simple()));
        files::create(&path, bytes)?;
        Ok(path)
    }

    pub fn clean(&self, all: bool) {
        let Ok(files) = fs::read_dir(&self.0) else {
            return;
        };
        for file in files.flatten() {
            let path = file.path();
            if !matches!(
                path.extension().and_then(|s| s.to_str()),
                Some("txt" | "png")
            ) {
                continue;
            }
            let id = path
                .file_stem()
                .and_then(|s| s.to_str())
                .and_then(|s| s.strip_prefix("Maccy-"));
            if !id.is_some_and(|s| s.len() == 32 && Uuid::parse_str(s).is_ok()) {
                continue;
            }
            let expired = file
                .metadata()
                .and_then(|m| m.modified())
                .ok()
                .and_then(|t| t.elapsed().ok())
                .is_some_and(|age| age >= Duration::from_secs(120));
            if all || expired {
                Self::discard(&path);
            }
        }
    }

    pub fn discard(file: &Path) {
        let _ = fs::remove_file(file);
    }
}

impl Drop for TransferFiles {
    fn drop(&mut self) {
        self.clean(true);
    }
}
