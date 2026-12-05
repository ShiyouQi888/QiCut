//! Render-time helpers for static OpenFilm library filter grades.

use qicut_project::QiCutOpenFilmFilterCurves;

pub fn qicut_openfilm_filter_interpolate(neutral: f64, target: f64, amount: f64) -> f64 {
    ((neutral + (target - neutral) * amount) * 1000.0).round() / 1000.0
}

pub fn qicut_openfilm_filter_curve_cube(curves: &QiCutOpenFilmFilterCurves, amount: f64) -> String {
    let mut cube = String::from(
        "TITLE \"QiCut OpenFilm Filter Curves\"\nLUT_1D_SIZE 17\nDOMAIN_MIN 0 0 0\nDOMAIN_MAX 1 1 1\n",
    );
    for index in 0..17 {
        let input = index as f64 / 16.0;
        let at_amount =
            |target: f64| qicut_openfilm_filter_interpolate(input, target, amount).clamp(0.0, 1.0);
        cube.push_str(&format!(
            "{:.6} {:.6} {:.6}\n",
            at_amount(curves.red[index]),
            at_amount(curves.green[index]),
            at_amount(curves.blue[index])
        ));
    }
    cube
}
