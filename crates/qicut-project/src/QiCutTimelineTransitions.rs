//! Versioned semantic transition metadata for reversible QiCut timeline edits.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Native transition forms represented by QiCut fades, overlays, and reversible clip splits.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum QiCutTimelineTransitionKind {
    FadeIn,
    FadeOut,
    DipBlack,
    DipWhite,
    Dissolve,
    Crossfade,
    Move,
}

/// The edge of a single clip used by one-sided dip transitions.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum QiCutTimelineTransitionEdge {
    In,
    Out,
}

/// Native paired movement used by an OpenFilm-style picture cut transition.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum QiCutTimelineMovePreset {
    PushLeft,
    PushRight,
    PushUp,
    PushDown,
    SlideLeft,
    SlideRight,
    SlideUp,
    SlideDown,
    RevealLeft,
    Squeeze,
    Flip,
    WipeRight,
    WipeLeft,
    WipeDown,
    WipeUp,
    SoftWipe,
    Iris,
    Diamond,
    SplitOpen,
    SplitAcross,
    BlurDissolve,
    BlurRush,
    FlashDissolve,
    ZoomIn,
    ZoomOut,
    Spin,
    CameraZoomThrough,
    CameraPullBack,
    CameraWhipLeft,
    CameraWhipRight,
    CameraWhipUp,
    CameraWhipDown,
    CameraSpin,
    CameraSpinBack,
    CameraFlashZoom,
    CameraBlur,
    CameraShake,
}

impl QiCutTimelineMovePreset {
    /// OpenFilm's regular move transitions, in their source catalog order.
    pub const MOVE: [Self; 26] = [
        Self::PushLeft,
        Self::PushRight,
        Self::PushUp,
        Self::PushDown,
        Self::SlideLeft,
        Self::SlideRight,
        Self::SlideUp,
        Self::SlideDown,
        Self::RevealLeft,
        Self::Squeeze,
        Self::Flip,
        Self::WipeRight,
        Self::WipeLeft,
        Self::WipeDown,
        Self::WipeUp,
        Self::SoftWipe,
        Self::Iris,
        Self::Diamond,
        Self::SplitOpen,
        Self::SplitAcross,
        Self::BlurDissolve,
        Self::BlurRush,
        Self::FlashDissolve,
        Self::ZoomIn,
        Self::ZoomOut,
        Self::Spin,
    ];

    /// OpenFilm's camera cut transitions, from `library/catalogs/motions.json`.
    pub const CAMERA_CUT: [Self; 11] = [
        Self::CameraZoomThrough,
        Self::CameraPullBack,
        Self::CameraWhipLeft,
        Self::CameraWhipRight,
        Self::CameraWhipUp,
        Self::CameraWhipDown,
        Self::CameraSpin,
        Self::CameraSpinBack,
        Self::CameraFlashZoom,
        Self::CameraBlur,
        Self::CameraShake,
    ];

    /// Both OpenFilm transition groups in a stable order for tools and native menus.
    pub const ALL: [Self; 37] = [
        Self::PushLeft,
        Self::PushRight,
        Self::PushUp,
        Self::PushDown,
        Self::SlideLeft,
        Self::SlideRight,
        Self::SlideUp,
        Self::SlideDown,
        Self::RevealLeft,
        Self::Squeeze,
        Self::Flip,
        Self::WipeRight,
        Self::WipeLeft,
        Self::WipeDown,
        Self::WipeUp,
        Self::SoftWipe,
        Self::Iris,
        Self::Diamond,
        Self::SplitOpen,
        Self::SplitAcross,
        Self::BlurDissolve,
        Self::BlurRush,
        Self::FlashDissolve,
        Self::ZoomIn,
        Self::ZoomOut,
        Self::Spin,
        Self::CameraZoomThrough,
        Self::CameraPullBack,
        Self::CameraWhipLeft,
        Self::CameraWhipRight,
        Self::CameraWhipUp,
        Self::CameraWhipDown,
        Self::CameraSpin,
        Self::CameraSpinBack,
        Self::CameraFlashZoom,
        Self::CameraBlur,
        Self::CameraShake,
    ];

    /// OpenFilm catalog default duration. Callers may request another duration.
    pub const fn default_duration_us(self) -> u64 {
        match self {
            Self::Flip
            | Self::Iris
            | Self::Diamond
            | Self::CameraZoomThrough
            | Self::CameraPullBack
            | Self::CameraSpin
            | Self::CameraSpinBack
            | Self::CameraBlur => 700_000,
            Self::CameraWhipLeft
            | Self::CameraWhipRight
            | Self::CameraWhipUp
            | Self::CameraWhipDown
            | Self::CameraShake => 500_000,
            Self::CameraFlashZoom => 600_000,
            Self::SoftWipe | Self::BlurDissolve => 800_000,
            Self::BlurRush => 500_000,
            _ => 600_000,
        }
    }

    /// Stable identifier from OpenFilm's move or camera-cut catalog.
    pub const fn catalog_id(self) -> &'static str {
        match self {
            Self::PushLeft => "motions/move-push-left",
            Self::PushRight => "motions/move-push-right",
            Self::PushUp => "motions/move-push-up",
            Self::PushDown => "motions/move-push-down",
            Self::SlideLeft => "motions/move-slide-left",
            Self::SlideRight => "motions/move-slide-right",
            Self::SlideUp => "motions/move-slide-up",
            Self::SlideDown => "motions/move-slide-down",
            Self::RevealLeft => "motions/move-reveal-left",
            Self::Squeeze => "motions/move-squeeze",
            Self::Flip => "motions/move-flip",
            Self::WipeRight => "motions/move-wipe-right",
            Self::WipeLeft => "motions/move-wipe-left",
            Self::WipeDown => "motions/move-wipe-down",
            Self::WipeUp => "motions/move-wipe-up",
            Self::SoftWipe => "motions/move-soft-wipe",
            Self::Iris => "motions/move-iris",
            Self::Diamond => "motions/move-diamond",
            Self::SplitOpen => "motions/move-split-open",
            Self::SplitAcross => "motions/move-split-across",
            Self::BlurDissolve => "motions/move-blur-dissolve",
            Self::BlurRush => "motions/move-blur-rush",
            Self::FlashDissolve => "motions/move-flash-dissolve",
            Self::ZoomIn => "motions/move-zoom-in",
            Self::ZoomOut => "motions/move-zoom-out",
            Self::Spin => "motions/move-spin",
            Self::CameraZoomThrough => "motions/cut-zoom-through",
            Self::CameraPullBack => "motions/cut-pull-back",
            Self::CameraWhipLeft => "motions/cut-whip-left",
            Self::CameraWhipRight => "motions/cut-whip-right",
            Self::CameraWhipUp => "motions/cut-whip-up",
            Self::CameraWhipDown => "motions/cut-whip-down",
            Self::CameraSpin => "motions/cut-spin",
            Self::CameraSpinBack => "motions/cut-spin-back",
            Self::CameraFlashZoom => "motions/cut-flash-zoom",
            Self::CameraBlur => "motions/cut-blur",
            Self::CameraShake => "motions/cut-shake",
        }
    }

    /// English display name from OpenFilm's transition catalog.
    pub const fn catalog_name(self) -> &'static str {
        match self {
            Self::PushLeft => "Push left",
            Self::PushRight => "Push right",
            Self::PushUp => "Push up",
            Self::PushDown => "Push down",
            Self::SlideLeft => "Slide in left",
            Self::SlideRight => "Slide in right",
            Self::SlideUp => "Slide in up",
            Self::SlideDown => "Slide in down",
            Self::RevealLeft => "Slide away",
            Self::Squeeze => "Squeeze",
            Self::Flip => "Flip",
            Self::WipeRight => "Wipe right",
            Self::WipeLeft => "Wipe left",
            Self::WipeDown => "Wipe down",
            Self::WipeUp => "Wipe up",
            Self::SoftWipe => "Soft wipe",
            Self::Iris => "Circle open",
            Self::Diamond => "Diamond",
            Self::SplitOpen => "Split open",
            Self::SplitAcross => "Split across",
            Self::BlurDissolve => "Blur dissolve",
            Self::BlurRush => "Rush blur",
            Self::FlashDissolve => "Light dissolve",
            Self::ZoomIn => "Zoom in",
            Self::ZoomOut => "Zoom out",
            Self::Spin => "Spin",
            Self::CameraZoomThrough => "Zoom through",
            Self::CameraPullBack => "Pull back",
            Self::CameraWhipLeft => "Whip left",
            Self::CameraWhipRight => "Whip right",
            Self::CameraWhipUp => "Whip up",
            Self::CameraWhipDown => "Whip down",
            Self::CameraSpin => "Spin",
            Self::CameraSpinBack => "Spin back",
            Self::CameraFlashZoom => "Flash zoom",
            Self::CameraBlur => "Blur",
            Self::CameraShake => "Shake cut",
        }
    }

    pub const fn group(self) -> &'static str {
        match self {
            Self::CameraZoomThrough
            | Self::CameraPullBack
            | Self::CameraWhipLeft
            | Self::CameraWhipRight
            | Self::CameraWhipUp
            | Self::CameraWhipDown
            | Self::CameraSpin
            | Self::CameraSpinBack
            | Self::CameraFlashZoom
            | Self::CameraBlur
            | Self::CameraShake => "camera_cut",
            _ => "move",
        }
    }

    pub const fn group_label(self) -> &'static str {
        match self {
            Self::CameraZoomThrough
            | Self::CameraPullBack
            | Self::CameraWhipLeft
            | Self::CameraWhipRight
            | Self::CameraWhipUp
            | Self::CameraWhipDown
            | Self::CameraSpin
            | Self::CameraSpinBack
            | Self::CameraFlashZoom
            | Self::CameraBlur
            | Self::CameraShake => "Camera Cut",
            _ => "Move",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::PushLeft => "Push Left",
            Self::PushRight => "Push Right",
            Self::PushUp => "Push Up",
            Self::PushDown => "Push Down",
            Self::SlideLeft => "Slide In Left",
            Self::SlideRight => "Slide In Right",
            Self::SlideUp => "Slide In Up",
            Self::SlideDown => "Slide In Down",
            Self::RevealLeft => "Reveal Left",
            Self::Squeeze => "Squeeze",
            Self::Flip => "Flip",
            Self::WipeRight => "Wipe Right",
            Self::WipeLeft => "Wipe Left",
            Self::WipeDown => "Wipe Down",
            Self::WipeUp => "Wipe Up",
            Self::SoftWipe => "Soft Wipe",
            Self::Iris => "Iris",
            Self::Diamond => "Diamond",
            Self::SplitOpen => "Split Open",
            Self::SplitAcross => "Split Across",
            Self::BlurDissolve => "Blur Dissolve",
            Self::BlurRush => "Blur Rush",
            Self::FlashDissolve => "Flash Dissolve",
            Self::ZoomIn => "Zoom In",
            Self::ZoomOut => "Zoom Out",
            Self::Spin => "Spin",
            Self::CameraZoomThrough => "Zoom Through",
            Self::CameraPullBack => "Pull Back",
            Self::CameraWhipLeft => "Whip Left",
            Self::CameraWhipRight => "Whip Right",
            Self::CameraWhipUp => "Whip Up",
            Self::CameraWhipDown => "Whip Down",
            Self::CameraSpin => "Camera Spin",
            Self::CameraSpinBack => "Camera Spin Back",
            Self::CameraFlashZoom => "Flash Zoom",
            Self::CameraBlur => "Camera Blur",
            Self::CameraShake => "Shake Cut",
        }
    }
}

/// Complete clip fade state captured before a transition takes ownership of an edge.
#[derive(Clone, Debug, Default, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
pub struct QiCutTimelineTransitionFadeState {
    pub audio_fade_in_us: u64,
    pub audio_fade_out_us: u64,
    pub audio_fade_origin_duration_us: u64,
    pub audio_fade_offset_us: u64,
    pub visual_fade_in_us: u64,
    pub visual_fade_out_us: u64,
    pub visual_fade_origin_duration_us: u64,
    pub visual_fade_offset_us: u64,
}

/// A clip edge that shares the transition's timeline boundary, with its own media capabilities.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
pub struct QiCutTimelineTransitionFadeTarget {
    pub clip_id: String,
    pub state: QiCutTimelineTransitionFadeState,
    pub edge_in: bool,
    pub affects_audio: bool,
    pub affects_visual: bool,
}

/// Reversible clip split used to place the incoming head on a dedicated transition track.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema, PartialEq)]
pub struct QiCutTimelineTransitionSplitState {
    pub source_track_id: String,
    pub anchor_track_id: String,
    pub head_above_anchor: bool,
    pub head_track_id: String,
    pub head_track_kind: super::QiCutTrackKind,
    pub first_affects_audio: bool,
    pub head_affects_audio: bool,
    pub head_affects_visual: bool,
    pub original_clip: super::QiCutClip,
    pub expected_head_clip: super::QiCutClip,
    pub expected_rest_clip: super::QiCutClip,
    /// Full outgoing clip snapshots used by move transitions, which animate both sides of the cut.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub original_first_clip: Option<super::QiCutClip>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_first_clip: Option<super::QiCutClip>,
    /// Downstream clip snapshots moved by an optional ripple edit.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ripple_clips: Vec<QiCutTimelineRippleClipState>,
    /// Additional incoming link-group members split into matching transition heads and rests.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub linked_splits: Vec<QiCutTimelineTransitionLinkedSplitState>,
    /// Edge-aligned linked outgoing picture clips animated by paired move transitions.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub linked_outgoing_moves: Vec<QiCutTimelineTransitionLinkedOutgoingMoveState>,
}

/// One edge-aligned linked incoming clip and its dedicated reversible head track.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema, PartialEq)]
pub struct QiCutTimelineTransitionLinkedSplitState {
    pub source_track_id: String,
    pub anchor_track_id: String,
    pub head_above_anchor: bool,
    pub head_track_id: String,
    pub head_track_name: String,
    pub head_track_kind: super::QiCutTrackKind,
    pub head_affects_audio: bool,
    pub head_affects_visual: bool,
    pub original_clip: super::QiCutClip,
    pub expected_head_clip: super::QiCutClip,
    pub expected_rest_clip: super::QiCutClip,
}

/// Reversible outgoing position animation added to one linked picture clip during a move.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema, PartialEq)]
pub struct QiCutTimelineTransitionLinkedOutgoingMoveState {
    pub track_id: String,
    pub original_clip: super::QiCutClip,
    pub expected_clip: super::QiCutClip,
}

/// A downstream clip's exact state before and after one transition-owned ripple.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema, PartialEq)]
pub struct QiCutTimelineRippleClipState {
    pub track_id: String,
    pub original_clip: super::QiCutClip,
    pub expected_clip: super::QiCutClip,
}

/// A typed edit and its prior source state, persisted so AI can inspect, resize, or remove it safely.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema, PartialEq)]
pub struct QiCutTimelineTransition {
    pub id: String,
    pub sequence_id: String,
    pub kind: QiCutTimelineTransitionKind,
    /// Required for `move`; ignored for other transition forms.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub move_preset: Option<QiCutTimelineMovePreset>,
    /// Selects a one-clip edge for a dip; paired dips omit this value.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub edge: Option<QiCutTimelineTransitionEdge>,
    /// The single clip for fades, or the outgoing clip for a two-clip transition.
    pub first_clip_id: String,
    /// The incoming clip for a dip, dissolve, crossfade, or move; omitted for single-clip fades.
    pub second_clip_id: Option<String>,
    pub requested_duration_us: u64,
    pub duration_us: u64,
    pub affects_audio: bool,
    pub affects_visual: bool,
    pub first_fade_state: QiCutTimelineTransitionFadeState,
    pub second_fade_state: Option<QiCutTimelineTransitionFadeState>,
    /// Revision-safe snapshots for every fade target. Empty on legacy and overlap records.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fade_targets: Vec<QiCutTimelineTransitionFadeTarget>,
    /// Native white composition overlay created for `dip_white` transitions.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub white_overlay_track_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub white_overlay_clip_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub white_overlay_composition_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub white_overlay_layer_id: Option<String>,
    /// Full reversible split snapshots for dissolve/crossfade/move overlap transitions.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub split: Option<QiCutTimelineTransitionSplitState>,
}

/// Report whether the transition still owns the fade edges it last wrote.
pub fn qicut_timeline_transition_is_current(
    project: &super::QiCutProject,
    transition: &QiCutTimelineTransition,
) -> bool {
    let Some(sequence) = project
        .sequences
        .iter()
        .find(|sequence| sequence.id == transition.sequence_id)
    else {
        return false;
    };
    let find_clip = |clip_id: &str| {
        sequence
            .tracks
            .iter()
            .find_map(|track| track.clips.iter().find(|clip| clip.id == clip_id))
    };
    let active = |clip_id: &str,
                  original: &QiCutTimelineTransitionFadeState,
                  edge_in: bool,
                  duration_us: u64,
                  affects_audio: bool,
                  affects_visual: bool| {
        let Some(clip) = find_clip(clip_id) else {
            return false;
        };
        let Some(clip_duration_us) = clip.timeline_duration_us() else {
            return false;
        };
        let mut expected = original.clone();
        if affects_audio {
            if edge_in {
                expected.audio_fade_in_us = duration_us;
            } else {
                expected.audio_fade_out_us = duration_us;
            }
            expected.audio_fade_origin_duration_us = clip_duration_us;
            expected.audio_fade_offset_us = 0;
        }
        if affects_visual {
            if edge_in {
                expected.visual_fade_in_us = duration_us;
            } else {
                expected.visual_fade_out_us = duration_us;
            }
            expected.visual_fade_origin_duration_us = clip_duration_us;
            expected.visual_fade_offset_us = 0;
        }
        clip.audio_fade_in_us == expected.audio_fade_in_us
            && clip.audio_fade_out_us == expected.audio_fade_out_us
            && clip.audio_fade_origin_duration_us == expected.audio_fade_origin_duration_us
            && clip.audio_fade_offset_us == expected.audio_fade_offset_us
            && clip.visual_fade_in_us == expected.visual_fade_in_us
            && clip.visual_fade_out_us == expected.visual_fade_out_us
            && clip.visual_fade_origin_duration_us == expected.visual_fade_origin_duration_us
            && clip.visual_fade_offset_us == expected.visual_fade_offset_us
    };
    let edge_duration_us = if matches!(
        transition.kind,
        QiCutTimelineTransitionKind::DipBlack | QiCutTimelineTransitionKind::DipWhite
    ) && transition.edge.is_none()
    {
        transition.duration_us / 2
    } else {
        transition.duration_us
    };
    let first_edge_in = transition.kind == QiCutTimelineTransitionKind::FadeIn
        || transition.edge == Some(QiCutTimelineTransitionEdge::In);
    let split = transition.split.as_ref();
    let first_affects_audio = split
        .map(|state| state.first_affects_audio)
        .unwrap_or(transition.affects_audio);
    let first_affects_visual = if split.is_some() {
        false
    } else {
        transition.affects_visual
    };
    let first_primary_fade_is_current = active(
        &transition.first_clip_id,
        &transition.first_fade_state,
        first_edge_in,
        edge_duration_us,
        first_affects_audio,
        first_affects_visual,
    );
    let linked_fades_are_current = transition.fade_targets.iter().all(|target| {
        active(
            &target.clip_id,
            &target.state,
            target.edge_in,
            edge_duration_us,
            target.affects_audio,
            target.affects_visual,
        )
    });
    let primary_fades_are_current = if split.is_some() {
        first_primary_fade_is_current && linked_fades_are_current
    } else if transition.fade_targets.is_empty() {
        first_primary_fade_is_current
    } else {
        linked_fades_are_current
    };
    if !primary_fades_are_current {
        return false;
    }
    if matches!(
        transition.kind,
        QiCutTimelineTransitionKind::Dissolve
            | QiCutTimelineTransitionKind::Crossfade
            | QiCutTimelineTransitionKind::Move
    ) {
        return split.is_some_and(|split| {
            qicut_split_transition_is_current(project, sequence, transition, split)
        });
    }
    if split.is_some() {
        return false;
    }
    match (
        transition.second_clip_id.as_deref(),
        transition.second_fade_state.as_ref(),
    ) {
        (Some(clip_id), Some(state)) => {
            if transition.edge.is_some() {
                return false;
            }
            if transition.fade_targets.is_empty()
                && !active(
                    clip_id,
                    state,
                    true,
                    edge_duration_us,
                    transition.affects_audio,
                    transition.affects_visual,
                )
            {
                return false;
            }
            if matches!(
                transition.kind,
                QiCutTimelineTransitionKind::DipBlack | QiCutTimelineTransitionKind::DipWhite
            ) {
                let Some(outgoing_track) = sequence.tracks.iter().find(|track| {
                    track
                        .clips
                        .iter()
                        .any(|clip| clip.id == transition.first_clip_id)
                }) else {
                    return false;
                };
                let Some(incoming_track) = sequence
                    .tracks
                    .iter()
                    .find(|track| track.clips.iter().any(|clip| clip.id == clip_id))
                else {
                    return false;
                };
                if outgoing_track.id != incoming_track.id {
                    return false;
                }
                let Some(outgoing) = find_clip(&transition.first_clip_id) else {
                    return false;
                };
                let Some(incoming) = find_clip(clip_id) else {
                    return false;
                };
                outgoing
                    .timeline_duration_us()
                    .and_then(|duration| outgoing.start_us.checked_add(duration))
                    == Some(incoming.start_us)
                    && (transition.kind != QiCutTimelineTransitionKind::DipWhite
                        || qicut_white_overlay_is_current(
                            project,
                            sequence,
                            transition,
                            edge_duration_us,
                        ))
            } else {
                false
            }
        }
        (None, None) => match transition.kind {
            QiCutTimelineTransitionKind::DipBlack => {
                transition.edge.is_some()
                    && transition.white_overlay_track_id.is_none()
                    && transition.white_overlay_clip_id.is_none()
                    && transition.white_overlay_composition_id.is_none()
                    && transition.white_overlay_layer_id.is_none()
            }
            QiCutTimelineTransitionKind::DipWhite => {
                transition.edge.is_some()
                    && qicut_white_overlay_is_current(
                        project,
                        sequence,
                        transition,
                        transition.duration_us / 2,
                    )
            }
            _ => {
                transition.edge.is_none()
                    && transition.white_overlay_track_id.is_none()
                    && transition.white_overlay_clip_id.is_none()
                    && transition.white_overlay_composition_id.is_none()
                    && transition.white_overlay_layer_id.is_none()
            }
        },
        _ => false,
    }
}

fn qicut_split_transition_is_current(
    project: &super::QiCutProject,
    sequence: &super::QiCutSequence,
    transition: &QiCutTimelineTransition,
    split: &QiCutTimelineTransitionSplitState,
) -> bool {
    if transition.white_overlay_track_id.is_some()
        || transition.white_overlay_clip_id.is_some()
        || transition.white_overlay_composition_id.is_some()
        || transition.white_overlay_layer_id.is_some()
        || transition.second_clip_id.as_deref() != Some(split.expected_head_clip.id.as_str())
        || split.original_clip.id != split.expected_head_clip.id
        || split.expected_rest_clip.id == split.expected_head_clip.id
    {
        return false;
    }
    let Some(source_track_index) = sequence
        .tracks
        .iter()
        .position(|track| track.id == split.source_track_id)
    else {
        return false;
    };
    let Some(head_track_index) = sequence
        .tracks
        .iter()
        .position(|track| track.id == split.head_track_id)
    else {
        return false;
    };
    let Some(anchor_track_index) = sequence
        .tracks
        .iter()
        .position(|track| track.id == split.anchor_track_id)
    else {
        return false;
    };
    let (expected_track_kind, expected_track_name, expected_above_anchor) = match transition.kind {
        QiCutTimelineTransitionKind::Dissolve | QiCutTimelineTransitionKind::Move => (
            super::QiCutTrackKind::Overlay,
            if transition.kind == QiCutTimelineTransitionKind::Move {
                format!("QiCut Move {}", transition.id)
            } else {
                format!("QiCut Dissolve {}", transition.id)
            },
            true,
        ),
        QiCutTimelineTransitionKind::Crossfade => (
            super::QiCutTrackKind::Audio,
            format!("QiCut Audio Crossfade {}", transition.id),
            false,
        ),
        _ => return false,
    };
    if split.head_track_kind != expected_track_kind
        || split.head_above_anchor != expected_above_anchor
        || (head_track_index < anchor_track_index) != expected_above_anchor
    {
        return false;
    }
    let source_track = &sequence.tracks[source_track_index];
    let anchor_track = &sequence.tracks[anchor_track_index];
    let head_track = &sequence.tracks[head_track_index];
    if source_track.locked
        || anchor_track.locked
        || source_track
            .clips
            .iter()
            .find(|clip| clip.id == split.expected_rest_clip.id)
            != Some(&split.expected_rest_clip)
        || head_track.kind != expected_track_kind
        || head_track.name != expected_track_name
        || !head_track.enabled
        || head_track.muted
        || head_track.locked
        || head_track.clips.len() != 1
        || head_track.clips.first() != Some(&split.expected_head_clip)
        || !head_track.captions.is_empty()
        || head_track.caption_header.is_some()
        || head_track.caption_language.is_some()
        || head_track.caption_label.is_some()
        || !head_track.caption_notes.is_empty()
        || !head_track.caption_regions.is_empty()
        || !head_track.caption_styles.is_empty()
    {
        return false;
    }
    let mut ripple_clip_ids = std::collections::HashSet::with_capacity(split.ripple_clips.len());
    if split.ripple_clips.iter().any(|snapshot| {
        snapshot.original_clip.id != snapshot.expected_clip.id
            || snapshot.expected_clip.id == split.expected_head_clip.id
            || snapshot.expected_clip.id == split.expected_rest_clip.id
            || snapshot.expected_clip.id == transition.first_clip_id
            || !ripple_clip_ids.insert(snapshot.expected_clip.id.as_str())
            || sequence
                .tracks
                .iter()
                .find(|track| track.id == snapshot.track_id)
                .is_none_or(|track| {
                    track.locked
                        || track
                            .clips
                            .iter()
                            .filter(|clip| clip.id == snapshot.expected_clip.id)
                            .count()
                            != 1
                        || track
                            .clips
                            .iter()
                            .find(|clip| clip.id == snapshot.expected_clip.id)
                            != Some(&snapshot.expected_clip)
                })
    }) {
        return false;
    }
    let Some(outgoing) = sequence.tracks.iter().find_map(|track| {
        track
            .clips
            .iter()
            .find(|clip| clip.id == transition.first_clip_id)
    }) else {
        return false;
    };
    let Some(outgoing_end_us) = outgoing
        .timeline_duration_us()
        .and_then(|duration| outgoing.start_us.checked_add(duration))
    else {
        return false;
    };
    if transition.kind == QiCutTimelineTransitionKind::Move {
        let (Some(original), Some(expected)) = (
            split.original_first_clip.as_ref(),
            split.expected_first_clip.as_ref(),
        ) else {
            return false;
        };
        if original.id != transition.first_clip_id
            || expected.id != transition.first_clip_id
            || outgoing != expected
        {
            return false;
        }
    } else if split.original_first_clip.is_some() || split.expected_first_clip.is_some() {
        return false;
    }
    let Some(head_duration_us) = split.expected_head_clip.timeline_duration_us() else {
        return false;
    };
    let primary_split_is_current = split.expected_rest_clip.start_us == outgoing_end_us
        && split
            .expected_head_clip
            .start_us
            .checked_add(head_duration_us)
            == Some(outgoing_end_us)
        && head_duration_us == transition.duration_us
        && project
            .sequences
            .iter()
            .flat_map(|sequence| &sequence.tracks)
            .flat_map(|track| &track.clips)
            .filter(|clip| clip.id == split.expected_head_clip.id)
            .count()
            == 1;
    primary_split_is_current
        && split.linked_splits.iter().all(|linked| {
            qicut_linked_split_is_current(
                project,
                sequence,
                linked,
                transition.duration_us,
                split.expected_rest_clip.start_us,
            )
        })
        && split
            .linked_outgoing_moves
            .iter()
            .all(|move_state| qicut_linked_outgoing_move_is_current(project, sequence, move_state))
}

fn qicut_linked_outgoing_move_is_current(
    project: &super::QiCutProject,
    sequence: &super::QiCutSequence,
    move_state: &QiCutTimelineTransitionLinkedOutgoingMoveState,
) -> bool {
    move_state.original_clip.id == move_state.expected_clip.id
        && sequence.tracks.iter().any(|track| {
            track.id == move_state.track_id
                && !track.locked
                && track
                    .clips
                    .iter()
                    .any(|clip| clip == &move_state.expected_clip)
        })
        && project
            .sequences
            .iter()
            .flat_map(|candidate| &candidate.tracks)
            .flat_map(|track| &track.clips)
            .filter(|clip| clip.id == move_state.expected_clip.id)
            .count()
            == 1
}

fn qicut_linked_split_is_current(
    project: &super::QiCutProject,
    sequence: &super::QiCutSequence,
    split: &QiCutTimelineTransitionLinkedSplitState,
    transition_duration_us: u64,
    cut_us: u64,
) -> bool {
    let Some(source_track) = sequence
        .tracks
        .iter()
        .find(|track| track.id == split.source_track_id)
    else {
        return false;
    };
    let Some(anchor_index) = sequence
        .tracks
        .iter()
        .position(|track| track.id == split.anchor_track_id)
    else {
        return false;
    };
    let Some(head_index) = sequence
        .tracks
        .iter()
        .position(|track| track.id == split.head_track_id)
    else {
        return false;
    };
    let Some(head_track) = sequence.tracks.get(head_index) else {
        return false;
    };
    let Some(anchor_track) = sequence.tracks.get(anchor_index) else {
        return false;
    };
    let Some(head_duration_us) = split.expected_head_clip.timeline_duration_us() else {
        return false;
    };
    !source_track.locked
        && !anchor_track.locked
        && source_track
            .clips
            .iter()
            .find(|clip| clip.id == split.expected_rest_clip.id)
            == Some(&split.expected_rest_clip)
        && split.head_track_kind == head_track.kind
        && split.head_track_name == head_track.name
        && (head_index < anchor_index) == split.head_above_anchor
        && head_track.enabled
        && !head_track.muted
        && !head_track.locked
        && head_track.clips.len() == 1
        && head_track.clips.first() == Some(&split.expected_head_clip)
        && head_track.captions.is_empty()
        && head_track.caption_header.is_none()
        && head_track.caption_language.is_none()
        && head_track.caption_label.is_none()
        && head_track.caption_notes.is_empty()
        && head_track.caption_regions.is_empty()
        && head_track.caption_styles.is_empty()
        && split.expected_rest_clip.start_us == cut_us
        && split
            .expected_head_clip
            .start_us
            .checked_add(head_duration_us)
            == Some(cut_us)
        && head_duration_us == transition_duration_us
        && project
            .sequences
            .iter()
            .flat_map(|candidate| &candidate.tracks)
            .flat_map(|track| &track.clips)
            .filter(|clip| clip.id == split.expected_head_clip.id)
            .count()
            == 1
}

/// Check the generated split independently from the outgoing fade envelope.
pub fn qicut_timeline_transition_overlap_split_is_current(
    project: &super::QiCutProject,
    transition: &QiCutTimelineTransition,
) -> bool {
    let Some(split) = transition.split.as_ref() else {
        return false;
    };
    let Some(sequence) = project
        .sequences
        .iter()
        .find(|sequence| sequence.id == transition.sequence_id)
    else {
        return false;
    };
    qicut_split_transition_is_current(project, sequence, transition, split)
}

fn qicut_white_overlay_is_current(
    project: &super::QiCutProject,
    sequence: &super::QiCutSequence,
    transition: &QiCutTimelineTransition,
    half_duration_us: u64,
) -> bool {
    let (Some(track_id), Some(clip_id), Some(composition_id), Some(layer_id)) = (
        transition.white_overlay_track_id.as_deref(),
        transition.white_overlay_clip_id.as_deref(),
        transition.white_overlay_composition_id.as_deref(),
        transition.white_overlay_layer_id.as_deref(),
    ) else {
        return false;
    };
    let Some(outgoing) = sequence.tracks.iter().find_map(|track| {
        track
            .clips
            .iter()
            .find(|clip| clip.id == transition.first_clip_id)
    }) else {
        return false;
    };
    let Some(outgoing_track_index) = sequence.tracks.iter().position(|track| {
        track
            .clips
            .iter()
            .any(|clip| clip.id == transition.first_clip_id)
    }) else {
        return false;
    };
    let Some(overlay_track_index) = sequence
        .tracks
        .iter()
        .position(|track| track.id == track_id)
    else {
        return false;
    };
    if overlay_track_index <= outgoing_track_index {
        return false;
    }
    let generated_white_tracks = project
        .transitions
        .iter()
        .filter(|candidate| {
            candidate.sequence_id == transition.sequence_id
                && candidate.kind == QiCutTimelineTransitionKind::DipWhite
        })
        .filter_map(|candidate| candidate.white_overlay_track_id.as_deref())
        .collect::<std::collections::BTreeSet<_>>();
    let anchored_audio_transition_tracks = project
        .transitions
        .iter()
        .filter(|candidate| {
            candidate.sequence_id == transition.sequence_id
                && candidate.kind == QiCutTimelineTransitionKind::Crossfade
                && candidate.split.as_ref().is_some_and(|split| {
                    split.anchor_track_id == sequence.tracks[outgoing_track_index].id
                })
        })
        .filter_map(|candidate| {
            candidate
                .split
                .as_ref()
                .map(|split| split.head_track_id.as_str())
        })
        .collect::<std::collections::BTreeSet<_>>();
    if sequence.tracks[outgoing_track_index + 1..overlay_track_index]
        .iter()
        .any(|track| {
            !matches!(
                track.kind,
                super::QiCutTrackKind::Audio | super::QiCutTrackKind::Captions
            ) && !generated_white_tracks.contains(track.id.as_str())
                && !anchored_audio_transition_tracks.contains(track.id.as_str())
        })
    {
        return false;
    }
    let overlay_track = &sequence.tracks[overlay_track_index];
    if overlay_track.kind != super::QiCutTrackKind::Overlay
        || overlay_track.name != format!("QiCut Dip to White {}", transition.id)
        || !overlay_track.enabled
        || overlay_track.muted
        || overlay_track.locked
        || overlay_track.clips.len() != 1
        || !overlay_track.captions.is_empty()
    {
        return false;
    }
    let Some(cut_us) = outgoing
        .timeline_duration_us()
        .and_then(|duration| outgoing.start_us.checked_add(duration))
    else {
        return false;
    };
    let overlay_start_us = match (transition.second_clip_id.as_deref(), transition.edge) {
        (Some(second_clip_id), None) => {
            let Some(incoming) = sequence
                .tracks
                .iter()
                .flat_map(|track| &track.clips)
                .find(|clip| clip.id == second_clip_id)
            else {
                return false;
            };
            if incoming.start_us != cut_us {
                return false;
            }
            let Some(start_us) = cut_us.checked_sub(half_duration_us) else {
                return false;
            };
            start_us
        }
        (None, Some(QiCutTimelineTransitionEdge::In)) => outgoing.start_us,
        (None, Some(QiCutTimelineTransitionEdge::Out)) => {
            let Some(start_us) = cut_us.checked_sub(transition.duration_us) else {
                return false;
            };
            start_us
        }
        _ => return false,
    };
    let Some(overlay_clip) = overlay_track.clips.first() else {
        return false;
    };
    let expected_clip = super::QiCutClip {
        id: clip_id.to_owned(),
        link_group_id: None,
        source: super::QiCutClipSource::Composition {
            composition_id: composition_id.to_owned(),
        },
        start_us: overlay_start_us,
        source_in_us: 0,
        source_out_us: transition.duration_us,
        playback_rate: super::QiCutRational {
            numerator: 1,
            denominator: 1,
        },
        enabled: true,
        audio_gain: 1.0,
        audio_pan: 0.0,
        audio_fade_in_us: 0,
        audio_fade_out_us: 0,
        audio_fade_origin_duration_us: 0,
        audio_fade_offset_us: 0,
        visual_fade_in_us: half_duration_us,
        visual_fade_out_us: half_duration_us,
        visual_fade_origin_duration_us: transition.duration_us,
        visual_fade_offset_us: 0,
        visual: super::QiCutClipVisual::default(),
        animations: Vec::new(),
        motion_presets: Vec::new(),
        animation_offset_us: 0,
    };
    if overlay_clip != &expected_clip {
        return false;
    }
    let expected_composition = super::QiCutComposition {
        id: composition_id.to_owned(),
        name: format!("QiCut Dip to White {}", transition.id),
        width: sequence.width,
        height: sequence.height,
        duration_us: transition.duration_us,
        layers: vec![super::QiCutLayer {
            id: layer_id.to_owned(),
            name: "QiCut White Frame".to_owned(),
            content: super::QiCutLayerContent::Shape {
                shape: super::QiCutShape::Rectangle,
                fill: "#ffffff".to_owned(),
            },
            visual: super::QiCutLayerVisual {
                width_px: Some(sequence.width),
                height_px: Some(sequence.height),
                ..super::QiCutLayerVisual::default()
            },
            animations: Vec::new(),
            text_animation: None,
            render_shadow_only: false,
        }],
        source_document_path: None,
        timeline_sequence_id: None,
        provenance: None,
        timeline_track_origins: Vec::new(),
    };
    if !project
        .compositions
        .iter()
        .any(|composition| composition == &expected_composition)
    {
        return false;
    }
    let clip_references = project
        .sequences
        .iter()
        .flat_map(|sequence| &sequence.tracks)
        .flat_map(|track| &track.clips)
        .filter(|clip| {
            matches!(
                &clip.source,
                super::QiCutClipSource::Composition { composition_id: used }
                    if used == composition_id
            )
        })
        .count();
    clip_references == 1
        && !project.compositions.iter().any(|composition| {
            composition.id != composition_id
                && composition.layers.iter().any(|layer| {
                    matches!(
                        &layer.content,
                        super::QiCutLayerContent::Composition { composition_id: used }
                            if used == composition_id
                    )
                })
        })
}

/// Check that the generated dip-to-white clip and composition are still untouched.
pub fn qicut_timeline_transition_white_overlay_is_current(
    project: &super::QiCutProject,
    transition: &QiCutTimelineTransition,
) -> bool {
    let Some(sequence) = project
        .sequences
        .iter()
        .find(|sequence| sequence.id == transition.sequence_id)
    else {
        return false;
    };
    let half_duration_us = transition.duration_us / 2;
    qicut_white_overlay_is_current(project, sequence, transition, half_duration_us)
}
