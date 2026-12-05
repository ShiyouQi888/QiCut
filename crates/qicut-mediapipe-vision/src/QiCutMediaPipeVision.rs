#![deny(unsafe_code)]

#[allow(unsafe_code)]
#[path = "QiCutMediaPipeVisionFfi.rs"]
mod qicut_ffi;

use std::{
    path::PathBuf,
    sync::{
        Mutex,
        mpsc::{self, Receiver, SyncSender},
    },
    thread::{self, JoinHandle},
};

/// A confidence mask returned by the pinned MediaPipe Image Segmenter task.
#[derive(Clone, Debug)]
pub struct QiCutImageSegmenterMask {
    /// Mask width in pixels.
    pub width: u32,
    /// Mask height in pixels.
    pub height: u32,
    /// Row-major foreground confidence in the range 0..=1.
    pub confidence: Vec<f32>,
}

enum QiCutImageSegmenterRequest {
    Segment {
        width: u32,
        height: u32,
        rgb: Vec<u8>,
        response: SyncSender<Result<QiCutImageSegmenterMask, String>>,
    },
    Shutdown,
}

/// A single-threaded MediaPipe worker. The native task and its C++ runtime stay
/// on the worker thread; Rust callers exchange only owned pixel buffers.
pub struct QiCutImageSegmenterWorker {
    sender: SyncSender<QiCutImageSegmenterRequest>,
    thread: Mutex<Option<JoinHandle<()>>>,
}

impl QiCutImageSegmenterWorker {
    /// Starts the native image segmenter using the supplied verified model.
    pub fn start(model_path: PathBuf) -> Result<Self, String> {
        let (sender, receiver) = mpsc::sync_channel(1);
        let (ready_sender, ready_receiver) = mpsc::sync_channel(1);
        let worker = thread::Builder::new()
            .name("QiCut-MediaPipe-ImageSegmenter".to_owned())
            .spawn(move || qicut_run_image_segmenter_worker(model_path, receiver, ready_sender))
            .map_err(|error| format!("could not start the MediaPipe worker: {error}"))?;

        match ready_receiver.recv() {
            Ok(Ok(())) => Ok(Self {
                sender,
                thread: Mutex::new(Some(worker)),
            }),
            Ok(Err(error)) => {
                let _ = worker.join();
                Err(error)
            }
            Err(error) => {
                let _ = worker.join();
                Err(format!(
                    "MediaPipe worker initialization ended early: {error}"
                ))
            }
        }
    }

    /// Segments one owned RGB frame. Call this method from a blocking worker.
    pub fn segment(
        &self,
        width: u32,
        height: u32,
        rgb: Vec<u8>,
    ) -> Result<QiCutImageSegmenterMask, String> {
        let (response_sender, response_receiver) = mpsc::sync_channel(1);
        self.sender
            .send(QiCutImageSegmenterRequest::Segment {
                width,
                height,
                rgb,
                response: response_sender,
            })
            .map_err(|error| format!("MediaPipe worker is unavailable: {error}"))?;
        response_receiver
            .recv()
            .map_err(|error| format!("MediaPipe worker ended before returning a mask: {error}"))?
    }
}

impl Drop for QiCutImageSegmenterWorker {
    fn drop(&mut self) {
        let _ = self.sender.send(QiCutImageSegmenterRequest::Shutdown);
        if let Ok(thread) = self.thread.get_mut()
            && let Some(thread) = thread.take()
        {
            let _ = thread.join();
        }
    }
}

fn qicut_run_image_segmenter_worker(
    model_path: PathBuf,
    receiver: Receiver<QiCutImageSegmenterRequest>,
    ready: SyncSender<Result<(), String>>,
) {
    let mut segmenter = match qicut_ffi::QiCutImageSegmenter::new(&model_path) {
        Ok(segmenter) => segmenter,
        Err(error) => {
            let _ = ready.send(Err(error));
            return;
        }
    };
    if ready.send(Ok(())).is_err() {
        return;
    }

    while let Ok(request) = receiver.recv() {
        match request {
            QiCutImageSegmenterRequest::Segment {
                width,
                height,
                rgb,
                response,
            } => {
                let _ = response.send(segmenter.segment(width, height, &rgb));
            }
            QiCutImageSegmenterRequest::Shutdown => break,
        }
    }
}
