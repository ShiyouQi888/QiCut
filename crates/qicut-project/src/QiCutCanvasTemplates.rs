//! Built-in, editable QiCut Canvas boards for common short-form workflows.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

use crate::{
    QiCutCanvasBoard, QiCutCanvasColor, QiCutCanvasEdge, QiCutCanvasGeneration,
    QiCutCanvasMediaKind, QiCutCanvasNode, QiCutCanvasNodeKind, qicut_canvas_id_is_valid,
};

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
pub struct QiCutCanvasTemplateDescriptor {
    pub id: String,
    pub version: u32,
    pub name: String,
    pub description: String,
    pub frame_count: u32,
}

#[derive(Clone, Copy)]
struct QiCutCanvasTemplateBeat {
    title: &'static str,
    prompt: &'static str,
}

struct QiCutCanvasTemplateDefinition {
    descriptor: QiCutCanvasTemplateDescriptor,
    beats: &'static [QiCutCanvasTemplateBeat],
}

const QICUT_SHORT_VIDEO_BEATS: &[QiCutCanvasTemplateBeat] = &[
    QiCutCanvasTemplateBeat {
        title: "开场钩子",
        prompt: "为短视频设计第一帧：直接呈现结果、冲突或一个清晰问题；主体突出，避免片头文字。",
    },
    QiCutCanvasTemplateBeat {
        title: "背景交代",
        prompt: "设计一个简洁画面交代地点、人物或问题背景，并延续开场镜头的视觉风格。",
    },
    QiCutCanvasTemplateBeat {
        title: "关键过程",
        prompt: "设计展示主要行动或证据的画面；构图清楚，适合后续剪辑成连续镜头。",
    },
    QiCutCanvasTemplateBeat {
        title: "结果收束",
        prompt: "设计一个有记忆点的结尾画面，呈现结果并为一句简洁行动号召留出空间。",
    },
];

const QICUT_PRODUCT_DEMO_BEATS: &[QiCutCanvasTemplateBeat] = &[
    QiCutCanvasTemplateBeat {
        title: "产品亮相",
        prompt: "为产品演示设计干净的首帧，清楚展示产品主体和使用环境，不生成可读文字或商标。",
    },
    QiCutCanvasTemplateBeat {
        title: "使用场景",
        prompt: "展示目标用户在真实场景中使用产品的瞬间，突出动作和产品之间的关系。",
    },
    QiCutCanvasTemplateBeat {
        title: "核心细节",
        prompt: "用近景展示一个可见的产品细节或功能证据，光线自然，主体轮廓清晰。",
    },
    QiCutCanvasTemplateBeat {
        title: "体验结果",
        prompt: "表现使用产品后的具体状态或可观察结果，避免夸大无法验证的效果。",
    },
    QiCutCanvasTemplateBeat {
        title: "行动收尾",
        prompt: "设计简洁有力的结束画面，为后期叠加品牌、价格或行动号召留出干净区域。",
    },
];

const QICUT_EXPLAINER_BEATS: &[QiCutCanvasTemplateBeat] = &[
    QiCutCanvasTemplateBeat {
        title: "提出问题",
        prompt: "用一个直观画面呈现本片要回答的问题；单一主体、清楚焦点、便于竖屏观看。",
    },
    QiCutCanvasTemplateBeat {
        title: "建立概念",
        prompt: "设计能解释核心概念的视觉隐喻，画面简洁并保留字幕安全空间。",
    },
    QiCutCanvasTemplateBeat {
        title: "展示例子",
        prompt: "用一个具体、日常、容易理解的例子说明概念如何发生，避免抽象装饰。",
    },
    QiCutCanvasTemplateBeat {
        title: "补充证据",
        prompt: "设计用于呈现可核实证据或对照的画面，保持信息层级清晰。",
    },
    QiCutCanvasTemplateBeat {
        title: "结论回扣",
        prompt: "用结尾画面回扣开场问题，并为最后一句总结或下一步行动留出空间。",
    },
];

pub const QICUT_CANVAS_TEMPLATE_FORMAT_ID: &str = "qicut.canvas-template";
pub const QICUT_CANVAS_TEMPLATE_SCHEMA_VERSION: u32 = 1;
pub const QICUT_CANVAS_TEMPLATE_PACKAGE_MAX_BYTES: usize = 1_500_000;

/// A portable Canvas template contains structure and prompts, never project-owned media IDs.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema, PartialEq)]
pub struct QiCutCanvasTemplatePackage {
    pub format_id: String,
    pub schema_version: u32,
    pub name: String,
    pub description: String,
    pub nodes: Vec<QiCutCanvasNode>,
    pub edges: Vec<QiCutCanvasEdge>,
}

fn qicut_template_definitions() -> [QiCutCanvasTemplateDefinition; 3] {
    [
        QiCutCanvasTemplateDefinition {
            descriptor: QiCutCanvasTemplateDescriptor {
                id: "short_video_storyboard".to_owned(),
                version: 1,
                name: "短视频分镜".to_owned(),
                description: "开场钩子、背景、关键过程和结果收束；每个镜头预置图片生成 brief，并连接到 cut 节点。".to_owned(),
                frame_count: QICUT_SHORT_VIDEO_BEATS.len() as u32,
            },
            beats: QICUT_SHORT_VIDEO_BEATS,
        },
        QiCutCanvasTemplateDefinition {
            descriptor: QiCutCanvasTemplateDescriptor {
                id: "product_demo".to_owned(),
                version: 1,
                name: "产品演示".to_owned(),
                description: "从产品亮相到真实使用、细节证据和行动收尾的五镜头素材规划板。".to_owned(),
                frame_count: QICUT_PRODUCT_DEMO_BEATS.len() as u32,
            },
            beats: QICUT_PRODUCT_DEMO_BEATS,
        },
        QiCutCanvasTemplateDefinition {
            descriptor: QiCutCanvasTemplateDescriptor {
                id: "explainer_storyboard".to_owned(),
                version: 1,
                name: "科普讲解分镜".to_owned(),
                description: "将问题、概念、例子、证据和结论组织为可生成、可送入时间线的镜头序列。".to_owned(),
                frame_count: QICUT_EXPLAINER_BEATS.len() as u32,
            },
            beats: QICUT_EXPLAINER_BEATS,
        },
    ]
}

pub fn qicut_canvas_template_catalog() -> Vec<QiCutCanvasTemplateDescriptor> {
    qicut_template_definitions()
        .into_iter()
        .map(|definition| definition.descriptor)
        .collect()
}

/// Export board structure as a bounded package with deterministic, project-neutral IDs.
pub fn qicut_export_canvas_template(
    board: &QiCutCanvasBoard,
) -> Result<QiCutCanvasTemplatePackage, String> {
    let diagnostics = board.diagnostics();
    if let Some(diagnostic) = diagnostics.first() {
        return Err(format!(
            "Canvas board is invalid at {}: {}",
            diagnostic.path, diagnostic.message
        ));
    }

    let node_ids = board
        .nodes
        .iter()
        .filter(|node| !matches!(&node.kind, QiCutCanvasNodeKind::Asset { .. }))
        .enumerate()
        .map(|(index, node)| (node.id.as_str(), format!("node_{index:04}")))
        .collect::<HashMap<_, _>>();
    let mut nodes = Vec::with_capacity(node_ids.len());
    for node in &board.nodes {
        let Some(id) = node_ids.get(node.id.as_str()) else {
            continue;
        };
        let mut portable = node.clone();
        portable.id = id.clone();
        portable.parent_id = node
            .parent_id
            .as_deref()
            .and_then(|parent_id| node_ids.get(parent_id).cloned());
        portable.created_by = None;
        if let QiCutCanvasNodeKind::Generation { task } = &mut portable.kind {
            task.provider_id = None;
            task.model_id = None;
            task.output_asset_ids.clear();
            task.active_asset_id = None;
            if let Some(options) = task.options.as_mut() {
                options.mask_asset_id = None;
            }
        }
        nodes.push(portable);
    }
    let edges = board
        .edges
        .iter()
        .enumerate()
        .filter_map(|(index, edge)| {
            Some(QiCutCanvasEdge {
                id: format!("edge_{index:04}"),
                from: node_ids.get(edge.from.as_str())?.clone(),
                to: node_ids.get(edge.to.as_str())?.clone(),
                order: edge.order,
            })
        })
        .collect::<Vec<_>>();
    let package = QiCutCanvasTemplatePackage {
        format_id: QICUT_CANVAS_TEMPLATE_FORMAT_ID.to_owned(),
        schema_version: QICUT_CANVAS_TEMPLATE_SCHEMA_VERSION,
        name: board.name.clone(),
        description: "QiCut Canvas template".to_owned(),
        nodes,
        edges,
    };
    qicut_validate_canvas_template_package(&package)?;
    Ok(package)
}

/// Convert a portable package into a fresh, project-local board and remap every internal ID.
pub fn qicut_import_canvas_template(
    package: &QiCutCanvasTemplatePackage,
    board_id: &str,
    board_name: Option<&str>,
) -> Result<QiCutCanvasBoard, String> {
    qicut_validate_canvas_template_package(package)?;
    if !crate::qicut_canvas_id_is_valid(board_id) || board_id.len() > 96 {
        return Err(
            "Canvas template board IDs must be valid and no longer than 96 bytes".to_owned(),
        );
    }
    let name = board_name
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or(&package.name);
    let id_map = package
        .nodes
        .iter()
        .enumerate()
        .map(|(index, node)| (node.id.as_str(), format!("{board_id}_n_{index:04}")))
        .collect::<HashMap<_, _>>();
    let mut board = QiCutCanvasBoard::empty(board_id, name);
    board.nodes = package
        .nodes
        .iter()
        .enumerate()
        .map(|(index, node)| {
            let mut imported = node.clone();
            imported.id = format!("{board_id}_n_{index:04}");
            imported.parent_id = node
                .parent_id
                .as_deref()
                .and_then(|parent_id| id_map.get(parent_id).cloned());
            imported.created_by = None;
            if let QiCutCanvasNodeKind::Generation { task } = &mut imported.kind {
                task.provider_id = None;
                task.model_id = None;
                task.output_asset_ids.clear();
                task.active_asset_id = None;
                if let Some(options) = task.options.as_mut() {
                    options.mask_asset_id = None;
                }
            }
            imported
        })
        .collect();
    board.edges =
        package
            .edges
            .iter()
            .enumerate()
            .map(|(index, edge)| {
                Ok(QiCutCanvasEdge {
                    id: format!("{board_id}_e_{index:04}"),
                    from: id_map.get(edge.from.as_str()).cloned().ok_or_else(|| {
                        "Template edge references an unknown source node".to_owned()
                    })?,
                    to: id_map.get(edge.to.as_str()).cloned().ok_or_else(|| {
                        "Template edge references an unknown target node".to_owned()
                    })?,
                    order: edge.order,
                })
            })
            .collect::<Result<Vec<_>, String>>()?;
    let diagnostics = board.diagnostics();
    if let Some(diagnostic) = diagnostics.first() {
        return Err(format!(
            "Imported Canvas template is invalid at {}: {}",
            diagnostic.path, diagnostic.message
        ));
    }
    Ok(board)
}

fn qicut_validate_canvas_template_package(
    package: &QiCutCanvasTemplatePackage,
) -> Result<(), String> {
    if package.format_id != QICUT_CANVAS_TEMPLATE_FORMAT_ID {
        return Err(format!(
            "Unsupported Canvas template format: {}",
            package.format_id
        ));
    }
    if package.schema_version != QICUT_CANVAS_TEMPLATE_SCHEMA_VERSION {
        return Err(format!(
            "Unsupported Canvas template schema version {}; supported version is {}",
            package.schema_version, QICUT_CANVAS_TEMPLATE_SCHEMA_VERSION
        ));
    }
    if package.name.trim().is_empty()
        || package.name.chars().count() > 80
        || package.name.chars().any(char::is_control)
        || package.description.chars().count() > 1_000
        || package.description.chars().any(char::is_control)
    {
        return Err("Canvas template name or description is outside its supported bounds".into());
    }
    let size = serde_json::to_vec(package)
        .map_err(|error| format!("Could not encode Canvas template package: {error}"))?
        .len();
    if size > QICUT_CANVAS_TEMPLATE_PACKAGE_MAX_BYTES {
        return Err(format!(
            "Canvas template package is {size} bytes; maximum is {QICUT_CANVAS_TEMPLATE_PACKAGE_MAX_BYTES} bytes"
        ));
    }
    let package_board = QiCutCanvasBoard {
        id: "qicut_template_package".to_owned(),
        name: package.name.clone(),
        nodes: package.nodes.clone(),
        edges: package.edges.clone(),
    };
    let diagnostics = package_board.diagnostics();
    if let Some(diagnostic) = diagnostics.first() {
        return Err(format!(
            "Canvas template is invalid at {}: {}",
            diagnostic.path, diagnostic.message
        ));
    }
    if package
        .nodes
        .iter()
        .any(|node| matches!(&node.kind, QiCutCanvasNodeKind::Asset { .. }))
    {
        return Err("Portable Canvas templates cannot contain project asset nodes".to_owned());
    }
    Ok(())
}

/// Build a self-contained starter board. The caller supplies a globally unique board ID and
/// applies the returned board through the normal project transaction path.
pub fn qicut_build_canvas_template(
    template_id: &str,
    board_id: &str,
    board_name: Option<&str>,
) -> Result<QiCutCanvasBoard, String> {
    if !qicut_canvas_id_is_valid(board_id) || board_id.len() > 96 {
        return Err(
            "Canvas template board IDs must be valid and no longer than 96 bytes".to_owned(),
        );
    }
    let definition = qicut_template_definitions()
        .into_iter()
        .find(|definition| definition.descriptor.id == template_id)
        .ok_or_else(|| format!("Unknown QiCut Canvas template: {template_id}"))?;
    let name = board_name
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
        .unwrap_or_else(|| definition.descriptor.name.clone());
    let mut board = QiCutCanvasBoard::empty(board_id, name);
    board.nodes.push(QiCutCanvasNode {
        id: format!("{board_id}_brief"),
        x_px: 40.0,
        y_px: 40.0,
        width_px: Some(320.0),
        height_px: Some(136.0),
        z_index: None,
        parent_id: None,
        created_by: Some(qicut_template_author()),
        kind: QiCutCanvasNodeKind::Note {
            title: Some("项目目标".to_owned()),
            text: "写下目标观众、交付平台、时长、画幅和需要核实的事实。完成后，逐个完善镜头 brief，再生成素材并送入时间线。".to_owned(),
            color: Some(QiCutCanvasColor::Blue),
            versions: Vec::new(),
        },
    });
    for (index, beat) in definition.beats.iter().enumerate() {
        let generation_id = format!("{board_id}_frame_{:02}", index + 1);
        let cut_id = format!("{board_id}_cut_{:02}", index + 1);
        let y_px = 224.0 + index as f64 * 184.0;
        board.nodes.push(QiCutCanvasNode {
            id: generation_id.clone(),
            x_px: 40.0,
            y_px,
            width_px: Some(272.0),
            height_px: Some(144.0),
            z_index: None,
            parent_id: None,
            created_by: Some(qicut_template_author()),
            kind: QiCutCanvasNodeKind::Generation {
                task: Box::new(QiCutCanvasGeneration {
                    media_kind: QiCutCanvasMediaKind::Image,
                    prompt: beat.prompt.to_owned(),
                    title: Some(beat.title.to_owned()),
                    provider_id: None,
                    model_id: None,
                    options: None,
                    output_asset_ids: Vec::new(),
                    active_asset_id: None,
                }),
            },
        });
        board.nodes.push(QiCutCanvasNode {
            id: cut_id.clone(),
            x_px: 364.0,
            y_px: y_px + 14.0,
            width_px: Some(196.0),
            height_px: Some(112.0),
            z_index: None,
            parent_id: None,
            created_by: Some(qicut_template_author()),
            kind: QiCutCanvasNodeKind::Cut,
        });
        board.edges.push(QiCutCanvasEdge {
            id: format!("{board_id}_edge_{:02}", index + 1),
            from: generation_id,
            to: cut_id,
            order: Some(index),
        });
    }
    let diagnostics = board.diagnostics();
    if !diagnostics.is_empty() {
        return Err(format!(
            "Built-in template failed validation: {}",
            diagnostics[0].message
        ));
    }
    Ok(board)
}

fn qicut_template_author() -> crate::QiCutCanvasAuthor {
    crate::QiCutCanvasAuthor {
        agent: "QiCut built-in template".to_owned(),
        session: None,
    }
}
