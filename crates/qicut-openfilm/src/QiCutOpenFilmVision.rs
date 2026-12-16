//! Bounded migration of OpenFilm video cutout and face-retouch declarations.
//!
//! OpenFilm modes 0, 1, 2, and 4 are retained as typed source-range AI cutout effects;
//! mode 3 maps to ChromaKey. Active face retouch remains an import diagnostic.
use super::{QiCutOpenFilmElement, qicut_css_warning, qicut_page_css_value};
use qicut_project::{QiCutChromaKeyAlgorithm, QiCutDiagnostic, QiCutEffect, QiCutVideoCutoutModel};
fn qicut_openfilm_video_vision_number(
    element: &QiCutOpenFilmElement,
    declarations: &[(String, String)],
    diagnostics: &mut Vec<QiCutDiagnostic>,
    property: &str,
    default: f64,
    minimum: f64,
    maximum: f64,
) -> Option<f64> {
    let Some(value) = qicut_page_css_value(declarations, property) else {
        return Some(default);
    };
    match value.trim().parse::<f64>() {
        Ok(number) if number.is_finite() && (minimum..=maximum).contains(&number) => Some(number),
        _ => {
            qicut_css_warning(
                diagnostics,
                element,
                property,
                &format!("expected a finite value within {minimum}..={maximum}"),
            );
            None
        }
    }
}
pub(super) fn qicut_openfilm_video_vision_property_is_known(property: &str) -> bool {
    matches!(
        property,
        "--of-cutout"
            | "--of-cutout-mode"
            | "--of-cutout-edge"
            | "--of-cutout-shrink"
            | "--of-cutout-despill"
            | "--of-cutout-color"
            | "--of-cutout-key-tolerance"
            | "--of-cutout-key-softness"
            | "--of-vision-bypass"
            | "--of-beauty-smooth"
            | "--of-beauty-light"
            | "--of-beauty-warm"
            | "--of-beauty-rosy"
            | "--of-beauty-detail"
            | "--of-beauty-even"
            | "--of-beauty-dark-circles"
            | "--of-beauty-eye-bright"
            | "--of-beauty-teeth"
            | "--of-beauty-slim"
            | "--of-beauty-jaw"
            | "--of-beauty-chin"
            | "--of-beauty-eyes"
            | "--of-beauty-nose"
            | "--of-beauty-lip"
            | "--of-beauty-blush"
            | "--of-beauty-shadow"
            | "--of-beauty-blemish"
            | "--of-beauty-highlights"
            | "--of-beauty-quality"
            | "--of-beauty-texture"
            | "--of-beauty-protect-glasses"
            | "--of-beauty-lip-color"
            | "--of-beauty-blush-color"
            | "--of-beauty-shadow-color"
    )
}
pub(super) fn qicut_parse_openfilm_video_cutout(
    element: &QiCutOpenFilmElement,
    declarations: &[(String, String)],
    diagnostics: &mut Vec<QiCutDiagnostic>,
) -> Option<QiCutEffect> {
    let has_vision_properties = declarations.iter().any(|(property, _)| {
        property == "--of-cutout"
            || property.starts_with("--of-cutout-")
            || property == "--of-vision-bypass"
            || property.starts_with("--of-beauty-")
    });
    if !has_vision_properties {
        return None;
    }
    let mut unknown_properties = std::collections::BTreeSet::new();
    for (property, _) in declarations {
        let is_vision_property = property.starts_with("--of-cutout")
            || property == "--of-vision-bypass"
            || property.starts_with("--of-beauty-");
        if is_vision_property
            && !qicut_openfilm_video_vision_property_is_known(property)
            && unknown_properties.insert(property.as_str())
        {
            qicut_css_warning(
                diagnostics,
                element,
                property,
                "unknown or unsupported OpenFilm video vision property",
            );
        }
    }
    if element.tag != "video" {
        qicut_css_warning(
            diagnostics,
            element,
            "--of-cutout",
            "OpenFilm video vision properties only apply to video elements",
        );
        return None;
    }

    let cutout = qicut_openfilm_video_vision_number(
        element,
        declarations,
        diagnostics,
        "--of-cutout",
        0.0,
        0.0,
        1.0,
    )
    .unwrap_or(0.0)
        >= 0.5;
    let bypass = qicut_openfilm_video_vision_number(
        element,
        declarations,
        diagnostics,
        "--of-vision-bypass",
        0.0,
        0.0,
        1.0,
    )
    .unwrap_or(0.0)
        >= 0.5;
    let mode = qicut_openfilm_video_vision_number(
        element,
        declarations,
        diagnostics,
        "--of-cutout-mode",
        1.0,
        0.0,
        4.0,
    )
    .unwrap_or(1.0)
    .round() as u8;

    if bypass || !cutout {
        return None;
    }
    if mode != 3 {
        let model = match mode {
            0 => QiCutVideoCutoutModel::PersonFast,
            1 => QiCutVideoCutoutModel::Portrait,
            2 => QiCutVideoCutoutModel::Subject,
            4 => QiCutVideoCutoutModel::VitMatte,
            _ => unreachable!("the parsed cutout mode is between zero and four"),
        };
        let edge = qicut_openfilm_video_vision_number(
            element,
            declarations,
            diagnostics,
            "--of-cutout-edge",
            0.25,
            0.0,
            1.0,
        )?;
        let shrink = qicut_openfilm_video_vision_number(
            element,
            declarations,
            diagnostics,
            "--of-cutout-shrink",
            0.0,
            -1.0,
            1.0,
        )?;
        qicut_css_warning(
            diagnostics,
            element,
            "--of-cutout-mode",
            "the local cutout model is preserved as a QiCut timeline effect and rendered through a source-range alpha proxy",
        );
        return Some(QiCutEffect::VideoCutout {
            model,
            edge,
            shrink,
            temporal_stability: 0.0,
        });
    }

    let color = qicut_page_css_value(declarations, "--of-cutout-color").unwrap_or("#00ff00");
    let Some(color) = qicut_parse_openfilm_hex_color(color) else {
        qicut_css_warning(
            diagnostics,
            element,
            "--of-cutout-color",
            "expected a 3, 6, or 8 digit hexadecimal color",
        );
        return None;
    };
    let tolerance = qicut_openfilm_video_vision_number(
        element,
        declarations,
        diagnostics,
        "--of-cutout-key-tolerance",
        0.25,
        0.0,
        1.0,
    )?;
    let softness = qicut_openfilm_video_vision_number(
        element,
        declarations,
        diagnostics,
        "--of-cutout-key-softness",
        0.15,
        0.0,
        1.0,
    )?;
    let edge = qicut_openfilm_video_vision_number(
        element,
        declarations,
        diagnostics,
        "--of-cutout-edge",
        0.25,
        0.0,
        1.0,
    )?;
    let shrink = qicut_openfilm_video_vision_number(
        element,
        declarations,
        diagnostics,
        "--of-cutout-shrink",
        0.0,
        -1.0,
        1.0,
    )?;
    let despill = qicut_openfilm_video_vision_number(
        element,
        declarations,
        diagnostics,
        "--of-cutout-despill",
        0.35,
        0.0,
        1.0,
    )?;
    qicut_css_warning(
        diagnostics,
        element,
        "--of-cutout-mode/--of-cutout-edge/--of-cutout-shrink/--of-cutout-despill",
        "the static OpenFilm mode-3 matte is rendered natively; FFmpeg's 8-bit RGBA intermediate can produce edge-coverage and foreground-color differences from OpenFilm's floating-point shader",
    );
    Some(QiCutEffect::ChromaKey {
        color,
        similarity: tolerance,
        blend: softness,
        algorithm: QiCutChromaKeyAlgorithm::OpenFilmRgb,
        edge,
        shrink,
        despill,
    })
}

pub(super) fn qicut_parse_openfilm_video_face_retouch(
    element: &QiCutOpenFilmElement,
    declarations: &[(String, String)],
    diagnostics: &mut Vec<QiCutDiagnostic>,
) -> Option<QiCutEffect> {
    let bypass = qicut_openfilm_video_vision_number(
        element,
        declarations,
        diagnostics,
        "--of-vision-bypass",
        0.0,
        0.0,
        1.0,
    )
    .unwrap_or(0.0)
        >= 0.5;
    if element.tag != "video" || bypass {
        return None;
    }
    let mut read = |name: &str, minimum: f64, default: f64| {
        qicut_openfilm_video_vision_number(
            element,
            declarations,
            diagnostics,
            &format!("--of-beauty-{name}"),
            default,
            minimum,
            1.0,
        )
        .unwrap_or(default)
    };
    let smooth = read("smooth", 0.0, 0.0);
    let light = read("light", 0.0, 0.0);
    let warm = read("warm", -1.0, 0.0);
    let rosy = read("rosy", 0.0, 0.0);
    let detail = read("detail", 0.0, 0.0);
    let even = read("even", 0.0, 0.0);
    let blemish = read("blemish", 0.0, 0.0);
    let highlights = read("highlights", 0.0, 0.0);
    let dark_circles = read("dark-circles", 0.0, 0.0);
    let eye_bright = read("eye-bright", 0.0, 0.0);
    let teeth = read("teeth", 0.0, 0.0);
    let slim = read("slim", 0.0, 0.0);
    let jaw = read("jaw", 0.0, 0.0);
    let chin = read("chin", -1.0, 0.0);
    let eyes = read("eyes", 0.0, 0.0);
    let nose = read("nose", 0.0, 0.0);
    let lip = read("lip", 0.0, 0.0);
    let blush = read("blush", 0.0, 0.0);
    let shadow = read("shadow", 0.0, 0.0);
    let quality = read("quality", 0.0, 0.0);
    let protect_glasses = read("protect-glasses", 0.0, 1.0);
    let lip_color = qicut_page_css_value(declarations, "--of-beauty-lip-color")
        .and_then(qicut_parse_openfilm_hex_color)
        .unwrap_or_else(|| "#A62138".to_owned());
    let blush_color = qicut_page_css_value(declarations, "--of-beauty-blush-color")
        .and_then(qicut_parse_openfilm_hex_color)
        .unwrap_or_else(|| "#C45970".to_owned());
    let shadow_color = qicut_page_css_value(declarations, "--of-beauty-shadow-color")
        .and_then(qicut_parse_openfilm_hex_color)
        .unwrap_or_else(|| "#72505B".to_owned());
    let texture_retention = qicut_openfilm_video_vision_number(
        element,
        declarations,
        diagnostics,
        "--of-beauty-texture",
        0.6,
        0.0,
        1.0,
    )
    .unwrap_or(0.6);
    let native_subset_active = [
        smooth,
        light,
        warm,
        rosy,
        detail,
        even,
        blemish,
        highlights,
        dark_circles,
        eye_bright,
        teeth,
        slim,
        jaw,
        chin,
        eyes,
        nose,
        lip,
        blush,
        shadow,
        quality,
    ]
    .into_iter()
    .any(|value| value.abs() > f64::EPSILON);
    let unsupported_color = [
        ("--of-beauty-lip-color", &lip_color),
        ("--of-beauty-blush-color", &blush_color),
        ("--of-beauty-shadow-color", &shadow_color),
    ]
    .into_iter()
    .any(|(property, parsed)| {
        qicut_page_css_value(declarations, property)
            .is_some_and(|value| qicut_parse_openfilm_hex_color(value).as_ref() != Some(parsed))
    });
    if unsupported_color {
        qicut_css_warning(
            diagnostics,
            element,
            "--of-beauty-*-color",
            "this makeup pigment is not a supported hexadecimal color; the native OpenFilm default was used",
        );
    }
    let native_subset_active = native_subset_active
        || (protect_glasses - 1.0).abs() > f64::EPSILON
        || !lip_color.eq_ignore_ascii_case("#A62138")
        || !blush_color.eq_ignore_ascii_case("#C45970")
        || !shadow_color.eq_ignore_ascii_case("#72505B");
    if !native_subset_active {
        return None;
    }
    Some(QiCutEffect::FaceRetouch {
        smooth,
        light,
        warm,
        rosy,
        detail,
        even,
        blemish,
        highlights,
        dark_circles,
        eye_bright,
        teeth,
        slim,
        jaw,
        chin,
        eyes,
        nose,
        lip,
        blush,
        shadow,
        quality,
        protect_glasses,
        lip_color,
        blush_color,
        shadow_color,
        texture_retention,
    })
}

fn qicut_parse_openfilm_hex_color(value: &str) -> Option<String> {
    let value = value.trim().strip_prefix('#').unwrap_or(value.trim());
    if !value.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    let value = match value.len() {
        3 => value
            .chars()
            .flat_map(|character| [character, character])
            .collect::<String>(),
        6 | 8 => value[..6].to_owned(),
        _ => return None,
    };
    Some(value.to_ascii_uppercase())
}
