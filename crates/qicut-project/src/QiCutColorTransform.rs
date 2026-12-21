//! Bounded conversion of supported OpenFilm CTF/CLF transforms into QiCut's cube storage.

use crate::{
    QiCutColorAdjust, QiCutColorWheel, QiCutColorWheels, QiCutEffect, QiCutHueCurves,
    qicut_effect_is_valid,
};
use qicut_color::{
    QICUT_GRADING_RGB_CURVE_MAX_CONTROL_POINTS, QiCutFixedFunctionTransform,
    QiCutGradingHueCurveStyle, QiCutGradingHueCurveTransform, QiCutGradingRgbCurveStyle,
    QiCutGradingRgbCurveTransform, QiCutGradingToneParameters, QiCutGradingToneStyle,
    QiCutGradingToneTransform, QiCutGradingToneZone, QiCutRgbCurve, qicut_compile_fixed_function,
    qicut_compile_grading_hue_curve, qicut_compile_grading_rgb_curve, qicut_compile_grading_tone,
};
use roxmltree::{Document, Node};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

const QICUT_CTF_LUT_MAX_BYTES: usize = 64 * 1024 * 1024;
const QICUT_CTF_LUT_MAX_EDGE: usize = 129;
const QICUT_CTF_LUT_BAKE_EDGE: usize = 65;
const QICUT_CTF_MAX_CHAIN_TABLE_VALUES: usize = 8_000_000;
const QICUT_CTF_MAX_BAKE_OPERATION_EVALUATIONS: usize = 100_000_000;
const QICUT_CTF_FLOAT_MIN: f64 = 1.175_494_350_822_287_5e-38;

/// Resolution used when a CTF/CLF chain must be sampled into QiCut's 3D LUT format.
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, JsonSchema, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum QiCutCtfLutBakeQuality {
    /// A 65-cubed table that balances import time, storage size, and transform fidelity.
    #[default]
    Balanced,
    /// A 129-cubed table for transforms where preserving gradients and saturated edges matters more.
    High,
}

impl QiCutCtfLutBakeQuality {
    pub const fn edge(self) -> usize {
        match self {
            Self::Balanced => QICUT_CTF_LUT_BAKE_EDGE,
            Self::High => QICUT_CTF_LUT_MAX_EDGE,
        }
    }
}

const QICUT_ACESCCT_GRADE_LUT_SIZE: usize = 4096;
const QICUT_ACESCCT_HUE_CURVE_CUBE_EDGE: usize = 33;

/// OpenFilm basic-grade stages compiled for a clip that already entered ACEScct.
/// Primary/tone remain channel-separable LUT1D stages; saturation stays an RGB matrix between them.
#[derive(Clone, Debug, PartialEq)]
pub struct QiCutColorAdjustAcescctLuts {
    pub primary_cube: Option<String>,
    pub saturation: f64,
    pub tone_cube: Option<String>,
}

/// Compile the seven OpenFilm basic controls using the same GradingPrimary/GradingTone parser
/// and operators used by imported CTF files. The renderer applies this only after an input
/// transform has produced ACEScct.
pub fn qicut_color_adjust_acescct_luts(
    adjust: &QiCutColorAdjust,
) -> Result<QiCutColorAdjustAcescctLuts, String> {
    let controls = [
        (adjust.temperature, -100.0, 100.0),
        (adjust.tint, -100.0, 100.0),
        (adjust.exposure, -4.0, 4.0),
        (adjust.contrast, -100.0, 100.0),
        (adjust.highlights, -100.0, 100.0),
        (adjust.shadows, -100.0, 100.0),
        (adjust.saturation, -100.0, 100.0),
    ];
    if controls.into_iter().any(|(value, minimum, maximum)| {
        !value.is_finite() || !(minimum..=maximum).contains(&value)
    }) {
        return Err(
            "OpenFilm basic color controls are outside QiCut's supported ranges".to_owned(),
        );
    }

    const PER_STOP: f64 = 1023.0 / 6.25 / 17.52;
    let warm = adjust.temperature / 100.0 * 0.4 * PER_STOP;
    let green = -adjust.tint / 100.0 * 0.3 * PER_STOP;
    let contrast = 2.0_f64.powf(adjust.contrast / 100.0 * 0.6);
    let primary_xml = if adjust.temperature != 0.0
        || adjust.tint != 0.0
        || adjust.exposure != 0.0
        || adjust.contrast != 0.0
    {
        let mut parameters = Vec::with_capacity(2);
        if warm != 0.0 || green != 0.0 || adjust.exposure != 0.0 {
            parameters.push(format!(
                "<Brightness rgb=\"{} {} {}\" master=\"{}\" />",
                qicut_color_adjust_xml_number(warm),
                qicut_color_adjust_xml_number(green),
                qicut_color_adjust_xml_number(-warm),
                qicut_color_adjust_xml_number(adjust.exposure * PER_STOP),
            ));
        }
        if adjust.contrast != 0.0 {
            parameters.push(format!(
                "<Contrast rgb=\"1 1 1\" master=\"{}\" />",
                qicut_color_adjust_xml_number(contrast),
            ));
        }
        Some(format!(
            "<GradingPrimary inBitDepth=\"32f\" outBitDepth=\"32f\" style=\"log\">{}</GradingPrimary>",
            parameters.join(""),
        ))
    } else {
        None
    };
    let primary_cube = primary_xml
        .map(|xml| {
            qicut_compile_color_grade_stage_lut(&xml, "QiCut OpenFilm Basic Primary ACEScct")
        })
        .transpose()?;

    let mut tone_zones = Vec::with_capacity(2);
    if adjust.shadows != 0.0 {
        tone_zones.push(format!(
            "<Shadows rgb=\"1 1 1\" master=\"{}\" start=\"0.5\" pivot=\"0\" />",
            qicut_color_adjust_xml_number((1.0 + adjust.shadows / 100.0 * 0.9).clamp(0.2, 1.8)),
        ));
    }
    if adjust.highlights != 0.0 {
        tone_zones.push(format!(
            "<Highlights rgb=\"1 1 1\" master=\"{}\" start=\"0.3\" pivot=\"1\" />",
            qicut_color_adjust_xml_number((1.0 + adjust.highlights / 100.0 * 0.9).clamp(0.2, 1.8)),
        ));
    }
    let tone_cube = if tone_zones.is_empty() {
        None
    } else {
        Some(qicut_compile_color_grade_stage_lut(
            &format!(
                "<GradingTone inBitDepth=\"32f\" outBitDepth=\"32f\" style=\"log\">{}</GradingTone>",
                tone_zones.join(""),
            ),
            "QiCut OpenFilm Basic Tone ACEScct",
        )?)
    };

    Ok(QiCutColorAdjustAcescctLuts {
        primary_cube,
        saturation: 1.0 + adjust.saturation / 100.0,
        tone_cube,
    })
}

/// Compile QiCut's editable RGB splines as an OpenFilm log-style CTF curve in an ACEScct domain.
pub fn qicut_rgb_curves_acescct_cube(
    master: &[[f64; 2]],
    red: &[[f64; 2]],
    green: &[[f64; 2]],
    blue: &[[f64; 2]],
) -> Result<String, String> {
    let effect = QiCutEffect::RgbCurves {
        master: master.to_vec(),
        red: red.to_vec(),
        green: green.to_vec(),
        blue: blue.to_vec(),
    };
    if !qicut_effect_is_valid(&effect) {
        return Err("OpenFilm RGB curves are outside QiCut's supported ranges".to_owned());
    }
    let channel_xml = |name: &str, points: &[[f64; 2]]| {
        let control_points = points
            .iter()
            .flat_map(|point| point.iter().copied())
            .map(qicut_color_adjust_xml_number)
            .collect::<Vec<_>>()
            .join(" ");
        let slopes = std::iter::repeat_n("0", points.len())
            .collect::<Vec<_>>()
            .join(" ");
        format!(
            "<{name}><ControlPoints>{control_points}</ControlPoints><Slopes>{slopes}</Slopes></{name}>"
        )
    };
    let operation_xml = format!(
        "<GradingRGBCurve inBitDepth=\"32f\" outBitDepth=\"32f\" style=\"log\">{}{}</GradingRGBCurve>",
        channel_xml("Master", master),
        [
            channel_xml("Red", red),
            channel_xml("Green", green),
            channel_xml("Blue", blue),
        ]
        .join(""),
    );
    qicut_compile_color_grade_stage_lut(&operation_xml, "QiCut OpenFilm RGB Curves ACEScct")
}
/// Compile an editable Hue spline as OpenFilm's log-style GradingHueCurve CTF in ACEScct.
pub fn qicut_hue_curves_acescct_cube(curves: &QiCutHueCurves) -> Result<String, String> {
    let effect = QiCutEffect::HueCurves {
        curves: Box::new(curves.clone()),
    };
    if !qicut_effect_is_valid(&effect) {
        return Err("OpenFilm Hue curves are outside QiCut's supported ranges".to_owned());
    }
    let channel_xml = |name: &str, points: &[[f64; 2]]| {
        let control_points = points
            .iter()
            .flat_map(|point| point.iter().copied())
            .map(qicut_color_adjust_xml_number)
            .collect::<Vec<_>>()
            .join(" ");
        let slopes = std::iter::repeat_n("0", points.len())
            .collect::<Vec<_>>()
            .join(" ");
        format!(
            "<{name}><ControlPoints>{control_points}</ControlPoints><Slopes>{slopes}</Slopes></{name}>"
        )
    };
    let channels = [
        ("HueHue", curves.hue_hue.as_slice()),
        ("HueSat", curves.hue_sat.as_slice()),
        ("HueLum", curves.hue_lum.as_slice()),
        ("LumSat", curves.lum_sat.as_slice()),
        ("SatSat", curves.sat_sat.as_slice()),
        ("LumLum", curves.lum_lum.as_slice()),
        ("SatLum", curves.sat_lum.as_slice()),
        ("HueFx", curves.hue_fx.as_slice()),
    ];
    let channels_xml = channels
        .iter()
        .map(|(name, points)| channel_xml(name, points))
        .collect::<Vec<_>>()
        .join("");
    let operation_xml = format!(
        "<GradingHueCurve inBitDepth=\"32f\" outBitDepth=\"32f\" style=\"log\">{channels_xml}</GradingHueCurve>"
    );
    let operation = qicut_parse_single_color_grade_operation(&operation_xml)?;

    let domain_min = -0.25_f64;
    let domain_max = 1.5_f64;
    let input_at = |index: usize| {
        domain_min
            + (domain_max - domain_min) * index as f64
                / (QICUT_ACESCCT_HUE_CURVE_CUBE_EDGE - 1) as f64
    };
    let mut cube = format!(
        "TITLE \"QiCut OpenFilm Hue Curves ACEScct\"\nLUT_3D_SIZE {QICUT_ACESCCT_HUE_CURVE_CUBE_EDGE}\nDOMAIN_MIN {domain_min} {domain_min} {domain_min}\nDOMAIN_MAX {domain_max} {domain_max} {domain_max}\n"
    );
    for blue_index in 0..QICUT_ACESCCT_HUE_CURVE_CUBE_EDGE {
        for green_index in 0..QICUT_ACESCCT_HUE_CURVE_CUBE_EDGE {
            for red_index in 0..QICUT_ACESCCT_HUE_CURVE_CUBE_EDGE {
                let mut color = [
                    input_at(red_index),
                    input_at(green_index),
                    input_at(blue_index),
                ];
                operation.apply(&mut color);
                if color
                    .iter()
                    .any(|value| !value.is_finite() || value.abs() > 1_000_000.0)
                {
                    return Err("OpenFilm Hue curve LUT contains an out-of-range sample".to_owned());
                }
                cube.push_str(&format!(
                    "{:.9} {:.9} {:.9}\n",
                    color[0], color[1], color[2]
                ));
            }
        }
    }
    Ok(cube)
}

fn qicut_parse_single_color_grade_operation(
    operation_xml: &str,
) -> Result<QiCutColorTransformOp, String> {
    let source = format!("<ProcessList version=\"2.5\">{operation_xml}</ProcessList>");
    let document = Document::parse(&source)
        .map_err(|error| format!("Unable to compile OpenFilm color-grade stage: {error}"))?;
    let root = document.root_element();
    let version = qicut_parse_ctf_version(root, "ctf")?;
    let nodes = qicut_transform_nodes(root, "CTF")?;
    let mut operations = qicut_parse_supported_transform_operations(&nodes, version, "CTF")?;
    if operations.len() != 1 {
        return Err("OpenFilm color-grade stage must contain exactly one operation".to_owned());
    }
    Ok(operations.remove(0))
}
fn qicut_compile_color_grade_stage_lut(operation_xml: &str, title: &str) -> Result<String, String> {
    let operation = qicut_parse_single_color_grade_operation(operation_xml)?;
    // FFmpeg's lut1d scales normalized input channels by the domain width but does not subtract
    // DOMAIN_MIN. Keep this display LUT on the 0..1 range that the renderer's RGBA/GBR frames
    // actually carry, so an extended ACEScct domain is not indexed from the wrong origin.
    let domain_min = 0.0_f64;
    let domain_max = 1.0_f64;
    let mut cube = format!(
        "TITLE \"{title}\"\nLUT_1D_SIZE {QICUT_ACESCCT_GRADE_LUT_SIZE}\nDOMAIN_MIN {domain_min} {domain_min} {domain_min}\nDOMAIN_MAX {domain_max} {domain_max} {domain_max}\n"
    );
    for index in 0..QICUT_ACESCCT_GRADE_LUT_SIZE {
        let input = domain_min
            + (domain_max - domain_min) * index as f64 / (QICUT_ACESCCT_GRADE_LUT_SIZE - 1) as f64;
        let mut color = [input; 3];
        operation.apply(&mut color);
        if color
            .iter()
            .any(|value| !value.is_finite() || value.abs() > 1_000_000.0)
        {
            return Err("OpenFilm color-grade LUT contains an out-of-range sample".to_owned());
        }
        cube.push_str(&format!(
            "{:.9} {:.9} {:.9}\n",
            color[0], color[1], color[2]
        ));
    }
    Ok(cube)
}

fn qicut_color_adjust_xml_number(value: f64) -> String {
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

/// OpenFilm's working domain for one file in an ordered color-transform chain.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum QiCutColorTransformChainRole {
    Input,
    Layer,
    Output,
    Screen,
}

/// The target that determines how OpenFilm applies the ordered transform chain.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum QiCutColorTransformChainTarget {
    Video,
    ScreenPicture,
}

/// One ordered LUT source and the role OpenFilm assigns to its filename.
#[derive(Clone, Copy, Debug)]
pub struct QiCutColorTransformChainEntry<'a> {
    pub input: &'a str,
    pub source_format: &'a str,
    pub role: QiCutColorTransformChainRole,
}

/// Convert a CTF/CLF transform into QiCut's managed Iridas `.cube` representation.
///
/// Direct tetrahedral LUT3D tables retain their edge size. Supported transform chains and
/// trilinear tables are sampled into a 65-edge tetrahedral LUT for the shared renderer.
pub fn qicut_convert_ctf_lut_to_cube(input: &str, source_format: &str) -> Result<String, String> {
    qicut_convert_ctf_lut_to_cube_with_quality(
        input,
        source_format,
        QiCutCtfLutBakeQuality::Balanced,
    )
}

/// Convert a CTF/CLF transform using the requested sampled-cube resolution.
///
/// A direct tetrahedral LUT3D operation retains its original table size for either quality.
pub fn qicut_convert_ctf_lut_to_cube_with_quality(
    input: &str,
    source_format: &str,
    quality: QiCutCtfLutBakeQuality,
) -> Result<String, String> {
    if input.len() > QICUT_CTF_LUT_MAX_BYTES {
        return Err(format!(
            "CTF/CLF LUT exceeds the {} byte limit",
            QICUT_CTF_LUT_MAX_BYTES
        ));
    }

    let format = source_format.to_ascii_lowercase();
    if format != "ctf" && format != "clf" {
        return Err("Color transform format must be .ctf or .clf".to_owned());
    }

    let document =
        Document::parse(input).map_err(|error| format!("Invalid {format} XML: {error}"))?;
    let root = document.root_element();
    if !root.tag_name().name().eq_ignore_ascii_case("ProcessList") {
        return Err(format!(
            "{format} root element must be <ProcessList>, found <{}>",
            root.tag_name().name()
        ));
    }

    let mut operations = Vec::new();
    for child in root.children() {
        if child.is_text() && !child.text().unwrap_or_default().trim().is_empty() {
            return Err(
                "ProcessList contains unexpected text outside transform elements".to_owned(),
            );
        }
        if !child.is_element() {
            continue;
        }

        let name = child.tag_name().name();
        if qicut_is_metadata_element(name) {
            continue;
        }
        operations.push(child);
    }

    if operations.is_empty() {
        return Err(format!("{format} contains no color transform operations"));
    }
    let version = qicut_parse_ctf_version(root, &format)?;
    if operations.len() != 1
        || !operations[0]
            .tag_name()
            .name()
            .eq_ignore_ascii_case("LUT3D")
    {
        return qicut_bake_supported_transform_chain(&operations, version, &format, quality.edge());
    }

    // Keep direct trilinear and tetrahedral LUT3D tables in their original resolution and
    // sampling mode. Chained transforms are sampled into the requested tetrahedral cube.
    let lut3d = operations[0];
    qicut_validate_lut_attributes(lut3d)?;

    let input_depth = qicut_attribute(lut3d, "inBitDepth")
        .ok_or_else(|| "LUT3D requires inBitDepth".to_owned())?;
    let output_depth = qicut_attribute(lut3d, "outBitDepth")
        .ok_or_else(|| "LUT3D requires outBitDepth".to_owned())?;
    qicut_parse_bit_depth(input_depth)
        .ok_or_else(|| format!("LUT3D has unsupported inBitDepth '{input_depth}'"))?;
    let output_maximum = qicut_parse_bit_depth(output_depth)
        .ok_or_else(|| format!("LUT3D has unsupported outBitDepth '{output_depth}'"))?;

    let interpolation = qicut_attribute(lut3d, "interpolation").unwrap_or("trilinear");
    if !interpolation.eq_ignore_ascii_case("tetrahedral")
        && !interpolation.eq_ignore_ascii_case("trilinear")
    {
        return Err(format!(
            "LUT3D interpolation must be tetrahedral or trilinear (found '{interpolation}')"
        ));
    }

    let mut array = None;
    for child in lut3d.children() {
        if child.is_text() && !child.text().unwrap_or_default().trim().is_empty() {
            return Err("LUT3D contains unexpected text outside its Array".to_owned());
        }
        if !child.is_element() {
            continue;
        }
        let name = child.tag_name().name();
        if qicut_is_metadata_element(name) {
            continue;
        }
        if !name.eq_ignore_ascii_case("Array") {
            return Err(format!("Unsupported <{name}> inside LUT3D"));
        }
        if array.replace(child).is_some() {
            return Err("LUT3D must contain exactly one Array".to_owned());
        }
    }
    let array = array.ok_or_else(|| "LUT3D is missing its Array".to_owned())?;
    qicut_validate_array_attributes(array)?;

    let dimensions = qicut_parse_numbers(
        qicut_attribute(array, "dim").ok_or_else(|| "Array requires a dim attribute".to_owned())?,
        "Array dim",
    )?;
    if dimensions.len() != 4
        || dimensions[0] < 2.0
        || dimensions[0] > QICUT_CTF_LUT_MAX_EDGE as f64
        || dimensions.iter().any(|dimension| !dimension.is_finite())
    {
        return Err(format!(
            "LUT3D Array dim must be N N N 3 with N from 2 to {QICUT_CTF_LUT_MAX_EDGE}"
        ));
    }
    let edge = dimensions[0] as usize;
    if dimensions != [edge as f64, edge as f64, edge as f64, 3.0] {
        return Err("LUT3D Array dim must be N N N 3".to_owned());
    }

    let mut array_text = String::new();
    for child in array.children() {
        if child.is_text() {
            array_text.push_str(child.text().unwrap_or_default());
        } else if child.is_element() {
            return Err("LUT3D Array cannot contain nested elements".to_owned());
        }
    }
    let values = qicut_parse_numbers(&array_text, "LUT3D Array")?;
    let expected_values = edge.pow(3) * 3;
    if values.len() != expected_values {
        return Err(format!(
            "LUT3D Array declares {expected_values} values but contains {}",
            values.len()
        ));
    }

    let mut normalized_values = Vec::with_capacity(values.len());
    for (index, value) in values.into_iter().enumerate() {
        if !value.is_finite() || value.abs() > 1_000_000.0 {
            return Err(format!(
                "LUT3D Array value {} is non-finite or outside the supported range",
                index + 1
            ));
        }
        let value = (value / output_maximum) as f32;
        if !value.is_finite() {
            return Err(format!(
                "LUT3D Array value {} exceeds QiCut's float range",
                index + 1
            ));
        }
        normalized_values.push(value);
    }

    // CLF/CTF arrays are blue-fastest; .cube entries are red-fastest. Convert the table once
    // at import time so preview and export can keep using the same immutable managed LUT.
    let mut cube = format!("LUT_3D_SIZE {edge}\n");
    for blue in 0..edge {
        for green in 0..edge {
            for red in 0..edge {
                let source_index = ((red * edge * edge) + (green * edge) + blue) * 3;
                cube.push_str(&format!(
                    "{} {} {}\n",
                    normalized_values[source_index],
                    normalized_values[source_index + 1],
                    normalized_values[source_index + 2]
                ));
            }
        }
    }
    Ok(cube)
}

/// Return the sampling mode for a direct CTF/CLF LUT3D that can be retained without baking.
/// Composed transforms are sampled into a tetrahedral QiCut cube.
pub fn qicut_ctf_direct_lut3d_interpolation(
    input: &str,
    source_format: &str,
) -> Result<crate::QiCutLutInterpolation, String> {
    if input.len() > QICUT_CTF_LUT_MAX_BYTES {
        return Err(format!(
            "CTF/CLF LUT exceeds the {} byte limit",
            QICUT_CTF_LUT_MAX_BYTES
        ));
    }
    let format = source_format.to_ascii_lowercase();
    if format != "ctf" && format != "clf" {
        return Err("Color transform format must be .ctf or .clf".to_owned());
    }
    let document =
        Document::parse(input).map_err(|error| format!("Invalid {format} XML: {error}"))?;
    let root = document.root_element();
    if !root.tag_name().name().eq_ignore_ascii_case("ProcessList") {
        return Err(format!(
            "{format} root element must be <ProcessList>, found <{}>",
            root.tag_name().name()
        ));
    }
    let operations = root
        .children()
        .filter(|child| child.is_element() && !qicut_is_metadata_element(child.tag_name().name()))
        .collect::<Vec<_>>();
    if operations.len() != 1
        || !operations[0]
            .tag_name()
            .name()
            .eq_ignore_ascii_case("LUT3D")
    {
        return Ok(crate::QiCutLutInterpolation::Tetrahedral);
    }
    match qicut_attribute(operations[0], "interpolation").unwrap_or("trilinear") {
        value if value.eq_ignore_ascii_case("trilinear") => {
            Ok(crate::QiCutLutInterpolation::Trilinear)
        }
        value if value.eq_ignore_ascii_case("tetrahedral") => {
            Ok(crate::QiCutLutInterpolation::Tetrahedral)
        }
        value => Err(format!("Unknown LUT3D interpolation '{value}'")),
    }
}

/// Editable color state recovered from a supported OpenFilm shot CTF.
#[derive(Clone, Debug, Default, Serialize, Deserialize, JsonSchema, PartialEq)]
#[serde(default)]
pub struct QiCutClipColorGrade {
    pub color_adjust: QiCutColorAdjust,
    pub color_wheels: QiCutColorWheels,
    pub color_effects: Vec<QiCutEffect>,
}

/// A project-owned color grade that can be referenced by multiple clips.
///
/// Clips retain only ordered IDs, so editing this value updates every attached shot.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct QiCutColorGradeLayer {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub grade: QiCutClipColorGrade,
}

fn qicut_validate_native_wheel_zone(wheel: QiCutColorWheel, zone: usize) -> Result<(), String> {
    let (minimum, maximum) = if zone == 1 { (0.1, 1.9) } else { (0.2, 1.8) };
    if [wheel.red, wheel.green, wheel.blue, wheel.master]
        .into_iter()
        .any(|value| !value.is_finite() || !(minimum..=maximum).contains(&value))
    {
        return Err("OpenFilm shot CTF color-wheel values are outside QiCut's ranges".to_owned());
    }
    Ok(())
}

fn qicut_parse_openfilm_curve_points(
    node: Node<'_, '_>,
    operation: &str,
) -> Result<Vec<[f64; 2]>, String> {
    let curve = qicut_parse_grading_curve_channel(node, operation)?;
    if curve.slopes.iter().any(|slope| *slope != 0.0) {
        return Err(format!(
            "OpenFilm shot CTF {operation} uses explicit slopes that QiCut cannot edit"
        ));
    }
    Ok(curve.points)
}

fn qicut_parse_openfilm_rgb_curve_effect(
    node: Node<'_, '_>,
) -> Result<Option<QiCutEffect>, String> {
    qicut_validate_operation_attributes(
        node,
        &["inBitDepth", "outBitDepth", "style", "id", "name"],
    )?;
    if qicut_attribute(node, "name") != Some("curves")
        || qicut_attribute(node, "inBitDepth") != Some("32f")
        || qicut_attribute(node, "outBitDepth") != Some("32f")
        || qicut_attribute(node, "style") != Some("log")
    {
        return Err(
            "OpenFilm shot CTF RGB curves use an unsupported name, style, or bit depth".to_owned(),
        );
    }

    let identity = || vec![[0.0, 0.0], [0.5, 0.5], [1.0, 1.0]];
    let mut curves = [identity(), identity(), identity(), identity()];
    let mut seen = [false; 4];
    for channel in node.children() {
        if channel.is_text() && !channel.text().unwrap_or_default().trim().is_empty() {
            return Err(
                "OpenFilm shot CTF RGB curves contain text outside channel elements".to_owned(),
            );
        }
        if !channel.is_element() {
            continue;
        }
        let name = channel.tag_name().name();
        if qicut_is_metadata_element(name) {
            continue;
        }
        let index = match name.to_ascii_lowercase().as_str() {
            "master" => 0,
            "red" => 1,
            "green" => 2,
            "blue" => 3,
            _ => {
                return Err(format!(
                    "OpenFilm shot CTF RGB curves contain unsupported <{name}>"
                ));
            }
        };
        if std::mem::replace(&mut seen[index], true) {
            return Err(format!("OpenFilm shot CTF RGB curves repeat <{name}>"));
        }
        curves[index] = qicut_parse_openfilm_curve_points(channel, "RGB curve")?;
    }

    let effect = QiCutEffect::RgbCurves {
        master: std::mem::take(&mut curves[0]),
        red: std::mem::take(&mut curves[1]),
        green: std::mem::take(&mut curves[2]),
        blue: std::mem::take(&mut curves[3]),
    };
    if !qicut_effect_is_valid(&effect) {
        return Err("OpenFilm shot CTF RGB curves exceed QiCut's editable ranges".to_owned());
    }
    Ok((effect != QiCutEffect::qicut_identity_rgb_curves()).then_some(effect))
}

fn qicut_parse_openfilm_hue_curve_effect(
    node: Node<'_, '_>,
) -> Result<Option<QiCutEffect>, String> {
    qicut_validate_operation_attributes(
        node,
        &["inBitDepth", "outBitDepth", "style", "id", "name"],
    )?;
    if qicut_attribute(node, "name") != Some("hue-curves")
        || qicut_attribute(node, "inBitDepth") != Some("32f")
        || qicut_attribute(node, "outBitDepth") != Some("32f")
        || qicut_attribute(node, "style") != Some("log")
    {
        return Err(
            "OpenFilm shot CTF hue curves use an unsupported name, style, or bit depth".to_owned(),
        );
    }

    let mut curves = QiCutHueCurves::default();
    let mut seen = [false; 8];
    for channel in node.children() {
        if channel.is_text() && !channel.text().unwrap_or_default().trim().is_empty() {
            return Err(
                "OpenFilm shot CTF hue curves contain text outside channel elements".to_owned(),
            );
        }
        if !channel.is_element() {
            continue;
        }
        let name = channel.tag_name().name();
        if qicut_is_metadata_element(name) {
            continue;
        }
        let index = match name.to_ascii_lowercase().as_str() {
            "huehue" => 0,
            "huesat" => 1,
            "huelum" => 2,
            "lumsat" => 3,
            "satsat" => 4,
            "lumlum" => 5,
            "satlum" => 6,
            "huefx" => 7,
            _ => {
                return Err(format!(
                    "OpenFilm shot CTF hue curves contain unsupported <{name}>"
                ));
            }
        };
        if std::mem::replace(&mut seen[index], true) {
            return Err(format!("OpenFilm shot CTF hue curves repeat <{name}>"));
        }
        let points = qicut_parse_openfilm_curve_points(channel, "hue curve")?;
        match index {
            0 => curves.hue_hue = points,
            1 => curves.hue_sat = points,
            2 => curves.hue_lum = points,
            3 => curves.lum_sat = points,
            4 => curves.sat_sat = points,
            5 => curves.lum_lum = points,
            6 => curves.sat_lum = points,
            7 => curves.hue_fx = points,
            _ => unreachable!("hue curve channel was validated above"),
        }
    }

    let effect = QiCutEffect::HueCurves {
        curves: Box::new(curves.clone()),
    };
    if !qicut_effect_is_valid(&effect) {
        return Err("OpenFilm shot CTF hue curves exceed QiCut's editable ranges".to_owned());
    }
    Ok((curves != QiCutHueCurves::default()).then_some(effect))
}

/// Read a bounded OpenFilm shot CTF subset into editable clip-grade values.
/// Unrecognized transforms continue through the regular LUT importer.
pub fn qicut_parse_openfilm_clip_color_grade_ctf(
    input: &str,
) -> Result<Option<QiCutClipColorGrade>, String> {
    const MAX_BYTES: usize = 64 * 1024;
    if input.len() > MAX_BYTES {
        return Err(format!("QiCut shot CTF exceeds the {MAX_BYTES} byte limit"));
    }
    let document = Document::parse(input).map_err(|error| format!("Invalid CTF XML: {error}"))?;
    let root = document.root_element();
    let marker = qicut_attribute(root, "id");
    let qicut_v2_marker = marker == Some("qicut-clip-color-grade");
    if !root.tag_name().name().eq_ignore_ascii_case("ProcessList")
        || (marker != Some("qicut-basic-adjustment")
            && !qicut_v2_marker
            && !root.children().any(|child| {
                child.is_element()
                    && ((child
                        .tag_name()
                        .name()
                        .eq_ignore_ascii_case("GradingPrimary")
                        && qicut_attribute(child, "name") == Some("adjust"))
                        || (child.tag_name().name().eq_ignore_ascii_case("GradingTone")
                            && qicut_attribute(child, "name") == Some("adjust-tone"))
                        || (child
                            .tag_name()
                            .name()
                            .eq_ignore_ascii_case("GradingRGBCurve")
                            && qicut_attribute(child, "name") == Some("curves"))
                        || (child
                            .tag_name()
                            .name()
                            .eq_ignore_ascii_case("GradingHueCurve")
                            && qicut_attribute(child, "name") == Some("hue-curves")))
            }))
    {
        return Ok(None);
    }
    let legacy_marker = marker == Some("qicut-basic-adjustment");
    let description_values = root
        .children()
        .filter(|child| {
            child.is_element() && child.tag_name().name().eq_ignore_ascii_case("Description")
        })
        .map(|child| child.text().unwrap_or_default().trim())
        .collect::<Vec<_>>();
    if description_values.len() > 1 {
        return Err("QiCut shot CTF contains duplicate descriptions".to_owned());
    }
    let wheels_are_marked = if qicut_v2_marker {
        match description_values.as_slice() {
            ["QiCut clip color grade v2; wheels=true"] => true,
            ["QiCut clip color grade v2; wheels=false"] => false,
            _ => {
                return Err("QiCut shot CTF has an unsupported color-grade marker".to_owned());
            }
        }
    } else {
        false
    };
    qicut_validate_operation_attributes(root, &["version", "id"])?;

    let mut adjust = QiCutColorAdjust::default();
    let mut color_wheels = QiCutColorWheels::default();
    let mut has_primary = false;
    let mut has_legacy_tone = false;
    let mut has_basic_tone = false;
    let mut has_wheel_tone = false;
    let mut has_native_openfilm_tone = false;
    let mut has_native_rgb_curve = false;
    let mut has_native_hue_curve = false;
    let mut has_native_color_curve = false;
    let mut color_effects = Vec::new();
    let mut native_tone_zones = [None; 3];
    let mut native_wheel_signature = false;
    for child in root.children() {
        if child.is_text() && !child.text().unwrap_or_default().trim().is_empty() {
            return Err("QiCut shot CTF contains text outside transform elements".to_owned());
        }
        if !child.is_element() {
            continue;
        }
        let operation = child;
        let name = operation.tag_name().name();
        if qicut_is_metadata_element(name) {
            continue;
        }
        match name.to_ascii_lowercase().as_str() {
            "gradingprimary" => {
                if has_native_color_curve {
                    return Err(
                        "OpenFilm shot CTF primary controls appear after color curves".to_owned(),
                    );
                }
                if has_primary || qicut_attribute(operation, "name") != Some("adjust") {
                    return Err(
                        "QiCut shot CTF has a duplicate or unexpected GradingPrimary".to_owned(),
                    );
                }
                has_primary = true;
                let QiCutColorTransformOp::GradingPrimary(primary) =
                    qicut_parse_grading_primary(operation)?
                else {
                    unreachable!("GradingPrimary parser returned another operation")
                };
                if !matches!(primary.style, QiCutGradingPrimaryStyle::Log)
                    || primary.inverse
                    || primary.gamma != [1.0; 4]
                    || primary.offset != [0.0; 4]
                    || primary.exposure != [0.0; 4]
                    || primary.lift != [0.0; 4]
                    || primary.gain != [1.0; 4]
                    || primary.pivot != -0.2
                    || primary.pivot_black != 0.0
                    || primary.pivot_white != 1.0
                    || primary.clamp_black != f32::MIN as f64
                    || primary.clamp_white != f32::MAX as f64
                    || primary.contrast[..3].iter().any(|value| *value != 1.0)
                {
                    return Err("QiCut shot CTF contains unsupported primary controls".to_owned());
                }
                let [red, green, blue, master] = primary.brightness;
                let common = (red + blue) / 2.0;
                if (red + blue).abs() > 0.000_01 {
                    return Err("QiCut shot CTF contains unsupported channel brightness".to_owned());
                }
                const PER_STOP: f64 = 1023.0 / 6.25 / 17.52;
                adjust.temperature = (red - blue) / 2.0 / (0.4 * PER_STOP) * 100.0;
                adjust.tint = (common - green) / (0.3 * PER_STOP) * 100.0;
                adjust.exposure = (master + common) / PER_STOP;
                if primary.contrast[3] <= 0.0 {
                    return Err("QiCut shot CTF contrast must be positive".to_owned());
                }
                adjust.contrast = primary.contrast[3].log2() / 0.6 * 100.0;
                adjust.saturation = (primary.saturation - 1.0) * 100.0;
            }
            "gradingtone" => {
                if has_native_color_curve {
                    return Err(
                        "OpenFilm shot CTF tone controls appear after color curves".to_owned()
                    );
                }
                let operation_name = qicut_attribute(operation, "name");
                let tone_kind = match (legacy_marker, operation_name) {
                    (true, Some("adjust-tone")) if !has_legacy_tone => {
                        has_legacy_tone = true;
                        "basic"
                    }
                    (false, Some("qicut-basic-adjustment-tone"))
                        if wheels_are_marked && !has_basic_tone =>
                    {
                        has_basic_tone = true;
                        "basic"
                    }
                    (false, Some("qicut-basic-adjustment-tone")) => {
                        return Err("QiCut shot CTF basic tone appears more than once".to_owned());
                    }
                    (false, Some("adjust-tone")) if wheels_are_marked && !has_wheel_tone => {
                        has_wheel_tone = true;
                        "wheels"
                    }
                    (false, Some("adjust-tone"))
                        if qicut_v2_marker && !wheels_are_marked && !has_basic_tone =>
                    {
                        has_basic_tone = true;
                        "basic"
                    }
                    (false, Some("adjust-tone"))
                        if !qicut_v2_marker && !has_native_openfilm_tone =>
                    {
                        has_native_openfilm_tone = true;
                        "openfilm"
                    }
                    _ => {
                        return Err(
                            "QiCut shot CTF has a duplicate or unexpected GradingTone".to_owned()
                        );
                    }
                };
                if qicut_attribute(operation, "style") != Some("log") {
                    return Err("QiCut shot CTF uses an unsupported GradingTone style".to_owned());
                }
                if legacy_marker || tone_kind == "openfilm" {
                    qicut_validate_operation_attributes(
                        operation,
                        &["inBitDepth", "outBitDepth", "style", "id", "name"],
                    )?;
                    if qicut_attribute(operation, "inBitDepth") != Some("32f")
                        || qicut_attribute(operation, "outBitDepth") != Some("32f")
                    {
                        return Err("QiCut shot CTF tone bit depth is unsupported".to_owned());
                    }
                    if operation.children().any(|child| {
                        child.is_text() && !child.text().unwrap_or_default().trim().is_empty()
                    }) {
                        return Err(
                            "QiCut shot CTF tone contains text outside its zones".to_owned()
                        );
                    }
                } else {
                    let _ = qicut_parse_grading_tone(operation)?;
                }
                let mut seen_zones = [false; 3];
                let mut parsed_zone_count = 0;
                for zone in operation.children().filter(Node::is_element) {
                    let zone_name = zone.tag_name().name().to_ascii_lowercase();
                    if qicut_is_metadata_element(&zone_name) {
                        continue;
                    }
                    let zone_index = match zone_name.as_str() {
                        "shadows" => 0,
                        "midtones" if tone_kind != "basic" => 1,
                        "highlights" => 2,
                        _ => {
                            return Err("QiCut shot CTF contains unsupported tone zones".to_owned());
                        }
                    };
                    if std::mem::replace(&mut seen_zones[zone_index], true) {
                        return Err(format!(
                            "QiCut shot CTF contains a duplicate {} tone zone",
                            zone_name
                        ));
                    }
                    parsed_zone_count += 1;
                    let (start_attribute, pivot_attribute, expected_start, expected_pivot) =
                        match zone_name.as_str() {
                            "shadows" => ("start", "pivot", 0.5, 0.0),
                            "highlights" => ("start", "pivot", 0.3, 1.0),
                            "midtones" if tone_kind != "basic" => ("center", "width", 0.4, 0.6),
                            _ => unreachable!("tone zone was validated above"),
                        };
                    let name = match zone_name.as_str() {
                        "shadows" => "Shadows",
                        "midtones" => "Midtones",
                        _ => "Highlights",
                    };
                    qicut_validate_operation_attributes(
                        zone,
                        &["rgb", "master", start_attribute, pivot_attribute],
                    )?;
                    if zone.children().any(|child| {
                        child.is_element()
                            || (child.is_text()
                                && !child.text().unwrap_or_default().trim().is_empty())
                    }) {
                        return Err(format!("QiCut shot CTF {name} zone contains nested data"));
                    }
                    let rgb = qicut_parse_numbers(
                        qicut_attribute(zone, "rgb")
                            .ok_or_else(|| format!("{name} requires rgb"))?,
                        "QiCut shot CTF tone rgb",
                    )?;
                    let expected_start =
                        qicut_finite_f32(expected_start, "QiCut expected tone start")?;
                    let expected_pivot =
                        qicut_finite_f32(expected_pivot, "QiCut expected tone pivot")?;
                    if qicut_parse_finite_f32_attribute(zone, start_attribute)? != expected_start
                        || qicut_parse_finite_f32_attribute(zone, pivot_attribute)?
                            != expected_pivot
                    {
                        return Err(format!(
                            "QiCut shot CTF {name} uses unsupported tone parameters"
                        ));
                    }
                    let master = qicut_parse_finite_f32_attribute(zone, "master")?;
                    if tone_kind == "openfilm" {
                        let [red, green, blue]: [f64; 3] = rgb.try_into().map_err(|_| {
                            format!("OpenFilm shot CTF {name} requires three RGB values")
                        })?;
                        let red = qicut_finite_f32(red, "OpenFilm shot CTF red")?;
                        let green = qicut_finite_f32(green, "OpenFilm shot CTF green")?;
                        let blue = qicut_finite_f32(blue, "OpenFilm shot CTF blue")?;
                        native_tone_zones[zone_index] = Some(QiCutColorWheel {
                            red,
                            green,
                            blue,
                            master,
                        });
                        native_wheel_signature |=
                            zone_name == "midtones" || [red, green, blue] != [1.0, 1.0, 1.0];
                    } else if tone_kind == "basic" {
                        if rgb != [1.0, 1.0, 1.0] || zone_name == "midtones" {
                            return Err("QiCut shot CTF basic tone has unsupported channel values"
                                .to_owned());
                        }
                        if legacy_marker && !(0.1..=1.9).contains(&master) {
                            return Err("QiCut legacy shot CTF tone master is outside [0.1, 1.9]"
                                .to_owned());
                        }
                        if zone_name == "shadows" {
                            adjust.shadows = (master - 1.0) / 0.9 * 100.0;
                        } else {
                            adjust.highlights = (master - 1.0) / 0.9 * 100.0;
                        }
                    } else {
                        let [red, green, blue]: [f64; 3] = rgb.try_into().map_err(|_| {
                            format!("QiCut shot CTF {name} requires three RGB values")
                        })?;
                        let wheel = QiCutColorWheel {
                            red,
                            green,
                            blue,
                            master,
                        };
                        match zone_name.as_str() {
                            "shadows" => color_wheels.shadows = wheel,
                            "midtones" => color_wheels.midtones = wheel,
                            "highlights" => color_wheels.highlights = wheel,
                            _ => unreachable!("unsupported wheel zone was rejected above"),
                        }
                    }
                }
                if parsed_zone_count == 0 {
                    return Err("QiCut shot CTF tone contains no zones".to_owned());
                }
                if tone_kind == "openfilm" {
                    if native_wheel_signature {
                        if let Some(wheel) = native_tone_zones[0] {
                            qicut_validate_native_wheel_zone(wheel, 0)?;
                            color_wheels.shadows = wheel;
                        }
                        if let Some(wheel) = native_tone_zones[1] {
                            qicut_validate_native_wheel_zone(wheel, 1)?;
                            color_wheels.midtones = wheel;
                        }
                        if let Some(wheel) = native_tone_zones[2] {
                            qicut_validate_native_wheel_zone(wheel, 2)?;
                            color_wheels.highlights = wheel;
                        }
                    } else {
                        for (zone_index, target) in
                            [(0, &mut adjust.shadows), (2, &mut adjust.highlights)]
                        {
                            if let Some(wheel) = native_tone_zones[zone_index] {
                                if [wheel.red, wheel.green, wheel.blue] != [1.0; 3]
                                    || !(0.2..=1.8).contains(&wheel.master)
                                {
                                    return Err(
                                        "OpenFilm shot CTF basic tone values are outside [0.2, 1.8]"
                                            .to_owned(),
                                    );
                                }
                                *target = (wheel.master - 1.0) / 0.9 * 100.0;
                            }
                        }
                    }
                }
            }
            "gradingrgbcurve" => {
                has_native_rgb_curve = true;
                has_native_color_curve = true;
                if let Some(effect) = qicut_parse_openfilm_rgb_curve_effect(operation)? {
                    color_effects.push(effect);
                }
            }
            "gradinghuecurve" => {
                has_native_hue_curve = true;
                has_native_color_curve = true;
                if let Some(effect) = qicut_parse_openfilm_hue_curve_effect(operation)? {
                    color_effects.push(effect);
                }
            }
            _ => return Err(format!("QiCut shot CTF contains unsupported <{name}>")),
        }
    }
    if qicut_v2_marker && wheels_are_marked != has_wheel_tone {
        return Err("QiCut shot CTF wheel marker does not match its operations".to_owned());
    }
    if !has_primary
        && !has_legacy_tone
        && !has_basic_tone
        && !has_wheel_tone
        && !has_native_openfilm_tone
        && !has_native_rgb_curve
        && !has_native_hue_curve
    {
        return Err("QiCut shot CTF contains no adjustment operations".to_owned());
    }
    let ranges = [
        (&mut adjust.temperature, -100.0, 100.0),
        (&mut adjust.tint, -100.0, 100.0),
        (&mut adjust.exposure, -4.0, 4.0),
        (&mut adjust.contrast, -100.0, 100.0),
        (&mut adjust.highlights, -100.0, 100.0),
        (&mut adjust.shadows, -100.0, 100.0),
        (&mut adjust.saturation, -100.0, 100.0),
    ];
    if ranges.iter().any(|(value, minimum, maximum)| {
        !value.is_finite() || **value < *minimum - 0.01 || **value > *maximum + 0.01
    }) {
        return Err("QiCut shot CTF values are outside QiCut's slider ranges".to_owned());
    }
    for (value, minimum, maximum) in ranges {
        *value = value.clamp(minimum, maximum);
    }
    Ok(Some(QiCutClipColorGrade {
        color_adjust: adjust,
        color_wheels,
        color_effects,
    }))
}

/// Bake an OpenFilm LUT chain as one managed `.cube` LUT.
///
/// Video chains run as one ordered transform. Still images and page captures ignore input/output
/// transforms and move between sRGB and ACEScct at layer/screen role boundaries, matching
/// OpenFilm's target-specific chain semantics. The result is sampled once at 65³ for QiCut's
/// shared preview and export renderer.
pub fn qicut_convert_openfilm_lut_chain_to_cube(
    entries: &[QiCutColorTransformChainEntry<'_>],
    target: QiCutColorTransformChainTarget,
) -> Result<String, String> {
    if entries.is_empty() || entries.len() > 64 {
        return Err("OpenFilm LUT chain must contain 1-64 entries".to_owned());
    }

    let mut total_bytes = 0_usize;
    let mut table_value_count = 0_usize;
    let mut transform_operation_count = 0_usize;
    let mut operations = Vec::new();
    let mut in_acescct = false;
    for entry in entries {
        if target == QiCutColorTransformChainTarget::ScreenPicture
            && matches!(
                entry.role,
                QiCutColorTransformChainRole::Input | QiCutColorTransformChainRole::Output
            )
        {
            continue;
        }
        total_bytes = total_bytes.saturating_add(entry.input.len());
        if total_bytes > QICUT_CTF_LUT_MAX_BYTES {
            return Err(format!(
                "OpenFilm LUT chain exceeds the {} byte limit",
                QICUT_CTF_LUT_MAX_BYTES
            ));
        }

        let format = entry.source_format.to_ascii_lowercase();
        let parsed = if format == "cube" {
            vec![qicut_parse_cube_lut_operation(entry.input)?]
        } else {
            if format != "ctf" && format != "clf" {
                return Err("LUT chain entries must be .cube, .ctf, or .clf".to_owned());
            }
            let document = Document::parse(entry.input)
                .map_err(|error| format!("Invalid {format} XML: {error}"))?;
            let root = document.root_element();
            if !root.tag_name().name().eq_ignore_ascii_case("ProcessList") {
                return Err(format!(
                    "{format} root element must be <ProcessList>, found <{}>",
                    root.tag_name().name()
                ));
            }
            let nodes = qicut_transform_nodes(root, &format)?;
            let version = qicut_parse_ctf_version(root, &format)?;
            qicut_parse_supported_transform_operations(&nodes, version, &format)?
        };
        if parsed.is_empty() {
            return Err(format!("{format} contains no color transform operations"));
        }
        transform_operation_count = transform_operation_count.saturating_add(parsed.len());
        if transform_operation_count > 256 {
            return Err("OpenFilm LUT chain exceeds 256 transform operations".to_owned());
        }
        table_value_count = table_value_count.saturating_add(
            parsed
                .iter()
                .map(QiCutColorTransformOp::table_value_count)
                .sum::<usize>(),
        );
        if table_value_count > QICUT_CTF_MAX_CHAIN_TABLE_VALUES {
            return Err(format!(
                "OpenFilm LUT chain exceeds the {} sampled table-value limit",
                QICUT_CTF_MAX_CHAIN_TABLE_VALUES
            ));
        }

        if target == QiCutColorTransformChainTarget::ScreenPicture {
            let layer = entry.role == QiCutColorTransformChainRole::Layer;
            if layer != in_acescct {
                in_acescct = layer;
                operations.push(if in_acescct {
                    QiCutColorTransformOp::SrgbToAcesCct
                } else {
                    QiCutColorTransformOp::AcesCctToSrgb
                });
            }
        }
        operations.extend(parsed);
    }
    if operations.is_empty() {
        return Err("OpenFilm LUT chain contains no applicable transforms".to_owned());
    }
    if in_acescct {
        operations.push(QiCutColorTransformOp::AcesCctToSrgb);
    }

    let edge = QICUT_CTF_LUT_BAKE_EDGE;
    let denominator = (edge - 1) as f64;
    let mut cube = format!("LUT_3D_SIZE {edge}\n");
    for blue in 0..edge {
        for green in 0..edge {
            for red in 0..edge {
                let mut color = [
                    red as f64 / denominator,
                    green as f64 / denominator,
                    blue as f64 / denominator,
                ];
                for operation in &operations {
                    operation.apply(&mut color);
                }
                if target == QiCutColorTransformChainTarget::ScreenPicture {
                    for channel in &mut color {
                        *channel = channel.clamp(0.0, 1.0);
                    }
                }
                for channel in &mut color {
                    if !channel.is_finite() || channel.abs() > 1_000_000.0 {
                        return Err(
                            "Baked OpenFilm transform produced a non-finite or out-of-range value"
                                .to_owned(),
                        );
                    }
                    *channel = *channel as f32 as f64;
                    if !channel.is_finite() {
                        return Err(
                            "Baked CTF/CLF transform exceeds QiCut's float range".to_owned()
                        );
                    }
                }
                cube.push_str(&format!("{} {} {}\n", color[0], color[1], color[2]));
            }
        }
    }
    Ok(cube)
}

fn qicut_parse_cube_lut_operation(input: &str) -> Result<QiCutColorTransformOp, String> {
    let metadata = super::qicut_parse_cube_lut(input)?;
    let edge = metadata.size as usize;
    let mut domain_min = [0.0_f64; 3];
    let mut domain_max = [1.0_f64; 3];
    let mut values = Vec::with_capacity(edge.pow(3) * 3);
    let input = input.strip_prefix('\u{feff}').unwrap_or(input);
    for (line_index, raw_line) in input.lines().enumerate() {
        let line = raw_line.split('#').next().unwrap_or_default().trim();
        if line.is_empty() {
            continue;
        }
        let directive = line.split_whitespace().next().unwrap_or_default();
        match directive.to_ascii_uppercase().as_str() {
            "TITLE" | "LUT_3D_SIZE" => {}
            "DOMAIN_MIN" | "DOMAIN_MAX" => {
                let coordinates =
                    qicut_parse_numbers(line[directive.len()..].trim(), "3D LUT domain")?;
                let coordinates: [f64; 3] = coordinates.try_into().map_err(|_| {
                    format!("3D LUT line {} has invalid domain values", line_index + 1)
                })?;
                if directive.eq_ignore_ascii_case("DOMAIN_MIN") {
                    domain_min = coordinates;
                } else {
                    domain_max = coordinates;
                }
            }
            _ => {
                let entry = qicut_parse_numbers(line, "3D LUT data")?;
                if entry.len() != 3 {
                    return Err(format!(
                        "3D LUT line {} must contain exactly three RGB values",
                        line_index + 1
                    ));
                }
                values.extend(entry);
            }
        }
    }
    if values.len() != edge.pow(3) * 3 {
        return Err("3D LUT table size changed while compiling its chain".to_owned());
    }
    let mut blue_fastest_values = vec![0.0; values.len()];
    for blue in 0..edge {
        for green in 0..edge {
            for red in 0..edge {
                let red_fastest = (blue * edge * edge + green * edge + red) * 3;
                let blue_fastest = (red * edge * edge + green * edge + blue) * 3;
                blue_fastest_values[blue_fastest..blue_fastest + 3]
                    .copy_from_slice(&values[red_fastest..red_fastest + 3]);
            }
        }
    }
    Ok(QiCutColorTransformOp::CubeLut3d {
        edge,
        values: blue_fastest_values,
        domain_min,
        domain_max,
    })
}

enum QiCutColorTransformOp {
    Matrix {
        matrix: [f64; 9],
        offset: [f64; 3],
    },
    Range {
        min_in: Option<f64>,
        max_in: Option<f64>,
        min_out: Option<f64>,
        max_out: Option<f64>,
    },
    Cdl {
        reverse: bool,
        clamp: bool,
        slope: [f64; 3],
        offset: [f64; 3],
        power: [f64; 3],
        saturation: f64,
    },
    Exponent {
        reverse: bool,
        mode: QiCutExponentMode,
        gamma: [f64; 3],
        mon_curve: Option<[QiCutMonCurve; 3]>,
    },
    Log {
        base: f64,
        reverse: bool,
        camera: bool,
        channels: [QiCutLogChannel; 3],
    },
    ExposureContrast(QiCutExposureContrast),
    GradingPrimary(QiCutGradingPrimary),
    GradingTone(QiCutGradingToneTransform),
    GradingRgbCurve(QiCutGradingRgbCurveTransform),
    GradingHueCurve(Box<QiCutGradingHueCurveTransform>),
    FixedFunction(QiCutFixedFunctionTransform),
    Lut3d {
        edge: usize,
        values: Vec<f64>,
        tetrahedral: bool,
    },
    CubeLut3d {
        edge: usize,
        values: Vec<f64>,
        domain_min: [f64; 3],
        domain_max: [f64; 3],
    },
    Lut1d {
        size: usize,
        components: usize,
        values: Vec<f64>,
        half_domain: bool,
        hue_adjust: bool,
    },
    SrgbToAcesCct,
    AcesCctToSrgb,
}

#[derive(Clone, Copy, Debug)]
enum QiCutExponentMode {
    ClampNegative,
    MirrorNegative,
    PassNegativeThrough,
}

#[derive(Clone, Copy, Debug)]
struct QiCutMonCurve {
    gamma: f64,
    offset: f64,
    breakpoint: f64,
    slope: f64,
    scale: f64,
}

#[derive(Clone, Copy, Debug)]
struct QiCutLogChannel {
    log_slope: f64,
    log_offset: f64,
    linear_slope: f64,
    linear_offset: f64,
    linear_break: f64,
    camera_linear_slope: f64,
    camera_linear_offset: f64,
    camera_log_break: f64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum QiCutLogParameterKind {
    Clf,
    Cineon,
}

#[derive(Clone, Copy, Debug)]
enum QiCutExposureContrastStyle {
    Linear,
    LinearReverse,
    Video,
    VideoReverse,
    Log,
    LogReverse,
}

#[derive(Clone, Copy, Debug)]
enum QiCutGradingPrimaryStyle {
    Linear,
    Log,
    Video,
}

#[derive(Clone, Debug)]
struct QiCutGradingPrimary {
    style: QiCutGradingPrimaryStyle,
    inverse: bool,
    brightness: [f64; 4],
    contrast: [f64; 4],
    gamma: [f64; 4],
    offset: [f64; 4],
    exposure: [f64; 4],
    lift: [f64; 4],
    gain: [f64; 4],
    saturation: f64,
    pivot: f64,
    pivot_black: f64,
    pivot_white: f64,
    clamp_black: f64,
    clamp_white: f64,
}

#[derive(Clone, Copy, Debug)]
struct QiCutExposureContrast {
    style: QiCutExposureContrastStyle,
    exposure: f64,
    contrast: f64,
    gamma: f64,
    pivot: f64,
    log_exposure_step: f64,
    log_mid_gray: f64,
}

fn qicut_parse_ctf_version(root: Node<'_, '_>, format: &str) -> Result<u32, String> {
    let comp_clf_version = qicut_attribute(root, "compCLFversion");
    let smpte_namespace = root
        .tag_name()
        .namespace()
        .is_some_and(|namespace| namespace.starts_with("http://www.smpte-ra.org/ns/2136-10/"));
    if comp_clf_version.is_some() || smpte_namespace {
        let version = if let Some(version) = comp_clf_version {
            qicut_parse_version_number(version)?
        } else {
            3000
        };
        if version > 3000 {
            return Err(format!("Unsupported CLF version '{version}'"));
        }
        return Ok(if version <= 2000 { 1007 } else { 2000 });
    }

    if format == "clf" {
        return Ok(1002);
    }
    qicut_attribute(root, "version")
        .map(qicut_parse_version_number)
        .transpose()
        .map(|version| version.unwrap_or(1002))
}

fn qicut_parse_version_number(input: &str) -> Result<u32, String> {
    let mut parts = input.split('.');
    let major = parts
        .next()
        .and_then(|part| part.parse::<u32>().ok())
        .ok_or_else(|| format!("Invalid transform version '{input}'"))?;
    let minor = parts
        .next()
        .map(|part| {
            part.parse::<u32>()
                .map_err(|_| format!("Invalid transform version '{input}'"))
        })
        .transpose()?
        .unwrap_or_default();
    if parts.next().is_some() || minor > 999 {
        return Err(format!("Invalid transform version '{input}'"));
    }
    Ok(major.saturating_mul(1000).saturating_add(minor))
}

fn qicut_transform_nodes<'a, 'input>(
    root: Node<'a, 'input>,
    format: &str,
) -> Result<Vec<Node<'a, 'input>>, String> {
    let mut operations = Vec::new();
    for child in root.children() {
        if child.is_text() && !child.text().unwrap_or_default().trim().is_empty() {
            return Err(
                "ProcessList contains unexpected text outside transform elements".to_owned(),
            );
        }
        if !child.is_element() || qicut_is_metadata_element(child.tag_name().name()) {
            continue;
        }
        operations.push(child);
    }
    if operations.is_empty() {
        return Err(format!("{format} contains no color transform operations"));
    }
    Ok(operations)
}

fn qicut_parse_supported_transform_operations(
    operations: &[Node<'_, '_>],
    version: u32,
    format: &str,
) -> Result<Vec<QiCutColorTransformOp>, String> {
    let mut state = QiCutTransformParseState {
        parsed: Vec::with_capacity(operations.len()),
        ..QiCutTransformParseState::default()
    };
    qicut_parse_transform_operation_nodes(operations, version, format, 0, &mut state)?;
    Ok(state.parsed)
}

#[derive(Default)]
struct QiCutTransformParseState {
    operation_count: usize,
    group_count: usize,
    table_value_count: usize,
    parsed: Vec<QiCutColorTransformOp>,
}

fn qicut_parse_transform_operation_nodes(
    nodes: &[Node<'_, '_>],
    version: u32,
    format: &str,
    group_depth: usize,
    state: &mut QiCutTransformParseState,
) -> Result<Option<(String, String)>, String> {
    const QICUT_CTF_MAX_GROUP_DEPTH: usize = 16;
    const QICUT_CTF_MAX_GROUPS: usize = 1024;
    const QICUT_CTF_MAX_OPERATIONS: usize = 256;

    let mut previous_output_depth: Option<String> = None;
    let mut first_input_depth: Option<String> = None;
    for node in nodes {
        let name = node.tag_name().name();
        let input_depth = qicut_attribute(*node, "inBitDepth")
            .ok_or_else(|| format!("<{name}> requires inBitDepth"))?;
        let output_depth = qicut_attribute(*node, "outBitDepth")
            .ok_or_else(|| format!("<{name}> requires outBitDepth"))?;
        let input_maximum = qicut_parse_bit_depth(input_depth)
            .ok_or_else(|| format!("<{name}> has unsupported inBitDepth '{input_depth}'"))?;
        let output_maximum = qicut_parse_bit_depth(output_depth)
            .ok_or_else(|| format!("<{name}> has unsupported outBitDepth '{output_depth}'"))?;
        if previous_output_depth
            .as_deref()
            .is_some_and(|previous| !previous.eq_ignore_ascii_case(input_depth))
        {
            return Err(format!(
                "<{name}> inBitDepth '{input_depth}' does not match the previous operation's outBitDepth"
            ));
        }
        first_input_depth.get_or_insert_with(|| input_depth.to_owned());

        if name.eq_ignore_ascii_case("Group") {
            if group_depth >= QICUT_CTF_MAX_GROUP_DEPTH {
                return Err(format!(
                    "{format} transform groups exceed the nesting limit of {QICUT_CTF_MAX_GROUP_DEPTH}"
                ));
            }
            state.group_count = state.group_count.saturating_add(1);
            if state.group_count > QICUT_CTF_MAX_GROUPS {
                return Err(format!(
                    "{format} transform chain exceeds {QICUT_CTF_MAX_GROUPS} Group wrappers"
                ));
            }
            qicut_validate_operation_attributes(
                *node,
                &["inBitDepth", "outBitDepth", "id", "name"],
            )?;
            let mut children = Vec::new();
            for child in node.children() {
                if child.is_text() && !child.text().unwrap_or_default().trim().is_empty() {
                    return Err(
                        "Group contains unexpected text outside transform elements".to_owned()
                    );
                }
                if child.is_element() && !qicut_is_metadata_element(child.tag_name().name()) {
                    children.push(child);
                }
            }
            if children.is_empty() {
                return Err("Group must contain at least one transform operation".to_owned());
            }
            let expanded = qicut_parse_transform_operation_nodes(
                &children,
                version,
                format,
                group_depth + 1,
                state,
            )?
            .ok_or_else(|| "Group must contain at least one transform operation".to_owned())?;
            if !expanded.0.eq_ignore_ascii_case(input_depth)
                || !expanded.1.eq_ignore_ascii_case(output_depth)
            {
                return Err(format!(
                    "Group declares {input_depth}→{output_depth}, but its operations use {}→{}",
                    expanded.0, expanded.1
                ));
            }
            previous_output_depth = Some(output_depth.to_owned());
            continue;
        }

        state.operation_count = state.operation_count.saturating_add(1);
        if state.operation_count > QICUT_CTF_MAX_OPERATIONS {
            return Err(format!(
                "{format} transform chain exceeds {QICUT_CTF_MAX_OPERATIONS} operations"
            ));
        }

        let operation = match name.to_ascii_lowercase().as_str() {
            "matrix" => qicut_parse_matrix(*node, version, input_maximum, output_maximum)?,
            "range" => qicut_parse_range(*node, version, input_maximum, output_maximum)?,
            "asc_cdl" => qicut_parse_cdl(*node)?,
            "exponent" => qicut_parse_exponent(*node, version, format)?,
            "log" => qicut_parse_log(*node, version, format)?,
            "exposurecontrast" => qicut_parse_exposure_contrast(*node)?,
            "gradingprimary" => qicut_parse_grading_primary(*node)?,
            "gradingtone" => qicut_parse_grading_tone(*node)?,
            "gradingrgbcurve" => qicut_parse_grading_rgb_curve(*node)?,
            "gradinghuecurve" => qicut_parse_grading_hue_curve(*node)?,
            "fixedfunction" => qicut_parse_fixed_function(*node)?,
            "lut1d" => qicut_parse_lut1d(*node, output_maximum, version)?,
            "lut3d" => qicut_parse_lut3d(*node, output_maximum)?,
            _ => {
                return Err(format!(
                    "Unsupported <{name}> in {format} transform chain; supported operations are Group (nested), Matrix, Range, ASC_CDL, Exponent, Log, ExposureContrast, GradingPrimary, forward GradingTone, forward/reverse GradingRGBCurve, forward GradingHueCurve, FixedFunction, LUT1D, and LUT3D"
                ));
            }
        };
        state.table_value_count = state
            .table_value_count
            .saturating_add(operation.table_value_count());
        if state.table_value_count > QICUT_CTF_MAX_CHAIN_TABLE_VALUES {
            return Err(format!(
                "{format} transform chain exceeds the {} sampled table-value limit",
                QICUT_CTF_MAX_CHAIN_TABLE_VALUES
            ));
        }
        state.parsed.push(operation);
        previous_output_depth = Some(output_depth.to_owned());
    }
    Ok(first_input_depth.zip(previous_output_depth))
}

fn qicut_bake_supported_transform_chain(
    operations: &[Node<'_, '_>],
    version: u32,
    format: &str,
    edge: usize,
) -> Result<String, String> {
    let parsed = qicut_parse_supported_transform_operations(operations, version, format)?;
    let samples = edge
        .checked_mul(edge)
        .and_then(|area| area.checked_mul(edge))
        .ok_or_else(|| format!("{format} LUT edge is too large"))?;
    let evaluations = samples
        .checked_mul(parsed.len())
        .ok_or_else(|| format!("{format} LUT operation count is too large"))?;
    if evaluations > QICUT_CTF_MAX_BAKE_OPERATION_EVALUATIONS {
        return Err(format!(
            "{format} transform exceeds QiCut's {} voxel-operation bake budget; choose balanced quality or simplify the chain",
            QICUT_CTF_MAX_BAKE_OPERATION_EVALUATIONS
        ));
    }
    let denominator = (edge - 1) as f64;
    let mut cube = format!("LUT_3D_SIZE {edge}\n");
    for blue in 0..edge {
        for green in 0..edge {
            for red in 0..edge {
                let mut color = [
                    red as f64 / denominator,
                    green as f64 / denominator,
                    blue as f64 / denominator,
                ];
                for operation in &parsed {
                    operation.apply(&mut color);
                }
                for channel in &mut color {
                    if !channel.is_finite() || channel.abs() > 1_000_000.0 {
                        return Err(
                            "Baked CTF/CLF transform produced a non-finite or out-of-range value"
                                .to_owned(),
                        );
                    }
                    *channel = *channel as f32 as f64;
                    if !channel.is_finite() {
                        return Err(
                            "Baked CTF/CLF transform exceeds QiCut's float range".to_owned()
                        );
                    }
                }
                cube.push_str(&format!("{} {} {}\n", color[0], color[1], color[2]));
            }
        }
    }
    Ok(cube)
}

impl QiCutColorTransformOp {
    fn table_value_count(&self) -> usize {
        match self {
            Self::Lut3d { values, .. }
            | Self::CubeLut3d { values, .. }
            | Self::Lut1d { values, .. } => values.len(),
            Self::Matrix { .. }
            | Self::Range { .. }
            | Self::Cdl { .. }
            | Self::Exponent { .. }
            | Self::Log { .. }
            | Self::ExposureContrast(_)
            | Self::GradingPrimary(_)
            | Self::GradingTone(_)
            | Self::GradingRgbCurve(_) => 0,
            Self::GradingHueCurve(_)
            | Self::FixedFunction(_)
            | Self::SrgbToAcesCct
            | Self::AcesCctToSrgb => 0,
        }
    }

    fn apply(&self, color: &mut [f64; 3]) {
        match self {
            Self::Matrix { matrix, offset } => {
                let input = *color;
                for row in 0..3 {
                    color[row] = matrix[row * 3] * input[0]
                        + matrix[row * 3 + 1] * input[1]
                        + matrix[row * 3 + 2] * input[2]
                        + offset[row];
                }
            }
            Self::Range {
                min_in,
                max_in,
                min_out,
                max_out,
            } => {
                if min_in.is_none() {
                    let upper_bound = max_out.expect("validated maximum range output");
                    for channel in color {
                        *channel = if *channel < upper_bound {
                            *channel
                        } else {
                            upper_bound
                        };
                    }
                } else if max_in.is_none() {
                    let lower_bound = min_out.expect("validated minimum range output");
                    for channel in color {
                        *channel = if *channel > lower_bound {
                            *channel
                        } else {
                            lower_bound
                        };
                    }
                } else {
                    let min_in = min_in.expect("checked minimum input");
                    let max_in = max_in.expect("checked maximum input");
                    let min_out = min_out.expect("checked minimum output");
                    let max_out = max_out.expect("checked maximum output");
                    let scale = (max_out - min_out) / (max_in - min_in);
                    let offset = min_out - scale * min_in;
                    for channel in color {
                        *channel = (*channel * scale + offset).clamp(min_out, max_out);
                    }
                }
            }
            Self::Cdl {
                reverse,
                clamp,
                slope,
                offset,
                power,
                saturation,
            } => qicut_apply_cdl(color, *reverse, *clamp, slope, offset, power, *saturation),
            Self::Exponent {
                reverse,
                mode,
                gamma,
                mon_curve,
            } => {
                if let Some(curves) = mon_curve {
                    for (channel, curve) in color.iter_mut().zip(curves) {
                        let input = if matches!(mode, QiCutExponentMode::MirrorNegative) {
                            channel.abs()
                        } else {
                            *channel
                        };
                        let output = qicut_apply_mon_curve(input, curve, *reverse);
                        *channel = if matches!(mode, QiCutExponentMode::MirrorNegative)
                            && channel.is_sign_negative()
                        {
                            -output
                        } else {
                            output
                        };
                    }
                } else {
                    for (channel, exponent) in color.iter_mut().zip(gamma) {
                        let power = if *reverse {
                            (1.0 / exponent) as f32 as f64
                        } else {
                            *exponent as f32 as f64
                        };
                        *channel = match mode {
                            QiCutExponentMode::ClampNegative => channel.max(0.0).powf(power),
                            QiCutExponentMode::MirrorNegative => {
                                let output = channel.abs().powf(power);
                                if channel.is_sign_negative() {
                                    -output
                                } else {
                                    output
                                }
                            }
                            QiCutExponentMode::PassNegativeThrough if *channel <= 0.0 => *channel,
                            QiCutExponentMode::PassNegativeThrough => channel.powf(power),
                        };
                    }
                }
            }
            Self::Log {
                base,
                reverse,
                camera,
                channels,
            } => qicut_apply_log(color, *base, *reverse, *camera, channels),
            Self::ExposureContrast(parameters) => qicut_apply_exposure_contrast(color, parameters),
            Self::GradingPrimary(parameters) => qicut_apply_grading_primary(color, parameters),
            Self::GradingTone(parameters) => parameters.apply(color),
            Self::GradingRgbCurve(parameters) => parameters.apply(color),
            Self::GradingHueCurve(parameters) => parameters.apply(color),
            Self::FixedFunction(parameters) => parameters.apply(color),
            Self::Lut3d {
                edge,
                values,
                tetrahedral,
            } => {
                *color = qicut_sample_lut3d(*edge, values, *tetrahedral, *color);
            }
            Self::CubeLut3d {
                edge,
                values,
                domain_min,
                domain_max,
            } => {
                let normalized = std::array::from_fn(|channel| {
                    ((color[channel] - domain_min[channel])
                        / (domain_max[channel] - domain_min[channel]))
                        .clamp(0.0, 1.0)
                });
                *color = qicut_sample_lut3d(*edge, values, true, normalized);
            }
            Self::Lut1d {
                size,
                components,
                values,
                half_domain,
                hue_adjust,
            } => {
                let input = *color;
                let (maximum, middle, minimum, hue_factor) = if *hue_adjust {
                    let [maximum, middle, minimum] = qicut_order_channels(input);
                    let chroma = input[maximum] - input[minimum];
                    let hue_factor = if chroma == 0.0 {
                        0.0
                    } else {
                        (input[middle] - input[minimum]) / chroma
                    };
                    (maximum, middle, minimum, hue_factor)
                } else {
                    (0, 0, 0, 0.0)
                };
                for channel in 0..3 {
                    color[channel] = if *half_domain {
                        qicut_sample_half_domain_lut1d(*components, values, channel, input[channel])
                    } else {
                        qicut_sample_lut1d(*size, *components, values, channel, input[channel])
                    };
                }
                if *hue_adjust {
                    color[middle] = hue_factor * (color[maximum] - color[minimum]) + color[minimum];
                }
            }
            Self::SrgbToAcesCct => {
                for channel in color {
                    *channel = (*channel).clamp(0.0, 1.0);
                    let linear = if *channel <= 0.04045 {
                        *channel / 12.92
                    } else {
                        ((*channel + 0.055) / 1.055).powf(2.4)
                    };
                    *channel = if linear <= 0.0078125 {
                        10.5402377416545 * linear + 0.0729055341958355
                    } else {
                        (linear.log2() + 9.72) / 17.52
                    };
                }
            }
            Self::AcesCctToSrgb => {
                for channel in color {
                    let linear = if *channel <= 0.155251141552511 {
                        (*channel - 0.0729055341958355) / 10.5402377416545
                    } else {
                        2.0_f64.powf(*channel * 17.52 - 9.72)
                    }
                    .max(0.0);
                    *channel = if linear <= 0.0031308 {
                        linear * 12.92
                    } else {
                        1.055 * linear.powf(1.0 / 2.4) - 0.055
                    };
                }
            }
        }
    }
}

fn qicut_parse_matrix(
    node: Node<'_, '_>,
    version: u32,
    input_maximum: f64,
    output_maximum: f64,
) -> Result<QiCutColorTransformOp, String> {
    qicut_validate_operation_attributes(node, &["inBitDepth", "outBitDepth", "id", "name"])?;
    let (dimensions, values) = qicut_read_single_array(node, "Matrix")?;
    let (rows, columns) = if version <= 1002 {
        if dimensions.len() != 3
            || dimensions[0] != dimensions[1]
            || dimensions[2] != 3
            || !matches!(dimensions[0], 3 | 4)
        {
            return Err(format!("Invalid CTF 1.2 Matrix dim {dimensions:?}"));
        }
        (dimensions[0], dimensions[0])
    } else {
        if !(dimensions.len() == 2 || dimensions.len() == 3)
            || (dimensions.len() == 3 && dimensions[0] != dimensions[2])
        {
            return Err(format!("Invalid Matrix dim {dimensions:?}"));
        }
        (dimensions[0], dimensions[1])
    };
    let shape_supported =
        (rows == 3 && matches!(columns, 3 | 4)) || (rows == 4 && matches!(columns, 4 | 5));
    if !shape_supported || values.len() != rows * columns {
        return Err(format!("Unsupported Matrix shape {rows}x{columns}"));
    }

    let mut matrix = [0.0; 9];
    let mut offset = [0.0; 3];
    for row in 0..3 {
        for column in 0..3 {
            matrix[row * 3 + column] =
                values[row * columns + column] * input_maximum / output_maximum;
        }
        if columns == 4 || columns == 5 {
            offset[row] = values[row * columns + 3] / output_maximum;
        }
        if columns == 5 {
            offset[row] += values[row * columns + 4] / output_maximum;
        }
    }
    Ok(QiCutColorTransformOp::Matrix { matrix, offset })
}

fn qicut_parse_range(
    node: Node<'_, '_>,
    version: u32,
    input_maximum: f64,
    output_maximum: f64,
) -> Result<QiCutColorTransformOp, String> {
    qicut_validate_operation_attributes(
        node,
        &["inBitDepth", "outBitDepth", "style", "id", "name"],
    )?;
    let style = qicut_attribute(node, "style");
    if style.is_some_and(|style| {
        !style.eq_ignore_ascii_case("clamp") && !style.eq_ignore_ascii_case("noClamp")
    }) {
        return Err("Range style must be Clamp or NoClamp".to_owned());
    }
    let min_in = qicut_range_value(node, "minInValue")?.map(|value| value / input_maximum);
    let max_in = qicut_range_value(node, "maxInValue")?.map(|value| value / input_maximum);
    let min_out = qicut_range_value(node, "minOutValue")?.map(|value| value / output_maximum);
    let max_out = qicut_range_value(node, "maxOutValue")?.map(|value| value / output_maximum);
    if min_in.is_some() != min_out.is_some() || max_in.is_some() != max_out.is_some() {
        return Err("Range input/output limits must be paired".to_owned());
    }
    if min_in.is_none() && max_in.is_none() {
        return Err("Range must define at least one input/output limit pair".to_owned());
    }
    if let (Some(min_in), Some(max_in), Some(min_out), Some(max_out)) =
        (min_in, max_in, min_out, max_out)
        && (min_in > max_in || min_out > max_out || (max_in - min_in).abs() < 1e-6)
    {
        return Err("Range limits are invalid or too close".to_owned());
    }
    let differs = |left: f64, right: f64| (left - right).abs() > 1e-6 * left.abs().max(1.0);
    if max_in.is_none() && min_in.is_some_and(|value| differs(min_out.unwrap_or_default(), value)) {
        return Err(
            "Range minimum output must equal its input when maximum limits are absent".to_owned(),
        );
    }
    if min_in.is_none() && max_in.is_some_and(|value| differs(max_out.unwrap_or_default(), value)) {
        return Err(
            "Range maximum output must equal its input when minimum limits are absent".to_owned(),
        );
    }
    if version >= 1007 && style.is_some_and(|style| style.eq_ignore_ascii_case("noClamp")) {
        let (Some(min_in), Some(max_in), Some(min_out), Some(max_out)) =
            (min_in, max_in, min_out, max_out)
        else {
            return Err("Non-clamping Range requires all minimum and maximum limits".to_owned());
        };
        let scale = (max_out - min_out) / (max_in - min_in);
        let offset = min_out - scale * min_in;
        return Ok(QiCutColorTransformOp::Matrix {
            matrix: [scale, 0.0, 0.0, 0.0, scale, 0.0, 0.0, 0.0, scale],
            offset: [offset; 3],
        });
    }
    Ok(QiCutColorTransformOp::Range {
        min_in,
        max_in,
        min_out,
        max_out,
    })
}

fn qicut_parse_cdl(node: Node<'_, '_>) -> Result<QiCutColorTransformOp, String> {
    qicut_validate_operation_attributes(
        node,
        &["inBitDepth", "outBitDepth", "style", "id", "name"],
    )?;
    let style = qicut_attribute(node, "style")
        .unwrap_or("fwd")
        .to_ascii_lowercase();
    let (reverse, clamp) = match style.as_str() {
        "fwd" | "v1.2_fwd" => (false, true),
        "fwdnoclamp" | "noclampfwd" => (false, false),
        "rev" | "v1.2_rev" => (true, true),
        "revnoclamp" | "noclamprev" => (true, false),
        _ => return Err(format!("Unsupported ASC_CDL style '{style}'")),
    };
    let mut slope = [1.0; 3];
    let mut offset = [0.0; 3];
    let mut power = [1.0; 3];
    let mut saturation = 1.0;
    let mut seen_sop = false;
    let mut seen_sat = false;
    for child in node.children().filter(|child| child.is_element()) {
        match child.tag_name().name().to_ascii_lowercase().as_str() {
            "sopnode" if !seen_sop => {
                seen_sop = true;
                let mut seen_slope = false;
                let mut seen_offset = false;
                let mut seen_power = false;
                for sop_child in child.children().filter(|child| child.is_element()) {
                    match sop_child.tag_name().name().to_ascii_lowercase().as_str() {
                        "slope" if !seen_slope => {
                            seen_slope = true;
                            slope = qicut_read_triple(sop_child, "SOPNode Slope")?;
                        }
                        "offset" if !seen_offset => {
                            seen_offset = true;
                            offset = qicut_read_triple(sop_child, "SOPNode Offset")?;
                        }
                        "power" if !seen_power => {
                            seen_power = true;
                            power = qicut_read_triple(sop_child, "SOPNode Power")?;
                        }
                        name if qicut_is_metadata_element(name) => {}
                        name => return Err(format!("Unsupported <{name}> in SOPNode")),
                    }
                }
            }
            "satnode" if !seen_sat => {
                seen_sat = true;
                let mut seen_saturation = false;
                for sat_child in child.children().filter(|child| child.is_element()) {
                    if sat_child
                        .tag_name()
                        .name()
                        .eq_ignore_ascii_case("saturation")
                        && !seen_saturation
                    {
                        seen_saturation = true;
                        saturation = qicut_read_single_number(sat_child, "SatNode Saturation")?;
                    } else if sat_child
                        .tag_name()
                        .name()
                        .eq_ignore_ascii_case("saturation")
                    {
                        return Err("ASC_CDL SatNode repeats <Saturation>".to_owned());
                    } else if !qicut_is_metadata_element(sat_child.tag_name().name()) {
                        return Err(format!(
                            "Unsupported <{}> in SatNode",
                            sat_child.tag_name().name()
                        ));
                    }
                }
            }
            name if qicut_is_metadata_element(name) => {}
            name => return Err(format!("Unsupported <{name}> in ASC_CDL")),
        }
    }
    if slope.iter().any(|value| !value.is_finite() || *value < 0.0)
        || offset.iter().any(|value| !value.is_finite())
        || power
            .iter()
            .any(|value| !value.is_finite() || *value <= 0.0)
        || !saturation.is_finite()
        || saturation < 0.0
    {
        return Err(
            "ASC_CDL slope, power, or saturation values are outside their valid range".to_owned(),
        );
    }
    Ok(QiCutColorTransformOp::Cdl {
        reverse,
        clamp,
        slope,
        offset,
        power,
        saturation,
    })
}

fn qicut_parse_exponent(
    node: Node<'_, '_>,
    version: u32,
    format: &str,
) -> Result<QiCutColorTransformOp, String> {
    qicut_validate_operation_attributes(
        node,
        &["inBitDepth", "outBitDepth", "style", "id", "name"],
    )?;
    let style = qicut_attribute(node, "style")
        .ok_or_else(|| "Exponent requires a style attribute".to_owned())?
        .to_ascii_lowercase();
    let (reverse, mode, mon_curve) = match style.as_str() {
        "basicfwd" => (false, QiCutExponentMode::ClampNegative, false),
        "basicrev" => (true, QiCutExponentMode::ClampNegative, false),
        "basicmirrorfwd" => (false, QiCutExponentMode::MirrorNegative, false),
        "basicmirrorrev" => (true, QiCutExponentMode::MirrorNegative, false),
        "basicpassthruffwd" => (false, QiCutExponentMode::PassNegativeThrough, false),
        "basicpassthruffrev" => (true, QiCutExponentMode::PassNegativeThrough, false),
        "moncurvefwd" => (false, QiCutExponentMode::ClampNegative, true),
        "moncurverev" => (true, QiCutExponentMode::ClampNegative, true),
        "moncurvemirrorfwd" => (false, QiCutExponentMode::MirrorNegative, true),
        "moncurvemirrorrev" => (true, QiCutExponentMode::MirrorNegative, true),
        _ => return Err(format!("Unsupported Exponent style '{style}'")),
    };
    if version < 2000
        && !matches!(
            style.as_str(),
            "basicfwd" | "basicrev" | "moncurvefwd" | "moncurverev"
        )
    {
        return Err(format!(
            "Exponent style '{style}' requires CTF 2.0 or later"
        ));
    }

    let mut gamma = [1.0; 3];
    let mut offset = [0.0; 3];
    for child in node.children() {
        if child.is_text() && !child.text().unwrap_or_default().trim().is_empty() {
            return Err("Exponent contains text outside parameter elements".to_owned());
        }
        if !child.is_element() {
            continue;
        }
        let parameter_name = child.tag_name().name();
        if qicut_is_metadata_element(parameter_name) {
            continue;
        }
        if !parameter_name.eq_ignore_ascii_case("ExponentParams")
            && !parameter_name.eq_ignore_ascii_case("GammaParams")
        {
            return Err(format!("Unsupported <{parameter_name}> in Exponent"));
        }
        qicut_validate_operation_attributes(child, &["channel", "exponent", "gamma", "offset"])?;
        if child.children().any(|parameter_child| {
            parameter_child.is_element()
                || (parameter_child.is_text()
                    && !parameter_child.text().unwrap_or_default().trim().is_empty())
        }) {
            return Err(format!("<{parameter_name}> cannot contain nested data"));
        }
        let channel = match qicut_attribute(child, "channel") {
            None => None,
            Some(name) if name.eq_ignore_ascii_case("r") => Some(0),
            Some(name) if name.eq_ignore_ascii_case("g") => Some(1),
            Some(name) if name.eq_ignore_ascii_case("b") => Some(2),
            Some(name) if name.eq_ignore_ascii_case("a") => {
                if format.eq_ignore_ascii_case("clf") || version < 1005 {
                    return Err(format!("<{parameter_name}> channel 'A' is not valid here"));
                }
                return Err(
                    "Exponent alpha-channel transforms cannot be represented in a 3D LUT"
                        .to_owned(),
                );
            }
            Some(name) => return Err(format!("Invalid Exponent channel '{name}'")),
        };
        let exponent_text = qicut_attribute(child, "exponent");
        let gamma_text = qicut_attribute(child, "gamma");
        if exponent_text.is_some() && gamma_text.is_some() {
            return Err(format!(
                "<{parameter_name}> must specify either exponent or gamma, not both"
            ));
        }
        let value_text = exponent_text
            .or(gamma_text)
            .ok_or_else(|| format!("<{parameter_name}> requires an exponent or gamma attribute"))?;
        let values = qicut_parse_numbers(value_text, parameter_name)?;
        if values.len() != 1 || !values[0].is_finite() {
            return Err(format!(
                "<{parameter_name}> exponent/gamma must be one finite number"
            ));
        }
        let value = values[0];
        if mon_curve {
            let offset_text = qicut_attribute(child, "offset")
                .ok_or_else(|| format!("<{parameter_name}> requires offset for monCurve"))?;
            let offsets = qicut_parse_numbers(offset_text, parameter_name)?;
            if offsets.len() != 1 || !offsets[0].is_finite() {
                return Err(format!(
                    "<{parameter_name}> offset must be one finite number"
                ));
            }
            if !(1.0..=10.0).contains(&value) || !(0.0..=0.9).contains(&offsets[0]) {
                return Err(format!(
                    "<{parameter_name}> monCurve gamma must be 1–10 and offset 0–0.9"
                ));
            }
            for channel in channel.map_or(0..3, |index| index..index + 1) {
                gamma[channel] = value;
                offset[channel] = offsets[0];
            }
        } else {
            if qicut_attribute(child, "offset").is_some() {
                return Err(format!(
                    "<{parameter_name}> offset is only valid for monCurve"
                ));
            }
            if !(0.01..=100.0).contains(&value) {
                return Err(format!(
                    "<{parameter_name}> exponent/gamma must be 0.01–100"
                ));
            }
            for channel in channel.map_or(0..3, |index| index..index + 1) {
                gamma[channel] = value;
            }
        }
    }

    let mon_curve = if mon_curve {
        Some([
            qicut_make_mon_curve(gamma[0], offset[0], reverse),
            qicut_make_mon_curve(gamma[1], offset[1], reverse),
            qicut_make_mon_curve(gamma[2], offset[2], reverse),
        ])
    } else {
        None
    };
    Ok(QiCutColorTransformOp::Exponent {
        reverse,
        mode,
        gamma,
        mon_curve,
    })
}

fn qicut_make_mon_curve(gamma: f64, offset: f64, reverse: bool) -> QiCutMonCurve {
    let gamma = gamma.max(1.0 + 1e-6);
    let offset = offset.max(1e-6);
    if reverse {
        QiCutMonCurve {
            gamma: (1.0 / gamma) as f32 as f64,
            offset: offset as f32 as f64,
            breakpoint: (((offset * gamma) / ((gamma - 1.0) * (1.0 + offset))).powf(gamma)) as f32
                as f64,
            slope: (((gamma - 1.0) / offset).powf(gamma - 1.0)
                * ((1.0 + offset) / gamma).powf(gamma)) as f32 as f64,
            scale: (1.0 + offset) as f32 as f64,
        }
    } else {
        QiCutMonCurve {
            gamma: gamma as f32 as f64,
            offset: (offset / (1.0 + offset)) as f32 as f64,
            breakpoint: (offset / (gamma - 1.0)) as f32 as f64,
            slope: (((gamma - 1.0) / offset)
                * ((offset * gamma) / ((gamma - 1.0) * (1.0 + offset))).powf(gamma))
                as f32 as f64,
            scale: (1.0 / (1.0 + offset)) as f32 as f64,
        }
    }
}

fn qicut_apply_mon_curve(value: f64, curve: &QiCutMonCurve, reverse: bool) -> f64 {
    if value <= curve.breakpoint {
        value * curve.slope
    } else if reverse {
        value.powf(curve.gamma) * curve.scale - curve.offset
    } else {
        (value * curve.scale + curve.offset).powf(curve.gamma)
    }
}

fn qicut_parse_log(
    node: Node<'_, '_>,
    version: u32,
    format: &str,
) -> Result<QiCutColorTransformOp, String> {
    qicut_validate_operation_attributes(
        node,
        &["inBitDepth", "outBitDepth", "style", "id", "name"],
    )?;
    let style = qicut_attribute(node, "style")
        .ok_or_else(|| "Log requires a style attribute".to_owned())?
        .to_ascii_lowercase();
    let (reverse, camera, cineon_style, default_base) = match style.as_str() {
        "log10" => (false, false, false, 10.0),
        "log2" => (false, false, false, 2.0),
        "antilog10" => (true, false, false, 10.0),
        "antilog2" => (true, false, false, 2.0),
        "lintolog" => (false, false, true, 2.0),
        "logtolin" => (true, false, true, 2.0),
        "cameralintolog" => (false, true, false, 2.0),
        "cameralogtolin" => (true, true, false, 2.0),
        _ => return Err(format!("Unsupported Log style '{style}'")),
    };
    if camera && version < 2000 {
        return Err(format!("Log style '{style}' requires CTF 2.0 or later"));
    }

    let mut clf_values: [Option<[f64; 6]>; 3] = [None; 3];
    let mut cineon_values: [Option<[f64; 5]>; 3] = [None; 3];
    let mut parameter_kind: Option<QiCutLogParameterKind> = None;
    let mut base_attribute: Option<f64> = None;
    for child in node.children() {
        if child.is_text() && !child.text().unwrap_or_default().trim().is_empty() {
            return Err("Log contains text outside LogParams elements".to_owned());
        }
        if !child.is_element() {
            continue;
        }
        let name = child.tag_name().name();
        if qicut_is_metadata_element(name) {
            continue;
        }
        if !name.eq_ignore_ascii_case("LogParams") {
            return Err(format!("Unsupported <{name}> in Log"));
        }
        let allowed = [
            "channel",
            "logSideSlope",
            "logSideOffset",
            "linSideSlope",
            "linSideOffset",
            "base",
            "linearSlope",
            "linSideBreak",
            "gamma",
            "refWhite",
            "refBlack",
            "highlight",
            "shadow",
        ];
        qicut_validate_operation_attributes(child, &allowed)?;
        if child.children().any(|parameter_child| {
            parameter_child.is_element()
                || (parameter_child.is_text()
                    && !parameter_child.text().unwrap_or_default().trim().is_empty())
        }) {
            return Err("LogParams cannot contain nested data".to_owned());
        }

        let channel = match qicut_attribute(child, "channel") {
            None => None,
            Some(name) if name.eq_ignore_ascii_case("r") => Some(0),
            Some(name) if name.eq_ignore_ascii_case("g") => Some(1),
            Some(name) if name.eq_ignore_ascii_case("b") => Some(2),
            Some(name) => return Err(format!("Unsupported LogParams channel '{name}'")),
        };
        let has_clf_parameter = [
            "linSideSlope",
            "linSideOffset",
            "logSideSlope",
            "logSideOffset",
            "base",
            "linearSlope",
            "linSideBreak",
        ]
        .iter()
        .any(|attribute| qicut_attribute(child, attribute).is_some());
        let has_cineon_parameter = ["gamma", "refWhite", "refBlack", "highlight", "shadow"]
            .iter()
            .any(|attribute| qicut_attribute(child, attribute).is_some());
        let is_clf = version >= 2000 && has_clf_parameter;
        let is_cineon = !(camera || version >= 2000 && format.eq_ignore_ascii_case("clf"))
            && has_cineon_parameter;
        if version >= 2000 && format.eq_ignore_ascii_case("clf") && has_cineon_parameter {
            return Err("CLF 3 LogParams cannot use legacy Cineon attributes".to_owned());
        }
        if is_clf && is_cineon {
            return Err("LogParams cannot mix CLF and Cineon parameter sets".to_owned());
        }
        if camera && has_cineon_parameter {
            return Err("Camera Log styles do not accept Cineon parameters".to_owned());
        }
        if version < 2000 && has_clf_parameter {
            return Err("CLF-style LogParams require CTF 2.0 or later".to_owned());
        }
        let current_kind = if is_clf {
            Some(QiCutLogParameterKind::Clf)
        } else if is_cineon {
            Some(QiCutLogParameterKind::Cineon)
        } else {
            None
        };
        if let Some(current_kind) = current_kind {
            if parameter_kind.is_some_and(|previous| previous != current_kind) {
                return Err("Log cannot mix CLF and Cineon LogParams".to_owned());
            }
            parameter_kind = Some(current_kind);
        }

        if let Some(value) = qicut_parse_optional_numeric_attribute(child, "base")? {
            if base_attribute.is_some_and(|previous| previous != value) {
                return Err("Log base must be identical for all channels".to_owned());
            }
            base_attribute = Some(value);
        }

        let channels = channel.map_or(0..3, |index| index..index + 1);
        if is_cineon {
            let gamma = qicut_parse_optional_numeric_attribute(child, "gamma")?
                .ok_or_else(|| "LogParams requires gamma for Cineon".to_owned())?;
            let reference_white = qicut_parse_optional_numeric_attribute(child, "refWhite")?
                .ok_or_else(|| "LogParams requires refWhite for Cineon".to_owned())?;
            let reference_black = qicut_parse_optional_numeric_attribute(child, "refBlack")?
                .ok_or_else(|| "LogParams requires refBlack for Cineon".to_owned())?;
            let highlight = qicut_parse_optional_numeric_attribute(child, "highlight")?
                .ok_or_else(|| "LogParams requires highlight for Cineon".to_owned())?;
            let shadow = qicut_parse_optional_numeric_attribute(child, "shadow")?
                .ok_or_else(|| "LogParams requires shadow for Cineon".to_owned())?;
            let parameters = [gamma, reference_white, reference_black, highlight, shadow];
            for index in channels {
                cineon_values[index] = Some(parameters);
            }
        } else {
            let log_slope =
                qicut_parse_optional_numeric_attribute(child, "logSideSlope")?.unwrap_or(1.0);
            let log_offset =
                qicut_parse_optional_numeric_attribute(child, "logSideOffset")?.unwrap_or(0.0);
            let linear_slope =
                qicut_parse_optional_numeric_attribute(child, "linSideSlope")?.unwrap_or(1.0);
            let linear_offset =
                qicut_parse_optional_numeric_attribute(child, "linSideOffset")?.unwrap_or(0.0);
            let linear_break = qicut_parse_optional_numeric_attribute(child, "linSideBreak")?;
            let camera_linear_slope = qicut_parse_optional_numeric_attribute(child, "linearSlope")?;
            if !camera && (linear_break.is_some() || camera_linear_slope.is_some()) {
                return Err(
                    "linSideBreak and linearSlope are only valid for camera Log styles".to_owned(),
                );
            }
            if camera && linear_break.is_none() {
                return Err("Camera LogParams require linSideBreak".to_owned());
            }
            let parameters = [
                log_slope,
                log_offset,
                linear_slope,
                linear_offset,
                linear_break.unwrap_or(f64::NAN),
                camera_linear_slope.unwrap_or(f64::NAN),
            ];
            for index in channels {
                clf_values[index] = Some(parameters);
            }
        }
    }

    let mut base = base_attribute.unwrap_or(default_base);
    let channels = if parameter_kind == Some(QiCutLogParameterKind::Cineon) || version < 2000 {
        if camera {
            return Err("Camera Log styles require CTF 2.0 or later CLF parameters".to_owned());
        }
        if cineon_style {
            base = 10.0;
            let results = [0, 1, 2].map(|index| {
                let params = cineon_values[index]
                    .ok_or_else(|| "Cineon Log requires parameters for R, G, and B".to_owned())?;
                qicut_cineon_log_channel(params)
            });
            let [red, green, blue] = results;
            [red?, green?, blue?]
        } else {
            base = default_base;
            [qicut_default_log_channel(); 3]
        }
    } else {
        let channel_params = [0, 1, 2]
            .map(|index| clf_values[index].unwrap_or([1.0, 0.0, 1.0, 0.0, f64::NAN, f64::NAN]));
        if channel_params.iter().any(|params| {
            params
                .iter()
                .any(|value| !value.is_finite() && !value.is_nan())
        }) {
            return Err("LogParams contain a non-finite value".to_owned());
        }
        if channel_params
            .iter()
            .map(|params| (params[4].is_finite(), params[5].is_finite()))
            .any(|shape| {
                shape
                    != (
                        channel_params[0][4].is_finite(),
                        channel_params[0][5].is_finite(),
                    )
            })
        {
            return Err("LogParams must use the same parameter shape for R, G, and B".to_owned());
        }
        if camera && clf_values.iter().any(Option::is_none) {
            return Err("Camera Log requires LogParams for R, G, and B".to_owned());
        }
        let results =
            [0, 1, 2].map(|index| qicut_make_log_channel(channel_params[index], base, camera));
        let [red, green, blue] = results;
        [red?, green?, blue?]
    };
    if !base.is_finite() || base <= 0.0 || base == 1.0 {
        return Err("Log base must be finite, positive, and different from 1".to_owned());
    }
    Ok(QiCutColorTransformOp::Log {
        base,
        reverse,
        camera,
        channels,
    })
}

fn qicut_parse_optional_numeric_attribute(
    node: Node<'_, '_>,
    name: &str,
) -> Result<Option<f64>, String> {
    qicut_attribute(node, name)
        .map(|value| {
            let parsed = qicut_parse_numbers(value, name)?;
            if parsed.len() != 1 || !parsed[0].is_finite() {
                return Err(format!(
                    "<{}> {name} must be one finite number",
                    node.tag_name().name()
                ));
            }
            Ok(parsed[0])
        })
        .transpose()
}

fn qicut_default_log_channel() -> QiCutLogChannel {
    QiCutLogChannel {
        log_slope: 1.0,
        log_offset: 0.0,
        linear_slope: 1.0,
        linear_offset: 0.0,
        linear_break: f64::NAN,
        camera_linear_slope: f64::NAN,
        camera_linear_offset: f64::NAN,
        camera_log_break: f64::NAN,
    }
}

fn qicut_cineon_log_channel(
    [gamma, reference_white, reference_black, highlight, shadow]: [f64; 5],
) -> Result<QiCutLogChannel, String> {
    if gamma <= 0.01 || reference_white <= reference_black || highlight <= shadow {
        return Err("Invalid Cineon Log parameters".to_owned());
    }
    let range = 0.002 * 1023.0;
    let multiplier = range / gamma;
    let temporary = (((reference_black - reference_white) / 1023.0) * multiplier).min(-0.0001);
    let gain = (highlight - shadow) / (1.0 - 10.0_f64.powf(temporary));
    let offset = gain - (highlight - shadow);
    let params = [
        1.0 / multiplier,
        reference_white / 1023.0,
        1.0 / gain,
        (offset - shadow) / gain,
        f64::NAN,
        f64::NAN,
    ];
    qicut_make_log_channel(params, 10.0, false)
}

fn qicut_make_log_channel(
    [
        log_slope,
        log_offset,
        linear_slope,
        linear_offset,
        linear_break,
        explicit_camera_slope,
    ]: [f64; 6],
    base: f64,
    camera: bool,
) -> Result<QiCutLogChannel, String> {
    if log_slope.abs() < 1e-30 || linear_slope.abs() < 1e-30 {
        return Err("Log side slopes cannot be zero".to_owned());
    }
    if !camera {
        return Ok(QiCutLogChannel {
            log_slope,
            log_offset,
            linear_slope,
            linear_offset,
            linear_break: f64::NAN,
            camera_linear_slope: f64::NAN,
            camera_linear_offset: f64::NAN,
            camera_log_break: f64::NAN,
        });
    }
    let toe_input = linear_slope * linear_break + linear_offset;
    if !toe_input.is_finite() || toe_input <= 0.0 {
        return Err("Camera Log linear break must map to a positive log input".to_owned());
    }
    let camera_linear_slope = if explicit_camera_slope.is_nan() {
        (log_slope * linear_slope) / (toe_input * base.ln())
    } else {
        explicit_camera_slope
    };
    if camera_linear_slope.abs() < 1e-30 {
        return Err("Camera Log linear slope cannot be zero".to_owned());
    }
    let camera_log_break = toe_input.log2() * log_slope / base.log2() + log_offset;
    let camera_linear_offset = camera_log_break - camera_linear_slope * linear_break;
    let channel = QiCutLogChannel {
        log_slope,
        log_offset,
        linear_slope,
        linear_offset,
        linear_break,
        camera_linear_slope,
        camera_linear_offset,
        camera_log_break,
    };
    if [camera_linear_slope, camera_log_break, camera_linear_offset]
        .iter()
        .any(|value| !value.is_finite())
    {
        return Err("Camera Log parameters produce a non-finite linear segment".to_owned());
    }
    Ok(channel)
}

fn qicut_apply_log(
    color: &mut [f64; 3],
    base: f64,
    reverse: bool,
    camera: bool,
    channels: &[QiCutLogChannel; 3],
) {
    let log2_base = base.log2();
    for (value, channel) in color.iter_mut().zip(channels) {
        if !reverse {
            if camera && *value < channel.linear_break {
                *value = channel.camera_linear_slope * *value + channel.camera_linear_offset;
            } else {
                let argument = *value * channel.linear_slope + channel.linear_offset;
                let safe_argument = if argument > QICUT_CTF_FLOAT_MIN {
                    argument
                } else {
                    QICUT_CTF_FLOAT_MIN
                };
                *value = safe_argument.log2() * channel.log_slope / log2_base + channel.log_offset;
            }
        } else if camera && *value < channel.camera_log_break {
            *value = (*value - channel.camera_linear_offset) / channel.camera_linear_slope;
        } else {
            *value = (2.0_f64.powf((*value - channel.log_offset) * log2_base / channel.log_slope)
                - channel.linear_offset)
                / channel.linear_slope;
        }
    }
}

fn qicut_parse_exposure_contrast(node: Node<'_, '_>) -> Result<QiCutColorTransformOp, String> {
    qicut_validate_operation_attributes(
        node,
        &["inBitDepth", "outBitDepth", "style", "id", "name"],
    )?;
    let style = qicut_attribute(node, "style")
        .ok_or_else(|| "ExposureContrast requires a style attribute".to_owned())?
        .to_ascii_lowercase();
    let style = match style.as_str() {
        "linear" => QiCutExposureContrastStyle::Linear,
        "linearrev" => QiCutExposureContrastStyle::LinearReverse,
        "video" => QiCutExposureContrastStyle::Video,
        "videorev" => QiCutExposureContrastStyle::VideoReverse,
        "log" => QiCutExposureContrastStyle::Log,
        "logrev" => QiCutExposureContrastStyle::LogReverse,
        _ => return Err(format!("Unsupported ExposureContrast style '{style}'")),
    };

    let mut exposure = 0.0;
    let mut contrast = 1.0;
    let mut gamma = 1.0;
    let mut pivot = 0.18;
    let mut log_exposure_step = 0.088;
    let mut log_mid_gray = 0.435;
    let mut found_params = false;
    for child in node.children() {
        if child.is_text() && !child.text().unwrap_or_default().trim().is_empty() {
            return Err("ExposureContrast contains text outside ECParams".to_owned());
        }
        if !child.is_element() {
            continue;
        }
        let name = child.tag_name().name();
        if qicut_is_metadata_element(name) {
            continue;
        }
        if !name.eq_ignore_ascii_case("ECParams") {
            return Err(format!("Unsupported <{name}> in ExposureContrast"));
        }
        if found_params {
            return Err("ExposureContrast must contain at most one ECParams element".to_owned());
        }
        found_params = true;
        qicut_validate_operation_attributes(
            child,
            &[
                "exposure",
                "contrast",
                "pivot",
                "gamma",
                "logExposureStep",
                "logMidGray",
            ],
        )?;
        if child.children().any(|parameter_child| {
            parameter_child.is_element()
                || (parameter_child.is_text()
                    && !parameter_child.text().unwrap_or_default().trim().is_empty())
        }) {
            return Err("ECParams cannot contain nested data".to_owned());
        }
        exposure = qicut_parse_optional_numeric_attribute(child, "exposure")?
            .ok_or_else(|| "ECParams requires exposure".to_owned())?;
        contrast = qicut_parse_optional_numeric_attribute(child, "contrast")?
            .ok_or_else(|| "ECParams requires contrast".to_owned())?;
        pivot = qicut_parse_optional_numeric_attribute(child, "pivot")?
            .ok_or_else(|| "ECParams requires pivot".to_owned())?;
        gamma = qicut_parse_optional_numeric_attribute(child, "gamma")?.unwrap_or(1.0);
        log_exposure_step =
            qicut_parse_optional_numeric_attribute(child, "logExposureStep")?.unwrap_or(0.088);
        log_mid_gray =
            qicut_parse_optional_numeric_attribute(child, "logMidGray")?.unwrap_or(0.435);
    }
    if [
        exposure,
        contrast,
        gamma,
        pivot,
        log_exposure_step,
        log_mid_gray,
    ]
    .iter()
    .any(|value| !value.is_finite())
    {
        return Err("ExposureContrast parameters must be finite".to_owned());
    }
    Ok(QiCutColorTransformOp::ExposureContrast(
        QiCutExposureContrast {
            style,
            exposure,
            contrast,
            gamma,
            pivot,
            log_exposure_step,
            log_mid_gray,
        },
    ))
}

fn qicut_apply_exposure_contrast(color: &mut [f64; 3], parameters: &QiCutExposureContrast) {
    const MIN_PIVOT: f64 = 0.001;
    const MIN_CONTRAST: f64 = 0.001;
    const VIDEO_OETF_POWER: f64 = 0.546_448_087_431_693_9;
    let round_to_float = |value: f64| value as f32 as f64;
    let max_zero = |value: f64| if value > 0.0 { value } else { 0.0 };

    match parameters.style {
        QiCutExposureContrastStyle::Log | QiCutExposureContrastStyle::LogReverse => {
            let log_pivot = round_to_float(
                ((round_to_float(parameters.pivot.max(MIN_PIVOT)) / 0.18).log2()
                    * parameters.log_exposure_step
                    + parameters.log_mid_gray)
                    .max(0.0),
            );
            if matches!(parameters.style, QiCutExposureContrastStyle::Log) {
                let exposure = round_to_float(parameters.exposure)
                    * round_to_float(parameters.log_exposure_step);
                let contrast =
                    round_to_float((parameters.contrast * parameters.gamma).max(MIN_CONTRAST));
                let offset = (exposure - log_pivot) * contrast + log_pivot;
                for channel in color {
                    *channel = *channel * contrast + offset;
                }
            } else {
                let exposure = round_to_float(parameters.exposure) * round_to_float(0.088);
                let inverse_contrast = round_to_float(
                    (1.0 / (parameters.contrast * parameters.gamma)).max(MIN_CONTRAST),
                );
                let negative_offset = log_pivot - log_pivot * inverse_contrast - exposure;
                for channel in color {
                    *channel = *channel * inverse_contrast + negative_offset;
                }
            }
        }
        QiCutExposureContrastStyle::Linear
        | QiCutExposureContrastStyle::LinearReverse
        | QiCutExposureContrastStyle::Video
        | QiCutExposureContrastStyle::VideoReverse => {
            let is_video = matches!(
                parameters.style,
                QiCutExposureContrastStyle::Video | QiCutExposureContrastStyle::VideoReverse
            );
            let is_reverse = matches!(
                parameters.style,
                QiCutExposureContrastStyle::LinearReverse
                    | QiCutExposureContrastStyle::VideoReverse
            );
            let contrast =
                round_to_float((parameters.contrast * parameters.gamma).max(MIN_CONTRAST));
            let mut exposure = 2.0_f64.powf(round_to_float(parameters.exposure));
            let mut pivot = round_to_float(parameters.pivot.max(MIN_PIVOT));
            if is_video {
                exposure = exposure.powf(VIDEO_OETF_POWER);
                pivot = pivot.powf(VIDEO_OETF_POWER);
            }
            if !is_reverse {
                if contrast == 1.0 {
                    for channel in color {
                        *channel *= exposure;
                    }
                } else {
                    let exposure_over_pivot = exposure / pivot;
                    for channel in color {
                        *channel = max_zero(*channel * exposure_over_pivot).powf(contrast) * pivot;
                    }
                }
            } else if contrast == 1.0 {
                for channel in color {
                    *channel /= exposure;
                }
            } else {
                let inverse_contrast = 1.0 / contrast;
                let pivot_over_exposure = pivot / exposure;
                for channel in color {
                    *channel =
                        max_zero(*channel / pivot).powf(inverse_contrast) * pivot_over_exposure;
                }
            }
        }
    }
}

fn qicut_parse_grading_primary(node: Node<'_, '_>) -> Result<QiCutColorTransformOp, String> {
    qicut_validate_operation_attributes(
        node,
        &["inBitDepth", "outBitDepth", "style", "id", "name"],
    )?;
    let style_value = qicut_attribute(node, "style")
        .ok_or_else(|| "GradingPrimary requires a style attribute".to_owned())?
        .to_ascii_lowercase();
    let (style, inverse) = match style_value.as_str() {
        "linear" => (QiCutGradingPrimaryStyle::Linear, false),
        "linearrev" => (QiCutGradingPrimaryStyle::Linear, true),
        "log" => (QiCutGradingPrimaryStyle::Log, false),
        "logrev" => (QiCutGradingPrimaryStyle::Log, true),
        "video" => (QiCutGradingPrimaryStyle::Video, false),
        "videorev" => (QiCutGradingPrimaryStyle::Video, true),
        _ => return Err(format!("Unsupported GradingPrimary style '{style_value}'")),
    };
    let mut parameters = QiCutGradingPrimary {
        style,
        inverse,
        brightness: [0.0; 4],
        contrast: [1.0; 4],
        gamma: [1.0; 4],
        offset: [0.0; 4],
        exposure: [0.0; 4],
        lift: [0.0; 4],
        gain: [1.0; 4],
        saturation: 1.0,
        pivot: if matches!(style, QiCutGradingPrimaryStyle::Log) {
            -0.2
        } else {
            0.18
        },
        pivot_black: 0.0,
        pivot_white: 1.0,
        clamp_black: f32::MIN as f64,
        clamp_white: f32::MAX as f64,
    };

    for child in node.children() {
        if child.is_text() && !child.text().unwrap_or_default().trim().is_empty() {
            return Err("GradingPrimary contains text outside its parameters".to_owned());
        }
        if !child.is_element() {
            continue;
        }
        let name = child.tag_name().name();
        if qicut_is_metadata_element(name) {
            continue;
        }
        qicut_validate_grading_parameter_leaf(child)?;
        match name.to_ascii_lowercase().as_str() {
            "brightness" => parameters.brightness = qicut_parse_grading_rgbm(child, [0.0; 4])?,
            "contrast" => parameters.contrast = qicut_parse_grading_rgbm(child, [1.0; 4])?,
            "gamma" => parameters.gamma = qicut_parse_grading_rgbm(child, [1.0; 4])?,
            "offset" => parameters.offset = qicut_parse_grading_rgbm(child, [0.0; 4])?,
            "exposure" => parameters.exposure = qicut_parse_grading_rgbm(child, [0.0; 4])?,
            "lift" => parameters.lift = qicut_parse_grading_rgbm(child, [0.0; 4])?,
            "gain" => parameters.gain = qicut_parse_grading_rgbm(child, [1.0; 4])?,
            "saturation" => {
                qicut_validate_operation_attributes(child, &["master"])?;
                parameters.saturation = qicut_parse_finite_f32_attribute(child, "master")?;
            }
            "pivot" => {
                qicut_validate_operation_attributes(child, &["contrast", "black", "white"])?;
                if child.attributes().next().is_none() {
                    return Err("Pivot requires contrast, black, or white".to_owned());
                }
                if let Some(value) = qicut_parse_optional_numeric_attribute(child, "contrast")? {
                    parameters.pivot = qicut_finite_f32(value, "Pivot contrast")?;
                }
                if let Some(value) = qicut_parse_optional_numeric_attribute(child, "black")? {
                    parameters.pivot_black = qicut_finite_f32(value, "Pivot black")?;
                }
                if let Some(value) = qicut_parse_optional_numeric_attribute(child, "white")? {
                    parameters.pivot_white = qicut_finite_f32(value, "Pivot white")?;
                }
            }
            "clamp" => {
                qicut_validate_operation_attributes(child, &["black", "white"])?;
                if child.attributes().next().is_none() {
                    return Err("Clamp requires black or white".to_owned());
                }
                if let Some(value) = qicut_parse_optional_numeric_attribute(child, "black")? {
                    parameters.clamp_black = qicut_finite_f32(value, "Clamp black")?;
                }
                if let Some(value) = qicut_parse_optional_numeric_attribute(child, "white")? {
                    parameters.clamp_white = qicut_finite_f32(value, "Clamp white")?;
                }
            }
            _ => return Err(format!("Unsupported <{name}> inside GradingPrimary")),
        }
    }

    let below_minimum = |values: &[f64; 4]| values.iter().any(|value| *value < 0.009_999);
    if !matches!(style, QiCutGradingPrimaryStyle::Linear) && below_minimum(&parameters.gamma) {
        return Err("GradingPrimary gamma are below lower bound (0.01)".to_owned());
    }
    if matches!(style, QiCutGradingPrimaryStyle::Linear) && below_minimum(&parameters.contrast) {
        return Err("GradingPrimary contrast are below lower bound (0.01)".to_owned());
    }
    if parameters.pivot_white - parameters.pivot_black < 0.009_999 {
        return Err("GradingPrimary black pivot should be smaller than white pivot".to_owned());
    }
    if parameters.clamp_black > parameters.clamp_white {
        return Err("GradingPrimary black clamp should be smaller than white clamp".to_owned());
    }
    Ok(QiCutColorTransformOp::GradingPrimary(parameters))
}

fn qicut_parse_grading_rgb_curve(node: Node<'_, '_>) -> Result<QiCutColorTransformOp, String> {
    qicut_validate_operation_attributes(
        node,
        &[
            "inBitDepth",
            "outBitDepth",
            "style",
            "bypassLinToLog",
            "id",
            "name",
        ],
    )?;
    let style_value = qicut_attribute(node, "style")
        .ok_or_else(|| "GradingRGBCurve requires a style attribute".to_owned())?
        .to_ascii_lowercase();
    let (style, inverse) = match style_value.as_str() {
        "linear" => (QiCutGradingRgbCurveStyle::Linear, false),
        "linearrev" => (QiCutGradingRgbCurveStyle::Linear, true),
        "log" => (QiCutGradingRgbCurveStyle::Log, false),
        "logrev" => (QiCutGradingRgbCurveStyle::Log, true),
        "video" => (QiCutGradingRgbCurveStyle::Video, false),
        "videorev" => (QiCutGradingRgbCurveStyle::Video, true),
        _ => return Err(format!("Unsupported GradingRGBCurve style '{style_value}'")),
    };
    let bypass_linear_to_log = match qicut_attribute(node, "bypassLinToLog") {
        None => false,
        Some(value) if value.eq_ignore_ascii_case("true") => true,
        Some(value) => return Err(format!("Unknown bypassLinToLog value '{value}'")),
    };
    let default_curve = || {
        let points = if matches!(style, QiCutGradingRgbCurveStyle::Linear) {
            vec![[-7.0, -7.0], [0.0, 0.0], [7.0, 7.0]]
        } else {
            vec![[0.0, 0.0], [0.5, 0.5], [1.0, 1.0]]
        };
        QiCutRgbCurve {
            slopes: vec![0.0; points.len()],
            points,
        }
    };
    let mut master = default_curve();
    let mut red = default_curve();
    let mut green = default_curve();
    let mut blue = default_curve();
    let mut seen = [false; 4];
    for child in node.children() {
        if child.is_text() && !child.text().unwrap_or_default().trim().is_empty() {
            return Err("GradingRGBCurve contains text outside its channel curves".to_owned());
        }
        if !child.is_element() {
            continue;
        }
        let name = child.tag_name().name();
        if qicut_is_metadata_element(name) {
            continue;
        }
        let (index, target) = match name.to_ascii_lowercase().as_str() {
            "master" => (0, &mut master),
            "red" => (1, &mut red),
            "green" => (2, &mut green),
            "blue" => (3, &mut blue),
            _ => return Err(format!("Unsupported <{name}> inside GradingRGBCurve")),
        };
        if std::mem::replace(&mut seen[index], true) {
            return Err(format!("GradingRGBCurve contains more than one <{name}>"));
        }
        *target = qicut_parse_grading_curve_channel(child, "GradingRGBCurve")?;
    }
    let transform = qicut_compile_grading_rgb_curve(
        style,
        inverse,
        bypass_linear_to_log,
        &master,
        &red,
        &green,
        &blue,
    )?;
    Ok(QiCutColorTransformOp::GradingRgbCurve(transform))
}

fn qicut_parse_grading_hue_curve(node: Node<'_, '_>) -> Result<QiCutColorTransformOp, String> {
    qicut_validate_operation_attributes(
        node,
        &[
            "inBitDepth",
            "outBitDepth",
            "style",
            "hsyTransform",
            "id",
            "name",
        ],
    )?;
    let style_value = qicut_attribute(node, "style")
        .ok_or_else(|| "GradingHueCurve requires a style attribute".to_owned())?
        .to_ascii_lowercase();
    let (style, inverse) = match style_value.as_str() {
        "linear" => (QiCutGradingHueCurveStyle::Linear, false),
        "linearrev" => (QiCutGradingHueCurveStyle::Linear, true),
        "log" => (QiCutGradingHueCurveStyle::Log, false),
        "logrev" => (QiCutGradingHueCurveStyle::Log, true),
        "video" => (QiCutGradingHueCurveStyle::Video, false),
        "videorev" => (QiCutGradingHueCurveStyle::Video, true),
        _ => return Err(format!("Unsupported GradingHueCurve style '{style_value}'")),
    };
    if inverse {
        return Err(format!(
            "GradingHueCurve inverse style '{style_value}' is not supported by OpenFilm"
        ));
    }
    let hsy = match qicut_attribute(node, "hsyTransform") {
        None => true,
        Some(value) if value.eq_ignore_ascii_case("none") => false,
        Some(value) => {
            return Err(format!(
                "Unknown GradingHueCurve hsyTransform value '{value}'"
            ));
        }
    };
    let mut curves = std::array::from_fn(|index| qicut_default_hue_curve(index, style));
    let mut seen = [false; 8];
    for child in node.children() {
        if child.is_text() && !child.text().unwrap_or_default().trim().is_empty() {
            return Err("GradingHueCurve contains text outside its channels".to_owned());
        }
        if !child.is_element() {
            continue;
        }
        let name = child.tag_name().name();
        if qicut_is_metadata_element(name) {
            continue;
        }
        let index = match name.to_ascii_lowercase().as_str() {
            "huehue" => 0,
            "huesat" => 1,
            "huelum" => 2,
            "lumsat" => 3,
            "satsat" => 4,
            "lumlum" => 5,
            "satlum" => 6,
            "huefx" => 7,
            _ => return Err(format!("Unsupported <{name}> inside GradingHueCurve")),
        };
        if std::mem::replace(&mut seen[index], true) {
            return Err(format!("GradingHueCurve contains more than one <{name}>"));
        }
        curves[index] = qicut_parse_grading_curve_channel(child, "GradingHueCurve")?;
    }
    let transform = qicut_compile_grading_hue_curve(style, hsy, &curves)?;
    Ok(QiCutColorTransformOp::GradingHueCurve(Box::new(transform)))
}

fn qicut_parse_fixed_function(node: Node<'_, '_>) -> Result<QiCutColorTransformOp, String> {
    qicut_validate_operation_attributes(
        node,
        &["inBitDepth", "outBitDepth", "style", "params", "id", "name"],
    )?;
    for child in node.children() {
        if child.is_element()
            || (child.is_text() && !child.text().unwrap_or_default().trim().is_empty())
        {
            return Err("FixedFunction cannot contain nested data".to_owned());
        }
    }
    let style = qicut_attribute(node, "style")
        .ok_or_else(|| "FixedFunction requires a style attribute".to_owned())?;
    let parameters = qicut_attribute(node, "params")
        .map(|value| qicut_parse_numbers(value, "FixedFunction params"))
        .transpose()?
        .unwrap_or_default();
    let transform = qicut_compile_fixed_function(style, &parameters)?;
    Ok(QiCutColorTransformOp::FixedFunction(transform))
}

fn qicut_default_hue_curve(index: usize, style: QiCutGradingHueCurveStyle) -> QiCutRgbCurve {
    let sixths = (0..6)
        .map(|point| f64::from(point as f32 / 6.0))
        .collect::<Vec<_>>();
    let points = match index {
        0 => sixths.iter().map(|value| [*value, *value]).collect(),
        1 | 2 => sixths.iter().map(|value| [*value, 1.0]).collect(),
        3 if style == QiCutGradingHueCurveStyle::Linear => {
            vec![[-7.0, 1.0], [0.0, 1.0], [7.0, 1.0]]
        }
        3 => vec![[0.0, 1.0], [0.5, 1.0], [1.0, 1.0]],
        4 => vec![[0.0, 0.0], [0.5, 0.5], [1.0, 1.0]],
        5 if style == QiCutGradingHueCurveStyle::Linear => {
            vec![[-7.0, -7.0], [0.0, 0.0], [7.0, 7.0]]
        }
        5 => vec![[0.0, 0.0], [0.5, 0.5], [1.0, 1.0]],
        6 => vec![[0.0, 1.0], [0.5, 1.0], [1.0, 1.0]],
        7 => sixths.iter().map(|value| [*value, 0.0]).collect(),
        _ => unreachable!("fixed hue curve index"),
    };
    QiCutRgbCurve {
        slopes: vec![0.0; points.len()],
        points,
    }
}

fn qicut_parse_grading_curve_channel(
    node: Node<'_, '_>,
    operation: &str,
) -> Result<QiCutRgbCurve, String> {
    qicut_validate_operation_attributes(node, &[])?;
    let mut control_points = None;
    let mut slopes = None;
    for child in node.children() {
        if child.is_text() && !child.text().unwrap_or_default().trim().is_empty() {
            return Err(format!(
                "<{operation} {}> contains text outside ControlPoints or Slopes",
                node.tag_name().name()
            ));
        }
        if !child.is_element() {
            continue;
        }
        let name = child.tag_name().name();
        if qicut_is_metadata_element(name) {
            continue;
        }
        if child.children().any(|parameter| parameter.is_element()) {
            return Err(format!(
                "<{operation} {}> cannot contain nested elements",
                child.tag_name().name()
            ));
        }
        if name.eq_ignore_ascii_case("ControlPoints") {
            if control_points.is_some() {
                return Err(format!(
                    "A {operation} channel can have only one ControlPoints"
                ));
            }
            let values = qicut_parse_numbers(&qicut_node_text(child), "ControlPoints")?;
            if values.len() < 4 || values.len() % 2 != 0 {
                return Err(format!(
                    "{operation} ControlPoints needs at least two x/y pairs"
                ));
            }
            if values.len() / 2 > QICUT_GRADING_RGB_CURVE_MAX_CONTROL_POINTS {
                return Err(format!(
                    "{operation} ControlPoints exceeds the {} point limit",
                    QICUT_GRADING_RGB_CURVE_MAX_CONTROL_POINTS
                ));
            }
            let mut points = Vec::with_capacity(values.len() / 2);
            for pair in values.as_chunks::<2>().0 {
                points.push([
                    qicut_finite_f32(pair[0], &format!("{operation} control point x"))?,
                    qicut_finite_f32(pair[1], &format!("{operation} control point y"))?,
                ]);
            }
            control_points = Some(points);
        } else if name.eq_ignore_ascii_case("Slopes") {
            if slopes.is_some() {
                return Err(format!("A {operation} channel can have only one Slopes"));
            }
            let values = qicut_parse_numbers(&qicut_node_text(child), "Slopes")?;
            slopes = Some(
                values
                    .into_iter()
                    .map(|value| qicut_finite_f32(value, &format!("{operation} slope")))
                    .collect::<Result<Vec<_>, _>>()?,
            );
        } else {
            return Err(format!("Unsupported <{name}> inside a {operation} channel"));
        }
    }
    let points =
        control_points.ok_or_else(|| format!("{operation} channel is missing ControlPoints"))?;
    let slopes = slopes.unwrap_or_else(|| vec![0.0; points.len()]);
    if slopes.len() != points.len() {
        return Err(format!("{operation} Slopes count must match ControlPoints"));
    }
    Ok(QiCutRgbCurve { points, slopes })
}

fn qicut_parse_grading_tone(node: Node<'_, '_>) -> Result<QiCutColorTransformOp, String> {
    qicut_validate_operation_attributes(
        node,
        &["inBitDepth", "outBitDepth", "style", "id", "name"],
    )?;
    let style_value = qicut_attribute(node, "style")
        .ok_or_else(|| "GradingTone requires a style attribute".to_owned())?
        .to_ascii_lowercase();
    let (style, inverse) = match style_value.as_str() {
        "linear" => (QiCutGradingToneStyle::Linear, false),
        "linearrev" => (QiCutGradingToneStyle::Linear, true),
        "log" => (QiCutGradingToneStyle::Log, false),
        "logrev" => (QiCutGradingToneStyle::Log, true),
        "video" => (QiCutGradingToneStyle::Video, false),
        "videorev" => (QiCutGradingToneStyle::Video, true),
        _ => return Err(format!("Unsupported GradingTone style '{style_value}'")),
    };
    if inverse {
        return Err(format!(
            "GradingTone inverse style '{style_value}' is not supported by OpenFilm"
        ));
    }
    let zone = |start, width| QiCutGradingToneZone {
        rgbm: [1.0; 4],
        start: start as f32 as f64,
        width: width as f32 as f64,
    };
    let (blacks, shadows, midtones, highlights, whites) = match style {
        QiCutGradingToneStyle::Linear => (
            zone(0.0, 4.0),
            zone(2.0, -7.0),
            zone(0.0, 8.0),
            zone(-2.0, 9.0),
            zone(0.0, 8.0),
        ),
        QiCutGradingToneStyle::Log => (
            zone(0.4, 0.4),
            zone(0.5, 0.0),
            zone(0.4, 0.6),
            zone(0.3, 1.0),
            zone(0.4, 0.5),
        ),
        QiCutGradingToneStyle::Video => (
            zone(0.4, 0.4),
            zone(0.6, 0.0),
            zone(0.4, 0.7),
            zone(0.2, 1.0),
            zone(0.5, 0.5),
        ),
    };
    let mut parameters = QiCutGradingToneParameters {
        style,
        blacks,
        shadows,
        midtones,
        highlights,
        whites,
        s_contrast: 1.0,
    };

    for child in node.children() {
        if child.is_text() && !child.text().unwrap_or_default().trim().is_empty() {
            return Err("GradingTone contains text outside its parameters".to_owned());
        }
        if !child.is_element() {
            continue;
        }
        let name = child.tag_name().name();
        if qicut_is_metadata_element(name) {
            continue;
        }
        qicut_validate_grading_parameter_leaf(child)?;
        match name.to_ascii_lowercase().as_str() {
            "blacks" => {
                parameters.blacks =
                    qicut_parse_grading_tone_zone(child, parameters.blacks, "start", "width")?;
            }
            "shadows" => {
                parameters.shadows =
                    qicut_parse_grading_tone_zone(child, parameters.shadows, "start", "pivot")?;
            }
            "midtones" => {
                parameters.midtones =
                    qicut_parse_grading_tone_zone(child, parameters.midtones, "center", "width")?;
            }
            "highlights" => {
                parameters.highlights =
                    qicut_parse_grading_tone_zone(child, parameters.highlights, "start", "pivot")?;
            }
            "whites" => {
                parameters.whites =
                    qicut_parse_grading_tone_zone(child, parameters.whites, "start", "width")?;
            }
            "scontrast" => {
                qicut_validate_operation_attributes(child, &["master"])?;
                parameters.s_contrast = qicut_parse_finite_f32_attribute(child, "master")?;
            }
            _ => return Err(format!("Unsupported <{name}> inside GradingTone")),
        }
    }

    let outside = |zone: QiCutGradingToneZone, minimum: f64, maximum: f64| {
        zone.rgbm
            .iter()
            .any(|value| *value < minimum - 0.000_001 || *value > maximum + 0.000_001)
    };
    for (name, zone) in [
        ("blacks", parameters.blacks),
        ("midtones", parameters.midtones),
        ("whites", parameters.whites),
    ] {
        if outside(zone, 0.1, 1.9) {
            return Err(format!("GradingTone {name} are outside [0.1, 1.9]"));
        }
        if zone.width < 0.01 - 0.000_001 {
            return Err(format!("GradingTone {name} width is below 0.01"));
        }
    }
    for (name, zone) in [
        ("shadows", parameters.shadows),
        ("highlights", parameters.highlights),
    ] {
        if outside(zone, 0.2, 1.8) {
            return Err(format!("GradingTone {name} are outside [0.2, 1.8]"));
        }
    }
    if parameters.shadows.start < parameters.shadows.width + 0.01 - 0.000_001 {
        return Err("GradingTone shadows start must be above its pivot + 0.01".to_owned());
    }
    if parameters.highlights.start > parameters.highlights.width - 0.01 + 0.000_001 {
        return Err("GradingTone highlights start must be below its pivot - 0.01".to_owned());
    }
    if !parameters.s_contrast.is_finite()
        || !(0.01 - 0.000_001..=1.99 + 0.000_001).contains(&parameters.s_contrast)
    {
        return Err("GradingTone s-contrast is outside [0.01, 1.99]".to_owned());
    }

    Ok(QiCutColorTransformOp::GradingTone(
        qicut_compile_grading_tone(&parameters),
    ))
}

fn qicut_parse_grading_tone_zone(
    node: Node<'_, '_>,
    mut zone: QiCutGradingToneZone,
    start_attribute: &str,
    width_attribute: &str,
) -> Result<QiCutGradingToneZone, String> {
    qicut_validate_operation_attributes(
        node,
        &["rgb", "master", start_attribute, width_attribute],
    )?;
    let rgb = qicut_attribute(node, "rgb")
        .ok_or_else(|| format!("<{}> requires an rgb attribute", node.tag_name().name()))?;
    let values = qicut_parse_numbers(rgb, "GradingTone rgb")?;
    let [red, green, blue]: [f64; 3] = values
        .try_into()
        .map_err(|_| format!("<{}> rgb requires three values", node.tag_name().name()))?;
    zone.rgbm[0] = qicut_finite_f32(red, "GradingTone red")?;
    zone.rgbm[1] = qicut_finite_f32(green, "GradingTone green")?;
    zone.rgbm[2] = qicut_finite_f32(blue, "GradingTone blue")?;
    if qicut_attribute(node, "master").is_some() {
        zone.rgbm[3] = qicut_parse_finite_f32_attribute(node, "master")?;
    }
    zone.start = qicut_parse_finite_f32_attribute(node, start_attribute)?;
    zone.width = qicut_parse_finite_f32_attribute(node, width_attribute)?;
    Ok(zone)
}

fn qicut_parse_grading_rgbm(node: Node<'_, '_>, defaults: [f64; 4]) -> Result<[f64; 4], String> {
    qicut_validate_operation_attributes(node, &["rgb", "master"])?;
    let rgb = qicut_attribute(node, "rgb")
        .ok_or_else(|| format!("<{}> requires an rgb attribute", node.tag_name().name()))?;
    let values = qicut_parse_numbers(rgb, "GradingPrimary rgb")?;
    let [red, green, blue]: [f64; 3] = values
        .try_into()
        .map_err(|_| format!("<{}> rgb requires three values", node.tag_name().name()))?;
    Ok([
        qicut_finite_f32(red, "GradingPrimary red")?,
        qicut_finite_f32(green, "GradingPrimary green")?,
        qicut_finite_f32(blue, "GradingPrimary blue")?,
        qicut_attribute(node, "master")
            .map(|_| qicut_parse_finite_f32_attribute(node, "master"))
            .transpose()?
            .unwrap_or(defaults[3]),
    ])
}

fn qicut_validate_grading_parameter_leaf(node: Node<'_, '_>) -> Result<(), String> {
    if node.children().any(|child| {
        child.is_element()
            || (child.is_text() && !child.text().unwrap_or_default().trim().is_empty())
    }) {
        return Err(format!(
            "<{}> cannot contain nested data",
            node.tag_name().name()
        ));
    }
    Ok(())
}

fn qicut_parse_finite_f32_attribute(node: Node<'_, '_>, name: &str) -> Result<f64, String> {
    let value = qicut_parse_optional_numeric_attribute(node, name)?
        .ok_or_else(|| format!("<{}> requires a {name} attribute", node.tag_name().name()))?;
    qicut_finite_f32(value, name)
}

fn qicut_finite_f32(value: f64, label: &str) -> Result<f64, String> {
    let rounded = value as f32;
    if !value.is_finite() || !rounded.is_finite() {
        return Err(format!("{label} must be a finite 32-bit float"));
    }
    Ok(rounded as f64)
}

fn qicut_apply_grading_primary(color: &mut [f64; 3], parameters: &QiCutGradingPrimary) {
    const RED: [usize; 3] = [0, 1, 2];
    const LUMA: [f64; 3] = [0.2126, 0.7152, 0.0722];
    let sum = |values: &[f64; 4], channel: usize| values[3] + values[channel];
    let product = |values: &[f64; 4], channel: usize| values[3] * values[channel];
    let clamp_all = |rgb: &mut [f64; 3]| {
        for value in rgb {
            *value = value.clamp(parameters.clamp_black, parameters.clamp_white);
        }
    };
    let saturate = |rgb: &mut [f64; 3], amount: f64| {
        if amount == 1.0 {
            return;
        }
        let luma = LUMA[0] * rgb[0] + LUMA[1] * rgb[1] + LUMA[2] * rgb[2];
        for value in rgb {
            *value = luma + amount * (*value - luma);
        }
    };
    let range = parameters.pivot_white - parameters.pivot_black;
    let gamma = |rgb: &mut [f64; 3], exponents: &[f64; 3]| {
        for channel in 0..3 {
            let delta = rgb[channel] - parameters.pivot_black;
            let sign = if delta.is_sign_negative() {
                -range
            } else {
                range
            };
            rgb[channel] =
                (delta.abs() / range).powf(exponents[channel]) * sign + parameters.pivot_black;
        }
    };
    let contrast = |rgb: &mut [f64; 3], slopes: &[f64; 3], pivot: f64| {
        for channel in 0..3 {
            rgb[channel] = (rgb[channel] - pivot) * slopes[channel] + pivot;
        }
    };
    match parameters.style {
        QiCutGradingPrimaryStyle::Log => {
            let brightness =
                RED.map(|channel| sum(&parameters.brightness, channel) * 6.25 / 1023.0);
            let slopes = RED.map(|channel| product(&parameters.contrast, channel));
            let gammas = RED.map(|channel| product(&parameters.gamma, channel));
            let pivot = 0.5 + parameters.pivot * 0.5;
            let inverse_slopes = slopes.map(|value| 1.0 / if value == 0.0 { 1.0 } else { value });
            let forward_gammas = gammas.map(|value| 1.0 / value);
            let gamma_identity = if parameters.inverse {
                gammas.map(|value| value as f32 == 1.0)
            } else {
                forward_gammas.map(|value| value as f32 == 1.0)
            }
            .into_iter()
            .all(|identity| identity);
            if !parameters.inverse {
                for channel in 0..3 {
                    color[channel] += brightness[channel];
                }
                contrast(color, &slopes, pivot);
                if !gamma_identity {
                    gamma(color, &forward_gammas);
                }
                saturate(color, parameters.saturation);
                clamp_all(color);
            } else {
                clamp_all(color);
                saturate(
                    color,
                    1.0 / if parameters.saturation == 0.0 {
                        1.0
                    } else {
                        parameters.saturation
                    },
                );
                if !gamma_identity {
                    gamma(color, &gammas);
                }
                contrast(color, &inverse_slopes, pivot);
                for channel in 0..3 {
                    color[channel] -= brightness[channel];
                }
            }
        }
        QiCutGradingPrimaryStyle::Linear => {
            let offsets = RED.map(|channel| sum(&parameters.offset, channel));
            let exposure = RED.map(|channel| 2.0_f64.powf(sum(&parameters.exposure, channel)));
            let slopes = RED.map(|channel| product(&parameters.contrast, channel));
            let pivot = 0.18 * 2.0_f64.powf(parameters.pivot);
            let inverse_slopes = slopes.map(|value| 1.0 / value);
            let contrast_identity = if parameters.inverse {
                inverse_slopes.map(|value| value as f32 == 1.0)
            } else {
                slopes.map(|value| value as f32 == 1.0)
            }
            .into_iter()
            .all(|identity| identity);
            let linear_contrast = |rgb: &mut [f64; 3], exponents: &[f64; 3]| {
                for channel in 0..3 {
                    let value = rgb[channel];
                    let sign = if value.is_sign_negative() {
                        -pivot
                    } else {
                        pivot
                    };
                    rgb[channel] = (value / pivot).abs().powf(exponents[channel]) * sign;
                }
            };
            if !parameters.inverse {
                for channel in 0..3 {
                    color[channel] = (color[channel] + offsets[channel]) * exposure[channel];
                }
                if !contrast_identity {
                    linear_contrast(color, &slopes);
                }
                saturate(color, parameters.saturation);
                clamp_all(color);
            } else {
                clamp_all(color);
                saturate(
                    color,
                    1.0 / if parameters.saturation == 0.0 {
                        1.0
                    } else {
                        parameters.saturation
                    },
                );
                if !contrast_identity {
                    linear_contrast(color, &inverse_slopes);
                }
                for channel in 0..3 {
                    color[channel] = color[channel] / exposure[channel] - offsets[channel];
                }
            }
        }
        QiCutGradingPrimaryStyle::Video => {
            let offsets = RED
                .map(|channel| sum(&parameters.offset, channel) + sum(&parameters.lift, channel));
            let gains = RED.map(|channel| {
                let gain = product(&parameters.gain, channel);
                if gain == 0.0 { 1.0 } else { gain }
            });
            let lifts = RED.map(|channel| sum(&parameters.lift, channel));
            let gammas = RED.map(|channel| product(&parameters.gamma, channel));
            let forward_gammas = gammas.map(|value| 1.0 / value);
            let forward_slopes = RED.map(|channel| {
                let denominator = parameters.pivot_white / gains[channel] + lifts[channel]
                    - parameters.pivot_black;
                range / if denominator == 0.0 { 1.0 } else { denominator }
            });
            let inverse_slopes = RED.map(|channel| {
                (parameters.pivot_white / gains[channel]
                    + (lifts[channel] - parameters.pivot_black))
                    / range
            });
            let gamma_identity = if parameters.inverse {
                gammas.map(|value| value as f32 == 1.0)
            } else {
                forward_gammas.map(|value| value as f32 == 1.0)
            }
            .into_iter()
            .all(|identity| identity);
            if !parameters.inverse {
                for channel in 0..3 {
                    color[channel] += offsets[channel];
                }
                contrast(color, &forward_slopes, parameters.pivot_black);
                if !gamma_identity {
                    gamma(color, &forward_gammas);
                }
                saturate(color, parameters.saturation);
                clamp_all(color);
            } else {
                clamp_all(color);
                saturate(
                    color,
                    1.0 / if parameters.saturation == 0.0 {
                        1.0
                    } else {
                        parameters.saturation
                    },
                );
                if !gamma_identity {
                    gamma(color, &gammas);
                }
                contrast(color, &inverse_slopes, parameters.pivot_black);
                for channel in 0..3 {
                    color[channel] -= offsets[channel];
                }
            }
        }
    }
}

fn qicut_parse_lut3d(
    node: Node<'_, '_>,
    output_maximum: f64,
) -> Result<QiCutColorTransformOp, String> {
    qicut_validate_lut_attributes(node)?;
    let interpolation = qicut_attribute(node, "interpolation").unwrap_or("trilinear");
    let tetrahedral = if interpolation.eq_ignore_ascii_case("tetrahedral") {
        true
    } else if interpolation.eq_ignore_ascii_case("trilinear") {
        false
    } else {
        return Err(format!("Unknown LUT3D interpolation '{interpolation}'"));
    };
    let (dimensions, values) = qicut_read_single_array(node, "LUT3D")?;
    if dimensions.len() != 4
        || dimensions[0] < 2
        || dimensions[0] > QICUT_CTF_LUT_MAX_EDGE
        || dimensions[1..3] != [dimensions[0], dimensions[0]]
        || dimensions[3] != 3
    {
        return Err(format!(
            "LUT3D Array dim must be N N N 3 with N from 2 to {QICUT_CTF_LUT_MAX_EDGE}"
        ));
    }
    let edge = dimensions[0];
    if values.len() != edge.pow(3) * 3 {
        return Err(format!(
            "LUT3D Array requires {} values but contains {}",
            edge.pow(3) * 3,
            values.len()
        ));
    }
    let mut normalized = Vec::with_capacity(values.len());
    for value in values {
        let value = (value / output_maximum) as f32 as f64;
        if !value.is_finite() || value.abs() > 1_000_000.0 {
            return Err("LUT3D contains a non-finite or out-of-range value".to_owned());
        }
        normalized.push(value);
    }
    Ok(QiCutColorTransformOp::Lut3d {
        edge,
        values: normalized,
        tetrahedral,
    })
}

fn qicut_parse_lut1d(
    node: Node<'_, '_>,
    output_maximum: f64,
    version: u32,
) -> Result<QiCutColorTransformOp, String> {
    qicut_validate_operation_attributes(
        node,
        &[
            "inBitDepth",
            "outBitDepth",
            "interpolation",
            "halfDomain",
            "rawHalfs",
            "hueAdjust",
            "id",
            "name",
        ],
    )?;
    if qicut_attribute(node, "interpolation")
        .is_some_and(|interpolation| !interpolation.eq_ignore_ascii_case("linear"))
    {
        return Err("LUT1D interpolation must be linear".to_owned());
    }
    let parse_true_flag = |name: &str| -> Result<bool, String> {
        match qicut_attribute(node, name) {
            Some(value) if value.eq_ignore_ascii_case("true") => Ok(true),
            Some(_) => Err(format!(
                "LUT1D attribute '{name}' must be true when present"
            )),
            None => Ok(false),
        }
    };
    let half_domain = parse_true_flag("halfDomain")?;
    let raw_halfs = parse_true_flag("rawHalfs")?;
    let hue_adjust = if version >= 1004 {
        match qicut_attribute(node, "hueAdjust") {
            Some(value) if value.eq_ignore_ascii_case("dw3") => true,
            Some(value) => {
                return Err(format!(
                    "LUT1D hueAdjust must be 'dw3' for transform version 1.4 or newer (found '{value}')"
                ));
            }
            None => false,
        }
    } else {
        false
    };

    let (dimensions, values) = qicut_read_single_array_with_max_dimension(node, "LUT1D", 300_000)?;
    if dimensions.len() != 2
        || !(2..=300_000).contains(&dimensions[0])
        || !matches!(dimensions[1], 1 | 3)
    {
        return Err("LUT1D Array dim must be N 1 or N 3 with N from 2 to 300000".to_owned());
    }
    let size = dimensions[0];
    let components = dimensions[1];
    if half_domain && size != 65_536 {
        return Err("A half-domain LUT1D must have 65536 entries".to_owned());
    }
    if values.len() != size * components {
        return Err(format!(
            "LUT1D Array requires {} values but contains {}",
            size * components,
            values.len()
        ));
    }
    let mut normalized = Vec::with_capacity(values.len());
    for value in values {
        let decoded = if raw_halfs {
            if !(0.0..=65_535.0).contains(&value) || value.fract() != 0.0 {
                return Err(
                    "LUT1D rawHalfs entries must be 16-bit unsigned integer bit patterns"
                        .to_owned(),
                );
            }
            qicut_half_to_float(value as u16)
        } else {
            value
        };
        let value = (decoded / output_maximum) as f32 as f64;
        if (!raw_halfs && !value.is_finite()) || (value.is_finite() && value.abs() > 1_000_000.0) {
            return Err("LUT1D contains a non-finite or out-of-range value".to_owned());
        }
        normalized.push(value);
    }
    Ok(QiCutColorTransformOp::Lut1d {
        size,
        components,
        values: normalized,
        half_domain,
        hue_adjust,
    })
}

fn qicut_parse_bit_depth(depth: &str) -> Option<f64> {
    match depth.to_ascii_lowercase().as_str() {
        "8i" => Some(255.0),
        "10i" => Some(1023.0),
        "12i" => Some(4095.0),
        "16i" => Some(65535.0),
        "16f" | "32f" => Some(1.0),
        _ => None,
    }
}

fn qicut_validate_operation_attributes(node: Node<'_, '_>, allowed: &[&str]) -> Result<(), String> {
    for attribute in node.attributes() {
        if !allowed
            .iter()
            .any(|name| attribute.name().eq_ignore_ascii_case(name))
        {
            return Err(format!(
                "Unsupported {} attribute '{}'",
                node.tag_name().name(),
                attribute.name()
            ));
        }
    }
    Ok(())
}

fn qicut_read_single_array(
    node: Node<'_, '_>,
    owner: &str,
) -> Result<(Vec<usize>, Vec<f64>), String> {
    qicut_read_single_array_with_max_dimension(node, owner, 129)
}

fn qicut_read_single_array_with_max_dimension(
    node: Node<'_, '_>,
    owner: &str,
    max_dimension: usize,
) -> Result<(Vec<usize>, Vec<f64>), String> {
    let mut array = None;
    for child in node.children() {
        if child.is_text() && !child.text().unwrap_or_default().trim().is_empty() {
            return Err(format!("{owner} contains text outside its Array"));
        }
        if !child.is_element() {
            continue;
        }
        let name = child.tag_name().name();
        if qicut_is_metadata_element(name) {
            continue;
        }
        if !name.eq_ignore_ascii_case("Array") {
            return Err(format!("Unsupported <{name}> inside {owner}"));
        }
        if array.replace(child).is_some() {
            return Err(format!("{owner} must contain exactly one Array"));
        }
    }
    let array = array.ok_or_else(|| format!("{owner} is missing its Array"))?;
    qicut_validate_array_attributes(array)?;
    let dimension_text = qicut_attribute(array, "dim")
        .ok_or_else(|| format!("{owner} Array requires a dim attribute"))?;
    let dimension_values = qicut_parse_numbers(dimension_text, "Array dim")?;
    if dimension_values.is_empty()
        || dimension_values.iter().any(|value| {
            !value.is_finite()
                || *value < 1.0
                || *value > max_dimension as f64
                || value.fract() != 0.0
        })
    {
        return Err(format!("{owner} Array has invalid dimensions"));
    }
    let dimensions = dimension_values
        .into_iter()
        .map(|value| value as usize)
        .collect();
    let mut text = String::new();
    for child in array.children() {
        if child.is_text() {
            text.push_str(child.text().unwrap_or_default());
        } else if child.is_element() {
            return Err(format!("{owner} Array cannot contain nested elements"));
        }
    }
    let values = qicut_parse_numbers(&text, "Array")?;
    if values
        .iter()
        .any(|value| !value.is_finite() || value.abs() > 1_000_000.0)
    {
        return Err(format!(
            "{owner} Array contains a non-finite or out-of-range value"
        ));
    }
    Ok((dimensions, values))
}

fn qicut_range_value(node: Node<'_, '_>, name: &str) -> Result<Option<f64>, String> {
    let mut result = None;
    for child in node.children().filter(|child| child.is_element()) {
        if child.tag_name().name().eq_ignore_ascii_case(name) {
            if result.is_some() {
                return Err(format!("Range repeats <{name}>"));
            }
            result = Some(qicut_read_single_number(child, name)?);
        } else if !qicut_is_metadata_element(child.tag_name().name()) {
            let allowed = ["minInValue", "maxInValue", "minOutValue", "maxOutValue"]
                .iter()
                .any(|allowed| child.tag_name().name().eq_ignore_ascii_case(allowed));
            if !allowed {
                return Err(format!(
                    "Unsupported Range child <{}>",
                    child.tag_name().name()
                ));
            }
        }
    }
    Ok(result)
}

fn qicut_read_single_number(node: Node<'_, '_>, label: &str) -> Result<f64, String> {
    let values = qicut_parse_numbers(&qicut_node_text(node), label)?;
    if values.len() != 1 || !values[0].is_finite() {
        return Err(format!("{label} requires one finite value"));
    }
    Ok(values[0])
}

fn qicut_read_triple(node: Node<'_, '_>, label: &str) -> Result<[f64; 3], String> {
    let values = qicut_parse_numbers(&qicut_node_text(node), label)?;
    let triple: [f64; 3] = values
        .try_into()
        .map_err(|_| format!("{label} requires three values"))?;
    if triple.iter().any(|value| !value.is_finite()) {
        return Err(format!("{label} requires finite values"));
    }
    Ok(triple)
}

fn qicut_node_text(node: Node<'_, '_>) -> String {
    node.children()
        .filter(|child| child.is_text())
        .filter_map(|child| child.text())
        .collect()
}

fn qicut_apply_cdl(
    color: &mut [f64; 3],
    reverse: bool,
    clamp: bool,
    slope: &[f64; 3],
    offset: &[f64; 3],
    power: &[f64; 3],
    saturation: f64,
) {
    let clamp01 = |value: f64| value.clamp(0.0, 1.0);
    let saturate = |value: &mut [f64; 3], amount: f64| {
        let luma = 0.2126 * value[0] + 0.7152 * value[1] + 0.0722 * value[2];
        for channel in value {
            *channel = luma + amount * (*channel - luma);
        }
    };
    if !reverse {
        for channel in 0..3 {
            color[channel] = color[channel] * slope[channel] + offset[channel];
            color[channel] = if clamp {
                clamp01(color[channel]).powf(power[channel])
            } else if color[channel].is_nan() {
                0.0
            } else if color[channel] < 0.0 {
                color[channel]
            } else {
                color[channel].powf(power[channel])
            };
        }
        saturate(color, saturation);
        if clamp {
            for channel in color {
                *channel = clamp01(*channel);
            }
        }
        return;
    }

    if clamp {
        for channel in color.iter_mut() {
            *channel = clamp01(*channel);
        }
    }
    let reciprocal = |value: f64| 1.0 / value.max(0.01);
    saturate(color, reciprocal(saturation));
    for channel in 0..3 {
        let inverse_power = reciprocal(power[channel]);
        color[channel] = if clamp {
            clamp01(color[channel]).powf(inverse_power)
        } else if color[channel].is_nan() {
            0.0
        } else if color[channel] < 0.0 {
            color[channel]
        } else {
            color[channel].powf(inverse_power)
        };
        color[channel] = (color[channel] - offset[channel]) * reciprocal(slope[channel]);
        if clamp {
            color[channel] = clamp01(color[channel]);
        }
    }
}

fn qicut_order_channels(color: [f64; 3]) -> [usize; 3] {
    const ORDER: [usize; 12] = [2, 1, 0, 2, 1, 0, 2, 1, 2, 0, 1, 2];
    let index = (if color[0] > color[1] { 5 } else { 0 })
        + (if color[1] > color[2] { 4 } else { 0 })
        - (if color[0] > color[2] { 3 } else { 0 })
        + 3;
    [ORDER[index], ORDER[index + 1], ORDER[index + 2]]
}

fn qicut_sample_lut1d(
    size: usize,
    components: usize,
    values: &[f64],
    channel: usize,
    input: f64,
) -> f64 {
    let last = (size - 1) as f64;
    let position = (input * last).clamp(0.0, last);
    let low = position.floor() as usize;
    let high = position.ceil() as usize;
    let component = if components == 1 { 0 } else { channel };
    let low_value = values[low * components + component];
    let high_value = values[high * components + component];
    (low_value - high_value) * (high as f64 - position) + high_value
}

fn qicut_sample_half_domain_lut1d(
    components: usize,
    values: &[f64],
    channel: usize,
    input: f64,
) -> f64 {
    const HALF_MAX_BITS: u16 = 0x7bff;
    let mut value = f64::from(input as f32);
    let mut bits = qicut_float_to_half(value);
    if bits & 0x7fff == 0x7c00 {
        bits = (bits & 0x8000) | HALF_MAX_BITS;
        value = qicut_half_to_float(bits);
    }
    let (low, high) = if qicut_half_to_float(bits).abs() > value.abs() {
        (bits.wrapping_sub(1), bits)
    } else {
        let mut high = bits.wrapping_add(1);
        if high & 0x7fff == 0x7c00 {
            high = (high & 0x8000) | HALF_MAX_BITS;
            value = qicut_half_to_float(high);
        }
        (bits, high)
    };
    let low_value = qicut_half_to_float(low);
    let high_value = qicut_half_to_float(high);
    let mut fraction = (value - low_value) / (high_value - low_value);
    if fraction.is_nan() {
        fraction = 0.0;
    }
    let component = if components == 1 { 0 } else { channel };
    let low_sample = values[usize::from(low) * components + component];
    let high_sample = values[usize::from(high) * components + component];
    (low_sample - high_sample) * (1.0 - fraction) + high_sample
}

fn qicut_float_to_half(value: f64) -> u16 {
    let bits = (value as f32).to_bits();
    let sign = ((bits >> 16) & 0x8000) as u16;
    let exponent = ((bits >> 23) & 0xff) as i32;
    let mantissa = bits & 0x7f_ffff;
    if exponent == 0xff {
        return sign | 0x7c00 | if mantissa == 0 { 0 } else { 0x0200 };
    }
    let half_exponent = exponent - 127 + 15;
    if half_exponent >= 31 {
        return sign | 0x7c00;
    }
    if half_exponent <= 0 {
        if half_exponent < -10 {
            return sign;
        }
        let significand = mantissa | 0x80_0000;
        let shift = (14 - half_exponent) as u32;
        let mut half_mantissa = significand >> shift;
        let remainder = significand & ((1_u32 << shift) - 1);
        let halfway = 1_u32 << (shift - 1);
        if remainder > halfway || (remainder == halfway && half_mantissa & 1 != 0) {
            half_mantissa += 1;
        }
        return sign | half_mantissa as u16;
    }
    let mut half = ((half_exponent as u32) << 10) | (mantissa >> 13);
    let remainder = mantissa & 0x1fff;
    if remainder > 0x1000 || (remainder == 0x1000 && half & 1 != 0) {
        half += 1;
    }
    sign | half as u16
}

fn qicut_half_to_float(bits: u16) -> f64 {
    let sign = if bits & 0x8000 == 0 { 1.0 } else { -1.0 };
    let exponent = (bits >> 10) & 0x1f;
    let mantissa = bits & 0x03ff;
    if exponent == 0 {
        return sign * f64::from(mantissa) * 2.0_f64.powi(-24);
    }
    if exponent == 0x1f {
        return if mantissa == 0 {
            sign * f64::INFINITY
        } else {
            f64::NAN
        };
    }
    sign * (1.0 + f64::from(mantissa) / 1024.0) * 2.0_f64.powi(i32::from(exponent) - 15)
}

fn qicut_sample_lut3d(edge: usize, values: &[f64], tetrahedral: bool, color: [f64; 3]) -> [f64; 3] {
    let last = (edge - 1) as f64;
    let coordinates = color.map(|value| (value * last).clamp(0.0, last));
    let low = coordinates.map(|value| value.floor() as usize);
    let high = coordinates.map(|value| value.ceil() as usize);
    let fraction = [
        coordinates[0] - low[0] as f64,
        coordinates[1] - low[1] as f64,
        coordinates[2] - low[2] as f64,
    ];
    let index =
        |red: usize, green: usize, blue: usize| (red * edge * edge + green * edge + blue) * 3;
    let mut output = [0.0; 3];
    if tetrahedral {
        let [fx, fy, fz] = fraction;
        let (corner1, corner2, weights) = if fx > fy {
            if fy > fz {
                (
                    [high[0], low[1], low[2]],
                    [high[0], high[1], low[2]],
                    [1.0 - fx, fx - fy, fy - fz, fz],
                )
            } else if fx > fz {
                (
                    [high[0], low[1], low[2]],
                    [high[0], low[1], high[2]],
                    [1.0 - fx, fx - fz, fz - fy, fy],
                )
            } else {
                (
                    [low[0], low[1], high[2]],
                    [high[0], low[1], high[2]],
                    [1.0 - fz, fz - fx, fx - fy, fy],
                )
            }
        } else if fz > fy {
            (
                [low[0], low[1], high[2]],
                [low[0], high[1], high[2]],
                [1.0 - fz, fz - fy, fy - fx, fx],
            )
        } else if fz > fx {
            (
                [low[0], high[1], low[2]],
                [low[0], high[1], high[2]],
                [1.0 - fy, fy - fz, fz - fx, fx],
            )
        } else {
            (
                [low[0], high[1], low[2]],
                [high[0], high[1], low[2]],
                [1.0 - fy, fy - fx, fx - fz, fz],
            )
        };
        let corners = [
            index(low[0], low[1], low[2]),
            index(corner1[0], corner1[1], corner1[2]),
            index(corner2[0], corner2[1], corner2[2]),
            index(high[0], high[1], high[2]),
        ];
        for channel in 0..3 {
            for corner in 0..4 {
                output[channel] += weights[corner] * values[corners[corner] + channel];
            }
        }
        return output;
    }

    let at = |red, green, blue, channel| values[index(red, green, blue) + channel];
    for (channel, output_channel) in output.iter_mut().enumerate() {
        let mut interpolate_blue = [[0.0; 2]; 2];
        for (red_side, row) in interpolate_blue.iter_mut().enumerate() {
            for (green_side, value) in row.iter_mut().enumerate() {
                let red = if red_side == 0 { low[0] } else { high[0] };
                let green = if green_side == 0 { low[1] } else { high[1] };
                *value = at(red, green, low[2], channel) * (1.0 - fraction[2])
                    + at(red, green, high[2], channel) * fraction[2];
            }
        }
        let low_red =
            interpolate_blue[0][0] * (1.0 - fraction[1]) + interpolate_blue[0][1] * fraction[1];
        let high_red =
            interpolate_blue[1][0] * (1.0 - fraction[1]) + interpolate_blue[1][1] * fraction[1];
        *output_channel = low_red * (1.0 - fraction[0]) + high_red * fraction[0];
    }
    output
}

fn qicut_parse_numbers(input: &str, label: &str) -> Result<Vec<f64>, String> {
    input
        .split(|character: char| character.is_ascii_whitespace() || character == ',')
        .filter(|token| !token.is_empty())
        .map(|token| {
            token
                .parse::<f64>()
                .map_err(|_| format!("{label} contains an invalid number '{token}'"))
        })
        .collect()
}

fn qicut_attribute<'a>(node: Node<'a, 'a>, name: &str) -> Option<&'a str> {
    node.attributes()
        .find(|attribute| attribute.name().eq_ignore_ascii_case(name))
        .map(|attribute| attribute.value())
}

fn qicut_validate_lut_attributes(node: Node<'_, '_>) -> Result<(), String> {
    for attribute in node.attributes() {
        if !["inBitDepth", "outBitDepth", "interpolation", "id", "name"]
            .iter()
            .any(|name| attribute.name().eq_ignore_ascii_case(name))
        {
            return Err(format!(
                "Unsupported LUT3D attribute '{}'; refusing to drop transform metadata",
                attribute.name()
            ));
        }
    }
    Ok(())
}

fn qicut_validate_array_attributes(node: Node<'_, '_>) -> Result<(), String> {
    for attribute in node.attributes() {
        if !attribute.name().eq_ignore_ascii_case("dim") {
            return Err(format!(
                "Unsupported LUT3D Array attribute '{}'; refusing to drop array semantics",
                attribute.name()
            ));
        }
    }
    Ok(())
}

fn qicut_is_metadata_element(name: &str) -> bool {
    [
        "Description",
        "InputDescriptor",
        "OutputDescriptor",
        "Info",
        "Id",
        "DynamicParameter",
    ]
    .iter()
    .any(|metadata| name.eq_ignore_ascii_case(metadata))
}
