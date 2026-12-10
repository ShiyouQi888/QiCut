//! Versioned, checksummed portable QiCut project packages.

use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
};

use qicut_project::{QICUT_SCHEMA_VERSION, QiCutProject};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tempfile::{Builder, NamedTempFile, TempDir};
use thiserror::Error;

const QICUT_PACKAGE_MAGIC: &[u8; 8] = b"QICUTPK1";
const QICUT_PACKAGE_FORMAT_ID: &str = "qicut.project-package";
const QICUT_PACKAGE_FORMAT_VERSION: u32 = 1;
const QICUT_PACKAGE_HEADER_MAX_BYTES: usize = 32 << 20;
const QICUT_PACKAGE_MANIFEST_MAX_BYTES: usize = 64 << 20;
const QICUT_PACKAGE_FILE_LIMIT: usize = 20_000;
const QICUT_PACKAGE_TOTAL_MAX_BYTES: u64 = 256 << 30;
const QICUT_PACKAGE_COPY_CHUNK_BYTES: usize = 128 << 10;

#[derive(Clone, Debug, Serialize)]
pub struct QiCutProjectPackageExport {
    pub format_version: u32,
    pub project_id: String,
    pub file_count: usize,
    pub total_bytes: u64,
    pub package_path: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct QiCutProjectPackageImport {
    pub format_version: u32,
    pub project_id: String,
    pub source_project_id: String,
    pub file_count: usize,
    pub total_bytes: u64,
    pub destination_directory: PathBuf,
    pub manifest_path: PathBuf,
}

#[derive(Debug, Error)]
pub enum QiCutProjectPackageError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("package metadata JSON error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("invalid QiCut project package: {0}")]
    Invalid(String),
    #[error("project package destination already exists: {0}")]
    DestinationExists(PathBuf),
}

#[derive(Clone, Debug, Deserialize, Serialize)]
struct QiCutProjectPackageHeader {
    format_id: String,
    format_version: u32,
    project_id: String,
    files: Vec<QiCutProjectPackageEntry>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
struct QiCutProjectPackageEntry {
    path: String,
    size: u64,
    sha256: String,
}

enum QiCutProjectPackageSource {
    Bytes(Vec<u8>),
    File(PathBuf),
}

struct QiCutProjectPackageItem {
    source: QiCutProjectPackageSource,
    entry: QiCutProjectPackageEntry,
}

pub(crate) struct QiCutProjectPackageExtract {
    pub staging: TempDir,
    pub project: QiCutProject,
    pub report: QiCutProjectPackageImport,
}

pub(crate) fn qicut_fresh_import_project_id() -> Result<String, QiCutProjectPackageError> {
    let mut random = [0_u8; 16];
    getrandom::fill(&mut random).map_err(|error| {
        QiCutProjectPackageError::Invalid(format!(
            "could not create a unique project identity: {error}"
        ))
    })?;
    Ok(format!("qicut-import-{}", qicut_digest_hex(&random)))
}

pub(crate) fn qicut_write_project_package(
    package_path: &Path,
    project: &QiCutProject,
    file_sources: &[(String, PathBuf)],
) -> Result<QiCutProjectPackageExport, QiCutProjectPackageError> {
    if !qicut_is_project_package_path(package_path) {
        return Err(QiCutProjectPackageError::Invalid(
            "package output filename must end in .qicutpkg".to_owned(),
        ));
    }
    let manifest_bytes = serde_json::to_vec_pretty(project)?;
    if manifest_bytes.len() > QICUT_PACKAGE_MANIFEST_MAX_BYTES {
        return Err(QiCutProjectPackageError::Invalid(format!(
            "project manifest exceeds the {} MiB package limit",
            QICUT_PACKAGE_MANIFEST_MAX_BYTES >> 20
        )));
    }

    let mut sources = BTreeMap::new();
    sources.insert(
        "QiCut.project.json".to_owned(),
        QiCutProjectPackageSource::Bytes(manifest_bytes),
    );
    for (relative_path, source_path) in file_sources {
        qicut_package_path_is_valid(relative_path)?;
        if sources
            .insert(
                relative_path.clone(),
                QiCutProjectPackageSource::File(source_path.clone()),
            )
            .is_some()
        {
            return Err(QiCutProjectPackageError::Invalid(format!(
                "duplicate package path: {relative_path}"
            )));
        }
    }
    if sources.len() > QICUT_PACKAGE_FILE_LIMIT {
        return Err(QiCutProjectPackageError::Invalid(format!(
            "project package exceeds the {QICUT_PACKAGE_FILE_LIMIT}-file limit"
        )));
    }

    let mut items = Vec::with_capacity(sources.len());
    let mut total_payload_bytes = 0_u64;
    for (path, source) in sources {
        let (size, sha256) = match &source {
            QiCutProjectPackageSource::Bytes(bytes) => (bytes.len() as u64, qicut_sha256(bytes)),
            QiCutProjectPackageSource::File(source_path) => qicut_hash_source_file(source_path)?,
        };
        total_payload_bytes = total_payload_bytes
            .checked_add(size)
            .filter(|total| *total <= QICUT_PACKAGE_TOTAL_MAX_BYTES)
            .ok_or_else(|| {
                QiCutProjectPackageError::Invalid(format!(
                    "project package exceeds the {} GiB size limit",
                    QICUT_PACKAGE_TOTAL_MAX_BYTES >> 30
                ))
            })?;
        items.push(QiCutProjectPackageItem {
            entry: QiCutProjectPackageEntry {
                path: path.clone(),
                size,
                sha256,
            },
            source,
        });
    }

    let header = QiCutProjectPackageHeader {
        format_id: QICUT_PACKAGE_FORMAT_ID.to_owned(),
        format_version: QICUT_PACKAGE_FORMAT_VERSION,
        project_id: project.project_id.clone(),
        files: items.iter().map(|item| item.entry.clone()).collect(),
    };
    let header_bytes = serde_json::to_vec(&header)?;
    if header_bytes.len() > QICUT_PACKAGE_HEADER_MAX_BYTES {
        return Err(QiCutProjectPackageError::Invalid(format!(
            "package index exceeds the {} MiB limit",
            QICUT_PACKAGE_HEADER_MAX_BYTES >> 20
        )));
    }

    let parent = package_path
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent)?;
    let parent = fs::canonicalize(parent)?;
    let filename = package_path.file_name().ok_or_else(|| {
        QiCutProjectPackageError::Invalid("package output must name a file".to_owned())
    })?;
    let output_path = parent.join(filename);
    match fs::symlink_metadata(&output_path) {
        Ok(_) => return Err(QiCutProjectPackageError::DestinationExists(output_path)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(QiCutProjectPackageError::Io(error)),
    }

    let mut temporary = NamedTempFile::new_in(&parent)?;
    temporary.write_all(QICUT_PACKAGE_MAGIC)?;
    temporary.write_all(&(header_bytes.len() as u32).to_le_bytes())?;
    temporary.write_all(&header_bytes)?;
    for item in &items {
        match &item.source {
            QiCutProjectPackageSource::Bytes(bytes) => {
                temporary.write_all(bytes)?;
            }
            QiCutProjectPackageSource::File(source_path) => {
                qicut_copy_source_verified(
                    source_path,
                    temporary.as_file_mut(),
                    item.entry.size,
                    &item.entry.sha256,
                )?;
            }
        }
    }
    temporary.as_file_mut().sync_all()?;
    let total_bytes = temporary.as_file().metadata()?.len();
    temporary
        .persist_noclobber(&output_path)
        .map_err(|error| QiCutProjectPackageError::Io(error.error))?;

    Ok(QiCutProjectPackageExport {
        format_version: QICUT_PACKAGE_FORMAT_VERSION,
        project_id: project.project_id.clone(),
        file_count: items.len(),
        total_bytes,
        package_path: output_path.to_string_lossy().into_owned(),
    })
}

pub(crate) fn qicut_extract_project_package(
    package_path: &Path,
    destination_directory: &Path,
) -> Result<QiCutProjectPackageExtract, QiCutProjectPackageError> {
    let requested_parent = destination_directory
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(requested_parent)?;
    let parent = fs::canonicalize(requested_parent)?;
    let directory_name = destination_directory.file_name().ok_or_else(|| {
        QiCutProjectPackageError::Invalid("destination must name a project directory".to_owned())
    })?;
    if directory_name == "." || directory_name == ".." {
        return Err(QiCutProjectPackageError::Invalid(
            "destination must be a single project directory".to_owned(),
        ));
    }
    let directory_name_text = directory_name.to_str().ok_or_else(|| {
        QiCutProjectPackageError::Invalid("destination directory name must be UTF-8".to_owned())
    })?;
    if qicut_windows_reserved_component(directory_name_text) {
        return Err(QiCutProjectPackageError::Invalid(
            "destination directory name is reserved by Windows".to_owned(),
        ));
    }
    let destination = parent.join(directory_name);
    match fs::symlink_metadata(&destination) {
        Ok(_) => return Err(QiCutProjectPackageError::DestinationExists(destination)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(QiCutProjectPackageError::Io(error)),
    }

    let package_path = fs::canonicalize(package_path)?;
    if !qicut_is_project_package_path(&package_path) {
        return Err(QiCutProjectPackageError::Invalid(
            "package filename must end in .qicutpkg".to_owned(),
        ));
    }
    if !package_path.is_file() {
        return Err(QiCutProjectPackageError::Invalid(
            "package path must be a regular file".to_owned(),
        ));
    }
    let mut package = File::open(&package_path)?;
    let package_size = package.metadata()?.len();
    if package_size > QICUT_PACKAGE_TOTAL_MAX_BYTES + QICUT_PACKAGE_HEADER_MAX_BYTES as u64 + 12 {
        return Err(QiCutProjectPackageError::Invalid(format!(
            "package exceeds the {} GiB size limit",
            QICUT_PACKAGE_TOTAL_MAX_BYTES >> 30
        )));
    }

    let mut magic = [0_u8; 8];
    package.read_exact(&mut magic)?;
    if &magic != QICUT_PACKAGE_MAGIC {
        return Err(QiCutProjectPackageError::Invalid(
            "file signature is not QiCutPKG v1".to_owned(),
        ));
    }
    let mut header_len_bytes = [0_u8; 4];
    package.read_exact(&mut header_len_bytes)?;
    let header_len = u32::from_le_bytes(header_len_bytes) as usize;
    if header_len == 0 || header_len > QICUT_PACKAGE_HEADER_MAX_BYTES {
        return Err(QiCutProjectPackageError::Invalid(format!(
            "package index length must be 1-{} bytes",
            QICUT_PACKAGE_HEADER_MAX_BYTES
        )));
    }
    let mut header_bytes = vec![0_u8; header_len];
    package.read_exact(&mut header_bytes)?;
    let header: QiCutProjectPackageHeader = serde_json::from_slice(&header_bytes)?;
    qicut_validate_package_header(&header)?;
    let payload_bytes = header.files.iter().try_fold(0_u64, |total, entry| {
        total.checked_add(entry.size).ok_or_else(|| {
            QiCutProjectPackageError::Invalid("package payload size overflows u64".to_owned())
        })
    })?;
    let expected_size = 12_u64
        .checked_add(header_len as u64)
        .and_then(|size| size.checked_add(payload_bytes))
        .ok_or_else(|| {
            QiCutProjectPackageError::Invalid("package length overflows u64".to_owned())
        })?;
    if payload_bytes > QICUT_PACKAGE_TOTAL_MAX_BYTES || expected_size != package_size {
        return Err(QiCutProjectPackageError::Invalid(
            "package payload length does not match its verified file index".to_owned(),
        ));
    }

    let staging = Builder::new()
        .prefix("QiCut-package-import-")
        .tempdir_in(&parent)?;
    for entry in &header.files {
        let output_path = staging.path().join(&entry.path);
        let output_parent = output_path.parent().ok_or_else(|| {
            QiCutProjectPackageError::Invalid(format!(
                "package file has no parent directory: {}",
                entry.path
            ))
        })?;
        fs::create_dir_all(output_parent)?;
        let mut output = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(output_path)?;
        qicut_copy_package_entry(&mut package, &mut output, entry)?;
        output.sync_all()?;
    }

    let manifest_path = staging.path().join("QiCut.project.json");
    let manifest_bytes = fs::read(&manifest_path)?;
    if manifest_bytes.len() > QICUT_PACKAGE_MANIFEST_MAX_BYTES {
        return Err(QiCutProjectPackageError::Invalid(format!(
            "project manifest exceeds the {} MiB package limit",
            QICUT_PACKAGE_MANIFEST_MAX_BYTES >> 20
        )));
    }
    let mut project: QiCutProject = serde_json::from_slice(&manifest_bytes)?;
    if project.schema_version != QICUT_SCHEMA_VERSION || project.project_id != header.project_id {
        return Err(QiCutProjectPackageError::Invalid(
            "package index does not match the current QiCut manifest".to_owned(),
        ));
    }
    let mut expected_paths = BTreeSet::from(["QiCut.project.json".to_owned()]);
    for asset in &mut project.assets {
        qicut_package_path_is_valid(&asset.relative_path)?;
        asset.linked_source_path = None;
        expected_paths.insert(asset.relative_path.clone());
    }
    for lut in &project.luts {
        qicut_package_path_is_valid(&lut.relative_path)?;
        expected_paths.insert(lut.relative_path.clone());
    }
    for font in &project.fonts {
        qicut_package_path_is_valid(&font.relative_path)?;
        expected_paths.insert(font.relative_path.clone());
    }
    let actual_paths = header
        .files
        .iter()
        .map(|entry| entry.path.clone())
        .collect::<BTreeSet<_>>();
    if expected_paths != actual_paths {
        return Err(QiCutProjectPackageError::Invalid(
            "package files do not exactly match the project asset, font, and LUT references"
                .to_owned(),
        ));
    }

    let total_bytes = package_size;
    let source_project_id = header.project_id;
    let report = QiCutProjectPackageImport {
        format_version: QICUT_PACKAGE_FORMAT_VERSION,
        project_id: source_project_id.clone(),
        source_project_id,
        file_count: header.files.len(),
        total_bytes,
        destination_directory: destination.clone(),
        manifest_path: destination.join("QiCut.project.json"),
    };
    Ok(QiCutProjectPackageExtract {
        staging,
        project,
        report,
    })
}

fn qicut_validate_package_header(
    header: &QiCutProjectPackageHeader,
) -> Result<(), QiCutProjectPackageError> {
    if header.format_id != QICUT_PACKAGE_FORMAT_ID
        || header.format_version != QICUT_PACKAGE_FORMAT_VERSION
        || header.project_id.trim().is_empty()
        || header.project_id.len() > 128
        || header.project_id.chars().any(char::is_control)
        || header.files.is_empty()
        || header.files.len() > QICUT_PACKAGE_FILE_LIMIT
    {
        return Err(QiCutProjectPackageError::Invalid(
            "package format, project ID, or file count is invalid".to_owned(),
        ));
    }
    let mut paths = BTreeSet::new();
    for entry in &header.files {
        qicut_package_path_is_valid(&entry.path)?;
        if !paths.insert(entry.path.as_str()) {
            return Err(QiCutProjectPackageError::Invalid(format!(
                "package contains duplicate path: {}",
                entry.path
            )));
        }
        if entry.sha256.len() != 64
            || !entry
                .sha256
                .bytes()
                .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase())
        {
            return Err(QiCutProjectPackageError::Invalid(format!(
                "package SHA-256 digest is malformed: {}",
                entry.path
            )));
        }
        if entry.path == "QiCut.project.json"
            && entry.size > QICUT_PACKAGE_MANIFEST_MAX_BYTES as u64
        {
            return Err(QiCutProjectPackageError::Invalid(
                "project manifest exceeds the package size limit".to_owned(),
            ));
        }
    }
    if !paths.contains("QiCut.project.json") {
        return Err(QiCutProjectPackageError::Invalid(
            "package does not contain QiCut.project.json".to_owned(),
        ));
    }
    Ok(())
}

fn qicut_package_path_is_valid(path: &str) -> Result<(), QiCutProjectPackageError> {
    let valid = path.len() <= 1024
        && !path.is_empty()
        && !path.contains('\\')
        && !path.contains(':')
        && !path.chars().any(char::is_control)
        && (path == "QiCut.project.json" || path.starts_with("media/"))
        && path.split('/').all(|component| {
            !component.is_empty()
                && component != "."
                && component != ".."
                && !component.ends_with('.')
                && !component.ends_with(' ')
                && !component
                    .chars()
                    .any(|character| matches!(character, '<' | '>' | '"' | '|' | '?' | '*'))
                && !qicut_windows_reserved_component(component)
        });
    if valid {
        Ok(())
    } else {
        Err(QiCutProjectPackageError::Invalid(format!(
            "unsafe or unsupported package path: {path}"
        )))
    }
}

fn qicut_is_project_package_path(path: &Path) -> bool {
    path.extension()
        .and_then(|value| value.to_str())
        .is_some_and(|extension| extension.eq_ignore_ascii_case("qicutpkg"))
}

fn qicut_windows_reserved_component(component: &str) -> bool {
    let stem = component
        .split_once('.')
        .map_or(component, |(stem, _)| stem)
        .to_ascii_uppercase();
    matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || ["COM", "LPT"].iter().any(|prefix| {
            stem.strip_prefix(prefix).is_some_and(|suffix| {
                matches!(suffix, "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9")
            })
        })
}

fn qicut_hash_source_file(path: &Path) -> Result<(u64, String), QiCutProjectPackageError> {
    let metadata = fs::symlink_metadata(path)?;
    if !metadata.is_file() {
        return Err(QiCutProjectPackageError::Invalid(format!(
            "package source is not a regular file: {}",
            path.display()
        )));
    }
    let expected_size = metadata.len();
    if expected_size > QICUT_PACKAGE_TOTAL_MAX_BYTES {
        return Err(QiCutProjectPackageError::Invalid(format!(
            "package source exceeds the {} GiB size limit: {}",
            QICUT_PACKAGE_TOTAL_MAX_BYTES >> 30,
            path.display()
        )));
    }
    let mut input = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0_u8; QICUT_PACKAGE_COPY_CHUNK_BYTES];
    let mut total = 0_u64;
    loop {
        let count = input.read(&mut buffer)?;
        if count == 0 {
            break;
        }
        total = total.checked_add(count as u64).ok_or_else(|| {
            QiCutProjectPackageError::Invalid("source file size overflows u64".to_owned())
        })?;
        if total > expected_size {
            return Err(QiCutProjectPackageError::Invalid(format!(
                "package source changed while it was being indexed: {}",
                path.display()
            )));
        }
        hasher.update(&buffer[..count]);
    }
    if total != expected_size {
        return Err(QiCutProjectPackageError::Invalid(format!(
            "package source changed while it was being indexed: {}",
            path.display()
        )));
    }
    let digest = hasher.finalize();
    Ok((total, qicut_digest_hex(&digest)))
}

fn qicut_copy_source_verified(
    source_path: &Path,
    output: &mut impl Write,
    expected_size: u64,
    expected_digest: &str,
) -> Result<(), QiCutProjectPackageError> {
    let mut input = File::open(source_path)?;
    let mut hasher = Sha256::new();
    let mut remaining = expected_size;
    let mut buffer = vec![0_u8; QICUT_PACKAGE_COPY_CHUNK_BYTES];
    while remaining > 0 {
        let chunk_size = remaining.min(buffer.len() as u64) as usize;
        let count = input.read(&mut buffer[..chunk_size])?;
        if count == 0 {
            return Err(QiCutProjectPackageError::Invalid(format!(
                "package source changed while it was being copied: {}",
                source_path.display()
            )));
        }
        output.write_all(&buffer[..count])?;
        hasher.update(&buffer[..count]);
        remaining -= count as u64;
    }
    let mut extra = [0_u8; 1];
    let digest = hasher.finalize();
    if input.read(&mut extra)? != 0 || qicut_digest_hex(&digest) != expected_digest {
        return Err(QiCutProjectPackageError::Invalid(format!(
            "package source changed while it was being copied: {}",
            source_path.display()
        )));
    }
    Ok(())
}

fn qicut_copy_package_entry(
    package: &mut impl Read,
    output: &mut impl Write,
    entry: &QiCutProjectPackageEntry,
) -> Result<(), QiCutProjectPackageError> {
    let mut hasher = Sha256::new();
    let mut remaining = entry.size;
    let mut buffer = vec![0_u8; QICUT_PACKAGE_COPY_CHUNK_BYTES];
    while remaining > 0 {
        let chunk_size = remaining.min(buffer.len() as u64) as usize;
        let count = package.read(&mut buffer[..chunk_size])?;
        if count == 0 {
            return Err(QiCutProjectPackageError::Invalid(format!(
                "package ended inside file: {}",
                entry.path
            )));
        }
        output.write_all(&buffer[..count])?;
        hasher.update(&buffer[..count]);
        remaining -= count as u64;
    }
    let digest = hasher.finalize();
    if qicut_digest_hex(&digest) != entry.sha256 {
        return Err(QiCutProjectPackageError::Invalid(format!(
            "SHA-256 mismatch for package file: {}",
            entry.path
        )));
    }
    Ok(())
}

fn qicut_sha256(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    qicut_digest_hex(&digest)
}

fn qicut_digest_hex(digest: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut output = String::with_capacity(digest.len() * 2);
    for byte in digest {
        output.push(char::from(HEX[usize::from(byte >> 4)]));
        output.push(char::from(HEX[usize::from(byte & 0x0f)]));
    }
    output
}
