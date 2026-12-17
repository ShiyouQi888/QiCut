//! Recognize OpenFilm's deterministic DOM snow field without executing JavaScript.
use qicut_project::{
    QiCutParticle, QiCutParticleField, QiCutParticleGlow, QiCutParticlePulse, QiCutParticleWander,
    QiCutParticleWave,
};

fn number_after(source: &str, marker: &str, end: char) -> Option<f64> {
    let value = source
        .split_once(marker)?
        .1
        .split_once(end)?
        .0
        .parse::<f64>()
        .ok()?;
    value.is_finite().then_some(value)
}

pub(super) fn qicut_parse_snow_field(
    script: &str,
    width: u32,
    height: u32,
    properties: &[(String, String)],
    css: &str,
) -> Option<QiCutParticleField> {
    // QiCut's own OpenFilm export embeds a validated data-only field.
    if let Some(rest) = script
        .split_once("const qicutParticleField = ")
        .map(|(_, r)| r)
    {
        let json = rest.split_once(';')?.0;
        let field: QiCutParticleField = serde_json::from_str(json).ok()?;
        field.validate().ok()?;
        if field.width == width && field.height == height {
            return Some(field);
        }
        return None;
    }
    let s: String = script.chars().filter(|c| !c.is_whitespace()).collect();
    if let Some(field) = qicut_firefly_particles(&s, width, height, properties) {
        return Some(field);
    }
    if let Some(field) = qicut_rain_particles(&s, css, width, height) {
        return Some(field);
    }
    if let Some(field) = qicut_canvas_particles(&s, width, height) {
        return Some(field);
    }
    // Require the specific deterministic hash, field construction and frame equations.
    for pattern in [
        "Math.sin(n*127.1+311.7)*43758.5453",
        "Array.from({length:N},(_,i)=>",
        "x:hash(i+0.7)",
        "y:hash(i+0.9)",
        "((f.y+t*f.fall*speed)%1)*(h+40)-20",
        "f.x*w+Math.sin(t*1.3+f.phase)*f.sway",
        "f.order>amount",
        "f.el.style.transform=",
        "el.style.width=el.style.height=",
    ] {
        if !s.contains(pattern) {
            return None;
        }
    }
    let count = number_after(&s, "constN=", ';')?;
    if count.fract() != 0.0 || !(1.0..=4096.0).contains(&count) {
        return None;
    }
    // Parse the supported numeric parameters; reject changed expressions.
    let size_base = number_after(&s, "constsize=", '+')?;

    let size_expr = s.split_once("constsize=")?.1.split_once(';')?.0;
    let size_factor = size_expr
        .strip_prefix(&format!("{size_base}+"))?
        .strip_prefix("near*near*")?
        .parse::<f64>()
        .ok()?;
    let fall_base = number_after(&s, "fall:", '+')?;
    let fall_factor = s
        .split_once("fall:")?
        .1
        .split_once(',')?
        .0
        .strip_prefix(&format!("{fall_base}+"))?
        .strip_prefix("near*")?
        .parse::<f64>()
        .ok()?;
    let sway_base = number_after(&s, "sway:", '+')?;
    let sway_factor = s
        .split_once("sway:")?
        .1
        .split_once(',')?
        .0
        .strip_prefix(&format!("{sway_base}+hash(i+0.5)*"))?
        .parse::<f64>()
        .ok()?;
    let alpha_base = number_after(&s, "String(", '+')?;
    let alpha_factor = s
        .split_once("String(")?
        .1
        .split_once(')')?
        .0
        .strip_prefix(&format!("{alpha_base}+"))?
        .strip_prefix("near*")?
        .parse::<f64>()
        .ok()?;
    let prop = |name: &str| {
        properties
            .iter()
            .rev()
            .find(|(key, _)| key == name)
            .map(|(_, v)| v.trim())
    };
    let color = prop("--color").unwrap_or("#ffffff").to_owned();
    let amount = prop("--amount")
        .unwrap_or("1")
        .parse::<f64>()
        .ok()?
        .clamp(0.0, 1.0);
    let speed = prop("--speed").unwrap_or("1").parse::<f64>().ok()?;
    if !speed.is_finite() {
        return None;
    }
    let hash = |n: f64| {
        let x = (n * 127.1 + 311.7).sin() * 43758.5453;
        x - x.floor()
    };
    let mut particles = Vec::new();
    for i in 0..count as usize {
        let i = i as f64;
        if hash(i + 0.2) > amount {
            continue;
        }
        let near = hash(i + 0.3);
        particles.push(QiCutParticle {
            x: hash(i + 0.7),
            y: hash(i + 0.9),
            radius_px: (size_base + near * near * size_factor) / 2.0,
            fall_per_second: (fall_base + near * fall_factor) * speed,
            sway_px: sway_base + hash(i + 0.5) * sway_factor,
            phase: hash(i + 0.1) * (6283.0 / 1000.0),
            opacity: (alpha_base + near * alpha_factor).clamp(0.0, 1.0),
            blur_sigma_px: ((size_base + near * near * size_factor - 7.0) / 2.0).max(0.0),
            drift_x_px_per_cycle: 0.0,
            streak: None,
            wander: None,
            pulse: None,
            glow: None,
        });
    }
    let field = QiCutParticleField {
        width,
        height,
        color,
        sway_frequency: 1.3,
        vertical_padding_px: 20.0,
        vertical_range_px: None,
        wrap_x: false,
        fade_in_seconds: 0.0,
        fade_out_seconds: 0.0,
        fade_end_seconds: None,
        particles,
    };
    field.validate().ok()?;
    Some(field)
}

// Recognize the bounded canvas particle loop used by OpenFilm snow scenes.
fn qicut_canvas_particles(s: &str, width: u32, height: u32) -> Option<QiCutParticleField> {
    for pattern in [
        "c.getContext('2d')",
        "seed=(seed*16807)%2147483647",
        "returnseed/2147483647",
        "Array.from({length:",
        "x:rnd(),y:rnd(),r:",
        "v:",
        "w:rnd()",
        "((f.y+f.v*t)%1)*H",
        "Math.sin(f.w+t*",
        "g.arc(x,y,f.r,0,6.2832)",
        "g.fill()",
        "g.fillStyle=`rgba(255,255,255,",
        "for(constfofflakes)",
    ] {
        if !s.contains(pattern) {
            return None;
        }
    }
    let seed = number_after(s, "letseed=", ';')?;
    let count = number_after(s, "Array.from({length:", '}')?;
    if seed.fract() != 0.0
        || !(1.0..2147483647.0).contains(&seed)
        || count.fract() != 0.0
        || !(1.0..=4096.0).contains(&count)
    {
        return None;
    }
    let radius = s.split_once("y:rnd(),r:")?.1.split_once(",v:")?.0;
    let (rbase, rscale) = radius.split_once("+rnd()*")?;
    let (vbase, vscale) = s
        .split_once(",v:")?
        .1
        .split_once(",w:rnd()")?
        .0
        .split_once("+rnd()*")?;
    let rbase: f64 = rbase.parse().ok()?;
    let rscale: f64 = rscale.parse().ok()?;
    let vbase: f64 = vbase.parse().ok()?;
    let vscale: f64 = vscale.parse().ok()?;
    let phase_scale: f64 = s
        .split_once(",w:rnd()*")?
        .1
        .split_once('}')?
        .0
        .parse()
        .ok()?;
    let (frequency, rest) = s.split_once("Math.sin(f.w+t*")?.1.split_once(")*")?;
    let frequency: f64 = frequency.parse().ok()?;
    let (amplitude, _) = rest.split_once("+W)%W")?;
    let amplitude: f64 = amplitude.parse().ok()?;
    let fade = s.split_once("constfade=Math.min(1,t/")?.1;
    let (fade_in, fade) = fade.split_once(")*Math.min(1,(")?;
    let (duration, fade_out) = fade.split_once("-t)/")?;
    let fade_out = fade_out.split_once(')')?.0;
    let fade_in: f64 = fade_in.parse().ok()?;
    let fade_out: f64 = fade_out.parse().ok()?;
    let duration: f64 = duration.parse().ok()?;
    let alpha: f64 = s
        .split_once(",${")?
        .1
        .split_once("*fade}")?
        .0
        .parse()
        .ok()?;
    let mut state = seed as u64;
    let mut random = || {
        state = state * 16807 % 2147483647;
        state as f64 / 2147483647.0
    };
    let mut particles = Vec::with_capacity(count as usize);
    for _ in 0..count as usize {
        particles.push(QiCutParticle {
            x: random(),
            y: random(),
            radius_px: rbase + random() * rscale,
            fall_per_second: vbase + random() * vscale,
            phase: random() * phase_scale,
            sway_px: amplitude,
            opacity: alpha,
            blur_sigma_px: 0.0,
            drift_x_px_per_cycle: 0.0,
            streak: None,
            wander: None,
            pulse: None,
            glow: None,
        });
    }
    let field = QiCutParticleField {
        width,
        height,
        color: "#ffffff".into(),
        sway_frequency: frequency,
        vertical_padding_px: 0.0,
        vertical_range_px: None,
        wrap_x: true,
        fade_in_seconds: fade_in,
        fade_out_seconds: fade_out,
        fade_end_seconds: Some(duration),
        particles,
    };
    field.validate().ok()?;
    Some(field)
}

// CSS scatter animation with independently phased, tapered falling streaks.
fn qicut_rain_particles(s: &str, css: &str, width: u32, height: u32) -> Option<QiCutParticleField> {
    let css: String = css.chars().filter(|c| !c.is_whitespace()).collect();
    let rule = css.split_once("i{")?.1.split_once('}')?.0;
    let keyframes = css.split_once("@keyframesr{")?.1;
    let vh = |source: &str, marker: &str| -> Option<f64> {
        source
            .split_once(marker)?
            .1
            .split_once("vh")?
            .0
            .parse::<f64>()
            .ok()
    };
    let h = f64::from(height);
    let top = vh(rule, "top:")? * h / 100.0;
    let streak_height = vh(rule, "height:")? * h / 100.0;
    let travel_x = vh(keyframes, "translate(")? * h / 100.0;
    let travel_y = vh(keyframes, "vh,")? * h / 100.0;
    let streak_width = rule
        .split_once("width:")?
        .1
        .split_once("px")?
        .0
        .parse::<f64>()
        .ok()?;
    let rotation = rule
        .split_once("rotate(")?
        .1
        .split_once("deg")?
        .0
        .parse::<f64>()
        .ok()?;
    let rgb = rule
        .split_once("rgba(")?
        .1
        .split_once(')')?
        .0
        .split(',')
        .map(str::parse::<f64>)
        .collect::<Result<Vec<_>, _>>()
        .ok()?;
    if rgb.len() != 4
        || !rgb.iter().all(|v| v.is_finite())
        || rgb[3] < 0.0
        || rgb[3] > 1.0
        || !rgb[..3].iter().all(|v| (0.0..=255.0).contains(v))
        || !keyframes.contains(&format!("rotate({rotation}deg)"))
    {
        return None;
    }
    let color = format!(
        "#{:02x}{:02x}{:02x}",
        rgb[0] as u8, rgb[1] as u8, rgb[2] as u8
    );
    for pattern in [
        "Math.sin(n*127.1+311.7)*43758.5453",
        "hash(i*7.31+k)",
        "document.createElement('i')",
        "el.style.left=`${r(1)*120}%`",
        "el.style.animationDuration=",
        "el.style.animationDelay=",
    ] {
        if !s.contains(pattern) {
            return None;
        }
    }

    let count = s
        .rsplit_once("scatter(")?
        .1
        .split_once(',')?
        .0
        .parse::<f64>()
        .ok()?;
    if count.fract() != 0.0 || !(0.0..=4096.0).contains(&count) {
        return None;
    }
    let (duration_base, duration_scale) = s
        .split_once("el.style.animationDuration=`${")?
        .1
        .split_once("}s`")?
        .0
        .split_once("+r(2)*")?;
    let delay_scale = s
        .split_once("el.style.animationDelay=`${-r(3)*")?
        .1
        .split_once("}s`")?
        .0
        .parse::<f64>()
        .ok()?;
    let (alpha_base, alpha_scale) = s
        .split_once("el.style.opacity=String(")?
        .1
        .split_once("+r(4)*")?;
    let alpha_scale = alpha_scale.split_once(')')?.0;
    let duration_base: f64 = duration_base.parse().ok()?;
    let duration_scale: f64 = duration_scale.parse().ok()?;
    let alpha_base: f64 = alpha_base.parse().ok()?;
    let alpha_scale: f64 = alpha_scale.parse().ok()?;
    let hash = |n: f64| {
        let x = (n * 127.1 + 311.7).sin() * 43758.5453;
        x - x.floor()
    };
    let mut particles = Vec::with_capacity(count as usize);
    for i in 0..count as usize {
        let r = |k: f64| hash(i as f64 * 7.31 + k);
        let duration = duration_base + r(2.0) * duration_scale;
        if duration <= 0.0 {
            return None;
        }
        particles.push(QiCutParticle {
            x: r(1.0) * 1.2,
            y: (r(3.0) * delay_scale / duration).rem_euclid(1.0),
            radius_px: 0.75,
            fall_per_second: 1.0 / duration,
            sway_px: 0.0,
            phase: 0.0,
            opacity: ((alpha_base + r(4.0) * alpha_scale) * rgb[3]).clamp(0.0, 1.0),
            blur_sigma_px: 0.0,
            drift_x_px_per_cycle: travel_x,
            streak: Some(qicut_project::QiCutParticleStreak {
                width_px: streak_width,
                height_px: streak_height,
                rotation_deg: rotation,
            }),
            wander: None,
            pulse: None,
            glow: None,
        });
    }
    let field = QiCutParticleField {
        width,
        height,
        color,
        sway_frequency: 0.0,
        vertical_padding_px: 0.0,
        vertical_range_px: Some((top + streak_height / 2.0, travel_y)),
        wrap_x: false,
        fade_in_seconds: 0.0,
        fade_out_seconds: 0.0,
        fade_end_seconds: None,
        particles,
    };
    field.validate().ok()?;
    Some(field)
}

// Convert the library's three-wave firefly motion and pulsing radial sprites.
#[allow(clippy::approx_constant)] // Match the reference script's literal phase scale.
fn qicut_firefly_particles(
    s: &str,
    width: u32,
    height: u32,
    properties: &[(String, String)],
) -> Option<QiCutParticleField> {
    for marker in [
        "Math.sin(n*127.1+311.7)*43758.5453",
        "hash(i*13.37+k)",
        "constflies=Array.from({length:N},(_,i)=>",
        "y:0.25+Math.pow(r(3),0.7)*0.7",
        "fx:[0.11+r(5)*0.12,0.23+r(6)*0.2,0.5+r(7)*0.4]",
        "fy:[0.09+r(8)*0.1,0.27+r(9)*0.2,0.6+r(10)*0.4]",
        "px:[r(11),r(12),r(13)].map((v)=>v*6.283)",
        "py:[r(14),r(15),r(16)].map((v)=>v*6.283)",
        "0.06+f.depth*0.08",
        "Math.sin(tt*f.fx[0]+f.px[0])",
        "Math.sin(tt*f.fy[2]+f.py[2])",
        "pulse((tt*f.rate+f.beat)%1)",
        "ctx.globalCompositeOperation='lighter'",
        "ctx.drawImage(img,",
        "r.addColorStop(0.18,`rgba(${c},0.85)`)",
        "r.addColorStop(0.45,`rgba(${c},0.22)`)",
        "p<0.12?Math.sin((p/0.12)*Math.PI/2):p<0.55?Math.pow(Math.cos(((p-0.12)/0.43)*Math.PI/2),2):0",
    ] {
        if !s.contains(marker) {
            return None;
        }
    }
    let count = number_after(s, "constN=", ';')?;
    if count.fract() != 0.0 || !(0.0..=4096.0).contains(&count) {
        return None;
    }
    let prop = |name: &str| {
        properties
            .iter()
            .rev()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.trim())
    };
    let color = prop("--color").unwrap_or("#c8ff5a");
    let hex = color.strip_prefix('#')?;
    if hex.len() != 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let rgb = [0, 2, 4].map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap_or(0) as f64);
    let amount = prop("--amount")
        .unwrap_or("1")
        .parse::<f64>()
        .ok()?
        .clamp(0.0, 1.0);
    let speed = prop("--speed").unwrap_or("1").parse::<f64>().ok()?;
    if !speed.is_finite() {
        return None;
    }
    let hash = |n: f64| {
        let x = (n * 127.1 + 311.7).sin() * 43758.5453;
        x - x.floor()
    };
    let unit = f64::from(width.min(height)) / 100.0;
    let mut particles = Vec::new();
    for i in 0..count as usize {
        let r = |k: f64| hash(i as f64 * 13.37 + k);
        if r(4.0) > amount {
            continue;
        }
        let depth = r(1.0);
        let reach = 0.06 + depth * 0.08;
        let wave = |amplitude_px, frequency, phase| QiCutParticleWave {
            amplitude_px,
            frequency: frequency * speed,
            phase,
        };
        let x = vec![
            wave(
                reach * f64::from(width),
                0.11 + r(5.0) * 0.12,
                r(11.0) * 6.283_f64,
            ),
            wave(
                reach * 0.5 * f64::from(width),
                0.23 + r(6.0) * 0.2,
                r(12.0) * 6.283_f64,
            ),
            wave(
                reach * 0.2 * f64::from(width),
                0.5 + r(7.0) * 0.4,
                r(13.0) * 6.283_f64,
            ),
        ];
        let y = vec![
            wave(
                reach * 0.7 * f64::from(height),
                0.09 + r(8.0) * 0.1,
                r(14.0) * 6.283_f64,
            ),
            wave(
                reach * 0.7 * 0.5 * f64::from(height),
                0.27 + r(9.0) * 0.2,
                r(15.0) * 6.283_f64,
            ),
            wave(
                reach * 0.7 * 0.25 * f64::from(height),
                0.6 + r(10.0) * 0.4,
                r(16.0) * 6.283_f64,
            ),
        ];
        let hue = r(19.0) - 0.5;
        let color = format!(
            "#{:02x}{:02x}{:02x}",
            (rgb[0] + hue * 60.0).round().clamp(0.0, 255.0) as u8,
            (rgb[1] + hue * 10.0).round().clamp(0.0, 255.0) as u8,
            (rgb[2] - hue * 20.0).round().clamp(0.0, 255.0) as u8
        );
        let core = (0.4 + depth * depth * 1.6) * unit;
        particles.push(QiCutParticle {
            x: r(2.0),
            y: 0.25 + r(3.0).powf(0.7) * 0.7,
            radius_px: core.max(0.1),
            fall_per_second: 0.0,
            sway_px: 0.0,
            phase: 0.0,
            opacity: 1.0,
            blur_sigma_px: 0.0,
            drift_x_px_per_cycle: 0.0,
            streak: None,
            wander: Some(QiCutParticleWander { x, y }),
            pulse: Some(QiCutParticlePulse {
                frequency: (0.25 + r(17.0) * 0.35) * speed,
                phase: r(18.0),
                floor: 0.08,
                rise: 0.12,
                end: 0.55,
            }),
            glow: Some(QiCutParticleGlow {
                radius_px: core * 9.0,
                color,
                additive: true,
            }),
        });
    }
    let field = QiCutParticleField {
        width,
        height,
        color: color.into(),
        sway_frequency: 0.0,
        vertical_padding_px: 0.0,
        vertical_range_px: None,
        wrap_x: false,
        fade_in_seconds: 0.0,
        fade_out_seconds: 0.0,
        fade_end_seconds: None,
        particles,
    };
    field.validate().ok()?;
    Some(field)
}
