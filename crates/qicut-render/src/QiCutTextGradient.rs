//! FFmpeg filtergraph construction for native composition text gradients.

use qicut_project::{
    QiCutRational, QiCutTextGradientFill, QiCutTextGradientKind, QiCutTextGradientRadialShape,
};

pub(super) struct QiCutTextGradientFilter<'a> {
    pub fill: &'a QiCutTextGradientFill,
    /// Premultiplied RGBA expressions for animated gradient stops, keyed by stop ordinal.
    pub animated_stop_color_channels: &'a [(u8, [String; 4])],
    pub base_label: &'a str,
    pub output_label: &'a str,
    pub stem: &'a str,
    /// A drawtext filter with font, textfile, size, position and optional alpha already set.
    pub draw_text: &'a str,
    pub outline_width_px: f64,
    pub outline_color: &'a str,
    pub source_size: (u32, u32),
    pub gradient_size: (u32, u32),
    pub gradient_origin: (f64, f64),
    pub position_x_percent: Option<&'a str>,
    pub position_y_percent: Option<&'a str>,
    pub size_width_percent: Option<&'a str>,
    pub size_height_percent: Option<&'a str>,
    pub duration_us: u64,
    pub frame_rate: QiCutRational,
}

pub(super) fn qicut_append_text_gradient_fill(
    graph: &mut String,
    filter: QiCutTextGradientFilter<'_>,
) -> Result<(), String> {
    let (width, height) = filter.source_size;
    let duration = qicut_text_gradient_seconds(filter.duration_us);
    let rate = qicut_text_gradient_rate(filter.frame_rate);
    let mut fill_base = filter.base_label.to_owned();

    if filter.outline_width_px > 0.0 {
        let outline_rgba = format!("{}_outline_rgba", filter.stem);
        let outline_mask = format!("{}_outline_mask", filter.stem);
        let outline_color = format!("{}_outline_color", filter.stem);
        let outline_layer = format!("{}_outline_layer", filter.stem);
        let outline_composite = format!("{}_outline_composite", filter.stem);
        graph.push_str(&format!(
            ";color=c=black@0:s={width}x{height}:r={rate}:d={duration},format=rgba,{}:fontcolor=white@0:borderw={}:bordercolor=white[{outline_rgba}]",
            filter.draw_text,
            qicut_text_gradient_decimal(filter.outline_width_px)
        ));
        graph.push_str(&format!(
            ";[{outline_rgba}]alphaextract,format=gray[{outline_mask}];color=c='{}':s={width}x{height}:r={rate}:d={duration},format=rgba[{outline_color}];[{outline_color}][{outline_mask}]alphamerge[{outline_layer}];[{}][{outline_layer}]overlay=x=0:y=0:eof_action=pass:shortest=1:format=auto[{outline_composite}]",
            qicut_text_gradient_escape_option(filter.outline_color),
            filter.base_label
        ));
        fill_base = outline_composite;
    }

    let mask_rgba = format!("{}_mask_rgba", filter.stem);
    let glyph_mask = format!("{}_glyph_mask", filter.stem);
    let gradient = format!("{}_gradient", filter.stem);
    let gradient_fill = format!("{}_gradient_fill", filter.stem);
    let gradient_position = qicut_text_gradient_position(&filter);
    let red = qicut_text_gradient_channel_expression(
        &filter.fill.stops,
        filter.animated_stop_color_channels,
        0,
        &gradient_position,
    )?;
    let green = qicut_text_gradient_channel_expression(
        &filter.fill.stops,
        filter.animated_stop_color_channels,
        1,
        &gradient_position,
    )?;
    let blue = qicut_text_gradient_channel_expression(
        &filter.fill.stops,
        filter.animated_stop_color_channels,
        2,
        &gradient_position,
    )?;
    let alpha = qicut_text_gradient_channel_expression(
        &filter.fill.stops,
        filter.animated_stop_color_channels,
        3,
        &gradient_position,
    )?;
    let red = qicut_text_gradient_unpremultiplied_channel(&red, &alpha);
    let green = qicut_text_gradient_unpremultiplied_channel(&green, &alpha);
    let blue = qicut_text_gradient_unpremultiplied_channel(&blue, &alpha);
    graph.push_str(&format!(
        ";color=c=black@0:s={width}x{height}:r={rate}:d={duration},format=rgba,{}:fontcolor=white:borderw=0:bordercolor=white[{mask_rgba}];[{mask_rgba}]alphaextract,format=gray[{glyph_mask}];color=c=black:s={width}x{height}:r={rate}:d={duration},format=rgba,geq=r='{}':g='{}':b='{}':a=255[{gradient}];[{gradient}][{glyph_mask}]alphamerge,geq=r='r(X,Y)':g='g(X,Y)':b='b(X,Y)':a='alpha(X,Y)*({}/255)'[{gradient_fill}];[{}][{gradient_fill}]overlay=x=0:y=0:eof_action=pass:shortest=1:format=auto[{}]",
        filter.draw_text,
        qicut_text_gradient_escape_expression(&red),
        qicut_text_gradient_escape_expression(&green),
        qicut_text_gradient_escape_expression(&blue),
        qicut_text_gradient_escape_expression(&alpha),
        fill_base,
        filter.output_label
    ));
    Ok(())
}

fn qicut_text_gradient_position(filter: &QiCutTextGradientFilter<'_>) -> String {
    let box_width = f64::from(filter.gradient_size.0.max(1));
    let box_height = f64::from(filter.gradient_size.1.max(1));
    let width_value = box_width * filter.fill.size_width_percent / 100.0;
    let height_value = box_height * filter.fill.size_height_percent / 100.0;
    let width = qicut_text_gradient_extent(box_width, width_value, filter.size_width_percent);
    let height = qicut_text_gradient_extent(box_height, height_value, filter.size_height_percent);
    let origin_x = qicut_text_gradient_origin(
        filter.gradient_origin.0,
        box_width,
        width_value,
        &width,
        filter.fill.position_x_percent,
        filter.position_x_percent,
    );
    let origin_y = qicut_text_gradient_origin(
        filter.gradient_origin.1,
        box_height,
        height_value,
        &height,
        filter.fill.position_y_percent,
        filter.position_y_percent,
    );
    let position = match filter.fill.kind {
        QiCutTextGradientKind::Linear => {
            let angle = filter.fill.angle_deg.to_radians();
            let direction_x = angle.sin();
            let direction_y = -angle.cos();
            let half_length = format!(
                "(({}*({width})+{}*({height}))/2)",
                qicut_text_gradient_decimal(direction_x.abs()),
                qicut_text_gradient_decimal(direction_y.abs())
            );
            format!(
                "((((X+({origin_x}))-({width}/2))*{}-((Y+({origin_y}))-({height}/2))*{})/{half_length}+0.5)",
                qicut_text_gradient_decimal(direction_x),
                qicut_text_gradient_decimal(direction_y)
            )
        }
        QiCutTextGradientKind::Radial => {
            let gradient_center_x = format!(
                "({width}*{} /100)",
                qicut_text_gradient_decimal(filter.fill.center_x_percent)
            );
            let gradient_center_y = format!(
                "({height}*{} /100)",
                qicut_text_gradient_decimal(filter.fill.center_y_percent)
            );
            let center_x = format!("((X+({origin_x})-({gradient_center_x})))");
            let center_y = format!("((Y+({origin_y})-({gradient_center_y})))");
            let farthest_x =
                format!("max(abs({gradient_center_x}),abs(({width})-({gradient_center_x})))");
            let farthest_y =
                format!("max(abs({gradient_center_y}),abs(({height})-({gradient_center_y})))");
            let (radius_x, radius_y) = match (
                filter.fill.radial_radius_x_percent,
                filter.fill.radial_radius_y_percent,
            ) {
                (Some(radius_x), Some(radius_y)) => (
                    format!("({width}*{} /100)", qicut_text_gradient_decimal(radius_x)),
                    format!("({height}*{} /100)", qicut_text_gradient_decimal(radius_y)),
                ),
                _ => match filter.fill.radial_shape {
                    QiCutTextGradientRadialShape::Circle => {
                        let radius = format!("sqrt(pow({farthest_x},2)+pow({farthest_y},2))");
                        (radius.clone(), radius)
                    }
                    QiCutTextGradientRadialShape::Ellipse => {
                        let scale = qicut_text_gradient_decimal(std::f64::consts::SQRT_2);
                        (
                            format!("({farthest_x}*{scale})"),
                            format!("({farthest_y}*{scale})"),
                        )
                    }
                },
            };
            format!("sqrt(pow({center_x}/({radius_x}),2)+pow({center_y}/({radius_y}),2))")
        }
        QiCutTextGradientKind::Conic => {
            let center_x = format!(
                "((X+({origin_x})-({width}*{} /100)))",
                qicut_text_gradient_decimal(filter.fill.center_x_percent)
            );
            let center_y = format!(
                "((Y+({origin_y})-({height}*{} /100)))",
                qicut_text_gradient_decimal(filter.fill.center_y_percent)
            );
            let cycle = qicut_text_gradient_decimal(std::f64::consts::TAU);
            let angle = qicut_text_gradient_decimal(filter.fill.angle_deg.to_radians());
            let position = format!(
                "mod(mod(atan2({center_y},{center_x})+{}-{angle}+{cycle},{cycle})+{cycle},{cycle})/{cycle}",
                qicut_text_gradient_decimal(std::f64::consts::FRAC_PI_2)
            );
            position
        }
    };
    if filter.fill.repeating {
        let first = filter.fill.stops.first().map_or(0.0, |stop| stop.offset);
        let last = filter.fill.stops.last().map_or(1.0, |stop| stop.offset);
        let period = last - first;
        let first = qicut_text_gradient_decimal(first);
        let period = qicut_text_gradient_decimal(period);
        format!("(mod(mod(({position})-{first},{period})+{period},{period})+{first})")
    } else {
        position
    }
}

fn qicut_text_gradient_extent(
    box_extent: f64,
    static_extent: f64,
    animated_percent: Option<&str>,
) -> String {
    animated_percent.map_or_else(
        || qicut_text_gradient_decimal(static_extent),
        |percent| {
            format!(
                "({}*({percent})/100)",
                qicut_text_gradient_decimal(box_extent)
            )
        },
    )
}

fn qicut_text_gradient_origin(
    base_origin: f64,
    box_extent: f64,
    static_extent: f64,
    gradient_extent: &str,
    static_percent: f64,
    animated_percent: Option<&str>,
) -> String {
    animated_percent.map_or_else(
        || {
            qicut_text_gradient_decimal(
                base_origin + (box_extent - static_extent) * static_percent / 100.0,
            )
        },
        |percent| {
            format!(
                "({}+({}-({gradient_extent}))*({percent})/100)",
                qicut_text_gradient_decimal(base_origin),
                qicut_text_gradient_decimal(box_extent)
            )
        },
    )
}

fn qicut_text_gradient_channel_expression(
    stops: &[qicut_project::QiCutTextGradientStop],
    animated_stop_color_channels: &[(u8, [String; 4])],
    channel: usize,
    position: &str,
) -> Result<String, String> {
    let colors = stops
        .iter()
        .enumerate()
        .map(|(index, stop)| {
            if let Some((_, channels)) = animated_stop_color_channels
                .iter()
                .find(|(stop_index, _)| usize::from(*stop_index) == index)
            {
                return Ok((stop.offset, format!("({})*255", channels[channel])));
            }
            qicut_text_gradient_color(&stop.color)
                .map(|color| {
                    let value = if channel == 3 {
                        color[3]
                    } else {
                        color[channel] * color[3] / 255.0
                    };
                    (stop.offset, value.to_string())
                })
                .ok_or_else(|| format!("unsupported gradient stop color `{}`", stop.color))
        })
        .collect::<Result<Vec<_>, _>>()?;
    let Some((_, last)) = colors.last() else {
        return Err("text gradient needs at least two color stops".to_owned());
    };
    let mut expression = last.clone();
    for pair in colors.windows(2).rev() {
        let (start_offset, start_color) = &pair[0];
        let (end_offset, end_color) = &pair[1];
        let value = if end_offset <= start_offset {
            end_color.to_string()
        } else {
            format!(
                "({start_color}+({end_color}-{start_color})*({position}-{})/{})",
                qicut_text_gradient_decimal(*start_offset),
                qicut_text_gradient_decimal(*end_offset - *start_offset)
            )
        };
        expression = format!(
            "if(lt({position},{}),{value},{expression})",
            qicut_text_gradient_decimal(*end_offset)
        );
    }
    let (first_offset, first_color) = &colors[0];
    expression = format!(
        "if(lt({position},{}),{first_color},{expression})",
        qicut_text_gradient_decimal(*first_offset)
    );
    Ok(format!("max(0,min(255,{expression}))"))
}

fn qicut_text_gradient_unpremultiplied_channel(premultiplied: &str, alpha: &str) -> String {
    format!("if(gt(({alpha}),0),({premultiplied})*255/({alpha}),0)")
}

fn qicut_text_gradient_color(color: &str) -> Option<[f64; 4]> {
    let named = match color.to_ascii_lowercase().as_str() {
        "black" => Some([0, 0, 0, 255]),
        "white" => Some([255, 255, 255, 255]),
        "red" => Some([255, 0, 0, 255]),
        "green" => Some([0, 128, 0, 255]),
        "blue" => Some([0, 0, 255, 255]),
        "yellow" => Some([255, 255, 0, 255]),
        "cyan" | "aqua" => Some([0, 255, 255, 255]),
        "magenta" | "fuchsia" => Some([255, 0, 255, 255]),
        "lime" => Some([0, 255, 0, 255]),
        "gray" | "grey" => Some([128, 128, 128, 255]),
        "silver" => Some([192, 192, 192, 255]),
        "navy" => Some([0, 0, 128, 255]),
        "orange" => Some([255, 165, 0, 255]),
        "purple" => Some([128, 0, 128, 255]),
        "transparent" => Some([0, 0, 0, 0]),
        _ => None,
    };
    if let Some(rgb) = named {
        return Some(rgb.map(f64::from));
    }
    let hex = color.strip_prefix('#')?;
    let pair = |index: usize| u8::from_str_radix(hex.get(index..index + 2)?, 16).ok();
    match hex.len() {
        3 => Some([
            f64::from(u8::from_str_radix(&hex[0..1].repeat(2), 16).ok()?),
            f64::from(u8::from_str_radix(&hex[1..2].repeat(2), 16).ok()?),
            f64::from(u8::from_str_radix(&hex[2..3].repeat(2), 16).ok()?),
            255.0,
        ]),
        4 => Some([
            f64::from(u8::from_str_radix(&hex[0..1].repeat(2), 16).ok()?),
            f64::from(u8::from_str_radix(&hex[1..2].repeat(2), 16).ok()?),
            f64::from(u8::from_str_radix(&hex[2..3].repeat(2), 16).ok()?),
            f64::from(u8::from_str_radix(&hex[3..4].repeat(2), 16).ok()?),
        ]),
        6 => Some([
            f64::from(pair(0)?),
            f64::from(pair(2)?),
            f64::from(pair(4)?),
            255.0,
        ]),
        8 => Some([
            f64::from(pair(0)?),
            f64::from(pair(2)?),
            f64::from(pair(4)?),
            f64::from(pair(6)?),
        ]),
        _ => None,
    }
}

fn qicut_text_gradient_escape_option(value: &str) -> String {
    value
        .replace('\\', "\\\\")
        .replace(':', "\\:")
        .replace('\'', "\\'")
        .replace(',', "\\,")
        .replace('[', "\\[")
        .replace(']', "\\]")
}

fn qicut_text_gradient_escape_expression(value: &str) -> String {
    value.replace(',', "\\,")
}

fn qicut_text_gradient_rate(rate: QiCutRational) -> String {
    format!("{}/{}", rate.numerator, rate.denominator)
}

fn qicut_text_gradient_seconds(time_us: u64) -> String {
    format!("{}.{:06}", time_us / 1_000_000, time_us % 1_000_000)
}

fn qicut_text_gradient_decimal(value: f64) -> String {
    format!("{value:.6}")
}
