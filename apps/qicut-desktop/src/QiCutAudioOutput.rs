//! Bounded native Windows PCM output for QiCut timeline playback.

use std::{mem::size_of, ptr};

use windows_sys::Win32::{
    Media::Audio::{
        CALLBACK_NULL, HWAVEOUT, WAVE_FORMAT_PCM, WAVE_MAPPER, WAVEFORMATEX, WAVEHDR,
        WAVERR_STILLPLAYING, waveOutClose, waveOutGetPosition, waveOutOpen, waveOutPause,
        waveOutPrepareHeader, waveOutReset, waveOutRestart, waveOutUnprepareHeader, waveOutWrite,
    },
    Media::{MMSYSERR_NOERROR, MMTIME, TIME_SAMPLES},
};

pub(super) const QICUT_AUDIO_SAMPLE_RATE: u32 = 48_000;
const QICUT_AUDIO_CHANNELS: usize = 2;
const QICUT_AUDIO_BYTES_PER_SAMPLE: usize = 2;
const QICUT_AUDIO_BLOCK_ALIGN: usize = QICUT_AUDIO_CHANNELS * QICUT_AUDIO_BYTES_PER_SAMPLE;
const QICUT_AUDIO_BUFFER_FRAMES: usize = 2_048;
pub(super) const QICUT_AUDIO_BUFFER_BYTES: usize =
    QICUT_AUDIO_BUFFER_FRAMES * QICUT_AUDIO_BLOCK_ALIGN;
pub(super) const QICUT_AUDIO_BUFFER_COUNT: usize = 4;

struct QiCutWaveAudioBuffer {
    header: WAVEHDR,
    bytes: Vec<u8>,
    prepared: bool,
}

/// A small ring of preallocated WinMM buffers. The audio worker owns this object for its lifetime.
pub(super) struct QiCutWaveAudioOutput {
    handle: HWAVEOUT,
    buffers: Box<[QiCutWaveAudioBuffer]>,
    next_buffer: usize,
}

impl QiCutWaveAudioOutput {
    pub(super) fn open() -> Result<Self, String> {
        let format = WAVEFORMATEX {
            wFormatTag: WAVE_FORMAT_PCM as u16,
            nChannels: QICUT_AUDIO_CHANNELS as u16,
            nSamplesPerSec: QICUT_AUDIO_SAMPLE_RATE,
            nAvgBytesPerSec: QICUT_AUDIO_SAMPLE_RATE * QICUT_AUDIO_BLOCK_ALIGN as u32,
            nBlockAlign: QICUT_AUDIO_BLOCK_ALIGN as u16,
            wBitsPerSample: (QICUT_AUDIO_BYTES_PER_SAMPLE * 8) as u16,
            cbSize: 0,
        };
        let mut handle = ptr::null_mut();
        let result = unsafe { waveOutOpen(&mut handle, WAVE_MAPPER, &format, 0, 0, CALLBACK_NULL) };
        if result != MMSYSERR_NOERROR {
            return Err(format!(
                "Windows could not open QiCut audio output ({result})"
            ));
        }

        let buffers = (0..QICUT_AUDIO_BUFFER_COUNT)
            .map(|_| QiCutWaveAudioBuffer {
                header: WAVEHDR::default(),
                bytes: vec![0; QICUT_AUDIO_BUFFER_BYTES],
                prepared: false,
            })
            .collect::<Vec<_>>()
            .into_boxed_slice();
        let output = Self {
            handle,
            buffers,
            next_buffer: 0,
        };
        let result = unsafe { waveOutPause(output.handle) };
        if result != MMSYSERR_NOERROR {
            return Err(format!(
                "Windows could not prime QiCut audio output ({result})"
            ));
        }
        Ok(output)
    }

    pub(super) fn queue_pcm(&mut self, pcm: &[u8]) -> Result<bool, String> {
        if pcm.is_empty() {
            return Ok(true);
        }
        if pcm.len() > QICUT_AUDIO_BUFFER_BYTES
            || !pcm.len().is_multiple_of(QICUT_AUDIO_BLOCK_ALIGN)
        {
            return Err("QiCut received an invalid PCM buffer size".to_owned());
        }

        let buffer = &mut self.buffers[self.next_buffer];
        if buffer.prepared {
            let result = unsafe {
                waveOutUnprepareHeader(
                    self.handle,
                    ptr::addr_of_mut!(buffer.header),
                    size_of::<WAVEHDR>() as u32,
                )
            };
            if result == WAVERR_STILLPLAYING {
                return Ok(false);
            }
            if result != MMSYSERR_NOERROR {
                return Err(format!(
                    "Windows could not recycle a QiCut audio buffer ({result})"
                ));
            }
            buffer.prepared = false;
        }

        buffer.bytes[..pcm.len()].copy_from_slice(pcm);
        buffer.header.lpData = buffer.bytes.as_mut_ptr();
        buffer.header.dwBufferLength = pcm.len() as u32;
        buffer.header.dwBytesRecorded = 0;
        buffer.header.dwFlags = 0;
        buffer.header.dwLoops = 0;
        buffer.header.lpNext = ptr::null_mut();
        buffer.header.reserved = 0;

        let header = ptr::addr_of_mut!(buffer.header);
        let result =
            unsafe { waveOutPrepareHeader(self.handle, header, size_of::<WAVEHDR>() as u32) };
        if result != MMSYSERR_NOERROR {
            return Err(format!(
                "Windows could not prepare a QiCut audio buffer ({result})"
            ));
        }
        buffer.prepared = true;

        let result = unsafe { waveOutWrite(self.handle, header, size_of::<WAVEHDR>() as u32) };
        if result != MMSYSERR_NOERROR {
            let _ =
                unsafe { waveOutUnprepareHeader(self.handle, header, size_of::<WAVEHDR>() as u32) };
            buffer.prepared = false;
            return Err(format!("Windows could not queue QiCut audio ({result})"));
        }

        self.next_buffer = (self.next_buffer + 1) % self.buffers.len();
        Ok(true)
    }

    pub(super) fn queued_buffers(&mut self) -> Result<usize, String> {
        let mut pending = 0;
        for buffer in &mut self.buffers {
            if !buffer.prepared {
                continue;
            }
            let result = unsafe {
                waveOutUnprepareHeader(
                    self.handle,
                    ptr::addr_of_mut!(buffer.header),
                    size_of::<WAVEHDR>() as u32,
                )
            };
            if result == WAVERR_STILLPLAYING {
                pending += 1;
            } else if result == MMSYSERR_NOERROR {
                buffer.prepared = false;
            } else {
                return Err(format!(
                    "Windows could not inspect a QiCut audio buffer ({result})"
                ));
            }
        }
        Ok(pending)
    }

    pub(super) fn start(&mut self) -> Result<(), String> {
        let result = unsafe { waveOutRestart(self.handle) };
        if result == MMSYSERR_NOERROR {
            Ok(())
        } else {
            Err(format!(
                "Windows could not start QiCut audio playback ({result})"
            ))
        }
    }

    pub(super) fn pause(&mut self) -> Result<(), String> {
        let result = unsafe { waveOutPause(self.handle) };
        if result == MMSYSERR_NOERROR {
            Ok(())
        } else {
            Err(format!(
                "Windows could not pause QiCut audio playback ({result})"
            ))
        }
    }

    pub(super) fn played_sample_frames(&self) -> Result<u64, String> {
        let mut time = MMTIME {
            wType: TIME_SAMPLES,
            ..MMTIME::default()
        };
        let result =
            unsafe { waveOutGetPosition(self.handle, &mut time, size_of::<MMTIME>() as u32) };
        if result != MMSYSERR_NOERROR {
            return Err(format!(
                "Windows could not read the QiCut audio clock ({result})"
            ));
        }
        if time.wType != TIME_SAMPLES {
            return Err("Windows returned an unsupported QiCut audio clock format".to_owned());
        }
        let samples = unsafe { ptr::addr_of!(time.u.sample).read_unaligned() };
        Ok(u64::from(samples))
    }
}

impl Drop for QiCutWaveAudioOutput {
    fn drop(&mut self) {
        if self.handle.is_null() {
            return;
        }
        let _ = unsafe { waveOutReset(self.handle) };
        for buffer in &mut self.buffers {
            if buffer.prepared {
                let _ = unsafe {
                    waveOutUnprepareHeader(
                        self.handle,
                        ptr::addr_of_mut!(buffer.header),
                        size_of::<WAVEHDR>() as u32,
                    )
                };
                buffer.prepared = false;
            }
        }
        let _ = unsafe { waveOutClose(self.handle) };
        self.handle = ptr::null_mut();
    }
}
