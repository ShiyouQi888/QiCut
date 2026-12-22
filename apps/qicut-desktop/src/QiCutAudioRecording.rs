//! Native desktop microphone selection and voice-over recording lifecycle.

use super::*;

pub(super) fn qicut_spawn_audio_input_device_scan(hwnd: HWND) -> Result<(), String> {
    let (store, _, _) = qicut_operation_context()?;
    let manifest_path = store.manifest_path().to_path_buf();
    qicut_stop_library_preview();
    {
        let mut state =
            qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
        if state.audio_recording.is_some()
            || state.audio_recording_starting
            || state.audio_recording_stopping
        {
            return Err(
                "Stop or discard the current voice-over before choosing another input".to_owned(),
            );
        }
        if state.audio_input_scan_pending {
            return Ok(());
        }
        state.audio_input_scan_pending = true;
        state.audio_input_scan_result = None;
        state.status = "Searching for Windows microphone inputs…".to_owned();
    }

    let hwnd_token = hwnd as usize;
    thread::spawn(move || {
        let result = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|error| error.to_string())
            .and_then(|runtime| {
                runtime
                    .block_on(qicut_audio_input_devices())
                    .map_err(|error| error.to_string())
            });
        let mut should_refresh = false;
        if let Some(mut state) = qicut_lock_state()
            && state.manifest_path.as_deref() == Some(manifest_path.as_path())
            && state.audio_input_scan_pending
        {
            state.audio_input_scan_pending = false;
            state.audio_input_scan_result = Some(result);
            should_refresh = true;
        }
        if should_refresh {
            // The editor message loop owns this HWND until it posts WM_QUIT.
            unsafe { PostMessageW(hwnd_token as HWND, QICUT_WM_REFRESH, 0, 0) };
        }
    });
    Ok(())
}

pub(super) fn qicut_take_audio_input_scan_result()
-> Option<Result<Vec<QiCutAudioInputDevice>, String>> {
    qicut_lock_state()?.audio_input_scan_result.take()
}

pub(super) fn qicut_start_voice_over_recording(
    hwnd: HWND,
    device_name: String,
) -> Result<(), String> {
    let (store, project, sequence_id) = qicut_operation_context()?;
    let sequence = project
        .sequences
        .iter()
        .find(|sequence| sequence.id == sequence_id)
        .ok_or_else(|| "The selected sequence no longer exists".to_owned())?;
    let (playhead_us, selected_track_id) = {
        let mut state =
            qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
        qicut_stop_playback_locked(&mut state);
        (state.playhead_us, state.selected_track_id.clone())
    };
    let track = selected_track_id
        .as_deref()
        .and_then(|track_id| sequence.tracks.iter().find(|track| track.id == track_id))
        .filter(|track| track.kind == QiCutTrackKind::Audio && track.enabled && !track.locked)
        .or_else(|| {
            sequence
                .tracks
                .iter()
                .find(|track| track.kind == QiCutTrackKind::Audio && track.enabled && !track.locked)
        })
        .ok_or_else(|| {
            "Add or unlock an enabled audio track before recording a voice-over".to_owned()
        })?;
    let track_id = track.id.clone();
    let manifest_path = store.manifest_path().to_path_buf();
    {
        let mut state =
            qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
        if state.manifest_path.as_deref() != Some(manifest_path.as_path()) {
            return Err(
                "The active project changed while the microphone was being selected".to_owned(),
            );
        }
        if state.audio_recording.is_some()
            || state.audio_recording_starting
            || state.audio_recording_stopping
            || state.busy
        {
            return Err(
                "Finish the current operation before starting a voice-over recording".to_owned(),
            );
        }
        state.audio_recording_starting = true;
        state.status = format!("Opening microphone: {device_name}");
    }

    let hwnd_token = hwnd as usize;
    thread::spawn(move || {
        let result = qicut_audio_recording_start(&device_name).map_err(|error| error.to_string());
        let mut should_refresh = false;
        if let Some(mut state) = qicut_lock_state()
            && state.manifest_path.as_deref() == Some(manifest_path.as_path())
            && state.audio_recording_starting
        {
            state.audio_recording_starting = false;
            match result {
                Ok(recording) => {
                    state.audio_recording = Some(QiCutDesktopVoiceRecording {
                        recording,
                        store,
                        manifest_path,
                        sequence_id,
                        track_id,
                        start_us: playhead_us,
                        started_at: Instant::now(),
                    });
                    state.status = "Recording voice-over at the captured playhead".to_owned();
                }
                Err(error) => {
                    state.status = format!("Voice-over recording could not start: {error}")
                }
            }
            should_refresh = true;
        }
        if should_refresh {
            // The editor message loop owns this HWND until it posts WM_QUIT.
            unsafe { PostMessageW(hwnd_token as HWND, QICUT_WM_REFRESH, 0, 0) };
        }
    });
    Ok(())
}

pub(super) fn qicut_voice_over_recording_active() -> bool {
    qicut_lock_state().is_some_and(|state| state.audio_recording.is_some())
}

pub(super) fn qicut_cancel_voice_over_recording_on_shutdown() {
    let recording = if let Some(mut state) = qicut_lock_state() {
        state.audio_recording_starting = false;
        state.audio_input_scan_pending = false;
        state.audio_input_scan_result = None;
        state.audio_recording.take()
    } else {
        None
    };
    if let Some(recording) = recording {
        recording.recording.cancel();
    }
}

pub(super) fn qicut_stop_voice_over_recording(hwnd: HWND) -> Result<(), String> {
    let recording = {
        let mut state =
            qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
        if state.busy || state.audio_recording_stopping {
            return Err("Wait for the current project operation to finish".to_owned());
        }
        let recording = state
            .audio_recording
            .take()
            .ok_or_else(|| "No voice-over recording is active".to_owned())?;
        state.audio_recording_stopping = true;
        state.busy = true;
        state.status = "Finalizing and importing the voice-over recording…".to_owned();
        recording
    };
    let manifest_path = recording.manifest_path.clone();
    let hwnd_token = hwnd as usize;
    thread::spawn(move || {
        let result = (|| {
            let audio = recording
                .recording
                .stop()
                .map_err(|error| error.to_string())?;
            let import_result = (|| {
                for attempt in 0..3 {
                    let project = recording
                        .store
                        .snapshot()
                        .map_err(|error| error.to_string())?;
                    let revision = project.revision;
                    let placement = QiCutMediaImportPlacementOptions {
                        track_id: Some(recording.track_id.clone()),
                        start_us: Some(recording.start_us),
                        require_track: false,
                        snap_tolerance_us: None,
                    };
                    match qicut_import_media_files_into_timeline(
                        &recording.store,
                        &project,
                        &recording.sequence_id,
                        &[audio.path().to_path_buf()],
                        &placement,
                        None,
                    ) {
                        Ok(result) => return Ok(result),
                        Err(error) => {
                            let revision_changed = recording
                                .store
                                .snapshot()
                                .is_ok_and(|latest| latest.revision != revision);
                            if revision_changed && attempt < 2 {
                                continue;
                            }
                            return Err(error);
                        }
                    }
                }
                Err("The project changed repeatedly while importing the voice-over".to_owned())
            })();
            match import_result {
                Ok(result) => Ok(result),
                Err(error) => {
                    let preserved_path = audio.keep();
                    Err(format!(
                        "The recording was preserved at '{}', but could not be added to the project: {error}",
                        preserved_path.display()
                    ))
                }
            }
        })();
        if let Some(mut state) = qicut_lock_state() {
            state.audio_recording_stopping = false;
        }
        qicut_finish_operation_for_manifest(hwnd_token as HWND, Some(&manifest_path), result);
    });
    Ok(())
}

pub(super) fn qicut_discard_voice_over_recording() -> Result<(), String> {
    let mut state =
        qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
    if state.audio_recording_starting || state.audio_recording_stopping {
        return Err("Wait for the voice-over operation to finish".to_owned());
    }
    let recording = state
        .audio_recording
        .take()
        .ok_or_else(|| "No voice-over recording is active".to_owned())?;
    state.status = "Voice-over recording discarded".to_owned();
    drop(state);
    recording.recording.cancel();
    Ok(())
}
