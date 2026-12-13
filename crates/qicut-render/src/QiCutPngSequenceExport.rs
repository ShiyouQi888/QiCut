//! Bounded, deterministic packaging for QiCut transparent or opaque PNG frame sequences.

use std::{
    fs::{self, File},
    io,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU8, Ordering},
};

use zip::{CompressionMethod, ZipWriter, write::SimpleFileOptions};

pub(crate) const QICUT_PNG_SEQUENCE_MAX_FRAMES: u64 = 108_000;
pub(crate) const QICUT_PNG_SEQUENCE_MAX_ARCHIVE_BYTES: u64 = 32 * 1024 * 1024 * 1024;
const QICUT_PNG_SEQUENCE_ZIP_OVERHEAD_PER_FRAME: u64 = 160;

pub(crate) fn qicut_collect_png_sequence_frames(directory: &Path) -> Result<Vec<PathBuf>, String> {
    let mut frames = fs::read_dir(directory)
        .map_err(|error| error.to_string())?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.starts_with("QiCut-PNG-Frame-") && name.ends_with(".png"))
        })
        .collect::<Vec<_>>();
    frames.sort();
    Ok(frames)
}

pub(crate) fn qicut_observed_png_sequence_bytes(
    directory: &Path,
    total_frames: u64,
    completed_frames: &mut u64,
    completed_bytes: &mut u64,
) -> Result<u64, String> {
    while completed_frames.saturating_add(1) < total_frames {
        let next_frame = directory.join(format!(
            "QiCut-PNG-Frame-{:08}.png",
            completed_frames.saturating_add(2)
        ));
        match fs::metadata(next_frame) {
            Ok(_) => {
                let completed_frame = directory.join(format!(
                    "QiCut-PNG-Frame-{:08}.png",
                    completed_frames.saturating_add(1)
                ));
                let frame_bytes = fs::metadata(completed_frame)
                    .map_err(|error| error.to_string())?
                    .len();
                *completed_bytes = completed_bytes.saturating_add(frame_bytes);
                *completed_frames = completed_frames.saturating_add(1);
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => break,
            Err(error) => return Err(error.to_string()),
        }
    }

    let current_frame = completed_frames.saturating_add(1);
    let current_path = directory.join(format!("QiCut-PNG-Frame-{current_frame:08}.png"));
    let current_bytes = match fs::metadata(current_path) {
        Ok(metadata) => metadata.len(),
        Err(error) if error.kind() == io::ErrorKind::NotFound => 0,
        Err(error) => return Err(error.to_string()),
    };
    let observed_frames = completed_frames.saturating_add(u64::from(current_bytes > 0));
    Ok(completed_bytes
        .saturating_add(current_bytes)
        .saturating_add(observed_frames.saturating_mul(QICUT_PNG_SEQUENCE_ZIP_OVERHEAD_PER_FRAME)))
}

pub(crate) fn qicut_package_png_sequence(
    frames: &[PathBuf],
    archive_path: &Path,
    progress: Option<&AtomicU8>,
) -> Result<u64, String> {
    if frames.is_empty() || frames.len() as u64 > QICUT_PNG_SEQUENCE_MAX_FRAMES {
        return Err(format!(
            "PNG sequence must contain between 1 and {} frames",
            QICUT_PNG_SEQUENCE_MAX_FRAMES
        ));
    }
    let stored = SimpleFileOptions::default()
        .compression_method(CompressionMethod::Stored)
        .large_file(true);
    let archive = File::create(archive_path).map_err(|error| error.to_string())?;
    let mut archive = ZipWriter::new(archive);
    let mut source_bytes = 0_u64;
    let total_frames = frames.len().max(1);

    for (index, frame) in frames.iter().enumerate() {
        let metadata = fs::metadata(frame).map_err(|error| error.to_string())?;
        source_bytes = source_bytes.saturating_add(metadata.len());
        let zip_overhead =
            ((index + 1) as u64).saturating_mul(QICUT_PNG_SEQUENCE_ZIP_OVERHEAD_PER_FRAME);
        if source_bytes.saturating_add(zip_overhead) > QICUT_PNG_SEQUENCE_MAX_ARCHIVE_BYTES {
            return Err(format!(
                "PNG sequence exceeds the {} byte archive limit",
                QICUT_PNG_SEQUENCE_MAX_ARCHIVE_BYTES
            ));
        }
        let entry_name = format!("QiCut-PNG-Frame-{:08}.png", index + 1);
        archive
            .start_file(entry_name, stored)
            .map_err(|error| error.to_string())?;
        let mut input = File::open(frame).map_err(|error| error.to_string())?;
        io::copy(&mut input, &mut archive).map_err(|error| error.to_string())?;
        if let Some(progress) = progress {
            progress.store(
                80 + ((index + 1) * 19 / total_frames) as u8,
                Ordering::Release,
            );
        }
    }

    let archive = archive.finish().map_err(|error| error.to_string())?;
    archive.sync_all().map_err(|error| error.to_string())?;
    let size = fs::metadata(archive_path)
        .map_err(|error| error.to_string())?
        .len();
    if size > QICUT_PNG_SEQUENCE_MAX_ARCHIVE_BYTES {
        return Err(format!(
            "PNG sequence exceeds the {} byte archive limit",
            QICUT_PNG_SEQUENCE_MAX_ARCHIVE_BYTES
        ));
    }
    Ok(size)
}
