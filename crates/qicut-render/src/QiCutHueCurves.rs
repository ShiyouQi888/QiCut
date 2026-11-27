//! QiCut project-model adapter for the shared OpenFilm hue-curve kernel.

use qicut_color::qicut_hue_curves_cube as qicut_shared_hue_curves_cube;
use qicut_project::QiCutHueCurves;

pub(crate) fn qicut_hue_curves_cube(curves: &QiCutHueCurves) -> Result<String, String> {
    let curves = [
        curves.hue_hue.clone(),
        curves.hue_sat.clone(),
        curves.hue_lum.clone(),
        curves.lum_sat.clone(),
        curves.sat_sat.clone(),
        curves.lum_lum.clone(),
        curves.sat_lum.clone(),
        curves.hue_fx.clone(),
    ];
    qicut_shared_hue_curves_cube(&curves)
}
