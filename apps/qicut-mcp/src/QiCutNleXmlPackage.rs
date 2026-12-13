//! Atomic copy-media packaging shared by QiCut NLE XML exports.

use std::{
    collections::HashSet,
    fs::{self, OpenOptions},
    io::{self, Write},
    path::{Path, PathBuf},
};

pub(super) struct QiCutNleXmlPackageMedia {
    pub(super) source_path: PathBuf,
    pub(super) file_name: String,
}

pub(super) fn qicut_nle_xml_package_media_filename(index: usize, relative_path: &str) -> String {
    let path = Path::new(relative_path);
    let stem = path
        .file_stem()
        .and_then(|value| value.to_str())
        .unwrap_or("asset");
    let safe_stem = stem
        .chars()
        .filter(|character| character.is_ascii_alphanumeric() || matches!(character, '-' | '_'))
        .take(56)
        .collect::<String>();
    let extension = path
        .extension()
        .and_then(|value| value.to_str())
        .filter(|value| {
            !value.is_empty()
                && value.len() <= 16
                && value.bytes().all(|byte| byte.is_ascii_alphanumeric())
        })
        .map(str::to_ascii_lowercase)
        .unwrap_or_else(|| "media".to_owned());
    format!(
        "media-{index:04}-{}.{extension}",
        if safe_stem.is_empty() {
            "asset"
        } else {
            &safe_stem
        }
    )
}

pub(super) fn qicut_write_nle_xml_package(
    output_path: &Path,
    fcpxml_file_name: &str,
    fcpxml: &str,
    media_files: &[QiCutNleXmlPackageMedia],
) -> io::Result<u64> {
    if output_path.exists() {
        return Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            format!("export package already exists: {}", output_path.display()),
        ));
    }
    if !qicut_package_file_name_is_safe(fcpxml_file_name) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "NLE XML package document name is unsafe",
        ));
    }
    let parent = output_path.parent().ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            "NLE XML package output path has no parent",
        )
    })?;
    let staging = tempfile::Builder::new()
        .prefix(".qicut-nle-xml-")
        .tempdir_in(parent)?;
    let media_directory = staging.path().join("media");
    fs::create_dir(&media_directory)?;

    let mut names = HashSet::with_capacity(media_files.len());
    let mut copied_bytes = 0_u64;
    for media in media_files {
        if !qicut_package_file_name_is_safe(&media.file_name)
            || !names.insert(media.file_name.as_str())
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "NLE XML package contains an unsafe or duplicate media filename",
            ));
        }
        let destination = media_directory.join(&media.file_name);
        fs::copy(&media.source_path, &destination)?;
        let file = fs::File::open(&destination)?;
        file.sync_all()?;
        copied_bytes = copied_bytes
            .checked_add(file.metadata()?.len())
            .ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::InvalidData,
                    "FCPXML package media size exceeds the supported range",
                )
            })?;
    }

    let document_path = staging.path().join(fcpxml_file_name);
    let mut document = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&document_path)?;
    document.write_all(fcpxml.as_bytes())?;
    document.sync_all()?;

    fs::rename(staging.path(), output_path).map_err(|error| {
        if error.kind() == io::ErrorKind::AlreadyExists || output_path.exists() {
            io::Error::new(
                io::ErrorKind::AlreadyExists,
                format!("export package already exists: {}", output_path.display()),
            )
        } else {
            error
        }
    })?;
    Ok(copied_bytes)
}

fn qicut_package_file_name_is_safe(file_name: &str) -> bool {
    !file_name.is_empty()
        && file_name.len() <= 240
        && file_name != "."
        && file_name != ".."
        && Path::new(file_name)
            .file_name()
            .and_then(|name| name.to_str())
            == Some(file_name)
        && !file_name.chars().any(char::is_control)
        && !file_name.contains(['/', '\\', ':'])
}
