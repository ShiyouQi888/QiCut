//! Self-contained curve data stored with an applied OpenFilm filter preset.

/// Interpolate a filter value with OpenFilm's three-decimal JavaScript rounding.
///
/// Keeping this in the project crate makes preview rendering and interchange
/// serialization use the same stored filter semantics.
pub fn qicut_openfilm_filter_interpolate(neutral: f64, target: f64, amount: f64) -> f64 {
    let scaled = (neutral + (target - neutral) * amount) * 1000.0;
    (scaled + 0.5).floor() / 1000.0
}

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema, PartialEq)]
pub struct QiCutOpenFilmFilterCurves {
    /// Linear lookup values for red, sampled at 17 evenly spaced inputs from 0 to 1.
    pub red: Vec<f64>,
    /// Linear lookup values for green, sampled at 17 evenly spaced inputs from 0 to 1.
    pub green: Vec<f64>,
    /// Linear lookup values for blue, sampled at 17 evenly spaced inputs from 0 to 1.
    pub blue: Vec<f64>,
}
