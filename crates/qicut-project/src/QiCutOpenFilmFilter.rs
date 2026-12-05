//! Self-contained curve data stored with an applied OpenFilm filter preset.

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
