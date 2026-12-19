//! Bounded CSS linear and centered radial background gradients as native static SVG layers.

use qicut_project::{QiCutTextGradientFill, QiCutTextGradientKind, QiCutTextGradientRadialShape};

/// Whether every parsed color stop paints an opaque color.
pub(super) fn qicut_page_gradient_is_opaque(fill: &QiCutTextGradientFill) -> bool {
    fill.stops.iter().all(|stop| {
        qicut_page_gradient_stop_color(&stop.color).is_some_and(|(_, alpha)| alpha == u8::MAX)
    })
}

/// Convert a bounded CSS gradient to an isolated SVG whose viewport matches its CSS box.
pub(super) fn qicut_page_background_gradient_svg(
    fill: &QiCutTextGradientFill,
    width: u32,
    height: u32,
) -> Result<String, String> {
    if width == 0 || height == 0 || width > 65_536 || height > 65_536 {
        return Err("CSS gradient background dimensions must be from 1 to 65536 pixels".to_owned());
    }
    if !(2..=16).contains(&fill.stops.len())
        || !fill.size_width_percent.is_finite()
        || !(0.01..=10_000.0).contains(&fill.size_width_percent)
        || !fill.size_height_percent.is_finite()
        || !(0.01..=10_000.0).contains(&fill.size_height_percent)
        || !fill.position_x_percent.is_finite()
        || !(-10_000.0..=10_000.0).contains(&fill.position_x_percent)
        || !fill.position_y_percent.is_finite()
        || !(-10_000.0..=10_000.0).contains(&fill.position_y_percent)
        || fill
            .stops
            .iter()
            .any(|stop| !stop.offset.is_finite() || !(0.0..=1.0).contains(&stop.offset))
        || fill
            .stops
            .windows(2)
            .any(|pair| pair[0].offset > pair[1].offset)
    {
        return Err("CSS gradient background needs 2–16 ordered color stops".to_owned());
    }

    let gradient = match fill.kind {
        QiCutTextGradientKind::Linear => {
            if !fill.angle_deg.is_finite() {
                return Err("CSS linear gradient angle must be finite".to_owned());
            }
            let box_width = f64::from(width);
            let box_height = f64::from(height);
            let width = box_width * fill.size_width_percent / 100.0;
            let height = box_height * fill.size_height_percent / 100.0;
            let origin_x = (box_width - width) * fill.position_x_percent / 100.0;
            let origin_y = (box_height - height) * fill.position_y_percent / 100.0;
            let angle = fill.angle_deg.to_radians();
            let direction_x = angle.sin();
            let direction_y = -angle.cos();
            let half_length = (direction_x.abs() * width + direction_y.abs() * height) / 2.0;
            let center_x = width / 2.0;
            let center_y = height / 2.0;
            format!(
                "<linearGradient id=\"qicut_background_gradient\" gradientUnits=\"userSpaceOnUse\" x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\">",
                qicut_page_gradient_number(origin_x + center_x - direction_x * half_length),
                qicut_page_gradient_number(origin_y + center_y - direction_y * half_length),
                qicut_page_gradient_number(origin_x + center_x + direction_x * half_length),
                qicut_page_gradient_number(origin_y + center_y + direction_y * half_length),
            )
        }
        QiCutTextGradientKind::Radial => {
            let box_width = f64::from(width);
            let box_height = f64::from(height);
            let width = box_width * fill.size_width_percent / 100.0;
            let height = box_height * fill.size_height_percent / 100.0;
            let origin_x = (box_width - width) * fill.position_x_percent / 100.0;
            let origin_y = (box_height - height) * fill.position_y_percent / 100.0;
            let center_x = width / 2.0;
            let center_y = height / 2.0;
            let (radius_x, radius_y) = match fill.radial_shape {
                QiCutTextGradientRadialShape::Circle => {
                    let radius = (width * width + height * height).sqrt() / 2.0;
                    (radius, radius)
                }
                QiCutTextGradientRadialShape::Ellipse => (
                    width / std::f64::consts::SQRT_2,
                    height / std::f64::consts::SQRT_2,
                ),
            };
            format!(
                "<radialGradient id=\"qicut_background_gradient\" gradientUnits=\"userSpaceOnUse\" cx=\"0\" cy=\"0\" r=\"1\" gradientTransform=\"matrix({} 0 0 {} {} {})\">",
                qicut_page_gradient_number(radius_x),
                qicut_page_gradient_number(radius_y),
                qicut_page_gradient_number(origin_x + center_x),
                qicut_page_gradient_number(origin_y + center_y),
            )
        }
    };

    let mut svg = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{width}\" height=\"{height}\" viewBox=\"0 0 {width} {height}\" preserveAspectRatio=\"none\"><defs>{gradient}"
    );
    for stop in &fill.stops {
        let (color, alpha) = qicut_page_gradient_stop_color(&stop.color)
            .ok_or_else(|| format!("unsupported CSS gradient stop color `{}`", stop.color))?;
        svg.push_str(&format!(
            "<stop offset=\"{}%\" stop-color=\"{color}\" stop-opacity=\"{}\" />",
            qicut_page_gradient_number(stop.offset * 100.0),
            qicut_page_gradient_number(f64::from(alpha) / 255.0),
        ));
    }
    svg.push_str(match fill.kind {
        QiCutTextGradientKind::Linear => "</linearGradient>",
        QiCutTextGradientKind::Radial => "</radialGradient>",
    });
    svg.push_str(
        "</defs><rect x=\"0\" y=\"0\" width=\"100%\" height=\"100%\" fill=\"url(#qicut_background_gradient)\" /></svg>",
    );
    qicut_project::qicut_validate_vector_svg(&svg)?;
    Ok(svg)
}

fn qicut_page_gradient_number(value: f64) -> String {
    if value == 0.0 {
        "0".to_owned()
    } else {
        value.to_string()
    }
}

fn qicut_page_gradient_stop_color(value: &str) -> Option<(String, u8)> {
    let value = value.trim();
    if let Some(hex) = value.strip_prefix('#') {
        let bytes = hex.as_bytes();
        let (rgb, alpha) = match bytes.len() {
            3 => (
                format!(
                    "#{}{}{}{}{}{}",
                    bytes[0] as char,
                    bytes[0] as char,
                    bytes[1] as char,
                    bytes[1] as char,
                    bytes[2] as char,
                    bytes[2] as char
                ),
                u8::MAX,
            ),
            4 => (
                format!(
                    "#{}{}{}{}{}{}",
                    bytes[0] as char,
                    bytes[0] as char,
                    bytes[1] as char,
                    bytes[1] as char,
                    bytes[2] as char,
                    bytes[2] as char
                ),
                qicut_page_gradient_hex_byte(bytes[3], bytes[3])?,
            ),
            6 => (value.to_ascii_uppercase(), u8::MAX),
            8 => (
                format!("#{}", &hex[..6]).to_ascii_uppercase(),
                u8::from_str_radix(&hex[6..8], 16).ok()?,
            ),
            _ => return None,
        };
        return Some((rgb, alpha));
    }

    let name = value.to_ascii_lowercase();
    if name == "transparent" {
        return Some(("#000000".to_owned(), 0));
    }
    matches!(
        name.as_str(),
        "black"
            | "white"
            | "red"
            | "green"
            | "blue"
            | "yellow"
            | "cyan"
            | "aqua"
            | "magenta"
            | "fuchsia"
            | "lime"
            | "gray"
            | "grey"
            | "silver"
            | "navy"
            | "orange"
            | "purple"
    )
    .then_some((name, u8::MAX))
}

fn qicut_page_gradient_hex_byte(first: u8, second: u8) -> Option<u8> {
    let high = (first as char).to_digit(16)? as u8;
    let low = (second as char).to_digit(16)? as u8;
    Some((high << 4) | low)
}
