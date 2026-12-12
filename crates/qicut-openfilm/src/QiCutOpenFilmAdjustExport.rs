//! OpenFilm-native serialization for QiCut's clip-level basic controls and color wheels.

use qicut_project::{
    QiCutClipColorGrade, QiCutColorAdjust, QiCutColorWheel, QiCutColorWheels, QiCutEffect,
    QiCutOpenFilmFilterCurves, qicut_openfilm_filter_interpolate,
};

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

/// Serialize the editable QiCut subset of a project-owned layer as one OpenFilm group CTF.
pub(super) fn qicut_openfilm_shared_color_grade_ctf(grade: &QiCutClipColorGrade) -> Option<String> {
    let mut operations = Vec::new();
    let identity_rgb_curves = QiCutEffect::qicut_identity_rgb_curves();
    for effect in &grade.color_effects {
        match effect {
            QiCutEffect::RgbCurves {
                master,
                red,
                green,
                blue,
            } => {
                let current = QiCutEffect::RgbCurves {
                    master: master.clone(),
                    red: red.clone(),
                    green: green.clone(),
                    blue: blue.clone(),
                };
                if current != identity_rgb_curves {
                    operations.push(format!(
                        "    <GradingRGBCurve name=\"curves\" inBitDepth=\"32f\" outBitDepth=\"32f\" style=\"log\">\n{}\n    </GradingRGBCurve>",
                        [
                            qicut_openfilm_curve_channel("Master", master),
                            qicut_openfilm_curve_channel("Red", red),
                            qicut_openfilm_curve_channel("Green", green),
                            qicut_openfilm_curve_channel("Blue", blue),
                        ]
                        .join("\n")
                    ));
                }
            }
            QiCutEffect::HueCurves { curves } if curves.as_ref() != &Default::default() => {
                operations.push(format!(
                    "    <GradingHueCurve name=\"hue-curves\" inBitDepth=\"32f\" outBitDepth=\"32f\" style=\"log\">\n{}\n    </GradingHueCurve>",
                    [
                        qicut_openfilm_curve_channel("HueHue", &curves.hue_hue),
                        qicut_openfilm_curve_channel("HueSat", &curves.hue_sat),
                        qicut_openfilm_curve_channel("HueLum", &curves.hue_lum),
                        qicut_openfilm_curve_channel("LumSat", &curves.lum_sat),
                        qicut_openfilm_curve_channel("SatSat", &curves.sat_sat),
                        qicut_openfilm_curve_channel("LumLum", &curves.lum_lum),
                        qicut_openfilm_curve_channel("SatLum", &curves.sat_lum),
                        qicut_openfilm_curve_channel("HueFx", &curves.hue_fx),
                    ]
                    .join("\n")
                ));
            }
            QiCutEffect::HueCurves { .. } => {}
            QiCutEffect::OpenFilmFilter {
                amount,
                matrix,
                saturation,
                curves,
                ..
            } => operations.extend(qicut_openfilm_filter_ctf_operations(
                *amount,
                matrix.as_deref(),
                *saturation,
                curves.as_deref(),
            )),
            _ => {}
        }
    }

    let base = qicut_openfilm_clip_color_grade_ctf(&grade.color_adjust, &grade.color_wheels);
    if base.is_none() && operations.is_empty() {
        let QiCutEffect::RgbCurves {
            master,
            red,
            green,
            blue,
        } = QiCutEffect::qicut_identity_rgb_curves()
        else {
            unreachable!("identity RGB curve constructor returned another effect")
        };
        operations.push(format!(
            "    <GradingRGBCurve name=\"curves\" inBitDepth=\"32f\" outBitDepth=\"32f\" style=\"log\">\n{}\n    </GradingRGBCurve>",
            [
                qicut_openfilm_curve_channel("Master", &master),
                qicut_openfilm_curve_channel("Red", &red),
                qicut_openfilm_curve_channel("Green", &green),
                qicut_openfilm_curve_channel("Blue", &blue),
            ]
            .join("\n")
        ));
    }
    let mut ctf = base.unwrap_or_else(|| {
        "<ProcessList version=\"2.5\" id=\"qicut-clip-color-grade\">\n    <Description>QiCut clip color grade v2; wheels=false</Description>\n</ProcessList>\n".to_owned()
    });
    if !operations.is_empty() {
        let insertion = ctf.rfind("</ProcessList>")?;
        ctf.insert_str(insertion, &format!("{}\n", operations.join("\n")));
    }
    Some(ctf)
}

fn qicut_openfilm_filter_ctf_operations(
    amount: f64,
    matrix: Option<&[f64]>,
    saturation: f64,
    curves: Option<&QiCutOpenFilmFilterCurves>,
) -> Vec<String> {
    let mut operations = Vec::with_capacity(3);
    if let Some(matrix) = matrix.filter(|matrix| matrix.len() == 12) {
        let coefficients = matrix
            .iter()
            .enumerate()
            .map(|(index, value)| {
                let neutral = if matches!(index, 0 | 5 | 10) {
                    1.0
                } else {
                    0.0
                };
                qicut_openfilm_adjust_number(qicut_openfilm_filter_interpolate(
                    neutral, *value, amount,
                ))
            })
            .collect::<Vec<_>>()
            .join(" ");
        operations.push(format!(
            "    <Matrix name=\"mix\" inBitDepth=\"32f\" outBitDepth=\"32f\">\n        <Array dim=\"3 4\">{coefficients}</Array>\n    </Matrix>"
        ));
    }

    let saturation = qicut_openfilm_filter_interpolate(1.0, saturation, amount);
    operations.push(format!(
        "    <ASC_CDL name=\"saturation\" inBitDepth=\"32f\" outBitDepth=\"32f\" style=\"Fwd\">\n        <SOPNode><Slope>1 1 1</Slope><Offset>0 0 0</Offset><Power>1 1 1</Power></SOPNode>\n        <SatNode><Saturation>{}</Saturation></SatNode>\n    </ASC_CDL>",
        qicut_openfilm_adjust_number(saturation)
    ));

    if let Some(curves) = curves.filter(|curves| {
        curves.red.len() == 17 && curves.green.len() == 17 && curves.blue.len() == 17
    }) {
        let rows = (0..17)
            .map(|index| {
                let input = index as f64 / 16.0;
                [
                    qicut_openfilm_filter_interpolate(input, curves.red[index], amount)
                        .clamp(0.0, 1.0),
                    qicut_openfilm_filter_interpolate(input, curves.green[index], amount)
                        .clamp(0.0, 1.0),
                    qicut_openfilm_filter_interpolate(input, curves.blue[index], amount)
                        .clamp(0.0, 1.0),
                ]
            })
            .collect::<Vec<_>>();
        let values = rows
            .iter()
            .map(|row| {
                row.iter()
                    .copied()
                    .map(qicut_openfilm_adjust_number)
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .map(|row| format!("            {row}"))
            .collect::<Vec<_>>()
            .join("\n");
        operations.push(format!(
            "    <LUT1D name=\"curves\" inBitDepth=\"32f\" outBitDepth=\"32f\" interpolation=\"linear\">\n        <Array dim=\"17 3\">\n{values}\n        </Array>\n    </LUT1D>"
        ));
    }
    operations
}

fn qicut_openfilm_curve_channel(name: &str, points: &[[f64; 2]]) -> String {
    let control_points = points
        .iter()
        .flat_map(|point| point.iter().copied())
        .map(qicut_openfilm_adjust_number)
        .collect::<Vec<_>>()
        .join(" ");
    let slopes = std::iter::repeat_n("0", points.len())
        .collect::<Vec<_>>()
        .join(" ");
    format!(
        "        <{name}><ControlPoints>{control_points}</ControlPoints><Slopes>{slopes}</Slopes></{name}>"
    )
}

/// Insert shared CTF layers followed by the clip's own layer before the output transform.
pub(super) fn qicut_openfilm_insert_clip_adjust(
    lut_chain: &str,
    shared_grade_paths: &[String],
    adjustment_path: Option<&str>,
    output_transform_path: Option<&str>,
) -> String {
    let shared_grade_paths = shared_grade_paths
        .iter()
        .filter(|path| qicut_openfilm_shared_color_grade_path_is_safe(path))
        .collect::<Vec<_>>();
    let adjustment_path =
        adjustment_path.filter(|path| qicut_openfilm_clip_adjust_path_is_safe(path));
    if shared_grade_paths.is_empty() && adjustment_path.is_none() {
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
    let mut insertion_index = output_index.min(output_transform_index);
    for path in shared_grade_paths {
        paths.insert(insertion_index, path.to_string());
        insertion_index += 1;
    }
    if let Some(adjustment_path) = adjustment_path {
        paths.insert(insertion_index, adjustment_path.to_owned());
    }
    paths
        .iter()
        .map(|path| format!("url(\"{path}\")"))
        .collect::<Vec<_>>()
        .join(" ")
}

pub(super) fn qicut_openfilm_shared_color_grade_path(layer_id: &str) -> Option<String> {
    if layer_id.is_empty()
        || layer_id.len() > 128
        || !layer_id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"._-".contains(&byte))
    {
        return None;
    }
    let path = format!("looks/group-qicut-{layer_id}.ctf");
    qicut_openfilm_shared_color_grade_path_is_safe(&path).then_some(path)
}

fn qicut_openfilm_shared_color_grade_path_is_safe(path: &str) -> bool {
    let Some(file_name) = path.strip_prefix("looks/group-qicut-") else {
        return false;
    };
    let Some(stem) = file_name.strip_suffix(".ctf") else {
        return false;
    };
    !stem.is_empty()
        && stem.len() <= 128
        && stem
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"._-".contains(&byte))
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
