use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
};

use super::qicut_openfilm_media_queries::qicut_openfilm_css_media_matches;

const QICUT_OPENFILM_MAX_STYLESHEET_BYTES: usize = 1024 * 1024;
const QICUT_OPENFILM_MAX_STYLESHEETS: usize = 64;
const QICUT_OPENFILM_MAX_IMPORT_DEPTH: usize = 8;
const QICUT_OPENFILM_MAX_STYLESHEET_DIAGNOSTICS: usize = 256;

#[derive(Clone, Debug)]
pub(super) struct QiCutOpenFilmCssDocument {
    pub(super) owner_document_path: String,
    pub(super) relative_path: String,
    pub(super) css: String,
}

#[derive(Clone, Debug)]
pub(super) enum QiCutOpenFilmStylesheetSource {
    Inline {
        css: String,
        line: u64,
    },
    Linked {
        href: String,
        media: Option<String>,
        line: u64,
    },
}

#[derive(Clone, Debug)]
pub(super) struct QiCutOpenFilmStylesheetDiagnostic {
    pub code: String,
    pub path: String,
    pub message: String,
}

#[derive(Default)]
struct QiCutOpenFilmStylesheetBudget {
    source_count: usize,
    source_bytes: usize,
}

struct QiCutOpenFilmStylesheetContext {
    project_root: PathBuf,
    document_path: String,
    viewport: (u32, u32),
    budget: QiCutOpenFilmStylesheetBudget,
    import_stack: Vec<PathBuf>,
    diagnostics: Vec<QiCutOpenFilmStylesheetDiagnostic>,
    documents: Vec<QiCutOpenFilmCssDocument>,
}

pub(super) fn qicut_load_openfilm_stylesheets(
    project_root: &Path,
    document_path: &str,
    document_dir: &Path,
    viewport: (u32, u32),
    sources: &[QiCutOpenFilmStylesheetSource],
) -> (
    String,
    Vec<QiCutOpenFilmCssDocument>,
    Vec<QiCutOpenFilmStylesheetDiagnostic>,
) {
    let mut context = QiCutOpenFilmStylesheetContext {
        project_root: project_root.to_path_buf(),
        document_path: document_path.to_owned(),
        viewport,
        budget: QiCutOpenFilmStylesheetBudget::default(),
        import_stack: Vec::new(),
        diagnostics: Vec::new(),
        documents: Vec::new(),
    };
    let css = qicut_load_stylesheet_sources(&mut context, document_dir, sources);
    (css, context.documents, context.diagnostics)
}

fn qicut_load_stylesheet_sources(
    context: &mut QiCutOpenFilmStylesheetContext,
    document_dir: &Path,
    sources: &[QiCutOpenFilmStylesheetSource],
) -> String {
    let mut output = String::new();
    for source in sources {
        match source {
            QiCutOpenFilmStylesheetSource::Inline { css, line } => {
                if !qicut_charge_stylesheet(&mut context.budget, css.len()) {
                    let (code, message) = if context.budget.source_count
                        >= QICUT_OPENFILM_MAX_STYLESHEETS
                    {
                        (
                            "stylesheet_count_limit_reached",
                            "The stylesheet import exceeds the 64-source limit; remaining stylesheets were skipped.",
                        )
                    } else {
                        (
                            "css_stylesheet_limit_reached",
                            "Inline and external stylesheets together exceed the 1 MiB native CSS import budget; remaining stylesheets were skipped.",
                        )
                    };
                    qicut_stylesheet_diagnostic(
                        &mut context.diagnostics,
                        code,
                        format!("{}:{line}", context.document_path),
                        message.to_owned(),
                    );
                    break;
                }
                context.documents.push(QiCutOpenFilmCssDocument {
                    owner_document_path: context.document_path.clone(),
                    relative_path: context.document_path.clone(),
                    css: css.clone(),
                });
                let expanded = qicut_expand_css_imports(context, document_dir, css, *line, 0);
                output.push_str(&expanded);
                output.push('\n');
            }
            QiCutOpenFilmStylesheetSource::Linked { href, media, line } => {
                if qicut_openfilm_css_media_matches(media.as_deref(), context.viewport)
                    != Some(true)
                {
                    qicut_stylesheet_diagnostic(
                        &mut context.diagnostics,
                        "stylesheet_media_not_applied",
                        format!("{}:{line}", context.document_path),
                        format!(
                            "Linked stylesheet `{href}` has a media condition that does not match or cannot be evaluated for the fixed native canvas and was skipped."
                        ),
                    );
                    continue;
                }
                if let Some(css) = qicut_load_css_file(context, document_dir, href, *line, 0) {
                    output.push_str(&css);
                    output.push('\n');
                }
            }
        }
    }
    output
}

fn qicut_load_css_file(
    context: &mut QiCutOpenFilmStylesheetContext,
    base_dir: &Path,
    href: &str,
    line: u64,
    import_depth: usize,
) -> Option<String> {
    let project_root = context.project_root.clone();
    let document_path = context.document_path.clone();
    if import_depth > QICUT_OPENFILM_MAX_IMPORT_DEPTH {
        qicut_stylesheet_diagnostic(
            &mut context.diagnostics,
            "stylesheet_import_depth_exceeded",
            format!("{document_path}:{line}"),
            format!(
                "Stylesheet `{href}` exceeds the {}-level local `@import` depth limit.",
                QICUT_OPENFILM_MAX_IMPORT_DEPTH
            ),
        );
        return None;
    }
    if context.budget.source_count >= QICUT_OPENFILM_MAX_STYLESHEETS {
        qicut_stylesheet_diagnostic(
            &mut context.diagnostics,
            "stylesheet_count_limit_reached",
            format!("{document_path}:{line}"),
            format!(
                "The stylesheet import exceeds the {}-file limit; this and later stylesheets were skipped.",
                QICUT_OPENFILM_MAX_STYLESHEETS
            ),
        );
        return None;
    }
    let path = match qicut_resolve_css_path(&project_root, base_dir, href) {
        Ok(path) => path,
        Err(reason) => {
            qicut_stylesheet_diagnostic(
                &mut context.diagnostics,
                "stylesheet_not_imported",
                format!("{document_path}:{line}"),
                format!("Stylesheet `{href}` was not loaded: {reason}."),
            );
            return None;
        }
    };
    if context.import_stack.contains(&path) {
        qicut_stylesheet_diagnostic(
            &mut context.diagnostics,
            "stylesheet_import_cycle",
            qicut_css_diagnostic_path(&project_root, &path, 1),
            "A cyclic CSS `@import` was skipped.".to_owned(),
        );
        return None;
    }
    let metadata = match fs::metadata(&path) {
        Ok(metadata) if metadata.is_file() => metadata,
        Ok(_) => {
            qicut_stylesheet_diagnostic(
                &mut context.diagnostics,
                "stylesheet_not_imported",
                format!("{document_path}:{line}"),
                format!("Stylesheet `{href}` is not a regular file."),
            );
            return None;
        }
        Err(error) => {
            qicut_stylesheet_diagnostic(
                &mut context.diagnostics,
                "stylesheet_not_imported",
                format!("{document_path}:{line}"),
                format!("Stylesheet `{href}` could not be inspected: {error}."),
            );
            return None;
        }
    };
    let length = usize::try_from(metadata.len()).unwrap_or(usize::MAX);
    let remaining = QICUT_OPENFILM_MAX_STYLESHEET_BYTES.saturating_sub(context.budget.source_bytes);
    if context.budget.source_count >= QICUT_OPENFILM_MAX_STYLESHEETS || length > remaining {
        qicut_stylesheet_diagnostic(
            &mut context.diagnostics,
            "css_stylesheet_limit_reached",
            qicut_css_diagnostic_path(&project_root, &path, 1),
            "Inline and external stylesheets together exceed the 1 MiB native CSS import budget; this stylesheet was skipped.".to_owned(),
        );
        return None;
    }
    let mut bytes = Vec::with_capacity(length.min(64 * 1024));
    let read = fs::File::open(&path).and_then(|file| {
        file.take(remaining.saturating_add(1) as u64)
            .read_to_end(&mut bytes)
    });
    if let Err(error) = read {
        qicut_stylesheet_diagnostic(
            &mut context.diagnostics,
            "stylesheet_not_imported",
            qicut_css_diagnostic_path(&project_root, &path, 1),
            format!("Stylesheet could not be read: {error}."),
        );
        return None;
    }
    if bytes.len() > remaining {
        qicut_stylesheet_diagnostic(
            &mut context.diagnostics,
            "css_stylesheet_limit_reached",
            qicut_css_diagnostic_path(&project_root, &path, 1),
            "The stylesheet grew beyond the remaining 1 MiB native CSS import budget while being read and was skipped.".to_owned(),
        );
        return None;
    }
    let css = match String::from_utf8(bytes) {
        Ok(css) => css,
        Err(error) => {
            qicut_stylesheet_diagnostic(
                &mut context.diagnostics,
                "stylesheet_not_imported",
                qicut_css_diagnostic_path(&project_root, &path, 1),
                format!("Stylesheet is not UTF-8: {error}."),
            );
            return None;
        }
    };
    if !qicut_charge_stylesheet(&mut context.budget, css.len()) {
        let (code, message) = if context.budget.source_count >= QICUT_OPENFILM_MAX_STYLESHEETS {
            (
                "stylesheet_count_limit_reached",
                "The stylesheet import exceeds the 64-source limit and was skipped.",
            )
        } else {
            (
                "css_stylesheet_limit_reached",
                "The stylesheet exceeded the 1 MiB native CSS import budget and was skipped.",
            )
        };
        qicut_stylesheet_diagnostic(
            &mut context.diagnostics,
            code,
            qicut_css_diagnostic_path(&project_root, &path, 1),
            message.to_owned(),
        );
        return None;
    }
    let relative_path = path
        .strip_prefix(&project_root)
        .map(|relative| relative.to_string_lossy().replace('\\', "/"))
        .unwrap_or_default();
    context.documents.push(QiCutOpenFilmCssDocument {
        owner_document_path: context.document_path.clone(),
        relative_path,
        css: css.clone(),
    });
    context.import_stack.push(path.clone());
    let css = css.strip_prefix('\u{feff}').unwrap_or(&css);
    let expanded = qicut_expand_css_imports(
        context,
        path.parent().unwrap_or(base_dir),
        css,
        line,
        import_depth,
    );
    context.import_stack.pop();
    Some(expanded)
}

fn qicut_expand_css_imports(
    context: &mut QiCutOpenFilmStylesheetContext,
    base_dir: &Path,
    css: &str,
    source_line: u64,
    import_depth: usize,
) -> String {
    let document_path = context.document_path.clone();
    let mut output = String::new();
    let mut cursor = 0;
    loop {
        let trivia_end = qicut_skip_css_trivia(css, cursor);
        if qicut_css_at_rule_at(css, trivia_end, "import") {
            let Some(statement_end) = qicut_css_statement_end(css, trivia_end) else {
                qicut_stylesheet_diagnostic(
                    &mut context.diagnostics,
                    "invalid_stylesheet_import",
                    format!("{document_path}:{source_line}"),
                    "A CSS `@import` rule has no terminating semicolon and was skipped.".to_owned(),
                );
                return output;
            };
            output.push_str(&css[cursor..trivia_end]);
            let statement = &css[trivia_end..statement_end];
            match qicut_parse_css_import(statement) {
                Ok((href, media))
                    if qicut_openfilm_css_media_matches(Some(&media), context.viewport)
                        == Some(true) =>
                {
                    if let Some(imported) =
                        qicut_load_css_file(context, base_dir, &href, source_line, import_depth + 1)
                    {
                        output.push_str(&imported);
                        output.push('\n');
                    }
                }
                Ok((href, _)) => qicut_stylesheet_diagnostic(
                    &mut context.diagnostics,
                    "stylesheet_import_media_not_applied",
                    format!("{document_path}:{source_line}"),
                    format!(
                        "CSS `@import` target `{href}` has a media condition that does not match or cannot be evaluated for the fixed native canvas and was skipped."
                    ),
                ),
                Err(reason) => qicut_stylesheet_diagnostic(
                    &mut context.diagnostics,
                    "invalid_stylesheet_import",
                    format!("{document_path}:{source_line}"),
                    format!("CSS `@import` was not converted: {reason}."),
                ),
            }
            cursor = statement_end + 1;
            continue;
        }
        if qicut_css_at_rule_at(css, trivia_end, "charset") {
            let Some(statement_end) = qicut_css_statement_end(css, trivia_end) else {
                qicut_stylesheet_diagnostic(
                    &mut context.diagnostics,
                    "invalid_stylesheet_charset",
                    format!("{document_path}:{source_line}"),
                    "A CSS `@charset` rule has no terminating semicolon and was skipped."
                        .to_owned(),
                );
                return output;
            };
            output.push_str(&css[cursor..trivia_end]);
            if !css[trivia_end..statement_end]
                .trim()
                .eq_ignore_ascii_case("@charset \"utf-8\"")
                && !css[trivia_end..statement_end]
                    .trim()
                    .eq_ignore_ascii_case("@charset 'utf-8'")
            {
                qicut_stylesheet_diagnostic(
                    &mut context.diagnostics,
                    "stylesheet_charset_not_supported",
                    format!("{document_path}:{source_line}"),
                    "Only UTF-8 CSS stylesheets can be read by the native importer.".to_owned(),
                );
            }
            cursor = statement_end + 1;
            continue;
        }
        output.push_str(&css[cursor..]);
        return output;
    }
}

fn qicut_parse_css_import(statement: &str) -> Result<(String, String), String> {
    let rest = statement
        .get("@import".len()..)
        .ok_or_else(|| "the rule is malformed".to_owned())?
        .trim_start();
    let (href, remaining) = if rest.starts_with('\'') || rest.starts_with('"') {
        qicut_parse_css_quoted_string(rest)?
    } else if rest
        .get(..4)
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case("url("))
    {
        let inner = rest
            .get(4..)
            .ok_or_else(|| "url() is malformed".to_owned())?;
        let close = qicut_css_function_end(inner)
            .ok_or_else(|| "url() has no closing parenthesis".to_owned())?;
        let value = inner[..close].trim();
        let (href, trailing) = if value.starts_with('\'') || value.starts_with('"') {
            qicut_parse_css_quoted_string(value)?
        } else if value.contains(['\'', '"', '(', ')']) {
            return Err("url() must contain one quoted or unquoted local path".to_owned());
        } else {
            (qicut_decode_css_escapes(value)?, "")
        };
        if !trailing.trim().is_empty() {
            return Err("url() contains text after its quoted path".to_owned());
        }
        (href, &inner[close + 1..])
    } else {
        return Err("expected a quoted path or url()".to_owned());
    };
    let media = remaining.trim().to_owned();
    Ok((href, media))
}

fn qicut_parse_css_quoted_string(value: &str) -> Result<(String, &str), String> {
    let quote = value
        .as_bytes()
        .first()
        .copied()
        .filter(|byte| matches!(byte, b'\'' | b'"'))
        .ok_or_else(|| "expected a quoted path".to_owned())?;
    let mut cursor = 1;
    let bytes = value.as_bytes();
    let mut raw_end = None;
    while cursor < bytes.len() {
        if bytes[cursor] == b'\\' {
            cursor += 1;
            if cursor < bytes.len() {
                cursor += value[cursor..].chars().next().map_or(1, char::len_utf8);
            }
        } else if bytes[cursor] == quote {
            raw_end = Some(cursor);
            break;
        } else {
            cursor += value[cursor..].chars().next().map_or(1, char::len_utf8);
        }
    }
    let end = raw_end.ok_or_else(|| "the quoted path is not closed".to_owned())?;
    let decoded = qicut_decode_css_escapes(&value[1..end])?;
    Ok((decoded, &value[end + 1..]))
}

pub(super) fn qicut_decode_css_escapes(value: &str) -> Result<String, String> {
    let mut output = String::with_capacity(value.len());
    let mut cursor = 0;
    while cursor < value.len() {
        let character = value[cursor..]
            .chars()
            .next()
            .ok_or_else(|| "the path contains invalid UTF-8".to_owned())?;
        if character != '\\' {
            output.push(character);
            cursor += character.len_utf8();
            continue;
        }
        cursor += character.len_utf8();
        let Some(escaped) = value[cursor..].chars().next() else {
            return Err("the path ends in an incomplete CSS escape".to_owned());
        };
        if escaped == '\n' || escaped == '\r' || escaped == '\u{c}' {
            return Err("line continuations in stylesheet paths are unsupported".to_owned());
        }
        if escaped.is_ascii_hexdigit() {
            let start = cursor;
            let mut end = cursor;
            while end < value.len() && end - start < 6 && value.as_bytes()[end].is_ascii_hexdigit()
            {
                end += 1;
            }
            let codepoint = u32::from_str_radix(&value[start..end], 16)
                .map_err(|_| "the path contains an invalid CSS hexadecimal escape".to_owned())?;
            let character = char::from_u32(codepoint)
                .filter(|character| *character != '\0')
                .unwrap_or('\u{fffd}');
            output.push(character);
            cursor = end;
            if let Some(whitespace) = value[cursor..].chars().next()
                && whitespace.is_ascii_whitespace()
            {
                cursor += whitespace.len_utf8();
                if whitespace == '\r' && value[cursor..].starts_with('\n') {
                    cursor += 1;
                }
            }
        } else {
            output.push(escaped);
            cursor += escaped.len_utf8();
        }
    }
    Ok(output)
}

pub(super) fn qicut_decode_css_value_escapes(value: &str) -> Result<String, String> {
    if !value.contains('\\') {
        return Ok(value.to_owned());
    }

    let mut output = String::with_capacity(value.len());
    let mut quote = None;
    let mut function_stack = Vec::new();
    let mut url_function_depth = 0_usize;
    let mut cursor = 0;
    while cursor < value.len() {
        let character = value[cursor..]
            .chars()
            .next()
            .ok_or_else(|| "the CSS value contains invalid UTF-8".to_owned())?;
        if let Some(active_quote) = quote {
            if character == '\\' {
                let end = qicut_css_escape_end(value, cursor)?;
                output.push_str(&value[cursor..end]);
                cursor = end;
                continue;
            }
            if character == active_quote {
                quote = None;
            }
            output.push(character);
            cursor += character.len_utf8();
            continue;
        }

        match character {
            '\'' | '"' => {
                quote = Some(character);
                output.push(character);
                cursor += character.len_utf8();
            }
            '(' => {
                let is_url_function = qicut_css_value_function_prefix_is_url(&output);
                function_stack.push(is_url_function);
                if is_url_function {
                    url_function_depth += 1;
                }
                output.push(character);
                cursor += character.len_utf8();
            }
            ')' => {
                if function_stack.pop().unwrap_or(false) {
                    url_function_depth = url_function_depth.saturating_sub(1);
                }
                output.push(character);
                cursor += character.len_utf8();
            }
            '\\' => {
                let end = qicut_css_escape_end(value, cursor)?;
                if url_function_depth > 0 {
                    // The local URL parser resolves escaped URL-path punctuation after it has
                    // separated the function's path from surrounding CSS tokens.
                    output.push_str(&value[cursor..end]);
                } else {
                    output.push_str(&qicut_decode_css_escapes(&value[cursor..end])?);
                }
                cursor = end;
            }
            _ => {
                output.push(character);
                cursor += character.len_utf8();
            }
        }
    }
    Ok(output)
}

fn qicut_css_value_function_prefix_is_url(value: &str) -> bool {
    let value = value.trim_end();
    let Some(start) = value.len().checked_sub(3) else {
        return false;
    };
    let (Some(prefix), Some(suffix)) = (value.get(..start), value.get(start..)) else {
        return false;
    };
    if !suffix.eq_ignore_ascii_case("url") {
        return false;
    }
    prefix.chars().next_back().is_none_or(|character| {
        !character.is_ascii_alphanumeric() && !matches!(character, '-' | '_')
    })
}

fn qicut_css_escape_end(value: &str, escape_start: usize) -> Result<usize, String> {
    if value.as_bytes().get(escape_start) != Some(&b'\\') {
        return Err("CSS escape parsing did not start at a backslash".to_owned());
    }
    let mut cursor = escape_start + 1;
    let escaped = value[cursor..]
        .chars()
        .next()
        .ok_or_else(|| "the CSS value ends with an incomplete escape".to_owned())?;
    if matches!(escaped, '\n' | '\r' | '\u{c}') {
        return Err("CSS escaped line continuations are unsupported".to_owned());
    }
    if escaped.is_ascii_hexdigit() {
        let digits_start = cursor;
        while cursor < value.len()
            && cursor - digits_start < 6
            && value.as_bytes()[cursor].is_ascii_hexdigit()
        {
            cursor += 1;
        }
        if let Some(whitespace) = value[cursor..].chars().next()
            && whitespace.is_ascii_whitespace()
        {
            cursor += whitespace.len_utf8();
            if whitespace == '\r' && value[cursor..].starts_with('\n') {
                cursor += 1;
            }
        }
    } else {
        cursor += escaped.len_utf8();
    }
    Ok(cursor)
}

pub(super) fn qicut_css_at_rule_at(css: &str, start: usize, name: &str) -> bool {
    let Some(rule) = css.get(start..) else {
        return false;
    };
    let prefix = format!("@{name}");
    rule.get(..prefix.len())
        .is_some_and(|candidate| candidate.eq_ignore_ascii_case(&prefix))
        && rule
            .as_bytes()
            .get(prefix.len())
            .is_none_or(|byte| byte.is_ascii_whitespace() || *byte == b';')
}

pub(super) fn qicut_skip_css_trivia(css: &str, mut cursor: usize) -> usize {
    let bytes = css.as_bytes();
    loop {
        while cursor < bytes.len() && bytes[cursor].is_ascii_whitespace() {
            cursor += 1;
        }
        if bytes.get(cursor..cursor + 2) != Some(b"/*") {
            return cursor;
        }
        let Some(end) = css[cursor + 2..].find("*/") else {
            return bytes.len();
        };
        cursor += end + 4;
    }
}

pub(super) fn qicut_css_statement_end(css: &str, start: usize) -> Option<usize> {
    let bytes = css.as_bytes();
    let mut quote = None;
    let mut escaped = false;
    let mut depth = 0_usize;
    for (index, byte) in bytes.iter().copied().enumerate().skip(start) {
        if escaped {
            escaped = false;
            continue;
        }
        if byte == b'\\' {
            escaped = true;
            continue;
        }
        if let Some(active_quote) = quote {
            if byte == active_quote {
                quote = None;
            }
            continue;
        }
        match byte {
            b'\'' | b'"' => quote = Some(byte),
            b'(' => depth = depth.checked_add(1)?,
            b')' => depth = depth.checked_sub(1)?,
            b';' if depth == 0 => return Some(index),
            _ => {}
        }
    }
    None
}

pub(super) fn qicut_css_function_end(value: &str) -> Option<usize> {
    let bytes = value.as_bytes();
    let mut quote = None;
    let mut escaped = false;
    let mut depth = 1_usize;
    for (index, byte) in bytes.iter().copied().enumerate() {
        if escaped {
            escaped = false;
            continue;
        }
        if byte == b'\\' {
            escaped = true;
            continue;
        }
        if let Some(active_quote) = quote {
            if byte == active_quote {
                quote = None;
            }
            continue;
        }
        match byte {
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

pub(super) fn qicut_resolve_css_path(
    project_root: &Path,
    base_dir: &Path,
    href: &str,
) -> Result<PathBuf, String> {
    if href.len() > 4096 {
        return Err("project-local paths are limited to 4096 UTF-8 bytes".to_owned());
    }
    let path_part = href
        .split_once('#')
        .map_or(href, |(path, _)| path)
        .split_once('?')
        .map_or_else(
            || href.split_once('#').map_or(href, |(path, _)| path),
            |(path, _)| path,
        );
    let decoded = qicut_percent_decode(path_part)?;
    let relative = Path::new(&decoded);
    if decoded.is_empty()
        || decoded.contains([':', '\\', '\0'])
        || decoded.starts_with("//")
        || relative.is_absolute()
        || relative.components().any(|component| {
            matches!(
                component,
                std::path::Component::RootDir | std::path::Component::Prefix(_)
            )
        })
    {
        return Err("only project-local relative files are supported".to_owned());
    }
    let canonical = fs::canonicalize(base_dir.join(relative))
        .map_err(|error| format!("the local file could not be resolved: {error}"))?;
    if !canonical.starts_with(project_root) || !canonical.is_file() {
        return Err(
            "the stylesheet resolves outside the OpenFilm project or is not a file".to_owned(),
        );
    }
    Ok(canonical)
}

fn qicut_percent_decode(value: &str) -> Result<String, String> {
    let bytes = value.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut cursor = 0;
    while cursor < bytes.len() {
        if bytes[cursor] == b'%' {
            if cursor + 2 >= bytes.len() {
                return Err("the stylesheet path contains an incomplete percent escape".to_owned());
            }
            let high = qicut_hex_value(bytes[cursor + 1]).ok_or_else(|| {
                "the stylesheet path contains an invalid percent escape".to_owned()
            })?;
            let low = qicut_hex_value(bytes[cursor + 2]).ok_or_else(|| {
                "the stylesheet path contains an invalid percent escape".to_owned()
            })?;
            decoded.push((high << 4) | low);
            cursor += 3;
        } else {
            decoded.push(bytes[cursor]);
            cursor += 1;
        }
    }
    String::from_utf8(decoded)
        .map_err(|_| "the stylesheet path is not valid UTF-8 after percent decoding".to_owned())
}

fn qicut_hex_value(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

fn qicut_charge_stylesheet(budget: &mut QiCutOpenFilmStylesheetBudget, byte_count: usize) -> bool {
    if budget.source_count >= QICUT_OPENFILM_MAX_STYLESHEETS {
        return false;
    }
    let Some(total) = budget.source_bytes.checked_add(byte_count) else {
        return false;
    };
    if total > QICUT_OPENFILM_MAX_STYLESHEET_BYTES {
        return false;
    }
    budget.source_bytes = total;
    budget.source_count = budget.source_count.saturating_add(1);
    true
}

fn qicut_css_diagnostic_path(root: &Path, path: &Path, line: u64) -> String {
    let path = path.strip_prefix(root).map_or_else(
        |_| path.to_string_lossy().into_owned(),
        |relative| relative.to_string_lossy().replace('\\', "/"),
    );
    format!("{path}:{line}")
}

fn qicut_stylesheet_diagnostic(
    diagnostics: &mut Vec<QiCutOpenFilmStylesheetDiagnostic>,
    code: &str,
    path: String,
    message: String,
) {
    if diagnostics.len() >= QICUT_OPENFILM_MAX_STYLESHEET_DIAGNOSTICS {
        return;
    }
    if diagnostics.len() + 1 == QICUT_OPENFILM_MAX_STYLESHEET_DIAGNOSTICS {
        diagnostics.push(QiCutOpenFilmStylesheetDiagnostic {
            code: "stylesheet_diagnostics_truncated".to_owned(),
            path,
            message: "CSS stylesheet diagnostics reached the 256-entry limit; additional entries were omitted.".to_owned(),
        });
        return;
    }
    diagnostics.push(QiCutOpenFilmStylesheetDiagnostic {
        code: code.to_owned(),
        path,
        message,
    });
}
