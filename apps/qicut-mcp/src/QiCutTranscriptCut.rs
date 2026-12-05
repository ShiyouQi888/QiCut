//! Bounded WebVTT transcript inspection and word-range selection for MCP.

use std::collections::BTreeSet;

use qicut_project::{QiCutCaptionCue, QiCutTrack};
use serde::Serialize;

pub(super) const QICUT_TRANSCRIPT_WORD_LIMIT: usize = 100_000;
pub(super) const QICUT_TRANSCRIPT_PAGE_LIMIT: usize = 512;
pub(super) const QICUT_TRANSCRIPT_SELECTION_LIMIT: usize = 4_096;
pub(super) const QICUT_TRANSCRIPT_RANGE_LIMIT: usize = 256;
const QICUT_TRANSCRIPT_CUE_TEXT_LIMIT: usize = 16_384;
const QICUT_TRANSCRIPT_CUE_RUN_LIMIT: usize = 4_096;
const QICUT_TRANSCRIPT_RANGE_MERGE_GAP_US: u64 = 1_000;

#[derive(Clone, Debug, Serialize)]
pub(super) struct QiCutTranscriptWord {
    pub index: usize,
    pub caption_id: String,
    pub text: String,
    pub start_us: u64,
    pub end_us: u64,
}

pub(super) struct QiCutTranscriptSelection {
    pub ranges: Vec<(u64, u64)>,
    pub selected_word_count: usize,
    pub removed_duration_us: u64,
}

pub(super) fn qicut_transcript_page(
    track: &QiCutTrack,
    offset: usize,
    limit: usize,
) -> Result<(Vec<QiCutTranscriptWord>, usize), String> {
    if limit == 0 || limit > QICUT_TRANSCRIPT_PAGE_LIMIT {
        return Err(format!(
            "transcript page size must be between 1 and {QICUT_TRANSCRIPT_PAGE_LIMIT}"
        ));
    }
    let page_end = offset.saturating_add(limit);
    let mut words = Vec::with_capacity(limit.min(128));
    let total = qicut_visit_transcript_words(track, |word| {
        if word.index >= offset && word.index < page_end {
            words.push(word);
        }
        Ok(())
    })?;
    if offset > total {
        return Err(format!(
            "transcript offset {offset} exceeds word count {total}"
        ));
    }
    Ok((words, total))
}

pub(super) fn qicut_transcript_selection_ranges(
    track: &QiCutTrack,
    requested_indices: &[usize],
) -> Result<QiCutTranscriptSelection, String> {
    if requested_indices.is_empty() || requested_indices.len() > QICUT_TRANSCRIPT_SELECTION_LIMIT {
        return Err(format!(
            "select between 1 and {QICUT_TRANSCRIPT_SELECTION_LIMIT} transcript words"
        ));
    }
    let selected = requested_indices.iter().copied().collect::<BTreeSet<_>>();
    if selected.len() != requested_indices.len() {
        return Err("transcript word indices must be unique".to_owned());
    }

    let mut ranges = Vec::new();
    let mut run: Option<(usize, u64, u64)> = None;
    let total = qicut_visit_transcript_words(track, |word| {
        if selected.contains(&word.index) {
            match run.take() {
                Some((last_index, start_us, _end_us)) if last_index + 1 == word.index => {
                    run = Some((word.index, start_us, word.end_us));
                }
                Some((_last_index, start_us, end_us)) => {
                    ranges.push((start_us, end_us));
                    run = Some((word.index, word.start_us, word.end_us));
                }
                None => run = Some((word.index, word.start_us, word.end_us)),
            }
        } else if let Some((_last_index, start_us, end_us)) = run.take() {
            ranges.push((start_us, end_us));
        }
        Ok(())
    })?;
    if let Some((_last_index, start_us, end_us)) = run {
        ranges.push((start_us, end_us));
    }
    if let Some(out_of_range) = selected.iter().find(|index| **index >= total) {
        return Err(format!(
            "transcript word index {out_of_range} exceeds word count {total}"
        ));
    }

    ranges.retain(|(start_us, end_us)| end_us > start_us);
    ranges.sort_by_key(|(start_us, end_us)| (*start_us, *end_us));
    let mut merged: Vec<(u64, u64)> = Vec::with_capacity(ranges.len());
    for (start_us, end_us) in ranges {
        if let Some(last) = merged.last_mut()
            && start_us <= last.1.saturating_add(QICUT_TRANSCRIPT_RANGE_MERGE_GAP_US)
        {
            last.1 = last.1.max(end_us);
        } else {
            merged.push((start_us, end_us));
        }
    }
    if merged.is_empty() {
        return Err("the selected transcript words have no positive duration".to_owned());
    }
    if merged.len() > QICUT_TRANSCRIPT_RANGE_LIMIT {
        return Err(format!(
            "selection creates more than {QICUT_TRANSCRIPT_RANGE_LIMIT} separate cut ranges"
        ));
    }
    let removed_duration_us = merged.iter().fold(0_u64, |total, (start_us, end_us)| {
        total.saturating_add(end_us.saturating_sub(*start_us))
    });
    Ok(QiCutTranscriptSelection {
        ranges: merged,
        selected_word_count: selected.len(),
        removed_duration_us,
    })
}

fn qicut_visit_transcript_words(
    track: &QiCutTrack,
    mut visit: impl FnMut(QiCutTranscriptWord) -> Result<(), String>,
) -> Result<usize, String> {
    let mut cues = track.captions.iter().collect::<Vec<_>>();
    cues.sort_by_key(|cue| cue.start_us);
    let mut index = 0_usize;
    for cue in cues {
        if cue.text.chars().count() > QICUT_TRANSCRIPT_CUE_TEXT_LIMIT {
            return Err(format!(
                "caption {} exceeds the transcript text limit",
                cue.id
            ));
        }
        let runs = qicut_transcript_text_runs(cue)?;
        let parts = runs
            .iter()
            .filter(|(_, text)| !text.trim().is_empty())
            .collect::<Vec<_>>();
        for (run_index, (timestamp_us, text)) in parts.iter().enumerate() {
            index = index
                .checked_add(1)
                .ok_or_else(|| "transcript word index exceeds the supported range".to_owned())?;
            if index > QICUT_TRANSCRIPT_WORD_LIMIT {
                return Err(format!(
                    "transcript exceeds the {QICUT_TRANSCRIPT_WORD_LIMIT}-word limit"
                ));
            }
            let word_index = index - 1;
            let start_us = (*timestamp_us).clamp(cue.start_us, cue.end_us);
            let next_timestamp_us = parts
                .get(run_index + 1)
                .map_or(cue.end_us, |(next_timestamp_us, _)| *next_timestamp_us);
            let end_us = next_timestamp_us.clamp(cue.start_us, cue.end_us);
            visit(QiCutTranscriptWord {
                index: word_index,
                caption_id: cue.id.clone(),
                text: text.clone(),
                start_us,
                end_us,
            })?;
        }
    }
    Ok(index)
}

fn qicut_transcript_text_runs(cue: &QiCutCaptionCue) -> Result<Vec<(u64, String)>, String> {
    let mut runs = Vec::<(u64, String)>::new();
    let mut cursor = 0_usize;
    let mut timestamp_us = cue.start_us;
    while let Some(relative_open) = cue.text[cursor..].find('<') {
        let open = cursor + relative_open;
        qicut_append_transcript_text(&mut runs, timestamp_us, &cue.text[cursor..open]);
        let close = cue.text[open..]
            .find('>')
            .map(|relative_close| open + relative_close)
            .ok_or_else(|| format!("caption {} contains an unterminated tag", cue.id))?;
        let tag = cue.text[open + 1..close].trim();
        if let Some(parsed_timestamp) = qicut_parse_transcript_timestamp(tag) {
            timestamp_us = parsed_timestamp;
        } else if tag.eq_ignore_ascii_case("br") || tag.eq_ignore_ascii_case("br/") {
            qicut_append_transcript_text(&mut runs, timestamp_us, "\n");
        }
        cursor = close + 1;
        if runs.len() > QICUT_TRANSCRIPT_CUE_RUN_LIMIT {
            return Err(format!(
                "caption {} exceeds the transcript run limit",
                cue.id
            ));
        }
    }
    qicut_append_transcript_text(&mut runs, timestamp_us, &cue.text[cursor..]);
    if runs.len() > QICUT_TRANSCRIPT_CUE_RUN_LIMIT {
        return Err(format!(
            "caption {} exceeds the transcript run limit",
            cue.id
        ));
    }
    Ok(runs)
}

fn qicut_append_transcript_text(runs: &mut Vec<(u64, String)>, timestamp_us: u64, text: &str) {
    if text.is_empty() {
        return;
    }
    if let Some((last_timestamp_us, last_text)) = runs.last_mut()
        && *last_timestamp_us == timestamp_us
    {
        last_text.push_str(text);
    } else {
        runs.push((timestamp_us, text.to_owned()));
    }
}

fn qicut_parse_transcript_timestamp(value: &str) -> Option<u64> {
    let (whole, milliseconds) = value.split_once('.')?;
    if !(1..=3).contains(&milliseconds.len())
        || !milliseconds.bytes().all(|byte| byte.is_ascii_digit())
    {
        return None;
    }
    let components = whole.split(':').collect::<Vec<_>>();
    if components
        .iter()
        .any(|part| part.is_empty() || !part.bytes().all(|byte| byte.is_ascii_digit()))
    {
        return None;
    }
    let (hours, minutes, seconds) = match components.as_slice() {
        [minutes, seconds] => (
            0,
            minutes.parse::<u64>().ok()?,
            seconds.parse::<u64>().ok()?,
        ),
        [hours, minutes, seconds] => (
            hours.parse::<u64>().ok()?,
            minutes.parse::<u64>().ok()?,
            seconds.parse::<u64>().ok()?,
        ),
        _ => return None,
    };
    if minutes >= 60 || seconds >= 60 {
        return None;
    }
    let fraction_us = match milliseconds.len() {
        1 => milliseconds.parse::<u64>().ok()?.checked_mul(100_000)?,
        2 => milliseconds.parse::<u64>().ok()?.checked_mul(10_000)?,
        3 => milliseconds.parse::<u64>().ok()?.checked_mul(1_000)?,
        _ => return None,
    };
    hours
        .checked_mul(3_600_000_000)?
        .checked_add(minutes.checked_mul(60_000_000)?)?
        .checked_add(seconds.checked_mul(1_000_000)?)?
        .checked_add(fraction_us)
}
