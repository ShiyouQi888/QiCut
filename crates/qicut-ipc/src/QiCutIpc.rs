//! Authenticated loopback control for a running QiCut desktop session.

use std::{net::SocketAddr, time::Duration};

use serde::{Deserialize, Serialize};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
    time::timeout,
};

pub const QICUT_DESKTOP_IPC_SCHEMA_VERSION: u32 = 6;
pub const QICUT_DESKTOP_IPC_MAX_MESSAGE_BYTES: usize = 16_384;
pub const QICUT_DESKTOP_PLAYBACK_SOLO_TRACK_LIMIT: usize = 96;
const QICUT_DESKTOP_IPC_TIMEOUT: Duration = Duration::from_secs(3);

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct QiCutDesktopIpcEndpoint {
    pub address: String,
    pub token: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub enum QiCutPlaybackAction {
    Play,
    Pause,
    Seek { time_us: u64 },
    SetShuttle { rate: i8 },
    SetSoloTracks { track_ids: Vec<String> },
    SetRange { start_us: u64, end_us: u64 },
    ClearRange,
    PlayRange,
    SetLoop { enabled: bool },
    OpenWorkbench { workbench: QiCutDesktopWorkbench },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum QiCutDesktopWorkbench {
    Canvas,
    Screening,
    Color,
    Edit,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct QiCutPlaybackRange {
    pub start_us: u64,
    pub end_us: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct QiCutPlaybackControlRequest {
    pub schema_version: u32,
    pub request_id: String,
    pub project_id: String,
    pub sequence_id: Option<String>,
    pub token: String,
    pub action: QiCutPlaybackAction,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct QiCutPlaybackControlResponse {
    pub schema_version: u32,
    pub request_id: String,
    pub project_id: String,
    pub sequence_id: Option<String>,
    pub ok: bool,
    pub playing: bool,
    pub loop_enabled: bool,
    pub shuttle_rate: Option<i8>,
    pub playhead_us: u64,
    pub solo_track_ids: Vec<String>,
    pub marked_range: Option<QiCutPlaybackRange>,
    pub error: Option<String>,
}

pub async fn qicut_send_playback_control(
    endpoint: &QiCutDesktopIpcEndpoint,
    mut request: QiCutPlaybackControlRequest,
) -> Result<QiCutPlaybackControlResponse, String> {
    let address = endpoint
        .address
        .parse::<SocketAddr>()
        .map_err(|error| format!("QiCut desktop IPC address is invalid: {error}"))?;
    if !address.ip().is_loopback() {
        return Err("QiCut desktop IPC only accepts a loopback address".to_owned());
    }
    if endpoint.token.len() < 32 || endpoint.token.len() > 128 {
        return Err("QiCut desktop IPC token has an invalid length".to_owned());
    }
    request.schema_version = QICUT_DESKTOP_IPC_SCHEMA_VERSION;
    request.token.clone_from(&endpoint.token);
    let request_id = request.request_id.clone();
    let project_id = request.project_id.clone();

    timeout(QICUT_DESKTOP_IPC_TIMEOUT, async move {
        let mut stream = TcpStream::connect(address)
            .await
            .map_err(|error| format!("Could not connect to the active QiCut desktop: {error}"))?;
        let mut bytes = serde_json::to_vec(&request)
            .map_err(|error| format!("Could not encode QiCut desktop command: {error}"))?;
        bytes.push(b'\n');
        if bytes.len() > QICUT_DESKTOP_IPC_MAX_MESSAGE_BYTES {
            return Err("QiCut desktop command exceeds the 16 KiB message limit".to_owned());
        }
        stream
            .write_all(&bytes)
            .await
            .map_err(|error| format!("Could not send QiCut desktop command: {error}"))?;
        stream
            .flush()
            .await
            .map_err(|error| format!("Could not flush QiCut desktop command: {error}"))?;

        let mut response_bytes = Vec::with_capacity(512);
        loop {
            let mut chunk = [0_u8; 512];
            let count = stream
                .read(&mut chunk)
                .await
                .map_err(|error| format!("Could not read QiCut desktop response: {error}"))?;
            if count == 0 {
                return Err(
                    "QiCut desktop closed the control connection without a response".to_owned(),
                );
            }
            if response_bytes.len().saturating_add(count) > QICUT_DESKTOP_IPC_MAX_MESSAGE_BYTES {
                return Err("QiCut desktop response exceeds the 16 KiB message limit".to_owned());
            }
            response_bytes.extend_from_slice(&chunk[..count]);
            if response_bytes.contains(&b'\n') {
                break;
            }
        }
        let line_end = response_bytes
            .iter()
            .position(|byte| *byte == b'\n')
            .unwrap_or(response_bytes.len());
        let response: QiCutPlaybackControlResponse =
            serde_json::from_slice(&response_bytes[..line_end])
                .map_err(|error| format!("QiCut desktop response is invalid: {error}"))?;
        if response.schema_version != QICUT_DESKTOP_IPC_SCHEMA_VERSION
            || response.request_id != request_id
            || response.project_id != project_id
        {
            return Err("QiCut desktop response did not match the request".to_owned());
        }
        Ok(response)
    })
    .await
    .map_err(|_| "Timed out waiting for the QiCut desktop playback response".to_owned())?
}

pub async fn qicut_read_playback_control_request(
    stream: &mut TcpStream,
) -> Result<QiCutPlaybackControlRequest, String> {
    let mut bytes = Vec::with_capacity(512);
    loop {
        let mut chunk = [0_u8; 512];
        let count = stream
            .read(&mut chunk)
            .await
            .map_err(|error| format!("Could not read QiCut desktop command: {error}"))?;
        if count == 0 {
            return Err("QiCut desktop command ended before its newline".to_owned());
        }
        if bytes.len().saturating_add(count) > QICUT_DESKTOP_IPC_MAX_MESSAGE_BYTES {
            return Err("QiCut desktop command exceeds the 16 KiB message limit".to_owned());
        }
        bytes.extend_from_slice(&chunk[..count]);
        if bytes.contains(&b'\n') {
            break;
        }
    }
    let line_end = bytes
        .iter()
        .position(|byte| *byte == b'\n')
        .unwrap_or(bytes.len());
    serde_json::from_slice(&bytes[..line_end])
        .map_err(|error| format!("QiCut desktop command is invalid: {error}"))
}

pub async fn qicut_write_playback_control_response(
    stream: &mut TcpStream,
    response: &QiCutPlaybackControlResponse,
) -> Result<(), String> {
    let mut bytes = serde_json::to_vec(response)
        .map_err(|error| format!("Could not encode QiCut desktop response: {error}"))?;
    bytes.push(b'\n');
    if bytes.len() > QICUT_DESKTOP_IPC_MAX_MESSAGE_BYTES {
        return Err("QiCut desktop response exceeds the 16 KiB message limit".to_owned());
    }
    stream
        .write_all(&bytes)
        .await
        .map_err(|error| format!("Could not send QiCut desktop response: {error}"))
}
