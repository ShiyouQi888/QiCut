//! Atomic composition-layer keyframe transactions shared by MCP and native project edits.

use std::collections::HashSet;

use crate::{
    QiCutCompositionKeyframeMutation, QiCutCompositionKeyframeRef,
    QiCutCompositionLayerKeyframesBatch, QiCutCoreError, qicut_remove_keyframe_at,
    qicut_upsert_keyframe_at,
};
use qicut_project::{QiCutAnimationTrack, QiCutProject};
pub(crate) fn qicut_apply_composition_keyframes_batch(
    project: &mut QiCutProject,
    composition_id: String,
    targets: Vec<QiCutCompositionLayerKeyframesBatch>,
) -> Result<Vec<String>, QiCutCoreError> {
    if targets.is_empty() || targets.len() > 999 {
        return Err(QiCutCoreError::InvalidOperation(
            "a composition keyframe batch must target between 1 and 999 layers".to_owned(),
        ));
    }
    let mut seen_layers = HashSet::with_capacity(targets.len());
    for target in &targets {
        if !seen_layers.insert(target.layer_id.clone()) {
            return Err(QiCutCoreError::InvalidOperation(format!(
                "a composition keyframe batch cannot target a layer more than once: {}",
                target.layer_id
            )));
        }
        if target.animations.is_empty() || target.animations.len() > 32 {
            return Err(QiCutCoreError::InvalidOperation(format!(
                "keyframe target {} must update between 1 and 32 properties",
                target.layer_id
            )));
        }
        for (index, animation) in target.animations.iter().enumerate() {
            if target.animations[..index]
                .iter()
                .any(|previous| previous.property == animation.property)
            {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "keyframe target {} cannot update a property more than once",
                    target.layer_id
                )));
            }
        }
    }

    let composition = project
        .compositions
        .iter_mut()
        .find(|composition| composition.id == composition_id)
        .ok_or_else(|| QiCutCoreError::NotFound(composition_id.clone()))?;
    let mut changed_ids = Vec::with_capacity(targets.len() + 1);
    let mut seen_changed_ids = HashSet::with_capacity(targets.len() + 1);
    for target in targets {
        let layer = composition
            .layers
            .iter_mut()
            .find(|layer| layer.id == target.layer_id)
            .ok_or_else(|| QiCutCoreError::NotFound(target.layer_id.clone()))?;
        for animation in target.animations {
            if let Some(existing) = layer
                .animations
                .iter_mut()
                .find(|existing| existing.property == animation.property)
            {
                existing.keyframes = animation.keyframes;
            } else {
                layer.animations.push(animation);
            }
        }
        for id in [composition.id.clone(), layer.id.clone()] {
            if seen_changed_ids.insert(id.clone()) {
                changed_ids.push(id);
            }
        }
    }
    Ok(changed_ids)
}

pub(crate) fn qicut_patch_composition_keyframes(
    project: &mut QiCutProject,
    composition_id: String,
    edits: Vec<QiCutCompositionKeyframeMutation>,
) -> Result<Vec<String>, QiCutCoreError> {
    if edits.is_empty() || edits.len() > 2048 {
        return Err(QiCutCoreError::InvalidOperation(
            "a composition keyframe patch must include between 1 and 2048 mutations".to_owned(),
        ));
    }

    let mut unique_targets = Vec::with_capacity(edits.len());
    for edit in &edits {
        let (layer_id, property, at_us) = match edit {
            QiCutCompositionKeyframeMutation::Upsert {
                layer_id,
                property,
                keyframe,
            } => (layer_id.as_str(), *property, keyframe.at_us),
            QiCutCompositionKeyframeMutation::Remove {
                layer_id,
                property,
                at_us,
            } => (layer_id.as_str(), *property, *at_us),
        };
        let identity = (layer_id, property, at_us);
        if unique_targets.contains(&identity) {
            return Err(QiCutCoreError::InvalidOperation(format!(
                "a composition keyframe patch cannot edit the same key more than once: {layer_id} at {at_us}"
            )));
        }
        unique_targets.push(identity);
    }

    let composition = project
        .compositions
        .iter_mut()
        .find(|composition| composition.id == composition_id)
        .ok_or_else(|| QiCutCoreError::NotFound(composition_id.clone()))?;
    let mut changed_ids = Vec::with_capacity(edits.len() + 1);
    let mut seen_changed_ids = HashSet::with_capacity(edits.len() + 1);
    for edit in edits {
        let (layer_id, property) = match &edit {
            QiCutCompositionKeyframeMutation::Upsert {
                layer_id, property, ..
            }
            | QiCutCompositionKeyframeMutation::Remove {
                layer_id, property, ..
            } => (layer_id.clone(), *property),
        };
        let layer = composition
            .layers
            .iter_mut()
            .find(|layer| layer.id == layer_id)
            .ok_or_else(|| QiCutCoreError::NotFound(layer_id.clone()))?;
        match edit {
            QiCutCompositionKeyframeMutation::Upsert { keyframe, .. } => {
                if let Some(animation) = layer
                    .animations
                    .iter_mut()
                    .find(|animation| animation.property == property)
                {
                    qicut_upsert_keyframe_at(&mut animation.keyframes, *keyframe);
                } else {
                    layer.animations.push(QiCutAnimationTrack {
                        property,
                        keyframes: vec![*keyframe],
                    });
                }
            }
            QiCutCompositionKeyframeMutation::Remove { at_us, .. } => {
                let animation_index = layer
                    .animations
                    .iter()
                    .position(|animation| animation.property == property)
                    .ok_or_else(|| {
                        QiCutCoreError::NotFound(format!(
                            "keyframe track {property:?} on layer {layer_id}"
                        ))
                    })?;
                if !qicut_remove_keyframe_at(
                    &mut layer.animations[animation_index].keyframes,
                    at_us,
                ) {
                    return Err(QiCutCoreError::NotFound(format!(
                        "keyframe at {at_us} on layer {layer_id}"
                    )));
                }
                if layer.animations[animation_index].keyframes.is_empty() {
                    layer.animations.remove(animation_index);
                }
            }
        }
        for id in [composition.id.clone(), layer.id.clone()] {
            if seen_changed_ids.insert(id.clone()) {
                changed_ids.push(id);
            }
        }
    }
    Ok(changed_ids)
}

pub(crate) fn qicut_move_composition_keyframes(
    project: &mut QiCutProject,
    composition_id: String,
    keyframes: Vec<QiCutCompositionKeyframeRef>,
    delta_us: i64,
) -> Result<Vec<String>, QiCutCoreError> {
    if keyframes.is_empty() || keyframes.len() > 2048 {
        return Err(QiCutCoreError::InvalidOperation(
            "a composition keyframe move must include between 1 and 2048 keyframes".to_owned(),
        ));
    }
    if delta_us == 0 {
        return Err(QiCutCoreError::InvalidOperation(
            "a composition keyframe move must use a nonzero time delta".to_owned(),
        ));
    }

    let composition = project
        .compositions
        .iter_mut()
        .find(|composition| composition.id == composition_id)
        .ok_or_else(|| QiCutCoreError::NotFound(composition_id.clone()))?;
    let mut unique_keys = Vec::with_capacity(keyframes.len());
    let mut moved = Vec::with_capacity(keyframes.len());
    for keyframe in &keyframes {
        let identity = (
            keyframe.layer_id.as_str(),
            keyframe.property,
            keyframe.at_us,
        );
        if unique_keys.contains(&identity) {
            return Err(QiCutCoreError::InvalidOperation(
                "a composition keyframe move cannot list one keyframe more than once".to_owned(),
            ));
        }
        unique_keys.push(identity);

        let layer = composition
            .layers
            .iter()
            .find(|layer| layer.id == keyframe.layer_id)
            .ok_or_else(|| QiCutCoreError::NotFound(keyframe.layer_id.clone()))?;
        let duration_us = composition.duration_us;
        let source_time = i128::from(keyframe.at_us);
        let target_time = source_time.saturating_add(i128::from(delta_us));
        if source_time > i128::from(duration_us)
            || target_time < 0
            || target_time > i128::from(duration_us)
        {
            return Err(QiCutCoreError::InvalidOperation(format!(
                "keyframe on layer {} would move outside the composition duration",
                layer.id
            )));
        }
        let has_keyframe = layer.animations.iter().any(|animation| {
            animation.property == keyframe.property
                && animation
                    .keyframes
                    .iter()
                    .any(|candidate| candidate.at_us == keyframe.at_us)
        });
        if !has_keyframe {
            return Err(QiCutCoreError::InvalidOperation(format!(
                "keyframe {:?} at {} was not found on layer {}",
                keyframe.property, keyframe.at_us, layer.id
            )));
        }
        moved.push((
            keyframe.layer_id.clone(),
            keyframe.property,
            keyframe.at_us,
            target_time as u64,
        ));
    }

    let mut processed_animations = Vec::new();
    let mut changed_ids = vec![composition.id.clone()];
    for (layer_id, property, _, _) in &moved {
        if !changed_ids.contains(layer_id) {
            changed_ids.push(layer_id.clone());
        }
        if processed_animations
            .iter()
            .any(|(processed_layer, processed_property)| {
                processed_layer == layer_id && processed_property == property
            })
        {
            continue;
        }
        processed_animations.push((layer_id.clone(), *property));
        let layer = composition
            .layers
            .iter_mut()
            .find(|layer| layer.id == *layer_id)
            .ok_or_else(|| QiCutCoreError::NotFound(layer_id.clone()))?;
        let animation = layer
            .animations
            .iter_mut()
            .find(|animation| animation.property == *property)
            .ok_or_else(|| {
                QiCutCoreError::InvalidOperation(
                    "a selected composition keyframe track no longer exists".to_owned(),
                )
            })?;
        let moved_times = moved
            .iter()
            .filter(|(candidate_layer, candidate_property, _, _)| {
                candidate_layer == layer_id && candidate_property == property
            })
            .map(|(_, _, from_us, to_us)| (*from_us, *to_us))
            .collect::<Vec<_>>();
        let landed_times = moved_times
            .iter()
            .map(|(_, to_us)| *to_us)
            .collect::<HashSet<_>>();
        animation.keyframes = std::mem::take(&mut animation.keyframes)
            .into_iter()
            .filter_map(|mut keyframe| {
                if let Some((_, target_at_us)) = moved_times
                    .iter()
                    .find(|(source_at_us, _)| *source_at_us == keyframe.at_us)
                {
                    keyframe.at_us = *target_at_us;
                    Some(keyframe)
                } else if landed_times.contains(&keyframe.at_us) {
                    None
                } else {
                    Some(keyframe)
                }
            })
            .collect();
        animation.keyframes.sort_by_key(|keyframe| keyframe.at_us);
    }
    Ok(changed_ids)
}
