//! Bounded native file attachment selection for QiCut's AI workspace.

use std::{
    ffi::OsString,
    fs,
    mem::size_of,
    os::windows::{ffi::OsStringExt, fs::MetadataExt},
    path::{Path, PathBuf},
    slice,
};

use super::qicut_agent_runtime::{
    QICUT_AGENT_MAX_TEXT_DOCUMENT_BYTES, QICUT_AGENT_MAX_VISUAL_INPUT_BYTES,
    QiCutAgentTextAttachment, qicut_agent_prepare_text_attachment_named,
};
use windows_sys::Win32::{
    Foundation::HWND,
    System::{
        DataExchange::{CloseClipboard, GetClipboardData, OpenClipboard},
        Memory::{GlobalLock, GlobalSize, GlobalUnlock},
        Ole::{CF_DIB, CF_DIBV5},
    },
    UI::Controls::Dialogs::{
        GetOpenFileNameW, OFN_ALLOWMULTISELECT, OFN_EXPLORER, OFN_FILEMUSTEXIST, OFN_NOCHANGEDIR,
        OFN_PATHMUSTEXIST, OPENFILENAMEW,
    },
    UI::Shell::{DragAcceptFiles, DragFinish, DragQueryFileW, HDROP},
};

pub(super) unsafe fn qicut_agent_choose_files(owner: HWND) -> Option<Vec<PathBuf>> {
    let mut filename = vec![0_u16; 32_768];
    let filter = qicut_agent_wide(
        "Images and text files\0*.png;*.jpg;*.jpeg;*.webp;*.txt;*.md;*.mdx;*.csv;*.tsv;*.json;*.jsonl;*.yaml;*.yml;*.toml;*.xml;*.html;*.htm;*.css;*.js;*.jsx;*.ts;*.tsx;*.rs;*.py;*.go;*.java;*.cs;*.cpp;*.h;*.sql;*.sh;*.ps1;*.bat;*.log;*.vtt;*.srt;*.svg;*.ini;*.cfg;*.docx;*.pdf\0Images\0*.png;*.jpg;*.jpeg;*.webp\0All files\0*.*\0",
    );
    let mut dialog = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: owner,
        lpstrFilter: filter.as_ptr(),
        lpstrFile: filename.as_mut_ptr(),
        nMaxFile: filename.len() as u32,
        Flags: OFN_ALLOWMULTISELECT
            | OFN_EXPLORER
            | OFN_FILEMUSTEXIST
            | OFN_NOCHANGEDIR
            | OFN_PATHMUSTEXIST,
        ..OPENFILENAMEW::default()
    };
    if unsafe { GetOpenFileNameW(&mut dialog) } == 0 {
        return None;
    }
    let mut entries = filename
        .split(|unit| *unit == 0)
        .take_while(|entry| !entry.is_empty())
        .map(|entry| PathBuf::from(OsString::from_wide(entry)));
    let first = entries.next()?;
    let names = entries.collect::<Vec<_>>();
    if names.is_empty() {
        Some(vec![first])
    } else {
        Some(names.into_iter().map(|name| first.join(name)).collect())
    }
}

pub(super) unsafe fn qicut_agent_enable_file_drop(hwnd: HWND) {
    unsafe { DragAcceptFiles(hwnd, 1) };
}

pub(super) unsafe fn qicut_agent_take_dropped_files(drop: HDROP) -> Vec<PathBuf> {
    if drop.is_null() {
        return Vec::new();
    }
    let file_count = unsafe { DragQueryFileW(drop, u32::MAX, std::ptr::null_mut(), 0) };
    let mut paths = Vec::with_capacity(file_count.min(21) as usize);
    for index in 0..file_count.min(21) {
        let length = unsafe { DragQueryFileW(drop, index, std::ptr::null_mut(), 0) } as usize;
        if length == 0 {
            continue;
        }
        let mut filename = vec![0_u16; length.saturating_add(1)];
        let copied =
            unsafe { DragQueryFileW(drop, index, filename.as_mut_ptr(), filename.len() as u32) }
                as usize;
        if copied > 0 && copied <= filename.len() {
            filename.truncate(copied);
            paths.push(PathBuf::from(OsString::from_wide(&filename)));
        }
    }
    unsafe { DragFinish(drop) };
    paths
}

pub(super) fn qicut_agent_prepare_folder_context(
    root: &Path,
) -> Result<QiCutAgentTextAttachment, String> {
    const QICUT_AGENT_FOLDER_MAX_ENTRIES: usize = 8_192;
    const QICUT_AGENT_FOLDER_MAX_FILES: usize = 512;
    const QICUT_AGENT_FOLDER_MAX_DEPTH: usize = 16;
    const QICUT_AGENT_FOLDER_FILE_BYTES: usize = 32 << 10;
    const QICUT_AGENT_FOLDER_CONTEXT_BYTES: usize = 256 << 10;

    let metadata = fs::symlink_metadata(root)
        .map_err(|error| format!("QiCut could not inspect the dropped folder: {error}"))?;
    if !metadata.is_dir() || qicut_agent_is_reparse_point(&metadata) {
        return Err("Drop a regular folder; QiCut does not follow folder links".to_owned());
    }
    let mut directories = vec![(root.to_path_buf(), 0_usize)];
    let mut text_files = Vec::<(String, PathBuf)>::new();
    let mut visited_entries = 0_usize;
    let mut truncated = false;

    while let Some((directory, depth)) = directories.pop() {
        if depth >= QICUT_AGENT_FOLDER_MAX_DEPTH {
            truncated = true;
            continue;
        }
        let Ok(directory_entries) = fs::read_dir(&directory) else {
            truncated = true;
            continue;
        };
        let mut entries = Vec::new();
        for entry in directory_entries {
            visited_entries = visited_entries.saturating_add(1);
            if visited_entries > QICUT_AGENT_FOLDER_MAX_ENTRIES {
                truncated = true;
                break;
            }
            match entry {
                Ok(entry) => entries.push(entry),
                Err(_) => truncated = true,
            }
        }
        entries.sort_by_key(|entry| entry.file_name());

        let mut discovered_directories = Vec::new();
        for entry in entries {
            let name = entry.file_name();
            let name_text = name.to_string_lossy();
            let lower_name = name_text.to_ascii_lowercase();
            let path = entry.path();
            let Ok(metadata) = fs::symlink_metadata(&path) else {
                truncated = true;
                continue;
            };
            if qicut_agent_is_reparse_point(&metadata) || qicut_agent_is_hidden(&metadata) {
                truncated = true;
                continue;
            }
            if metadata.is_dir() {
                if qicut_agent_folder_directory_is_ignored(&lower_name) {
                    truncated = true;
                    continue;
                }
                discovered_directories.push((path, depth.saturating_add(1)));
            } else if metadata.is_file() {
                if qicut_agent_folder_text_file_is_supported(&path, &lower_name) {
                    let relative = path
                        .strip_prefix(root)
                        .unwrap_or(&path)
                        .components()
                        .map(|component| component.as_os_str().to_string_lossy())
                        .collect::<Vec<_>>()
                        .join("/");
                    text_files.push((relative, path));
                    if text_files.len() >= QICUT_AGENT_FOLDER_MAX_FILES {
                        truncated = true;
                        break;
                    }
                } else {
                    truncated = true;
                }
            } else {
                truncated = true;
            }
        }
        discovered_directories.reverse();
        directories.extend(discovered_directories);
        if visited_entries > QICUT_AGENT_FOLDER_MAX_ENTRIES
            || text_files.len() >= QICUT_AGENT_FOLDER_MAX_FILES
        {
            break;
        }
    }

    text_files.sort_by_key(|(relative, _)| {
        let lower = relative.to_ascii_lowercase();
        let file_name = lower.rsplit('/').next().unwrap_or(&lower);
        let priority = if matches!(
            file_name,
            "agents.md" | "claude.md" | "readme.md" | "cargo.toml" | "package.json" | "go.mod"
        ) {
            0
        } else if file_name.ends_with(".md") || file_name.ends_with(".mdx") {
            1
        } else {
            2
        };
        (priority, relative.matches('/').count(), lower)
    });

    let folder_name = root
        .file_name()
        .map(|name| name.to_string_lossy())
        .filter(|name| !name.trim().is_empty())
        .map(|name| qicut_agent_bounded_folder_name(&name))
        .unwrap_or_else(|| "folder".to_owned());
    let mut context = format!("Folder context: {folder_name}\n");
    let mut included_files = 0_usize;
    for (relative, path) in text_files {
        let Ok(document) = qicut_agent_prepare_text_attachment_named(&path, Some(&relative)) else {
            truncated = true;
            continue;
        };
        let mut body = document.text;
        let mut file_truncated = false;
        if body.len() > QICUT_AGENT_FOLDER_FILE_BYTES {
            let mut end = QICUT_AGENT_FOLDER_FILE_BYTES;
            while !body.is_char_boundary(end) {
                end -= 1;
            }
            body.truncate(end);
            body.push_str("\n[QiCut omitted the rest of this file at the folder-context limit.]\n");
            file_truncated = true;
        }
        let section = format!("\n--- FILE: {relative} ---\n{body}");
        if context
            .len()
            .saturating_add(section.len())
            .saturating_add(128)
            > QICUT_AGENT_FOLDER_CONTEXT_BYTES
        {
            truncated = true;
            continue;
        }
        context.push_str(&section);
        included_files = included_files.saturating_add(1);
        truncated |= file_truncated;
    }
    if included_files == 0 {
        return Err(
            "The dropped folder has no supported, readable text or source files within QiCut's limits"
                .to_owned(),
        );
    }
    if truncated {
        context.push_str("\n[QiCut omitted hidden, linked, generated, sensitive, unsupported, unreadable, oversized, or over-limit folder content.]\n");
    }
    if context.len() > QICUT_AGENT_MAX_TEXT_DOCUMENT_BYTES {
        return Err("Folder context exceeds QiCut's 256 KiB per-document limit".to_owned());
    }
    let source_bytes = context.len();
    let file_name = format!("folder: {folder_name}");
    Ok(QiCutAgentTextAttachment {
        file_name,
        text: context,
        source_bytes,
    })
}

fn qicut_agent_is_reparse_point(metadata: &fs::Metadata) -> bool {
    metadata.file_attributes() & 0x400 != 0
}

fn qicut_agent_is_hidden(metadata: &fs::Metadata) -> bool {
    metadata.file_attributes() & (0x2 | 0x4) != 0
}

fn qicut_agent_bounded_folder_name(name: &str) -> String {
    let mut bounded = String::new();
    for character in name.chars().filter(|character| !character.is_control()) {
        if bounded.len().saturating_add(character.len_utf8()) > 120 {
            break;
        }
        bounded.push(character);
    }
    if bounded.trim().is_empty() {
        "folder".to_owned()
    } else {
        bounded
    }
}

fn qicut_agent_folder_directory_is_ignored(name: &str) -> bool {
    matches!(
        name,
        ".git"
            | ".hg"
            | ".svn"
            | ".next"
            | ".nuxt"
            | ".turbo"
            | ".cache"
            | ".venv"
            | "venv"
            | "node_modules"
            | "target"
            | "dist"
            | "build"
            | "coverage"
            | "vendor"
            | "out"
    ) || name.starts_with('.')
}

fn qicut_agent_folder_text_file_is_supported(path: &Path, lower_name: &str) -> bool {
    if matches!(
        lower_name,
        ".npmrc"
            | ".pypirc"
            | ".netrc"
            | ".git-credentials"
            | "credentials.json"
            | "secrets.json"
            | "token.json"
            | "auth.json"
            | "oauth.json"
            | "service-account.json"
    ) || lower_name.contains("credential")
        || lower_name.contains("secret")
        || lower_name.contains("password")
        || lower_name.starts_with("id_rsa")
        || lower_name.starts_with("id_ed25519")
        || lower_name.starts_with("id_ecdsa")
        || lower_name == ".env"
        || lower_name.starts_with(".env.")
        || lower_name.starts_with(".env-")
    {
        return false;
    }
    let extension = path
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    if matches!(
        extension.as_str(),
        "pem" | "key" | "p12" | "pfx" | "keystore"
    ) {
        return false;
    }
    if lower_name.starts_with('.') {
        return matches!(
            lower_name,
            ".gitignore" | ".gitattributes" | ".editorconfig"
        );
    }
    matches!(
        extension.as_str(),
        "txt"
            | "md"
            | "mdx"
            | "csv"
            | "tsv"
            | "json"
            | "jsonl"
            | "yaml"
            | "yml"
            | "toml"
            | "xml"
            | "html"
            | "htm"
            | "css"
            | "js"
            | "jsx"
            | "ts"
            | "tsx"
            | "rs"
            | "py"
            | "go"
            | "java"
            | "cs"
            | "cpp"
            | "h"
            | "sql"
            | "sh"
            | "ps1"
            | "bat"
            | "log"
            | "vtt"
            | "srt"
            | "svg"
            | "ini"
            | "cfg"
            | "docx"
            | "pdf"
    )
}

pub(super) unsafe fn qicut_agent_read_clipboard_image(owner: HWND) -> Result<Vec<u8>, String> {
    if unsafe { OpenClipboard(owner) } == 0 {
        return Err("QiCut could not open the Windows clipboard".to_owned());
    }
    let _clipboard = QiCutAgentClipboardGuard;
    let handle = [CF_DIBV5, CF_DIB]
        .into_iter()
        .map(|format| unsafe { GetClipboardData(u32::from(format)) })
        .find(|handle| !handle.is_null())
        .ok_or_else(|| "The clipboard does not contain a supported DIB image".to_owned())?;
    let size = unsafe { GlobalSize(handle) };
    if !(40..=QICUT_AGENT_MAX_VISUAL_INPUT_BYTES).contains(&size) {
        return Err("The clipboard image is empty or exceeds the 16 MiB input limit".to_owned());
    }
    let locked = unsafe { GlobalLock(handle) }.cast::<u8>();
    if locked.is_null() {
        return Err("QiCut could not read the Windows clipboard image".to_owned());
    }
    let _memory = QiCutAgentGlobalUnlockGuard { handle };
    let dib = unsafe { slice::from_raw_parts(locked, size) };
    qicut_agent_bmp_from_dib(dib)
}

fn qicut_agent_bmp_from_dib(dib: &[u8]) -> Result<Vec<u8>, String> {
    if dib.len() < 40 {
        return Err("The clipboard image has an incomplete DIB header".to_owned());
    }
    let header_size = qicut_agent_u32_at(dib, 0)? as usize;
    if !matches!(header_size, 40 | 52 | 56 | 108 | 124) || header_size > dib.len() {
        return Err("The clipboard image uses an unsupported DIB header".to_owned());
    }
    let signed_width = qicut_agent_i32_at(dib, 4)?;
    let height = qicut_agent_i32_at(dib, 8)?;
    if signed_width <= 0 {
        return Err("The clipboard image has an invalid DIB width".to_owned());
    }
    let width = signed_width as u32;
    let height = height.unsigned_abs();
    if width == 0
        || height == 0
        || width > 16_384
        || height > 16_384
        || u64::from(width) * u64::from(height) > 100_000_000
        || qicut_agent_u16_at(dib, 12)? != 1
    {
        return Err(
            "The clipboard image exceeds QiCut's supported dimension or pixel limits".to_owned(),
        );
    }
    let bit_count = qicut_agent_u16_at(dib, 14)?;
    if !matches!(bit_count, 1 | 2 | 4 | 8 | 16 | 24 | 32) {
        return Err("The clipboard image uses an unsupported pixel format".to_owned());
    }
    let compression = qicut_agent_u32_at(dib, 16)?;
    if !matches!(compression, 0 | 3) {
        return Err("The clipboard image uses unsupported DIB compression".to_owned());
    }
    if compression == 3 && !matches!(bit_count, 16 | 32) {
        return Err("The clipboard image has an invalid bit-field pixel format".to_owned());
    }
    if header_size >= 124
        && (qicut_agent_u32_at(dib, 112)? != 0 || qicut_agent_u32_at(dib, 116)? != 0)
    {
        return Err(
            "Clipboard images with embedded color profiles are not supported yet".to_owned(),
        );
    }

    let mut pixel_offset = header_size;
    if compression == 3 && header_size == 40 {
        pixel_offset = pixel_offset.saturating_add(12);
    }
    let color_count = qicut_agent_u32_at(dib, 32)?;
    let color_count = if color_count == 0 && bit_count <= 8 {
        1_usize << bit_count
    } else {
        usize::try_from(color_count).unwrap_or(usize::MAX)
    };
    if color_count > 0 {
        pixel_offset = pixel_offset.saturating_add(color_count.saturating_mul(4));
    }
    let row_bits = u64::from(width) * u64::from(bit_count);
    let row_bytes = row_bits.div_ceil(32).saturating_mul(4);
    let pixel_bytes = row_bytes.saturating_mul(u64::from(height));
    if pixel_offset > dib.len()
        || u64::try_from(pixel_offset)
            .unwrap_or(u64::MAX)
            .saturating_add(pixel_bytes)
            > dib.len() as u64
    {
        return Err("The clipboard image pixel data is truncated".to_owned());
    }
    let normalize_extended_bitfields = compression == 3 && header_size > 56;
    let normalized_dib_len = if normalize_extended_bitfields {
        dib.len().checked_sub(header_size - 56)
    } else {
        Some(dib.len())
    }
    .ok_or_else(|| "The clipboard image header is invalid".to_owned())?;
    let normalized_pixel_offset = if normalize_extended_bitfields {
        56_usize.saturating_add(pixel_offset.saturating_sub(header_size))
    } else {
        pixel_offset
    };
    let file_size = normalized_dib_len
        .checked_add(14)
        .and_then(|size| u32::try_from(size).ok())
        .ok_or_else(|| "The clipboard image is too large to decode".to_owned())?;
    let file_pixel_offset = 14_usize
        .checked_add(normalized_pixel_offset)
        .and_then(|offset| u32::try_from(offset).ok())
        .ok_or_else(|| "The clipboard image header is invalid".to_owned())?;
    let mut bmp = Vec::with_capacity(usize::try_from(file_size).unwrap_or(0));
    bmp.extend_from_slice(b"BM");
    bmp.extend_from_slice(&file_size.to_le_bytes());
    bmp.extend_from_slice(&[0; 4]);
    bmp.extend_from_slice(&file_pixel_offset.to_le_bytes());
    if normalize_extended_bitfields {
        bmp.extend_from_slice(&dib[..56]);
        bmp[14..18].copy_from_slice(&56_u32.to_le_bytes());
        bmp.extend_from_slice(&dib[header_size..]);
    } else {
        bmp.extend_from_slice(dib);
    }
    Ok(bmp)
}

fn qicut_agent_u16_at(bytes: &[u8], offset: usize) -> Result<u16, String> {
    let value = bytes
        .get(offset..offset.saturating_add(2))
        .ok_or_else(|| "The clipboard image has an incomplete DIB header".to_owned())?;
    Ok(u16::from_le_bytes([value[0], value[1]]))
}

fn qicut_agent_u32_at(bytes: &[u8], offset: usize) -> Result<u32, String> {
    let value = bytes
        .get(offset..offset.saturating_add(4))
        .ok_or_else(|| "The clipboard image has an incomplete DIB header".to_owned())?;
    Ok(u32::from_le_bytes([value[0], value[1], value[2], value[3]]))
}

fn qicut_agent_i32_at(bytes: &[u8], offset: usize) -> Result<i32, String> {
    Ok(qicut_agent_u32_at(bytes, offset)? as i32)
}

struct QiCutAgentClipboardGuard;

impl Drop for QiCutAgentClipboardGuard {
    fn drop(&mut self) {
        unsafe { CloseClipboard() };
    }
}

struct QiCutAgentGlobalUnlockGuard {
    handle: windows_sys::Win32::Foundation::HGLOBAL,
}

impl Drop for QiCutAgentGlobalUnlockGuard {
    fn drop(&mut self) {
        unsafe { GlobalUnlock(self.handle) };
    }
}

fn qicut_agent_wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(Some(0)).collect()
}
