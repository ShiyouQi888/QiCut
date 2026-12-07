//! OpenFilm-native serialization for QiCut's clip-level basic controls and color wheels.

use qicut_project::{QiCutColorAdjust, QiCutColorWheel, QiCutColorWheels};

/// OpenFilm stores a clip's editable basic grade in `looks/shot-<clip id>.ctf`.
/// Match its filename sanitization so the native ColorDesk recognizes the file on import.
pub(super) fn qicut_openfilm_clip_adjust_path(clip_id: &str) -> Option<String> {
    let mut sanitized = String::with_capacity(clip_id.len());
    let mut replacing = false;
    for character in clip_id.chars() {
        let replace = matches!(
            character,
            '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|' | '#' | '%'
        ) || character.is_whitespace();
        if replace {
            if !replacing {
                sanitized.push('-');
            }
            replacing = true;
        } else {
            sanitized.push(character);
            replacing = false;
        }
    }
    if sanitized.is_empty() || sanitized.len() > 180 {
        return None;
    }
    let path = format!("looks/shot-{sanitized}.ctf");
    qicut_openfilm_clip_adjust_path_is_safe(&path).then_some(path)
}

pub(super) fn qicut_openfilm_clip_adjust_path_is_safe(path: &str) -> bool {
    let Some(file_name) = path.strip_prefix("looks/shot-") else {
        return false;
    };
    let Some(stem) = file_name.strip_suffix(".ctf") else {
        return false;
    };
    !stem.is_empty()
        && stem.len() <= 180
        && stem.chars().all(|character| {
            character.is_ascii_alphanumeric() || matches!(character, '-' | '_' | '.')
        })
}

/// Serialize QiCut's basic clip grade as bounded, ordered OpenFilm CTF operations.
pub(super) fn qicut_openfilm_clip_color_grade_ctf(
    adjust: &QiCutColorAdjust,
    wheels: &QiCutColorWheels,
) -> Option<String> {
    if *adjust == QiCutColorAdjust::default() && *wheels == QiCutColorWheels::default() {
        return None;
    }

    const PER_STOP: f64 = 1023.0 / 6.25 / 17.52;
    let warm = adjust.temperature / 100.0 * 0.4 * PER_STOP;
    let green = -adjust.tint / 100.0 * 0.3 * PER_STOP;
    let brightness = [warm, green, -warm];
    let contrast = 2.0_f64.powf(adjust.contrast / 100.0 * 0.6);
    let saturation = 1.0 + adjust.saturation / 100.0;

    let mut operations = Vec::with_capacity(3);
    if adjust.temperature != 0.0
        || adjust.tint != 0.0
        || adjust.exposure != 0.0
        || adjust.contrast != 0.0
        || adjust.saturation != 0.0
    {
        let mut parameters = Vec::with_capacity(3);
        if brightness.iter().any(|value| value.abs() > f64::EPSILON) || adjust.exposure != 0.0 {
            parameters.push(format!(
                "        <Brightness rgb=\"{} {} {}\" master=\"{}\" />",
                qicut_openfilm_adjust_number(brightness[0]),
                qicut_openfilm_adjust_number(brightness[1]),
                qicut_openfilm_adjust_number(brightness[2]),
                qicut_openfilm_adjust_number(adjust.exposure * PER_STOP)
            ));
        }
        if adjust.contrast != 0.0 {
            parameters.push(format!(
                "        <Contrast rgb=\"1 1 1\" master=\"{}\" />",
                qicut_openfilm_adjust_number(contrast)
            ));
        }
        if adjust.saturation != 0.0 {
            parameters.push(format!(
                "        <Saturation master=\"{}\" />",
                qicut_openfilm_adjust_number(saturation)
            ));
        }
        operations.push(format!(
            "    <GradingPrimary name=\"adjust\" inBitDepth=\"32f\" outBitDepth=\"32f\" style=\"log\">\n{}\n    </GradingPrimary>",
            parameters.join("\n")
        ));
    }

    let mut basic_tone_zones = Vec::with_capacity(2);
    if adjust.shadows != 0.0 {
        basic_tone_zones.push(format!(
            "        <Shadows rgb=\"1 1 1\" master=\"{}\" start=\"0.5\" pivot=\"0\" />",
            qicut_openfilm_adjust_number((1.0 + adjust.shadows / 100.0 * 0.9).clamp(0.2, 1.8))
        ));
    }
    if adjust.highlights != 0.0 {
        basic_tone_zones.push(format!(
            "        <Highlights rgb=\"1 1 1\" master=\"{}\" start=\"0.3\" pivot=\"1\" />",
            qicut_openfilm_adjust_number((1.0 + adjust.highlights / 100.0 * 0.9).clamp(0.2, 1.8))
        ));
    }
    if !basic_tone_zones.is_empty() {
        let operation_name = if *wheels == QiCutColorWheels::default() {
            "adjust-tone"
        } else {
            "qicut-basic-adjustment-tone"
        };
        operations.push(format!(
            "    <GradingTone name=\"{operation_name}\" inBitDepth=\"32f\" outBitDepth=\"32f\" style=\"log\">\n{}\n    </GradingTone>",
            basic_tone_zones.join("\n")
        ));
    }

    let wheel_zones = [
        (
            "Shadows",
            wheels.shadows,
            "start=\"0.5\" pivot=\"0\"",
            QiCutColorWheel::default(),
        ),
        (
            "Midtones",
            wheels.midtones,
            "center=\"0.4\" width=\"0.6\"",
            QiCutColorWheel::default(),
        ),
        (
            "Highlights",
            wheels.highlights,
            "start=\"0.3\" pivot=\"1\"",
            QiCutColorWheel::default(),
        ),
    ];
    let mut wheel_zones_xml = Vec::with_capacity(wheel_zones.len());
    for (name, wheel, range, neutral) in wheel_zones {
        if wheel == neutral {
            continue;
        }
        wheel_zones_xml.push(format!(
            "        <{name} rgb=\"{} {} {}\" master=\"{}\" {range} />",
            qicut_openfilm_adjust_number(wheel.red),
            qicut_openfilm_adjust_number(wheel.green),
            qicut_openfilm_adjust_number(wheel.blue),
            qicut_openfilm_adjust_number(wheel.master)
        ));
    }
    if !wheel_zones_xml.is_empty() {
        operations.push(format!(
            "    <GradingTone name=\"adjust-tone\" inBitDepth=\"32f\" outBitDepth=\"32f\" style=\"log\">\n{}\n    </GradingTone>",
            wheel_zones_xml.join("\n")
        ));
    }

    Some(format!(
        "<ProcessList version=\"2.5\" id=\"qicut-clip-color-grade\">\n    <Description>QiCut clip color grade v2; wheels={}</Description>\n{}\n</ProcessList>\n",
        if *wheels == QiCutColorWheels::default() {
            "false"
        } else {
            "true"
        },
        operations.join("\n")
    ))
}

/// Insert a clip's own CTF layer in OpenFilm's input → layers → output chain.
pub(super) fn qicut_openfilm_insert_clip_adjust(
    lut_chain: &str,
    adjustment_path: &str,
    output_transform_path: Option<&str>,
) -> String {
    if !qicut_openfilm_clip_adjust_path_is_safe(adjustment_path) {
        return lut_chain.to_owned();
    }
    let mut paths = lut_chain
        .split_ascii_whitespace()
        .filter_map(|url| {
            url.strip_prefix("url(\"")
                .and_then(|path| path.strip_suffix("\")"))
        })
        .map(str::to_owned)
        .collect::<Vec<_>>();
    if !paths
        .iter()
        .any(|path| qicut_openfilm_path_has_role(path, "in"))
    {
        paths.insert(0, "looks/in-rec709.ctf".to_owned());
    }
    if !paths
        .iter()
        .any(|path| qicut_openfilm_path_has_role(path, "out"))
    {
        let screen_index = paths
            .iter()
            .position(|path| qicut_openfilm_path_has_role(path, "filter"))
            .unwrap_or(paths.len());
        paths.insert(screen_index, "looks/out-rec709.ctf".to_owned());
    }
    let output_index = paths
        .iter()
        .position(|path| qicut_openfilm_path_has_role(path, "out"))
        .unwrap_or(paths.len());
    let output_transform_index = output_transform_path
        .and_then(|output_path| paths.iter().position(|path| path == output_path))
        .unwrap_or(paths.len());
    let adjustment_index = output_index.min(output_transform_index);
    paths.insert(adjustment_index, adjustment_path.to_owned());
    paths
        .iter()
        .map(|path| format!("url(\"{path}\")"))
        .collect::<Vec<_>>()
        .join(" ")
}

fn qicut_openfilm_path_has_role(path: &str, role: &str) -> bool {
    let Some(file_name) = path.rsplit('/').next() else {
        return false;
    };
    file_name
        .strip_prefix(&format!("{role}-"))
        .is_some_and(|suffix| suffix.ends_with(".ctf"))
}

fn qicut_openfilm_adjust_number(value: f64) -> String {
    let mut number = format!("{value:.6}");
    while number.contains('.') && number.ends_with('0') {
        number.pop();
    }
    if number.ends_with('.') {
        number.pop();
    }
    if number == "-0" {
        "0".to_owned()
    } else {
        number
    }
}
