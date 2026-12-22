//! Bounded CSS custom-property inheritance and `var()` substitution.

use std::collections::{HashMap, HashSet};

const QICUT_CSS_VARIABLE_MAX_DEPTH: usize = 32;
const QICUT_CSS_VARIABLE_MAX_NAME_BYTES: usize = 128;
const QICUT_CSS_VARIABLE_MAX_VALUE_BYTES: usize = 1 << 20;

pub(super) fn qicut_resolve_css_custom_properties(declarations: &mut [(String, String)]) {
    let mut variables = HashMap::new();
    for (property, value) in declarations.iter() {
        if property.starts_with("--") && property.len() <= QICUT_CSS_VARIABLE_MAX_NAME_BYTES {
            variables.insert(property.clone(), value.clone());
        }
    }

    for (_, value) in declarations.iter_mut() {
        let mut active = HashSet::new();
        if let Ok(resolved) = qicut_css_resolve_value(value, &variables, &mut active, 0)
            && resolved.len() <= QICUT_CSS_VARIABLE_MAX_VALUE_BYTES
        {
            *value = resolved;
        }
    }
}

pub(super) fn qicut_css_value_references_custom_property(value: &str, name: &str) -> bool {
    qicut_css_value_references_custom_property_inner(value, name, 0)
}

fn qicut_css_value_references_custom_property_inner(value: &str, name: &str, depth: usize) -> bool {
    if depth > QICUT_CSS_VARIABLE_MAX_DEPTH {
        return false;
    }
    let mut cursor = 0;
    loop {
        let Ok(Some((_, end, content))) = qicut_css_next_var_function(value, cursor) else {
            return false;
        };
        let Ok((candidate, fallback)) = qicut_css_split_var_arguments(content) else {
            return false;
        };
        let candidate = candidate.trim();
        if super::qicut_openfilm_stylesheets::qicut_decode_css_escapes(candidate)
            .is_ok_and(|decoded| decoded == name)
        {
            return true;
        }
        if fallback.is_some_and(|fallback| {
            qicut_css_value_references_custom_property_inner(fallback, name, depth + 1)
        }) {
            return true;
        }
        cursor = end;
    }
}

fn qicut_css_resolve_value(
    value: &str,
    variables: &HashMap<String, String>,
    active: &mut HashSet<String>,
    depth: usize,
) -> Result<String, String> {
    if depth > QICUT_CSS_VARIABLE_MAX_DEPTH {
        return Err("CSS variable substitution exceeded the nesting limit".to_owned());
    }
    let mut resolved = String::with_capacity(value.len());
    let mut cursor = 0;
    while let Some((start, end, content)) = qicut_css_next_var_function(value, cursor)? {
        resolved.push_str(&value[cursor..start]);
        let substitute = qicut_css_resolve_var_function(content, variables, active, depth + 1)?;
        if resolved
            .len()
            .checked_add(substitute.len())
            .filter(|length| *length <= QICUT_CSS_VARIABLE_MAX_VALUE_BYTES)
            .is_none()
        {
            return Err("CSS variable substitution exceeded the value limit".to_owned());
        }
        resolved.push_str(&substitute);
        cursor = end;
    }
    resolved.push_str(&value[cursor..]);
    if resolved.len() > QICUT_CSS_VARIABLE_MAX_VALUE_BYTES {
        return Err("CSS variable substitution exceeded the value limit".to_owned());
    }
    Ok(resolved)
}

fn qicut_css_resolve_var_function(
    content: &str,
    variables: &HashMap<String, String>,
    active: &mut HashSet<String>,
    depth: usize,
) -> Result<String, String> {
    let (name, fallback) = qicut_css_split_var_arguments(content)?;
    let name = super::qicut_openfilm_stylesheets::qicut_decode_css_escapes(name.trim())?;
    if !qicut_css_variable_name_is_valid(&name) {
        return Err("CSS var() needs a valid custom property name".to_owned());
    }
    if active.contains(&name) {
        return qicut_css_resolve_fallback(fallback, variables, active, depth);
    }
    if let Some(value) = variables.get(&name) {
        active.insert(name.to_owned());
        let resolved = qicut_css_resolve_value(value, variables, active, depth + 1);
        active.remove(&name);
        if let Ok(resolved) = resolved {
            return Ok(resolved);
        }
    }
    qicut_css_resolve_fallback(fallback, variables, active, depth)
}

fn qicut_css_resolve_fallback(
    fallback: Option<&str>,
    variables: &HashMap<String, String>,
    active: &mut HashSet<String>,
    depth: usize,
) -> Result<String, String> {
    let fallback = fallback.ok_or_else(|| {
        "CSS custom property is undefined, cyclic, or contains an invalid substitution".to_owned()
    })?;
    qicut_css_resolve_value(fallback.trim(), variables, active, depth + 1)
}

fn qicut_css_split_var_arguments(content: &str) -> Result<(&str, Option<&str>), String> {
    let mut depth = 0_usize;
    let mut quote = None;
    let mut escaped = false;
    for (index, character) in content.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        if character == '\\' {
            escaped = true;
            continue;
        }
        if let Some(active_quote) = quote {
            if character == active_quote {
                quote = None;
            }
            continue;
        }
        match character {
            '\'' | '"' => quote = Some(character),
            '(' => depth = depth.saturating_add(1),
            ')' => depth = depth.saturating_sub(1),
            ',' if depth == 0 => {
                return Ok((content[..index].trim(), Some(&content[index + 1..])));
            }
            _ => {}
        }
    }
    Ok((content.trim(), None))
}

fn qicut_css_variable_name_is_valid(name: &str) -> bool {
    name.starts_with("--")
        && name.len() > 2
        && name.len() <= QICUT_CSS_VARIABLE_MAX_NAME_BYTES
        && name.chars().skip(2).all(|character| {
            character.is_ascii_alphanumeric()
                || matches!(character, '-' | '_')
                || !character.is_ascii()
        })
}

fn qicut_css_next_var_function(
    value: &str,
    start_at: usize,
) -> Result<Option<(usize, usize, &str)>, String> {
    let bytes = value.as_bytes();
    let mut quote = None;
    let mut cursor = start_at;
    while cursor < bytes.len() {
        let character = value[cursor..]
            .chars()
            .next()
            .ok_or_else(|| "invalid UTF-8 boundary while resolving CSS values".to_owned())?;
        if character == '\\' && quote.is_some() {
            cursor += character.len_utf8();
            if cursor < bytes.len() {
                cursor += value[cursor..]
                    .chars()
                    .next()
                    .map(char::len_utf8)
                    .unwrap_or_default();
            }
            continue;
        }
        if let Some(active_quote) = quote {
            if character == active_quote {
                quote = None;
            }
            cursor += character.len_utf8();
            continue;
        }
        if matches!(character, '\'' | '"') {
            quote = Some(character);
            cursor += character.len_utf8();
            continue;
        }
        if character.is_ascii()
            && value
                .get(cursor..cursor.saturating_add(4))
                .is_some_and(|candidate| candidate.eq_ignore_ascii_case("var("))
        {
            let function_start = cursor;
            let content_start = cursor + 4;
            let mut function_depth = 1_usize;
            let mut inner_quote = None;
            let mut inner_cursor = content_start;
            let mut inner_escaped = false;
            while inner_cursor < bytes.len() {
                let inner_character = value[inner_cursor..].chars().next().ok_or_else(|| {
                    "invalid UTF-8 boundary while resolving a CSS var()".to_owned()
                })?;
                if inner_escaped {
                    inner_escaped = false;
                    inner_cursor += inner_character.len_utf8();
                    continue;
                }
                if inner_character == '\\' {
                    inner_escaped = true;
                    inner_cursor += inner_character.len_utf8();
                    continue;
                }
                if let Some(active_quote) = inner_quote {
                    if inner_character == active_quote {
                        inner_quote = None;
                    }
                    inner_cursor += inner_character.len_utf8();
                    continue;
                }
                match inner_character {
                    '\'' | '"' => inner_quote = Some(inner_character),
                    '(' => function_depth = function_depth.saturating_add(1),
                    ')' => {
                        function_depth -= 1;
                        if function_depth == 0 {
                            return Ok(Some((
                                function_start,
                                inner_cursor + inner_character.len_utf8(),
                                &value[content_start..inner_cursor],
                            )));
                        }
                    }
                    _ => {}
                }
                inner_cursor += inner_character.len_utf8();
            }
            return Err("CSS var() function is missing its closing parenthesis".to_owned());
        }
        cursor += character.len_utf8();
    }
    Ok(None)
}
