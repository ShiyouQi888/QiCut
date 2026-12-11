//! QiCut's deterministic EBU delivery bus, ported from OpenFilm's stereo lookahead limiter.

use std::{
    fs::File,
    io::{self, BufReader, BufWriter, Read, Write},
    path::Path,
};

const QICUT_LOUDNESS_RATE: usize = 48_000;
const QICUT_LOUDNESS_TAPS: usize = 12;
const QICUT_LOUDNESS_PEAK_DELAY: i64 = 6;
const QICUT_LOUDNESS_RING_SIZE: usize = 512;
const QICUT_LOUDNESS_RING_MASK: usize = QICUT_LOUDNESS_RING_SIZE - 1;
const QICUT_LOUDNESS_BLOCK_FRAMES: u64 = 8_192;
const QICUT_LOUDNESS_CHANNEL_FRAME_BYTES: usize = 8;

const QICUT_TRUE_PEAK_PHASES: [[f64; QICUT_LOUDNESS_TAPS]; 4] = [
    [
        0.001708984375,
        0.010986328125,
        -0.0196533203125,
        0.033203125,
        -0.0594482421875,
        0.1373291015625,
        0.97216796875,
        -0.102294921875,
        0.047607421875,
        -0.026611328125,
        0.014892578125,
        -0.00830078125,
    ],
    [
        -0.0291748046875,
        0.029296875,
        -0.0517578125,
        0.089111328125,
        -0.16650390625,
        0.465087890625,
        0.77978515625,
        -0.2003173828125,
        0.1015625,
        -0.0582275390625,
        0.0330810546875,
        -0.0189208984375,
    ],
    [
        -0.0189208984375,
        0.0330810546875,
        -0.0582275390625,
        0.1015625,
        -0.2003173828125,
        0.77978515625,
        0.465087890625,
        -0.16650390625,
        0.089111328125,
        -0.0517578125,
        0.029296875,
        -0.0291748046875,
    ],
    [
        -0.00830078125,
        0.014892578125,
        -0.026611328125,
        0.047607421875,
        -0.102294921875,
        0.97216796875,
        0.1373291015625,
        -0.0594482421875,
        0.033203125,
        -0.0196533203125,
        0.010986328125,
        0.001708984375,
    ],
];

/// Apply one OpenFilm-style gain and true-peak lookahead limiter pass to interleaved f32le stereo.
pub(crate) fn qicut_process_f32le_file(
    source_path: &Path,
    output_path: &Path,
    gain_db: f64,
    ceiling_db: f64,
) -> io::Result<()> {
    if !gain_db.is_finite() || !ceiling_db.is_finite() || ceiling_db > 0.0 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "QiCut loudness gain and limiter ceiling must be finite",
        ));
    }
    let source = File::open(source_path)?;
    let frame_count = source.metadata()?.len();
    if frame_count % QICUT_LOUDNESS_CHANNEL_FRAME_BYTES as u64 != 0 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "QiCut loudness PCM does not contain complete stereo frames",
        ));
    }
    let frame_count = frame_count / QICUT_LOUDNESS_CHANNEL_FRAME_BYTES as u64;
    let mut reader = BufReader::with_capacity(256 * 1024, source);
    let mut writer = BufWriter::with_capacity(256 * 1024, File::create(output_path)?);
    let mut limiter = QiCutTruePeakLimiter::new(ceiling_db);
    let gain = 10_f64.powf((gain_db * 100.0).round() / 2_000.0);
    let mut input_bytes = vec![0_u8; QICUT_LOUDNESS_BLOCK_FRAMES as usize * 8];
    let mut output_bytes = Vec::with_capacity(input_bytes.len());
    let mut remaining_frames = frame_count;
    let mut output_frames = 0_u64;

    while remaining_frames > 0 {
        let block_frames = remaining_frames.min(QICUT_LOUDNESS_BLOCK_FRAMES) as usize;
        let block_bytes = block_frames * QICUT_LOUDNESS_CHANNEL_FRAME_BYTES;
        reader.read_exact(&mut input_bytes[..block_bytes])?;
        output_bytes.clear();
        for frame in input_bytes[..block_bytes]
            .as_chunks::<QICUT_LOUDNESS_CHANNEL_FRAME_BYTES>()
            .0
        {
            let left = f32::from_le_bytes(frame[..4].try_into().expect("four-byte left sample"));
            let right = f32::from_le_bytes(frame[4..].try_into().expect("four-byte right sample"));
            if let Some((left, right)) =
                limiter.qicut_frame(f64::from(left) * gain, f64::from(right) * gain)
            {
                output_bytes.extend_from_slice(&left.to_le_bytes());
                output_bytes.extend_from_slice(&right.to_le_bytes());
                output_frames += 1;
            }
        }
        writer.write_all(&output_bytes)?;
        remaining_frames -= block_frames as u64;
    }

    output_bytes.clear();
    for _ in 0..limiter.latency {
        if let Some((left, right)) = limiter.qicut_frame(0.0, 0.0) {
            output_bytes.extend_from_slice(&left.to_le_bytes());
            output_bytes.extend_from_slice(&right.to_le_bytes());
            output_frames += 1;
        }
    }
    writer.write_all(&output_bytes)?;
    writer.flush()?;
    if output_frames != frame_count {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "QiCut lookahead limiter changed the PCM frame count",
        ));
    }
    Ok(())
}

/// Stateful OpenFilm-compatible master bus for bounded, real-time QiCut PCM playback.
pub(crate) struct QiCutAudioPlaybackBus {
    gain: f64,
    limiter: QiCutTruePeakLimiter,
    input_frames: u64,
    output_frames: u64,
    finished: bool,
}

impl QiCutAudioPlaybackBus {
    pub(crate) fn new() -> Self {
        Self {
            gain: 1.0,
            limiter: QiCutTruePeakLimiter::new(-2.0),
            input_frames: 0,
            output_frames: 0,
            finished: false,
        }
    }

    /// Process complete interleaved stereo f32le frames and flush the limiter at end of stream.
    pub(crate) fn process(&mut self, input: &[u8], finish: bool) -> io::Result<Vec<u8>> {
        if self.finished
            || !input
                .len()
                .is_multiple_of(QICUT_LOUDNESS_CHANNEL_FRAME_BYTES)
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "QiCut playback bus requires complete stereo frames and one final flush",
            ));
        }
        let frame_count = input.len() / QICUT_LOUDNESS_CHANNEL_FRAME_BYTES;
        self.input_frames = self
            .input_frames
            .checked_add(frame_count as u64)
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "QiCut audio is too long"))?;
        let mut output =
            Vec::with_capacity(input.len().saturating_add(
                self.limiter.latency as usize * QICUT_LOUDNESS_CHANNEL_FRAME_BYTES,
            ));
        for frame in input.as_chunks::<QICUT_LOUDNESS_CHANNEL_FRAME_BYTES>().0 {
            let left = f32::from_le_bytes(frame[..4].try_into().expect("four-byte left sample"));
            let right = f32::from_le_bytes(frame[4..].try_into().expect("four-byte right sample"));
            self.qicut_push_frame(
                f64::from(left) * self.gain,
                f64::from(right) * self.gain,
                &mut output,
            );
        }
        if finish {
            for _ in 0..self.limiter.latency {
                self.qicut_push_frame(0.0, 0.0, &mut output);
            }
            self.finished = true;
            if self.output_frames != self.input_frames {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "QiCut playback limiter changed the PCM frame count",
                ));
            }
        }
        Ok(output)
    }

    fn qicut_push_frame(&mut self, left: f64, right: f64, output: &mut Vec<u8>) {
        if let Some((left, right)) = self.limiter.qicut_frame(left, right) {
            output.extend_from_slice(&left.to_le_bytes());
            output.extend_from_slice(&right.to_le_bytes());
            self.output_frames += 1;
        }
    }
}

struct QiCutTruePeakLimiter {
    left: [f64; QICUT_LOUDNESS_RING_SIZE],
    right: [f64; QICUT_LOUDNESS_RING_SIZE],
    peak: [f64; QICUT_LOUDNESS_RING_SIZE],
    need: [f64; QICUT_LOUDNESS_RING_SIZE],
    ramp: [f64; 145],
    n: i64,
    low: i64,
    held: Option<i64>,
    gain: f64,
    ceiling: f64,
    ahead: i64,
    hold: i64,
    release: f64,
    latency: i64,
}

impl QiCutTruePeakLimiter {
    fn new(ceiling_db: f64) -> Self {
        let ahead = (QICUT_LOUDNESS_RATE as f64 * 0.003).round() as i64;
        let latency = ahead + QICUT_LOUDNESS_PEAK_DELAY;
        let mut ramp = [0.0; 145];
        for (index, value) in ramp.iter_mut().enumerate() {
            *value = index as f64 / (ahead + 1) as f64;
        }
        Self {
            left: [0.0; QICUT_LOUDNESS_RING_SIZE],
            right: [0.0; QICUT_LOUDNESS_RING_SIZE],
            peak: [0.0; QICUT_LOUDNESS_RING_SIZE],
            need: [1.0; QICUT_LOUDNESS_RING_SIZE],
            ramp,
            n: 0,
            low: i64::MIN,
            held: None,
            gain: 1.0,
            ceiling: 10_f64.powf(ceiling_db / 20.0),
            ahead,
            hold: (QICUT_LOUDNESS_RATE as f64 * 0.020).round() as i64,
            release: 10_f64.powf(60.0 / QICUT_LOUDNESS_RATE as f64 / 20.0),
            latency,
        }
    }

    fn qicut_frame(&mut self, left: f64, right: f64) -> Option<(f32, f32)> {
        let n = self.n;
        self.left[qicut_loudness_ring_index(n)] = left;
        self.right[qicut_loudness_ring_index(n)] = right;
        let at = n - 5;
        let at_index = qicut_loudness_ring_index(at);
        let mut true_peak = self.left[at_index].abs().max(self.right[at_index].abs());
        for phase in QICUT_TRUE_PEAK_PHASES {
            let mut phase_left = 0.0;
            let mut phase_right = 0.0;
            for (tap, coefficient) in phase.into_iter().enumerate() {
                let sample_index = qicut_loudness_ring_index(n - tap as i64);
                phase_left += coefficient * self.left[sample_index];
                phase_right += coefficient * self.right[sample_index];
            }
            true_peak = true_peak.max(phase_left.abs()).max(phase_right.abs());
        }
        self.peak[at_index] = true_peak;

        let delayed = n - QICUT_LOUDNESS_PEAK_DELAY;
        let delayed_index = qicut_loudness_ring_index(delayed);
        let maximum = self.peak[delayed_index].max(true_peak);
        let required = if maximum > self.ceiling {
            self.ceiling / maximum
        } else {
            1.0
        };
        self.need[delayed_index] = required;
        if required < 1.0 {
            self.low = delayed;
        }

        let output_index = delayed - self.ahead;
        let mut gain = self.gain;
        if self.held.is_none_or(|held| output_index - held > self.hold) {
            gain *= self.release;
            if gain > 1.0 {
                gain = 1.0;
            }
        }
        if self.low >= output_index {
            for offset in 0..=self.ahead as usize {
                let required = self.need[qicut_loudness_ring_index(output_index + offset as i64)];
                if required < 1.0 {
                    let ramped = required + (1.0 - required) * self.ramp[offset];
                    if ramped < gain {
                        gain = ramped;
                    }
                }
            }
        }
        self.gain = gain;
        if self.need[qicut_loudness_ring_index(output_index)] < 1.0 {
            self.held = Some(output_index);
        }
        let output = if output_index >= 0 {
            Some((
                (self.left[qicut_loudness_ring_index(output_index)] * gain) as f32,
                (self.right[qicut_loudness_ring_index(output_index)] * gain) as f32,
            ))
        } else {
            None
        };
        self.n = n + 1;
        output
    }
}

fn qicut_loudness_ring_index(index: i64) -> usize {
    index as usize & QICUT_LOUDNESS_RING_MASK
}
