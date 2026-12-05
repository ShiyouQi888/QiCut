//! Built-in, editable QiCut Canvas boards for common short-form workflows.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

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
