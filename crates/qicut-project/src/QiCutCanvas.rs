//! Typed, portable Canvas boards used to organize project ideas and media.

use std::collections::BTreeSet;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

pub const QICUT_CANVAS_BOARD_LIMIT: usize = 100;
pub const QICUT_CANVAS_NODE_LIMIT: usize = 2_000;
pub const QICUT_CANVAS_EDGE_LIMIT: usize = 4_000;

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema, PartialEq)]
pub struct QiCutCanvasBoard {
    pub id: String,
    pub name: String,
    pub nodes: Vec<QiCutCanvasNode>,
    pub edges: Vec<QiCutCanvasEdge>,
}

impl QiCutCanvasBoard {
    pub fn empty(id: impl Into<String>, name: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            nodes: Vec::new(),
            edges: Vec::new(),
        }
    }

    pub fn diagnostics(&self) -> Vec<QiCutCanvasDiagnostic> {
        let mut diagnostics = Vec::new();
        if !qicut_canvas_id_is_valid(&self.id) {
            qicut_canvas_diagnostic(
                &mut diagnostics,
                "invalid_id",
                "id",
                "Canvas board ID must contain 1-128 ASCII letters, digits, periods, underscores, or hyphens.",
            );
        }
        if self.name.trim().is_empty()
            || self.name.chars().count() > 80
            || self.name.chars().any(char::is_control)
        {
            qicut_canvas_diagnostic(
                &mut diagnostics,
                "invalid_canvas_name",
                "name",
                "Canvas names must contain non-whitespace text, be at most 80 characters, and contain no control characters.",
            );
        }
        if self.nodes.len() > QICUT_CANVAS_NODE_LIMIT {
            qicut_canvas_diagnostic(
                &mut diagnostics,
                "canvas_node_limit_exceeded",
                "nodes",
                "A Canvas board may contain at most 2000 nodes.",
            );
        }
        if self.edges.len() > QICUT_CANVAS_EDGE_LIMIT {
            qicut_canvas_diagnostic(
                &mut diagnostics,
                "canvas_edge_limit_exceeded",
                "edges",
                "A Canvas board may contain at most 4000 edges.",
            );
        }

        let mut node_ids = BTreeSet::new();
        let mut groups = BTreeSet::new();
        for (index, node) in self.nodes.iter().enumerate() {
            let path = format!("nodes[{index}]");
            if !qicut_canvas_id_is_valid(&node.id) {
                qicut_canvas_diagnostic(
                    &mut diagnostics,
                    "invalid_id",
                    &format!("{path}.id"),
                    "Canvas node IDs must contain 1-128 ASCII letters, digits, periods, underscores, or hyphens.",
                );
            }
            if !node_ids.insert(node.id.as_str()) {
                qicut_canvas_diagnostic(
                    &mut diagnostics,
                    "duplicate_canvas_node_id",
                    &format!("{path}.id"),
                    "Canvas node IDs must be unique within a board.",
                );
            }
            if !node.x_px.is_finite()
                || !node.y_px.is_finite()
                || node.x_px.abs() > 1_000_000.0
                || node.y_px.abs() > 1_000_000.0
            {
                qicut_canvas_diagnostic(
                    &mut diagnostics,
                    "invalid_canvas_position",
                    &path,
                    "Canvas coordinates must be finite and within +/-1000000 pixels.",
                );
            }
            let is_group = matches!(&node.kind, QiCutCanvasNodeKind::Group { .. });
            let (min_width, min_height, max_width, max_height) = if is_group {
                (160.0, 120.0, 8_000.0, 8_000.0)
            } else {
                (160.0, 100.0, 1_600.0, 1_200.0)
            };
            if node.width_px.is_some_and(|value| {
                !value.is_finite() || !(min_width..=max_width).contains(&value)
            }) || node.height_px.is_some_and(|value| {
                !value.is_finite() || !(min_height..=max_height).contains(&value)
            }) || node.z_index.is_some_and(|value| value < 1)
            {
                qicut_canvas_diagnostic(
                    &mut diagnostics,
                    "invalid_canvas_size",
                    &path,
                    if is_group {
                        "Canvas groups must be 160-8000 pixels wide and 120-8000 pixels high; z-index must be positive."
                    } else {
                        "Canvas cards must be 160-1600 pixels wide and 100-1200 pixels high; z-index must be positive."
                    },
                );
            }
            if node.created_by.as_ref().is_some_and(|author| {
                author.agent.trim().is_empty()
                    || author.agent.chars().count() > 120
                    || author.agent.chars().any(char::is_control)
                    || author.session.as_ref().is_some_and(|session| {
                        session.trim().is_empty()
                            || session.chars().count() > 120
                            || session.chars().any(char::is_control)
                    })
            }) {
                qicut_canvas_diagnostic(
                    &mut diagnostics,
                    "invalid_canvas_author",
                    &format!("{path}.created_by"),
                    "Canvas author and optional session IDs must be non-empty, bounded, and contain no control characters.",
                );
            }
            if node.parent_id.is_some() && matches!(&node.kind, QiCutCanvasNodeKind::Group { .. }) {
                qicut_canvas_diagnostic(
                    &mut diagnostics,
                    "nested_canvas_group",
                    &format!("{path}.parent_id"),
                    "Canvas groups cannot be nested inside another group.",
                );
            }
            match &node.kind {
                QiCutCanvasNodeKind::Note {
                    title,
                    text,
                    versions,
                    ..
                } => {
                    qicut_validate_canvas_text(
                        &mut diagnostics,
                        &format!("{path}.text"),
                        text,
                        20_000,
                        "Canvas note",
                        false,
                    );
                    qicut_validate_canvas_short(
                        &mut diagnostics,
                        &format!("{path}.title"),
                        title.as_deref(),
                        120,
                    );
                    if versions.len() > 50
                        || versions
                            .iter()
                            .any(|value| value.len() > 20_000 || value.contains('\0'))
                    {
                        qicut_canvas_diagnostic(
                            &mut diagnostics,
                            "invalid_canvas_versions",
                            &format!("{path}.versions"),
                            "Canvas note history supports at most 50 text versions of at most 20000 characters each.",
                        );
                    }
                }
                QiCutCanvasNodeKind::Asset { title, .. } => {
                    qicut_validate_canvas_short(
                        &mut diagnostics,
                        &format!("{path}.title"),
                        title.as_deref(),
                        120,
                    );
                }
                QiCutCanvasNodeKind::Group { name, .. } => {
                    groups.insert(node.id.as_str());
                    if name.trim().is_empty()
                        || name.chars().count() > 80
                        || name.chars().any(char::is_control)
                    {
                        qicut_canvas_diagnostic(
                            &mut diagnostics,
                            "invalid_canvas_group_name",
                            &format!("{path}.name"),
                            "Canvas group names must contain non-whitespace text and be at most 80 characters.",
                        );
                    }
                }
                QiCutCanvasNodeKind::Generation { task } => {
                    qicut_validate_canvas_short(
                        &mut diagnostics,
                        &format!("{path}.title"),
                        task.title.as_deref(),
                        120,
                    );
                    qicut_validate_canvas_text(
                        &mut diagnostics,
                        &format!("{path}.prompt"),
                        &task.prompt,
                        20_000,
                        "Canvas generation prompt",
                        true,
                    );
                    qicut_validate_canvas_short(
                        &mut diagnostics,
                        &format!("{path}.provider_id"),
                        task.provider_id.as_deref(),
                        120,
                    );
                    qicut_validate_canvas_short(
                        &mut diagnostics,
                        &format!("{path}.model_id"),
                        task.model_id.as_deref(),
                        120,
                    );
                    if task.output_asset_ids.len() > 50
                        || task.output_asset_ids.iter().collect::<BTreeSet<_>>().len()
                            != task.output_asset_ids.len()
                        || task
                            .output_asset_ids
                            .iter()
                            .any(|id| !qicut_canvas_id_is_valid(id))
                    {
                        qicut_canvas_diagnostic(
                            &mut diagnostics,
                            "invalid_canvas_output_assets",
                            &format!("{path}.output_asset_ids"),
                            "A generation node may retain at most 50 valid output asset IDs.",
                        );
                    }
                    if task
                        .active_asset_id
                        .as_ref()
                        .is_some_and(|id| !task.output_asset_ids.contains(id))
                    {
                        qicut_canvas_diagnostic(
                            &mut diagnostics,
                            "invalid_canvas_active_output",
                            &format!("{path}.active_asset_id"),
                            "The active output asset must appear in output_asset_ids.",
                        );
                    }
                    if let Some(options) = &task.options {
                        options.validate(&mut diagnostics, &format!("{path}.options"));
                    }
                }
                QiCutCanvasNodeKind::Cut => {}
            }
        }
        for (index, node) in self.nodes.iter().enumerate() {
            if let Some(parent) = &node.parent_id
                && !groups.contains(parent.as_str())
            {
                qicut_canvas_diagnostic(
                    &mut diagnostics,
                    "missing_canvas_group",
                    &format!("nodes[{index}].parent_id"),
                    "A Canvas parent must reference a group node on the same board.",
                );
            }
        }

        let mut edge_ids = BTreeSet::new();
        let mut connections = BTreeSet::new();
        for (index, edge) in self.edges.iter().enumerate() {
            let path = format!("edges[{index}]");
            if !qicut_canvas_id_is_valid(&edge.id) {
                qicut_canvas_diagnostic(
                    &mut diagnostics,
                    "invalid_id",
                    &format!("{path}.id"),
                    "Canvas edge IDs must contain 1-128 ASCII letters, digits, periods, underscores, or hyphens.",
                );
            }
            if !edge_ids.insert(edge.id.as_str()) {
                qicut_canvas_diagnostic(
                    &mut diagnostics,
                    "duplicate_canvas_edge_id",
                    &format!("{path}.id"),
                    "Canvas edge IDs must be unique within a board.",
                );
            }
            if !node_ids.contains(edge.from.as_str())
                || !node_ids.contains(edge.to.as_str())
                || edge.from == edge.to
            {
                qicut_canvas_diagnostic(
                    &mut diagnostics,
                    "invalid_canvas_edge",
                    &path,
                    "Canvas edges must connect two different nodes on the same board.",
                );
            }
            if edge
                .order
                .is_some_and(|value| value >= QICUT_CANVAS_EDGE_LIMIT)
            {
                qicut_canvas_diagnostic(
                    &mut diagnostics,
                    "invalid_canvas_edge_order",
                    &format!("{path}.order"),
                    "Canvas edge order must be less than 4000.",
                );
            }
            if !connections.insert((edge.from.as_str(), edge.to.as_str())) {
                qicut_canvas_diagnostic(
                    &mut diagnostics,
                    "duplicate_canvas_connection",
                    &path,
                    "Only one directed edge may connect a given pair of Canvas nodes.",
                );
            }
        }
        diagnostics
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema, PartialEq)]
pub struct QiCutCanvasNode {
    pub id: String,
    pub x_px: f64,
    pub y_px: f64,
    pub width_px: Option<f64>,
    pub height_px: Option<f64>,
    pub z_index: Option<u32>,
    pub parent_id: Option<String>,
    pub created_by: Option<QiCutCanvasAuthor>,
    pub kind: QiCutCanvasNodeKind,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
pub struct QiCutCanvasAuthor {
    pub agent: String,
    pub session: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum QiCutCanvasNodeKind {
    Note {
        text: String,
        title: Option<String>,
        color: Option<QiCutCanvasColor>,
        versions: Vec<String>,
    },
    Asset {
        asset_id: String,
        title: Option<String>,
    },
    Group {
        name: String,
        color: QiCutCanvasColor,
    },
    Generation {
        task: Box<QiCutCanvasGeneration>,
    },
    Cut,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema, PartialEq)]
pub struct QiCutCanvasGeneration {
    pub media_kind: QiCutCanvasMediaKind,
    pub prompt: String,
    pub title: Option<String>,
    pub provider_id: Option<String>,
    pub model_id: Option<String>,
    pub options: Option<QiCutCanvasGenerationOptions>,
    pub output_asset_ids: Vec<String>,
    pub active_asset_id: Option<String>,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum QiCutCanvasColor {
    Gray,
    Red,
    Orange,
    Yellow,
    Green,
    Blue,
    Purple,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum QiCutCanvasMediaKind {
    Image,
    Video,
    SoundEffect,
    Music,
    Speech,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(default)]
pub struct QiCutCanvasGenerationOptions {
    pub aspect_ratio: Option<String>,
    pub duration_us: Option<u64>,
    pub frames: bool,
    pub quality: Option<String>,
    pub size: Option<String>,
    pub mode: Option<String>,
    pub transparent: bool,
    pub format: Option<String>,
    pub frame_count: Option<u8>,
    pub frame_duration_ms: Option<u16>,
    pub mask_asset_id: Option<String>,
    pub markup: Option<String>,
    pub count: Option<u8>,
    pub voice: Option<String>,
    pub style: Option<String>,
    pub effect: Option<String>,
    pub camera: Option<String>,
}

impl QiCutCanvasGenerationOptions {
    fn validate(&self, diagnostics: &mut Vec<QiCutCanvasDiagnostic>, path: &str) {
        let invalid = self
            .duration_us
            .is_some_and(|duration| duration == 0 || duration > 600_000_000)
            || self
                .frame_count
                .is_some_and(|count| !(2..=16).contains(&count))
            || self
                .frame_duration_ms
                .is_some_and(|duration| !(20..=2_000).contains(&duration))
            || self.count.is_some_and(|count| !matches!(count, 1 | 2 | 4))
            || self.mode.as_deref().is_some_and(|mode| {
                !matches!(
                    mode,
                    "text"
                        | "omni"
                        | "first"
                        | "first_last"
                        | "references"
                        | "video_references"
                        | "voice_reference"
                        | "video_to_video"
                        | "talking_picture"
                        | "lip_sync"
                )
            })
            || self
                .format
                .as_deref()
                .is_some_and(|format| !matches!(format, "gif" | "svg"))
            || [
                &self.aspect_ratio,
                &self.quality,
                &self.size,
                &self.voice,
                &self.style,
                &self.effect,
                &self.camera,
            ]
            .into_iter()
            .flatten()
            .any(|value| {
                value.trim().is_empty()
                    || value.chars().count() > 120
                    || value.chars().any(char::is_control)
            })
            || self
                .markup
                .as_ref()
                .is_some_and(|value| value.len() > 20_000 || value.contains('\0'));
        if invalid {
            qicut_canvas_diagnostic(
                diagnostics,
                "invalid_canvas_generation_options",
                path,
                "Canvas generation options contain values outside their documented bounds.",
            );
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
pub struct QiCutCanvasEdge {
    pub id: String,
    pub from: String,
    pub to: String,
    pub order: Option<usize>,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
pub struct QiCutCanvasDiagnostic {
    pub code: String,
    pub path: String,
    pub message: String,
}

pub fn qicut_canvas_id_is_valid(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b'.'))
}

pub fn qicut_canvas_node_asset_ids(kind: &QiCutCanvasNodeKind) -> Vec<&str> {
    match kind {
        QiCutCanvasNodeKind::Asset { asset_id, .. } => vec![asset_id],
        QiCutCanvasNodeKind::Generation { task } => {
            let mut ids = task
                .output_asset_ids
                .iter()
                .map(String::as_str)
                .collect::<Vec<_>>();
            if let Some(active) = &task.active_asset_id {
                ids.push(active);
            }
            if let Some(mask) = task
                .options
                .as_ref()
                .and_then(|options| options.mask_asset_id.as_deref())
            {
                ids.push(mask);
            }
            ids
        }
        QiCutCanvasNodeKind::Note { .. }
        | QiCutCanvasNodeKind::Group { .. }
        | QiCutCanvasNodeKind::Cut => Vec::new(),
    }
}

fn qicut_validate_canvas_text(
    diagnostics: &mut Vec<QiCutCanvasDiagnostic>,
    path: &str,
    value: &str,
    max: usize,
    label: &str,
    allow_empty: bool,
) {
    if (!allow_empty && value.trim().is_empty())
        || value.chars().count() > max
        || value.chars().any(|character| {
            character == '\0' || (character.is_control() && character != '\n' && character != '\t')
        })
    {
        qicut_canvas_diagnostic(
            diagnostics,
            "invalid_canvas_text",
            path,
            &format!("{label} must contain valid non-empty text no longer than {max} characters."),
        );
    }
}

fn qicut_validate_canvas_short(
    diagnostics: &mut Vec<QiCutCanvasDiagnostic>,
    path: &str,
    value: Option<&str>,
    max: usize,
) {
    if value.is_some_and(|value| {
        value.trim().is_empty()
            || value.chars().count() > max
            || value.chars().any(char::is_control)
    }) {
        qicut_canvas_diagnostic(
            diagnostics,
            "invalid_canvas_label",
            path,
            &format!(
                "Canvas labels must be non-empty, contain no control characters, and be at most {max} characters."
            ),
        );
    }
}

fn qicut_canvas_diagnostic(
    diagnostics: &mut Vec<QiCutCanvasDiagnostic>,
    code: &str,
    path: &str,
    message: &str,
) {
    diagnostics.push(QiCutCanvasDiagnostic {
        code: code.to_owned(),
        path: path.to_owned(),
        message: message.to_owned(),
    });
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema, PartialEq)]
#[serde(tag = "operation", rename_all = "snake_case")]
pub enum QiCutCanvasEdit {
    AddNode { node: QiCutCanvasNode },
    ReplaceNode { node: QiCutCanvasNode },
    DeleteNode { node_id: String },
    AddEdge { edge: QiCutCanvasEdge },
    DeleteEdge { edge_id: String },
    Rename { name: String },
}

pub fn qicut_apply_canvas_edits(
    board: &mut QiCutCanvasBoard,
    edits: Vec<QiCutCanvasEdit>,
) -> Result<Vec<String>, String> {
    if edits.is_empty() || edits.len() > 2_000 {
        return Err("Canvas edits must contain 1-2000 operations".to_owned());
    }
    let mut changed = BTreeSet::new();
    for edit in edits {
        match edit {
            QiCutCanvasEdit::AddNode { node } => {
                if board.nodes.iter().any(|existing| existing.id == node.id)
                    || board.edges.iter().any(|existing| existing.id == node.id)
                {
                    return Err(format!("Canvas object ID already exists: {}", node.id));
                }
                changed.insert(node.id.clone());
                board.nodes.push(node);
            }
            QiCutCanvasEdit::ReplaceNode { node } => {
                let Some(existing) = board
                    .nodes
                    .iter_mut()
                    .find(|existing| existing.id == node.id)
                else {
                    return Err(format!("Canvas node not found: {}", node.id));
                };
                changed.insert(node.id.clone());
                *existing = node;
            }
            QiCutCanvasEdit::DeleteNode { node_id } => {
                let Some(index) = board.nodes.iter().position(|node| node.id == node_id) else {
                    return Err(format!("Canvas node not found: {node_id}"));
                };
                if matches!(&board.nodes[index].kind, QiCutCanvasNodeKind::Group { .. }) {
                    for node in &mut board.nodes {
                        if node.parent_id.as_deref() == Some(node_id.as_str()) {
                            node.parent_id = None;
                            changed.insert(node.id.clone());
                        }
                    }
                }
                board.nodes.remove(index);
                board
                    .edges
                    .retain(|edge| edge.from != node_id && edge.to != node_id);
                changed.insert(node_id);
            }
            QiCutCanvasEdit::AddEdge { edge } => {
                if board.edges.iter().any(|existing| existing.id == edge.id)
                    || board.nodes.iter().any(|existing| existing.id == edge.id)
                {
                    return Err(format!("Canvas object ID already exists: {}", edge.id));
                }
                changed.extend([edge.from.clone(), edge.to.clone(), edge.id.clone()]);
                board.edges.push(edge);
            }
            QiCutCanvasEdit::DeleteEdge { edge_id } => {
                let Some(index) = board.edges.iter().position(|edge| edge.id == edge_id) else {
                    return Err(format!("Canvas edge not found: {edge_id}"));
                };
                let edge = board.edges.remove(index);
                changed.extend([edge.from, edge.to, edge.id]);
            }
            QiCutCanvasEdit::Rename { name } => {
                board.name = name;
                changed.insert(board.id.clone());
            }
        }
    }
    Ok(changed.into_iter().collect())
}
