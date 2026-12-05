use super::{QiCutOpenFilmElement, QiCutOpenFilmNode};

#[derive(Clone)]
pub(super) struct QiCutCssSelector {
    compounds: Vec<String>,
    combinators: Vec<QiCutCssCombinator>,
    pseudo_element: Option<QiCutCssPseudoElement>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum QiCutCssPseudoElement {
    Before,
    After,
}

impl QiCutCssSelector {
    pub(super) fn pseudo_element(&self) -> Option<QiCutCssPseudoElement> {
        self.pseudo_element
    }

    pub(super) fn requires_dom_context(&self) -> bool {
        self.compounds.len() > 1
            || self.compounds.iter().any(|compound| {
                qicut_css_compound_has_pseudo_class(compound)
                    && qicut_css_compound_root_base(compound).is_none()
            })
    }
}

#[derive(Clone)]
struct QiCutCssRelativeSelector {
    relation: QiCutCssCombinator,
    selector: QiCutCssSelector,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum QiCutCssCombinator {
    Descendant,
    Child,
    AdjacentSibling,
    GeneralSibling,
}

#[derive(Clone)]
enum QiCutCssPseudoClass {
    Root,
    Scope,
    Empty,
    FirstChild,
    LastChild,
    OnlyChild,
    FirstOfType,
    LastOfType,
    OnlyOfType,
    NthChild {
        a: i64,
        b: i64,
    },
    NthLastChild {
        a: i64,
        b: i64,
    },
    NthChildOf {
        a: i64,
        b: i64,
        selectors: Vec<QiCutCssSelector>,
    },
    NthLastChildOf {
        a: i64,
        b: i64,
        selectors: Vec<QiCutCssSelector>,
    },
    NthOfType {
        a: i64,
        b: i64,
    },
    NthLastOfType {
        a: i64,
        b: i64,
    },
    NthOfTypeOf {
        a: i64,
        b: i64,
        selectors: Vec<QiCutCssSelector>,
    },
    NthLastOfTypeOf {
        a: i64,
        b: i64,
        selectors: Vec<QiCutCssSelector>,
    },
    Lang(Vec<String>),
    Is(Vec<QiCutCssSelector>),
    Where(Vec<QiCutCssSelector>),
    Not(Vec<QiCutCssSelector>),
    Has(Vec<QiCutCssRelativeSelector>),
}

pub(super) fn qicut_css_parse_selector(selector: &str) -> Result<QiCutCssSelector, String> {
    const MAX_SELECTOR_BYTES: usize = 512;
    if selector.len() > MAX_SELECTOR_BYTES {
        return Err(format!("selector exceeds {MAX_SELECTOR_BYTES} bytes"));
    }
    let selector = selector.trim_end();
    let selector_lowercase = selector.to_ascii_lowercase();
    let (suffix_len, pseudo_element) = if selector_lowercase.ends_with("::before") {
        (8, Some(QiCutCssPseudoElement::Before))
    } else if selector_lowercase.ends_with("::after") {
        (7, Some(QiCutCssPseudoElement::After))
    } else if selector_lowercase.ends_with(":before") {
        (7, Some(QiCutCssPseudoElement::Before))
    } else if selector_lowercase.ends_with(":after") {
        (6, Some(QiCutCssPseudoElement::After))
    } else {
        (0, None)
    };
    let selector = &selector[..selector.len() - suffix_len];
    if pseudo_element.is_some() && selector.trim_end().is_empty() {
        return Err("a pseudo-element must follow an element selector".to_owned());
    }
    let encoded = qicut_css_encode_escapes(selector)?;
    let mut parsed = qicut_css_parse_selector_encoded_at_depth(&encoded, 0)?;
    parsed.pseudo_element = pseudo_element;
    Ok(parsed)
}

const QICUT_CSS_ESCAPE_START: char = '\u{fdd0}';
const QICUT_CSS_ESCAPE_END: char = '\u{fdd1}';
const QICUT_CSS_ESCAPE_START_TEXT: &str = "\u{fdd0}";
const QICUT_CSS_ESCAPE_END_TEXT: &str = "\u{fdd1}";

fn qicut_css_encode_escapes(selector: &str) -> Result<String, String> {
    let mut encoded = String::with_capacity(selector.len());
    let mut cursor = 0;
    let mut quote = None;
    while cursor < selector.len() {
        let character = selector[cursor..]
            .chars()
            .next()
            .ok_or_else(|| "selector contains invalid UTF-8".to_owned())?;
        if character == '\\' {
            cursor += character.len_utf8();
            let Some(escaped) = selector[cursor..].chars().next() else {
                return Err("a CSS escape ends without an escaped character".to_owned());
            };
            if escaped == '\n' || escaped == '\r' || escaped == '\u{c}' {
                if quote.is_none() {
                    return Err(
                        "CSS escaped newlines are only supported inside quoted attribute values"
                            .to_owned(),
                    );
                }
                cursor += escaped.len_utf8();
                if escaped == '\r' && selector[cursor..].starts_with('\n') {
                    cursor += 1;
                }
                continue;
            }
            if escaped.is_ascii_hexdigit() {
                let digits_start = cursor;
                let mut digits_end = cursor;
                while digits_end < selector.len()
                    && digits_end - digits_start < 6
                    && selector.as_bytes()[digits_end].is_ascii_hexdigit()
                {
                    digits_end += 1;
                }
                let digits = &selector[digits_start..digits_end];
                let codepoint = u32::from_str_radix(digits, 16).unwrap_or(0xfffd);
                cursor = digits_end;
                if let Some(whitespace) = selector[cursor..].chars().next()
                    && whitespace.is_ascii_whitespace()
                {
                    cursor += whitespace.len_utf8();
                    if whitespace == '\r' && selector[cursor..].starts_with('\n') {
                        cursor += 1;
                    }
                }
                qicut_css_push_encoded_escape(&mut encoded, codepoint);
                continue;
            }
            cursor += escaped.len_utf8();
            qicut_css_push_encoded_escape(&mut encoded, escaped as u32);
            continue;
        }
        cursor += character.len_utf8();
        if character == '\'' || character == '"' {
            if quote == Some(character) {
                quote = None;
            } else if quote.is_none() {
                quote = Some(character);
            }
        }
        if matches!(character, QICUT_CSS_ESCAPE_START | QICUT_CSS_ESCAPE_END) {
            qicut_css_push_encoded_escape(&mut encoded, character as u32);
        } else {
            encoded.push(character);
        }
    }
    Ok(encoded)
}

fn qicut_css_push_encoded_escape(output: &mut String, codepoint: u32) {
    let character = char::from_u32(codepoint)
        .filter(|character| *character != '\0')
        .unwrap_or('\u{fffd}');
    output.push(QICUT_CSS_ESCAPE_START);
    output.push_str(&format!("{:06X}", character as u32));
    output.push(QICUT_CSS_ESCAPE_END);
}

fn qicut_css_encoded_escape_at(value: &str, cursor: usize) -> Option<(usize, char)> {
    let bytes = value.as_bytes();
    let start = QICUT_CSS_ESCAPE_START.len_utf8();
    let end = QICUT_CSS_ESCAPE_END.len_utf8();
    let start_end = cursor.checked_add(start)?;
    if bytes.get(cursor..start_end)? != QICUT_CSS_ESCAPE_START_TEXT.as_bytes() {
        return None;
    }
    let digits_start = start_end;
    let digits_end = digits_start.checked_add(6)?;
    let digits = value.get(digits_start..digits_end)?;
    if !digits.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    let marker_end = digits_end.checked_add(end)?;
    if bytes.get(digits_end..marker_end)? != QICUT_CSS_ESCAPE_END_TEXT.as_bytes() {
        return None;
    }
    let codepoint = u32::from_str_radix(digits, 16).ok()?;
    Some((marker_end, char::from_u32(codepoint)?))
}

fn qicut_css_decode_escapes(value: &str) -> String {
    let mut decoded = String::with_capacity(value.len());
    let mut cursor = 0;
    while cursor < value.len() {
        if let Some((end, character)) = qicut_css_encoded_escape_at(value, cursor) {
            decoded.push(character);
            cursor = end;
        } else {
            let character = value[cursor..]
                .chars()
                .next()
                .expect("cursor is within a valid UTF-8 string");
            decoded.push(character);
            cursor += character.len_utf8();
        }
    }
    decoded
}

fn qicut_css_identifier_is_valid(value: &str, allow_colon: bool) -> bool {
    let mut cursor = 0;
    let mut is_first = true;
    while cursor < value.len() {
        if let Some((end, _)) = qicut_css_encoded_escape_at(value, cursor) {
            cursor = end;
            is_first = false;
            continue;
        }
        let Some(character) = value[cursor..].chars().next() else {
            return false;
        };
        let valid = character.is_alphanumeric()
            || matches!(character, '_' | '-')
            || (!character.is_ascii())
            || (allow_colon && character == ':' && !is_first);
        if !valid {
            return false;
        }
        cursor += character.len_utf8();
        is_first = false;
    }
    !is_first
}

fn qicut_css_parse_selector_encoded_at_depth(
    selector: &str,
    nesting_depth: usize,
) -> Result<QiCutCssSelector, String> {
    const MAX_ENCODED_SELECTOR_BYTES: usize = 4096;
    const MAX_SELECTOR_COMPOUNDS: usize = 16;
    const MAX_FUNCTION_NESTING_DEPTH: usize = 8;

    let selector = selector.trim();
    if selector.is_empty() {
        return Err("the selector is empty".to_owned());
    }
    if selector.len() > MAX_ENCODED_SELECTOR_BYTES {
        return Err(format!(
            "encoded selector exceeds {MAX_ENCODED_SELECTOR_BYTES} bytes"
        ));
    }
    if nesting_depth > MAX_FUNCTION_NESTING_DEPTH {
        return Err(format!(
            "selector functional pseudo-class nesting exceeds {MAX_FUNCTION_NESTING_DEPTH} levels"
        ));
    }
    let bytes = selector.as_bytes();
    let mut compounds = Vec::new();
    let mut combinators = Vec::new();
    let mut cursor = 0;
    while cursor < bytes.len() {
        let start = cursor;
        let mut in_attribute = false;
        let mut parenthesis_depth = 0_usize;
        let mut quote = None;
        while cursor < bytes.len() {
            let byte = bytes[cursor];
            if let Some(active_quote) = quote {
                if byte == active_quote {
                    quote = None;
                }
                cursor += 1;
                continue;
            }
            if in_attribute {
                match byte {
                    b'\'' | b'"' => quote = Some(byte),
                    b']' => in_attribute = false,
                    _ => {}
                }
                cursor += 1;
                continue;
            }
            if byte == b'[' {
                in_attribute = true;
                cursor += 1;
                continue;
            }
            match byte {
                b'(' => {
                    parenthesis_depth = parenthesis_depth.checked_add(1).ok_or_else(|| {
                        "selector functional pseudo-class nesting is too deep".to_owned()
                    })?;
                    cursor += 1;
                    continue;
                }
                b')' if parenthesis_depth > 0 => {
                    parenthesis_depth -= 1;
                    cursor += 1;
                    continue;
                }
                b')' => return Err("a selector function closes without opening".to_owned()),
                _ => {}
            }
            if parenthesis_depth == 0
                && (byte.is_ascii_whitespace() || matches!(byte, b'>' | b'+' | b'~'))
            {
                break;
            }
            cursor += 1;
        }
        if parenthesis_depth != 0 {
            return Err("a selector function is not closed".to_owned());
        }
        if in_attribute || quote.is_some() {
            return Err("an attribute selector is not closed".to_owned());
        }
        if start == cursor {
            return Err("a combinator is missing a selector".to_owned());
        }
        let compound = &selector[start..cursor];
        if !qicut_css_compound_selector_is_valid_at_depth(compound, nesting_depth) {
            return Err("only tag, universal, class, ID, attribute, and supported static pseudo-class selectors are supported".to_owned());
        }
        compounds.push(compound.to_owned());
        if compounds.len() > MAX_SELECTOR_COMPOUNDS {
            return Err(format!(
                "selector exceeds {MAX_SELECTOR_COMPOUNDS} compounds"
            ));
        }

        let whitespace_start = cursor;
        while cursor < bytes.len() && bytes[cursor].is_ascii_whitespace() {
            cursor += 1;
        }
        let had_whitespace = cursor > whitespace_start;
        if cursor == bytes.len() {
            break;
        }
        let combinator = match bytes[cursor] {
            b'>' => Some(QiCutCssCombinator::Child),
            b'+' => Some(QiCutCssCombinator::AdjacentSibling),
            b'~' => Some(QiCutCssCombinator::GeneralSibling),
            _ if had_whitespace => Some(QiCutCssCombinator::Descendant),
            _ => None,
        }
        .ok_or_else(|| "selectors must be separated by a CSS combinator".to_owned())?;
        if bytes[cursor] == b'>' || bytes[cursor] == b'+' || bytes[cursor] == b'~' {
            cursor += 1;
            while cursor < bytes.len() && bytes[cursor].is_ascii_whitespace() {
                cursor += 1;
            }
        }
        if cursor == bytes.len() {
            return Err("a combinator is missing its right-hand selector".to_owned());
        }
        combinators.push(combinator);
    }
    if compounds.is_empty() || combinators.len() + 1 != compounds.len() {
        return Err("the selector has an invalid combinator sequence".to_owned());
    }
    Ok(QiCutCssSelector {
        compounds,
        combinators,
        pseudo_element: None,
    })
}

fn qicut_css_compound_selector_is_valid_at_depth(selector: &str, nesting_depth: usize) -> bool {
    let bytes = selector.as_bytes();
    let mut cursor = 0;
    if bytes.first() == Some(&b'*') {
        cursor = 1;
    } else {
        while cursor < bytes.len() && !matches!(bytes[cursor], b'.' | b'#' | b'[' | b':') {
            let Some(next) = qicut_css_identifier_char_end(selector, cursor, false) else {
                return false;
            };
            cursor = next;
        }
    }
    while cursor < bytes.len() {
        match bytes[cursor] {
            b'.' | b'#' => {
                cursor += 1;
                let start = cursor;
                while cursor < bytes.len() && !matches!(bytes[cursor], b'.' | b'#' | b'[' | b':') {
                    let Some(next) = qicut_css_identifier_char_end(selector, cursor, false) else {
                        return false;
                    };
                    cursor = next;
                }
                if start == cursor {
                    return false;
                }
            }
            b'[' => {
                let Some(end) = qicut_css_attribute_selector_end(selector, cursor) else {
                    return false;
                };
                if qicut_css_parse_attribute_selector(&selector[cursor + 1..end]).is_none() {
                    return false;
                }
                cursor = end + 1;
            }
            b':' => {
                let Some((_, end)) =
                    qicut_css_parse_pseudo_class_at_depth(selector, cursor, nesting_depth)
                else {
                    return false;
                };
                cursor = end;
            }
            _ => return false,
        }
    }
    cursor == bytes.len()
}

fn qicut_css_identifier_char_end(value: &str, cursor: usize, allow_colon: bool) -> Option<usize> {
    if let Some((end, _)) = qicut_css_encoded_escape_at(value, cursor) {
        return Some(end);
    }
    let character = value.get(cursor..)?.chars().next()?;
    let valid = character.is_alphanumeric()
        || matches!(character, '_' | '-')
        || !character.is_ascii()
        || (allow_colon && character == ':');
    valid.then_some(cursor + character.len_utf8())
}

fn qicut_css_parse_pseudo_class(
    selector: &str,
    colon: usize,
) -> Option<(QiCutCssPseudoClass, usize)> {
    qicut_css_parse_pseudo_class_at_depth(selector, colon, 0)
}

fn qicut_css_parse_pseudo_class_at_depth(
    selector: &str,
    colon: usize,
    nesting_depth: usize,
) -> Option<(QiCutCssPseudoClass, usize)> {
    let bytes = selector.as_bytes();
    if bytes.get(colon) != Some(&b':') || bytes.get(colon + 1) == Some(&b':') {
        return None;
    }
    let mut end = colon + 1;
    while end < bytes.len() {
        if let Some((escaped_end, _)) = qicut_css_encoded_escape_at(selector, end) {
            end = escaped_end;
            continue;
        }
        if bytes[end].is_ascii_alphabetic() || bytes[end] == b'-' {
            end += 1;
        } else {
            break;
        }
    }
    if end == colon + 1 {
        return None;
    }
    let name = qicut_css_decode_escapes(&selector[colon + 1..end]).to_ascii_lowercase();
    let Some(open) = (bytes.get(end) == Some(&b'(')).then_some(end) else {
        let pseudo = match name.as_str() {
            "root" => QiCutCssPseudoClass::Root,
            "scope" => QiCutCssPseudoClass::Scope,
            "empty" => QiCutCssPseudoClass::Empty,
            "first-child" => QiCutCssPseudoClass::FirstChild,
            "last-child" => QiCutCssPseudoClass::LastChild,
            "only-child" => QiCutCssPseudoClass::OnlyChild,
            "first-of-type" => QiCutCssPseudoClass::FirstOfType,
            "last-of-type" => QiCutCssPseudoClass::LastOfType,
            "only-of-type" => QiCutCssPseudoClass::OnlyOfType,
            _ => return None,
        };
        return Some((pseudo, end));
    };
    let close = qicut_css_function_close(selector, open)?;
    let argument = &selector[open + 1..close];
    let pseudo = match name.as_str() {
        "nth-child" | "nth-last-child" | "nth-of-type" | "nth-last-of-type" => {
            let (formula, filter) = qicut_css_split_nth_filter(argument)?;
            let formula = qicut_css_decode_escapes(formula);
            let (a, b) = qicut_css_parse_nth_formula(&formula)?;
            match name.as_str() {
                "nth-child" => match filter {
                    Some(filter) => QiCutCssPseudoClass::NthChildOf {
                        a,
                        b,
                        selectors: qicut_css_parse_selector_list_at_depth(
                            filter,
                            nesting_depth + 1,
                        )?,
                    },
                    None => QiCutCssPseudoClass::NthChild { a, b },
                },
                "nth-last-child" => match filter {
                    Some(filter) => QiCutCssPseudoClass::NthLastChildOf {
                        a,
                        b,
                        selectors: qicut_css_parse_selector_list_at_depth(
                            filter,
                            nesting_depth + 1,
                        )?,
                    },
                    None => QiCutCssPseudoClass::NthLastChild { a, b },
                },
                "nth-of-type" => match filter {
                    Some(filter) => QiCutCssPseudoClass::NthOfTypeOf {
                        a,
                        b,
                        selectors: qicut_css_parse_selector_list_at_depth(
                            filter,
                            nesting_depth + 1,
                        )?,
                    },
                    None => QiCutCssPseudoClass::NthOfType { a, b },
                },
                "nth-last-of-type" => match filter {
                    Some(filter) => QiCutCssPseudoClass::NthLastOfTypeOf {
                        a,
                        b,
                        selectors: qicut_css_parse_selector_list_at_depth(
                            filter,
                            nesting_depth + 1,
                        )?,
                    },
                    None => QiCutCssPseudoClass::NthLastOfType { a, b },
                },
                _ => return None,
            }
        }
        "is" | "where" | "not" => {
            let selectors = qicut_css_parse_selector_list_at_depth(argument, nesting_depth + 1)?;
            match name.as_str() {
                "is" => QiCutCssPseudoClass::Is(selectors),
                "where" => QiCutCssPseudoClass::Where(selectors),
                "not" => QiCutCssPseudoClass::Not(selectors),
                _ => return None,
            }
        }
        "lang" => QiCutCssPseudoClass::Lang(qicut_css_parse_language_ranges(
            &qicut_css_decode_escapes(argument),
        )?),
        "has" => QiCutCssPseudoClass::Has(qicut_css_parse_relative_selector_list_at_depth(
            argument,
            nesting_depth + 1,
        )?),
        _ => return None,
    };
    Some((pseudo, close + 1))
}

fn qicut_css_split_nth_filter(argument: &str) -> Option<(&str, Option<&str>)> {
    let bytes = argument.as_bytes();
    let mut parenthesis_depth = 0_usize;
    let mut in_attribute = false;
    let mut quote = None;
    for index in 0..bytes.len() {
        let byte = bytes[index];
        if let Some(active_quote) = quote {
            if byte == active_quote {
                quote = None;
            }
            continue;
        }
        if in_attribute {
            match byte {
                b'\'' | b'"' => quote = Some(byte),
                b']' => in_attribute = false,
                _ => {}
            }
            continue;
        }
        match byte {
            b'[' => in_attribute = true,
            b'\'' | b'"' => quote = Some(byte),
            b'(' => parenthesis_depth = parenthesis_depth.checked_add(1)?,
            b')' => parenthesis_depth = parenthesis_depth.checked_sub(1)?,
            _ => {}
        }
        if parenthesis_depth == 0
            && !in_attribute
            && bytes.get(index..index + 2).is_some_and(|keyword| {
                keyword[0].eq_ignore_ascii_case(&b'o') && keyword[1].eq_ignore_ascii_case(&b'f')
            })
            && index > 0
            && index + 2 < bytes.len()
            && bytes[index - 1].is_ascii_whitespace()
            && bytes[index + 2].is_ascii_whitespace()
        {
            let formula = argument[..index].trim();
            let filter = argument[index + 2..].trim();
            if formula.is_empty() || filter.is_empty() {
                return None;
            }
            return Some((formula, Some(filter)));
        }
    }
    if parenthesis_depth != 0 || in_attribute || quote.is_some() {
        return None;
    }
    Some((argument, None))
}

fn qicut_css_parse_language_ranges(argument: &str) -> Option<Vec<String>> {
    const MAX_LANGUAGE_RANGES: usize = 32;
    const MAX_LANGUAGE_RANGE_BYTES: usize = 63;
    let ranges = qicut_css_split_selector_list(argument)?;
    if ranges.is_empty() || ranges.len() > MAX_LANGUAGE_RANGES {
        return None;
    }
    ranges
        .into_iter()
        .map(|range| {
            let range = range.trim();
            let unquoted = match (range.as_bytes().first(), range.as_bytes().last()) {
                (Some(b'\''), Some(b'\'')) | (Some(b'"'), Some(b'"')) if range.len() >= 2 => {
                    &range[1..range.len() - 1]
                }
                (Some(b'\''), _) | (Some(b'"'), _) | (_, Some(b'\'')) | (_, Some(b'"')) => {
                    return None;
                }
                _ => range,
            };
            if unquoted.is_empty() || unquoted.len() > MAX_LANGUAGE_RANGE_BYTES {
                return None;
            }
            if unquoted == "*" {
                return Some(unquoted.to_ascii_lowercase());
            }
            let valid = unquoted.split('-').all(|subtag| {
                !subtag.is_empty()
                    && subtag.len() <= 8
                    && subtag.bytes().all(|byte| byte.is_ascii_alphanumeric())
            });
            valid.then(|| unquoted.to_ascii_lowercase())
        })
        .collect()
}

fn qicut_css_parse_relative_selector_list_at_depth(
    argument: &str,
    nesting_depth: usize,
) -> Option<Vec<QiCutCssRelativeSelector>> {
    const MAX_SELECTOR_LIST_ARGUMENTS: usize = 32;
    let relatives = qicut_css_split_selector_list(argument)?;
    if relatives.is_empty() || relatives.len() > MAX_SELECTOR_LIST_ARGUMENTS {
        return None;
    }
    relatives
        .into_iter()
        .map(|relative| {
            let relative = relative.trim_start();
            let (relation, selector_start) = match relative.as_bytes().first() {
                Some(b'>') => (QiCutCssCombinator::Child, 1),
                Some(b'+') => (QiCutCssCombinator::AdjacentSibling, 1),
                Some(b'~') => (QiCutCssCombinator::GeneralSibling, 1),
                _ => (QiCutCssCombinator::Descendant, 0),
            };
            let selector = relative[selector_start..].trim();
            if selector.is_empty() {
                return None;
            }
            Some(QiCutCssRelativeSelector {
                relation,
                selector: qicut_css_parse_selector_encoded_at_depth(selector, nesting_depth)
                    .ok()?,
            })
        })
        .collect()
}

fn qicut_css_parse_selector_list_at_depth(
    argument: &str,
    nesting_depth: usize,
) -> Option<Vec<QiCutCssSelector>> {
    const MAX_SELECTOR_LIST_ARGUMENTS: usize = 32;
    let selectors = qicut_css_split_selector_list(argument)?;
    if selectors.is_empty() || selectors.len() > MAX_SELECTOR_LIST_ARGUMENTS {
        return None;
    }
    selectors
        .into_iter()
        .map(|selector| qicut_css_parse_selector_encoded_at_depth(selector, nesting_depth).ok())
        .collect()
}

fn qicut_css_function_close(selector: &str, open: usize) -> Option<usize> {
    let bytes = selector.as_bytes();
    if bytes.get(open) != Some(&b'(') {
        return None;
    }
    let mut depth = 0_usize;
    let mut in_attribute = false;
    let mut quote = None;
    for (index, byte) in bytes.iter().copied().enumerate().skip(open) {
        if let Some(active_quote) = quote {
            if byte == active_quote {
                quote = None;
            }
            continue;
        }
        if in_attribute {
            match byte {
                b'\'' | b'"' => quote = Some(byte),
                b']' => in_attribute = false,
                _ => {}
            }
            continue;
        }
        match byte {
            b'[' => in_attribute = true,
            b'\'' | b'"' => quote = Some(byte),
            b'(' => depth = depth.checked_add(1)?,
            b')' => {
                depth = depth.checked_sub(1)?;
                if depth == 0 {
                    return Some(index);
                }
            }
            _ => {}
        }
    }
    None
}

fn qicut_css_split_selector_list(argument: &str) -> Option<Vec<&str>> {
    let bytes = argument.as_bytes();
    let mut selectors = Vec::new();
    let mut start = 0;
    let mut parenthesis_depth = 0_usize;
    let mut in_attribute = false;
    let mut quote = None;
    for (index, byte) in bytes.iter().copied().enumerate() {
        if let Some(active_quote) = quote {
            if byte == active_quote {
                quote = None;
            }
            continue;
        }
        if in_attribute {
            match byte {
                b'\'' | b'"' => quote = Some(byte),
                b']' => in_attribute = false,
                _ => {}
            }
            continue;
        }
        match byte {
            b'[' => in_attribute = true,
            b'\'' | b'"' => quote = Some(byte),
            b'(' => parenthesis_depth = parenthesis_depth.checked_add(1)?,
            b')' => parenthesis_depth = parenthesis_depth.checked_sub(1)?,
            b',' if parenthesis_depth == 0 => {
                let selector = argument[start..index].trim();
                if selector.is_empty() {
                    return None;
                }
                selectors.push(selector);
                start = index + 1;
            }
            _ => {}
        }
    }
    if parenthesis_depth != 0 || in_attribute || quote.is_some() {
        return None;
    }
    let selector = argument[start..].trim();
    if selector.is_empty() {
        return None;
    }
    selectors.push(selector);
    Some(selectors)
}

fn qicut_css_parse_nth_formula(argument: &str) -> Option<(i64, i64)> {
    let normalized = argument
        .chars()
        .filter(|character| !character.is_ascii_whitespace())
        .flat_map(char::to_lowercase)
        .collect::<String>();
    match normalized.as_str() {
        "odd" => return Some((2, 1)),
        "even" => return Some((2, 0)),
        _ => {}
    }
    if let Some((coefficient, offset)) = normalized.split_once('n') {
        if offset.contains('n') {
            return None;
        }
        let a = match coefficient {
            "" | "+" => 1,
            "-" => -1,
            value => value.parse::<i64>().ok()?,
        };
        let b = if offset.is_empty() {
            0
        } else {
            offset.parse::<i64>().ok()?
        };
        Some((a, b))
    } else {
        Some((0, normalized.parse::<i64>().ok()?))
    }
}

fn qicut_css_compound_has_pseudo_class(selector: &str) -> bool {
    let bytes = selector.as_bytes();
    let mut cursor = 0;
    while cursor < bytes.len() {
        if bytes[cursor] == b'[' {
            let Some(end) = qicut_css_attribute_selector_end(selector, cursor) else {
                return false;
            };
            cursor = end + 1;
        } else if bytes[cursor] == b':' {
            return true;
        } else {
            cursor += 1;
        }
    }
    false
}

fn qicut_css_attribute_selector_end(selector: &str, open: usize) -> Option<usize> {
    let bytes = selector.as_bytes();
    if bytes.get(open) != Some(&b'[') {
        return None;
    }
    let mut quote = None;
    for (index, byte) in bytes.iter().enumerate().skip(open + 1) {
        if let Some(active_quote) = quote {
            if *byte == active_quote {
                quote = None;
            }
            continue;
        }
        match *byte {
            b'\'' | b'"' => quote = Some(*byte),
            b']' => return Some(index),
            _ => {}
        }
    }
    None
}

#[derive(Clone, Copy)]
enum QiCutCssAttributeOperator {
    Equals,
    Includes,
    DashMatch,
    Prefix,
    Suffix,
    Substring,
}

struct QiCutCssAttributeSelector<'a> {
    name: &'a str,
    operator: Option<QiCutCssAttributeOperator>,
    value: &'a str,
    insensitive: bool,
}

fn qicut_css_parse_attribute_selector(content: &str) -> Option<QiCutCssAttributeSelector<'_>> {
    let content = content.trim();
    let bytes = content.as_bytes();
    let mut quote = None;
    let mut operator = None;
    let mut operator_index = None;
    let mut operator_length = 0;
    let mut cursor = 0;
    while cursor < bytes.len() {
        if let Some(active_quote) = quote {
            if bytes[cursor] == active_quote {
                quote = None;
            }
            cursor += 1;
            continue;
        }
        match bytes[cursor] {
            b'\'' | b'"' => {
                quote = Some(bytes[cursor]);
                cursor += 1;
            }
            b'~' | b'|' | b'^' | b'$' | b'*' if bytes.get(cursor + 1) == Some(&b'=') => {
                operator = Some(match bytes[cursor] {
                    b'~' => QiCutCssAttributeOperator::Includes,
                    b'|' => QiCutCssAttributeOperator::DashMatch,
                    b'^' => QiCutCssAttributeOperator::Prefix,
                    b'$' => QiCutCssAttributeOperator::Suffix,
                    b'*' => QiCutCssAttributeOperator::Substring,
                    _ => return None,
                });
                operator_index = Some(cursor);
                operator_length = 2;
                break;
            }
            b'=' => {
                operator = Some(QiCutCssAttributeOperator::Equals);
                operator_index = Some(cursor);
                operator_length = 1;
                break;
            }
            _ => cursor += 1,
        }
    }
    if quote.is_some() {
        return None;
    }
    let name_end = operator_index.unwrap_or(bytes.len());
    let name = content[..name_end].trim();
    if !qicut_css_identifier_is_valid(name, true) {
        return None;
    }
    let Some(operator_index) = operator_index else {
        return Some(QiCutCssAttributeSelector {
            name,
            operator: None,
            value: "",
            insensitive: false,
        });
    };
    let mut raw_value = content[operator_index + operator_length..].trim();
    let mut insensitive = false;
    if let Some((value, flag)) = raw_value.rsplit_once(char::is_whitespace) {
        if flag.trim().eq_ignore_ascii_case("i") {
            raw_value = value.trim_end();
            insensitive = true;
        } else if flag.trim().eq_ignore_ascii_case("s") {
            raw_value = value.trim_end();
        }
    }
    if raw_value.is_empty() {
        return None;
    }
    let value = if raw_value.starts_with('\'') || raw_value.starts_with('"') {
        let quote = raw_value.as_bytes()[0];
        if raw_value.as_bytes().last() != Some(&quote) || raw_value.len() < 2 {
            return None;
        }
        &raw_value[1..raw_value.len() - 1]
    } else {
        if raw_value.chars().any(char::is_whitespace)
            || raw_value.contains(['[', ']', '\'', '"', '\\'])
        {
            return None;
        }
        raw_value
    };
    if matches!(
        operator,
        Some(
            QiCutCssAttributeOperator::Includes
                | QiCutCssAttributeOperator::DashMatch
                | QiCutCssAttributeOperator::Prefix
                | QiCutCssAttributeOperator::Suffix
                | QiCutCssAttributeOperator::Substring
        )
    ) && value.is_empty()
    {
        return None;
    }
    Some(QiCutCssAttributeSelector {
        name,
        operator,
        value,
        insensitive,
    })
}

pub(super) fn qicut_css_selector_matches_element(
    selector: &QiCutCssSelector,
    element: &QiCutOpenFilmElement,
) -> bool {
    let [compound] = selector.compounds.as_slice() else {
        return false;
    };
    if let Some(root_base) = qicut_css_compound_root_base(compound) {
        element.tag.eq_ignore_ascii_case("html")
            && qicut_css_compound_selector_matches(&root_base, element)
    } else {
        qicut_css_compound_selector_matches(compound, element)
    }
}

fn qicut_css_compound_root_base(selector: &str) -> Option<String> {
    let bytes = selector.as_bytes();
    let mut cursor = 0;
    let mut saw_root = false;
    let mut base = String::with_capacity(selector.len());
    while cursor < bytes.len() {
        if bytes[cursor] == b'[' {
            let end = qicut_css_attribute_selector_end(selector, cursor)?;
            base.push_str(&selector[cursor..=end]);
            cursor = end + 1;
        } else if bytes[cursor] == b':' {
            let (pseudo, end) = qicut_css_parse_pseudo_class(selector, cursor)?;
            if !matches!(pseudo, QiCutCssPseudoClass::Root) {
                return None;
            }
            saw_root = true;
            cursor = end;
        } else {
            let character = selector[cursor..].chars().next()?;
            base.push(character);
            cursor += character.len_utf8();
        }
    }
    saw_root.then_some(base)
}

pub(super) fn qicut_css_selector_matches_nodes_with_budget(
    selector: &QiCutCssSelector,
    nodes: &[QiCutOpenFilmNode],
    node_index: usize,
    budget: &mut usize,
) -> Option<bool> {
    if selector.compounds.len() != selector.combinators.len() + 1 {
        return Some(false);
    }
    qicut_css_selector_matches_node_at(
        selector,
        nodes,
        node_index,
        selector.compounds.len().saturating_sub(1),
        budget,
    )
}

fn qicut_css_selector_matches_node_at(
    selector: &QiCutCssSelector,
    nodes: &[QiCutOpenFilmNode],
    node_index: usize,
    compound_index: usize,
    budget: &mut usize,
) -> Option<bool> {
    if *budget == 0 {
        return None;
    }
    *budget -= 1;
    let Some(node) = nodes.get(node_index) else {
        return Some(false);
    };
    if !qicut_css_compound_selector_matches(&selector.compounds[compound_index], &node.element)
        && !qicut_css_compound_has_pseudo_class(&selector.compounds[compound_index])
    {
        return Some(false);
    }
    if qicut_css_compound_has_pseudo_class(&selector.compounds[compound_index])
        && !qicut_css_compound_selector_matches_node(
            &selector.compounds[compound_index],
            nodes,
            node_index,
            budget,
        )?
    {
        return Some(false);
    }
    if compound_index == 0 {
        return Some(true);
    }
    match selector.combinators[compound_index - 1] {
        QiCutCssCombinator::Child => match node.parent {
            Some(parent) => qicut_css_selector_matches_node_at(
                selector,
                nodes,
                parent,
                compound_index - 1,
                budget,
            ),
            None => Some(false),
        },
        QiCutCssCombinator::Descendant => {
            let mut ancestor = node.parent;
            while let Some(index) = ancestor {
                if *budget == 0 {
                    return None;
                }
                *budget -= 1;
                match qicut_css_selector_matches_node_at(
                    selector,
                    nodes,
                    index,
                    compound_index - 1,
                    budget,
                ) {
                    Some(true) => return Some(true),
                    Some(false) => {}
                    None => return None,
                }
                ancestor = nodes.get(index).and_then(|candidate| candidate.parent);
            }
            Some(false)
        }
        QiCutCssCombinator::AdjacentSibling => {
            for index in (0..node_index).rev() {
                if *budget == 0 {
                    return None;
                }
                *budget -= 1;
                if nodes[index].parent == node.parent {
                    return qicut_css_selector_matches_node_at(
                        selector,
                        nodes,
                        index,
                        compound_index - 1,
                        budget,
                    );
                }
            }
            Some(false)
        }
        QiCutCssCombinator::GeneralSibling => {
            for index in (0..node_index).rev() {
                if *budget == 0 {
                    return None;
                }
                *budget -= 1;
                if nodes[index].parent == node.parent {
                    match qicut_css_selector_matches_node_at(
                        selector,
                        nodes,
                        index,
                        compound_index - 1,
                        budget,
                    ) {
                        Some(true) => return Some(true),
                        Some(false) => {}
                        None => return None,
                    }
                }
            }
            Some(false)
        }
    }
}

fn qicut_css_compound_selector_matches(selector: &str, element: &QiCutOpenFilmElement) -> bool {
    let bytes = selector.as_bytes();
    let mut cursor = 0;
    if bytes.first() == Some(&b'*') {
        cursor = 1;
    } else {
        let tag_start = cursor;
        while cursor < bytes.len() && !matches!(bytes[cursor], b'.' | b'#' | b'[' | b':') {
            cursor += 1;
        }
        if cursor > tag_start {
            let tag = qicut_css_decode_escapes(&selector[tag_start..cursor]);
            if !tag.eq_ignore_ascii_case(&element.tag) {
                return false;
            }
        }
    }
    while cursor < bytes.len() {
        let marker = bytes[cursor];
        if marker == b'[' {
            let Some(end) = qicut_css_attribute_selector_end(selector, cursor) else {
                return false;
            };
            let Some(attribute_selector) =
                qicut_css_parse_attribute_selector(&selector[cursor + 1..end])
            else {
                return false;
            };
            if !qicut_css_attribute_selector_matches(&attribute_selector, element) {
                return false;
            }
            cursor = end + 1;
            continue;
        }
        cursor += 1;
        let start = cursor;
        while cursor < bytes.len() && !matches!(bytes[cursor], b'.' | b'#' | b'[' | b':') {
            cursor += 1;
        }
        let value = qicut_css_decode_escapes(&selector[start..cursor]);
        let matches = match marker {
            b'.' => element.attrs.get("class").is_some_and(|classes| {
                classes
                    .split_ascii_whitespace()
                    .any(|candidate| candidate == value.as_str())
            }),
            b'#' => element
                .attrs
                .get("id")
                .is_some_and(|candidate| candidate == value.as_str()),
            _ => false,
        };
        if !matches {
            return false;
        }
    }
    true
}

fn qicut_css_compound_selector_matches_node(
    selector: &str,
    nodes: &[QiCutOpenFilmNode],
    node_index: usize,
    budget: &mut usize,
) -> Option<bool> {
    let node = nodes.get(node_index)?;
    let bytes = selector.as_bytes();
    let mut base_selector = String::with_capacity(selector.len());
    let mut cursor = 0;
    while cursor < bytes.len() {
        if bytes[cursor] == b':' {
            let Some((pseudo, end)) = qicut_css_parse_pseudo_class(selector, cursor) else {
                return Some(false);
            };
            if !qicut_css_pseudo_class_matches(&pseudo, nodes, node_index, budget)? {
                return Some(false);
            }
            cursor = end;
        } else if bytes[cursor] == b'[' {
            let end = qicut_css_attribute_selector_end(selector, cursor)?;
            base_selector.push_str(&selector[cursor..=end]);
            cursor = end + 1;
        } else {
            let character = selector[cursor..].chars().next()?;
            base_selector.push(character);
            cursor += character.len_utf8();
        }
    }
    Some(qicut_css_compound_selector_matches(
        &base_selector,
        &node.element,
    ))
}

fn qicut_css_pseudo_class_matches(
    pseudo: &QiCutCssPseudoClass,
    nodes: &[QiCutOpenFilmNode],
    node_index: usize,
    budget: &mut usize,
) -> Option<bool> {
    let node = nodes.get(node_index)?;
    let parent = node.parent;
    match pseudo {
        QiCutCssPseudoClass::Root | QiCutCssPseudoClass::Scope => Some(parent.is_none()),
        QiCutCssPseudoClass::Empty => {
            if !node.text.is_empty() {
                return Some(false);
            }
            for (candidate_index, candidate) in nodes.iter().enumerate().skip(node_index + 1) {
                qicut_css_consume_selector_budget(budget)?;
                if candidate.parent == Some(node_index) {
                    return Some(false);
                }
                if candidate_index > node_index && candidate.parent == parent {
                    break;
                }
            }
            Some(true)
        }
        QiCutCssPseudoClass::FirstChild
        | QiCutCssPseudoClass::LastChild
        | QiCutCssPseudoClass::OnlyChild
        | QiCutCssPseudoClass::FirstOfType
        | QiCutCssPseudoClass::LastOfType
        | QiCutCssPseudoClass::OnlyOfType => {
            let child_only = matches!(
                pseudo,
                QiCutCssPseudoClass::FirstChild
                    | QiCutCssPseudoClass::LastChild
                    | QiCutCssPseudoClass::OnlyChild
            );
            let first = matches!(
                pseudo,
                QiCutCssPseudoClass::FirstChild | QiCutCssPseudoClass::FirstOfType
            );
            let last = matches!(
                pseudo,
                QiCutCssPseudoClass::LastChild | QiCutCssPseudoClass::LastOfType
            );
            let only = matches!(
                pseudo,
                QiCutCssPseudoClass::OnlyChild | QiCutCssPseudoClass::OnlyOfType
            );
            if parent.is_none() {
                return Some(false);
            }
            let same_group = |candidate: &QiCutOpenFilmNode| {
                candidate.parent == parent
                    && (child_only
                        || candidate
                            .element
                            .tag
                            .eq_ignore_ascii_case(&node.element.tag))
            };
            let mut has_previous = false;
            if first || only {
                for candidate in &nodes[..node_index] {
                    qicut_css_consume_selector_budget(budget)?;
                    if same_group(candidate) {
                        has_previous = true;
                        break;
                    }
                }
            }
            if first && !has_previous {
                return Some(true);
            }
            if first {
                return Some(false);
            }
            let mut has_next = false;
            if last || only {
                for candidate in nodes.iter().skip(node_index + 1) {
                    qicut_css_consume_selector_budget(budget)?;
                    if same_group(candidate) {
                        has_next = true;
                        break;
                    }
                }
            }
            if last {
                return Some(!has_next);
            }
            Some(!has_previous && !has_next)
        }
        QiCutCssPseudoClass::NthChild { a, b }
        | QiCutCssPseudoClass::NthLastChild { a, b }
        | QiCutCssPseudoClass::NthOfType { a, b }
        | QiCutCssPseudoClass::NthLastOfType { a, b } => {
            if parent.is_none() {
                return Some(false);
            }
            let type_only = matches!(
                pseudo,
                QiCutCssPseudoClass::NthOfType { .. } | QiCutCssPseudoClass::NthLastOfType { .. }
            );
            let from_end = matches!(
                pseudo,
                QiCutCssPseudoClass::NthLastChild { .. }
                    | QiCutCssPseudoClass::NthLastOfType { .. }
            );
            let mut position = 1_usize;
            let candidate_indices = if from_end {
                node_index + 1..nodes.len()
            } else {
                0..node_index
            };
            for candidate_index in candidate_indices {
                qicut_css_consume_selector_budget(budget)?;
                let candidate = &nodes[candidate_index];
                if candidate.parent == parent
                    && (!type_only
                        || candidate
                            .element
                            .tag
                            .eq_ignore_ascii_case(&node.element.tag))
                {
                    position = position.checked_add(1)?;
                }
            }
            Some(qicut_css_nth_formula_matches(*a, *b, position))
        }
        QiCutCssPseudoClass::NthChildOf { a, b, selectors }
        | QiCutCssPseudoClass::NthLastChildOf { a, b, selectors }
        | QiCutCssPseudoClass::NthOfTypeOf { a, b, selectors }
        | QiCutCssPseudoClass::NthLastOfTypeOf { a, b, selectors } => {
            if parent.is_none()
                || !qicut_css_selector_list_matches_any(selectors, nodes, node_index, budget)?
            {
                return Some(false);
            }
            let type_only = matches!(
                pseudo,
                QiCutCssPseudoClass::NthOfTypeOf { .. }
                    | QiCutCssPseudoClass::NthLastOfTypeOf { .. }
            );
            let from_end = matches!(
                pseudo,
                QiCutCssPseudoClass::NthLastChildOf { .. }
                    | QiCutCssPseudoClass::NthLastOfTypeOf { .. }
            );
            let mut position = 1_usize;
            let candidates = if from_end {
                node_index + 1..nodes.len()
            } else {
                0..node_index
            };
            for candidate_index in candidates {
                qicut_css_consume_selector_budget(budget)?;
                if nodes[candidate_index].parent == parent
                    && (!type_only
                        || nodes[candidate_index]
                            .element
                            .tag
                            .eq_ignore_ascii_case(&node.element.tag))
                    && qicut_css_selector_list_matches_any(
                        selectors,
                        nodes,
                        candidate_index,
                        budget,
                    )?
                {
                    position = position.checked_add(1)?;
                }
            }
            Some(qicut_css_nth_formula_matches(*a, *b, position))
        }
        QiCutCssPseudoClass::Is(selectors) | QiCutCssPseudoClass::Where(selectors) => Some(
            qicut_css_selector_list_matches_any(selectors, nodes, node_index, budget)?,
        ),
        QiCutCssPseudoClass::Not(selectors) => Some(!qicut_css_selector_list_matches_any(
            selectors, nodes, node_index, budget,
        )?),
        QiCutCssPseudoClass::Has(selectors) => Some(qicut_css_relative_selector_list_matches_any(
            selectors, nodes, node_index, budget,
        )?),
        QiCutCssPseudoClass::Lang(ranges) => {
            qicut_css_language_matches(ranges, nodes, node_index, budget)
        }
    }
}

fn qicut_css_language_matches(
    ranges: &[String],
    nodes: &[QiCutOpenFilmNode],
    node_index: usize,
    budget: &mut usize,
) -> Option<bool> {
    let mut current = Some(node_index);
    while let Some(index) = current {
        qicut_css_consume_selector_budget(budget)?;
        let node = nodes.get(index)?;
        let language = node
            .element
            .attrs
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case("lang"))
            .or_else(|| {
                node.element
                    .attrs
                    .iter()
                    .find(|(name, _)| name.eq_ignore_ascii_case("xml:lang"))
            });
        if let Some((_, language)) = language {
            let language = language.trim();
            if language.is_empty() {
                return Some(false);
            }
            return Some(ranges.iter().any(|range| {
                if range == "*" {
                    return true;
                }
                language.eq_ignore_ascii_case(range)
                    || (language.len() > range.len()
                        && language
                            .get(..range.len())
                            .is_some_and(|prefix| prefix.eq_ignore_ascii_case(range))
                        && language.as_bytes().get(range.len()) == Some(&b'-'))
            }));
        }
        current = node.parent;
    }
    Some(false)
}

fn qicut_css_selector_list_matches_any(
    selectors: &[QiCutCssSelector],
    nodes: &[QiCutOpenFilmNode],
    node_index: usize,
    budget: &mut usize,
) -> Option<bool> {
    for selector in selectors {
        qicut_css_consume_selector_budget(budget)?;
        if qicut_css_selector_matches_nodes_with_budget(selector, nodes, node_index, budget)? {
            return Some(true);
        }
    }
    Some(false)
}

fn qicut_css_relative_selector_list_matches_any(
    selectors: &[QiCutCssRelativeSelector],
    nodes: &[QiCutOpenFilmNode],
    subject_index: usize,
    budget: &mut usize,
) -> Option<bool> {
    for relative in selectors {
        qicut_css_consume_selector_budget(budget)?;
        if qicut_css_relative_selector_matches_any_node(relative, nodes, subject_index, budget)? {
            return Some(true);
        }
    }
    Some(false)
}

fn qicut_css_relative_selector_matches_any_node(
    relative: &QiCutCssRelativeSelector,
    nodes: &[QiCutOpenFilmNode],
    subject_index: usize,
    budget: &mut usize,
) -> Option<bool> {
    let Some(subject) = nodes.get(subject_index) else {
        return Some(false);
    };
    let selector = &relative.selector;
    if selector.compounds.len() != selector.combinators.len() + 1 {
        return Some(false);
    }
    match relative.relation {
        QiCutCssCombinator::Descendant | QiCutCssCombinator::Child => {
            for candidate_index in subject_index + 1..nodes.len() {
                qicut_css_consume_selector_budget(budget)?;
                if !qicut_css_node_is_descendant_of(nodes, candidate_index, subject_index, budget)?
                {
                    break;
                }
                if relative.relation == QiCutCssCombinator::Child
                    && nodes[candidate_index].parent != Some(subject_index)
                {
                    continue;
                }
                if qicut_css_relative_selector_matches_at(
                    selector,
                    nodes,
                    candidate_index,
                    0,
                    budget,
                )? {
                    return Some(true);
                }
            }
        }
        QiCutCssCombinator::AdjacentSibling | QiCutCssCombinator::GeneralSibling => {
            let Some(parent) = subject.parent else {
                return Some(false);
            };
            for candidate_index in subject_index + 1..nodes.len() {
                qicut_css_consume_selector_budget(budget)?;
                if nodes[candidate_index].parent == Some(parent) {
                    let matches = qicut_css_relative_selector_matches_at(
                        selector,
                        nodes,
                        candidate_index,
                        0,
                        budget,
                    )?;
                    if matches || relative.relation == QiCutCssCombinator::AdjacentSibling {
                        return Some(matches);
                    }
                }
            }
        }
    }
    Some(false)
}

fn qicut_css_relative_selector_matches_at(
    selector: &QiCutCssSelector,
    nodes: &[QiCutOpenFilmNode],
    node_index: usize,
    compound_index: usize,
    budget: &mut usize,
) -> Option<bool> {
    qicut_css_consume_selector_budget(budget)?;
    let Some(node) = nodes.get(node_index) else {
        return Some(false);
    };
    if !qicut_css_compound_selector_matches_node(
        &selector.compounds[compound_index],
        nodes,
        node_index,
        budget,
    )? {
        return Some(false);
    }
    if compound_index + 1 == selector.compounds.len() {
        return Some(true);
    }
    let relation = selector.combinators[compound_index];
    match relation {
        QiCutCssCombinator::Descendant | QiCutCssCombinator::Child => {
            for candidate_index in node_index + 1..nodes.len() {
                qicut_css_consume_selector_budget(budget)?;
                if !qicut_css_node_is_descendant_of(nodes, candidate_index, node_index, budget)? {
                    break;
                }
                if relation == QiCutCssCombinator::Child
                    && nodes[candidate_index].parent != Some(node_index)
                {
                    continue;
                }
                if qicut_css_relative_selector_matches_at(
                    selector,
                    nodes,
                    candidate_index,
                    compound_index + 1,
                    budget,
                )? {
                    return Some(true);
                }
            }
        }
        QiCutCssCombinator::AdjacentSibling | QiCutCssCombinator::GeneralSibling => {
            let Some(parent) = node.parent else {
                return Some(false);
            };
            for candidate_index in node_index + 1..nodes.len() {
                qicut_css_consume_selector_budget(budget)?;
                if nodes[candidate_index].parent == Some(parent) {
                    let matches = qicut_css_relative_selector_matches_at(
                        selector,
                        nodes,
                        candidate_index,
                        compound_index + 1,
                        budget,
                    )?;
                    if matches || relation == QiCutCssCombinator::AdjacentSibling {
                        return Some(matches);
                    }
                }
            }
        }
    }
    Some(false)
}

fn qicut_css_node_is_descendant_of(
    nodes: &[QiCutOpenFilmNode],
    node_index: usize,
    ancestor_index: usize,
    budget: &mut usize,
) -> Option<bool> {
    let mut parent = nodes.get(node_index)?.parent;
    while let Some(parent_index) = parent {
        qicut_css_consume_selector_budget(budget)?;
        if parent_index == ancestor_index {
            return Some(true);
        }
        parent = nodes.get(parent_index)?.parent;
    }
    Some(false)
}

fn qicut_css_nth_formula_matches(a: i64, b: i64, position: usize) -> bool {
    let Ok(position) = i64::try_from(position) else {
        return false;
    };
    if a == 0 {
        return position == b;
    }
    let Some(difference) = position.checked_sub(b) else {
        return false;
    };
    let Some(iteration) = difference.checked_div(a) else {
        return false;
    };
    difference.checked_rem(a) == Some(0) && iteration >= 0
}

fn qicut_css_consume_selector_budget(budget: &mut usize) -> Option<()> {
    if *budget == 0 {
        return None;
    }
    *budget -= 1;
    Some(())
}

fn qicut_css_attribute_selector_matches(
    selector: &QiCutCssAttributeSelector<'_>,
    element: &QiCutOpenFilmElement,
) -> bool {
    let Some((_, actual)) = element
        .attrs
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case(&qicut_css_decode_escapes(selector.name)))
    else {
        return false;
    };
    let Some(operator) = selector.operator else {
        return true;
    };
    let expected = qicut_css_decode_escapes(selector.value);
    let (actual, expected) = if selector.insensitive {
        (actual.to_ascii_lowercase(), expected.to_ascii_lowercase())
    } else {
        (actual.clone(), expected)
    };
    match operator {
        QiCutCssAttributeOperator::Equals => actual == expected,
        QiCutCssAttributeOperator::Includes => actual
            .split_ascii_whitespace()
            .any(|token| token == expected),
        QiCutCssAttributeOperator::DashMatch => {
            actual == expected
                || actual
                    .strip_prefix(&expected)
                    .is_some_and(|suffix| suffix.starts_with('-'))
        }
        QiCutCssAttributeOperator::Prefix => actual.starts_with(&expected),
        QiCutCssAttributeOperator::Suffix => actual.ends_with(&expected),
        QiCutCssAttributeOperator::Substring => actual.contains(&expected),
    }
}

pub(super) fn qicut_css_specificity(selector: &QiCutCssSelector) -> (u8, u8, u8) {
    let mut ids = 0_u8;
    let mut classes = 0_u8;
    let mut tags = 0_u8;
    for compound in &selector.compounds {
        let bytes = compound.as_bytes();
        let mut cursor = 0;
        if bytes.first() == Some(&b'*') {
            cursor = 1;
        } else {
            while cursor < bytes.len() && !matches!(bytes[cursor], b'.' | b'#' | b'[' | b':') {
                cursor += 1;
            }
            if cursor > 0 {
                tags = tags.saturating_add(1);
            }
        }
        while cursor < bytes.len() {
            if bytes[cursor] == b':' {
                if let Some((pseudo, end)) = qicut_css_parse_pseudo_class(compound, cursor) {
                    match pseudo {
                        QiCutCssPseudoClass::NthChildOf { selectors, .. }
                        | QiCutCssPseudoClass::NthLastChildOf { selectors, .. }
                        | QiCutCssPseudoClass::NthOfTypeOf { selectors, .. }
                        | QiCutCssPseudoClass::NthLastOfTypeOf { selectors, .. } => {
                            classes = classes.saturating_add(1);
                            let (argument_ids, argument_classes, argument_tags) = selectors
                                .iter()
                                .map(qicut_css_specificity)
                                .max()
                                .unwrap_or_default();
                            ids = ids.saturating_add(argument_ids);
                            classes = classes.saturating_add(argument_classes);
                            tags = tags.saturating_add(argument_tags);
                        }
                        QiCutCssPseudoClass::Is(arguments)
                        | QiCutCssPseudoClass::Not(arguments) => {
                            let (argument_ids, argument_classes, argument_tags) = arguments
                                .iter()
                                .map(qicut_css_specificity)
                                .max()
                                .unwrap_or_default();
                            ids = ids.saturating_add(argument_ids);
                            classes = classes.saturating_add(argument_classes);
                            tags = tags.saturating_add(argument_tags);
                        }
                        QiCutCssPseudoClass::Has(arguments) => {
                            let (argument_ids, argument_classes, argument_tags) = arguments
                                .iter()
                                .map(|argument| qicut_css_specificity(&argument.selector))
                                .max()
                                .unwrap_or_default();
                            ids = ids.saturating_add(argument_ids);
                            classes = classes.saturating_add(argument_classes);
                            tags = tags.saturating_add(argument_tags);
                        }
                        QiCutCssPseudoClass::Where(_) => {}
                        _ => classes = classes.saturating_add(1),
                    }
                    cursor = end;
                    continue;
                }
                classes = classes.saturating_add(1);
            }
            match bytes[cursor] {
                b'#' => ids = ids.saturating_add(1),
                b'.' => classes = classes.saturating_add(1),
                b'[' => classes = classes.saturating_add(1),
                b':' => classes = classes.saturating_add(1),
                _ => {}
            }
            if bytes[cursor] == b'['
                && let Some(end) = qicut_css_attribute_selector_end(compound, cursor)
            {
                cursor = end + 1;
                continue;
            }
            cursor += 1;
            while cursor < bytes.len() && !matches!(bytes[cursor], b'.' | b'#' | b'[' | b':') {
                cursor += 1;
            }
        }
    }
    if selector.pseudo_element.is_some() {
        tags = tags.saturating_add(1);
    }
    (ids, classes, tags)
}
