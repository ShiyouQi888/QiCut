//! CSS Color 4 parsing and sRGB conversion shared by QiCut project, import, and rendering.

const QICUT_CSS_NAMED_COLORS: &str = "aliceblue=f0f8ff antiquewhite=faebd7 aqua=00ffff aquamarine=7fffd4 azure=f0ffff beige=f5f5dc bisque=ffe4c4 black=000000 blanchedalmond=ffebcd blue=0000ff blueviolet=8a2be2 brown=a52a2a burlywood=deb887 cadetblue=5f9ea0 chartreuse=7fff00 chocolate=d2691e coral=ff7f50 cornflowerblue=6495ed cornsilk=fff8dc crimson=dc143c cyan=00ffff darkblue=00008b darkcyan=008b8b darkgoldenrod=b8860b darkgray=a9a9a9 darkgreen=006400 darkgrey=a9a9a9 darkkhaki=bdb76b darkmagenta=8b008b darkolivegreen=556b2f darkorange=ff8c00 darkorchid=9932cc darkred=8b0000 darksalmon=e9967a darkseagreen=8fbc8f darkslateblue=483d8b darkslategray=2f4f4f darkslategrey=2f4f4f darkturquoise=00ced1 darkviolet=9400d3 deeppink=ff1493 deepskyblue=00bfff dimgray=696969 dimgrey=696969 dodgerblue=1e90ff firebrick=b22222 floralwhite=fffaf0 forestgreen=228b22 fuchsia=ff00ff gainsboro=dcdcdc ghostwhite=f8f8ff gold=ffd700 goldenrod=daa520 gray=808080 green=008000 greenyellow=adff2f grey=808080 honeydew=f0fff0 hotpink=ff69b4 indianred=cd5c5c indigo=4b0082 ivory=fffff0 khaki=f0e68c lavender=e6e6fa lavenderblush=fff0f5 lawngreen=7cfc00 lemonchiffon=fffacd lightblue=add8e6 lightcoral=f08080 lightcyan=e0ffff lightgoldenrodyellow=fafad2 lightgray=d3d3d3 lightgreen=90ee90 lightgrey=d3d3d3 lightpink=ffb6c1 lightsalmon=ffa07a lightseagreen=20b2aa lightskyblue=87cefa lightslategray=778899 lightslategrey=778899 lightsteelblue=b0c4de lightyellow=ffffe0 lime=00ff00 limegreen=32cd32 linen=faf0e6 magenta=ff00ff maroon=800000 mediumaquamarine=66cdaa mediumblue=0000cd mediumorchid=ba55d3 mediumpurple=9370db mediumseagreen=3cb371 mediumslateblue=7b68ee mediumspringgreen=00fa9a mediumturquoise=48d1cc mediumvioletred=c71585 midnightblue=191970 mintcream=f5fffa mistyrose=ffe4e1 moccasin=ffe4b5 navajowhite=ffdead navy=000080 oldlace=fdf5e6 olive=808000 olivedrab=6b8e23 orange=ffa500 orangered=ff4500 orchid=da70d6 palegoldenrod=eee8aa palegreen=98fb98 paleturquoise=afeeee palevioletred=db7093 papayawhip=ffefd5 peachpuff=ffdab9 peru=cd853f pink=ffc0cb plum=dda0dd powderblue=b0e0e6 purple=800080 rebeccapurple=663399 red=ff0000 rosybrown=bc8f8f royalblue=4169e1 saddlebrown=8b4513 salmon=fa8072 sandybrown=f4a460 seagreen=2e8b57 seashell=fff5ee sienna=a0522d silver=c0c0c0 skyblue=87ceeb slateblue=6a5acd slategray=708090 slategrey=708090 snow=fffafa springgreen=00ff7f steelblue=4682b4 tan=d2b48c teal=008080 thistle=d8bfd8 tomato=ff6347 turquoise=40e0d0 violet=ee82ee wheat=f5deb3 white=ffffff whitesmoke=f5f5f5 yellow=ffff00 yellowgreen=9acd32";

/// Return the canonical six-digit sRGB hex value for a CSS named color.
pub fn qicut_css_named_color_hex(value: &str) -> Option<&'static str> {
    QICUT_CSS_NAMED_COLORS
        .split_ascii_whitespace()
        .find_map(|entry| {
            let (name, hex) = entry.split_once('=')?;
            name.eq_ignore_ascii_case(value).then_some(hex)
        })
}

/// Parse a CSS named color or hexadecimal color into sRGB RGBA bytes.
pub fn qicut_css_color_rgba(value: &str) -> Option<[u8; 4]> {
    let color = qicut_css_color_srgb_rgba(value)?;
    Some(color.map(|component| (component.clamp(0.0, 1.0) * 255.0).round() as u8))
}

/// Parse a supported CSS Color 4 value and convert it to clipped sRGB components.
///
/// Alpha and color coordinates use the CSS `none` value as zero. Omitted alpha is opaque.
pub fn qicut_css_color_srgb_rgba(value: &str) -> Option<[f64; 4]> {
    let value = value.trim();
    if value.eq_ignore_ascii_case("transparent") {
        return Some([0.0, 0.0, 0.0, 0.0]);
    }
    if let Some(hex) = value
        .strip_prefix('#')
        .or_else(|| qicut_css_named_color_hex(value))
    {
        let byte = |index: usize| -> Option<f64> {
            Some(f64::from(u8::from_str_radix(hex.get(index..index + 2)?, 16).ok()?) / 255.0)
        };
        let nibble = |index: usize| -> Option<f64> {
            Some(
                f64::from(u8::from_str_radix(&hex.get(index..index + 1)?.repeat(2), 16).ok()?)
                    / 255.0,
            )
        };
        return match hex.len() {
            3 => Some([nibble(0)?, nibble(1)?, nibble(2)?, 1.0]),
            4 => Some([nibble(0)?, nibble(1)?, nibble(2)?, nibble(3)?]),
            6 => Some([byte(0)?, byte(2)?, byte(4)?, 1.0]),
            8 => Some([byte(0)?, byte(2)?, byte(4)?, byte(6)?]),
            _ => None,
        };
    }
    qicut_css_function_color_srgb_rgba(value)
}

/// Convert a CSS color into the canonical hexadecimal form used by project color fields.
pub fn qicut_css_color_to_hex(value: &str) -> Option<String> {
    let rgba = qicut_css_color_rgba(value)?;
    if rgba[3] == u8::MAX {
        Some(format!("#{:02X}{:02X}{:02X}", rgba[0], rgba[1], rgba[2]))
    } else {
        Some(format!(
            "#{:02X}{:02X}{:02X}{:02X}",
            rgba[0], rgba[1], rgba[2], rgba[3]
        ))
    }
}

fn qicut_css_function_color_srgb_rgba(value: &str) -> Option<[f64; 4]> {
    let open = value.find('(')?;
    if !value.ends_with(')') {
        return None;
    }
    let function = value[..open].trim().to_ascii_lowercase();
    let arguments = value.get(open + 1..value.len() - 1)?.trim();
    let (component_source, alpha_source) =
        if let Some((components, alpha)) = arguments.split_once('/') {
            (components.trim(), Some(alpha.trim()))
        } else if arguments.contains(',') {
            let comma_components = arguments.split(',').map(str::trim).collect::<Vec<_>>();
            let legacy_alpha =
                matches!(function.as_str(), "rgba" | "hsla") && comma_components.len() == 4;
            let alpha = legacy_alpha.then(|| *comma_components.last().unwrap_or(&""));
            let components = if legacy_alpha {
                &comma_components[..3]
            } else {
                comma_components.as_slice()
            };
            if components.iter().any(|component| component.is_empty()) {
                return None;
            }
            let normalized = components.join(" ");
            let rgb = qicut_css_color_function_rgb(&function, &normalized)?;
            let alpha = match alpha {
                Some(alpha) => qicut_css_color_alpha_component(alpha)?,
                None => 1.0,
            };
            return Some([rgb[0], rgb[1], rgb[2], alpha]);
        } else {
            (arguments, None)
        };
    let components = component_source
        .split_ascii_whitespace()
        .collect::<Vec<_>>();
    if components.is_empty() {
        return None;
    }
    let rgb = qicut_css_color_function_rgb(&function, &components.join(" "))?;
    let alpha = match alpha_source {
        Some(alpha) => qicut_css_color_alpha_component(alpha)?,
        None => 1.0,
    };
    Some([rgb[0], rgb[1], rgb[2], alpha])
}

fn qicut_css_color_function_rgb(function: &str, components: &str) -> Option<[f64; 3]> {
    let components = components.split_ascii_whitespace().collect::<Vec<_>>();
    match function {
        "rgb" | "rgba" if components.len() == 3 => Some([
            qicut_css_rgb_component(components[0])?,
            qicut_css_rgb_component(components[1])?,
            qicut_css_rgb_component(components[2])?,
        ]),
        "hsl" | "hsla" if components.len() == 3 => {
            let hue = qicut_css_color_hue(components[0])?;
            let saturation = qicut_css_color_percent(components[1])?;
            let lightness = qicut_css_color_percent(components[2])?;
            Some(qicut_css_hsl_to_rgb(hue, saturation, lightness))
        }
        "hwb" if components.len() == 3 => {
            let hue = qicut_css_color_hue(components[0])?;
            let whiteness = qicut_css_color_percent(components[1])?;
            let blackness = qicut_css_color_percent(components[2])?;
            let pure_hue = qicut_css_hsl_to_rgb(hue, 1.0, 0.5);
            let sum = whiteness + blackness;
            if sum >= 1.0 {
                Some([whiteness / sum; 3])
            } else {
                Some(pure_hue.map(|channel| channel * (1.0 - sum) + whiteness))
            }
        }
        "lab" | "lch" | "oklab" | "oklch" if components.len() == 3 => {
            let is_ok = matches!(function, "oklab" | "oklch");
            let lightness =
                qicut_css_color_coordinate(components[0], if is_ok { 1.0 } else { 100.0 })?;
            let (a, b) = match function {
                "lab" => (
                    qicut_css_color_coordinate(components[1], 125.0)?,
                    qicut_css_color_coordinate(components[2], 125.0)?,
                ),
                "lch" => {
                    let chroma = qicut_css_color_coordinate(components[1], 150.0)?;
                    let hue = qicut_css_color_hue(components[2])?.to_radians();
                    (chroma * hue.cos(), chroma * hue.sin())
                }
                "oklab" => (
                    qicut_css_color_coordinate(components[1], 0.4)?,
                    qicut_css_color_coordinate(components[2], 0.4)?,
                ),
                "oklch" => {
                    let chroma = qicut_css_color_coordinate(components[1], 0.4)?;
                    let hue = qicut_css_color_hue(components[2])?.to_radians();
                    (chroma * hue.cos(), chroma * hue.sin())
                }
                _ => return None,
            };
            if is_ok {
                qicut_css_oklab_to_srgb([lightness, a, b])
            } else {
                qicut_css_lab_to_srgb([lightness, a, b])
            }
        }
        "color" if components.len() == 4 => {
            let coordinates = [
                qicut_css_color_coordinate(components[1], 1.0)?,
                qicut_css_color_coordinate(components[2], 1.0)?,
                qicut_css_color_coordinate(components[3], 1.0)?,
            ];
            qicut_css_color_space_to_srgb(components[0], coordinates)
        }
        _ => None,
    }
}

fn qicut_css_color_alpha_component(value: &str) -> Option<f64> {
    if value.eq_ignore_ascii_case("none") {
        return Some(0.0);
    }
    let alpha = if let Some(percent) = value.strip_suffix('%') {
        percent.trim().parse::<f64>().ok()? / 100.0
    } else {
        value.parse::<f64>().ok()?
    };
    alpha.is_finite().then_some(alpha.clamp(0.0, 1.0))
}

fn qicut_css_rgb_component(value: &str) -> Option<f64> {
    if value.eq_ignore_ascii_case("none") {
        return Some(0.0);
    }
    let channel = if let Some(percent) = value.strip_suffix('%') {
        percent.parse::<f64>().ok()? / 100.0
    } else {
        value.parse::<f64>().ok()? / 255.0
    };
    channel.is_finite().then_some(channel.clamp(0.0, 1.0))
}

fn qicut_css_color_percent(value: &str) -> Option<f64> {
    if value.eq_ignore_ascii_case("none") {
        return Some(0.0);
    }
    let percent = value.strip_suffix('%')?.parse::<f64>().ok()? / 100.0;
    percent.is_finite().then_some(percent.clamp(0.0, 1.0))
}

fn qicut_css_color_hue(value: &str) -> Option<f64> {
    if value.eq_ignore_ascii_case("none") {
        return Some(0.0);
    }
    let value = value.trim();
    let (number, factor) = if let Some(number) = value.strip_suffix("deg") {
        (number, 1.0)
    } else if let Some(number) = value.strip_suffix("grad") {
        (number, 0.9)
    } else if let Some(number) = value.strip_suffix("rad") {
        (number, 180.0 / std::f64::consts::PI)
    } else if let Some(number) = value.strip_suffix("turn") {
        (number, 360.0)
    } else {
        (value, 1.0)
    };
    let hue = number.trim().parse::<f64>().ok()? * factor;
    hue.is_finite().then_some(hue.rem_euclid(360.0))
}

fn qicut_css_color_coordinate(value: &str, percentage_scale: f64) -> Option<f64> {
    if value.eq_ignore_ascii_case("none") {
        return Some(0.0);
    }
    let coordinate = if let Some(percent) = value.strip_suffix('%') {
        percent.trim().parse::<f64>().ok()? * percentage_scale / 100.0
    } else {
        value.parse::<f64>().ok()?
    };
    (coordinate.is_finite() && coordinate.abs() <= 100_000.0).then_some(coordinate)
}

fn qicut_css_hsl_to_rgb(hue: f64, saturation: f64, lightness: f64) -> [f64; 3] {
    let chroma = (1.0 - (2.0 * lightness - 1.0).abs()) * saturation;
    let sector = hue / 60.0;
    let secondary = chroma * (1.0 - (sector.rem_euclid(2.0) - 1.0).abs());
    let (red, green, blue) = match sector.floor() as u8 {
        0 => (chroma, secondary, 0.0),
        1 => (secondary, chroma, 0.0),
        2 => (0.0, chroma, secondary),
        3 => (0.0, secondary, chroma),
        4 => (secondary, 0.0, chroma),
        _ => (chroma, 0.0, secondary),
    };
    let minimum = lightness - chroma / 2.0;
    [red + minimum, green + minimum, blue + minimum]
}

fn qicut_css_lab_to_srgb(lab: [f64; 3]) -> Option<[f64; 3]> {
    const EPSILON: f64 = 216.0 / 24_389.0;
    const KAPPA: f64 = 24_389.0 / 27.0;
    const D50: [f64; 3] = [0.96422, 1.0, 0.82521];

    let fy = (lab[0] + 16.0) / 116.0;
    let fx = fy + lab[1] / 500.0;
    let fz = fy - lab[2] / 200.0;
    let inverse_f = |value: f64| {
        let cube = value * value * value;
        if cube > EPSILON {
            cube
        } else {
            (116.0 * value - 16.0) / KAPPA
        }
    };
    let xyz_d50 = [
        D50[0] * inverse_f(fx),
        D50[1] * inverse_f(fy),
        D50[2] * inverse_f(fz),
    ];
    qicut_css_xyz_d50_to_srgb(xyz_d50)
}

fn qicut_css_oklab_to_srgb(lab: [f64; 3]) -> Option<[f64; 3]> {
    let l_root = lab[0] + 0.396_337_777_4 * lab[1] + 0.215_803_757_3 * lab[2];
    let m_root = lab[0] - 0.105_561_345_8 * lab[1] - 0.063_854_172_8 * lab[2];
    let s_root = lab[0] - 0.089_484_177_5 * lab[1] - 1.291_485_548_0 * lab[2];
    let l = l_root * l_root * l_root;
    let m = m_root * m_root * m_root;
    let s = s_root * s_root * s_root;
    let linear_srgb = [
        4.076_741_662_1 * l - 3.307_711_591_3 * m + 0.230_969_929_2 * s,
        -1.268_438_004_6 * l + 2.609_757_401_1 * m - 0.341_319_396_5 * s,
        -0.004_196_086_3 * l - 0.703_418_614_7 * m + 1.707_614_701_0 * s,
    ];
    qicut_css_linear_srgb_to_srgb(linear_srgb)
}

fn qicut_css_color_space_to_srgb(space: &str, coordinates: [f64; 3]) -> Option<[f64; 3]> {
    let (xyz, d50) = match space.to_ascii_lowercase().as_str() {
        "srgb" => return Some(coordinates.map(|value| value.clamp(0.0, 1.0))),
        "srgb-linear" => return qicut_css_linear_srgb_to_srgb(coordinates),
        "display-p3" => (
            qicut_css_matrix3(
                [
                    [
                        0.486_570_948_648_216_2,
                        0.265_667_693_169_093_06,
                        0.198_217_285_234_362_5,
                    ],
                    [
                        0.228_974_564_069_748_8,
                        0.691_738_521_836_506_4,
                        0.079_286_914_093_745,
                    ],
                    [0.0, 0.045_113_381_858_902_64, 1.043_944_368_900_976],
                ],
                coordinates.map(qicut_css_srgb_to_linear),
            ),
            false,
        ),
        "a98-rgb" => (
            qicut_css_matrix3(
                [
                    [0.576_730_9, 0.185_554, 0.188_185_2],
                    [0.297_376_9, 0.627_349_1, 0.075_274_1],
                    [0.027_034_3, 0.070_687_2, 0.991_108_5],
                ],
                coordinates.map(|value| value.signum() * value.abs().powf(563.0 / 256.0)),
            ),
            false,
        ),
        "prophoto-rgb" => (
            qicut_css_matrix3(
                [
                    [0.797_766_644_9, 0.135_181_297_4, 0.031_347_734_1],
                    [0.288_074_828_8, 0.711_835_234_2, 0.000_089_936_9],
                    [0.0, 0.0, 0.825_104_602_5],
                ],
                coordinates.map(|value| {
                    if value.abs() <= 1.0 / 32.0 {
                        value / 16.0
                    } else {
                        value.signum() * value.abs().powf(1.8)
                    }
                }),
            ),
            true,
        ),
        "rec2020" => (
            qicut_css_matrix3(
                [
                    [
                        0.636_958_048_301_291_4,
                        0.144_616_903_586_208_3,
                        0.168_880_975_164_172_1,
                    ],
                    [
                        0.262_700_212_011_267_1,
                        0.677_998_071_518_870_8,
                        0.059_301_716_469_861_96,
                    ],
                    [0.0, 0.028_072_693_049_087_43, 1.060_985_057_710_791],
                ],
                coordinates.map(|value| {
                    let magnitude = value.abs();
                    let beta = 0.018_053_968_510_807;
                    let alpha = 1.099_296_826_809_44;
                    if magnitude < 4.5 * beta {
                        value / 4.5
                    } else {
                        value.signum() * ((magnitude + alpha - 1.0) / alpha).powf(1.0 / 0.45)
                    }
                }),
            ),
            false,
        ),
        "xyz" | "xyz-d65" => return qicut_css_xyz_d65_to_srgb(coordinates),
        "xyz-d50" => return qicut_css_xyz_d50_to_srgb(coordinates),
        _ => return None,
    };
    if d50 {
        qicut_css_xyz_d50_to_srgb(xyz)
    } else {
        qicut_css_xyz_d65_to_srgb(xyz)
    }
}

fn qicut_css_matrix3(matrix: [[f64; 3]; 3], value: [f64; 3]) -> [f64; 3] {
    matrix.map(|row| row[0] * value[0] + row[1] * value[1] + row[2] * value[2])
}

fn qicut_css_xyz_d50_to_srgb(xyz: [f64; 3]) -> Option<[f64; 3]> {
    let xyz_d65 = qicut_css_matrix3(
        [
            [
                0.955_473_452_704_218_2,
                -0.023_098_536_874_261_4,
                0.063_259_308_661_021_7,
            ],
            [
                -0.028_369_706_963_208_1,
                1.009_995_458_005_822_6,
                0.021_041_398_966_943,
            ],
            [
                0.012_314_001_688_319_9,
                -0.020_507_696_433_477_9,
                1.330_365_936_608_930_4,
            ],
        ],
        xyz,
    );
    qicut_css_xyz_d65_to_srgb(xyz_d65)
}

fn qicut_css_xyz_d65_to_srgb(xyz: [f64; 3]) -> Option<[f64; 3]> {
    let linear_srgb = qicut_css_matrix3(
        [
            [
                3.240_969_941_904_521,
                -1.537_383_177_570_094,
                -0.498_610_760_293,
            ],
            [
                -0.969_243_636_280_87,
                1.875_967_501_507_72,
                0.041_555_057_407_175,
            ],
            [
                0.055_630_079_696_993,
                -0.203_976_958_888_97,
                1.056_971_514_242_878,
            ],
        ],
        xyz,
    );
    qicut_css_linear_srgb_to_srgb(linear_srgb)
}

fn qicut_css_linear_srgb_to_srgb(rgb: [f64; 3]) -> Option<[f64; 3]> {
    let mut result = [0.0; 3];
    for (index, linear) in rgb.into_iter().enumerate() {
        if !linear.is_finite() {
            return None;
        }
        let linear = linear.clamp(0.0, 1.0);
        result[index] = if linear <= 0.003_130_8 {
            linear * 12.92
        } else {
            1.055 * linear.powf(1.0 / 2.4) - 0.055
        };
    }
    Some(result)
}

fn qicut_css_srgb_to_linear(value: f64) -> f64 {
    let magnitude = value.abs();
    if magnitude <= 0.040_45 {
        value / 12.92
    } else {
        value.signum() * ((magnitude + 0.055) / 1.055).powf(2.4)
    }
}

/// Interpolate two supported CSS colors with premultiplied alpha in sRGB.
pub fn qicut_interpolate_css_color(start: &str, end: &str, amount: f64) -> Option<String> {
    qicut_interpolate_css_color_with_space(start, end, amount, false)
}

/// Interpolate two supported CSS colors with premultiplied alpha in linear sRGB.
pub fn qicut_interpolate_css_color_in_srgb_linear(
    start: &str,
    end: &str,
    amount: f64,
) -> Option<String> {
    qicut_interpolate_css_color_with_space(start, end, amount, true)
}

fn qicut_interpolate_css_color_with_space(
    start: &str,
    end: &str,
    amount: f64,
    linear_srgb: bool,
) -> Option<String> {
    if !amount.is_finite() || !(0.0..=1.0).contains(&amount) {
        return None;
    }
    let start = qicut_css_color_srgb_rgba(start)?;
    let end = qicut_css_color_srgb_rgba(end)?;
    let start_alpha = start[3];
    let end_alpha = end[3];
    let alpha = start_alpha + (end_alpha - start_alpha) * amount;
    let mixed = std::array::from_fn(|index| {
        let start = if linear_srgb {
            qicut_css_srgb_to_linear(start[index])
        } else {
            start[index]
        } * start_alpha;
        let end = if linear_srgb {
            qicut_css_srgb_to_linear(end[index])
        } else {
            end[index]
        } * end_alpha;
        let premultiplied = start + (end - start) * amount;
        if alpha <= f64::EPSILON {
            0.0
        } else {
            (premultiplied / alpha).clamp(0.0, 1.0)
        }
    });
    let encoded = if linear_srgb {
        qicut_css_linear_srgb_to_srgb(mixed)?
    } else {
        mixed
    };
    let alpha = (alpha.clamp(0.0, 1.0) * 255.0).round() as u8;
    let color = [
        (encoded[0] * 255.0).round() as u8,
        (encoded[1] * 255.0).round() as u8,
        (encoded[2] * 255.0).round() as u8,
        alpha,
    ];
    if alpha == 255 {
        Some(format!("#{:02X}{:02X}{:02X}", color[0], color[1], color[2]))
    } else {
        Some(format!(
            "#{:02X}{:02X}{:02X}{:02X}",
            color[0], color[1], color[2], color[3]
        ))
    }
}
