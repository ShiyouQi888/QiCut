//! Native desktop entry point for the shared editable OpenFilm package exporter.

use std::{
    env,
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::Command,
    thread,
    time::{SystemTime, UNIX_EPOCH},
};

use serde_json::{Value, json};
use windows_sys::Win32::{
    Foundation::HWND,
    System::Threading::CREATE_NO_WINDOW,
    UI::WindowsAndMessaging::{
        IDYES, IsWindow, MB_DEFBUTTON2, MB_ICONWARNING, MB_YESNO, MessageBoxW,
    },
};

use super::{QiCutUiOperationResult, qicut_finish_operation_for_manifest, qicut_mark_busy};

const QICUT_OPENFILM_EXPORT_TOOL: &str = "project.export_openfilm";
const QICUT_OPENFILM_EXPORT_DIAGNOSTIC_LIMIT: usize = 8;
const QICUT_OPENFILM_EXPORT_DIAGNOSTIC_CHARS: usize = 260;
const QICUT_OPENFILM_EXPORT_OUTPUT_LIMIT_BYTES: usize = 8 * 1024 * 1024;

pub(super) fn qicut_spawn(hwnd: HWND) -> Result<(), String> {
    let (store, project, sequence_id) = super::qicut_operation_context()?;
    let manifest_path = store.manifest_path().to_path_buf();
    let cli_path = qicut_cli_executable()?;
    let output_name = qicut_openfilm_output_name()?;
    let project_id = project.project_id;
    let hwnd_token = hwnd as usize;

    qicut_mark_busy("Preparing editable OpenFilm project export…")?;
    let worker = thread::Builder::new()
        .name("qicut-openfilm-project-export".to_owned())
        .spawn(move || {
            let result = qicut_export_openfilm(
                hwnd_token as HWND,
                &cli_path,
                &manifest_path,
                &project_id,
                &sequence_id,
                &output_name,
            )
            .map(|status| QiCutUiOperationResult {
                status,
                project: None,
                selected_track_id: None,
                selected_clip_id: None,
                playhead_us: None,
                preview: None,
            });
            qicut_finish_operation_for_manifest(hwnd_token as HWND, Some(&manifest_path), result);
        });

    if let Err(error) = worker {
        let message = format!("Could not start the OpenFilm project exporter: {error}");
        super::qicut_finish_operation_error(hwnd, message.clone());
        return Err(message);
    }
    Ok(())
}

fn qicut_export_openfilm(
    hwnd: HWND,
    cli_path: &Path,
    manifest_path: &Path,
    project_id: &str,
    sequence_id: &str,
    output_name: &str,
) -> Result<String, String> {
    let preflight = qicut_call_openfilm_export(
        cli_path,
        manifest_path,
        project_id,
        sequence_id,
        output_name,
        false,
    )?;
    if preflight
        .get("requires_allow_lossy")
        .and_then(Value::as_bool)
        == Some(true)
    {
        if !qicut_confirm_lossy_export(hwnd, output_name, &preflight) {
            return Ok("OpenFilm export cancelled; no package was written.".to_owned());
        }
        let exported = qicut_call_openfilm_export(
            cli_path,
            manifest_path,
            project_id,
            sequence_id,
            output_name,
            true,
        )?;
        return qicut_openfilm_export_status(&exported);
    }
    qicut_openfilm_export_status(&preflight)
}

fn qicut_call_openfilm_export(
    cli_path: &Path,
    manifest_path: &Path,
    project_id: &str,
    sequence_id: &str,
    output_name: &str,
    allow_lossy: bool,
) -> Result<Value, String> {
    let arguments = json!({
        "project_id": project_id,
        "sequence_id": sequence_id,
        "output_name": output_name,
        "allow_lossy": allow_lossy,
    })
    .to_string();
    let output = Command::new(cli_path)
        .args(["mcp", "call", "--project"])
        .arg(manifest_path)
        .args(["--tool", QICUT_OPENFILM_EXPORT_TOOL, "--arguments-json"])
        .arg(arguments)
        .arg("--yes")
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|error| format!("Could not run the QiCut OpenFilm export tool: {error}"))?;
    if output.stdout.len() > QICUT_OPENFILM_EXPORT_OUTPUT_LIMIT_BYTES
        || output.stderr.len() > QICUT_OPENFILM_EXPORT_OUTPUT_LIMIT_BYTES
    {
        return Err("QiCut's OpenFilm export response exceeded its 8 MiB limit".to_owned());
    }
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let detail = qicut_openfilm_bounded_text(stderr.trim(), 1_200);
        return Err(if detail.is_empty() {
            "QiCut's OpenFilm export tool failed without an error message".to_owned()
        } else {
            detail
        });
    }

    let response: Value = serde_json::from_slice(&output.stdout)
        .map_err(|error| format!("QiCut returned an invalid OpenFilm export response: {error}"))?;
    let payload = response
        .get("result")
        .and_then(|result| result.get("structuredContent"))
        .or_else(|| response.get("structuredContent"))
        .ok_or_else(|| "QiCut returned no structured OpenFilm export result".to_owned())?;
    if payload.get("ok").and_then(Value::as_bool) == Some(false) {
        let error = &payload["error"];
        let code = error
            .get("code")
            .and_then(Value::as_str)
            .unwrap_or("QICUT_OPENFILM_EXPORT_ERROR");
        let message = error
            .get("message")
            .and_then(Value::as_str)
            .unwrap_or("OpenFilm export failed");
        return Err(format!("{code}: {message}"));
    }
    payload
        .get("data")
        .cloned()
        .ok_or_else(|| "QiCut returned no OpenFilm export data".to_owned())
}

fn qicut_openfilm_export_status(data: &Value) -> Result<String, String> {
    if data.get("exported").and_then(Value::as_bool) != Some(true) {
        return Err("QiCut did not complete the OpenFilm project export".to_owned());
    }
    let path = data
        .get("package_path")
        .or_else(|| data.get("output_path"))
        .and_then(Value::as_str)
        .unwrap_or("the project exports folder");
    let asset_count = data
        .get("asset_count")
        .and_then(Value::as_u64)
        .unwrap_or_default();
    let clip_count = data
        .get("clip_count")
        .and_then(Value::as_u64)
        .unwrap_or_default();
    Ok(format!(
        "Exported editable OpenFilm package ({asset_count} media assets, {clip_count} clips): {path}"
    ))
}

fn qicut_confirm_lossy_export(hwnd: HWND, output_name: &str, data: &Value) -> bool {
    if unsafe { IsWindow(hwnd) } == 0 {
        return false;
    }
    let diagnostics = data
        .get("diagnostics")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let mut prompt = format!(
        "This sequence contains features that OpenFilm cannot preserve exactly. QiCut can render unsupported compositions to media and apply the reported approximations.\n\nDestination: exports/{output_name}\n\n"
    );
    if diagnostics.is_empty() {
        prompt.push_str("QiCut reported lossy conversion without additional details.\n");
    } else {
        for diagnostic in diagnostics
            .iter()
            .take(QICUT_OPENFILM_EXPORT_DIAGNOSTIC_LIMIT)
        {
            if let Some(text) = diagnostic.as_str() {
                prompt.push_str("• ");
                prompt.push_str(&qicut_openfilm_bounded_text(
                    text,
                    QICUT_OPENFILM_EXPORT_DIAGNOSTIC_CHARS,
                ));
                prompt.push('\n');
            }
        }
        let omitted = diagnostics
            .len()
            .saturating_sub(QICUT_OPENFILM_EXPORT_DIAGNOSTIC_LIMIT);
        if omitted > 0 {
            prompt.push_str(&format!("… and {omitted} more conversion detail(s).\n"));
        }
    }
    prompt.push_str("\nContinue with this OpenFilm export?");
    let title = qicut_openfilm_wide("Confirm lossy OpenFilm export");
    let prompt = qicut_openfilm_wide(&prompt);
    unsafe {
        MessageBoxW(
            hwnd,
            prompt.as_ptr(),
            title.as_ptr(),
            MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2,
        ) == IDYES
    }
}

fn qicut_cli_executable() -> Result<PathBuf, String> {
    if let Some(path) = env::var_os("QICUT_CLI_EXECUTABLE") {
        let path = PathBuf::from(path);
        if path.is_file() {
            return Ok(path);
        }
        return Err(format!(
            "QICUT_CLI_EXECUTABLE does not point to a file: {}",
            path.display()
        ));
    }
    let executable = env::current_exe().map_err(|error| {
        format!("Could not locate QiCut's installed command-line tools: {error}")
    })?;
    let directory = executable.parent().ok_or_else(|| {
        "QiCut's desktop executable has no parent directory for its command-line tools".to_owned()
    })?;
    let cli_path = directory.join("qicut.exe");
    if cli_path.is_file() {
        Ok(cli_path)
    } else {
        Err(format!(
            "QiCut's OpenFilm exporter is missing qicut.exe beside qicut-desktop.exe: {}",
            cli_path.display()
        ))
    }
}

fn qicut_openfilm_output_name() -> Result<String, String> {
    let timestamp_us = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|error| format!("System time is before the Unix epoch: {error}"))?
        .as_micros();
    Ok(format!("QiCut-OpenFilm-{timestamp_us}.openfilm"))
}

fn qicut_openfilm_bounded_text(text: &str, max_chars: usize) -> String {
    let mut bounded = text
        .chars()
        .filter(|character| !character.is_control() || matches!(character, '\n' | '\t'))
        .take(max_chars)
        .collect::<String>();
    if text.chars().count() > max_chars {
        bounded.push('…');
    }
    bounded
}

fn qicut_openfilm_wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}
