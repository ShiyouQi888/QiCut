//! CSS gradient helpers for editable OpenFilm page imports.

use qicut_project::QiCutTextGradientFill;

/// Whether each gradient stop resolves to an opaque CSS color.
pub(super) fn qicut_page_gradient_is_opaque(fill: &QiCutTextGradientFill) -> bool {
    fill.stops.iter().all(|stop| {
        qicut_project::qicut_vector_css_gradient_stop_color(&stop.color)
            .is_some_and(|(_, alpha)| alpha == u8::MAX)
    })
}

/// Convert a bounded CSS gradient to an isolated SVG whose viewport matches its CSS box.
pub(super) fn qicut_page_background_gradient_svg(
    fill: &QiCutTextGradientFill,
    width: u32,
    height: u32,
) -> Result<String, String> {
    qicut_project::qicut_vector_svg_css_background_gradient(fill, width, height)
}
