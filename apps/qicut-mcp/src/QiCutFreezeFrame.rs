//! Isolated render inputs and bounded temporary output used by native freeze-frame edits.

use std::{fs, path::Path, path::PathBuf};

const QICUT_FREEZE_FRAME_MAX_BYTES: u64 = 64 * 1024 * 1024;

pub fn qicut_freeze_frame_render_name() -> Result<String, String> {
    let mut nonce = [0_u8; 16];
    getrandom::fill(&mut nonce)
        .map_err(|error| format!("could not create a QiCut freeze-frame filename: {error}"))?;
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut filename = String::from("QiCut-FreezeFrame-");
    for byte in nonce {
        filename.push(char::from(HEX[usize::from(byte >> 4)]));
        filename.push(char::from(HEX[usize::from(byte & 0x0f)]));
    }
    filename.push_str(".png");
    Ok(filename)
}

pub fn qicut_validate_freeze_frame_png(path: &Path) -> Result<u64, String> {
    let metadata = fs::symlink_metadata(path)
        .map_err(|error| format!("QiCut did not create the rendered freeze frame: {error}"))?;
    if !metadata.is_file() || metadata.file_type().is_symlink() {
        return Err("QiCut freeze-frame output must be a regular local file".to_owned());
    }
    if metadata.len() == 0 || metadata.len() > QICUT_FREEZE_FRAME_MAX_BYTES {
        return Err(format!(
            "freeze-frame PNG must contain 1-{QICUT_FREEZE_FRAME_MAX_BYTES} bytes"
        ));
    }
    Ok(metadata.len())
}

pub struct QiCutFreezeFrameArtifact {
    path: PathBuf,
}

impl QiCutFreezeFrameArtifact {
    pub fn new(path: PathBuf) -> Self {
        Self { path }
    }
}

impl Drop for QiCutFreezeFrameArtifact {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}
