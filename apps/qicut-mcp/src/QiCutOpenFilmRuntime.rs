//! OpenFilm's account-backed generation protocol, isolated from MCP schema and project editing.

use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::Read,
    path::PathBuf,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use base64::{Engine as _, engine::general_purpose::STANDARD};
use qicut_core::QiCutProjectStore;
use qicut_project::{QiCutAssetKind, QiCutProject};
use qicut_services::{QiCutServiceCallResponse, QiCutServiceRequest, QiCutServiceStore};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use zeroize::Zeroizing;

use super::qicut_openfilm_jobs::{
    QiCutOpenFilmInputFile, QiCutOpenFilmJob, QiCutOpenFilmJobs, QiCutOpenFilmOutput,
};

const QICUT_OPENFILM_FILE_LIMIT_BYTES: u64 = 200 << 20;
const QICUT_OPENFILM_TOTAL_INPUT_LIMIT_BYTES: u64 = 1 << 30;
const QICUT_OPENFILM_INLINE_LIMIT_BYTES: u64 = 48 << 20;
const QICUT_OPENFILM_API_RESPONSE_LIMIT_BYTES: u64 = 200 << 20;
const QICUT_OPENFILM_API_TIMEOUT: Duration = Duration::from_secs(45);
const QICUT_OPENFILM_TRANSFER_TIMEOUT: Duration = Duration::from_secs(600);
const QICUT_OPENFILM_RUN_BODY_LIMIT_BYTES: usize = 192 << 20;
const QICUT_OPENFILM_SAFE_RECEIPT_LIMIT_BYTES: usize = 64 << 10;

pub(super) type QiCutOpenFilmResult<T> = Result<T, (String, String)>;

pub(super) struct QiCutOpenFilmInputRef {
    pub(super) path: String,
    pub(super) asset_id: String,
}

pub(super) struct QiCutOpenFilmSubmitRequest {
    pub(super) service_id: String,
    pub(super) operation_id: String,
    pub(super) verb: String,
    pub(super) model: Option<String>,
    pub(super) arguments: Value,
    pub(super) inputs: Vec<QiCutOpenFilmInputRef>,
    pub(super) asset_id_prefix: String,
    pub(super) expected_revision: u64,
    pub(super) cost_approved_by_user: bool,
}

#[derive(Clone)]
pub(super) struct QiCutOpenFilmRemoteFile {
    pub(super) path: String,
    pub(super) content_type: Option<String>,
    pub(super) url: Option<String>,
    pub(super) base64: Option<String>,
}

pub(super) struct QiCutOpenFilmDownloadedFile {
    pub(super) content_type: Option<String>,
    pub(super) bytes: Vec<u8>,
}

pub(super) struct QiCutOpenFilmRefresh {
    pub(super) job: QiCutOpenFilmJob,
    pub(super) remote_files: Option<Vec<QiCutOpenFilmRemoteFile>>,
    pub(super) unknown_run: bool,
}

struct QiCutOpenFilmResolvedInput {
    path: String,
    asset_id: String,
    local_path: PathBuf,
    sha256: String,
    bytes: u64,
}

struct QiCutOpenFilmApiRequest<'a> {
    method: &'a str,
    path: &'a str,
    headers: &'a [(String, String)],
    content_type: Option<&'a str>,
    body: Option<&'a [u8]>,
    response_limit: u64,
    timeout: Duration,
}

pub(super) fn qicut_openfilm_submit(
    store: &QiCutProjectStore,
    jobs: &QiCutOpenFilmJobs,
    project: &QiCutProject,
    request: QiCutOpenFilmSubmitRequest,
) -> QiCutOpenFilmResult<Value> {
    qicut_openfilm_validate_request(&request)?;
    let resolved_inputs = qicut_openfilm_resolve_inputs(store, project, &request)?;
    let input_records = resolved_inputs
        .iter()
        .map(|input| QiCutOpenFilmInputFile {
            path: input.path.clone(),
            asset_id: input.asset_id.clone(),
            sha256: input.sha256.clone(),
            bytes: input.bytes,
        })
        .collect::<Vec<_>>();
    let request_fingerprint = qicut_openfilm_fingerprint(&request, &input_records)?;

    let candidate = QiCutOpenFilmJob {
        operation_id: request.operation_id.clone(),
        request_fingerprint,
        service_id: request.service_id.clone(),
        verb: request.verb.clone(),
        model: request.model.clone().unwrap_or_default(),
        arguments: request.arguments.clone(),
        inputs: input_records,
        asset_id_prefix: request.asset_id_prefix.clone(),
        run_key: qicut_openfilm_random_id()?,
        status: "reserved".to_owned(),
        outputs: Vec::new(),
        receipt: None,
        files_unavailable: false,
        acknowledged: false,
        acknowledgement_supported: None,
        timeline_placement: None,
        timeline_plan: None,
        timeline_placement_completed: false,
        created_at_unix_ms: qicut_openfilm_now_ms(),
        updated_at_unix_ms: qicut_openfilm_now_ms(),
    };
    let existing = jobs
        .get(&project.project_id, &request.operation_id)
        .map_err(|error| qicut_openfilm_error(error, "OpenFilm job journal could not be read"))?;
    if existing.is_none() {
        if project.revision != request.expected_revision {
            return Err((
                "REVISION_CONFLICT".to_owned(),
                format!(
                    "expected project revision {}, current revision is {}",
                    request.expected_revision, project.revision
                ),
            ));
        }
        if !request.cost_approved_by_user {
            return Err((
                "COST_APPROVAL_REQUIRED".to_owned(),
                "OpenFilm generation can incur account charges; set cost_approved_by_user only after the user approves this request".to_owned(),
            ));
        }
        if (1..=32).any(|ordinal| {
            let asset_id = format!("{}-{ordinal:02}", request.asset_id_prefix);
            project.assets.iter().any(|asset| asset.id == asset_id)
        }) {
            return Err((
                "ASSET_ID_PREFIX_CONFLICT".to_owned(),
                "one or more deterministic output asset IDs already exist in this project; choose a fresh output_asset_id_prefix before approving a new run".to_owned(),
            ));
        }
        qicut_openfilm_validate_live_model(&request)?;
    }
    let reserved = jobs
        .reserve(&project.project_id, candidate)
        .map_err(|error| qicut_openfilm_error(error, "OpenFilm request could not be reserved"))?;
    let job = match reserved {
        Some(job) => job,
        None => jobs
            .get(&project.project_id, &request.operation_id)
            .map_err(|error| qicut_openfilm_error(error, "OpenFilm job journal could not be read"))?
            .ok_or_else(|| {
                qicut_openfilm_error("JOB_NOT_FOUND", "newly reserved OpenFilm job disappeared")
            })?,
    };
    if job.status != "reserved" {
        return Ok(qicut_openfilm_job_summary(&job));
    }

    let services = QiCutServiceStore::for_current_user()
        .map_err(|error| ("SERVICE_SETTINGS_ERROR".to_owned(), error.to_string()))?;
    if existing.is_some() {
        let refresh = qicut_openfilm_refresh(&services, jobs, project, &job)?;
        if !refresh.unknown_run {
            return Ok(qicut_openfilm_job_summary(&refresh.job));
        }
    }

    let inputs = qicut_openfilm_upload_inputs(&services, &job, &resolved_inputs)?;
    let mut body_value = json!({
        "verb": job.verb,
        "args": job.arguments,
        "inputs": inputs,
        "results": "links"
    });
    if !job.model.is_empty() {
        body_value
            .as_object_mut()
            .ok_or_else(|| {
                (
                    "OPENFILM_REQUEST_INVALID".to_owned(),
                    "OpenFilm run body is not an object".to_owned(),
                )
            })?
            .insert("model".to_owned(), json!(job.model));
    }
    let body = Zeroizing::new(
        serde_json::to_vec(&body_value)
            .map_err(|error| ("OPENFILM_REQUEST_INVALID".to_owned(), error.to_string()))?,
    );
    if body.len() > QICUT_OPENFILM_RUN_BODY_LIMIT_BYTES {
        return Err((
            "OPENFILM_REQUEST_TOO_LARGE".to_owned(),
            "OpenFilm run request exceeds QiCut's 192 MiB bound".to_owned(),
        ));
    }
    let headers = vec![
        ("idempotency-key".to_owned(), job.run_key.clone()),
        ("prefer".to_owned(), "respond-async".to_owned()),
    ];
    let response = qicut_openfilm_api_call(
        &services,
        &job.service_id,
        QiCutOpenFilmApiRequest {
            method: "POST",
            path: "/v1/media/run",
            headers: &headers,
            content_type: Some("application/json"),
            body: Some(body.as_slice()),
            response_limit: QICUT_OPENFILM_API_RESPONSE_LIMIT_BYTES,
            timeout: QICUT_OPENFILM_API_TIMEOUT,
        },
    )?;
    qicut_openfilm_apply_remote_response(jobs, project, &job, response)
        .map(|refresh| qicut_openfilm_job_summary(&refresh.job))
}

pub(super) fn qicut_openfilm_status(
    jobs: &QiCutOpenFilmJobs,
    project: &QiCutProject,
    operation_id: &str,
) -> QiCutOpenFilmResult<Value> {
    let job = jobs
        .get(&project.project_id, operation_id)
        .map_err(|error| qicut_openfilm_error(error, "OpenFilm job journal could not be read"))?
        .ok_or_else(|| {
            (
                "JOB_NOT_FOUND".to_owned(),
                format!("OpenFilm operation `{operation_id}` was not found in this project"),
            )
        })?;
    let services = QiCutServiceStore::for_current_user()
        .map_err(|error| ("SERVICE_SETTINGS_ERROR".to_owned(), error.to_string()))?;
    let refreshed = qicut_openfilm_refresh(&services, jobs, project, &job)?;
    let mut summary = qicut_openfilm_job_summary(&refreshed.job);
    if refreshed.unknown_run {
        summary["remote_status"] = json!("unknown");
        summary["recovery"] = json!(
            "Call media.openfilm_run again with the identical request; QiCut will reuse its durable idempotency key."
        );
    }
    Ok(summary)
}

pub(super) fn qicut_openfilm_refresh_for_take(
    jobs: &QiCutOpenFilmJobs,
    project: &QiCutProject,
    operation_id: &str,
) -> QiCutOpenFilmResult<QiCutOpenFilmRefresh> {
    let job = jobs
        .get(&project.project_id, operation_id)
        .map_err(|error| qicut_openfilm_error(error, "OpenFilm job journal could not be read"))?
        .ok_or_else(|| {
            (
                "JOB_NOT_FOUND".to_owned(),
                format!("OpenFilm operation `{operation_id}` was not found in this project"),
            )
        })?;
    let services = QiCutServiceStore::for_current_user()
        .map_err(|error| ("SERVICE_SETTINGS_ERROR".to_owned(), error.to_string()))?;
    qicut_openfilm_refresh(&services, jobs, project, &job)
}

pub(super) fn qicut_openfilm_download_file(
    service_id: &str,
    file: &QiCutOpenFilmRemoteFile,
) -> QiCutOpenFilmResult<QiCutOpenFilmDownloadedFile> {
    let services = QiCutServiceStore::for_current_user()
        .map_err(|error| ("SERVICE_SETTINGS_ERROR".to_owned(), error.to_string()))?;
    let expected_limit = qicut_openfilm_file_limit(file.content_type.as_deref(), &file.path);
    let (bytes, response_content_type) = if let Some(url) = file.url.as_deref() {
        let response = services
            .openfilm_download_signed_file(
                service_id,
                url,
                expected_limit,
                QICUT_OPENFILM_TRANSFER_TIMEOUT,
            )
            .map_err(|error| {
                (
                    "OPENFILM_RESULT_DOWNLOAD_FAILED".to_owned(),
                    error.to_string(),
                )
            })?;
        if !(200..300).contains(&response.status) {
            return Err((
                "OPENFILM_RESULT_DOWNLOAD_FAILED".to_owned(),
                format!(
                    "OpenFilm signed result download returned HTTP {}",
                    response.status
                ),
            ));
        }
        (response.body, response.content_type)
    } else if let Some(encoded) = file.base64.as_deref() {
        let encoded_limit = expected_limit
            .saturating_add(2)
            .saturating_div(3)
            .saturating_mul(4);
        if encoded.len() as u64 > encoded_limit {
            return Err((
                "OPENFILM_RESULT_TOO_LARGE".to_owned(),
                "inline OpenFilm result exceeds the media-kind size limit".to_owned(),
            ));
        }
        let decoded = STANDARD.decode(encoded.as_bytes()).map_err(|error| {
            (
                "OPENFILM_RESULT_INVALID".to_owned(),
                format!("OpenFilm returned invalid base64 result bytes: {error}"),
            )
        })?;
        (decoded, None)
    } else {
        return Err((
            "OPENFILM_RESULT_MISSING".to_owned(),
            format!(
                "OpenFilm did not provide bytes or a signed URL for {}",
                file.path
            ),
        ));
    };
    if bytes.is_empty() || bytes.len() as u64 > expected_limit {
        return Err((
            "OPENFILM_RESULT_TOO_LARGE".to_owned(),
            format!(
                "OpenFilm result {} is empty or exceeds its bounded size",
                file.path
            ),
        ));
    }
    let response_content_type = response_content_type
        .map(|value| qicut_openfilm_normalize_content_type(&value))
        .filter(|value| {
            !matches!(
                value.as_str(),
                "application/octet-stream" | "binary/octet-stream"
            )
        });
    let content_type = response_content_type.or_else(|| {
        file.content_type
            .as_deref()
            .map(qicut_openfilm_normalize_content_type)
    });
    Ok(QiCutOpenFilmDownloadedFile {
        content_type,
        bytes,
    })
}

pub(super) fn qicut_openfilm_acknowledge(job: &QiCutOpenFilmJob) -> QiCutOpenFilmResult<bool> {
    let services = QiCutServiceStore::for_current_user()
        .map_err(|error| ("SERVICE_SETTINGS_ERROR".to_owned(), error.to_string()))?;
    let body = Zeroizing::new(
        serde_json::to_vec(&json!({ "key": job.run_key }))
            .map_err(|error| ("OPENFILM_ACK_FAILED".to_owned(), error.to_string()))?,
    );
    let response = qicut_openfilm_api_call(
        &services,
        &job.service_id,
        QiCutOpenFilmApiRequest {
            method: "POST",
            path: "/v1/media/ack",
            headers: &[],
            content_type: Some("application/json"),
            body: Some(body.as_slice()),
            response_limit: 1 << 20,
            timeout: Duration::from_secs(5),
        },
    )?;
    match response.status {
        404 | 405 => Ok(false),
        200..=299 => Ok(true),
        status => Err((
            "OPENFILM_ACK_FAILED".to_owned(),
            format!("OpenFilm run acknowledgement returned HTTP {status}"),
        )),
    }
}

fn qicut_openfilm_refresh(
    services: &QiCutServiceStore,
    jobs: &QiCutOpenFilmJobs,
    project: &QiCutProject,
    job: &QiCutOpenFilmJob,
) -> QiCutOpenFilmResult<QiCutOpenFilmRefresh> {
    if matches!(
        job.status.as_str(),
        "files_unavailable" | "failed" | "imported"
    ) {
        return Ok(QiCutOpenFilmRefresh {
            job: job.clone(),
            remote_files: None,
            unknown_run: false,
        });
    }
    let path = format!("/v1/media/run?key={}&results=links", job.run_key);
    let response = qicut_openfilm_api_call(
        services,
        &job.service_id,
        QiCutOpenFilmApiRequest {
            method: "GET",
            path: &path,
            headers: &[],
            content_type: None,
            body: None,
            response_limit: QICUT_OPENFILM_API_RESPONSE_LIMIT_BYTES,
            timeout: QICUT_OPENFILM_API_TIMEOUT,
        },
    )?;
    if response.status == 404 {
        return Ok(QiCutOpenFilmRefresh {
            job: job.clone(),
            remote_files: None,
            unknown_run: true,
        });
    }
    qicut_openfilm_apply_remote_response(jobs, project, job, response)
}

fn qicut_openfilm_apply_remote_response(
    jobs: &QiCutOpenFilmJobs,
    project: &QiCutProject,
    job: &QiCutOpenFilmJob,
    response: QiCutServiceCallResponse,
) -> QiCutOpenFilmResult<QiCutOpenFilmRefresh> {
    if response.status == 409 || response.status == 202 {
        let value = qicut_openfilm_parse_optional_json(&response)?;
        let remote_status = value
            .get("status")
            .or_else(|| value.get("phase"))
            .and_then(Value::as_str)
            .unwrap_or_default();
        let status = if response.status == 202 && remote_status == "reconciliation" {
            "reconciliation"
        } else {
            "running"
        };
        let receipt = value.get("receipt").and_then(qicut_openfilm_safe_receipt);
        jobs.update_remote(
            &project.project_id,
            &job.operation_id,
            status,
            None,
            receipt,
            false,
        )
        .map_err(|error| qicut_openfilm_error(error, "OpenFilm job status could not be saved"))?;
        let refreshed = jobs
            .get(&project.project_id, &job.operation_id)
            .map_err(|error| qicut_openfilm_error(error, "OpenFilm job journal could not be read"))?
            .ok_or_else(|| qicut_openfilm_error("JOB_NOT_FOUND", "OpenFilm job disappeared"))?;
        return Ok(QiCutOpenFilmRefresh {
            job: refreshed,
            remote_files: None,
            unknown_run: false,
        });
    }
    if !(200..300).contains(&response.status) {
        return Err((
            "OPENFILM_RUN_REQUEST_FAILED".to_owned(),
            format!(
                "OpenFilm media run endpoint returned HTTP {}",
                response.status
            ),
        ));
    }
    let value = qicut_openfilm_parse_json(&response)?;
    if value.get("files_unavailable").and_then(Value::as_bool) == Some(true) {
        jobs.update_remote(
            &project.project_id,
            &job.operation_id,
            "files_unavailable",
            Some(Vec::new()),
            value.get("receipt").and_then(qicut_openfilm_safe_receipt),
            true,
        )
        .map_err(|error| qicut_openfilm_error(error, "OpenFilm job status could not be saved"))?;
        let refreshed = jobs
            .get(&project.project_id, &job.operation_id)
            .map_err(|error| qicut_openfilm_error(error, "OpenFilm job journal could not be read"))?
            .ok_or_else(|| qicut_openfilm_error("JOB_NOT_FOUND", "OpenFilm job disappeared"))?;
        return Ok(QiCutOpenFilmRefresh {
            job: refreshed,
            remote_files: None,
            unknown_run: false,
        });
    }
    let remote_files = qicut_openfilm_parse_files(&value, job)?;
    let outputs = remote_files
        .iter()
        .enumerate()
        .map(|(index, file)| QiCutOpenFilmOutput {
            path: file.path.clone(),
            asset_id: format!("{}-{:02}", job.asset_id_prefix, index + 1),
            content_type: file.content_type.clone(),
            text_content: None,
            imported_kind: None,
            imported: false,
        })
        .collect::<Vec<_>>();
    if !job.outputs.is_empty()
        && (job.outputs.len() != outputs.len()
            || job.outputs.iter().zip(&outputs).any(|(previous, current)| {
                previous.path != current.path || previous.asset_id != current.asset_id
            }))
    {
        return Err((
            "OPENFILM_RESULT_CHANGED".to_owned(),
            "OpenFilm returned a different result file list for a durable run key; QiCut kept the existing import checkpoints".to_owned(),
        ));
    }
    let outputs = if job.outputs.is_empty() {
        outputs
    } else {
        job.outputs.clone()
    };
    jobs.update_remote(
        &project.project_id,
        &job.operation_id,
        "completed",
        Some(outputs),
        value.get("receipt").and_then(qicut_openfilm_safe_receipt),
        false,
    )
    .map_err(|error| qicut_openfilm_error(error, "OpenFilm job result could not be saved"))?;
    let refreshed = jobs
        .get(&project.project_id, &job.operation_id)
        .map_err(|error| qicut_openfilm_error(error, "OpenFilm job journal could not be read"))?
        .ok_or_else(|| qicut_openfilm_error("JOB_NOT_FOUND", "OpenFilm job disappeared"))?;
    Ok(QiCutOpenFilmRefresh {
        job: refreshed,
        remote_files: Some(remote_files),
        unknown_run: false,
    })
}

fn qicut_openfilm_upload_inputs(
    services: &QiCutServiceStore,
    job: &QiCutOpenFilmJob,
    inputs: &[QiCutOpenFilmResolvedInput],
) -> QiCutOpenFilmResult<Vec<Value>> {
    if inputs.is_empty() {
        return Ok(Vec::new());
    }
    let files = inputs
        .iter()
        .map(|input| json!({ "path": input.path, "bytes": input.bytes }))
        .collect::<Vec<_>>();
    let upload_idempotency_key = qicut_openfilm_random_id()?;
    let upload_body = Zeroizing::new(
        serde_json::to_vec(&json!({ "files": files }))
            .map_err(|error| ("OPENFILM_REQUEST_INVALID".to_owned(), error.to_string()))?,
    );
    let upload_headers = vec![("idempotency-key".to_owned(), upload_idempotency_key)];
    let upload_response = qicut_openfilm_api_call(
        services,
        &job.service_id,
        QiCutOpenFilmApiRequest {
            method: "POST",
            path: "/v1/media/uploads",
            headers: &upload_headers,
            content_type: Some("application/json"),
            body: Some(upload_body.as_slice()),
            response_limit: 2 << 20,
            timeout: QICUT_OPENFILM_API_TIMEOUT,
        },
    )?;
    if matches!(upload_response.status, 404 | 405) {
        let total_bytes = inputs.iter().map(|input| input.bytes).sum::<u64>();
        if total_bytes > QICUT_OPENFILM_INLINE_LIMIT_BYTES {
            return Err((
                "OPENFILM_INLINE_UPLOAD_TOO_LARGE".to_owned(),
                "this OpenFilm service requires inline uploads, which QiCut bounds to 48 MiB total; no generation request was submitted".to_owned(),
            ));
        }
        return inputs
            .iter()
            .map(|input| {
                let bytes = qicut_openfilm_read_verified_input(input)?;
                Ok(json!({ "path": input.path, "base64": STANDARD.encode(bytes) }))
            })
            .collect();
    }
    if !(200..300).contains(&upload_response.status) {
        return Err((
            "OPENFILM_UPLOAD_RESERVATION_FAILED".to_owned(),
            format!(
                "OpenFilm upload reservation returned HTTP {}",
                upload_response.status
            ),
        ));
    }
    let upload_value = qicut_openfilm_parse_json(&upload_response)?;
    let upload_items = upload_value
        .get("uploads")
        .and_then(Value::as_array)
        .ok_or_else(|| {
            (
                "OPENFILM_UPLOAD_RESPONSE_INVALID".to_owned(),
                "OpenFilm upload reservation did not return an uploads array".to_owned(),
            )
        })?;
    if upload_items.len() != inputs.len() {
        return Err((
            "OPENFILM_UPLOAD_RESPONSE_INVALID".to_owned(),
            "OpenFilm did not return one upload destination for each requested project asset"
                .to_owned(),
        ));
    }
    let mut destinations = BTreeMap::new();
    for item in upload_items {
        let path = item.get("path").and_then(Value::as_str).ok_or_else(|| {
            (
                "OPENFILM_UPLOAD_RESPONSE_INVALID".to_owned(),
                "OpenFilm upload destination has no file path".to_owned(),
            )
        })?;
        let id = item.get("id").and_then(Value::as_str).ok_or_else(|| {
            (
                "OPENFILM_UPLOAD_RESPONSE_INVALID".to_owned(),
                "OpenFilm upload destination has no upload ID".to_owned(),
            )
        })?;
        let url = item.get("url").and_then(Value::as_str).ok_or_else(|| {
            (
                "OPENFILM_UPLOAD_RESPONSE_INVALID".to_owned(),
                "OpenFilm upload destination has no signed URL".to_owned(),
            )
        })?;
        if path.len() > 512
            || !qicut_openfilm_path_is_valid(path)
            || id.is_empty()
            || id.len() > 512
            || id.chars().any(char::is_control)
            || url.len() > 16_384
        {
            return Err((
                "OPENFILM_UPLOAD_RESPONSE_INVALID".to_owned(),
                "OpenFilm upload destination contains invalid or oversized fields".to_owned(),
            ));
        }
        let headers = item
            .get("headers")
            .and_then(Value::as_object)
            .map(|values| {
                values
                    .iter()
                    .map(|(name, value)| {
                        value
                            .as_str()
                            .map(|value| (name.clone(), value.to_owned()))
                            .ok_or_else(|| {
                                (
                                    "OPENFILM_UPLOAD_RESPONSE_INVALID".to_owned(),
                                    "OpenFilm signed upload headers must be strings".to_owned(),
                                )
                            })
                    })
                    .collect::<QiCutOpenFilmResult<Vec<_>>>()
            })
            .transpose()?
            .unwrap_or_default();
        if destinations
            .insert(path.to_owned(), (id.to_owned(), url.to_owned(), headers))
            .is_some()
        {
            return Err((
                "OPENFILM_UPLOAD_RESPONSE_INVALID".to_owned(),
                "OpenFilm returned duplicate upload paths".to_owned(),
            ));
        }
    }
    if destinations.len() != inputs.len()
        || inputs
            .iter()
            .any(|input| !destinations.contains_key(&input.path))
    {
        return Err((
            "OPENFILM_UPLOAD_RESPONSE_INVALID".to_owned(),
            "OpenFilm upload paths do not match the requested project assets".to_owned(),
        ));
    }
    let mut run_inputs = Vec::with_capacity(inputs.len());
    for input in inputs {
        let Some((upload_id, signed_url, headers)) = destinations.get(&input.path) else {
            return Err((
                "OPENFILM_UPLOAD_RESPONSE_INVALID".to_owned(),
                "OpenFilm omitted a signed destination for a registered project asset".to_owned(),
            ));
        };
        let mut attempt = 0;
        loop {
            let bytes = qicut_openfilm_read_verified_input(input)?;
            match services.openfilm_upload_signed_file(
                &job.service_id,
                signed_url,
                headers,
                bytes,
                QICUT_OPENFILM_TRANSFER_TIMEOUT,
            ) {
                Ok(status) if (200..300).contains(&status) => break,
                Ok(status) if attempt >= 2 => {
                    return Err((
                        "OPENFILM_UPLOAD_FAILED".to_owned(),
                        format!("OpenFilm signed upload returned HTTP {status}"),
                    ));
                }
                Err(error) if attempt >= 2 => {
                    return Err(("OPENFILM_UPLOAD_FAILED".to_owned(), error.to_string()));
                }
                _ => {
                    attempt += 1;
                    std::thread::sleep(Duration::from_millis(250 * (1 << attempt)));
                }
            }
        }
        run_inputs.push(json!({ "path": input.path, "upload": upload_id }));
    }
    Ok(run_inputs)
}

fn qicut_openfilm_validate_live_model(
    request: &QiCutOpenFilmSubmitRequest,
) -> QiCutOpenFilmResult<()> {
    let Some(model_id) = request.model.as_deref() else {
        return Ok(());
    };
    let services = QiCutServiceStore::for_current_user()
        .map_err(|error| ("SERVICE_SETTINGS_ERROR".to_owned(), error.to_string()))?;
    let catalog = services
        .openfilm_models(&request.service_id)
        .map_err(|error| ("OPENFILM_MODELS_FAILED".to_owned(), error.to_string()))?;
    let kind = if request.verb == "voice" {
        "tts"
    } else {
        request.verb.as_str()
    };
    if !catalog
        .models
        .get(kind)
        .is_some_and(|models| models.iter().any(|model| model.id == model_id))
    {
        return Err((
            "OPENFILM_MODEL_UNAVAILABLE".to_owned(),
            format!("model `{model_id}` is not currently offered by OpenFilm for `{kind}`"),
        ));
    }
    Ok(())
}

fn qicut_openfilm_resolve_inputs(
    store: &QiCutProjectStore,
    project: &QiCutProject,
    request: &QiCutOpenFilmSubmitRequest,
) -> QiCutOpenFilmResult<Vec<QiCutOpenFilmResolvedInput>> {
    let referenced_paths = qicut_openfilm_argument_file_paths(&request.verb, &request.arguments)?;
    let mut provided_paths = BTreeSet::new();
    let mut inputs = Vec::with_capacity(request.inputs.len());
    let mut total_bytes = 0_u64;
    for input in &request.inputs {
        if !qicut_openfilm_path_is_valid(&input.path) || input.path.len() > 512 {
            return Err((
                "OPENFILM_INPUT_PATH_INVALID".to_owned(),
                "OpenFilm input paths must be safe relative logical paths using forward slashes"
                    .to_owned(),
            ));
        }
        if !provided_paths.insert(input.path.clone()) {
            return Err((
                "OPENFILM_INPUT_PATH_DUPLICATE".to_owned(),
                format!(
                    "OpenFilm input path `{}` was listed more than once",
                    input.path
                ),
            ));
        }
        if !referenced_paths.contains(&input.path) {
            return Err((
                "OPENFILM_INPUT_UNUSED".to_owned(),
                format!(
                    "OpenFilm input `{}` is not named by a supported file argument",
                    input.path
                ),
            ));
        }
        let asset = project
            .assets
            .iter()
            .find(|asset| asset.id == input.asset_id)
            .ok_or_else(|| {
                (
                    "ASSET_NOT_FOUND".to_owned(),
                    format!("registered QiCut asset `{}` was not found", input.asset_id),
                )
            })?;
        let kind_matches = match input.path.as_str() {
            "src" => matches!(asset.kind, QiCutAssetKind::Audio | QiCutAssetKind::Video),
            "voice-sample" | "audio" | "voice" => asset.kind == QiCutAssetKind::Audio,
            "ref" | "mask" | "markup" | "first-frame" | "last-frame" | "input-reference" => {
                asset.kind == QiCutAssetKind::Image
            }
            "video" => asset.kind == QiCutAssetKind::Video,
            _ => true,
        };
        if !kind_matches {
            return Err((
                "OPENFILM_INPUT_KIND_MISMATCH".to_owned(),
                format!(
                    "registered QiCut asset `{}` does not match OpenFilm input `{}`",
                    input.asset_id, input.path
                ),
            ));
        }
        let local_path = store
            .resolve_asset_path(&asset.relative_path)
            .map_err(|error| (error.code().to_owned(), error.to_string()))?;
        let metadata = fs::symlink_metadata(&local_path).map_err(|error| {
            (
                "OPENFILM_INPUT_READ_FAILED".to_owned(),
                format!(
                    "cannot inspect registered input `{}`: {error}",
                    input.asset_id
                ),
            )
        })?;
        if !metadata.is_file() || metadata.file_type().is_symlink() || metadata.len() == 0 {
            return Err((
                "OPENFILM_INPUT_INVALID".to_owned(),
                format!(
                    "registered input `{}` is not a non-empty regular file",
                    input.asset_id
                ),
            ));
        }
        if metadata.len() > QICUT_OPENFILM_FILE_LIMIT_BYTES {
            return Err((
                "OPENFILM_INPUT_TOO_LARGE".to_owned(),
                format!(
                    "registered input `{}` exceeds the 200 MiB per-file limit",
                    input.asset_id
                ),
            ));
        }
        total_bytes = total_bytes
            .checked_add(metadata.len())
            .filter(|size| *size <= QICUT_OPENFILM_TOTAL_INPUT_LIMIT_BYTES)
            .ok_or_else(|| {
                (
                    "OPENFILM_INPUT_TOO_LARGE".to_owned(),
                    "OpenFilm project inputs exceed QiCut's 1 GiB total limit".to_owned(),
                )
            })?;
        let sha256 = qicut_openfilm_hash_file(&local_path, metadata.len())?;
        inputs.push(QiCutOpenFilmResolvedInput {
            path: input.path.clone(),
            asset_id: input.asset_id.clone(),
            local_path,
            sha256,
            bytes: metadata.len(),
        });
    }
    if provided_paths != referenced_paths {
        let missing = referenced_paths
            .difference(&provided_paths)
            .next()
            .cloned()
            .unwrap_or_default();
        return Err((
            "OPENFILM_INPUT_MISSING".to_owned(),
            format!("file argument `{missing}` has no registered QiCut asset mapping"),
        ));
    }
    inputs.sort_by(|left, right| left.path.cmp(&right.path));
    Ok(inputs)
}

fn qicut_openfilm_validate_request(
    request: &QiCutOpenFilmSubmitRequest,
) -> QiCutOpenFilmResult<()> {
    let printable = |value: &str, limit: usize| {
        !value.is_empty() && value.len() <= limit && !value.chars().any(char::is_control)
    };
    if !printable(&request.operation_id, 128)
        || !printable(&request.service_id, 64)
        || !printable(&request.asset_id_prefix, 48)
        || !request
            .asset_id_prefix
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'))
    {
        return Err((
            "OPENFILM_REQUEST_INVALID".to_owned(),
            "operation_id, service_id, or output asset ID prefix is invalid".to_owned(),
        ));
    }
    if !matches!(
        request.verb.as_str(),
        "tts" | "voice" | "sfx" | "music" | "asr" | "image-search" | "image" | "video"
    ) {
        return Err((
            "OPENFILM_VERB_UNSUPPORTED".to_owned(),
            "verb must be one of tts, voice, sfx, music, asr, image-search, image, or video"
                .to_owned(),
        ));
    }
    if request.inputs.len() > 32
        || !request.arguments.is_object()
        || !qicut_openfilm_json_within_budget(&request.arguments)
        || request
            .model
            .as_deref()
            .is_some_and(|model| !printable(model, 512))
    {
        return Err((
            "OPENFILM_REQUEST_INVALID".to_owned(),
            "OpenFilm arguments must be a bounded JSON object; at most 32 inputs and one bounded model ID are allowed".to_owned(),
        ));
    }
    Ok(())
}

fn qicut_openfilm_argument_file_paths(
    verb: &str,
    arguments: &Value,
) -> QiCutOpenFilmResult<BTreeSet<String>> {
    let flags: &[&str] = match verb {
        "tts" | "voice" => &["voice-sample"],
        "asr" => &["src"],
        "image" => &["ref", "mask", "markup"],
        "video" => &[
            "first-frame",
            "last-frame",
            "input-reference",
            "video",
            "audio",
            "voice",
        ],
        _ => &[],
    };
    let mut paths = BTreeSet::new();
    for flag in flags {
        let Some(value) = arguments.get(*flag) else {
            continue;
        };
        let values = match value {
            Value::Null => continue,
            Value::String(path) => vec![path.as_str()],
            Value::Array(items) => items
                .iter()
                .map(|item| {
                    item.as_str().ok_or_else(|| {
                        (
                            "OPENFILM_INPUT_PATH_INVALID".to_owned(),
                            format!(
                                "OpenFilm file argument `{flag}` must contain only path strings"
                            ),
                        )
                    })
                })
                .collect::<QiCutOpenFilmResult<Vec<_>>>()?,
            _ => {
                return Err((
                    "OPENFILM_INPUT_PATH_INVALID".to_owned(),
                    format!("OpenFilm file argument `{flag}` must be a path or array of paths"),
                ));
            }
        };
        for path in values {
            if !qicut_openfilm_path_is_valid(path) || path.len() > 512 {
                return Err((
                    "OPENFILM_INPUT_PATH_INVALID".to_owned(),
                    format!("OpenFilm file argument `{flag}` contains an unsafe relative path"),
                ));
            }
            paths.insert(path.to_owned());
        }
    }
    Ok(paths)
}

fn qicut_openfilm_path_is_valid(path: &str) -> bool {
    !path.is_empty()
        && !path.starts_with('/')
        && !path.contains('\\')
        && !path.contains(':')
        && !path.chars().any(char::is_control)
        && !path
            .split('/')
            .any(|part| part.is_empty() || part == "." || part == "..")
}

fn qicut_openfilm_json_within_budget(value: &Value) -> bool {
    fn visit(value: &Value, depth: usize, nodes: &mut usize) -> bool {
        *nodes += 1;
        if *nodes > 4096 || depth > 16 {
            return false;
        }
        match value {
            Value::Array(items) => items.iter().all(|item| visit(item, depth + 1, nodes)),
            Value::Object(fields) => fields.iter().all(|(key, item)| {
                key.len() <= 256
                    && !key.chars().any(char::is_control)
                    && visit(item, depth + 1, nodes)
            }),
            Value::String(text) => text.len() <= 32_768,
            _ => true,
        }
    }
    let mut nodes = 0;
    serde_json::to_vec(value).is_ok_and(|bytes| bytes.len() <= 64 << 10)
        && visit(value, 0, &mut nodes)
}

fn qicut_openfilm_fingerprint(
    request: &QiCutOpenFilmSubmitRequest,
    inputs: &[QiCutOpenFilmInputFile],
) -> QiCutOpenFilmResult<String> {
    let mut inputs = inputs.to_vec();
    inputs.sort_by(|left, right| left.path.cmp(&right.path));
    let canonical = serde_json::to_vec(&json!({
        "service_id": request.service_id,
        "verb": request.verb,
        "model": request.model,
        "arguments": request.arguments,
        "inputs": inputs,
        "asset_id_prefix": request.asset_id_prefix
    }))
    .map_err(|error| ("OPENFILM_REQUEST_INVALID".to_owned(), error.to_string()))?;
    Ok(qicut_openfilm_hex(&Sha256::digest(canonical)))
}

fn qicut_openfilm_hash_file(path: &PathBuf, expected_bytes: u64) -> QiCutOpenFilmResult<String> {
    let metadata = fs::symlink_metadata(path).map_err(|error| {
        (
            "OPENFILM_INPUT_READ_FAILED".to_owned(),
            format!("cannot inspect registered project input: {error}"),
        )
    })?;
    if !metadata.is_file() || metadata.file_type().is_symlink() || metadata.len() != expected_bytes
    {
        return Err((
            "OPENFILM_INPUT_CHANGED".to_owned(),
            "registered project input changed while its OpenFilm request was prepared".to_owned(),
        ));
    }
    let mut file = fs::File::open(path).map_err(|error| {
        (
            "OPENFILM_INPUT_READ_FAILED".to_owned(),
            format!("cannot read registered project input: {error}"),
        )
    })?;
    let mut hasher = Sha256::new();
    let mut buffer = [0_u8; 64 << 10];
    let mut total = 0_u64;
    loop {
        let read = file.read(&mut buffer).map_err(|error| {
            (
                "OPENFILM_INPUT_READ_FAILED".to_owned(),
                format!("cannot read registered project input: {error}"),
            )
        })?;
        if read == 0 {
            break;
        }
        total = total.saturating_add(read as u64);
        if total > expected_bytes {
            return Err((
                "OPENFILM_INPUT_CHANGED".to_owned(),
                "registered project input grew while QiCut hashed it".to_owned(),
            ));
        }
        hasher.update(&buffer[..read]);
    }
    if total != expected_bytes {
        return Err((
            "OPENFILM_INPUT_CHANGED".to_owned(),
            "registered project input changed while QiCut hashed it".to_owned(),
        ));
    }
    Ok(qicut_openfilm_hex(&hasher.finalize()))
}

fn qicut_openfilm_read_verified_input(
    input: &QiCutOpenFilmResolvedInput,
) -> QiCutOpenFilmResult<Vec<u8>> {
    let metadata = fs::symlink_metadata(&input.local_path).map_err(|error| {
        (
            "OPENFILM_INPUT_READ_FAILED".to_owned(),
            format!(
                "cannot inspect registered input `{}`: {error}",
                input.asset_id
            ),
        )
    })?;
    if !metadata.is_file() || metadata.file_type().is_symlink() || metadata.len() != input.bytes {
        return Err((
            "OPENFILM_INPUT_CHANGED".to_owned(),
            format!(
                "registered input `{}` changed after reservation",
                input.asset_id
            ),
        ));
    }
    let bytes = fs::read(&input.local_path).map_err(|error| {
        (
            "OPENFILM_INPUT_READ_FAILED".to_owned(),
            format!("cannot read registered input `{}`: {error}", input.asset_id),
        )
    })?;
    let digest = qicut_openfilm_hex(&Sha256::digest(&bytes));
    if bytes.len() as u64 != input.bytes || digest != input.sha256 {
        return Err((
            "OPENFILM_INPUT_CHANGED".to_owned(),
            format!(
                "registered input `{}` no longer matches the reserved SHA-256",
                input.asset_id
            ),
        ));
    }
    Ok(bytes)
}

fn qicut_openfilm_parse_files(
    value: &Value,
    job: &QiCutOpenFilmJob,
) -> QiCutOpenFilmResult<Vec<QiCutOpenFilmRemoteFile>> {
    let Some(files) = value.get("files").and_then(Value::as_array) else {
        return Ok(Vec::new());
    };
    if files.len() > 32 {
        return Err((
            "OPENFILM_RESULT_INVALID".to_owned(),
            "OpenFilm returned more than 32 result files".to_owned(),
        ));
    }
    let mut paths = BTreeSet::new();
    files
        .iter()
        .map(|file| {
            let path = file.get("path").and_then(Value::as_str).ok_or_else(|| {
                (
                    "OPENFILM_RESULT_INVALID".to_owned(),
                    "OpenFilm result file has no logical path".to_owned(),
                )
            })?;
            if path.len() > 1024
                || !qicut_openfilm_path_is_valid(path)
                || !paths.insert(path.to_owned())
            {
                return Err((
                    "OPENFILM_RESULT_INVALID".to_owned(),
                    "OpenFilm result paths must be unique, bounded relative paths".to_owned(),
                ));
            }
            let content_type = file
                .get("content_type")
                .or_else(|| file.get("type"))
                .and_then(Value::as_str)
                .map(qicut_openfilm_normalize_content_type)
                .filter(|value| !value.is_empty());
            let url = file.get("url").and_then(Value::as_str).map(str::to_owned);
            let base64 = file
                .get("base64")
                .and_then(Value::as_str)
                .map(str::to_owned);
            if url.is_none() && base64.is_none() {
                return Err((
                    "OPENFILM_RESULT_INVALID".to_owned(),
                    format!(
                        "OpenFilm result {} contains neither bytes nor a signed URL",
                        path
                    ),
                ));
            }
            if url.as_deref().is_some_and(|url| url.len() > 16_384)
                || base64.as_deref().is_some_and(|encoded| {
                    encoded.len() as u64 > QICUT_OPENFILM_API_RESPONSE_LIMIT_BYTES
                })
            {
                return Err((
                    "OPENFILM_RESULT_INVALID".to_owned(),
                    format!(
                        "OpenFilm result {} has an oversized transfer reference",
                        path
                    ),
                ));
            }
            Ok(QiCutOpenFilmRemoteFile {
                path: path.to_owned(),
                content_type,
                url,
                base64,
            })
        })
        .collect::<QiCutOpenFilmResult<Vec<_>>>()
        .and_then(|files| {
            if job.outputs.len() > files.len() {
                Err((
                    "OPENFILM_RESULT_CHANGED".to_owned(),
                    "OpenFilm returned fewer results than QiCut's saved import checkpoints"
                        .to_owned(),
                ))
            } else {
                Ok(files)
            }
        })
}

fn qicut_openfilm_api_call(
    services: &QiCutServiceStore,
    service_id: &str,
    request: QiCutOpenFilmApiRequest<'_>,
) -> QiCutOpenFilmResult<QiCutServiceCallResponse> {
    let QiCutOpenFilmApiRequest {
        method,
        path,
        headers,
        content_type,
        body,
        response_limit,
        timeout,
    } = request;
    services
        .call_openfilm_bounded(
            service_id,
            QiCutServiceRequest {
                method,
                path,
                headers,
                content_type,
                body,
                response_completion: None,
            },
            response_limit,
            timeout,
        )
        .map_err(|error| ("OPENFILM_REQUEST_FAILED".to_owned(), error.to_string()))
}

fn qicut_openfilm_parse_json(response: &QiCutServiceCallResponse) -> QiCutOpenFilmResult<Value> {
    if response.body.len() as u64 > QICUT_OPENFILM_API_RESPONSE_LIMIT_BYTES {
        return Err((
            "OPENFILM_RESPONSE_TOO_LARGE".to_owned(),
            "OpenFilm response exceeds QiCut's 200 MiB bound".to_owned(),
        ));
    }
    serde_json::from_slice(&response.body).map_err(|error| {
        (
            "OPENFILM_RESPONSE_INVALID".to_owned(),
            format!("OpenFilm returned invalid JSON: {error}"),
        )
    })
}

fn qicut_openfilm_parse_optional_json(
    response: &QiCutServiceCallResponse,
) -> QiCutOpenFilmResult<Value> {
    if response.body.is_empty() {
        return Ok(Value::Object(Default::default()));
    }
    qicut_openfilm_parse_json(response)
}

fn qicut_openfilm_safe_receipt(receipt: &Value) -> Option<Value> {
    fn sanitize(value: &Value, depth: usize, nodes: &mut usize) -> Option<Value> {
        *nodes = nodes.saturating_add(1);
        if depth > 8 || *nodes > 256 {
            return None;
        }
        match value {
            Value::Object(fields) => {
                let mut safe = serde_json::Map::new();
                for (name, value) in fields {
                    let lower = name.to_ascii_lowercase();
                    if [
                        "url",
                        "uri",
                        "href",
                        "key",
                        "token",
                        "secret",
                        "auth",
                        "credential",
                        "signature",
                    ]
                    .iter()
                    .any(|part| lower.contains(part))
                    {
                        continue;
                    }
                    if let Some(value) = sanitize(value, depth + 1, nodes) {
                        safe.insert(name.clone(), value);
                    }
                }
                (!safe.is_empty()).then_some(Value::Object(safe))
            }
            Value::Array(values) => {
                let safe = values
                    .iter()
                    .take(64)
                    .filter_map(|value| sanitize(value, depth + 1, nodes))
                    .collect::<Vec<_>>();
                (!safe.is_empty()).then_some(Value::Array(safe))
            }
            Value::String(text) => {
                let lower = text.to_ascii_lowercase();
                (text.len() <= 4096
                    && !lower.contains("://")
                    && !lower.contains("x-amz-")
                    && !lower.contains("signature=")
                    && !lower.contains("token="))
                .then(|| Value::String(text.clone()))
            }
            Value::Number(_) | Value::Bool(_) | Value::Null => Some(value.clone()),
        }
    }

    let mut nodes = 0;
    let safe = sanitize(receipt, 0, &mut nodes)?;
    serde_json::to_vec(&safe)
        .is_ok_and(|bytes| bytes.len() <= QICUT_OPENFILM_SAFE_RECEIPT_LIMIT_BYTES)
        .then_some(safe)
}

pub(super) fn qicut_openfilm_job_summary(job: &QiCutOpenFilmJob) -> Value {
    json!({
        "operation_id": job.operation_id,
        "service_id": job.service_id,
        "verb": job.verb,
        "model": if job.model.is_empty() { Value::Null } else { json!(job.model) },
        "status": job.status,
        "files_unavailable": job.files_unavailable,
        "outputs": job.outputs.iter().map(|output| json!({
            "path": output.path,
            "asset_id": output.asset_id,
            "content_type": output.content_type,
            "imported": output.imported,
            "kind": output.imported_kind,
            "text_content": output.text_content
        })).collect::<Vec<_>>(),
        "receipt": job.receipt,
        "acknowledged": job.acknowledged,
        "acknowledgement_supported": job.acknowledgement_supported,
        "timeline_placement": job.timeline_placement,
        "timeline_placement_completed": job.timeline_placement_completed
    })
}

fn qicut_openfilm_file_limit(content_type: Option<&str>, path: &str) -> u64 {
    if content_type.is_some_and(qicut_openfilm_text_type)
        || path.to_ascii_lowercase().ends_with(".vtt")
        || path.to_ascii_lowercase().ends_with(".srt")
        || path.to_ascii_lowercase().ends_with(".txt")
    {
        return 1 << 20;
    }
    match qicut_openfilm_kind(content_type, path) {
        Some(QiCutAssetKind::Image | QiCutAssetKind::Audio) => 64 << 20,
        Some(QiCutAssetKind::Video) => 200 << 20,
        None => 1 << 20,
    }
}

pub(super) fn qicut_openfilm_kind(
    content_type: Option<&str>,
    path: &str,
) -> Option<QiCutAssetKind> {
    let content_type = content_type.unwrap_or_default().to_ascii_lowercase();
    let mime = content_type.split(';').next().unwrap_or_default().trim();
    match mime {
        "image/jpeg" | "image/png" | "image/webp" | "image/gif" | "image/svg+xml" => {
            return Some(QiCutAssetKind::Image);
        }
        "video/mp4" | "video/webm" | "video/quicktime" => return Some(QiCutAssetKind::Video),
        "audio/mpeg" | "audio/mp3" | "audio/wav" | "audio/wave" | "audio/x-wav" | "audio/mp4"
        | "audio/aac" | "audio/x-aac" | "audio/ogg" | "audio/opus" | "audio/flac"
        | "audio/x-flac" | "audio/webm" => {
            return Some(QiCutAssetKind::Audio);
        }
        _ => {}
    }
    match path
        .rsplit_once('.')
        .map(|(_, ext)| ext.to_ascii_lowercase())
        .as_deref()
    {
        Some("jpg" | "jpeg" | "png" | "webp" | "gif" | "svg") => Some(QiCutAssetKind::Image),
        Some("mp4" | "webm" | "mov") => Some(QiCutAssetKind::Video),
        Some("mp3" | "wav" | "m4a" | "aac" | "ogg" | "flac" | "opus") => {
            Some(QiCutAssetKind::Audio)
        }
        _ => None,
    }
}

pub(super) fn qicut_openfilm_text_type(content_type: &str) -> bool {
    matches!(
        content_type.split(';').next().unwrap_or_default().trim(),
        "text/vtt" | "text/plain"
    )
}

fn qicut_openfilm_normalize_content_type(content_type: &str) -> String {
    content_type
        .split(';')
        .next()
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase()
}

fn qicut_openfilm_random_id() -> QiCutOpenFilmResult<String> {
    let mut bytes = [0_u8; 32];
    getrandom::fill(&mut bytes).map_err(|error| {
        (
            "RANDOM_ID_FAILED".to_owned(),
            format!("could not create a durable OpenFilm idempotency key: {error}"),
        )
    })?;
    Ok(qicut_openfilm_hex(&bytes))
}

fn qicut_openfilm_hex(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut output = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        output.push(char::from(HEX[usize::from(byte >> 4)]));
        output.push(char::from(HEX[usize::from(byte & 15)]));
    }
    output
}

fn qicut_openfilm_now_ms() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
}

fn qicut_openfilm_error(error: &str, context: &str) -> (String, String) {
    let code = match error {
        "JOB_NOT_FOUND" => "JOB_NOT_FOUND",
        "PROJECT_ACCESS_ERROR" => "PROJECT_ACCESS_ERROR",
        "OPERATION_CONFLICT" => "OPERATION_CONFLICT",
        "JOB_RETENTION_LIMIT" => "JOB_RETENTION_LIMIT",
        "JOB_JOURNAL_ERROR" => "JOB_JOURNAL_ERROR",
        "ASSET_ID_PREFIX_CONFLICT" => "ASSET_ID_PREFIX_CONFLICT",
        _ => "OPENFILM_JOB_ERROR",
    };
    (code.to_owned(), format!("{context}: {error}"))
}
