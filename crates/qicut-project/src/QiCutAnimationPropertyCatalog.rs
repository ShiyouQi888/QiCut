//! Authoritative animation property rules shared by project validation and MCP discovery.

use schemars::JsonSchema;
use serde::Serialize;

use super::{
    QiCutAnimatedProperty, QiCutFaceRetouchParameter, QiCutFaceRetouchPigment, QiCutValue,
    qicut_css_color_rgba, qicut_custom_mask_css_is_valid, qicut_face_retouch_color_is_valid,
};

/// Maximum animated glyph advance used by native text layers and imported OpenFilm CSS.
pub const QICUT_TEXT_LETTER_SPACING_ANIMATION_RANGE_PX: [f64; 2] = [-256.0, 256.0];

#[derive(Clone, Copy, Debug, Serialize, JsonSchema, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum QiCutAnimatedPropertyValueRule {
    FiniteVector2,
    NonNegativeVector2,
    BoundedVector2 {
        minimum: f64,
        maximum: f64,
    },
    PositiveBoundedVector2 {
        minimum: f64,
        maximum: f64,
    },
    Scalar {
        minimum: Option<f64>,
        maximum: Option<f64>,
    },
    CornerRadiiPercent {
        component_minimum: f64,
        component_maximum: f64,
        adjacent_edge_sum_maximum: f64,
        comparison_tolerance: f64,
    },
    DropShadow {
        offset_minimum_px: f64,
        offset_maximum_px: f64,
        sigma_minimum_px: f64,
        sigma_maximum_px: f64,
        spread_minimum_px: f64,
        spread_maximum_px: f64,
        color_channel_minimum: f64,
        color_channel_maximum: f64,
        alpha_minimum: f64,
        alpha_maximum: f64,
    },
    Text {
        maximum_utf8_bytes: usize,
        nul_allowed: bool,
    },
    HexColor,
    CssColor,
    CustomMaskCss {
        maximum_keyframes: usize,
        maximum_combined_css_bytes: usize,
    },
}

#[derive(Clone, Copy, Debug, Serialize, JsonSchema, PartialEq)]
pub struct QiCutAnimatedPropertyDescriptor {
    /// Exact serialized `QiCutAnimatedProperty` accepted by keyframe tools.
    pub property: QiCutAnimatedProperty,
    /// Stable snake_case name, or the template name for an indexed property.
    pub id: &'static str,
    /// Clip keyframes use original clip-local time; layer keyframes use composition-local time.
    pub targets: &'static [&'static str],
    pub value_kind: &'static str,
    pub units: &'static str,
    pub value_rule: QiCutAnimatedPropertyValueRule,
    pub value_example: &'static str,
    pub target_requirements: &'static str,
    pub interpolation: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub property_index_range: Option<[u8; 2]>,
}

const QICUT_BOTH_VISUAL_TARGETS: &[&str] = &["clip", "composition_layer"];
const QICUT_LAYER_TARGET_ONLY: &[&str] = &["composition_layer"];
const QICUT_CLIP_TARGET_ONLY: &[&str] = &["clip"];

macro_rules! descriptor {
    ($property:expr, $id:literal, $targets:expr, $kind:literal, $units:literal,
        $rule:expr, $example:literal, $requirements:literal, $interpolation:literal) => {
        QiCutAnimatedPropertyDescriptor {
            property: $property,
            id: $id,
            targets: $targets,
            value_kind: $kind,
            units: $units,
            value_rule: $rule,
            value_example: $example,
            target_requirements: $requirements,
            interpolation: $interpolation,
            property_index_range: None,
        }
    };
}

pub fn qicut_animated_property_catalog() -> &'static [QiCutAnimatedPropertyDescriptor] {
    use QiCutAnimatedProperty as Property;
    use QiCutAnimatedPropertyValueRule as Rule;
    use QiCutFaceRetouchParameter as Face;

    macro_rules! face_retouch_descriptor {
        ($parameter:ident) => {
            QiCutAnimatedPropertyDescriptor {
                property: Property::FaceRetouch {
                    parameter: Face::$parameter
                },
                id: Face::$parameter.catalog_id(),
                targets: QICUT_CLIP_TARGET_ONLY,
                value_kind: "scalar",
                units: "normalized_control",
                value_rule: Rule::Scalar {
                    minimum: Some(Face::$parameter.bounds().0),
                    maximum: Some(Face::$parameter.bounds().1),
                },
                value_example: r#"{"kind":"scalar","value":0}"#,
                target_requirements: "Video or overlay clip with a FaceRetouch effect.",
                interpolation: "OpenFilm beauty variables switch at the eased midpoint; Hold keeps the prior value until the next keyframe.",
                property_index_range: None,
            }
        };
    }
    macro_rules! face_retouch_color_descriptor {
        ($pigment:ident) => {
            QiCutAnimatedPropertyDescriptor {
                property: Property::FaceRetouchColor {
                    pigment: QiCutFaceRetouchPigment::$pigment,
                },
                id: QiCutFaceRetouchPigment::$pigment.catalog_id(),
                targets: QICUT_CLIP_TARGET_ONLY,
                value_kind: "color",
                units: "srgb_hex_24_bit",
                value_rule: Rule::HexColor,
                value_example: r##"{"kind":"color","value":"#A62138"}"##,
                target_requirements: "Video or overlay clip with a FaceRetouch effect.",
                interpolation: "OpenFilm custom colors switch at the eased midpoint; Hold keeps the prior color until the next keyframe.",
                property_index_range: None,
            }
        };
    }

    static CATALOG: &[QiCutAnimatedPropertyDescriptor] = &[
        descriptor!(
            Property::Position,
            "position",
            QICUT_BOTH_VISUAL_TARGETS,
            "vector2",
            "pixels",
            Rule::FiniteVector2,
            r#"{"kind":"vector2","x":0,"y":0}"#,
            "Video or overlay clip, or any composition layer.",
            "Linear and Bezier interpolate both axes; Hold keeps the prior value."
        ),
        descriptor!(
            Property::Scale,
            "scale",
            QICUT_BOTH_VISUAL_TARGETS,
            "vector2",
            "scale_factor",
            Rule::NonNegativeVector2,
            r#"{"kind":"vector2","x":1,"y":1}"#,
            "Video or overlay clip, or any composition layer.",
            "Linear and Bezier interpolate both axes; Hold keeps the prior value."
        ),
        descriptor!(
            Property::Anchor,
            "anchor",
            QICUT_BOTH_VISUAL_TARGETS,
            "vector2",
            "pixels_from_fitted_box_center",
            Rule::BoundedVector2 {
                minimum: -65_536.0,
                maximum: 65_536.0
            },
            r#"{"kind":"vector2","x":0,"y":0}"#,
            "Video or overlay clip, or any composition layer.",
            "Linear and Bezier interpolate both axes; Hold keeps the prior value."
        ),
        descriptor!(
            Property::AnchorX,
            "anchor_x",
            QICUT_BOTH_VISUAL_TARGETS,
            "scalar",
            "pixels_from_fitted_box_center",
            Rule::Scalar {
                minimum: Some(-65_536.0),
                maximum: Some(65_536.0)
            },
            r#"{"kind":"scalar","value":0}"#,
            "Video or overlay clip, or any composition layer; overrides only the X component of the vector anchor track.",
            "Linear and Bezier interpolate; Hold keeps the prior value."
        ),
        descriptor!(
            Property::AnchorY,
            "anchor_y",
            QICUT_BOTH_VISUAL_TARGETS,
            "scalar",
            "pixels_from_fitted_box_center",
            Rule::Scalar {
                minimum: Some(-65_536.0),
                maximum: Some(65_536.0)
            },
            r#"{"kind":"scalar","value":0}"#,
            "Video or overlay clip, or any composition layer; overrides only the Y component of the vector anchor track.",
            "Linear and Bezier interpolate; Hold keeps the prior value."
        ),
        descriptor!(
            Property::RotationDeg,
            "rotation_deg",
            QICUT_BOTH_VISUAL_TARGETS,
            "scalar",
            "degrees",
            Rule::Scalar {
                minimum: None,
                maximum: None
            },
            r#"{"kind":"scalar","value":0}"#,
            "Video or overlay clip, or any composition layer.",
            "Linear and Bezier interpolate; Hold keeps the prior value."
        ),
        descriptor!(
            Property::DepthPx,
            "depth_px",
            QICUT_BOTH_VISUAL_TARGETS,
            "scalar",
            "pixels",
            Rule::Scalar {
                minimum: Some(-65_536.0),
                maximum: Some(65_536.0)
            },
            r#"{"kind":"scalar","value":0}"#,
            "Video or overlay clip, or any composition layer.",
            "Linear and Bezier interpolate; Hold keeps the prior value."
        ),
        descriptor!(
            Property::PerspectiveStrength,
            "perspective_strength",
            QICUT_BOTH_VISUAL_TARGETS,
            "scalar",
            "inverse_pixels",
            Rule::Scalar {
                minimum: Some(0.0),
                maximum: Some(1.0)
            },
            r#"{"kind":"scalar","value":0.0016666667}"#,
            "Video or overlay clip, or any composition layer. A value of zero removes local perspective; positive values are inverse camera distance in stage pixels.",
            "Linear and Bezier interpolate the CSS perspective matrix coefficient; Hold keeps the prior value."
        ),
        descriptor!(
            Property::RotationXDeg,
            "rotation_x_deg",
            QICUT_BOTH_VISUAL_TARGETS,
            "scalar",
            "degrees",
            Rule::Scalar {
                minimum: Some(-36_000.0),
                maximum: Some(36_000.0)
            },
            r#"{"kind":"scalar","value":0}"#,
            "Video or overlay clip, or any composition layer.",
            "Linear and Bezier interpolate; Hold keeps the prior value."
        ),
        descriptor!(
            Property::RotationYDeg,
            "rotation_y_deg",
            QICUT_BOTH_VISUAL_TARGETS,
            "scalar",
            "degrees",
            Rule::Scalar {
                minimum: Some(-36_000.0),
                maximum: Some(36_000.0)
            },
            r#"{"kind":"scalar","value":0}"#,
            "Video or overlay clip, or any composition layer.",
            "Linear and Bezier interpolate; Hold keeps the prior value."
        ),
        descriptor!(
            Property::Opacity,
            "opacity",
            QICUT_BOTH_VISUAL_TARGETS,
            "scalar",
            "normalized_0_to_1",
            Rule::Scalar {
                minimum: Some(0.0),
                maximum: Some(1.0)
            },
            r#"{"kind":"scalar","value":1}"#,
            "Video or overlay clip, or any composition layer.",
            "Linear and Bezier interpolate; sampled opacity is clamped to 0..1."
        ),
        descriptor!(
            Property::AudioGain,
            "audio_gain",
            QICUT_CLIP_TARGET_ONLY,
            "scalar",
            "linear_gain_multiplier",
            Rule::Scalar {
                minimum: Some(0.0),
                maximum: Some(100.0)
            },
            r#"{"kind":"scalar","value":1}"#,
            "Audio, video, or overlay clip with a rendered audio stream; 0 is silence and 1 is unity gain.",
            "Linear, Hold, and Bezier interpolate using the same clip-local timebase as other animation tracks."
        ),
        descriptor!(
            Property::AudioPan,
            "audio_pan",
            QICUT_CLIP_TARGET_ONLY,
            "scalar",
            "stereo_balance_minus1_to_1",
            Rule::Scalar {
                minimum: Some(-1.0),
                maximum: Some(1.0)
            },
            r#"{"kind":"scalar","value":0}"#,
            "Audio, video, or overlay clip with a rendered audio stream; -1 is full left, 0 is center, and 1 is full right.",
            "Linear, Hold, and Bezier interpolate using the same clip-local timebase as other animation tracks."
        ),
        descriptor!(
            Property::MaskPosition,
            "mask_position",
            QICUT_BOTH_VISUAL_TARGETS,
            "vector2",
            "percent",
            Rule::BoundedVector2 {
                minimum: -500.0,
                maximum: 600.0
            },
            r#"{"kind":"vector2","x":50,"y":50}"#,
            "Requires a geometric mask. Values are x/y percentages; shape support follows the mask rules.",
            "Matching mask-position tracks interpolate resolved offsets; otherwise the value switches at the eased midpoint."
        ),
        descriptor!(
            Property::MaskSize,
            "mask_size",
            QICUT_BOTH_VISUAL_TARGETS,
            "vector2",
            "percent",
            Rule::BoundedVector2 {
                minimum: 0.0,
                maximum: 1_000.0
            },
            r#"{"kind":"vector2","x":100,"y":100}"#,
            "Requires a geometric mask. Zero collapses that mask dimension.",
            "Compatible single-gradient values interpolate; other values switch at the eased midpoint."
        ),
        descriptor!(
            Property::MaskRotationDeg,
            "mask_rotation_deg",
            QICUT_BOTH_VISUAL_TARGETS,
            "scalar",
            "degrees",
            Rule::Scalar {
                minimum: Some(-180.0),
                maximum: Some(180.0)
            },
            r#"{"kind":"scalar","value":0}"#,
            "Requires a geometric mask; ellipse masks cannot rotate.",
            "Linear and Bezier interpolate; Hold keeps the prior value."
        ),
        descriptor!(
            Property::MaskFeatherPercent,
            "mask_feather_percent",
            QICUT_BOTH_VISUAL_TARGETS,
            "scalar",
            "percent",
            Rule::Scalar {
                minimum: Some(0.0),
                maximum: Some(100.0)
            },
            r#"{"kind":"scalar","value":0}"#,
            "Requires a geometric mask; unsupported for star and heart shapes.",
            "Linear and Bezier interpolate; Hold keeps the prior value."
        ),
        descriptor!(
            Property::MaskRadiusPercent,
            "mask_radius_percent",
            QICUT_BOTH_VISUAL_TARGETS,
            "scalar",
            "percent",
            Rule::Scalar {
                minimum: Some(0.0),
                maximum: Some(100.0)
            },
            r#"{"kind":"scalar","value":0}"#,
            "Requires a rectangular geometric mask without custom corner radii.",
            "Linear and Bezier interpolate; Hold keeps the prior value."
        ),
        descriptor!(
            Property::MaskCornerRadiiPercent,
            "mask_corner_radii_percent",
            QICUT_BOTH_VISUAL_TARGETS,
            "corner_radii",
            "percent",
            Rule::CornerRadiiPercent {
                component_minimum: 0.0,
                component_maximum: 100.0,
                adjacent_edge_sum_maximum: 100.0,
                comparison_tolerance: 1e-9
            },
            r#"{"kind":"corner_radii","value":{"top_left":{"x_percent":0,"y_percent":0},"top_right":{"x_percent":0,"y_percent":0},"bottom_right":{"x_percent":0,"y_percent":0},"bottom_left":{"x_percent":0,"y_percent":0}}}"#,
            "Requires a rectangular geometric mask; adjacent radii sums per edge cannot exceed 100%.",
            "Linear and Bezier interpolate each corner component; Hold keeps the prior value."
        ),
        descriptor!(
            Property::BorderRadiusPercent,
            "border_radius_percent",
            QICUT_BOTH_VISUAL_TARGETS,
            "corner_radii",
            "percent",
            Rule::CornerRadiiPercent {
                component_minimum: 0.0,
                component_maximum: 100.0,
                adjacent_edge_sum_maximum: 100.0,
                comparison_tolerance: 1e-9
            },
            r#"{"kind":"corner_radii","value":{"top_left":{"x_percent":0,"y_percent":0},"top_right":{"x_percent":0,"y_percent":0},"bottom_right":{"x_percent":0,"y_percent":0},"bottom_left":{"x_percent":0,"y_percent":0}}}"#,
            "Applies to the element box independently of any geometric mask.",
            "Linear and Bezier interpolate each corner component; Hold keeps the prior value."
        ),
        descriptor!(
            Property::StrokeTrimPercent,
            "stroke_trim_percent",
            QICUT_LAYER_TARGET_ONLY,
            "scalar",
            "percent_0_to_100",
            Rule::Scalar {
                minimum: Some(0.0),
                maximum: Some(100.0)
            },
            r#"{"kind":"scalar","value":100}"#,
            "Static SVG composition layer with a stroked path and a single positive stroke-dasharray length.",
            "Linear, Bezier, and Hold are sampled at the render frame rate and update stroke-dashoffset."
        ),
        descriptor!(
            Property::CustomMaskCss,
            "custom_mask_css",
            QICUT_BOTH_VISUAL_TARGETS,
            "custom_mask_css",
            "css_mask_fields",
            Rule::CustomMaskCss {
                maximum_keyframes: 32,
                maximum_combined_css_bytes: 262_144
            },
            r#"{"kind":"custom_mask_css","value":null}"#,
            "Accepts QiCutCustomMaskCss fields; null clears the custom mask at that key. Bounded per track.",
            "Matching gradient layers with unchanged per-layer dimensions interpolate each resolved mask-position independently. Numeric mask-size interpolation remains limited to supported single-gradient forms. Other CSS fields switch at the eased midpoint."
        ),
        descriptor!(
            Property::FilterBrightness,
            "filter_brightness",
            QICUT_BOTH_VISUAL_TARGETS,
            "scalar",
            "css_brightness_multiplier",
            Rule::Scalar {
                minimum: Some(0.0),
                maximum: Some(4.0)
            },
            r#"{"kind":"scalar","value":1}"#,
            "Video or overlay clip, or any composition layer.",
            "Linear and Bezier interpolate; Hold keeps the prior value."
        ),
        descriptor!(
            Property::FilterContrast,
            "filter_contrast",
            QICUT_BOTH_VISUAL_TARGETS,
            "scalar",
            "css_contrast_multiplier",
            Rule::Scalar {
                minimum: Some(0.0),
                maximum: Some(4.0)
            },
            r#"{"kind":"scalar","value":1}"#,
            "Video or overlay clip, or any composition layer.",
            "Linear and Bezier interpolate; Hold keeps the prior value."
        ),
        descriptor!(
            Property::FilterSaturation,
            "filter_saturation",
            QICUT_BOTH_VISUAL_TARGETS,
            "scalar",
            "css_saturate_multiplier",
            Rule::Scalar {
                minimum: Some(0.0),
                maximum: Some(3.0)
            },
            r#"{"kind":"scalar","value":1}"#,
            "Video or overlay clip, or any composition layer.",
            "Linear and Bezier interpolate; Hold keeps the prior value."
        ),
        descriptor!(
            Property::FilterHueDeg,
            "filter_hue_deg",
            QICUT_BOTH_VISUAL_TARGETS,
            "scalar",
            "degrees",
            Rule::Scalar {
                minimum: Some(-36_000.0),
                maximum: Some(36_000.0)
            },
            r#"{"kind":"scalar","value":0}"#,
            "Video or overlay clip, or any composition layer.",
            "Linear and Bezier interpolate; Hold keeps the prior value."
        ),
        descriptor!(
            Property::FilterGrayscale,
            "filter_grayscale",
            QICUT_BOTH_VISUAL_TARGETS,
            "scalar",
            "normalized_0_to_1",
            Rule::Scalar {
                minimum: Some(0.0),
                maximum: Some(1.0)
            },
            r#"{"kind":"scalar","value":0}"#,
            "Video or overlay clip, or any composition layer.",
            "Linear and Bezier interpolate; Hold keeps the prior value."
        ),
        descriptor!(
            Property::FilterSepia,
            "filter_sepia",
            QICUT_BOTH_VISUAL_TARGETS,
            "scalar",
            "normalized_0_to_1",
            Rule::Scalar {
                minimum: Some(0.0),
                maximum: Some(1.0)
            },
            r#"{"kind":"scalar","value":0}"#,
            "Video or overlay clip, or any composition layer.",
            "Linear and Bezier interpolate; Hold keeps the prior value."
        ),
        descriptor!(
            Property::FilterInvert,
            "filter_invert",
            QICUT_BOTH_VISUAL_TARGETS,
            "scalar",
            "normalized_0_to_1",
            Rule::Scalar {
                minimum: Some(0.0),
                maximum: Some(1.0)
            },
            r#"{"kind":"scalar","value":0}"#,
            "Video or overlay clip, or any composition layer.",
            "Linear and Bezier interpolate; Hold keeps the prior value."
        ),
        face_retouch_descriptor!(Smooth),
        face_retouch_descriptor!(Light),
        face_retouch_descriptor!(Warm),
        face_retouch_descriptor!(Rosy),
        face_retouch_descriptor!(Detail),
        face_retouch_descriptor!(Even),
        face_retouch_descriptor!(Blemish),
        face_retouch_descriptor!(Highlights),
        face_retouch_descriptor!(DarkCircles),
        face_retouch_descriptor!(EyeBright),
        face_retouch_descriptor!(Teeth),
        face_retouch_descriptor!(Slim),
        face_retouch_descriptor!(Jaw),
        face_retouch_descriptor!(Chin),
        face_retouch_descriptor!(Eyes),
        face_retouch_descriptor!(Nose),
        face_retouch_descriptor!(Lip),
        face_retouch_descriptor!(Blush),
        face_retouch_descriptor!(Shadow),
        face_retouch_descriptor!(Quality),
        face_retouch_descriptor!(ProtectGlasses),
        face_retouch_descriptor!(TextureRetention),
        descriptor!(
            Property::FilterBlurPx,
            "filter_blur_px",
            QICUT_BOTH_VISUAL_TARGETS,
            "scalar",
            "pixels",
            Rule::Scalar {
                minimum: Some(0.0),
                maximum: Some(64.0)
            },
            r#"{"kind":"scalar","value":0}"#,
            "Video or overlay clip, or any composition layer.",
            "Linear and Bezier interpolate; sampled at render frame rate."
        ),
        descriptor!(
            Property::FilterGlowPx,
            "filter_glow_px",
            QICUT_BOTH_VISUAL_TARGETS,
            "scalar",
            "pixels",
            Rule::Scalar {
                minimum: Some(0.0),
                maximum: Some(64.0)
            },
            r#"{"kind":"scalar","value":0}"#,
            "Video or overlay clip, or any composition layer.",
            "Linear and Bezier interpolate; sampled at render frame rate."
        ),
        descriptor!(
            Property::FilterDropShadow,
            "filter_drop_shadow",
            QICUT_BOTH_VISUAL_TARGETS,
            "drop_shadow",
            "pixels_and_rgba",
            Rule::DropShadow {
                offset_minimum_px: -4096.0,
                offset_maximum_px: 4096.0,
                sigma_minimum_px: 0.0,
                sigma_maximum_px: 64.0,
                spread_minimum_px: -256.0,
                spread_maximum_px: 256.0,
                color_channel_minimum: 0.0,
                color_channel_maximum: 255.0,
                alpha_minimum: 0.0,
                alpha_maximum: 1.0
            },
            r#"{"kind":"drop_shadow","offset_x_px":0,"offset_y_px":0,"sigma_px":0,"spread_px":0,"red":0,"green":0,"blue":0,"alpha":1,"inset":false}"#,
            "The first CSS drop-shadow() entry. Video or overlay clip, or any composition layer.",
            "Linear and Bezier interpolate the eight numeric channels; inset switches discretely at the eased midpoint. Hold keeps the prior value."
        ),
        QiCutAnimatedPropertyDescriptor {
            property: Property::FilterDropShadowAt { index: 1 },
            id: "filter_drop_shadow_at",
            targets: QICUT_BOTH_VISUAL_TARGETS,
            value_kind: "drop_shadow",
            units: "pixels_and_rgba",
            value_rule: Rule::DropShadow {
                offset_minimum_px: -4096.0,
                offset_maximum_px: 4096.0,
                sigma_minimum_px: 0.0,
                sigma_maximum_px: 64.0,
                spread_minimum_px: -256.0,
                spread_maximum_px: 256.0,
                color_channel_minimum: 0.0,
                color_channel_maximum: 255.0,
                alpha_minimum: 0.0,
                alpha_maximum: 1.0,
            },
            value_example: r#"{"kind":"drop_shadow","offset_x_px":0,"offset_y_px":0,"sigma_px":0,"spread_px":0,"red":0,"green":0,"blue":0,"alpha":1,"inset":false}"#,
            target_requirements: "Addresses one indexed CSS shadow channel. Indices 1–15 address CSS filter drop-shadow() ordinals 1–15; indices 16–71 address OpenFilm box-shadow repeat tracks 0–55. Video or overlay clip, or any composition layer.",
            interpolation: "Linear and Bezier interpolate the eight numeric channels; inset switches discretely at the eased midpoint. Hold keeps the prior value.",
            property_index_range: Some([1, 71]),
        },
        descriptor!(
            Property::Text,
            "text",
            QICUT_LAYER_TARGET_ONLY,
            "text",
            "utf8_string",
            Rule::Text {
                maximum_utf8_bytes: 16_384,
                nul_allowed: false
            },
            r#"{"kind":"text","value":"QiCut"}"#,
            "Composition text layer only.",
            "Linear, Bezier, and Hold use the eased midpoint to switch discrete text values."
        ),
        descriptor!(
            Property::TextColor,
            "text_color",
            QICUT_LAYER_TARGET_ONLY,
            "color",
            "css_srgb_color",
            Rule::CssColor,
            r##"{"kind":"color","value":"#FFCC00"}"##,
            "Composition text layer. Accepts CSS named colors or #RGB, #RGBA, #RRGGBB, and #RRGGBBAA values.",
            "Linear and Bezier interpolate premultiplied sRGB channels and alpha; Hold keeps the prior color."
        ),
        descriptor!(
            Property::TextLetterSpacingPx,
            "text_letter_spacing_px",
            QICUT_LAYER_TARGET_ONLY,
            "scalar",
            "pixels_between_glyphs",
            Rule::Scalar {
                minimum: Some(QICUT_TEXT_LETTER_SPACING_ANIMATION_RANGE_PX[0]),
                maximum: Some(QICUT_TEXT_LETTER_SPACING_ANIMATION_RANGE_PX[1])
            },
            r#"{"kind":"scalar","value":2}"#,
            "Non-wrapping composition text layer without a split text animation.",
            "Linear and Bezier interpolate the per-glyph advance; Hold keeps the prior value."
        ),
        descriptor!(
            Property::ShapeColor,
            "shape_color",
            QICUT_LAYER_TARGET_ONLY,
            "color",
            "css_srgb_color",
            Rule::CssColor,
            r##"{"kind":"color","value":"#FF8800"}"##,
            "Composition shape layer fill, including a solid CSS background imported as a rectangle.",
            "Linear and Bezier interpolate premultiplied sRGB channels and alpha; Hold keeps the prior color."
        ),
        descriptor!(
            Property::BackgroundGradientPosition,
            "background_gradient_position",
            QICUT_LAYER_TARGET_ONLY,
            "vector2",
            "css_background_position_percent",
            Rule::BoundedVector2 {
                minimum: -10_000.0,
                maximum: 10_000.0
            },
            r#"{"kind":"vector2","x":0,"y":0}"#,
            "Composition SVG layer imported from a standalone CSS gradient background.",
            "Linear and Bezier interpolate both background-position percentage axes; Hold keeps the prior value."
        ),
        descriptor!(
            Property::BackgroundGradientSize,
            "background_gradient_size",
            QICUT_LAYER_TARGET_ONLY,
            "vector2",
            "css_background_size_percent",
            Rule::PositiveBoundedVector2 {
                minimum: 0.01,
                maximum: 10_000.0
            },
            r#"{"kind":"vector2","x":100,"y":100}"#,
            "Composition SVG layer imported from a standalone CSS gradient background.",
            "Linear and Bezier interpolate both background-size percentage axes; Hold keeps the prior value."
        ),
        QiCutAnimatedPropertyDescriptor {
            property: Property::BackgroundGradientStopColorAt { index: 0 },
            id: "background_gradient_stop_color_at",
            targets: QICUT_LAYER_TARGET_ONLY,
            value_kind: "color",
            units: "css_srgb_color",
            value_rule: Rule::CssColor,
            value_example: r##"{"kind":"color","value":"#FF8800"}"##,
            target_requirements: "Composition SVG layer imported from a CSS gradient; index is the zero-based stop ordinal from 0 through 15.",
            interpolation: "Linear and Bezier interpolate premultiplied sRGB channels and alpha; Hold keeps the prior color.",
            property_index_range: Some([0, 15]),
        },
        descriptor!(
            Property::BackgroundImagePosition,
            "background_image_position",
            QICUT_LAYER_TARGET_ONLY,
            "vector2",
            "css_background_position_percent",
            Rule::BoundedVector2 {
                minimum: -10_000.0,
                maximum: 10_000.0
            },
            r#"{"kind":"vector2","x":50,"y":50}"#,
            "Composition image/video asset or static SVG artwork layer with fitted source content.",
            "Linear and Bezier interpolate both object-position percentage axes; Hold keeps the prior value."
        ),
        descriptor!(
            Property::BackgroundImageSize,
            "background_image_size",
            QICUT_LAYER_TARGET_ONLY,
            "vector2",
            "css_background_size_percent",
            Rule::BoundedVector2 {
                minimum: 0.01,
                maximum: 10_000.0
            },
            r#"{"kind":"vector2","x":100,"y":100}"#,
            "Composition image/video asset or static SVG artwork layer using percentage-sized background geometry.",
            "Linear and Bezier interpolate both background-size percentage axes; Hold keeps the prior value."
        ),
        descriptor!(
            Property::TextGradientPosition,
            "text_gradient_position",
            QICUT_LAYER_TARGET_ONLY,
            "vector2",
            "css_background_position_percent",
            Rule::BoundedVector2 {
                minimum: -10_000.0,
                maximum: 10_000.0
            },
            r#"{"kind":"vector2","x":0,"y":0}"#,
            "Composition text layer with a native gradient fill.",
            "Linear and Bezier interpolate both CSS background-position percentage axes; Hold keeps the prior value."
        ),
        descriptor!(
            Property::TextGradientSize,
            "text_gradient_size",
            QICUT_LAYER_TARGET_ONLY,
            "vector2",
            "css_background_size_percent",
            Rule::PositiveBoundedVector2 {
                minimum: 0.01,
                maximum: 10_000.0
            },
            r#"{"kind":"vector2","x":100,"y":100}"#,
            "Composition text layer with a native gradient fill.",
            "Linear and Bezier interpolate both CSS background-size percentage axes; Hold keeps the prior value."
        ),
        QiCutAnimatedPropertyDescriptor {
            property: Property::TextGradientStopColorAt { index: 0 },
            id: "text_gradient_stop_color_at",
            targets: QICUT_LAYER_TARGET_ONLY,
            value_kind: "color",
            units: "css_srgb_color",
            value_rule: Rule::CssColor,
            value_example: r##"{"kind":"color","value":"#FF8800"}"##,
            target_requirements: "Composition text layer with a native gradient fill; index is the zero-based stop ordinal from 0 through 15.",
            interpolation: "Linear and Bezier interpolate premultiplied sRGB channels and alpha; Hold keeps the prior color.",
            property_index_range: Some([0, 15]),
        },
        face_retouch_color_descriptor!(Lip),
        face_retouch_color_descriptor!(Blush),
        face_retouch_color_descriptor!(Shadow),
    ];
    CATALOG
}

pub fn qicut_animated_property_value_is_valid(
    property: QiCutAnimatedProperty,
    value: &QiCutValue,
) -> bool {
    use QiCutAnimatedPropertyValueRule as Rule;

    let Some(descriptor) = qicut_animated_property_catalog().iter().find(|descriptor| {
        match (descriptor.id, property) {
            ("filter_drop_shadow_at", QiCutAnimatedProperty::FilterDropShadowAt { index }) => {
                (1..=71).contains(&index)
            }
            (
                "background_gradient_stop_color_at",
                QiCutAnimatedProperty::BackgroundGradientStopColorAt { index },
            ) => index <= 15,
            (
                "text_gradient_stop_color_at",
                QiCutAnimatedProperty::TextGradientStopColorAt { index },
            ) => index <= 15,
            (_, candidate) => descriptor.property == candidate,
        }
    }) else {
        return false;
    };

    match (descriptor.value_rule, value) {
        (Rule::FiniteVector2, QiCutValue::Vector2 { x, y }) => x.is_finite() && y.is_finite(),
        (Rule::NonNegativeVector2, QiCutValue::Vector2 { x, y }) => {
            x.is_finite() && y.is_finite() && *x >= 0.0 && *y >= 0.0
        }
        (Rule::BoundedVector2 { minimum, maximum }, QiCutValue::Vector2 { x, y }) => {
            x.is_finite()
                && y.is_finite()
                && (minimum..=maximum).contains(x)
                && (minimum..=maximum).contains(y)
        }
        (Rule::PositiveBoundedVector2 { minimum, maximum }, QiCutValue::Vector2 { x, y }) => {
            x.is_finite()
                && y.is_finite()
                && (minimum..=maximum).contains(x)
                && (minimum..=maximum).contains(y)
        }
        (Rule::Scalar { minimum, maximum }, QiCutValue::Scalar { value }) => {
            value.is_finite()
                && minimum.is_none_or(|minimum| *value >= minimum)
                && maximum.is_none_or(|maximum| *value <= maximum)
        }
        (
            Rule::CornerRadiiPercent {
                component_minimum,
                component_maximum,
                adjacent_edge_sum_maximum,
                comparison_tolerance,
            },
            QiCutValue::CornerRadii { value },
        ) => qicut_corner_radii_are_valid_with_bounds(
            *value,
            component_minimum,
            component_maximum,
            adjacent_edge_sum_maximum,
            comparison_tolerance,
        ),
        (
            Rule::DropShadow {
                offset_minimum_px,
                offset_maximum_px,
                sigma_minimum_px,
                sigma_maximum_px,
                spread_minimum_px,
                spread_maximum_px,
                color_channel_minimum,
                color_channel_maximum,
                alpha_minimum,
                alpha_maximum,
            },
            QiCutValue::DropShadow {
                offset_x_px,
                offset_y_px,
                sigma_px,
                spread_px,
                red,
                green,
                blue,
                alpha,
                ..
            },
        ) => {
            offset_x_px.is_finite()
                && (offset_minimum_px..=offset_maximum_px).contains(offset_x_px)
                && offset_y_px.is_finite()
                && (offset_minimum_px..=offset_maximum_px).contains(offset_y_px)
                && sigma_px.is_finite()
                && (sigma_minimum_px..=sigma_maximum_px).contains(sigma_px)
                && spread_px.is_finite()
                && (spread_minimum_px..=spread_maximum_px).contains(spread_px)
                && [red, green, blue].into_iter().all(|channel| {
                    channel.is_finite()
                        && (color_channel_minimum..=color_channel_maximum).contains(channel)
                })
                && alpha.is_finite()
                && (alpha_minimum..=alpha_maximum).contains(alpha)
        }
        (
            Rule::Text {
                maximum_utf8_bytes,
                nul_allowed,
            },
            QiCutValue::Text { value },
        ) => value.len() <= maximum_utf8_bytes && (nul_allowed || !value.contains('\0')),
        (Rule::HexColor, QiCutValue::Color { value }) => qicut_face_retouch_color_is_valid(value),
        (Rule::CssColor, QiCutValue::Color { value }) => qicut_css_color_rgba(value).is_some(),
        (Rule::CustomMaskCss { .. }, QiCutValue::CustomMaskCss { value }) => {
            value.as_ref().is_none_or(qicut_custom_mask_css_is_valid)
        }
        _ => false,
    }
}

fn qicut_corner_radii_are_valid_with_bounds(
    radii: super::QiCutCornerRadii,
    minimum: f64,
    maximum: f64,
    adjacent_sum_maximum: f64,
    comparison_tolerance: f64,
) -> bool {
    let corners = [
        radii.top_left,
        radii.top_right,
        radii.bottom_right,
        radii.bottom_left,
    ];
    corners
        .iter()
        .flat_map(|radius| [radius.x_percent, radius.y_percent])
        .all(|percent| percent.is_finite() && (minimum..=maximum).contains(&percent))
        && radii.top_left.x_percent + radii.top_right.x_percent
            <= adjacent_sum_maximum + comparison_tolerance
        && radii.bottom_left.x_percent + radii.bottom_right.x_percent
            <= adjacent_sum_maximum + comparison_tolerance
        && radii.top_left.y_percent + radii.bottom_left.y_percent
            <= adjacent_sum_maximum + comparison_tolerance
        && radii.top_right.y_percent + radii.bottom_right.y_percent
            <= adjacent_sum_maximum + comparison_tolerance
}
