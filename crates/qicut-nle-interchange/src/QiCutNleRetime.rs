use qicut_project::QiCutRational;

/// Convert an EDL source/record frame-count ratio into QiCut's bounded constant playback rate.
pub(super) fn qicut_edl_playback_rate(
    source_frames: u64,
    record_frames: u64,
) -> Result<QiCutRational, String> {
    if source_frames == 0 || record_frames == 0 {
        return Err("has an empty source or record frame range".to_owned());
    }

    let divisor = qicut_edl_retime_gcd(source_frames, record_frames);
    let numerator = u32::try_from(source_frames / divisor)
        .map_err(|_| "retime ratio exceeds QiCut's rational range".to_owned())?;
    let denominator = u32::try_from(record_frames / divisor)
        .map_err(|_| "retime ratio exceeds QiCut's rational range".to_owned())?;
    let playback_rate = QiCutRational {
        numerator,
        denominator,
    };
    if !playback_rate.is_valid_playback_rate() {
        return Err(format!(
            "retime ratio {numerator}/{denominator}× is outside QiCut's supported 0.1×–100× range"
        ));
    }

    Ok(playback_rate)
}

fn qicut_edl_retime_gcd(mut left: u64, mut right: u64) -> u64 {
    while right != 0 {
        (left, right) = (right, left % right);
    }
    left.max(1)
}
