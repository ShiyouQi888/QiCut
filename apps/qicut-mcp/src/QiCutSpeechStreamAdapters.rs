//! Fixed-origin streaming speech adapters for Cartesia and Doubao.

use base64::{Engine as _, engine::general_purpose::STANDARD};
use qicut_services::{QiCutServiceRequest, QiCutServiceStore};
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::HashSet;

pub(super) const QICUT_CARTESIA_SPEECH_ORIGIN: &str = "https://api.cartesia.ai";
pub(super) const QICUT_DOUBAO_SPEECH_ORIGIN: &str = "https://openspeech.bytedance.com";

const QICUT_CARTESIA_MODEL: &str = "sonic-3.6";
const QICUT_DOUBAO_MODEL: &str = "seed-tts-2.0";
const QICUT_DOUBAO_DIALOGUE_MODEL: &str = "seed-podcast";
const QICUT_DOUBAO_DIALOGUE_RESOURCE: &str = "volc.service_type.10050";
const QICUT_CARTESIA_VERSION: &str = "2026-08-14";
const QICUT_SPEECH_SAMPLE_LIMIT: usize = (64 << 20) - 44;
const QICUT_SPEECH_RESPONSE_LIMIT: u64 = 90 << 20;
const QICUT_DOUBAO_DIALOGUE_TURN_LIMIT: usize = 300;
const QICUT_DOUBAO_DIALOGUE_SCRIPT_LIMIT: usize = 10_000;
const QICUT_DOUBAO_DIALOGUE_MAX_TURNS: usize = 256;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum QiCutStreamSpeechProvider {
    Cartesia,
    Doubao,
    DoubaoDialogue,
}

impl QiCutStreamSpeechProvider {
    pub(super) fn id(self) -> &'static str {
        match self {
            Self::Cartesia => "cartesia",
            Self::Doubao | Self::DoubaoDialogue => "doubao",
        }
    }

    pub(super) fn display_name(self) -> &'static str {
        match self {
            Self::Cartesia => "Cartesia",
            Self::Doubao => "Doubao",
            Self::DoubaoDialogue => "Doubao Podcast dialogue",
        }
    }

    fn fixed_origin(self) -> &'static str {
        match self {
            Self::Cartesia => QICUT_CARTESIA_SPEECH_ORIGIN,
            Self::Doubao | Self::DoubaoDialogue => QICUT_DOUBAO_SPEECH_ORIGIN,
        }
    }

    fn path(self) -> &'static str {
        match self {
            Self::Cartesia => "/tts/sse",
            Self::Doubao => "/api/v3/tts/unidirectional",
            Self::DoubaoDialogue => "/api/v3/podcast/sse",
        }
    }
}

pub(super) fn qicut_select_stream_speech_provider(
    provider_override: Option<&str>,
    model: Option<&str>,
) -> Result<Option<QiCutStreamSpeechProvider>, String> {
    match provider_override
        .map(str::trim)
        .map(str::to_ascii_lowercase)
        .as_deref()
    {
        Some("cartesia") => {
            if model == Some(QICUT_CARTESIA_MODEL) {
                Ok(Some(QiCutStreamSpeechProvider::Cartesia))
            } else {
                Err(format!(
                    "Cartesia speech supports only the {QICUT_CARTESIA_MODEL} model"
                ))
            }
        }
        Some("doubao") => match model {
            Some(QICUT_DOUBAO_MODEL) => Ok(Some(QiCutStreamSpeechProvider::Doubao)),
            Some(QICUT_DOUBAO_DIALOGUE_MODEL) => {
                Ok(Some(QiCutStreamSpeechProvider::DoubaoDialogue))
            }
            _ => Err(format!(
                "Doubao speech supports {QICUT_DOUBAO_MODEL} or {QICUT_DOUBAO_DIALOGUE_MODEL}"
            )),
        },
        Some("openai_compatible" | "openai-compatible" | "elevenlabs" | "inworld") => Ok(None),
        Some(other) => Err(format!("speech provider {other:?} is not supported")),
        None if model == Some(QICUT_CARTESIA_MODEL) => {
            Ok(Some(QiCutStreamSpeechProvider::Cartesia))
        }
        None if model == Some(QICUT_DOUBAO_MODEL) => Ok(Some(QiCutStreamSpeechProvider::Doubao)),
        None if model == Some(QICUT_DOUBAO_DIALOGUE_MODEL) => {
            Ok(Some(QiCutStreamSpeechProvider::DoubaoDialogue))
        }
        None => Ok(None),
    }
}

pub(super) struct QiCutStreamSpeechRequestInput {
    pub(super) provider: QiCutStreamSpeechProvider,
    pub(super) model: String,
    pub(super) voice: String,
    pub(super) text: String,
    pub(super) format: Option<String>,
    pub(super) speed: Option<f64>,
    pub(super) instructions: Option<String>,
    pub(super) path_override: Option<String>,
}

pub(super) struct QiCutStreamSpeechRequest {
    pub(super) provider: QiCutStreamSpeechProvider,
    pub(super) model: String,
    pub(super) voice: String,
    pub(super) text: String,
    pub(super) body: Value,
    pub(super) headers: Vec<(String, String)>,
    pub(super) request_id: String,
}

struct QiCutDoubaoDialogueTurn {
    speaker_index: usize,
    text: String,
}

fn qicut_parse_doubao_dialogue_voices(value: &str) -> Result<[String; 2], String> {
    let Some((first, second)) = value.split_once('+') else {
        return Err(
            "seed-podcast requires two Doubao Podcast voice IDs joined with `+`".to_owned(),
        );
    };
    let first = first.trim();
    let second = second.trim();
    if first.is_empty()
        || second.is_empty()
        || second.contains('+')
        || [first, second]
            .into_iter()
            .any(|voice| voice.chars().count() > 256 || voice.chars().any(char::is_control))
    {
        return Err(
            "seed-podcast voice must contain exactly two printable Doubao voice IDs".to_owned(),
        );
    }
    Ok([first.to_owned(), second.to_owned()])
}

fn qicut_parse_doubao_dialogue_turns(script: &str) -> Result<Vec<QiCutDoubaoDialogueTurn>, String> {
    let mut turns = Vec::new();
    let mut total_characters = 0usize;
    for (line_index, line) in script.lines().enumerate() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let leading_trimmed = line.trim_start();
        let (explicit_speaker, spoken_text) = match leading_trimmed.chars().next() {
            Some('1' | '2') => {
                let rest = &leading_trimmed[1..];
                let rest = rest.trim_start();
                if let Some(rest) = rest.strip_prefix(':').or_else(|| rest.strip_prefix('：')) {
                    let speaker_index = usize::from(leading_trimmed.starts_with('2'));
                    (Some(speaker_index), rest.trim())
                } else {
                    (None, trimmed)
                }
            }
            _ => (None, trimmed),
        };
        let spoken_text = spoken_text.trim();
        if spoken_text.is_empty() {
            return Err(format!(
                "seed-podcast line {} has a speaker label but no dialogue text",
                line_index + 1
            ));
        }
        let character_count = spoken_text.chars().count();
        if character_count > QICUT_DOUBAO_DIALOGUE_TURN_LIMIT {
            return Err(format!(
                "seed-podcast line {} has more than {} characters; split it into shorter turns",
                line_index + 1,
                QICUT_DOUBAO_DIALOGUE_TURN_LIMIT
            ));
        }
        total_characters = total_characters.saturating_add(character_count);
        if total_characters > QICUT_DOUBAO_DIALOGUE_SCRIPT_LIMIT {
            return Err(format!(
                "seed-podcast dialogue exceeds {} characters; make it in parts",
                QICUT_DOUBAO_DIALOGUE_SCRIPT_LIMIT
            ));
        }
        if turns.len() >= QICUT_DOUBAO_DIALOGUE_MAX_TURNS {
            return Err(format!(
                "seed-podcast dialogue exceeds {} turns",
                QICUT_DOUBAO_DIALOGUE_MAX_TURNS
            ));
        }
        let speaker_index = explicit_speaker.unwrap_or_else(|| {
            turns
                .last()
                .map_or(0, |turn: &QiCutDoubaoDialogueTurn| 1 - turn.speaker_index)
        });
        turns.push(QiCutDoubaoDialogueTurn {
            speaker_index,
            text: spoken_text.to_owned(),
        });
    }
    if turns.is_empty() {
        return Err("seed-podcast text must contain one dialogue turn per line".to_owned());
    }
    Ok(turns)
}

pub(super) fn qicut_prepare_stream_speech_request(
    input: QiCutStreamSpeechRequestInput,
) -> Result<QiCutStreamSpeechRequest, String> {
    let QiCutStreamSpeechRequestInput {
        provider,
        model,
        voice,
        text,
        format,
        speed,
        instructions,
        path_override,
    } = input;
    let model = model.trim().to_owned();
    let expected_model = match provider {
        QiCutStreamSpeechProvider::Cartesia => QICUT_CARTESIA_MODEL,
        QiCutStreamSpeechProvider::Doubao => QICUT_DOUBAO_MODEL,
        QiCutStreamSpeechProvider::DoubaoDialogue => QICUT_DOUBAO_DIALOGUE_MODEL,
    };
    if model != expected_model {
        return Err(format!(
            "{} speech supports only the {expected_model} model",
            provider.display_name()
        ));
    }
    let voice = voice.trim().to_owned();
    let voice_limit = if provider == QiCutStreamSpeechProvider::DoubaoDialogue {
        513
    } else {
        256
    };
    if voice.is_empty()
        || voice.chars().count() > voice_limit
        || voice.chars().any(char::is_control)
    {
        return Err(format!(
            "voice must contain 1-{voice_limit} printable characters"
        ));
    }
    let text_limit = if provider == QiCutStreamSpeechProvider::DoubaoDialogue {
        QICUT_DOUBAO_DIALOGUE_SCRIPT_LIMIT
    } else {
        4096
    };
    if text.trim().is_empty()
        || text.chars().count() > text_limit
        || text
            .chars()
            .any(|character| character.is_control() && !matches!(character, '\n' | '\r' | '\t'))
    {
        return Err(format!(
            "speech text must contain 1-{text_limit} printable characters"
        ));
    }
    if instructions.is_some_and(|value| !value.trim().is_empty()) {
        return Err(format!(
            "{} speech does not support delivery instructions",
            provider.display_name()
        ));
    }
    if speed.is_some() {
        return Err(format!(
            "{} speech does not support a speed override",
            provider.display_name()
        ));
    }
    if path_override.is_some_and(|value| !value.trim().is_empty()) {
        return Err(format!(
            "{} speech uses a fixed endpoint; path overrides are not supported",
            provider.display_name()
        ));
    }
    if format
        .as_deref()
        .is_some_and(|value| !value.trim().eq_ignore_ascii_case("wav"))
    {
        return Err(format!(
            "{} speech returns WAV audio only",
            provider.display_name()
        ));
    }

    let (voice, dialogue_turns) = if provider == QiCutStreamSpeechProvider::DoubaoDialogue {
        let speakers = qicut_parse_doubao_dialogue_voices(&voice)?;
        let turns = qicut_parse_doubao_dialogue_turns(&text)?;
        (
            format!("{}+{}", speakers[0], speakers[1]),
            Some((speakers, turns)),
        )
    } else {
        (voice, None)
    };
    let request_id = qicut_new_uuid_v4()?;
    let (body, headers) = match provider {
        QiCutStreamSpeechProvider::Cartesia => {
            let language = qicut_script_language(&text);
            let mut body = json!({
                "model_id": model,
                "transcript": text,
                "voice": { "id": voice },
                "output_format": {
                    "container": "raw",
                    "encoding": "pcm_s16le",
                    "sample_rate": 44100
                },
                "add_timestamps": true
            });
            if let Some(language) = language {
                body["language"] = json!(language);
            }
            (
                body,
                vec![
                    ("authorization".to_owned(), "Bearer {key}".to_owned()),
                    (
                        "cartesia-version".to_owned(),
                        QICUT_CARTESIA_VERSION.to_owned(),
                    ),
                ],
            )
        }
        QiCutStreamSpeechProvider::Doubao => {
            let enable_subtitle = qicut_doubao_subtitles_are_supported(&text);
            let mut body = json!({
                "req_params": {
                    "text": text,
                    "speaker": voice,
                    "audio_params": {
                        "format": "pcm",
                        "sample_rate": 24000
                    }
                }
            });
            if enable_subtitle {
                body["req_params"]["audio_params"]["enable_subtitle"] = json!(true);
            }
            (
                body,
                vec![
                    ("x-api-key".to_owned(), "{key}".to_owned()),
                    ("x-api-resource-id".to_owned(), model.clone()),
                    ("x-api-request-id".to_owned(), request_id.clone()),
                ],
            )
        }
        QiCutStreamSpeechProvider::DoubaoDialogue => {
            let (speakers, turns) = dialogue_turns
                .as_ref()
                .expect("Doubao Podcast request is planned with dialogue turns");
            (
                json!({
                    "action": 3,
                    "use_head_music": false,
                    "use_tail_music": false,
                    "nlp_texts": turns.iter().map(|turn| json!({
                        "speaker": speakers[turn.speaker_index],
                        "text": turn.text
                    })).collect::<Vec<_>>(),
                    "audio_config": {"format": "pcm", "sample_rate": 24000}
                }),
                vec![
                    ("x-api-key".to_owned(), "{key}".to_owned()),
                    (
                        "x-api-resource-id".to_owned(),
                        QICUT_DOUBAO_DIALOGUE_RESOURCE.to_owned(),
                    ),
                    ("x-api-request-id".to_owned(), request_id.clone()),
                ],
            )
        }
    };
    Ok(QiCutStreamSpeechRequest {
        provider,
        model,
        voice,
        text,
        body,
        headers,
        request_id,
    })
}

pub(super) struct QiCutStreamSpeechOutput {
    pub(super) bytes: Vec<u8>,
    pub(super) request_id: String,
    pub(super) word_timings: Vec<QiCutSpeechWordTiming>,
}

#[derive(Serialize)]
pub(super) struct QiCutSpeechWordTiming {
    pub(super) token: String,
    pub(super) start: f64,
    pub(super) end: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) speaker: Option<String>,
}

pub(super) fn qicut_synthesize_stream_speech(
    service_id: &str,
    request: &QiCutStreamSpeechRequest,
) -> Result<QiCutStreamSpeechOutput, String> {
    let services = QiCutServiceStore::for_current_user().map_err(|error| error.to_string())?;
    let body = serde_json::to_vec(&request.body).map_err(|error| error.to_string())?;
    let response = services
        .call_fixed_origin_bounded(
            service_id,
            request.provider.fixed_origin(),
            QiCutServiceRequest {
                method: "POST",
                path: request.provider.path(),
                headers: &request.headers,
                content_type: Some("application/json"),
                body: Some(&body),
                response_completion: None,
            },
            QICUT_SPEECH_RESPONSE_LIMIT,
        )
        .map_err(|error| {
            format!(
                "{} request failed; request_id={}: {error}",
                request.provider.display_name(),
                request.request_id
            )
        })?;
    if !(200..300).contains(&response.status) {
        let preview = String::from_utf8_lossy(&response.body)
            .chars()
            .take(2000)
            .collect::<String>();
        return Err(format!(
            "{} returned HTTP {}; request_id={}; response={preview}",
            request.provider.display_name(),
            response.status,
            request.request_id
        ));
    }
    let stream = std::str::from_utf8(&response.body).map_err(|error| {
        format!(
            "{} returned a non-UTF-8 speech stream: {error}",
            request.provider.display_name()
        )
    })?;
    let parsed = match request.provider {
        QiCutStreamSpeechProvider::Cartesia => qicut_parse_cartesia_stream(stream),
        QiCutStreamSpeechProvider::Doubao => qicut_parse_doubao_stream(stream),
        QiCutStreamSpeechProvider::DoubaoDialogue => qicut_parse_doubao_dialogue_stream(stream),
    };
    let (pcm, word_timings, sample_rate) =
        parsed.map_err(|error| format!("{error}; request_id={}", request.request_id))?;
    if pcm.is_empty() {
        return Err(format!(
            "{} returned no audio samples; request_id={}",
            request.provider.display_name(),
            request.request_id
        ));
    }
    let bytes = qicut_wrap_pcm_as_wav(&pcm, sample_rate)?;
    Ok(QiCutStreamSpeechOutput {
        bytes,
        request_id: request.request_id.clone(),
        word_timings,
    })
}

fn qicut_parse_cartesia_stream(
    stream: &str,
) -> Result<(Vec<u8>, Vec<QiCutSpeechWordTiming>, u32), String> {
    let mut pcm = Vec::new();
    let mut word_timings = Vec::new();
    let mut data = String::new();
    for line in stream.lines().map(|line| line.trim_end_matches('\r')) {
        if line.is_empty() {
            qicut_consume_cartesia_sse_data(&mut pcm, &mut word_timings, &mut data)?;
        } else if let Some(value) = line.strip_prefix("data:") {
            if !data.is_empty() {
                data.push('\n');
            }
            data.push_str(value.trim());
        }
    }
    qicut_consume_cartesia_sse_data(&mut pcm, &mut word_timings, &mut data)?;
    Ok((pcm, word_timings, 44_100))
}

fn qicut_consume_cartesia_sse_data(
    pcm: &mut Vec<u8>,
    word_timings: &mut Vec<QiCutSpeechWordTiming>,
    data: &mut String,
) -> Result<(), String> {
    if data.is_empty() {
        return Ok(());
    }
    let event: Value = serde_json::from_str(data)
        .map_err(|error| format!("Cartesia returned invalid SSE JSON: {error}"))?;
    data.clear();
    match event.get("type").and_then(Value::as_str) {
        Some("error") => {
            let status = event
                .get("status_code")
                .and_then(Value::as_u64)
                .map_or_else(|| "error".to_owned(), |value| value.to_string());
            let message = event
                .get("message")
                .and_then(Value::as_str)
                .or_else(|| event.get("title").and_then(Value::as_str))
                .unwrap_or("provider stream failed");
            return Err(format!("Cartesia answered {status}: {message}"));
        }
        Some("chunk") => {
            if let Some(encoded) = event.get("data").and_then(Value::as_str) {
                qicut_append_pcm_base64(pcm, encoded, "Cartesia")?;
            }
        }
        Some("timestamps") => {
            if let Some(timestamps) = event.get("word_timestamps") {
                qicut_collect_cartesia_word_timings(word_timings, timestamps);
            }
        }
        _ => {}
    }
    Ok(())
}

fn qicut_parse_doubao_stream(
    stream: &str,
) -> Result<(Vec<u8>, Vec<QiCutSpeechWordTiming>, u32), String> {
    let mut pcm = Vec::new();
    let mut word_timings = Vec::new();
    let mut seen = HashSet::new();
    for line in stream
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
    {
        let line = line.strip_prefix("data:").map(str::trim).unwrap_or(line);
        let event: Value = serde_json::from_str(line)
            .map_err(|error| format!("Doubao returned invalid speech JSON: {error}"))?;
        let code = event.get("code").and_then(Value::as_i64).unwrap_or(-1);
        if code != 0 && code != 20_000_000 {
            let message = event
                .get("message")
                .and_then(Value::as_str)
                .unwrap_or("speech service error");
            let detail = if code == 55_000_000 {
                " Internal speech service error; check the provider status before retrying."
            } else {
                ""
            };
            return Err(format!(
                "Doubao synthesis failed ({code}); request details are protected.{detail} {message}"
            ));
        }
        if let Some(encoded) = event.get("data").and_then(Value::as_str) {
            qicut_append_pcm_base64(&mut pcm, encoded, "Doubao")?;
        }
        if let Some(words) = event.pointer("/sentence/words").and_then(Value::as_array) {
            for word in words {
                let token = word.get("word").and_then(Value::as_str).unwrap_or_default();
                let start = word.get("startTime").and_then(Value::as_f64);
                let end = word.get("endTime").and_then(Value::as_f64);
                let timing_key = format!("{start:?}/{end:?}/{token}");
                if !token.trim().is_empty()
                    && let (Some(start), Some(end)) = (start, end)
                    && start.is_finite()
                    && end.is_finite()
                    && start >= 0.0
                    && end >= start
                    && seen.insert(timing_key)
                    && word_timings.len() < 4096
                {
                    word_timings.push(QiCutSpeechWordTiming {
                        token: token.to_owned(),
                        start,
                        end,
                        speaker: None,
                    });
                }
            }
        }
    }
    Ok((pcm, word_timings, 24_000))
}

struct QiCutDoubaoDialogueRound {
    speaker: String,
    text: String,
    start_byte: usize,
}

struct QiCutDoubaoDialogueState {
    pcm: Vec<u8>,
    word_timings: Vec<QiCutSpeechWordTiming>,
    round: Option<QiCutDoubaoDialogueRound>,
    finished: bool,
}

fn qicut_parse_doubao_dialogue_stream(
    stream: &str,
) -> Result<(Vec<u8>, Vec<QiCutSpeechWordTiming>, u32), String> {
    let mut state = QiCutDoubaoDialogueState {
        pcm: Vec::new(),
        word_timings: Vec::new(),
        round: None,
        finished: false,
    };
    let mut event = String::new();
    let mut data = Vec::new();
    for line in stream.lines().map(|line| line.trim_end_matches('\r')) {
        if line.is_empty() {
            qicut_consume_doubao_dialogue_event(&mut state, &event, &data)?;
            event.clear();
            data.clear();
        } else if line.starts_with(':') {
            continue;
        } else if let Some(value) = line.strip_prefix("event:") {
            event = value.trim().to_owned();
        } else if let Some(value) = line.strip_prefix("data:") {
            data.push(value.strip_prefix(' ').unwrap_or(value).to_owned());
        }
    }
    qicut_consume_doubao_dialogue_event(&mut state, &event, &data)?;
    if !state.finished {
        return Err("Doubao Podcast ended before confirming dialogue completion".to_owned());
    }
    if state.pcm.is_empty() {
        return Err("Doubao Podcast completed without returning audio".to_owned());
    }
    Ok((state.pcm, state.word_timings, 24_000))
}

fn qicut_consume_doubao_dialogue_event(
    state: &mut QiCutDoubaoDialogueState,
    event: &str,
    data: &[String],
) -> Result<(), String> {
    if event.is_empty() || data.is_empty() {
        return Ok(());
    }
    let body_text = data.join("\n");
    let body: Value = serde_json::from_str(&body_text)
        .map_err(|error| format!("Doubao Podcast returned invalid {event} SSE JSON: {error}"))?;
    let payload = body.get("payload").unwrap_or(&body);
    match event {
        "153" => {
            let reason = body
                .get("message")
                .and_then(Value::as_str)
                .or_else(|| payload.get("message").and_then(Value::as_str))
                .map(str::to_owned)
                .or_else(|| body.get("code").map(Value::to_string))
                .unwrap_or_else(|| "provider dialogue failed".to_owned());
            let reason = reason.chars().take(1000).collect::<String>();
            return Err(format!("Doubao Podcast failed: {reason}"));
        }
        "151" => return Err("Doubao Podcast canceled the dialogue".to_owned()),
        "360" => {
            let speaker = payload
                .get("speaker")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .trim();
            if speaker.is_empty() {
                state.round = None;
                return Ok(());
            }
            if speaker.chars().count() > 256 || speaker.chars().any(char::is_control) {
                return Err("Doubao Podcast returned an invalid speaker label".to_owned());
            }
            state.round = Some(QiCutDoubaoDialogueRound {
                speaker: speaker.to_owned(),
                text: payload
                    .get("text")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .trim()
                    .to_owned(),
                start_byte: state.pcm.len(),
            });
        }
        "361" => {
            if let Some(encoded) = body.get("data").and_then(Value::as_str) {
                qicut_append_pcm_base64(&mut state.pcm, encoded, "Doubao Podcast")?;
            }
        }
        "362" => {
            if payload
                .get("is_error")
                .and_then(Value::as_bool)
                .unwrap_or(false)
            {
                return Err(format!(
                    "Doubao Podcast could not speak dialogue turn {}",
                    state.word_timings.len() + 1
                ));
            }
            if let Some(round) = state.round.take()
                && !round.text.is_empty()
            {
                state.word_timings.push(QiCutSpeechWordTiming {
                    token: round.text,
                    start: round.start_byte as f64 / 48_000.0,
                    end: state.pcm.len() as f64 / 48_000.0,
                    speaker: Some(round.speaker),
                });
            }
        }
        "152" => {
            let code = body.get("code").or_else(|| payload.get("code"));
            let success = code.is_none_or(|code| {
                code.as_i64() == Some(20_000_000) || code.as_str() == Some("20000000")
            });
            if !success {
                return Err(format!(
                    "Doubao Podcast completed with provider code {}",
                    code.map(Value::to_string).unwrap_or_default()
                ));
            }
            state.finished = true;
        }
        _ => {}
    }
    Ok(())
}

fn qicut_collect_cartesia_word_timings(
    output: &mut Vec<QiCutSpeechWordTiming>,
    timestamps: &Value,
) {
    let words = timestamps.get("words").and_then(Value::as_array);
    let starts = timestamps.get("start").and_then(Value::as_array);
    let ends = timestamps.get("end").and_then(Value::as_array);
    let (Some(words), Some(starts), Some(ends)) = (words, starts, ends) else {
        return;
    };
    for ((word, start), end) in words.iter().zip(starts).zip(ends) {
        let token = word.as_str().unwrap_or_default();
        let start = start.as_f64();
        let end = end.as_f64();
        if !token.trim().is_empty()
            && let (Some(start), Some(end)) = (start, end)
            && start.is_finite()
            && end.is_finite()
            && start >= 0.0
            && end >= start
            && output.len() < 4096
        {
            output.push(QiCutSpeechWordTiming {
                token: token.to_owned(),
                start,
                end,
                speaker: None,
            });
        }
    }
}

fn qicut_append_pcm_base64(pcm: &mut Vec<u8>, encoded: &str, provider: &str) -> Result<(), String> {
    let remaining = QICUT_SPEECH_SAMPLE_LIMIT.saturating_sub(pcm.len());
    let encoded_limit = remaining.div_ceil(3).saturating_mul(4).saturating_add(4);
    if encoded.len() > encoded_limit {
        return Err(format!(
            "{provider} speech exceeds QiCut's 64 MiB audio limit"
        ));
    }
    let chunk = STANDARD
        .decode(encoded)
        .map_err(|error| format!("{provider} returned invalid base64 PCM: {error}"))?;
    if chunk.len() > remaining {
        return Err(format!(
            "{provider} speech exceeds QiCut's 64 MiB audio limit"
        ));
    }
    if !chunk.len().is_multiple_of(2) {
        return Err(format!("{provider} returned misaligned 16-bit PCM samples"));
    }
    pcm.extend_from_slice(&chunk);
    Ok(())
}

pub(super) fn qicut_wrap_pcm_as_wav(pcm: &[u8], sample_rate: u32) -> Result<Vec<u8>, String> {
    if pcm.is_empty() || !pcm.len().is_multiple_of(2) || pcm.len() > QICUT_SPEECH_SAMPLE_LIMIT {
        return Err(
            "speech PCM is empty, misaligned, or exceeds QiCut's 64 MiB audio limit".to_owned(),
        );
    }
    let data_len = u32::try_from(pcm.len()).map_err(|error| error.to_string())?;
    let riff_len = data_len
        .checked_add(36)
        .ok_or_else(|| "speech WAV size overflow".to_owned())?;
    let byte_rate = sample_rate
        .checked_mul(2)
        .ok_or_else(|| "speech WAV sample rate overflow".to_owned())?;
    let mut wav = Vec::with_capacity(pcm.len() + 44);
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&riff_len.to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&16_u32.to_le_bytes());
    wav.extend_from_slice(&1_u16.to_le_bytes());
    wav.extend_from_slice(&1_u16.to_le_bytes());
    wav.extend_from_slice(&sample_rate.to_le_bytes());
    wav.extend_from_slice(&byte_rate.to_le_bytes());
    wav.extend_from_slice(&2_u16.to_le_bytes());
    wav.extend_from_slice(&16_u16.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&data_len.to_le_bytes());
    wav.extend_from_slice(pcm);
    Ok(wav)
}

fn qicut_script_language(text: &str) -> Option<&'static str> {
    if text
        .chars()
        .any(|character| matches!(character as u32, 0x3040..=0x30ff))
    {
        Some("ja")
    } else if text
        .chars()
        .any(|character| matches!(character as u32, 0xac00..=0xd7af))
    {
        Some("ko")
    } else if text
        .chars()
        .any(|character| matches!(character as u32, 0x3400..=0x9fff))
    {
        Some("zh")
    } else {
        None
    }
}

fn qicut_doubao_subtitles_are_supported(text: &str) -> bool {
    !text.chars().any(|character| {
        matches!(
            character as u32,
            0x3040..=0x30ff | 0xac00..=0xd7af | 0x0600..=0x06ff | 0x0400..=0x04ff
        )
    })
}

pub(super) fn qicut_new_uuid_v4() -> Result<String, String> {
    let mut bytes = [0_u8; 16];
    getrandom::fill(&mut bytes)
        .map_err(|error| format!("could not generate speech request ID: {error}"))?;
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    Ok(format!(
        "{:02x}{:02x}{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        bytes[0],
        bytes[1],
        bytes[2],
        bytes[3],
        bytes[4],
        bytes[5],
        bytes[6],
        bytes[7],
        bytes[8],
        bytes[9],
        bytes[10],
        bytes[11],
        bytes[12],
        bytes[13],
        bytes[14],
        bytes[15]
    ))
}

pub(super) fn qicut_doubao_dialogue_voice_catalog() -> Value {
    json!({
        "model": {
            "id": QICUT_DOUBAO_DIALOGUE_MODEL,
            "name": "Doubao Podcast",
            "dialogue": true
        },
        "voices": [
            {
                "provider": "doubao",
                "model": QICUT_DOUBAO_DIALOGUE_MODEL,
                "id": "zh_male_liufei_v2_saturn_bigtts+zh_male_xiaolei_v2_saturn_bigtts",
                "name": "刘飞 & 潇磊",
                "description": "Doubao Podcast pair · two men talking",
                "language": "zh",
                "gender": null,
                "speakers": ["刘飞", "潇磊"]
            },
            {
                "provider": "doubao",
                "model": QICUT_DOUBAO_DIALOGUE_MODEL,
                "id": "zh_female_mizaitongxue_v2_saturn_bigtts+zh_male_dayixiansheng_v2_saturn_bigtts",
                "name": "咪仔 & 大意先生",
                "description": "Doubao Podcast pair · a woman and a man",
                "language": "zh",
                "gender": null,
                "speakers": ["咪仔", "大意先生"]
            }
        ]
    })
}
