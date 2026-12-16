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

pub(super) struct QiCutNleXmlSubtitle {
    pub(super) file_name: String,
    pub(super) text: String,
}

/// Produce one editable SRT per active caption track. SRT has millisecond precision
/// and cannot carry WebVTT placement, styles, or cue identifiers.
pub(super) fn qicut_nle_xml_subtitles(
    sequence: &qicut_project::QiCutSequence,
) -> Vec<QiCutNleXmlSubtitle> {
    sequence
        .tracks
        .iter()
        .filter(|track| {
            track.kind == qicut_project::QiCutTrackKind::Captions && track.enabled && !track.muted
        })
        .enumerate()
        .filter(|(_, track)| !track.captions.is_empty())
        .map(|(index, track)| {
            let mut cues = track.captions.iter().collect::<Vec<_>>();
            cues.sort_by(|left, right| {
                (left.start_us, left.end_us, &left.id).cmp(&(
                    right.start_us,
                    right.end_us,
                    &right.id,
                ))
            });
            let mut text = String::new();
            let mut cue_index = 0;
            for cue in cues {
                let start = cue.start_us / 1_000;
                let end = (cue.end_us / 1_000).max(start.saturating_add(1));
                let plain = super::qicut_fcpxml_interchange::qicut_fcpxml_caption_text(&cue.text);
                // Blank lines delimit SRT cues and must not appear inside a cue.
                let plain = plain
                    .lines()
                    .filter(|line| !line.trim().is_empty())
                    .collect::<Vec<_>>()
                    .join("\n");
                if plain.trim().is_empty() {
                    continue;
                }
                cue_index += 1;
                text.push_str(&format!(
                    "{}\n{} --> {}\n{}\n\n",
                    cue_index,
                    qicut_srt_time(start),
                    qicut_srt_time(end),
                    plain
                ));
            }
            QiCutNleXmlSubtitle {
                file_name: format!("captions-{:04}.srt", index + 1),
                text,
            }
        })
        .filter(|subtitle| !subtitle.text.is_empty())
        .collect()
}

fn qicut_srt_time(milliseconds: u64) -> String {
    format!(
        "{:02}:{:02}:{:02},{:03}",
        milliseconds / 3_600_000,
        milliseconds / 60_000 % 60,
        milliseconds / 1_000 % 60,
        milliseconds % 1_000
    )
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
    subtitles: &[QiCutNleXmlSubtitle],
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

    for subtitle in subtitles {
        if !qicut_package_file_name_is_safe(&subtitle.file_name) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "unsafe subtitle filename",
            ));
        }
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(staging.path().join(&subtitle.file_name))?;
        file.write_all(subtitle.text.as_bytes())?;
        file.sync_all()?;
    }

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

/// Publish linked exports without overwriting existing files. Remove only files
/// created by this operation if a subsequent publication fails.
pub(super) fn qicut_write_linked_nle_xml(
    output_path: &Path,
    document: &str,
    subtitles: &[QiCutNleXmlSubtitle],
) -> io::Result<()> {
    let parent = output_path
        .parent()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "export has no parent"))?;
    let stem = output_path
        .file_stem()
        .and_then(|name| name.to_str())
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "export has no stem"))?;
    let mut staged = Vec::with_capacity(subtitles.len() + 1);
    for subtitle in subtitles {
        let name = format!("{stem}-{}", subtitle.file_name);
        if !qicut_package_file_name_is_safe(&name) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "unsafe subtitle filename",
            ));
        }
        staged.push((parent.join(name), subtitle.text.as_str()));
    }
    staged.push((output_path.to_owned(), document));
    let mut published = Vec::new();
    let result = (|| {
        for (path, content) in staged {
            let mut temporary = tempfile::NamedTempFile::new_in(parent)?;
            temporary.write_all(content.as_bytes())?;
            temporary.as_file().sync_all()?;
            temporary
                .persist_noclobber(&path)
                .map_err(|error| error.error)?;
            published.push(path);
        }
        Ok(())
    })();
    if result.is_err() {
        for path in published {
            let _ = fs::remove_file(path);
        }
    }
    result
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
