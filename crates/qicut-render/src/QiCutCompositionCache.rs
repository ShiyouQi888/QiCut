//! Process-local reuse of self-contained composition movies during scrubbing.
use super::{QiCutComposition, QiCutLayerContent, QiCutProject, QiCutRational};
use sha2::{Digest, Sha256};
use std::{
    collections::VecDeque,
    path::Path,
    sync::{Arc, Mutex},
};

const MAX_BYTES: usize = 64 * 1024 * 1024;
type Key = [u8; 32];
type Movie = Arc<[u8]>;
static CACHE: Mutex<VecDeque<(Key, Movie)>> = Mutex::new(VecDeque::new());

pub(super) fn key(
    composition: &QiCutComposition,
    rate: QiCutRational,
    ffmpeg: &Path,
    project: &QiCutProject,
) -> Option<Key> {
    // File-backed assets, nested sequences and custom fonts can change independently.
    if composition.timeline_sequence_id.is_some()
        || composition.layers.iter().any(|layer| match layer.content {
            QiCutLayerContent::Text { .. } => !project.fonts.is_empty(),
            QiCutLayerContent::Shape { .. } | QiCutLayerContent::Particles { .. } => false,
            _ => true,
        })
    {
        return None;
    }
    let data = serde_json::to_vec(&(composition, rate, ffmpeg)).ok()?;
    Some(Sha256::digest(data).into())
}

pub(super) fn get(key: Key) -> Option<Movie> {
    let mut cache = CACHE.lock().ok()?;
    let index = cache.iter().position(|entry| entry.0 == key)?;
    let entry = cache.remove(index)?;
    let bytes = entry.1.clone();
    cache.push_front(entry);
    Some(bytes)
}

pub(super) fn remember(key: Key, path: &Path) {
    if !std::fs::metadata(path).is_ok_and(|m| (1..=MAX_BYTES as u64).contains(&m.len())) {
        return;
    }
    let Ok(bytes) = std::fs::read(path) else {
        return;
    };
    let movie: Movie = bytes.into();
    if let Ok(mut cache) = CACHE.lock() {
        insert(&mut cache, key, movie, MAX_BYTES);
    }
}

fn insert(cache: &mut VecDeque<(Key, Movie)>, key: Key, movie: Movie, budget: usize) {
    if movie.is_empty() || movie.len() > budget {
        return;
    }
    cache.retain(|entry| entry.0 != key);
    let mut size = cache.iter().map(|entry| entry.1.len()).sum::<usize>() + movie.len();
    while size > budget || cache.len() >= 16 {
        let Some((_, old)) = cache.pop_back() else {
            break;
        };
        size -= old.len();
    }
    cache.push_front((key, movie));
}

#[test]
fn qicut_preview_cache_replaces_and_evicts_within_budget() {
    let mut cache = VecDeque::new();
    for (id, len) in [(1, 3), (2, 2), (2, 3), (3, 2), (4, 7)] {
        insert(&mut cache, [id; 32], vec![id; len].into(), 6);
    }
    assert_eq!(cache.len(), 2);
    assert_eq!(cache[0].0, [3; 32]);
    assert_eq!(cache[1].1.as_ref(), &[2, 2, 2]);
}
