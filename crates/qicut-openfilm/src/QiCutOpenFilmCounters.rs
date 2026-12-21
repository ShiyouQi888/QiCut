//! Bounded static CSS counter evaluation for imported OpenFilm page content.

use std::collections::BTreeMap;

use qicut_project::QiCutDiagnostic;

use super::{QiCutCssPseudoElement, QiCutOpenFilmNode};

const QICUT_STATIC_PAGE_COUNTER_NAME_LIMIT: usize = 256;
const QICUT_STATIC_PAGE_COUNTER_DIRECTIVES_PER_RULE_LIMIT: usize = 64;
const QICUT_STATIC_PAGE_REVERSED_COUNTER_SCAN_BUDGET: usize = 2_000_000;
const QICUT_STATIC_PAGE_QUOTE_DEPTH_LIMIT: i32 = 4096;

pub(super) type QiCutStaticPageCounterValues = BTreeMap<String, Vec<i64>>;

#[derive(Clone, Copy)]
struct QiCutStaticPageCounter {
    value: i64,
}

struct QiCutStaticPageCounterDirective {
    name: String,
    value: Option<i64>,
    reversed: bool,
}

type QiCutStaticPageCounterScope = BTreeMap<String, QiCutStaticPageCounter>;

#[derive(Default)]
struct QiCutStaticPageCounterInitials {
    element: Vec<BTreeMap<String, i64>>,
    before: Vec<BTreeMap<String, i64>>,
    after: Vec<BTreeMap<String, i64>>,
}

#[derive(Default)]
struct QiCutStaticPageCounterDeclarations {
    resets: std::collections::BTreeSet<String>,
    reversed_resets: std::collections::BTreeSet<String>,
    implicit_reversed_resets: std::collections::BTreeSet<String>,
    increments: BTreeMap<String, usize>,
}

#[derive(Clone, Copy)]
enum QiCutStaticPageCounterVirtualKind {
    Element,
    Before,
    After,
}

struct QiCutStaticPageCounterVirtualNode {
    source_index: usize,
    kind: QiCutStaticPageCounterVirtualKind,
    parent: Option<usize>,
}

pub(super) struct QiCutStaticPageCounterSnapshots {
    pub(super) before: Vec<QiCutStaticPageCounterValues>,
    pub(super) after: Vec<QiCutStaticPageCounterValues>,
    pub(super) before_quote_depth: Vec<i32>,
    pub(super) after_quote_depth: Vec<i32>,
}

pub(super) enum QiCutStaticPageGeneratedContent {
    Text(String),
    Image(String),
}

struct QiCutStaticPageCounterContext<'a> {
    nodes: &'a [QiCutOpenFilmNode],
    node_styles: &'a [Vec<(String, String)>],
    rules: &'a [super::QiCutCssRule],
}

pub(super) fn qicut_static_page_counter_snapshots(
    nodes: &[QiCutOpenFilmNode],
    node_styles: &[Vec<(String, String)>],
    rules: &[super::QiCutCssRule],
    diagnostics: &mut Vec<QiCutDiagnostic>,
) -> QiCutStaticPageCounterSnapshots {
    let mut snapshots = QiCutStaticPageCounterSnapshots {
        before: vec![BTreeMap::new(); nodes.len()],
        after: vec![BTreeMap::new(); nodes.len()],
        before_quote_depth: vec![0; nodes.len()],
        after_quote_depth: vec![0; nodes.len()],
    };
    if nodes.is_empty() {
        return snapshots;
    }

    let mut depths = vec![0_usize; nodes.len()];
    for (node_index, node) in nodes.iter().enumerate() {
        depths[node_index] = node
            .parent
            .filter(|parent_index| *parent_index < node_index)
            .map_or(0, |parent_index| depths[parent_index].saturating_add(1));
    }

    let has_pseudo_content_rules = rules.iter().any(|rule| {
        rule.parsed_selector.pseudo_element().is_some()
            && rule
                .declarations
                .iter()
                .any(|(property, _)| property == "content")
    });
    let mut open_nodes = Vec::new();
    let counter_context = QiCutStaticPageCounterContext {
        nodes,
        node_styles,
        rules,
    };
    let mut rendered_nodes = Vec::<bool>::with_capacity(nodes.len());
    for (node_index, node) in nodes.iter().enumerate() {
        let node_declarations = node_styles.get(node_index).map_or(&[][..], Vec::as_slice);
        let parent_is_rendered = node
            .parent
            .and_then(|parent_index| rendered_nodes.get(parent_index))
            .copied()
            .unwrap_or(true);
        rendered_nodes.push(
            parent_is_rendered
                && !super::qicut_page_css_value(node_declarations, "display")
                    .is_some_and(|value| value.eq_ignore_ascii_case("none")),
        );
    }
    let reversed_counter_initials =
        qicut_static_page_counter_initials(&counter_context, &rendered_nodes, diagnostics);
    let mut scopes = Vec::<QiCutStaticPageCounterScope>::new();
    let mut quote_depth = 0_i32;
    for (node_index, node) in nodes.iter().enumerate() {
        let depth = depths[node_index];
        while open_nodes.len() > depth {
            let Some(closed_node) = open_nodes.pop() else {
                break;
            };
            snapshots.after_quote_depth[closed_node] = quote_depth;
            snapshots.after[closed_node] = if has_pseudo_content_rules
                && rendered_nodes.get(closed_node).copied().unwrap_or(false)
            {
                let (counter_snapshot, next_quote_depth) =
                    qicut_static_page_pseudo_counter_snapshot(
                        &counter_context,
                        closed_node,
                        QiCutCssPseudoElement::After,
                        &mut scopes,
                        &reversed_counter_initials,
                        quote_depth,
                        diagnostics,
                    );
                quote_depth = next_quote_depth;
                counter_snapshot
            } else {
                qicut_static_page_counter_snapshot(&scopes)
            };
            scopes.pop();
        }

        // An invalid parent chain should not leak counters into the current branch.
        while open_nodes.len() < depth {
            open_nodes.clear();
            scopes.clear();
        }

        let node_declarations = node_styles.get(node_index).map_or(&[][..], Vec::as_slice);
        let is_rendered = rendered_nodes[node_index];
        let declarations = if is_rendered {
            node_declarations
        } else {
            &[][..]
        };
        let mut own_scope = BTreeMap::new();
        if let Some(value) = super::qicut_page_css_value(declarations, "counter-reset") {
            match qicut_static_page_counter_directives(value, "counter-reset") {
                Ok(directives) => {
                    for directive in directives {
                        let active_counter_count = scopes
                            .iter()
                            .map(BTreeMap::len)
                            .sum::<usize>()
                            .saturating_add(own_scope.len());
                        if active_counter_count >= QICUT_STATIC_PAGE_COUNTER_NAME_LIMIT
                            && !own_scope.contains_key(&directive.name)
                        {
                            qicut_static_page_counter_warning(
                                diagnostics,
                                node,
                                "counter-reset",
                                "the active page counter scopes exceed the 256-counter limit",
                            );
                            break;
                        }
                        let default_initial = if directive.reversed {
                            reversed_counter_initials.element[node_index]
                                .get(&directive.name)
                                .copied()
                                .unwrap_or(0)
                        } else {
                            0
                        };
                        own_scope.insert(
                            directive.name,
                            QiCutStaticPageCounter {
                                value: directive.value.unwrap_or(default_initial),
                            },
                        );
                    }
                }
                Err(message) => {
                    qicut_static_page_counter_warning(diagnostics, node, "counter-reset", &message);
                }
            }
        }
        scopes.push(own_scope);
        open_nodes.push(node_index);

        if let Some(value) = super::qicut_page_css_value(declarations, "counter-set") {
            match qicut_static_page_counter_directives(value, "counter-set") {
                Ok(directives) => {
                    for directive in directives {
                        qicut_static_page_counter_set(
                            &mut scopes,
                            directive.name,
                            directive.value.unwrap_or(0),
                            diagnostics,
                            node,
                        );
                    }
                }
                Err(message) => {
                    qicut_static_page_counter_warning(diagnostics, node, "counter-set", &message);
                }
            }
        }

        if let Some(value) = super::qicut_page_css_value(declarations, "counter-increment") {
            match qicut_static_page_counter_directives(value, "counter-increment") {
                Ok(directives) => {
                    for directive in directives {
                        qicut_static_page_counter_increment(
                            &mut scopes,
                            directive.name,
                            directive.value,
                            diagnostics,
                            node,
                        );
                    }
                }
                Err(message) => {
                    qicut_static_page_counter_warning(
                        diagnostics,
                        node,
                        "counter-increment",
                        &message,
                    );
                }
            }
        }
        snapshots.before_quote_depth[node_index] = quote_depth;
        snapshots.before[node_index] = if has_pseudo_content_rules && is_rendered {
            let (counter_snapshot, next_quote_depth) = qicut_static_page_pseudo_counter_snapshot(
                &counter_context,
                node_index,
                QiCutCssPseudoElement::Before,
                &mut scopes,
                &reversed_counter_initials,
                quote_depth,
                diagnostics,
            );
            quote_depth = next_quote_depth;
            counter_snapshot
        } else {
            qicut_static_page_counter_snapshot(&scopes)
        };
    }

    while let Some(closed_node) = open_nodes.pop() {
        snapshots.after_quote_depth[closed_node] = quote_depth;
        snapshots.after[closed_node] = if has_pseudo_content_rules
            && rendered_nodes.get(closed_node).copied().unwrap_or(false)
        {
            let (counter_snapshot, next_quote_depth) = qicut_static_page_pseudo_counter_snapshot(
                &counter_context,
                closed_node,
                QiCutCssPseudoElement::After,
                &mut scopes,
                &reversed_counter_initials,
                quote_depth,
                diagnostics,
            );
            quote_depth = next_quote_depth;
            counter_snapshot
        } else {
            qicut_static_page_counter_snapshot(&scopes)
        };
        scopes.pop();
    }
    snapshots
}

fn qicut_static_page_counter_initials(
    context: &QiCutStaticPageCounterContext<'_>,
    rendered_nodes: &[bool],
    diagnostics: &mut Vec<QiCutDiagnostic>,
) -> QiCutStaticPageCounterInitials {
    let node_count = context.nodes.len();
    let mut initials = QiCutStaticPageCounterInitials {
        element: (0..node_count).map(|_| BTreeMap::new()).collect(),
        before: (0..node_count).map(|_| BTreeMap::new()).collect(),
        after: (0..node_count).map(|_| BTreeMap::new()).collect(),
    };
    if node_count == 0 {
        return initials;
    }
    let has_implicit_reversed_counter_reset = context.node_styles.iter().any(|declarations| {
        super::qicut_page_css_value(declarations, "counter-reset").is_some_and(|value| {
            qicut_static_page_counter_directives(value, "counter-reset").is_ok_and(|directives| {
                directives
                    .iter()
                    .any(|directive| directive.reversed && directive.value.is_none())
            })
        })
    }) || context.rules.iter().any(|rule| {
        rule.parsed_selector.pseudo_element().is_some()
            && rule.declarations.iter().any(|(property, value)| {
                property == "counter-reset"
                    && qicut_static_page_counter_directives(value, "counter-reset").is_ok_and(
                        |directives| {
                            directives
                                .iter()
                                .any(|directive| directive.reversed && directive.value.is_none())
                        },
                    )
            })
    });
    if !has_implicit_reversed_counter_reset {
        return initials;
    }
    let has_pseudo_counter_directives = context.rules.iter().any(|rule| {
        rule.parsed_selector.pseudo_element().is_some()
            && rule.declarations.iter().any(|(property, _)| {
                matches!(property.as_str(), "counter-reset" | "counter-increment")
            })
    });

    let mut element = Vec::with_capacity(node_count);
    let mut before = Vec::with_capacity(node_count);
    let mut after = Vec::with_capacity(node_count);
    for node_index in 0..node_count {
        let element_declarations = if rendered_nodes.get(node_index).copied().unwrap_or(false) {
            context
                .node_styles
                .get(node_index)
                .map_or(&[][..], Vec::as_slice)
        } else {
            &[][..]
        };
        element.push(qicut_static_page_counter_declarations(element_declarations));
        if has_pseudo_counter_directives {
            before.push(qicut_static_page_pseudo_counter_declarations(
                context,
                node_index,
                QiCutCssPseudoElement::Before,
                rendered_nodes.get(node_index).copied().unwrap_or(false),
            ));
            after.push(qicut_static_page_pseudo_counter_declarations(
                context,
                node_index,
                QiCutCssPseudoElement::After,
                rendered_nodes.get(node_index).copied().unwrap_or(false),
            ));
        } else {
            before.push(QiCutStaticPageCounterDeclarations::default());
            after.push(QiCutStaticPageCounterDeclarations::default());
        }
    }

    let mut virtual_nodes = Vec::<QiCutStaticPageCounterVirtualNode>::new();
    let mut virtual_children = Vec::<Vec<usize>>::new();
    let mut depths = vec![0_usize; node_count];
    for (node_index, node) in context.nodes.iter().enumerate() {
        depths[node_index] = node
            .parent
            .filter(|parent_index| *parent_index < node_index)
            .map_or(0, |parent_index| depths[parent_index].saturating_add(1));
    }
    let mut open_nodes = Vec::<Option<usize>>::new();
    for (node_index, _) in context.nodes.iter().enumerate() {
        let depth = depths[node_index];
        while open_nodes.len() > depth {
            if let Some(element_virtual_index) = open_nodes.pop().flatten() {
                let source_index = virtual_nodes[element_virtual_index].source_index;
                if !after[source_index].resets.is_empty()
                    || !after[source_index].increments.is_empty()
                {
                    qicut_static_page_counter_virtual_node_add(
                        &mut virtual_nodes,
                        &mut virtual_children,
                        Some(element_virtual_index),
                        QiCutStaticPageCounterVirtualKind::After,
                        source_index,
                    );
                }
            }
        }
        if open_nodes.len() < depth {
            open_nodes.clear();
        }
        if !rendered_nodes.get(node_index).copied().unwrap_or(false) {
            open_nodes.push(None);
            continue;
        }
        let parent_virtual_index = open_nodes.iter().rev().find_map(|entry| *entry);
        let element_virtual_index = qicut_static_page_counter_virtual_node_add(
            &mut virtual_nodes,
            &mut virtual_children,
            parent_virtual_index,
            QiCutStaticPageCounterVirtualKind::Element,
            node_index,
        );
        open_nodes.push(Some(element_virtual_index));
        if !before[node_index].resets.is_empty() || !before[node_index].increments.is_empty() {
            qicut_static_page_counter_virtual_node_add(
                &mut virtual_nodes,
                &mut virtual_children,
                Some(element_virtual_index),
                QiCutStaticPageCounterVirtualKind::Before,
                node_index,
            );
        }
    }
    while let Some(element_virtual_index) = open_nodes.pop().flatten() {
        let source_index = virtual_nodes[element_virtual_index].source_index;
        if !after[source_index].resets.is_empty() || !after[source_index].increments.is_empty() {
            qicut_static_page_counter_virtual_node_add(
                &mut virtual_nodes,
                &mut virtual_children,
                Some(element_virtual_index),
                QiCutStaticPageCounterVirtualKind::After,
                source_index,
            );
        }
    }

    let mut reversed_names = std::collections::BTreeSet::<String>::new();
    for declarations in &element {
        reversed_names.extend(declarations.implicit_reversed_resets.iter().cloned());
    }
    for declarations in before.iter().chain(&after) {
        reversed_names.extend(declarations.implicit_reversed_resets.iter().cloned());
    }

    let scan_cost = virtual_nodes.len().saturating_mul(3).max(1);
    let mut scan_budget = QICUT_STATIC_PAGE_REVERSED_COUNTER_SCAN_BUDGET;
    let mut exceeded_names = std::collections::BTreeSet::<String>::new();
    for name in reversed_names {
        if scan_budget < scan_cost {
            exceeded_names.insert(name);
            continue;
        }
        scan_budget -= scan_cost;
        let mut subtree_increments = vec![0_usize; virtual_nodes.len()];
        let mut following_increments = vec![0_usize; virtual_nodes.len()];
        let mut sibling_suffix_increments = vec![0_usize; virtual_nodes.len()];
        let mut root_suffix_increments = 0_usize;
        for virtual_index in (0..virtual_nodes.len()).rev() {
            let declarations = qicut_static_page_counter_virtual_declarations(
                &virtual_nodes[virtual_index],
                &element,
                &before,
                &after,
            );
            let mut increment_count = declarations
                .increments
                .get(&name)
                .copied()
                .unwrap_or_default();
            for child_index in &virtual_children[virtual_index] {
                let child_declarations = qicut_static_page_counter_virtual_declarations(
                    &virtual_nodes[*child_index],
                    &element,
                    &before,
                    &after,
                );
                if !child_declarations.resets.contains(&name) {
                    increment_count =
                        increment_count.saturating_add(subtree_increments[*child_index]);
                }
            }
            subtree_increments[virtual_index] = increment_count;

            let following_count = virtual_nodes[virtual_index]
                .parent
                .map_or(root_suffix_increments, |parent_index| {
                    sibling_suffix_increments[parent_index]
                });
            following_increments[virtual_index] = following_count;
            if !declarations.resets.contains(&name) {
                if let Some(parent_index) = virtual_nodes[virtual_index].parent {
                    sibling_suffix_increments[parent_index] =
                        sibling_suffix_increments[parent_index].saturating_add(increment_count);
                } else {
                    root_suffix_increments = root_suffix_increments.saturating_add(increment_count);
                }
            }
        }

        for (virtual_index, virtual_node) in virtual_nodes.iter().enumerate() {
            let declarations = qicut_static_page_counter_virtual_declarations(
                virtual_node,
                &element,
                &before,
                &after,
            );
            if !declarations.reversed_resets.contains(&name) {
                continue;
            }
            let count = subtree_increments[virtual_index]
                .saturating_add(following_increments[virtual_index])
                .saturating_add(1)
                .min(i64::MAX as usize) as i64;
            let target = match virtual_node.kind {
                QiCutStaticPageCounterVirtualKind::Element => {
                    &mut initials.element[virtual_node.source_index]
                }
                QiCutStaticPageCounterVirtualKind::Before => {
                    &mut initials.before[virtual_node.source_index]
                }
                QiCutStaticPageCounterVirtualKind::After => {
                    &mut initials.after[virtual_node.source_index]
                }
            };
            target.insert(name.clone(), count);
        }
    }
    for (node_index, declarations) in element.iter().enumerate() {
        let has_exceeded_reset = declarations
            .implicit_reversed_resets
            .iter()
            .any(|name| exceeded_names.contains(name))
            || before[node_index]
                .implicit_reversed_resets
                .iter()
                .any(|name| exceeded_names.contains(name))
            || after[node_index]
                .implicit_reversed_resets
                .iter()
                .any(|name| exceeded_names.contains(name));
        if has_exceeded_reset {
            qicut_static_page_counter_warning(
                diagnostics,
                &context.nodes[node_index],
                "counter-reset",
                "the reversed-counter scope scan budget was exceeded; its implicit initial value is treated as zero",
            );
        }
    }
    initials
}

fn qicut_static_page_counter_virtual_node_add(
    virtual_nodes: &mut Vec<QiCutStaticPageCounterVirtualNode>,
    virtual_children: &mut Vec<Vec<usize>>,
    parent_virtual_index: Option<usize>,
    kind: QiCutStaticPageCounterVirtualKind,
    source_index: usize,
) -> usize {
    let virtual_index = virtual_nodes.len();
    virtual_nodes.push(QiCutStaticPageCounterVirtualNode {
        source_index,
        kind,
        parent: parent_virtual_index,
    });
    virtual_children.push(Vec::new());
    if let Some(parent_virtual_index) = parent_virtual_index {
        virtual_children[parent_virtual_index].push(virtual_index);
    }
    virtual_index
}

fn qicut_static_page_counter_virtual_declarations<'a>(
    virtual_node: &QiCutStaticPageCounterVirtualNode,
    element: &'a [QiCutStaticPageCounterDeclarations],
    before: &'a [QiCutStaticPageCounterDeclarations],
    after: &'a [QiCutStaticPageCounterDeclarations],
) -> &'a QiCutStaticPageCounterDeclarations {
    match virtual_node.kind {
        QiCutStaticPageCounterVirtualKind::Element => &element[virtual_node.source_index],
        QiCutStaticPageCounterVirtualKind::Before => &before[virtual_node.source_index],
        QiCutStaticPageCounterVirtualKind::After => &after[virtual_node.source_index],
    }
}

fn qicut_static_page_counter_declarations(
    declarations: &[(String, String)],
) -> QiCutStaticPageCounterDeclarations {
    let mut result = QiCutStaticPageCounterDeclarations::default();
    if let Some(value) = super::qicut_page_css_value(declarations, "counter-reset")
        && let Ok(directives) = qicut_static_page_counter_directives(value, "counter-reset")
    {
        for directive in directives {
            result.resets.insert(directive.name.clone());
            if directive.reversed {
                result.reversed_resets.insert(directive.name.clone());
                if directive.value.is_none() {
                    result.implicit_reversed_resets.insert(directive.name);
                }
            }
        }
    }
    if let Some(value) = super::qicut_page_css_value(declarations, "counter-increment")
        && let Ok(directives) = qicut_static_page_counter_directives(value, "counter-increment")
    {
        for directive in directives {
            let count = result.increments.entry(directive.name).or_default();
            *count = count.saturating_add(1);
        }
    }
    result
}

fn qicut_static_page_pseudo_counter_declarations(
    context: &QiCutStaticPageCounterContext<'_>,
    node_index: usize,
    pseudo_element: QiCutCssPseudoElement,
    node_is_rendered: bool,
) -> QiCutStaticPageCounterDeclarations {
    if !node_is_rendered {
        return QiCutStaticPageCounterDeclarations::default();
    }
    let declarations = super::qicut_css_page_pseudo_declarations(
        node_index,
        pseudo_element,
        context.node_styles,
        context.rules,
    );
    if declarations.is_empty()
        || super::qicut_page_css_value(&declarations, "display")
            .is_some_and(|value| value.eq_ignore_ascii_case("none"))
        || super::qicut_page_css_value(&declarations, "content").is_none_or(|value| {
            value.eq_ignore_ascii_case("none") || value.eq_ignore_ascii_case("normal")
        })
    {
        return QiCutStaticPageCounterDeclarations::default();
    }
    qicut_static_page_counter_declarations(&declarations)
}

fn qicut_static_page_pseudo_counter_snapshot(
    context: &QiCutStaticPageCounterContext<'_>,
    node_index: usize,
    pseudo_element: QiCutCssPseudoElement,
    scopes: &mut Vec<QiCutStaticPageCounterScope>,
    counter_initials: &QiCutStaticPageCounterInitials,
    quote_depth: i32,
    diagnostics: &mut Vec<QiCutDiagnostic>,
) -> (QiCutStaticPageCounterValues, i32) {
    let Some(node) = context.nodes.get(node_index) else {
        return (qicut_static_page_counter_snapshot(scopes), quote_depth);
    };
    let declarations = super::qicut_css_page_pseudo_declarations(
        node_index,
        pseudo_element,
        context.node_styles,
        context.rules,
    );
    if declarations.is_empty()
        || super::qicut_page_css_value(&declarations, "display")
            .is_some_and(|value| value.eq_ignore_ascii_case("none"))
        || super::qicut_page_css_value(&declarations, "content").is_none_or(|value| {
            value.eq_ignore_ascii_case("none") || value.eq_ignore_ascii_case("normal")
        })
    {
        return (qicut_static_page_counter_snapshot(scopes), quote_depth);
    }

    scopes.push(BTreeMap::new());
    if let Some(value) = super::qicut_page_css_value(&declarations, "counter-reset") {
        match qicut_static_page_counter_directives(value, "counter-reset") {
            Ok(directives) => {
                for directive in directives {
                    let active_counter_count = scopes.iter().map(BTreeMap::len).sum::<usize>();
                    if active_counter_count >= QICUT_STATIC_PAGE_COUNTER_NAME_LIMIT
                        && scopes
                            .last()
                            .is_none_or(|scope| !scope.contains_key(&directive.name))
                    {
                        qicut_static_page_counter_warning(
                            diagnostics,
                            node,
                            "counter-reset",
                            "the active page counter scopes exceed the 256-counter limit",
                        );
                        break;
                    }
                    let initial_values = match pseudo_element {
                        QiCutCssPseudoElement::Before => &counter_initials.before[node_index],
                        QiCutCssPseudoElement::After => &counter_initials.after[node_index],
                    };
                    let default_initial = if directive.reversed {
                        initial_values.get(&directive.name).copied().unwrap_or(0)
                    } else {
                        0
                    };
                    if let Some(scope) = scopes.last_mut() {
                        scope.insert(
                            directive.name,
                            QiCutStaticPageCounter {
                                value: directive.value.unwrap_or(default_initial),
                            },
                        );
                    }
                }
            }
            Err(message) => {
                qicut_static_page_counter_warning(diagnostics, node, "counter-reset", &message)
            }
        }
    }
    if let Some(value) = super::qicut_page_css_value(&declarations, "counter-set") {
        match qicut_static_page_counter_directives(value, "counter-set") {
            Ok(directives) => {
                for directive in directives {
                    qicut_static_page_counter_set(
                        scopes,
                        directive.name,
                        directive.value.unwrap_or(0),
                        diagnostics,
                        node,
                    );
                }
            }
            Err(message) => {
                qicut_static_page_counter_warning(diagnostics, node, "counter-set", &message)
            }
        }
    }
    if let Some(value) = super::qicut_page_css_value(&declarations, "counter-increment") {
        match qicut_static_page_counter_directives(value, "counter-increment") {
            Ok(directives) => {
                for directive in directives {
                    qicut_static_page_counter_increment(
                        scopes,
                        directive.name,
                        directive.value,
                        diagnostics,
                        node,
                    );
                }
            }
            Err(message) => {
                qicut_static_page_counter_warning(diagnostics, node, "counter-increment", &message)
            }
        }
    }
    let snapshot = qicut_static_page_counter_snapshot(scopes);
    let next_quote_depth = super::qicut_page_css_value(&declarations, "content")
        .and_then(|content| {
            qicut_parse_static_page_generated_content(
                content,
                &node.element.attrs,
                &snapshot,
                quote_depth,
                super::qicut_page_css_value(&declarations, "quotes"),
                qicut_static_page_quote_language(context.nodes, node_index).as_deref(),
            )
            .ok()
            .flatten()
            .map(|(_, next_quote_depth)| next_quote_depth)
        })
        .unwrap_or(quote_depth);
    scopes.pop();
    (snapshot, next_quote_depth)
}

pub(super) fn qicut_parse_static_page_generated_content(
    value: &str,
    attributes: &std::collections::HashMap<String, String>,
    counters: &QiCutStaticPageCounterValues,
    quote_depth: i32,
    quotes_value: Option<&str>,
    language: Option<&str>,
) -> Result<Option<(QiCutStaticPageGeneratedContent, i32)>, String> {
    let value = value.trim();
    if value.eq_ignore_ascii_case("none") || value.eq_ignore_ascii_case("normal") {
        return Ok(None);
    }
    if let Some(source) = super::qicut_parse_static_css_url(value)? {
        return Ok(Some((
            QiCutStaticPageGeneratedContent::Image(source),
            quote_depth,
        )));
    }

    let mut content = String::new();
    let mut cursor = 0;
    let mut quote_depth = quote_depth;
    let mut quote_pairs = None;
    while cursor < value.len() {
        while cursor < value.len() && value.as_bytes()[cursor].is_ascii_whitespace() {
            cursor += 1;
        }
        if cursor >= value.len() {
            break;
        }
        match value.as_bytes()[cursor] {
            b'\'' | b'"' => {
                let (text, next_cursor) = qicut_static_page_read_css_string(value, cursor)?;
                content.push_str(&text);
                cursor = next_cursor;
            }
            byte if byte.is_ascii_alphabetic() || matches!(byte, b'_' | b'-') => {
                let mut name_end = cursor;
                while name_end < value.len()
                    && (value.as_bytes()[name_end].is_ascii_alphanumeric()
                        || matches!(value.as_bytes()[name_end], b'_' | b'-'))
                {
                    name_end += 1;
                }
                if value.as_bytes().get(name_end) != Some(&b'(') {
                    let keyword = value[cursor..name_end].to_ascii_lowercase();
                    match keyword.as_str() {
                        "open-quote" | "close-quote" | "no-open-quote" | "no-close-quote" => {
                            if matches!(keyword.as_str(), "open-quote" | "no-open-quote")
                                && quote_depth >= QICUT_STATIC_PAGE_QUOTE_DEPTH_LIMIT
                            {
                                return Err(
                                    "generated quote depth exceeds the 4096-level limit".to_owned()
                                );
                            }
                            if quote_pairs.is_none() {
                                quote_pairs =
                                    Some(qicut_static_page_quote_pairs(quotes_value, language)?);
                            }
                            let pairs = quote_pairs
                                .as_ref()
                                .ok_or_else(|| "CSS quote pair resolution failed".to_owned())?;
                            match keyword.as_str() {
                                "open-quote" => {
                                    if let Some((open, _)) =
                                        qicut_static_page_quote_pair_at(pairs, quote_depth)
                                    {
                                        content.push_str(open);
                                    }
                                    quote_depth += 1;
                                }
                                "close-quote" => {
                                    quote_depth = quote_depth.saturating_sub(1);
                                    if let Some((_, close)) =
                                        qicut_static_page_quote_pair_at(pairs, quote_depth)
                                    {
                                        content.push_str(close);
                                    }
                                }
                                "no-open-quote" => {
                                    quote_depth += 1;
                                }
                                "no-close-quote" => {
                                    quote_depth = quote_depth.saturating_sub(1);
                                }
                                _ => unreachable!(),
                            }
                            cursor = name_end;
                            continue;
                        }
                        _ => {
                            return Err(
                                "only quoted strings, attr(name), counter(), counters(), CSS quote keywords, and one local url() image are supported as static page content".to_owned(),
                            );
                        }
                    }
                }
                let (name, body, next_cursor) = qicut_static_page_read_css_function(value, cursor)?;
                match name.to_ascii_lowercase().as_str() {
                    "attr" => {
                        let attribute_name = body.trim();
                        if attribute_name.is_empty()
                            || !attribute_name.bytes().all(|byte| {
                                byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b':')
                            })
                        {
                            return Err("only a static attr(name) form is supported".to_owned());
                        }
                        if let Some(attribute) = attributes.get(attribute_name) {
                            content.push_str(attribute);
                        }
                    }
                    "counter" => {
                        content.push_str(&qicut_static_page_counter_function(body, counters)?)
                    }
                    "counters" => {
                        content.push_str(&qicut_static_page_counters_function(body, counters)?)
                    }
                    "url" => {
                        return Err(
                            "a local url() image cannot be combined with generated text".to_owned()
                        );
                    }
                    _ => {
                        return Err(
                            "only quoted strings, attr(name), counter(), counters(), CSS quote keywords, and one local url() image are supported as static page content"
                                .to_owned(),
                        );
                    }
                }
                cursor = next_cursor;
            }
            _ => {
                return Err(
                    "unquoted identifiers and non-counter CSS functions are not supported in static page content"
                        .to_owned(),
                );
            }
        }
        if content.len() > 16_384 {
            return Err("generated text exceeds the 16384-byte native text-layer limit".to_owned());
        }
    }
    Ok(Some((
        QiCutStaticPageGeneratedContent::Text(content),
        quote_depth,
    )))
}

fn qicut_static_page_quote_pairs(
    value: Option<&str>,
    language: Option<&str>,
) -> Result<Vec<(String, String)>, String> {
    let Some(value) = value.map(str::trim) else {
        return Ok(qicut_static_page_default_quote_pairs(language));
    };
    if value.eq_ignore_ascii_case("none") {
        return Ok(Vec::new());
    }
    if matches!(
        value.to_ascii_lowercase().as_str(),
        "auto" | "initial" | "unset" | "revert" | "revert-layer" | "inherit"
    ) {
        return Ok(qicut_static_page_default_quote_pairs(language));
    }
    let mut strings = Vec::new();
    let mut cursor = 0;
    while cursor < value.len() {
        while cursor < value.len() && value.as_bytes()[cursor].is_ascii_whitespace() {
            cursor += 1;
        }
        if cursor == value.len() {
            break;
        }
        let (string, next_cursor) = qicut_static_page_read_css_string(value, cursor)?;
        strings.push(string);
        cursor = next_cursor;
        if strings.len() > 32 {
            return Err("CSS quotes supports at most 16 open/close pairs".to_owned());
        }
    }
    if strings.is_empty() || strings.len() % 2 != 0 {
        return Err("CSS quotes requires one or more quoted open/close pairs".to_owned());
    }
    Ok(strings
        .chunks(2)
        .map(|pair| (pair[0].clone(), pair[1].clone()))
        .collect())
}

fn qicut_static_page_default_quote_pairs(language: Option<&str>) -> Vec<(String, String)> {
    let language = language.unwrap_or_default().to_ascii_lowercase();
    let pairs = if language.starts_with("fr") {
        [("«\u{202f}", "\u{202f}»"), ("‹\u{202f}", "\u{202f}›")]
    } else if language.starts_with("de") {
        [("„", "“"), ("‚", "‘")]
    } else if language.starts_with("ja") {
        [("「", "」"), ("『", "』")]
    } else {
        [("“", "”"), ("‘", "’")]
    };
    pairs
        .into_iter()
        .map(|(open, close)| (open.to_owned(), close.to_owned()))
        .collect()
}

pub(super) fn qicut_static_page_quote_language(
    nodes: &[QiCutOpenFilmNode],
    node_index: usize,
) -> Option<String> {
    let mut cursor = Some(node_index);
    let mut visited = 0_usize;
    while let Some(index) = cursor.filter(|index| *index < nodes.len()) {
        let node = &nodes[index];
        if let Some(language) = node
            .element
            .attrs
            .get("lang")
            .or_else(|| node.element.attrs.get("xml:lang"))
        {
            return Some(language.trim().to_owned());
        }
        cursor = node.parent;
        visited += 1;
        if visited > nodes.len() {
            return None;
        }
    }
    None
}

fn qicut_static_page_quote_pair_at(pairs: &[(String, String)], depth: i32) -> Option<(&str, &str)> {
    let pair_index = usize::try_from(depth)
        .unwrap_or_default()
        .min(pairs.len().saturating_sub(1));
    pairs
        .get(pair_index)
        .map(|(open, close)| (open.as_str(), close.as_str()))
}

fn qicut_static_page_counter_directives(
    value: &str,
    property: &str,
) -> Result<Vec<QiCutStaticPageCounterDirective>, String> {
    let tokens = super::qicut_css_whitespace_tokens(value);
    if tokens.len() == 1 && tokens[0].eq_ignore_ascii_case("none") {
        return Ok(Vec::new());
    }
    if tokens.is_empty() {
        return Err("counter directive list is empty".to_owned());
    }
    if tokens.len() > QICUT_STATIC_PAGE_COUNTER_DIRECTIVES_PER_RULE_LIMIT * 2 {
        return Err(format!(
            "counter directive list exceeds the {}-entry limit",
            QICUT_STATIC_PAGE_COUNTER_DIRECTIVES_PER_RULE_LIMIT
        ));
    }

    let mut directives = Vec::new();
    let mut cursor = 0;
    while cursor < tokens.len() {
        let token = tokens[cursor].trim();
        let (name, reversed) = if property == "counter-reset" {
            match qicut_static_page_reversed_counter_name(token) {
                Some(name) if qicut_static_page_counter_name_is_valid(name) => (name, true),
                Some(_) => {
                    return Err(
                        "reversed() requires one simple static CSS counter identifier".to_owned(),
                    );
                }
                None => (token, false),
            }
        } else if token.to_ascii_lowercase().starts_with("reversed(") {
            return Err(format!("reversed() is only valid in {property}"));
        } else {
            (token, false)
        };
        if !qicut_static_page_counter_name_is_valid(name) {
            return Err(format!(
                "{property} requires simple static CSS counter identifiers"
            ));
        }
        cursor += 1;
        let explicit_value = if cursor < tokens.len() {
            if let Ok(value) = tokens[cursor].parse::<i64>() {
                cursor += 1;
                Some(value)
            } else {
                None
            }
        } else {
            None
        };
        let value = explicit_value.or_else(|| {
            if property == "counter-increment" || reversed {
                None
            } else {
                Some(0)
            }
        });
        directives.push(QiCutStaticPageCounterDirective {
            name: name.to_owned(),
            value,
            reversed,
        });
    }
    if directives.len() > QICUT_STATIC_PAGE_COUNTER_DIRECTIVES_PER_RULE_LIMIT {
        return Err(format!(
            "counter directive list exceeds the {}-entry limit",
            QICUT_STATIC_PAGE_COUNTER_DIRECTIVES_PER_RULE_LIMIT
        ));
    }
    Ok(directives)
}

fn qicut_static_page_reversed_counter_name(token: &str) -> Option<&str> {
    if token.len() < 10
        || !token
            .get(..9)
            .is_some_and(|prefix| prefix.eq_ignore_ascii_case("reversed("))
        || !token.ends_with(')')
    {
        return None;
    }
    token.get(9..token.len() - 1)
}

fn qicut_static_page_counter_name_is_valid(name: &str) -> bool {
    !name.is_empty()
        && !matches!(
            name.to_ascii_lowercase().as_str(),
            "none" | "inherit" | "initial" | "unset" | "revert" | "revert-layer"
        )
        && name.bytes().enumerate().all(|(index, byte)| {
            if index == 0 {
                byte.is_ascii_alphabetic() || matches!(byte, b'_' | b'-')
            } else {
                byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-')
            }
        })
}

fn qicut_static_page_counter_snapshot(
    scopes: &[QiCutStaticPageCounterScope],
) -> QiCutStaticPageCounterValues {
    let mut snapshot = BTreeMap::<String, Vec<i64>>::new();
    for scope in scopes {
        for (name, counter) in scope {
            snapshot
                .entry(name.clone())
                .or_default()
                .push(counter.value);
        }
    }
    snapshot
}

fn qicut_static_page_counter_set(
    scopes: &mut [QiCutStaticPageCounterScope],
    name: String,
    value: i64,
    diagnostics: &mut Vec<QiCutDiagnostic>,
    node: &QiCutOpenFilmNode,
) {
    if let Some(scope) = scopes
        .iter_mut()
        .rev()
        .find(|scope| scope.contains_key(&name))
    {
        if let Some(counter) = scope.get_mut(&name) {
            counter.value = value;
        }
        return;
    }
    let active_names = scopes
        .iter()
        .flat_map(|scope| scope.keys())
        .collect::<std::collections::BTreeSet<_>>();
    if active_names.len() >= QICUT_STATIC_PAGE_COUNTER_NAME_LIMIT {
        qicut_static_page_counter_warning(
            diagnostics,
            node,
            "counter-set",
            "the active CSS counter set exceeds the 256-name limit",
        );
        return;
    }
    if let Some(scope) = scopes.last_mut() {
        scope.insert(name, QiCutStaticPageCounter { value });
    }
}

fn qicut_static_page_counter_increment(
    scopes: &mut [QiCutStaticPageCounterScope],
    name: String,
    amount: Option<i64>,
    diagnostics: &mut Vec<QiCutDiagnostic>,
    node: &QiCutOpenFilmNode,
) {
    if let Some(scope) = scopes
        .iter_mut()
        .rev()
        .find(|scope| scope.contains_key(&name))
    {
        if let Some(counter) = scope.get_mut(&name) {
            counter.value = counter.value.saturating_add(amount.unwrap_or(1));
        }
        return;
    }
    let active_names = scopes
        .iter()
        .flat_map(|scope| scope.keys())
        .collect::<std::collections::BTreeSet<_>>();
    if active_names.len() >= QICUT_STATIC_PAGE_COUNTER_NAME_LIMIT {
        qicut_static_page_counter_warning(
            diagnostics,
            node,
            "counter-increment",
            "the active CSS counter set exceeds the 256-name limit",
        );
        return;
    }
    if let Some(scope) = scopes.last_mut() {
        scope.insert(
            name,
            QiCutStaticPageCounter {
                value: amount.unwrap_or(1),
            },
        );
    }
}

fn qicut_static_page_counter_function(
    body: &str,
    counters: &QiCutStaticPageCounterValues,
) -> Result<String, String> {
    let parts = super::qicut_css_split_top_level(body, ',');
    if !(1..=2).contains(&parts.len()) {
        return Err("counter() needs a counter name and an optional counter style".to_owned());
    }
    let name = parts[0].trim();
    if !qicut_static_page_counter_name_is_valid(name) {
        return Err("counter() needs a simple static counter name".to_owned());
    }
    let style = parts.get(1).map_or("decimal", |style| style.trim());
    let value = counters
        .get(name)
        .and_then(|values| values.last())
        .copied()
        .unwrap_or(0);
    qicut_static_page_format_counter(value, style)
}

fn qicut_static_page_counters_function(
    body: &str,
    counters: &QiCutStaticPageCounterValues,
) -> Result<String, String> {
    let parts = super::qicut_css_split_top_level(body, ',');
    if !(2..=3).contains(&parts.len()) {
        return Err(
            "counters() needs a counter name, separator, and optional counter style".to_owned(),
        );
    }
    let name = parts[0].trim();
    if !qicut_static_page_counter_name_is_valid(name) {
        return Err("counters() needs a simple static counter name".to_owned());
    }
    let separator = qicut_static_page_parse_string_value(parts[1].trim())?;
    let style = parts.get(2).map_or("decimal", |style| style.trim());
    let values = counters.get(name).cloned().unwrap_or_default();
    let mut formatted = Vec::with_capacity(values.len());
    for value in values {
        formatted.push(qicut_static_page_format_counter(value, style)?);
    }
    Ok(formatted.join(&separator))
}

fn qicut_static_page_format_counter(value: i64, style: &str) -> Result<String, String> {
    let style = style.trim().to_ascii_lowercase();
    match style.as_str() {
        "decimal" => Ok(value.to_string()),
        "decimal-leading-zero" if (0..10).contains(&value) => Ok(format!("0{value}")),
        "decimal-leading-zero" => Ok(value.to_string()),
        "lower-alpha" | "lower-latin" => Ok(qicut_static_page_alpha_counter(value, false)),
        "upper-alpha" | "upper-latin" => Ok(qicut_static_page_alpha_counter(value, true)),
        "lower-roman" => Ok(qicut_static_page_roman_counter(value, false)),
        "upper-roman" => Ok(qicut_static_page_roman_counter(value, true)),
        _ => Err(format!(
            "CSS counter style {style:?} is outside the supported decimal, alpha, and Roman styles"
        )),
    }
}

fn qicut_static_page_alpha_counter(value: i64, uppercase: bool) -> String {
    if value <= 0 {
        return value.to_string();
    }
    let first = if uppercase { b'A' } else { b'a' };
    let mut remaining = value;
    let mut output = Vec::new();
    while remaining > 0 {
        remaining -= 1;
        output.push((first + (remaining % 26) as u8) as char);
        remaining /= 26;
    }
    output.iter().rev().collect()
}

fn qicut_static_page_roman_counter(value: i64, uppercase: bool) -> String {
    if !(1..=3999).contains(&value) {
        return value.to_string();
    }
    let numerals = [
        (1000, "M"),
        (900, "CM"),
        (500, "D"),
        (400, "CD"),
        (100, "C"),
        (90, "XC"),
        (50, "L"),
        (40, "XL"),
        (10, "X"),
        (9, "IX"),
        (5, "V"),
        (4, "IV"),
        (1, "I"),
    ];
    let mut remaining = value;
    let mut output = String::new();
    for (amount, numeral) in numerals {
        while remaining >= amount {
            output.push_str(numeral);
            remaining -= amount;
        }
    }
    if uppercase {
        output
    } else {
        output.to_ascii_lowercase()
    }
}

fn qicut_static_page_read_css_function(
    value: &str,
    start: usize,
) -> Result<(&str, &str, usize), String> {
    let bytes = value.as_bytes();
    let mut open = start;
    while open < bytes.len()
        && (bytes[open].is_ascii_alphanumeric() || matches!(bytes[open], b'_' | b'-'))
    {
        open += 1;
    }
    if open == start || bytes.get(open) != Some(&b'(') {
        return Err("static generated content contains an incomplete function".to_owned());
    }
    let name = &value[start..open];
    let body_start = open + 1;
    let mut cursor = body_start;
    let mut depth = 1_u32;
    let mut quote = None;
    let mut escaped = false;
    while cursor < bytes.len() {
        let byte = bytes[cursor];
        if escaped {
            escaped = false;
        } else if byte == b'\\' {
            escaped = true;
        } else if let Some(quote_byte) = quote {
            if byte == quote_byte {
                quote = None;
            }
        } else {
            match byte {
                b'\'' | b'"' => quote = Some(byte),
                b'(' => depth = depth.saturating_add(1),
                b')' => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        return Ok((name, &value[body_start..cursor], cursor + 1));
                    }
                }
                _ => {}
            }
        }
        cursor += 1;
    }
    Err("static generated content contains an unclosed function".to_owned())
}

fn qicut_static_page_read_css_string(value: &str, start: usize) -> Result<(String, usize), String> {
    let quote = *value
        .as_bytes()
        .get(start)
        .filter(|quote| matches!(quote, b'\'' | b'"'))
        .ok_or_else(|| "static generated content has an invalid string".to_owned())?;
    let mut cursor = start + 1;
    let mut output = String::new();
    while cursor < value.len() {
        let character = value[cursor..]
            .chars()
            .next()
            .ok_or_else(|| "static generated content contains invalid UTF-8".to_owned())?;
        cursor += character.len_utf8();
        if character as u32 == u32::from(quote) {
            return Ok((output, cursor));
        }
        if character == '\n' || character == '\r' {
            return Err("CSS generated strings cannot contain an unescaped newline".to_owned());
        }
        if character != '\\' {
            output.push(character);
            continue;
        }
        let Some(escaped) = value[cursor..].chars().next() else {
            continue;
        };
        cursor += escaped.len_utf8();
        if escaped == '\n' || escaped == '\r' {
            continue;
        }
        if escaped.is_ascii_hexdigit() {
            let mut digits = String::from(escaped);
            while digits.len() < 6 {
                let Some(next) = value[cursor..].chars().next() else {
                    break;
                };
                if !next.is_ascii_hexdigit() {
                    break;
                }
                digits.push(next);
                cursor += next.len_utf8();
            }
            if value[cursor..]
                .chars()
                .next()
                .is_some_and(char::is_whitespace)
                && let Some(whitespace) = value[cursor..].chars().next()
            {
                cursor += whitespace.len_utf8();
            }
            let codepoint = u32::from_str_radix(&digits, 16).unwrap_or(0xfffd);
            output.push(char::from_u32(codepoint).unwrap_or('\u{fffd}'));
        } else {
            output.push(escaped);
        }
    }
    Err("CSS generated strings contain an unclosed quote".to_owned())
}

fn qicut_static_page_parse_string_value(value: &str) -> Result<String, String> {
    let value = value.trim();
    if value.len() < 2 {
        return Err("counters() separator must be a quoted static string".to_owned());
    }
    let (separator, next_cursor) = qicut_static_page_read_css_string(value, 0)?;
    if next_cursor != value.len() {
        return Err("counters() separator must be one quoted static string".to_owned());
    }
    Ok(separator)
}

fn qicut_static_page_counter_warning(
    diagnostics: &mut Vec<QiCutDiagnostic>,
    node: &QiCutOpenFilmNode,
    property: &str,
    message: &str,
) {
    super::qicut_css_warning(diagnostics, &node.element, property, message);
}
