//! Declarative project workbenches for bounded, native clip effect presets.
//! Manifests contain data only. Application uses the normal project transaction.

use qicut_core::{QiCutEditCommand, QiCutMutationResult, QiCutProjectStore};
use qicut_project::{
    QiCutAnimatedProperty, QiCutAnimationTrack, QiCutChromaKeyAlgorithm, QiCutEasing, QiCutEffect,
    qicut_animated_property_value_is_valid, qicut_effect_is_valid,
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn workbench_schema_exposes_native_effect_and_animation_shapes() {
        let schema =
            serde_json::to_value(schemars::schema_for!(QiCutDeclarativeWorkbench)).unwrap();
        let serialized = serde_json::to_string(&schema).unwrap();
        for field in [
            "native",
            "face_retouch",
            "animations",
            "keyframes",
            "effects",
        ] {
            assert!(serialized.contains(field), "missing schema field {field}");
        }
    }

    #[test]
    fn version_three_validates_native_effects_and_face_channels() {
        let manifest = json!({"native_workbench": {"version": 3, "actions": [{
            "id": "retouch", "title": "Retouch",
            "effects": [{"kind": "native", "effect": {
                "kind": "face_retouch", "smooth": 0.2, "light": 0.0, "warm": 0.0,
                "rosy": 0.0, "detail": 0.0, "even": 0.0, "blemish": 0.0,
                "highlights": 0.0, "texture_retention": 0.6
            }}],
            "animations": [{"property": {"face_retouch": {"parameter": "smooth"}},
                "keyframes": [{"at_us": 0, "value": {"kind": "scalar", "value": 0.2}, "easing": "linear"}]}]
        }]}});
        let workbench = QiCutDeclarativeWorkbench::qicut_parse(&manifest)
            .unwrap()
            .unwrap();
        assert!(
            matches!(workbench.qicut_command("retouch", "clip").unwrap(),
            QiCutEditCommand::ApplyClipWorkbench { effects, animations, .. }
            if matches!(effects.as_slice(), [QiCutEffect::FaceRetouch { .. }]) && animations.len() == 1)
        );
        let mut invalid = manifest.clone();
        invalid["native_workbench"]["actions"][0]["effects"][0]["effect"]["smooth"] = json!(2.0);
        assert!(QiCutDeclarativeWorkbench::qicut_parse(&invalid).is_err());
        let mut old = manifest;
        old["native_workbench"]["version"] = json!(2);
        assert!(QiCutDeclarativeWorkbench::qicut_parse(&old).is_err());
    }

    #[test]
    fn validates_actions_and_builds_native_commands() {
        let manifest = json!({"native_workbench": {"version": 1, "actions": [
            {"id": "warm", "title": "Warm look", "effects": [{"kind": "sepia", "amount": 0.3}]}
        ]}});
        let workbench = QiCutDeclarativeWorkbench::qicut_parse(&manifest)
            .unwrap()
            .unwrap();
        assert!(matches!(workbench.qicut_command("warm", "clip").unwrap(),
            QiCutEditCommand::AppendClipEffects { effects, .. } if effects.len() == 1));
        assert!(workbench.qicut_command("missing", "clip").is_err());
        let mut invalid = manifest;
        invalid["native_workbench"]["actions"][0]["effects"][0]["amount"] = json!(2);
        assert!(QiCutDeclarativeWorkbench::qicut_parse(&invalid).is_err());
    }

    #[test]
    fn validates_extended_effects_with_project_limits() {
        let mut manifest = json!({"native_workbench": {"version": 2, "actions": [
            {"id": "key", "title": "Key", "effects": [
                {"kind": "gamma", "value": 1.2},
                {"kind": "glow", "sigma_px": 4},
                {"kind": "drop_shadow", "offset_x_px": 2, "offset_y_px": 3, "sigma_px": 4, "color": "000000", "alpha": 0.5},
                {"kind": "chroma_key", "color": "00FF00", "similarity": 0.2, "blend": 0.1, "edge": 0.4}
            ]}
        ]}});
        let workbench = QiCutDeclarativeWorkbench::qicut_parse(&manifest)
            .unwrap()
            .unwrap();
        assert!(matches!(workbench.qicut_command("key", "clip").unwrap(),
            QiCutEditCommand::AppendClipEffects { effects, .. } if effects.len() == 4));
        manifest["native_workbench"]["actions"][0]["effects"][3]["color"] = json!("bad");
        assert!(QiCutDeclarativeWorkbench::qicut_parse(&manifest).is_err());
    }

    #[test]
    fn accepts_native_anchor_and_shadow_tracks() {
        let manifest = json!({"native_workbench": {"version": 2, "actions": [
            {"id": "move", "title": "Move", "animations": [
                {"property": "anchor_x", "keyframes": [{"at_us": 0, "value": {"kind": "scalar", "value": 10}, "easing": "linear"}]},
                {"property": "filter_drop_shadow", "keyframes": [{"at_us": 0, "value": {"kind": "drop_shadow", "offset_x_px": 1, "offset_y_px": 2, "sigma_px": 3, "red": 0, "green": 0, "blue": 0, "alpha": 1}, "easing": "linear"}]}
            ]}
        ]}});
        assert!(
            QiCutDeclarativeWorkbench::qicut_parse(&manifest)
                .unwrap()
                .is_some()
        );
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct QiCutDeclarativeWorkbench {
    pub version: u32,
    pub actions: Vec<QiCutWorkbenchAction>,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct QiCutWorkbenchAction {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub effects: Vec<QiCutWorkbenchEffect>,
    /// Version 2 replaces the specified clip animation tracks atomically.
    #[serde(default)]
    pub animations: Vec<QiCutAnimationTrack>,
}

/// A deliberately typed subset of the native renderer's effects.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum QiCutWorkbenchEffect {
    /// A complete project effect, validated by the shared project validator.
    Native {
        effect: QiCutEffect,
    },
    Brightness {
        factor: f64,
    },
    Contrast {
        factor: f64,
    },
    Saturation {
        factor: f64,
    },
    Grayscale {
        amount: f64,
    },
    Sepia {
        amount: f64,
    },
    Invert {
        amount: f64,
    },
    Hue {
        degrees: f64,
    },
    GaussianBlur {
        sigma_px: f64,
    },
    Gamma {
        value: f64,
    },
    Glow {
        sigma_px: f64,
    },
    DropShadow {
        offset_x_px: f64,
        offset_y_px: f64,
        sigma_px: f64,
        color: String,
        alpha: f64,
    },
    ChromaKey {
        color: String,
        similarity: f64,
        blend: f64,
        #[serde(default)]
        edge: f64,
        #[serde(default)]
        shrink: f64,
        #[serde(default)]
        despill: f64,
    },
}

impl QiCutWorkbenchEffect {
    fn qicut_effect(&self) -> Result<QiCutEffect, String> {
        let in_range = |v: f64, min: f64, max: f64| v.is_finite() && (min..=max).contains(&v);
        let effect = match *self {
            Self::Native { ref effect } => effect.clone(),
            Self::Brightness { factor } if in_range(factor, 0.0, 4.0) => {
                QiCutEffect::FilterBrightness { factor }
            }
            Self::Contrast { factor } if in_range(factor, 0.0, 4.0) => {
                QiCutEffect::FilterContrast { factor }
            }
            Self::Saturation { factor } if in_range(factor, 0.0, 3.0) => {
                QiCutEffect::FilterSaturation { factor }
            }
            Self::Grayscale { amount } if in_range(amount, 0.0, 1.0) => {
                QiCutEffect::FilterGrayscale { amount }
            }
            Self::Sepia { amount } if in_range(amount, 0.0, 1.0) => {
                QiCutEffect::FilterSepia { amount }
            }
            Self::Invert { amount } if in_range(amount, 0.0, 1.0) => {
                QiCutEffect::FilterInvert { amount }
            }
            Self::Hue { degrees } if in_range(degrees, -360.0, 360.0) => {
                QiCutEffect::Hue { degrees }
            }
            Self::GaussianBlur { sigma_px } if in_range(sigma_px, 0.0, 64.0) => {
                QiCutEffect::GaussianBlur { sigma_px }
            }
            Self::Gamma { value } => QiCutEffect::Gamma { value },
            Self::Glow { sigma_px } => QiCutEffect::CssGlow { sigma_px },
            Self::DropShadow {
                offset_x_px,
                offset_y_px,
                sigma_px,
                ref color,
                alpha,
            } => QiCutEffect::CssDropShadow {
                offset_x_px,
                offset_y_px,
                sigma_px,
                color: color.clone(),
                alpha,
            },
            Self::ChromaKey {
                ref color,
                similarity,
                blend,
                edge,
                shrink,
                despill,
            } => QiCutEffect::ChromaKey {
                color: color.clone(),
                similarity,
                blend,
                algorithm: QiCutChromaKeyAlgorithm::OpenFilmRgb,
                edge,
                shrink,
                despill,
            },
            _ => return Err("workbench effect value is outside its supported range".to_owned()),
        };
        if !qicut_effect_is_valid(&effect) {
            return Err("workbench effect is outside the project limits".to_owned());
        }
        Ok(effect)
    }
}

impl QiCutDeclarativeWorkbench {
    pub fn qicut_parse(manifest: &Value) -> Result<Option<Self>, String> {
        let Some(value) = manifest.get("native_workbench") else {
            return Ok(None);
        };
        let workbench: Self = serde_json::from_value(value.clone())
            .map_err(|e| format!("invalid native workbench: {e}"))?;
        if !matches!(workbench.version, 1..=3)
            || workbench.actions.is_empty()
            || workbench.actions.len() > 32
        {
            return Err("native workbench requires version 1, 2 or 3 and 1–32 actions".to_owned());
        }
        let mut ids = std::collections::HashSet::new();
        for action in &workbench.actions {
            if action.id.is_empty()
                || action.id.len() > 64
                || !action
                    .id
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
                || !ids.insert(&action.id)
                || action.title.trim().is_empty()
                || action.title.len() > 120
                || action.title.chars().any(char::is_control)
                || (action.effects.is_empty() && action.animations.is_empty())
                || action.effects.len() > 16
                || action.animations.len() > 16
                || (workbench.version == 1 && !action.animations.is_empty())
            {
                return Err(
                    "native workbench action has invalid ID, title or effect count".to_owned(),
                );
            }
            for effect in &action.effects {
                if workbench.version < 3 && matches!(effect, QiCutWorkbenchEffect::Native { .. }) {
                    return Err("native project effects require workbench version 3".to_owned());
                }
                effect.qicut_effect()?;
            }
            for (index, animation) in action.animations.iter().enumerate() {
                let supported = matches!(
                    animation.property,
                    QiCutAnimatedProperty::Position
                        | QiCutAnimatedProperty::Scale
                        | QiCutAnimatedProperty::Anchor
                        | QiCutAnimatedProperty::AnchorX
                        | QiCutAnimatedProperty::AnchorY
                        | QiCutAnimatedProperty::RotationDeg
                        | QiCutAnimatedProperty::DepthPx
                        | QiCutAnimatedProperty::RotationXDeg
                        | QiCutAnimatedProperty::RotationYDeg
                        | QiCutAnimatedProperty::Opacity
                        | QiCutAnimatedProperty::MaskPosition
                        | QiCutAnimatedProperty::MaskSize
                        | QiCutAnimatedProperty::MaskRotationDeg
                        | QiCutAnimatedProperty::MaskFeatherPercent
                        | QiCutAnimatedProperty::MaskRadiusPercent
                        | QiCutAnimatedProperty::MaskCornerRadiiPercent
                        | QiCutAnimatedProperty::BorderRadiusPercent
                        | QiCutAnimatedProperty::CustomMaskCss
                        | QiCutAnimatedProperty::FilterBrightness
                        | QiCutAnimatedProperty::FilterContrast
                        | QiCutAnimatedProperty::FilterSaturation
                        | QiCutAnimatedProperty::FilterHueDeg
                        | QiCutAnimatedProperty::FilterGrayscale
                        | QiCutAnimatedProperty::FilterSepia
                        | QiCutAnimatedProperty::FilterInvert
                        | QiCutAnimatedProperty::FilterBlurPx
                        | QiCutAnimatedProperty::FilterGlowPx
                        | QiCutAnimatedProperty::FilterDropShadow
                ) || (workbench.version >= 3
                    && (animation.property.is_drop_shadow()
                        || matches!(
                            animation.property,
                            QiCutAnimatedProperty::FaceRetouch { .. }
                                | QiCutAnimatedProperty::FaceRetouchColor { .. }
                        )));
                if !supported
                    || action.animations[..index]
                        .iter()
                        .any(|a| a.property == animation.property)
                    || animation.keyframes.is_empty()
                    || animation.keyframes.len() > 128
                {
                    return Err(
                        "invalid or duplicate workbench animation property or keyframe count"
                            .to_owned(),
                    );
                }
                for (i, keyframe) in animation.keyframes.iter().enumerate() {
                    if (i > 0 && animation.keyframes[i - 1].at_us >= keyframe.at_us)
                        || !qicut_animated_property_value_is_valid(
                            animation.property,
                            &keyframe.value,
                        )
                        || keyframe.bezier.is_some_and(|curve| {
                            keyframe.easing != QiCutEasing::Bezier
                                || !(0.0..=1.0).contains(&curve.x1)
                                || !(0.0..=1.0).contains(&curve.x2)
                                || !(0.0..=2.0).contains(&curve.y1)
                                || !(0.0..=2.0).contains(&curve.y2)
                        })
                    {
                        return Err("invalid workbench animation keyframe".to_owned());
                    }
                }
            }
        }
        Ok(Some(workbench))
    }

    pub fn qicut_command(
        &self,
        action_id: &str,
        clip_id: &str,
    ) -> Result<QiCutEditCommand, String> {
        let action = self
            .actions
            .iter()
            .find(|a| a.id == action_id)
            .ok_or_else(|| "unknown workbench action".to_owned())?;
        let effects = action
            .effects
            .iter()
            .map(QiCutWorkbenchEffect::qicut_effect)
            .collect::<Result<Vec<_>, _>>()?;
        if action.animations.is_empty() {
            Ok(QiCutEditCommand::AppendClipEffects {
                clip_id: clip_id.to_owned(),
                effects,
            })
        } else {
            Ok(QiCutEditCommand::ApplyClipWorkbench {
                clip_id: clip_id.to_owned(),
                effects,
                animations: action.animations.clone(),
            })
        }
    }
}

pub fn qicut_apply_workbench_action(
    store: &QiCutProjectStore,
    plugin_id: &str,
    action_id: &str,
    clip_id: &str,
    operation_id: &str,
    expected_revision: u64,
) -> Result<QiCutMutationResult, String> {
    let command = qicut_resolve_workbench_action(store, plugin_id, action_id, clip_id)?;
    store
        .apply(operation_id, expected_revision, command)
        .map_err(|e| e.to_string())
}

pub fn qicut_resolve_workbench_action(
    store: &QiCutProjectStore,
    plugin_id: &str,
    action_id: &str,
    clip_id: &str,
) -> Result<QiCutEditCommand, String> {
    let root = store
        .manifest_path()
        .parent()
        .ok_or_else(|| "project has no root".to_owned())?;
    let plugin = super::qicut_read_project_plugin(root, plugin_id, &[])?
        .ok_or_else(|| "plugin not found".to_owned())?;
    if !plugin.enabled {
        return Err("plugin is disabled".to_owned());
    }
    let skills = super::qicut_project_skills_root(root)
        .ok_or_else(|| "unsafe plugin directory".to_owned())?;
    let folder = super::qicut_safe_directory(&skills, &skills.join(plugin_id))
        .ok_or_else(|| "unsafe plugin directory".to_owned())?;
    let path = super::qicut_safe_file(&folder, "openfilm.json")
        .ok_or_else(|| "plugin manifest is unsafe".to_owned())?;
    let bytes = super::qicut_read_bounded(&path, super::QICUT_PROJECT_PLUGIN_FILE_MAX_BYTES)
        .ok_or_else(|| "invalid plugin manifest".to_owned())?;
    let manifest: Value = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
    let workbench = QiCutDeclarativeWorkbench::qicut_parse(&manifest)?
        .ok_or_else(|| "plugin has no declarative workbench".to_owned())?;
    workbench.qicut_command(action_id, clip_id)
}
