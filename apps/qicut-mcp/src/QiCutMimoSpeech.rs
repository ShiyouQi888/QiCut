//! Native Xiaomi MiMo TTS adapter using QiCut's protected service store.

use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Stdio,
    time::Duration,
};

use base64::{Engine as _, engine::general_purpose::STANDARD};
use qicut_services::{QiCutServiceRequest, QiCutServiceStore};
use serde_json::{Value, json};
use tempfile::Builder;
use tokio::{process::Command, time::timeout};
use url::Url;

const QICUT_MIMO_TTS_RESPONSE_LIMIT: u64 = 88 << 20;
const QICUT_MIMO_ASR_RESPONSE_LIMIT: u64 = 4 << 20;
const QICUT_MIMO_ASR_MODEL: &str = "mimo-v2.5-asr";
pub(super) const QICUT_MIMO_ASR_MAX_INPUT_BYTES: u64 = 100 << 20;
const QICUT_MIMO_ASR_MAX_CHUNK_SECONDS: f64 = 30.0;
const QICUT_MIMO_ASR_MIN_STRETCH_SECONDS: f64 = 0.7;
const QICUT_MIMO_ASR_SILENCE_SECONDS: f64 = 0.4;
const QICUT_MIMO_ASR_FFMPEG_TIMEOUT: Duration = Duration::from_secs(600);
const QICUT_MIMO_TTS_AUDIO_LIMIT: usize = 64 << 20;
const QICUT_MIMO_TTS_MODEL: &str = "mimo-v2.5-tts";
const QICUT_MIMO_TTS_ORIGINS: &[&str] = &[
    "https://api.xiaomimimo.com",
    "https://token-plan-cn.xiaomimimo.com",
];
const QICUT_MIMO_TTS_VOICES: &[(&str, &str)] = &[
    ("mimo_default", "Default"),
    ("冰糖", "冰糖"),
    ("茉莉", "茉莉"),
    ("苏打", "苏打"),
    ("白桦", "白桦"),
    ("Mia", "Mia"),
    ("Chloe", "Chloe"),
    ("Milo", "Milo"),
    ("Dean", "Dean"),
];

pub(super) fn qicut_select_mimo_speech_provider(
    provider_override: Option<&str>,
    model: &str,
) -> Result<bool, String> {
    let supported_model = model.trim() == QICUT_MIMO_TTS_MODEL;
    match provider_override
        .map(str::trim)
        .map(str::to_ascii_lowercase)
        .as_deref()
    {
        Some("mimo" | "xiaomi_mimo") if supported_model => Ok(true),
        Some("mimo" | "xiaomi_mimo") => {
            Err(format!("MiMo TTS supports only {QICUT_MIMO_TTS_MODEL}"))
        }
        Some(_) => Ok(false),
        None => Ok(supported_model),
    }
}

pub(super) fn qicut_select_mimo_asr_provider(
    provider_override: Option<&str>,
    model: &str,
) -> Result<bool, String> {
    let supported_model = model.trim() == QICUT_MIMO_ASR_MODEL;
    match provider_override
        .map(str::trim)
        .map(str::to_ascii_lowercase)
        .as_deref()
    {
        Some("mimo" | "xiaomi_mimo") if supported_model => Ok(true),
        Some("mimo" | "xiaomi_mimo") => {
            Err(format!("MiMo ASR supports only {QICUT_MIMO_ASR_MODEL}"))
        }
        Some("openai" | "openai_compatible" | "openai-compatible") => Ok(false),
        Some(provider) => Err(format!("unsupported transcription provider: {provider}")),
        None => Ok(supported_model),
    }
}

pub(super) struct QiCutMimoSpeechRequestInput {
    pub(super) model: String,
    pub(super) voice: String,
    pub(super) text: String,
    pub(super) format: Option<String>,
    pub(super) speed: Option<f64>,
    pub(super) instructions: Option<String>,
    pub(super) path_override: Option<String>,
}

pub(super) struct QiCutMimoSpeechRequest {
    pub(super) model: String,
    pub(super) voice: String,
    pub(super) text: String,
    body: Value,
}

pub(super) fn qicut_prepare_mimo_speech_request(
    input: QiCutMimoSpeechRequestInput,
) -> Result<QiCutMimoSpeechRequest, String> {
    let model = input.model.trim().to_owned();
    if model != QICUT_MIMO_TTS_MODEL {
        return Err(format!("unsupported MiMo TTS model: {model}"));
    }
    let voice = input.voice.trim().to_owned();
    if !QICUT_MIMO_TTS_VOICES
        .iter()
        .any(|(voice_id, _)| *voice_id == voice)
    {
        return Err(format!("unsupported MiMo TTS voice: {voice}"));
    }
    if input.text.trim().is_empty()
        || input.text.chars().count() > 4096
        || input
            .text
            .chars()
            .any(|character| character.is_control() && !matches!(character, '\n' | '\r' | '\t'))
    {
        return Err("speech text must contain 1-4096 printable characters".to_owned());
    }
    if input
        .instructions
        .is_some_and(|value| !value.trim().is_empty())
    {
        return Err("MiMo TTS does not support delivery instructions".to_owned());
    }
    if input.speed.is_some() {
        return Err("MiMo TTS does not support a speed override".to_owned());
    }
    if input
        .path_override
        .is_some_and(|value| !value.trim().is_empty())
    {
        return Err("MiMo TTS uses a fixed endpoint; path overrides are not supported".to_owned());
    }
    if input
        .format
        .as_deref()
        .is_some_and(|value| !value.trim().eq_ignore_ascii_case("wav"))
    {
        return Err("MiMo TTS returns WAV audio only".to_owned());
    }
    let body = json!({
        "model": model,
        "messages": [{ "role": "assistant", "content": input.text }],
        "audio": { "format": "wav", "voice": voice }
    });
    Ok(QiCutMimoSpeechRequest {
        model,
        voice,
        text: input.text,
        body,
    })
}

pub(super) struct QiCutMimoSpeechOutput {
    pub(super) bytes: Vec<u8>,
}

pub(super) fn qicut_mimo_synthesize_speech(
    services: &QiCutServiceStore,
    service_id: &str,
    request: &QiCutMimoSpeechRequest,
) -> Result<QiCutMimoSpeechOutput, String> {
    let origin = qicut_mimo_service_origin(services, service_id)?;
    let body = serde_json::to_vec(&request.body)
        .map_err(|error| format!("could not encode MiMo TTS request: {error}"))?;
    let response = services
        .call_fixed_origin_bounded(
            service_id,
            origin,
            QiCutServiceRequest {
                method: "POST",
                path: "/v1/chat/completions",
                headers: &[("api-key".to_owned(), "{key}".to_owned())],
                content_type: Some("application/json"),
                body: Some(&body),
                response_completion: None,
            },
            QICUT_MIMO_TTS_RESPONSE_LIMIT,
        )
        .map_err(|error| format!("MiMo TTS request failed: {error}"))?;
    if !(200..300).contains(&response.status) {
        return Err(format!("MiMo TTS returned HTTP {}", response.status));
    }
    let answer: Value = serde_json::from_slice(&response.body)
        .map_err(|error| format!("MiMo TTS returned invalid JSON: {error}"))?;
    let encoded = answer
        .pointer("/choices/0/message/audio/data")
        .and_then(Value::as_str)
        .ok_or_else(|| "MiMo TTS response did not include audio data".to_owned())?;
    let max_encoded = QICUT_MIMO_TTS_AUDIO_LIMIT.div_ceil(3).saturating_mul(4);
    if encoded.len() > max_encoded {
        return Err("MiMo TTS audio exceeds QiCut's 64 MiB decoded limit".to_owned());
    }
    let bytes = STANDARD
        .decode(encoded)
        .map_err(|error| format!("MiMo TTS returned invalid base64 audio: {error}"))?;
    if bytes.is_empty() || bytes.len() > QICUT_MIMO_TTS_AUDIO_LIMIT {
        return Err("MiMo TTS audio must contain 1 byte to 64 MiB".to_owned());
    }
    if !bytes.starts_with(b"RIFF") || bytes.get(8..12) != Some(b"WAVE") {
        return Err("MiMo TTS declared WAV audio without a valid RIFF/WAVE header".to_owned());
    }
    Ok(QiCutMimoSpeechOutput { bytes })
}

struct QiCutMimoSpeechStretch {
    start_seconds: f64,
    end_seconds: f64,
    bytes: Vec<u8>,
}

struct QiCutMimoAsrLine {
    start_seconds: f64,
    end_seconds: f64,
    duration_seconds: Option<f64>,
    text: String,
}

pub(super) struct QiCutMimoAsrOutput {
    pub(super) verbose_json: Value,
    pub(super) provider_requests: usize,
    pub(super) used_full_file_fallback: bool,
}

pub(super) async fn qicut_mimo_transcribe_speech(
    services: &QiCutServiceStore,
    service_id: &str,
    model: &str,
    speech_path: &Path,
) -> Result<QiCutMimoAsrOutput, String> {
    if model.trim() != QICUT_MIMO_ASR_MODEL {
        return Err(format!("unsupported MiMo ASR model: {model}"));
    }
    let origin = qicut_mimo_service_origin(services, service_id)?;
    let (stretches, media_duration, used_full_file_fallback) =
        match qicut_mimo_prepare_asr_stretches(speech_path).await {
            Ok(prepared) => prepared,
            Err(_) => {
                let (stretches, duration, _) = qicut_mimo_asr_single_stretch(speech_path, None)?;
                (stretches, duration, true)
            }
        };
    let services = services.clone();
    let service_id = service_id.to_owned();
    let model = model.trim().to_owned();
    tokio::task::spawn_blocking(move || {
        let mut lines = Vec::with_capacity(stretches.len());
        for stretch in stretches {
            let completed_requests = lines.len();
            let request = json!({
                "model": model,
                "messages": [{
                    "role": "user",
                    "content": [{
                        "type": "input_audio",
                        "input_audio": {
                            "data": format!("data:audio/mpeg;base64,{}", STANDARD.encode(&stretch.bytes))
                        }
                    }]
                }]
            });
            let body = serde_json::to_vec(&request)
                .map_err(|error| format!("could not encode MiMo ASR request: {error}"))?;
            let response = services
                .call_fixed_origin_bounded(
                    &service_id,
                    origin,
                    QiCutServiceRequest {
                        method: "POST",
                        path: "/v1/chat/completions",
                        headers: &[("api-key".to_owned(), "{key}".to_owned())],
                        content_type: Some("application/json"),
                        body: Some(&body),
                        response_completion: None,
                    },
                    QICUT_MIMO_ASR_RESPONSE_LIMIT,
                )
                .map_err(|error| {
                    format!("MiMo ASR request failed after {completed_requests} completed chunk(s): {error}")
                })?;
            if !(200..300).contains(&response.status) {
                let explanation = match response.status {
                    401 => "check that the configured MiMo service origin matches the API key type",
                    429 => "the MiMo account may have exhausted its request quota",
                    _ => "inspect the configured MiMo account and service status",
                };
                return Err(format!(
                    "MiMo ASR returned HTTP {} after {completed_requests} completed chunk(s); {explanation}",
                    response.status
                ));
            }
            let answer: Value = serde_json::from_slice(&response.body)
                .map_err(|error| {
                    format!("MiMo ASR returned invalid JSON after {completed_requests} completed chunk(s): {error}")
                })?;
            let text = answer
                .pointer("/choices/0/message/content")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned();
            let duration_seconds = answer
                .pointer("/usage/seconds")
                .and_then(Value::as_f64)
                .filter(|seconds| seconds.is_finite() && *seconds > 0.0);
            lines.push(QiCutMimoAsrLine {
                start_seconds: stretch.start_seconds,
                end_seconds: stretch.end_seconds,
                duration_seconds,
                text,
            });
        }
        let total_duration = media_duration.or_else(|| {
            lines
                .iter()
                .filter_map(|line| line.duration_seconds.map(|duration| line.start_seconds + duration))
                .reduce(f64::max)
        });
        let mut segments = Vec::new();
        let mut words = Vec::new();
        let mut spoken = Vec::new();
        for (index, line) in lines.iter().enumerate() {
            if line.text.trim().is_empty() {
                continue;
            }
            let fallback_end = line
                .duration_seconds
                .map(|duration| line.start_seconds + duration)
                .unwrap_or(line.end_seconds.max(line.start_seconds + QICUT_MIMO_ASR_MAX_CHUNK_SECONDS));
            let until = lines
                .get(index + 1)
                .map(|next| next.start_seconds)
                .or(total_duration)
                .unwrap_or(fallback_end);
            let end = total_duration.map_or(until, |total| until.min(total));
            if end <= line.start_seconds {
                continue;
            }
            segments.push(json!({
                "text": line.text,
                "start": qicut_mimo_round(line.start_seconds),
                "end": qicut_mimo_round(end)
            }));
            words.extend(qicut_mimo_words(&line.text, line.start_seconds, end, total_duration));
            spoken.push(line.text.as_str());
        }
        Ok(QiCutMimoAsrOutput {
            verbose_json: json!({
                "text": qicut_mimo_joined_text(&spoken),
                "language": Value::Null,
                "duration": total_duration,
                "segments": segments,
                "words": words
            }),
            provider_requests: lines.len(),
            used_full_file_fallback,
        })
    })
    .await
    .map_err(|error| format!("MiMo ASR worker failed: {error}"))?
}

async fn qicut_mimo_prepare_asr_stretches(
    speech_path: &Path,
) -> Result<(Vec<QiCutMimoSpeechStretch>, Option<f64>, bool), String> {
    let executable = env::var_os("QICUT_FFMPEG")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("ffmpeg"));
    let mut detect = Command::new(&executable);
    detect
        .args([
            "-nostdin",
            "-hide_banner",
            "-protocol_whitelist",
            "file,pipe",
            "-i",
        ])
        .arg(speech_path)
        .arg("-af")
        .arg(format!(
            "silencedetect=noise=-20dB:d={QICUT_MIMO_ASR_SILENCE_SECONDS}"
        ))
        .args(["-f", "null", "-"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    let detected = timeout(QICUT_MIMO_ASR_FFMPEG_TIMEOUT, detect.output()).await;
    let Ok(Ok(output)) = detected else {
        return qicut_mimo_asr_single_stretch(speech_path, None);
    };
    if !output.status.success() {
        return qicut_mimo_asr_single_stretch(speech_path, None);
    }
    let log = String::from_utf8_lossy(&output.stderr);
    let Some(duration) = qicut_mimo_parse_duration(&log).filter(|duration| *duration > 0.0) else {
        return qicut_mimo_asr_single_stretch(speech_path, None);
    };
    let mut silences = Vec::<(f64, f64)>::new();
    let mut silence_starts = Vec::new();
    let mut silence_ends = Vec::new();
    for line in log.lines() {
        if let Some(start) = qicut_mimo_number_after(line, "silence_start:") {
            silence_starts.push(start.clamp(0.0, duration));
        }
        if let Some(end) = qicut_mimo_number_after(line, "silence_end:") {
            silence_ends.push(end.clamp(0.0, duration));
        }
    }
    for (index, start) in silence_starts.into_iter().enumerate() {
        let Some(end) = silence_ends.get(index).copied() else {
            continue;
        };
        if end <= start {
            continue;
        }
        if let Some(previous) = silences.last_mut()
            && start - previous.1 < 0.3
        {
            previous.1 = end;
        } else {
            silences.push((start, end));
        }
    }
    let mut cuts = vec![0.0];
    cuts.extend(silences.iter().map(|(start, end)| (start + end) * 0.5));
    cuts.push(duration);
    let mut spans = Vec::<(f64, f64)>::new();
    for pair in cuts.windows(2) {
        let (start, end) = (pair[0], pair[1]);
        if end <= start {
            continue;
        }
        if end - start < QICUT_MIMO_ASR_MIN_STRETCH_SECONDS {
            if let Some(previous) = spans.last_mut() {
                previous.1 = end;
            } else if end - start > 0.05 {
                spans.push((start, end));
            }
        } else {
            spans.push((start, end));
        }
    }
    if spans.is_empty() {
        return qicut_mimo_asr_single_stretch(speech_path, Some(duration));
    }

    let temporary = Builder::new()
        .prefix("QiCut-MiMo-ASR-")
        .tempdir()
        .map_err(|error| format!("cannot create MiMo ASR temporary workspace: {error}"))?;
    let mut stretches = Vec::new();
    for (from, to) in spans {
        let mut at = from;
        while at < to {
            let end = (at + QICUT_MIMO_ASR_MAX_CHUNK_SECONDS).min(to);
            let output_path = temporary
                .path()
                .join(format!("stretch-{}.mp3", stretches.len()));
            let mut split = Command::new(&executable);
            split
                .args([
                    "-nostdin",
                    "-hide_banner",
                    "-loglevel",
                    "error",
                    "-protocol_whitelist",
                    "file,pipe",
                    "-y",
                    "-ss",
                ])
                .arg(format!("{at:.3}"))
                .arg("-to")
                .arg(format!("{end:.3}"))
                .arg("-i")
                .arg(speech_path)
                .args([
                    "-vn",
                    "-ac",
                    "1",
                    "-ar",
                    "16000",
                    "-c:a",
                    "libmp3lame",
                    "-b:a",
                    "32k",
                    "-threads",
                    "1",
                    "-f",
                    "mp3",
                ])
                .arg(&output_path)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .kill_on_drop(true);
            let status = timeout(QICUT_MIMO_ASR_FFMPEG_TIMEOUT, split.status())
                .await
                .map_err(|_| "MiMo ASR audio chunking exceeded 600 seconds".to_owned())?
                .map_err(|error| format!("cannot start FFmpeg for MiMo ASR chunking: {error}"))?;
            if !status.success() {
                return Err(format!(
                    "FFmpeg failed to prepare MiMo ASR stretch at {at:.3}s"
                ));
            }
            let metadata = fs::symlink_metadata(&output_path)
                .map_err(|error| format!("FFmpeg did not create a MiMo ASR stretch: {error}"))?;
            if !metadata.is_file() || metadata.file_type().is_symlink() || metadata.len() == 0 {
                return Err("FFmpeg created an invalid MiMo ASR speech stretch".to_owned());
            }
            if metadata.len() > 2 << 20 {
                return Err("MiMo ASR stretch exceeds QiCut's 2 MiB per-request limit".to_owned());
            }
            let bytes = fs::read(&output_path)
                .map_err(|error| format!("cannot read prepared MiMo ASR stretch: {error}"))?;
            if bytes.len() as u64 != metadata.len() {
                return Err("MiMo ASR stretch changed while reading".to_owned());
            }
            stretches.push(QiCutMimoSpeechStretch {
                start_seconds: at,
                end_seconds: end,
                bytes,
            });
            at = end;
        }
    }
    Ok((stretches, Some(duration), false))
}

fn qicut_mimo_asr_single_stretch(
    speech_path: &Path,
    duration: Option<f64>,
) -> Result<(Vec<QiCutMimoSpeechStretch>, Option<f64>, bool), String> {
    let metadata = fs::symlink_metadata(speech_path)
        .map_err(|error| format!("cannot inspect prepared MiMo speech: {error}"))?;
    if !metadata.is_file() || metadata.file_type().is_symlink() || metadata.len() == 0 {
        return Err("prepared MiMo ASR audio is not a non-empty regular file".to_owned());
    }
    if metadata.len() > QICUT_MIMO_ASR_MAX_INPUT_BYTES {
        return Err("prepared MiMo ASR audio exceeds the 100 MiB provider limit".to_owned());
    }
    let bytes = fs::read(speech_path)
        .map_err(|error| format!("cannot read prepared MiMo speech: {error}"))?;
    if bytes.len() as u64 != metadata.len() {
        return Err("prepared MiMo speech changed while reading".to_owned());
    }
    Ok((
        vec![QiCutMimoSpeechStretch {
            start_seconds: 0.0,
            end_seconds: duration.unwrap_or(QICUT_MIMO_ASR_MAX_CHUNK_SECONDS),
            bytes,
        }],
        duration,
        true,
    ))
}

fn qicut_mimo_parse_duration(log: &str) -> Option<f64> {
    let raw = log
        .lines()
        .find_map(|line| line.split_once("Duration:").map(|(_, rest)| rest.trim()))?;
    let clock = raw.split_whitespace().next()?.trim_end_matches(',');
    let mut parts = clock.split(':');
    let hours = parts.next()?.parse::<f64>().ok()?;
    let minutes = parts.next()?.parse::<f64>().ok()?;
    let seconds = parts.next()?.parse::<f64>().ok()?;
    let duration = hours * 3600.0 + minutes * 60.0 + seconds;
    duration.is_finite().then_some(duration)
}

fn qicut_mimo_number_after(line: &str, marker: &str) -> Option<f64> {
    let raw = line.split_once(marker)?.1.trim_start();
    let length = raw
        .char_indices()
        .take_while(|(_, character)| character.is_ascii_digit() || *character == '.')
        .map(|(index, character)| index + character.len_utf8())
        .last()?;
    raw[..length]
        .parse::<f64>()
        .ok()
        .filter(|number| number.is_finite())
}

fn qicut_mimo_joined_text(parts: &[&str]) -> String {
    let mut output = String::new();
    for part in parts.iter().copied().filter(|part| !part.is_empty()) {
        let add_space = !output.is_empty()
            && !output.chars().last().is_some_and(qicut_mimo_is_cjk)
            && !part.chars().next().is_some_and(qicut_mimo_is_cjk);
        if add_space {
            output.push(' ');
        }
        output.push_str(part);
    }
    output
}

fn qicut_mimo_words(
    text: &str,
    start_seconds: f64,
    end_seconds: f64,
    total_duration: Option<f64>,
) -> Vec<Value> {
    let characters = text.chars().collect::<Vec<_>>();
    if characters.is_empty() {
        return Vec::new();
    }
    let step = (end_seconds - start_seconds).max(0.1) / characters.len() as f64;
    let mut words = Vec::<(String, f64, f64)>::new();
    let mut current_word = None;
    for (index, character) in characters.into_iter().enumerate() {
        let start = qicut_mimo_clamp_time(start_seconds + index as f64 * step, total_duration);
        let end = qicut_mimo_clamp_time(start_seconds + (index + 1) as f64 * step, total_duration);
        if character.is_whitespace() {
            current_word = None;
        } else if qicut_mimo_is_word_cjk(character) {
            words.push((character.to_string(), start, end));
            current_word = None;
        } else if qicut_mimo_is_punctuation(character) {
            if let Some(word_index) = current_word.or_else(|| words.len().checked_sub(1)) {
                words[word_index].0.push(character);
                words[word_index].2 = words[word_index].2.max(end);
            } else {
                words.push((character.to_string(), start, end));
                current_word = Some(words.len() - 1);
            }
        } else if let Some(word_index) = current_word {
            words[word_index].0.push(character);
            words[word_index].2 = end;
        } else {
            words.push((character.to_string(), start, end));
            current_word = Some(words.len() - 1);
        }
    }
    words
        .into_iter()
        .map(|(token, start, end)| {
            json!({
                "token": token,
                "start": qicut_mimo_round(start),
                "end": qicut_mimo_round(end.max(start))
            })
        })
        .collect()
}

fn qicut_mimo_clamp_time(seconds: f64, total_duration: Option<f64>) -> f64 {
    let seconds = seconds.max(0.0);
    total_duration.map_or(seconds, |duration| seconds.min(duration))
}

fn qicut_mimo_round(seconds: f64) -> f64 {
    (seconds * 1000.0).round() / 1000.0
}

fn qicut_mimo_is_punctuation(character: char) -> bool {
    character.is_ascii_punctuation()
        || matches!(
            character as u32,
            0x2000..=0x206F
                | 0x2E00..=0x2E7F
                | 0x3001..=0x303F
                | 0xFE10..=0xFE1F
                | 0xFE30..=0xFE4F
                | 0xFF01..=0xFF0F
                | 0xFF1A..=0xFF20
                | 0xFF3B..=0xFF40
                | 0xFF5B..=0xFF65
        )
}

fn qicut_mimo_is_word_cjk(character: char) -> bool {
    matches!(character as u32,
        0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0xF900..=0xFAFF |
        0x3040..=0x30FF | 0x31F0..=0x31FF)
}

fn qicut_mimo_is_cjk(character: char) -> bool {
    qicut_mimo_is_word_cjk(character)
        || matches!(character as u32, 0xAC00..=0xD7AF | 0x1100..=0x11FF)
}

pub(super) fn qicut_mimo_validate_service(
    services: &QiCutServiceStore,
    service_id: &str,
) -> Result<(), String> {
    qicut_mimo_service_origin(services, service_id).map(|_| ())
}

fn qicut_mimo_service_origin(
    services: &QiCutServiceStore,
    service_id: &str,
) -> Result<&'static str, String> {
    let service = services
        .list()
        .map_err(|error| error.to_string())?
        .into_iter()
        .find(|service| service.id == service_id)
        .ok_or_else(|| format!("MiMo service was not found: {service_id}"))?;
    let base = Url::parse(&service.base_url)
        .map_err(|error| format!("MiMo service base URL is invalid: {error}"))?;
    if !service.has_key {
        return Err(format!(
            "MiMo service {service_id} has no protected API key"
        ));
    }
    if base.scheme() != "https"
        || base.port_or_known_default() != Some(443)
        || !matches!(base.path(), "" | "/")
        || base.query().is_some()
        || base.fragment().is_some()
    {
        return Err(
            "MiMo requires one of its exact HTTPS API origins with no base path".to_owned(),
        );
    }
    QICUT_MIMO_TTS_ORIGINS
        .iter()
        .copied()
        .find(|origin| Url::parse(origin).is_ok_and(|expected| base.origin() == expected.origin()))
        .ok_or_else(|| {
            format!(
                "MiMo service must use one of these exact origins: {}",
                QICUT_MIMO_TTS_ORIGINS.join(" or ")
            )
        })
}

pub(super) fn qicut_mimo_speech_voice_catalog() -> Value {
    json!({
        "provider": {
            "id": "mimo",
            "name": "Xiaomi MiMo",
            "models": [{ "id": QICUT_MIMO_TTS_MODEL, "name": "MiMo v2.5 TTS" }]
        },
        "voices": QICUT_MIMO_TTS_VOICES.iter().map(|(id, name)| json!({
            "provider": "mimo",
            "id": id,
            "name": name,
            "description": "MiMo v2.5 TTS voice",
            "gender": null,
            "age": null,
            "language": null,
            "accent": null,
            "tags": ["mimo"],
            "featured": false
        })).collect::<Vec<_>>()
    })
}
