//! QiCut CSS blend-mode expression builders for the FFmpeg render graph.

use qicut_project::QiCutBlendMode;

use super::QiCutRenderError;

/// Build one RGB component of a CSS non-separable blend function in FFmpeg `geq` syntax.
/// The caller packs backdrop and source side by side, so the source sample is `W / 2` pixels
/// to the right of the current backdrop pixel. RGB components are normalized to 0..1 here.
pub(super) fn qicut_hsl_blend_component_expression(
    mode: QiCutBlendMode,
    output_component: usize,
) -> Result<String, QiCutRenderError> {
    if output_component > 2
        || !matches!(
            mode,
            QiCutBlendMode::Hue
                | QiCutBlendMode::Saturation
                | QiCutBlendMode::Color
                | QiCutBlendMode::Luminosity
        )
    {
        return Err(QiCutRenderError::UnsupportedBlendMode(mode));
    }

    let backdrop = ["ld(0)", "ld(1)", "ld(2)"];
    let source = ["ld(3)", "ld(4)", "ld(5)"];
    let (blend_color, target_luminosity) = match mode {
        QiCutBlendMode::Hue => (
            qicut_hsl_set_saturation(source, qicut_hsl_saturation(backdrop)),
            qicut_hsl_luminosity(backdrop),
        ),
        QiCutBlendMode::Saturation => (
            qicut_hsl_set_saturation(backdrop, qicut_hsl_saturation(source)),
            qicut_hsl_luminosity(backdrop),
        ),
        QiCutBlendMode::Color => (source.map(str::to_owned), qicut_hsl_luminosity(backdrop)),
        QiCutBlendMode::Luminosity => (backdrop.map(str::to_owned), qicut_hsl_luminosity(source)),
        _ => return Err(QiCutRenderError::UnsupportedBlendMode(mode)),
    };

    // Slots 0..5 hold the input colors, 6, 7, and 9 hold the blend color, and 8 holds
    // the target luminosity. Each geq component expression initializes its own state.
    let setup = [
        "0*st(0,r(X,Y)/255)".to_owned(),
        "0*st(1,g(X,Y)/255)".to_owned(),
        "0*st(2,b(X,Y)/255)".to_owned(),
        "0*st(3,r(X+W/2,Y)/255)".to_owned(),
        "0*st(4,g(X+W/2,Y)/255)".to_owned(),
        "0*st(5,b(X+W/2,Y)/255)".to_owned(),
        format!("0*st(6,{})", blend_color[0]),
        format!("0*st(7,{})", blend_color[1]),
        format!("0*st(9,{})", blend_color[2]),
        format!("0*st(8,{target_luminosity})"),
    ]
    .join("+");

    let blend_component_slot = [6, 7, 9][output_component];
    let blend_luminosity = qicut_hsl_luminosity(["ld(6)", "ld(7)", "ld(9)"]);
    let delta = format!("(ld(8)-({blend_luminosity}))");
    let shifted_component = format!("(ld({blend_component_slot})+{delta})");
    let shifted_minimum = format!("(min(min(ld(6),ld(7)),ld(9))+{delta})");
    let shifted_maximum = format!("(max(max(ld(6),ld(7)),ld(9))+{delta})");
    let clipped_component = format!(
        "if(lt({shifted_minimum},0),ld(8)+(({shifted_component}-ld(8))*ld(8))/max(ld(8)-{shifted_minimum},0.0000000001),if(gt({shifted_maximum},1),ld(8)+(({shifted_component}-ld(8))*(1-ld(8)))/max({shifted_maximum}-ld(8),0.0000000001),{shifted_component}))"
    );

    Ok(format!("({setup})+({clipped_component})*255"))
}

fn qicut_hsl_luminosity(color: [&str; 3]) -> String {
    format!(
        "(0.3*({})+0.59*({})+0.11*({}))",
        color[0], color[1], color[2]
    )
}

fn qicut_hsl_saturation(color: [&str; 3]) -> String {
    format!(
        "(max(max({0},{1}),{2})-min(min({0},{1}),{2}))",
        color[0], color[1], color[2]
    )
}

fn qicut_hsl_set_saturation(color: [&str; 3], saturation: String) -> [String; 3] {
    let minimum = format!("min(min({0},{1}),{2})", color[0], color[1], color[2]);
    let maximum = format!("max(max({0},{1}),{2})", color[0], color[1], color[2]);

    std::array::from_fn(|index| {
        let component = color[index];
        format!(
            "if(eq({maximum},{minimum}),0,if(eq({component},{maximum}),{saturation},if(eq({component},{minimum}),0,(({component})-({minimum}))*({saturation})/(({maximum})-({minimum})))))"
        )
    })
}
