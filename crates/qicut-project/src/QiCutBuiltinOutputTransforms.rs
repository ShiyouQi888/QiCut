//! OpenFilm's bundled ACEScct display-output transforms.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct QiCutBuiltinOutputTransform {
    /// Stable profile key used by MCP and desktop selection.
    pub id: &'static str,
    /// Human-readable display target shown in native editors and AI catalogs.
    pub title: &'static str,
    /// Working-space and display characteristics from the upstream transform.
    pub description: &'static str,
    /// Original OpenFilm Common Transform Format data.
    pub ctf: &'static str,
}

const QICUT_BUILTIN_OUTPUT_TRANSFORMS: &[QiCutBuiltinOutputTransform] =
    &[QiCutBuiltinOutputTransform {
        id: "rec709",
        title: "SDR Rec.709 (ACES 2.0, 100 nit, Rec.1886)",
        description: "ACEScct to SDR Rec.709 display through the ACES 2.0 Output Transform",
        ctf: include_str!("../QiCut-Color-Transforms/QiCut-out-rec709.ctf"),
    }];

/// OpenFilm's bundled display-output profiles in ColorDesk order.
pub fn qicut_builtin_output_transform_catalog() -> &'static [QiCutBuiltinOutputTransform] {
    QICUT_BUILTIN_OUTPUT_TRANSFORMS
}

/// Find an OpenFilm display-output transform by its stable profile ID.
pub fn qicut_builtin_output_transform(id: &str) -> Option<&'static QiCutBuiltinOutputTransform> {
    QICUT_BUILTIN_OUTPUT_TRANSFORMS
        .iter()
        .find(|profile| profile.id == id)
}
