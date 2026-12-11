//! Bounded import of project-local CSS @font-face resources into QiCut-managed project storage.

use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, File},
    io::{Read, Write},
    path::{Path, PathBuf},
};

use qicut_project::{QiCutDiagnostic, QiCutFontStyle, QiCutProjectFont, QiCutProjectFontSource};
use sha2::{Digest, Sha256};
use tempfile::NamedTempFile;

use super::qicut_openfilm_stylesheets::{QiCutOpenFilmCssDocument, qicut_resolve_css_path};

const QICUT_OPENFILM_FONT_FACE_LIMIT: usize = 128;
const QICUT_OPENFILM_FONT_FILE_BYTES_LIMIT: u64 = 32 * 1024 * 1024;
const QICUT_OPENFILM_FONT_TOTAL_BYTES_LIMIT: u64 = 256 * 1024 * 1024;
const QICUT_OPENFILM_FONT_DIAGNOSTIC_LIMIT: usize = 256;
const QICUT_OPENFILM_FONT_SOURCE_LIMIT: usize = 256;

#[derive(Default)]
pub(super) struct QiCutOpenFilmFontBudget {
    faces: usize,
    total_bytes: u64,
    seen_face_rules: BTreeSet<String>,
    seen_sources: BTreeMap<String, String>,
}
pub(super) struct QiCutOpenFilmFontImport<'a> {
    pub(super) project_root: &'a Path,
    pub(super) documents: &'a [QiCutOpenFilmCssDocument],
    pub(super) viewport: (u32, u32),
    pub(super) project_fonts: &'a mut Vec<QiCutProjectFont>,
    pub(super) used_ids: &'a mut BTreeSet<String>,
    pub(super) budget: &'a mut QiCutOpenFilmFontBudget,
    pub(super) created_files: &'a mut QiCutOpenFilmFontFiles,
    pub(super) diagnostics: &'a mut Vec<QiCutDiagnostic>,
}
#[derive(Default)]
pub(super) struct QiCutOpenFilmFontFiles {
    created: Vec<PathBuf>,
    committed: bool,
}

impl QiCutOpenFilmFontFiles {
    pub(super) fn commit(mut self) -> Vec<PathBuf> {
        self.committed = true;
        std::mem::take(&mut self.created)
    }
}

impl Drop for QiCutOpenFilmFontFiles {
    fn drop(&mut self) {
        if !self.committed {
            for path in self.created.drain(..) {
                let _ = fs::remove_file(path);
            }
        }
    }
}

pub(super) fn qicut_import_openfilm_css_fonts(context: QiCutOpenFilmFontImport<'_>) {
    let QiCutOpenFilmFontImport {
        project_root,
        documents,
        viewport,
        project_fonts,
        used_ids,
        budget,
        created_files,
        diagnostics,
    } = context;
    for document in documents {
        let css = super::qicut_strip_css_comments(&document.css);
        let css = qicut_strip_font_rule_prelude(&css);
        let mut faces = Vec::new();
        qicut_collect_font_face_blocks(css, viewport, 0, &mut faces);
        for body in faces {
            let face_key = qicut_openfilm_font_face_key(
                &document.owner_document_path,
                &document.relative_path,
                body,
            );
            if !budget.seen_face_rules.insert(face_key) {
                continue;
            }
            budget.faces = budget.faces.saturating_add(1);
            if budget.faces > QICUT_OPENFILM_FONT_FACE_LIMIT {
                qicut_font_diagnostic(
                    diagnostics,
                    &document.relative_path,
                    "openfilm_font_face_limit_reached",
                    format!(
                        "OpenFilm CSS exceeds the {} local font-face import limit; later faces were skipped.",
                        QICUT_OPENFILM_FONT_FACE_LIMIT
                    ),
                );
                return;
            }
            let face = match qicut_parse_font_face(body) {
                Ok(face) => face,
                Err(message) => {
                    qicut_font_diagnostic(
                        diagnostics,
                        &document.relative_path,
                        "openfilm_font_face_not_imported",
                        message,
                    );
                    continue;
                }
            };
            let css_directory = project_root.join(
                Path::new(&document.relative_path)
                    .parent()
                    .unwrap_or_else(|| Path::new("")),
            );
            let mut source_failure = None;
            let mut imported = false;
            for source in face.sources.iter() {
                let source_path = match qicut_resolve_css_path(project_root, &css_directory, source)
                {
                    Ok(path) => path,
                    Err(message) => {
                        source_failure = Some(message);
                        continue;
                    }
                };
                let extension = source_path
                    .extension()
                    .and_then(|value| value.to_str())
                    .map(str::to_ascii_lowercase);
                let Some(extension) =
                    extension.filter(|value| matches!(value.as_str(), "ttf" | "otf"))
                else {
                    source_failure =
                        Some("only local TTF and OTF font sources are supported".to_owned());
                    continue;
                };
                let style_key = match face.style {
                    QiCutFontStyle::Normal => "normal",
                    QiCutFontStyle::Italic => "italic",
                    QiCutFontStyle::Oblique => "oblique",
                };
                let source_key = format!(
                    "{}|{}|{}|{}",
                    source_path.display(),
                    face.family.to_ascii_lowercase(),
                    face.weight,
                    style_key
                );
                let declaration = QiCutProjectFontSource {
                    document_path: document.owner_document_path.clone(),
                    stylesheet_path: document.relative_path.clone(),
                };
                if let Some(font_id) = budget.seen_sources.get(&source_key) {
                    if !qicut_attach_openfilm_font_source(project_fonts, font_id, declaration) {
                        qicut_font_diagnostic(
                            diagnostics,
                            &document.owner_document_path,
                            "openfilm_font_source_limit_reached",
                            format!(
                                "Font family {:?} exceeded the {} page declaration limit; later source-page labels were omitted.",
                                face.family, QICUT_OPENFILM_FONT_SOURCE_LIMIT
                            ),
                        );
                    }
                    imported = true;
                    break;
                }
                let bytes = match qicut_read_openfilm_font(&source_path, budget.total_bytes) {
                    Ok(bytes) => bytes,
                    Err(message) => {
                        source_failure = Some(message);
                        continue;
                    }
                };
                let mut database = fontdb::Database::new();
                database.load_font_data(bytes.clone());
                if database.faces().count() != 1 {
                    source_failure = Some(
                        "the font file must contain exactly one usable static face".to_owned(),
                    );
                    continue;
                }
                if budget.total_bytes.saturating_add(bytes.len() as u64)
                    > QICUT_OPENFILM_FONT_TOTAL_BYTES_LIMIT
                {
                    source_failure = Some(format!(
                        "OpenFilm project fonts exceed the {} MiB aggregate import limit",
                        QICUT_OPENFILM_FONT_TOTAL_BYTES_LIMIT / (1024 * 1024)
                    ));
                    continue;
                }
                match qicut_store_openfilm_font(
                    QiCutOpenFilmFontStore {
                        project_root,
                        project_fonts,
                        used_ids,
                        created_files,
                    },
                    &face,
                    &extension,
                    &bytes,
                    declaration,
                ) {
                    Ok(stored_font) => {
                        budget.seen_sources.insert(source_key, stored_font.font_id);
                        if stored_font.registered_new_file {
                            budget.total_bytes =
                                budget.total_bytes.saturating_add(bytes.len() as u64);
                        }
                        imported = true;
                        break;
                    }
                    Err(message) => source_failure = Some(message),
                }
            }
            if !imported {
                let detail = source_failure.unwrap_or_else(|| {
                    "no project-local URL source with a supported TTF or OTF file was declared"
                        .to_owned()
                });
                qicut_font_diagnostic(
                    diagnostics,
                    &document.relative_path,
                    "openfilm_font_source_not_imported",
                    format!("Font family {:?} was not imported: {detail}.", face.family),
                );
            }
        }
    }
}

fn qicut_openfilm_font_face_key(owner_path: &str, stylesheet_path: &str, body: &str) -> String {
    let mut digest = Sha256::new();
    digest.update(owner_path.as_bytes());
    digest.update([0]);
    digest.update(stylesheet_path.as_bytes());
    digest.update([0]);
    digest.update(body.as_bytes());
    format!("{:x}", digest.finalize())
}
struct QiCutOpenFilmFontFace {
    family: String,
    weight: u16,
    style: QiCutFontStyle,
    sources: Vec<String>,
}

struct QiCutOpenFilmFontStore<'a> {
    project_root: &'a Path,
    project_fonts: &'a mut Vec<QiCutProjectFont>,
    used_ids: &'a mut BTreeSet<String>,
    created_files: &'a mut QiCutOpenFilmFontFiles,
}

struct QiCutOpenFilmStoredFont {
    font_id: String,
    registered_new_file: bool,
}

fn qicut_strip_font_rule_prelude(css: &str) -> &str {
    let mut cursor = 0;
    loop {
        cursor = super::qicut_openfilm_stylesheets::qicut_skip_css_trivia(css, cursor);
        let is_import =
            super::qicut_openfilm_stylesheets::qicut_css_at_rule_at(css, cursor, "import");
        let is_charset =
            super::qicut_openfilm_stylesheets::qicut_css_at_rule_at(css, cursor, "charset");
        if !is_import && !is_charset {
            return &css[cursor..];
        }
        let Some(end) = super::qicut_openfilm_stylesheets::qicut_css_statement_end(css, cursor)
        else {
            return &css[cursor..];
        };
        cursor = end.saturating_add(1);
    }
}
fn qicut_collect_font_face_blocks<'a>(
    css: &'a str,
    viewport: (u32, u32),
    depth: usize,
    output: &mut Vec<&'a str>,
) {
    if depth > 8 || output.len() > QICUT_OPENFILM_FONT_FACE_LIMIT {
        return;
    }
    for (header, body) in super::qicut_css_blocks(css) {
        let rule = header.trim();
        if rule.eq_ignore_ascii_case("@font-face") {
            output.push(body);
        } else if let Some(condition) = rule
            .get(..6)
            .filter(|prefix| prefix.eq_ignore_ascii_case("@media"))
        {
            let condition = rule[condition.len()..].trim();
            if super::qicut_openfilm_media_queries::qicut_openfilm_css_media_matches(
                Some(condition),
                viewport,
            ) == Some(true)
            {
                qicut_collect_font_face_blocks(body, viewport, depth + 1, output);
            }
        }
        if output.len() > QICUT_OPENFILM_FONT_FACE_LIMIT {
            return;
        }
    }
}

fn qicut_parse_font_face(body: &str) -> Result<QiCutOpenFilmFontFace, String> {
    let declarations = super::qicut_parse_css_declarations(body);
    if let Some((name, _)) = declarations.iter().find(|(name, _)| {
        matches!(
            name.as_str(),
            "unicode-range"
                | "font-stretch"
                | "font-variation-settings"
                | "font-feature-settings"
                | "font-variant"
                | "size-adjust"
                | "ascent-override"
                | "descent-override"
                | "line-gap-override"
        )
    }) {
        return Err(format!(
            "@font-face descriptor `{name}` is not represented by the QiCut project font model."
        ));
    }
    let value = |name: &str| {
        declarations
            .iter()
            .rev()
            .find(|(property, _)| property.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.trim())
    };
    let family_value = value("font-family")
        .ok_or_else(|| "An @font-face rule has no static font-family descriptor.".to_owned())?;
    let family_raw = qicut_unquote_css_string(family_value)
        .ok_or_else(|| "An @font-face font-family descriptor is malformed.".to_owned())?;
    let family = super::qicut_openfilm_stylesheets::qicut_decode_css_escapes(family_raw)
        .map_err(|_| "An @font-face font-family contains an invalid CSS escape.".to_owned())?;
    if family.is_empty()
        || family.len() > 256
        || family.chars().any(char::is_control)
        || family.to_ascii_lowercase().contains("var(")
        || family.contains("${")
    {
        return Err(
            "An @font-face rule has an empty, dynamic, or out-of-range font-family.".to_owned(),
        );
    }
    let weight = match value("font-weight")
        .unwrap_or("normal")
        .to_ascii_lowercase()
        .as_str()
    {
        "normal" => 400,
        "bold" => 700,
        text => text
            .parse::<u16>()
            .ok()
            .filter(|weight| (1..=1000).contains(weight))
            .ok_or_else(|| {
                "Variable or non-numeric @font-face font-weight ranges are not supported."
                    .to_owned()
            })?,
    };
    let style_descriptor = value("font-style").unwrap_or("normal");
    if style_descriptor.split_ascii_whitespace().count() != 1 {
        return Err("Angled @font-face oblique values are not supported.".to_owned());
    }
    let style = match value("font-style")
        .unwrap_or("normal")
        .split_ascii_whitespace()
        .next()
        .unwrap_or("normal")
        .to_ascii_lowercase()
        .as_str()
    {
        "normal" => QiCutFontStyle::Normal,
        "italic" => QiCutFontStyle::Italic,
        "oblique" => QiCutFontStyle::Oblique,
        _ => {
            return Err(
                "Only normal, italic, and oblique @font-face styles are supported.".to_owned(),
            );
        }
    };
    let src = value("src")
        .ok_or_else(|| "An @font-face rule has no usable src descriptor.".to_owned())?;
    let sources = super::qicut_css_split_top_level(src, ',')
        .into_iter()
        .filter_map(qicut_parse_font_url_source)
        .collect::<Vec<_>>();
    if sources.is_empty() {
        return Err("An @font-face src must include a local url() TTF or OTF source.".to_owned());
    }
    Ok(QiCutOpenFilmFontFace {
        family,
        weight,
        style,
        sources,
    })
}

fn qicut_parse_font_url_source(source: &str) -> Option<String> {
    let lower = source.to_ascii_lowercase();
    let start = lower.find("url(")?.checked_add(4)?;
    let inner = source.get(start..)?;
    let close = super::qicut_openfilm_stylesheets::qicut_css_function_end(inner)?;
    let value = inner.get(..close)?.trim();
    if value.is_empty() {
        return None;
    }
    let raw = if let Some(quote) = value
        .chars()
        .next()
        .filter(|quote| matches!(quote, '\'' | '"'))
    {
        if !value.ends_with(quote) || value.len() < 2 {
            return None;
        }
        value.get(1..value.len() - 1)?
    } else {
        value
    };
    super::qicut_openfilm_stylesheets::qicut_decode_css_escapes(raw).ok()
}

fn qicut_unquote_css_string(value: &str) -> Option<&str> {
    let value = value.trim();
    let quote = value.chars().next()?;
    if !matches!(quote, '\'' | '"') {
        return Some(value);
    }
    if !value.ends_with(quote) || value.len() < 2 {
        return None;
    }
    value.get(1..value.len() - 1)
}

fn qicut_read_openfilm_font(path: &Path, total_bytes: u64) -> Result<Vec<u8>, String> {
    let metadata =
        fs::metadata(path).map_err(|error| format!("font file could not be inspected: {error}"))?;
    if !metadata.is_file()
        || metadata.len() == 0
        || metadata.len() > QICUT_OPENFILM_FONT_FILE_BYTES_LIMIT
    {
        return Err("font files must be between 1 byte and 32 MiB".to_owned());
    }
    if total_bytes >= QICUT_OPENFILM_FONT_TOTAL_BYTES_LIMIT {
        return Err("the aggregate project font import limit has been reached".to_owned());
    }
    let file =
        File::open(path).map_err(|error| format!("font file could not be opened: {error}"))?;
    let mut bytes = Vec::with_capacity(metadata.len().min(64 * 1024) as usize);
    file.take(QICUT_OPENFILM_FONT_FILE_BYTES_LIMIT + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| format!("font file could not be read: {error}"))?;
    if bytes.is_empty() || bytes.len() as u64 > QICUT_OPENFILM_FONT_FILE_BYTES_LIMIT {
        return Err("font file changed beyond the 32 MiB import limit while reading".to_owned());
    }
    Ok(bytes)
}

fn qicut_store_openfilm_font(
    context: QiCutOpenFilmFontStore<'_>,
    face: &QiCutOpenFilmFontFace,
    extension: &str,
    bytes: &[u8],
    source: QiCutProjectFontSource,
) -> Result<QiCutOpenFilmStoredFont, String> {
    let QiCutOpenFilmFontStore {
        project_root,
        project_fonts,
        used_ids,
        created_files,
    } = context;
    let mut digest = Sha256::new();
    digest.update(face.family.to_ascii_lowercase().as_bytes());
    digest.update([0]);
    digest.update(face.weight.to_le_bytes());
    digest.update([match face.style {
        QiCutFontStyle::Normal => 0,
        QiCutFontStyle::Italic => 1,
        QiCutFontStyle::Oblique => 2,
    }]);
    digest.update(bytes);
    let base_id = format!("font_openfilm_{:x}", digest.finalize());
    let mut id = base_id.clone();
    let mut suffix = 1_u32;
    while used_ids.contains(&id) && !project_fonts.iter().any(|font| font.id == id) {
        suffix = suffix.saturating_add(1);
        id = format!("{base_id}_{suffix}");
    }
    if qicut_attach_openfilm_font_source(project_fonts, &id, source.clone()) {
        return Ok(QiCutOpenFilmStoredFont {
            font_id: id,
            registered_new_file: false,
        });
    }
    if project_fonts.iter().any(|font| font.id == id) {
        return Err(format!(
            "OpenFilm font source limit reached for family {:?}",
            face.family
        ));
    }
    let relative_path = format!("media/fonts/{id}.{extension}");
    let requested_directory = project_root.join("media").join("fonts");
    fs::create_dir_all(&requested_directory)
        .map_err(|error| format!("QiCut managed font directory could not be created: {error}"))?;
    let font_directory = fs::canonicalize(&requested_directory)
        .map_err(|error| format!("QiCut managed font directory could not be resolved: {error}"))?;
    if !font_directory.starts_with(project_root) || !font_directory.is_dir() {
        return Err("QiCut managed font directory resolves outside the project".to_owned());
    }
    let destination = font_directory.join(format!("{id}.{extension}"));
    if destination.exists() {
        let canonical = fs::canonicalize(&destination)
            .map_err(|_| format!("managed font path is invalid: {relative_path}"))?;
        if !canonical.starts_with(&font_directory)
            || !canonical.is_file()
            || fs::read(&canonical).map_err(|error| error.to_string())? != bytes
        {
            return Err(format!(
                "managed font path already contains different content: {relative_path}"
            ));
        }
    } else {
        let mut temporary = NamedTempFile::new_in(&font_directory)
            .map_err(|error| format!("managed font staging file could not be created: {error}"))?;
        temporary
            .write_all(bytes)
            .and_then(|()| temporary.as_file().sync_all())
            .map_err(|error| format!("font data could not be staged: {error}"))?;
        match temporary.persist_noclobber(&destination) {
            Ok(_) => created_files.created.push(destination),
            Err(error) if destination.is_file() => {
                if fs::read(&destination).map_err(|read_error| read_error.to_string())? != bytes {
                    return Err(format!(
                        "managed font path already contains different content: {relative_path}"
                    ));
                }
                let _ = error.file.close();
            }
            Err(error) => {
                return Err(format!(
                    "managed font file could not be committed: {}",
                    error.error
                ));
            }
        }
    }
    project_fonts.push(QiCutProjectFont {
        id: id.clone(),
        relative_path,
        family: face.family.clone(),
        weight: face.weight,
        style: face.style,
        openfilm_sources: vec![source],
    });
    used_ids.insert(id.clone());
    Ok(QiCutOpenFilmStoredFont {
        font_id: id,
        registered_new_file: true,
    })
}

fn qicut_attach_openfilm_font_source(
    project_fonts: &mut [QiCutProjectFont],
    font_id: &str,
    source: QiCutProjectFontSource,
) -> bool {
    let Some(font) = project_fonts.iter_mut().find(|font| font.id == font_id) else {
        return false;
    };
    if font.openfilm_sources.iter().any(|existing| {
        existing.document_path == source.document_path
            && existing.stylesheet_path == source.stylesheet_path
    }) {
        return true;
    }
    if font.openfilm_sources.len() >= QICUT_OPENFILM_FONT_SOURCE_LIMIT {
        return false;
    }
    font.openfilm_sources.push(source);
    true
}

fn qicut_font_diagnostic(
    diagnostics: &mut Vec<QiCutDiagnostic>,
    path: &str,
    code: &str,
    message: String,
) {
    if diagnostics.len() >= QICUT_OPENFILM_FONT_DIAGNOSTIC_LIMIT {
        return;
    }
    diagnostics.push(QiCutDiagnostic {
        code: code.to_owned(),
        path: path.to_owned(),
        message,
    });
}
