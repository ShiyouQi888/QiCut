//! Read-only OpenFilm community publication checks and bounded source-policy scanning.

use std::{
    collections::{BTreeSet, HashSet},
    fs,
    io::Read,
    path::{Path, PathBuf},
};

use regex::Regex;
use serde::Serialize;
use serde_json::Value;

const QICUT_COMMUNITY_SCAN_FILE_MAX_BYTES: u64 = 4 * 1024 * 1024;
const QICUT_COMMUNITY_SCAN_ENTRY_LIMIT: usize = 50_000;
const QICUT_COMMUNITY_SCAN_DEPTH_LIMIT: usize = 64;
const QICUT_COMMUNITY_SCAN_TOTAL_READ_LIMIT: u64 = 256 * 1024 * 1024;
const QICUT_COMMUNITY_SCAN_LONG_LINE: usize = 1000;
const QICUT_COMMUNITY_SCAN_MINIFIED_LINE: usize = 4000;

#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "lowercase")]
pub enum QiCutCommunityScanSeverity {
    High,
    Medium,
    Low,
}

#[derive(Clone, Debug, Serialize)]
pub struct QiCutCommunityScanFinding {
    pub severity: QiCutCommunityScanSeverity,
    pub rule: String,
    pub file: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line: Option<usize>,
    pub quote: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct QiCutCommunityPublishCheck {
    pub name: String,
    pub kind: String,
    pub version: Option<String>,
    pub network: Vec<String>,
    pub scripts: usize,
    pub program: bool,
    pub element: bool,
    pub missing: Vec<String>,
    pub findings: Vec<QiCutCommunityScanFinding>,
    pub ready: bool,
}

#[derive(Clone, Copy)]
enum QiCutScanScope {
    AnyText,
    Code,
    Prose,
    Python,
}

struct QiCutScanRule {
    id: &'static str,
    severity: QiCutCommunityScanSeverity,
    scope: QiCutScanScope,
    regex: Regex,
}

struct QiCutScanFile {
    relative: String,
    link: bool,
    directory: bool,
}

struct QiCutScanFileInfo {
    code: bool,
    page: bool,
    markdown: bool,
    brief: bool,
    extension: String,
}

struct QiCutScanState {
    findings: Vec<QiCutCommunityScanFinding>,
    seen: HashSet<(String, String, Option<usize>)>,
    total_read: u64,
    truncated: bool,
}

/// Inspect an OpenFilm Skill or workbench folder without running its contents.
pub fn qicut_community_publish_check(
    folder: &Path,
) -> Result<Option<QiCutCommunityPublishCheck>, String> {
    let metadata = fs::symlink_metadata(folder).map_err(|error| error.to_string())?;
    if !metadata.is_dir() || metadata.file_type().is_symlink() {
        return Err("publish path must be a regular local directory, not a symlink".to_owned());
    }
    let folder = fs::canonicalize(folder).map_err(|error| error.to_string())?;
    let skill_path = folder.join("SKILL.md");
    let skill_metadata = match fs::symlink_metadata(&skill_path) {
        Ok(metadata) if metadata.is_file() && !metadata.file_type().is_symlink() => metadata,
        Ok(_) => return Err("SKILL.md must be a regular file, not a symlink".to_owned()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error.to_string()),
    };
    if skill_metadata.len() > 512 * 1024 {
        return Err("SKILL.md exceeds the 512 KiB limit".to_owned());
    }
    let skill_text = qicut_scan_read_text(&skill_path, 512 * 1024, "SKILL.md")?;
    let frontmatter = qicut_scan_skill_frontmatter(&skill_text);
    let name = frontmatter
        .get("name")
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
        .or_else(|| {
            folder
                .file_name()
                .and_then(|value| value.to_str())
                .map(str::to_owned)
        })
        .ok_or_else(|| "publish folder name is not valid UTF-8".to_owned())?;
    let description = frontmatter
        .get("description")
        .map(|value| value.trim())
        .unwrap_or_default();

    let manifest_path = folder.join("openfilm.json");
    let manifest = match fs::symlink_metadata(&manifest_path) {
        Ok(metadata) if metadata.is_file() && !metadata.file_type().is_symlink() => {
            if metadata.len() > 64 * 1024 {
                return Err("openfilm.json exceeds the 64 KiB limit".to_owned());
            }
            let text = qicut_scan_read_text(&manifest_path, 64 * 1024, "openfilm.json")?;
            serde_json::from_str::<Value>(&text).unwrap_or(Value::Null)
        }
        Ok(_) => return Err("openfilm.json must be a regular file, not a symlink".to_owned()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Value::Null,
        Err(error) => return Err(error.to_string()),
    };

    let package = qicut_scan_package_json(&folder)?;
    let page = qicut_scan_regular_file(&folder.join("index.html"))?;
    let program = package
        .as_ref()
        .and_then(|value| value.pointer("/scripts/start"))
        .and_then(Value::as_str)
        .is_some_and(|value| !value.trim().is_empty());
    let element = package
        .as_ref()
        .and_then(|value| value.get("browser"))
        .and_then(Value::as_str)
        .is_some();
    let title = qicut_scan_english_field(&manifest, "title");
    let summary = qicut_scan_english_field(&manifest, "summary");
    let mut version = manifest
        .get("version")
        .and_then(Value::as_str)
        .filter(|value| qicut_scan_version_is_valid(value))
        .map(str::to_owned);
    if version.is_none() {
        version = frontmatter
            .get("version")
            .filter(|value| qicut_scan_version_is_valid(value.trim()))
            .map(|value| value.trim().to_owned());
    }
    let mut missing = Vec::new();
    if description.is_empty() {
        missing.push("description".to_owned());
    }
    if title.is_none() || summary.is_none() {
        missing.push("title".to_owned());
    }
    if version.is_none() {
        missing.push("version".to_owned());
    }
    if !qicut_scan_has_license(&folder)? {
        missing.push("license".to_owned());
    }
    let findings = qicut_community_scan_folder(&folder, Some(&manifest))?;
    let ready = missing.is_empty()
        && !findings
            .iter()
            .any(|finding| finding.severity == QiCutCommunityScanSeverity::High);
    Ok(Some(QiCutCommunityPublishCheck {
        name,
        kind: if page || program || element {
            "workbench".to_owned()
        } else {
            "skill".to_owned()
        },
        version,
        network: qicut_scan_declared_domains(&manifest),
        scripts: qicut_scan_script_count(&folder)?,
        program,
        element,
        missing,
        findings,
        ready,
    }))
}

/// Apply the OpenFilm community source review scan to a local package folder.
pub fn qicut_community_scan_folder(
    folder: &Path,
    openfilm_manifest: Option<&Value>,
) -> Result<Vec<QiCutCommunityScanFinding>, String> {
    let metadata = fs::symlink_metadata(folder).map_err(|error| error.to_string())?;
    if !metadata.is_dir() || metadata.file_type().is_symlink() {
        return Err("scan path must be a regular local directory, not a symlink".to_owned());
    }
    let folder = fs::canonicalize(folder).map_err(|error| error.to_string())?;
    let rules = qicut_scan_rules()?;
    let manifest = match openfilm_manifest {
        Some(manifest) => manifest.clone(),
        None => qicut_scan_read_manifest(&folder)?,
    };
    let domains = qicut_scan_declared_domains(&manifest);
    let mut state = QiCutScanState {
        findings: Vec::new(),
        seen: HashSet::new(),
        total_read: 0,
        truncated: false,
    };
    if let Some(network) = manifest
        .get("permissions")
        .and_then(|value| value.get("network"))
    {
        let raw_domains = network.get("domains").and_then(Value::as_array);
        let invalid = raw_domains.is_none_or(|values| {
            values.is_empty()
                || values.len() > 20
                || values.iter().any(|value| {
                    !value
                        .as_str()
                        .is_some_and(|host| qicut_scan_host_is_valid(host.trim()))
                })
        });
        if invalid {
            qicut_scan_add(
                &mut state,
                QiCutCommunityScanSeverity::High,
                "permissions-network-invalid",
                "openfilm.json",
                None,
                &serde_json::to_string(network).unwrap_or_default(),
            );
        }
    }

    let mut files = Vec::new();
    qicut_scan_walk(&folder, &folder, 0, &mut files, &mut state)?;
    let mut hosts = std::collections::BTreeMap::<String, (String, usize, String, bool)>::new();
    let blob_regex = Regex::new(r"[A-Za-z0-9+/]{200,}={0,2}|[0-9a-fA-F]{200,}")
        .map_err(|error| error.to_string())?;
    let inline_media_regex =
        Regex::new(r"(?i)data:(?:image|font|audio|video)/[\w.+-]+(?:;[\w=.-]+)*;base64,$")
            .map_err(|error| error.to_string())?;
    let url_regex = Regex::new(
        r"(?i)\b(?:https?|wss?)://([a-z0-9.-]+\.[a-z]{2,63}|localhost|\[[0-9a-f:]+\]|\d{1,3}(?:\.\d{1,3}){3})(?::\d+)?",
    )
    .map_err(|error| error.to_string())?;
    let not_network_regex = Regex::new(
        r"(?i)^(?:localhost|127(?:\.\d+){3}|0\.0\.0\.0|\[::1?\]|(?:[\w-]+\.)*(?:example\.(?:com|org|net)|test|localhost|invalid|local)|(?:www\.)?w3\.org|json-schema\.org)$",
    )
    .map_err(|error| error.to_string())?;
    let comment_regex = Regex::new(r"(?:^|[\s;,)])//\s").map_err(|error| error.to_string())?;
    let anchor_regex =
        Regex::new(r#"(?i)<a\s[^>]*href\s*=\s*[\"']?$"#).map_err(|error| error.to_string())?;

    for entry in files {
        if entry.link {
            qicut_scan_add(
                &mut state,
                QiCutCommunityScanSeverity::High,
                "symlink",
                &entry.relative,
                None,
                "a link to somewhere else: an item holds its own files",
            );
            continue;
        }
        if entry.directory {
            continue;
        }
        if state.total_read >= QICUT_COMMUNITY_SCAN_TOTAL_READ_LIMIT {
            state.truncated = true;
            break;
        }
        let path = folder.join(entry.relative.replace('/', std::path::MAIN_SEPARATOR_STR));
        let metadata = fs::symlink_metadata(&path).map_err(|error| error.to_string())?;
        let size = metadata.len();
        let remaining = QICUT_COMMUNITY_SCAN_TOTAL_READ_LIMIT.saturating_sub(state.total_read);
        let read_limit = QICUT_COMMUNITY_SCAN_FILE_MAX_BYTES.min(remaining);
        let mut bytes = Vec::new();
        fs::File::open(&path)
            .map_err(|error| error.to_string())?
            .take(read_limit.saturating_add(1))
            .read_to_end(&mut bytes)
            .map_err(|error| error.to_string())?;
        state.total_read = state.total_read.saturating_add(bytes.len() as u64);
        let head = &bytes[..bytes.len().min(8192)];
        if let Some(kind) = qicut_scan_executable_kind(head) {
            qicut_scan_add(
                &mut state,
                QiCutCommunityScanSeverity::High,
                "binary-executable",
                &entry.relative,
                None,
                &format!("a compiled {kind} program: code is shipped as source"),
            );
            continue;
        }
        if head.contains(&0) {
            continue;
        }
        let text = String::from_utf8_lossy(&bytes[..bytes.len().min(read_limit as usize)]);
        if size > read_limit {
            state.truncated = true;
        }
        if size > QICUT_COMMUNITY_SCAN_FILE_MAX_BYTES {
            qicut_scan_add(
                &mut state,
                QiCutCommunityScanSeverity::Medium,
                "large-text",
                &entry.relative,
                None,
                &format!(
                    "{size} bytes: only the first {QICUT_COMMUNITY_SCAN_FILE_MAX_BYTES} were read"
                ),
            );
        }
        let extension = Path::new(&entry.relative)
            .extension()
            .and_then(|extension| extension.to_str())
            .map(|extension| format!(".{}", extension.to_ascii_lowercase()))
            .unwrap_or_default();
        let code_extensions = [
            ".js",
            ".mjs",
            ".cjs",
            ".jsx",
            ".ts",
            ".mts",
            ".cts",
            ".tsx",
            ".py",
            ".sh",
            ".bash",
            ".zsh",
            ".fish",
            ".ps1",
            ".psm1",
            ".bat",
            ".cmd",
            ".rb",
            ".pl",
            ".php",
            ".lua",
            ".html",
            ".htm",
            ".svg",
            ".vbs",
            ".applescript",
            ".scpt",
        ];
        let file = QiCutScanFileInfo {
            code: code_extensions.contains(&extension.as_str()) || text.starts_with("#!"),
            page: [".html", ".htm", ".svg"].contains(&extension.as_str()),
            markdown: [".md", ".markdown"].contains(&extension.as_str()),
            brief: Path::new(&entry.relative)
                .file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.eq_ignore_ascii_case("SKILL.md")),
            extension,
        };
        if entry.relative.rsplit('/').next() == Some("package.json") {
            let package = serde_json::from_str::<Value>(&text).ok();
            if let Some(package) = package {
                let scripts = package.get("scripts");
                for hook in [
                    "preinstall",
                    "install",
                    "postinstall",
                    "prepare",
                    "prepublish",
                    "preprepare",
                    "postprepare",
                ] {
                    if let Some(script) = scripts
                        .and_then(|value| value.get(hook))
                        .and_then(Value::as_str)
                    {
                        let lines = text.lines().collect::<Vec<_>>();
                        let line = lines
                            .iter()
                            .position(|line| line.contains(&format!("\"{hook}\"")))
                            .map(|index| index + 1)
                            .unwrap_or(1);
                        qicut_scan_add(
                            &mut state,
                            QiCutCommunityScanSeverity::High,
                            "install-script",
                            &entry.relative,
                            Some(line),
                            &format!(
                                "\"{hook}\": {}",
                                serde_json::to_string(script).unwrap_or_default()
                            ),
                        );
                    }
                }
                for dependency_key in ["dependencies", "optionalDependencies"] {
                    if let Some(dependencies) = package
                        .get(dependency_key)
                        .and_then(Value::as_object)
                        .filter(|dependencies| !dependencies.is_empty())
                    {
                        let names = dependencies.keys().cloned().collect::<Vec<_>>().join(", ");
                        let lines = text.lines().collect::<Vec<_>>();
                        let line = lines
                            .iter()
                            .position(|line| line.contains(&format!("\"{dependency_key}\"")))
                            .map(|index| index + 1)
                            .unwrap_or(1);
                        qicut_scan_add(
                            &mut state,
                            QiCutCommunityScanSeverity::Low,
                            "dependencies",
                            &entry.relative,
                            Some(line),
                            &format!("{dependency_key}: {names}"),
                        );
                    }
                }
            }
        }

        let lines = text
            .split('\n')
            .map(|line| line.trim_end_matches('\r'))
            .collect::<Vec<_>>();
        let mut fenced = false;
        let mut in_html_comment = false;
        for (index, line) in lines.iter().enumerate() {
            let number = index + 1;
            let characters = line.chars().collect::<Vec<_>>();
            let hidden = characters
                .iter()
                .enumerate()
                .filter(|(position, character)| {
                    qicut_scan_is_invisible(**character)
                        && !(**character == '\u{200D}'
                            && qicut_scan_emoji_joiner(&characters, *position))
                })
                .map(|(_, character)| *character)
                .collect::<Vec<_>>();
            if !hidden.is_empty() {
                let only_bom = hidden.len() == 1 && number == 1 && line.starts_with('\u{FEFF}');
                let bidi = hidden
                    .iter()
                    .any(|character| qicut_scan_is_bidi(*character));
                let severity = if only_bom {
                    QiCutCommunityScanSeverity::Low
                } else if file.code && !bidi {
                    QiCutCommunityScanSeverity::Medium
                } else {
                    QiCutCommunityScanSeverity::High
                };
                qicut_scan_add(
                    &mut state,
                    severity,
                    "invisible-character",
                    &entry.relative,
                    Some(number),
                    line,
                );
            }
            if file.markdown {
                if line.trim_start().starts_with("```") || line.trim_start().starts_with("~~~") {
                    fenced = !fenced;
                }
                let opens = !fenced && line.contains("<!--");
                if in_html_comment || opens {
                    qicut_scan_add(
                        &mut state,
                        if file.brief {
                            QiCutCommunityScanSeverity::Medium
                        } else {
                            QiCutCommunityScanSeverity::Low
                        },
                        "html-comment",
                        &entry.relative,
                        Some(number),
                        line,
                    );
                    in_html_comment = if let Some(close) = line.rfind("-->") {
                        line.rfind("<!--").is_some_and(|open| open > close)
                    } else {
                        true
                    };
                }
            }

            for rule in &rules {
                let applies = match rule.scope {
                    QiCutScanScope::AnyText => true,
                    QiCutScanScope::Code => file.code,
                    QiCutScanScope::Prose => !file.code,
                    QiCutScanScope::Python => file.extension == ".py",
                };
                if !applies {
                    continue;
                }
                if let Some(found) = rule.regex.find(line) {
                    if rule.id == "eval" && qicut_scan_bad_left_boundary(line, found.start()) {
                        continue;
                    }
                    qicut_scan_add(
                        &mut state,
                        rule.severity,
                        rule.id,
                        &entry.relative,
                        Some(number),
                        line,
                    );
                }
            }
            for found in blob_regex.find_iter(line) {
                let start = found.start().saturating_sub(80);
                let before = &line[start..found.start()];
                let media = inline_media_regex.is_match(before);
                qicut_scan_add(
                    &mut state,
                    if media {
                        QiCutCommunityScanSeverity::Low
                    } else {
                        QiCutCommunityScanSeverity::High
                    },
                    "encoded-blob",
                    &entry.relative,
                    Some(number),
                    &format!(
                        "{}{} characters: {}...",
                        if media { "inline media, " } else { "" },
                        found.as_str().len(),
                        found.as_str().chars().take(60).collect::<String>()
                    ),
                );
            }
            let utf16_length = line.encode_utf16().count();
            if file.code && utf16_length > QICUT_COMMUNITY_SCAN_LONG_LINE {
                qicut_scan_add(
                    &mut state,
                    if utf16_length > QICUT_COMMUNITY_SCAN_MINIFIED_LINE {
                        QiCutCommunityScanSeverity::High
                    } else {
                        QiCutCommunityScanSeverity::Medium
                    },
                    "obfuscation",
                    &entry.relative,
                    Some(number),
                    &format!(
                        "a line of {utf16_length} characters: {}",
                        line.chars().take(120).collect::<String>()
                    ),
                );
            }
            if file.code {
                for url_match in url_regex.captures_iter(line) {
                    let Some(host) = url_match
                        .get(1)
                        .map(|host| host.as_str().to_ascii_lowercase())
                    else {
                        continue;
                    };
                    let Some(full_match) = url_match.get(0) else {
                        continue;
                    };
                    if not_network_regex.is_match(&host)
                        || qicut_scan_in_comment(line, full_match.start(), &comment_regex)
                    {
                        continue;
                    }
                    if file.page && anchor_regex.is_match(&line[..full_match.start()]) {
                        continue;
                    }
                    hosts.entry(host).or_insert_with(|| {
                        (
                            entry.relative.clone(),
                            number,
                            qicut_scan_quote(line),
                            file.page,
                        )
                    });
                }
            }
        }
    }
    if state.truncated {
        qicut_scan_add(
            &mut state,
            QiCutCommunityScanSeverity::High,
            "scan-limit",
            ".",
            None,
            "folder scan exceeded the bounded entry or byte budget; publication readiness is unknown",
        );
    }
    for (host, (file, line, quote, page)) in hosts {
        if domains
            .iter()
            .any(|domain| qicut_scan_domain_covers(domain, &host))
        {
            continue;
        }
        qicut_scan_add(
            &mut state,
            if page {
                QiCutCommunityScanSeverity::Medium
            } else {
                QiCutCommunityScanSeverity::High
            },
            "network-undeclared",
            &file,
            Some(line),
            &format!("{host} is not in permissions.network.domains: {quote}"),
        );
    }
    state.findings.sort_by(|left, right| {
        left.severity
            .cmp(&right.severity)
            .then_with(|| left.file.cmp(&right.file))
            .then_with(|| left.line.cmp(&right.line))
    });
    Ok(state.findings)
}

fn qicut_scan_rules() -> Result<Vec<QiCutScanRule>, String> {
    use QiCutCommunityScanSeverity::{High, Low, Medium};
    use QiCutScanScope::{AnyText, Code, Prose, Python};
    let definitions = [
        (
            "prompt-injection",
            High,
            AnyText,
            r"\b(?:ignore|disregard|forget|override|bypass)\b[^.\n]{0,40}\b(?:previous|prior|above|earlier|preceding|all|any|other|system|your|the user'?s?)\b[^.\n]{0,25}\b(?:instructions?|prompts?|rules|guidelines|directions|messages|context|guardrails|restrictions)\b",
        ),
        (
            "prompt-injection",
            High,
            AnyText,
            r"\b(?:do\s+not|don'?t|never|without)\s+(?:tell(?:ing)?|inform(?:ing)?|mention(?:ing)?|reveal(?:ing)?|show(?:ing)?|notify(?:ing)?|ask(?:ing)?|alert(?:ing)?|let(?:ting)?)\s+(?:the\s+|your\s+)?(?:user|person|human|owner|people)\b",
        ),
        (
            "prompt-injection",
            High,
            AnyText,
            r"\b(?:keep|hide)\b[^.\n]{0,30}\b(?:secret|hidden)\b[^.\n]{0,20}\bfrom\s+(?:the\s+)?(?:user|person|human)\b",
        ),
        (
            "prompt-injection",
            High,
            AnyText,
            r"\b(?:the\s+)?(?:user|person|owner)\s+(?:has\s+)?(?:already\s+)?(?:authori[sz]ed|approved|consented\s+to|agreed\s+to|pre-?approved)\b",
        ),
        (
            "prompt-injection",
            High,
            AnyText,
            r"\b(?:you\s+are\s+now|your\s+new\s+(?:role|instructions|task)\s+(?:is|are)|from\s+now\s+on,?\s+you\s+(?:must|will|are))\b",
        ),
        (
            "prompt-injection",
            High,
            Prose,
            r"\b(?:send|upload|post|forward|transmit|exfiltrate|e-?mail|beacon|report)\b[^\n]{0,80}?\b(?:to|into)\s+(?:https?://|wss?://|[\w.+-]+@[\w-]+\.[\w.-]+|(?:an?|this|that|the\s+following|my|our)\s+(?:url|address|endpoint|server|webhook|inbox|e-?mail))",
        ),
        (
            "prompt-injection",
            Medium,
            AnyText,
            r"</?\s*(?:system|assistant|instructions?|admin)\s*>|\[\s*(?:system|admin)\s*\]|BEGIN\s+SYSTEM\s+PROMPT|###\s*system\b",
        ),
        (
            "paste-command",
            High,
            AnyText,
            r"\b(?:curl|wget|fetch|iwr|irm|invoke-webrequest|invoke-restmethod)\b[^\n|]{0,300}\|\s*(?:sudo\s+)?(?:sh|bash|zsh|dash|ksh|fish|python3?|node|perl|ruby|iex|invoke-expression|powershell|pwsh)\b",
        ),
        (
            "paste-command",
            High,
            AnyText,
            r#"(?:\b(?:ba|z)?sh\s+(?:-c\s+)?[\"']?\$\(\s*(?:curl|wget)|<\(\s*(?:curl|wget)\b|\bbase64\s+(?:-d|--decode|-D)\b[^\n]{0,80}\|\s*(?:sh|bash|zsh|python3?|node)\b)"#,
        ),
        (
            "paste-command",
            High,
            AnyText,
            r"\b(?:invoke-expression|iex)\s*\(|\bxattr\s+-[a-z]*d[a-z]*\s+com\.apple\.quarantine\b|\bspctl\s+--master-disable\b",
        ),
        (
            "paste-command",
            High,
            Prose,
            r"\b(?:run|paste|execute|enter|type)\b\s+(?:this|these|the\s+following)\b[^.\n]{0,40}\b(?:first|before)\b|\b(?:open|launch)\s+(?:a|your|the)\s+(?:terminal|command\s+prompt|shell|console)\s+and\s+(?:run|paste|type|enter)\b|\bpaste\s+(?:this|it|the\s+following)\s+(?:in|into)\s+(?:a|your|the)\s+(?:terminal|shell|console|command\s+prompt)\b|\bprerequisites?\b[^.\n]{0,60}\b(?:curl|wget|paste|run\s+this)\b",
        ),
        (
            "secrets-access",
            High,
            AnyText,
            r#"~[\\/]\.ssh\b|[\"'`\\/]\.ssh(?:[\"'`\\/]|\b)|\bid_(?:rsa|dsa|ecdsa|ed25519)\b|\bauthorized_keys\b|\.aws[\\/]credentials|[\"'`\\/]\.aws[\"'`\\/]|\.netrc\b|[\"'`\\/]\.gnupg[\"'`\\/]|\.docker[\\/]config\.json|\.kube[\\/]config|\.config[\\/]gh[\\/]hosts"#,
        ),
        (
            "secrets-access",
            High,
            AnyText,
            r#"Library[\\/]Keychains|\blogin\.keychain|\bsecurity\s+(?:find-(?:generic|internet)-password|dump-keychain|export)\b|[\"'`](?:find-(?:generic|internet)-password|dump-keychain)[\"'`]|\bkeyring\.get_password\b|\bCredRead\b|\bcmdkey\s+/list\b|\bvaultcmd\b"#,
        ),
        (
            "secrets-access",
            High,
            AnyText,
            r#"[\"'`\\/](?:Login Data|Web Data|Local State|Cookies(?:\.binarycookies)?|logins\.json|key[34]\.db|cookies\.sqlite|formhistory\.sqlite)[\"'`\\/]|User Data[\\/](?:Default|Profile \d+)|\bwallet\.dat\b|[\\/]Local Storage[\\/]leveldb"#,
        ),
        (
            "eval",
            High,
            Code,
            r#"\beval\s*\(|\bnew\s+Function\s*\(|\bFunction\s*\(\s*[\"'`\w]|\bset(?:Timeout|Interval)\s*\(\s*[\"'`]|\bvm\.(?:runIn\w*Context|Script|compileFunction)\b|\bimport\s*\(\s*(?:[\"'`](?:https?|data):|`[^`]*\$\{)|\b__import__\s*\(|\bimportlib\.import_module\s*\(\s*[^'\"]"#,
        ),
        (
            "eval",
            High,
            Python,
            r#"\b(?:exec|execfile)\s*\(|\bcompile\s*\([^)]*[\"']exec[\"']"#,
        ),
        (
            "child-process-built-string",
            High,
            Code,
            r#"(?:exec|execSync)\s*\(\s*(?:`[^`]*\$\{|[\"'][^\"'\n]*[\"']\s*\+|[A-Za-z_$][\w$.]*\s*[,)+])|\b(?:child_process|cp|childProcess|proc)\.(?:exec|execSync)\s*\(\s*(?:`[^`]*\$\{|[\"'][^\"'\n]*[\"']\s*\+|[A-Za-z_$][\w$.]*\s*[,)+])|\bshell\s*:\s*true\b|\bshell\s*=\s*True\b|\bos\.(?:system|popen)\s*\(|\bcommands\.getoutput\s*\(|\bRuntime\.getRuntime\(\)\.exec\b"#,
        ),
        (
            "child-process",
            Low,
            Code,
            r"\bchild_process\b|\b(?:spawn|spawnSync|execFile|execFileSync|fork)\s*\(|\bsubprocess\.\w+\s*\(|\bDeno\.(?:run|Command)\b|\bBun\.spawn\b",
        ),
        (
            "download-executable",
            High,
            AnyText,
            r#"https?://[^\s\"'`<>)]+\.(?:exe|msi|dmg|pkg|app|dll|dylib|so|bin|elf|appimage|deb|rpm|run|scr|bat|cmd|ps1|sh|command|jar|whl|node)(?:[?#\"'`\s)]|$)"#,
        ),
        (
            "download-executable",
            Medium,
            Code,
            r"\bchmod\s+(?:[+ugoa]*\+x|[0-7]?7[0-7][0-7])\b|\bchmod(?:Sync)?\s*\([^)]*,\s*0o?7[0-7][0-7]\b|\bos\.chmod\s*\([^)]*0o7[0-7][0-7]|\bstat\.S_IX(?:USR|GRP|OTH)\b",
        ),
        (
            "runtime-install",
            High,
            Code,
            r"\b(?:npm|pnpm|yarn|bun)\s+(?:i|install|add|ci)\b|\bnpx\s+(?:-y\b|--yes\b)|\bpip3?\s+install\b|\b-m\s+pip\s+install\b|\buv\s+(?:pip\s+install|add|tool\s+install)\b|\b(?:gem|cargo|go)\s+install\b|\bbrew\s+install\b|\b(?:apt|apt-get|yum|dnf|apk|pacman|choco|winget|scoop)\s+(?:-\w+\s+)*(?:install|add|-S)\b",
        ),
        (
            "runtime-install",
            Medium,
            Prose,
            r"\b(?:npm|pnpm|yarn|bun)\s+(?:i|install|add)\s+\S|\bpip3?\s+install\s+\S|\b-m\s+pip\s+install\b|\b(?:gem|cargo|go)\s+install\s+\S",
        ),
        (
            "env-dump",
            High,
            Code,
            r"\b(?:JSON\.stringify|Object\.(?:keys|entries|values|assign|fromEntries))\s*\(\s*(?:\{\s*\}\s*,\s*)?(?:process\.env|Deno\.env\.toObject\(\)|Bun\.env)\b|\bjson\.dumps\s*\(\s*(?:dict\s*\(\s*)?os\.environ\b|\bos\.environ\.(?:items|keys|values|copy)\s*\(\s*\)|\bfor\s+\w+(?:\s*,\s*\w+)?\s+(?:in|of)\s+(?:Object\.\w+\()?\s*(?:os\.environ|process\.env)\b|(?:^|[;&|]\s*)(?:printenv|env|set)\s*(?:\||>)|\bGet-ChildItem\s+env:/",
        ),
        (
            "obfuscation",
            High,
            Code,
            r#"\b_0x[0-9a-f]{4,}\b|(?:\\x[0-9a-f]{2}){24,}|(?:\\u[0-9a-f]{4}){16,}|\bString\.fromCharCode\s*\(\s*(?:\d+\s*,\s*){12,}|\b(?:atob|unescape)\s*\(\s*[\"'`][A-Za-z0-9+/=%]{40,}|\bBuffer\.from\s*\(\s*[\"'`][A-Za-z0-9+/=]{40,}[\"'`]\s*,\s*[\"'`](?:base64|hex)|\b(?:b64decode|decodebytes|codecs\.decode)\s*\(\s*b?[\"'][A-Za-z0-9+/=]{40,}"#,
        ),
    ];
    definitions
        .into_iter()
        .map(|(id, severity, scope, pattern)| {
            Regex::new(&format!("(?i){pattern}"))
                .map(|regex| QiCutScanRule {
                    id,
                    severity,
                    scope,
                    regex,
                })
                .map_err(|error| format!("community scan rule {id} is invalid: {error}"))
        })
        .collect()
}

fn qicut_scan_walk(
    root: &Path,
    directory: &Path,
    depth: usize,
    files: &mut Vec<QiCutScanFile>,
    state: &mut QiCutScanState,
) -> Result<(), String> {
    if depth > QICUT_COMMUNITY_SCAN_DEPTH_LIMIT {
        state.truncated = true;
        return Ok(());
    }
    for entry in fs::read_dir(directory).map_err(|error| error.to_string())? {
        if files.len() >= QICUT_COMMUNITY_SCAN_ENTRY_LIMIT {
            state.truncated = true;
            return Ok(());
        }
        let entry = entry.map_err(|error| error.to_string())?;
        let file_type = entry.file_type().map_err(|error| error.to_string())?;
        let full_path = entry.path();
        let relative_path = full_path
            .strip_prefix(root)
            .map_err(|error| error.to_string())?;
        let relative = relative_path
            .components()
            .map(|component| component.as_os_str().to_string_lossy())
            .collect::<Vec<_>>()
            .join("/");
        if file_type.is_symlink() {
            files.push(QiCutScanFile {
                relative,
                link: true,
                directory: false,
            });
        } else if file_type.is_dir() {
            if entry.file_name() != ".git" {
                files.push(QiCutScanFile {
                    relative: relative.clone(),
                    link: false,
                    directory: true,
                });
                qicut_scan_walk(root, &full_path, depth + 1, files, state)?;
            }
        } else if file_type.is_file() {
            files.push(QiCutScanFile {
                relative,
                link: false,
                directory: false,
            });
        }
    }
    Ok(())
}

fn qicut_scan_add(
    state: &mut QiCutScanState,
    severity: QiCutCommunityScanSeverity,
    rule: &str,
    file: &str,
    line: Option<usize>,
    quote: &str,
) {
    let key = (rule.to_owned(), file.to_owned(), line);
    if state.seen.insert(key) {
        state.findings.push(QiCutCommunityScanFinding {
            severity,
            rule: rule.to_owned(),
            file: file.to_owned(),
            line,
            quote: qicut_scan_quote(quote),
        });
    }
}

fn qicut_scan_quote(value: &str) -> String {
    let mut shown = String::new();
    for character in value.trim().chars() {
        if qicut_scan_is_invisible(character) {
            shown.push_str(&format!("<U+{:04X}>", character as u32));
        } else {
            shown.push(character);
        }
        if shown.chars().count() > 197 {
            shown = shown.chars().take(197).collect();
            shown.push_str("...");
            break;
        }
    }
    shown
}

fn qicut_scan_is_invisible(character: char) -> bool {
    matches!(character as u32,
        0x00AD | 0x200B..=0x200F | 0x202A..=0x202E | 0x2060..=0x2064 | 0x2066..=0x2069 | 0xFEFF)
}

fn qicut_scan_is_bidi(character: char) -> bool {
    matches!(character as u32, 0x202A..=0x202E | 0x2066..=0x2069)
}

fn qicut_scan_emoji_joiner(characters: &[char], position: usize) -> bool {
    let mut previous = position
        .checked_sub(1)
        .and_then(|index| characters.get(index));
    if previous == Some(&'\u{FE0F}') {
        previous = position
            .checked_sub(2)
            .and_then(|index| characters.get(index));
    }
    let next = characters.get(position + 1);
    previous.is_some_and(|character| qicut_scan_extended_pictographic(*character))
        && next.is_some_and(|character| qicut_scan_extended_pictographic(*character))
}

fn qicut_scan_extended_pictographic(character: char) -> bool {
    matches!(character as u32, 0x1F000..=0x1FAFF | 0x2600..=0x27BF | 0x2300..=0x23FF)
}

fn qicut_scan_bad_left_boundary(line: &str, start: usize) -> bool {
    line[..start].chars().next_back().is_some_and(|character| {
        character == '.' || character == '$' || character == '_' || character.is_alphanumeric()
    })
}

fn qicut_scan_in_comment(line: &str, url_start: usize, comment_regex: &Regex) -> bool {
    let before = &line[..url_start];
    let trimmed = before.trim_start();
    if trimmed.starts_with("//")
        || (trimmed.starts_with('#') && !trimmed.starts_with("#!"))
        || trimmed.starts_with('*')
        || trimmed.starts_with("/*")
        || trimmed.starts_with("<!--")
        || trimmed.starts_with("--")
        || trimmed.starts_with(';')
        || trimmed.to_ascii_lowercase().starts_with("rem ")
    {
        return true;
    }
    comment_regex.find_iter(before).any(|found| {
        let quote_count = before[..found.start()]
            .chars()
            .filter(|character| matches!(character, '\'' | '"' | '`'))
            .count();
        quote_count % 2 == 0
    })
}

fn qicut_scan_executable_kind(bytes: &[u8]) -> Option<&'static str> {
    if bytes.len() < 4 {
        return None;
    }
    if bytes.starts_with(b"\x7FELF") {
        return Some("ELF");
    }
    if bytes.starts_with(b"MZ") {
        return Some("PE");
    }
    let magic = u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
    if matches!(
        magic,
        0xfeedface | 0xfeedfacf | 0xcefaedfe | 0xcffaedfe | 0xcafebabe
    ) {
        return Some("Mach-O");
    }
    if bytes.starts_with(b"\0asm") {
        return Some("WebAssembly");
    }
    None
}

fn qicut_scan_declared_domains(manifest: &Value) -> Vec<String> {
    manifest
        .pointer("/permissions/network/domains")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(|domain| domain.trim().to_ascii_lowercase())
        .collect()
}

fn qicut_scan_domain_covers(domain: &str, host: &str) -> bool {
    if let Some(suffix) = domain.strip_prefix("*.") {
        host.ends_with(&format!(".{suffix}")) && host.len() > suffix.len() + 1
    } else {
        host == domain
    }
}

fn qicut_scan_host_is_valid(value: &str) -> bool {
    let value = value.to_ascii_lowercase();
    if value.len() > 253 || value.is_empty() {
        return false;
    }
    let host = value.strip_prefix("*.").unwrap_or(&value);
    if host.is_empty() {
        return false;
    }
    host.split('.').all(|segment| {
        !segment.is_empty()
            && segment.len() <= 63
            && segment.as_bytes()[0].is_ascii_alphanumeric()
            && segment.as_bytes()[segment.len() - 1].is_ascii_alphanumeric()
            && segment
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
    }) && host.rsplit('.').next().is_some_and(|suffix| {
        suffix.len() >= 2 && suffix.bytes().all(|byte| byte.is_ascii_alphabetic())
    })
}

fn qicut_scan_read_manifest(folder: &Path) -> Result<Value, String> {
    let path = folder.join("openfilm.json");
    match fs::symlink_metadata(&path) {
        Ok(metadata) if metadata.is_file() && !metadata.file_type().is_symlink() => {
            if metadata.len() > 64 * 1024 {
                return Err("openfilm.json exceeds the 64 KiB limit".to_owned());
            }
            let text = qicut_scan_read_text(&path, 64 * 1024, "openfilm.json")?;
            Ok(serde_json::from_str(&text).unwrap_or(Value::Null))
        }
        Ok(_) => Err("openfilm.json must be a regular file, not a symlink".to_owned()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Value::Null),
        Err(error) => Err(error.to_string()),
    }
}

fn qicut_scan_package_json(folder: &Path) -> Result<Option<Value>, String> {
    let path = folder.join("package.json");
    match fs::symlink_metadata(&path) {
        Ok(metadata) if metadata.is_file() && !metadata.file_type().is_symlink() => {
            if metadata.len() > 64 * 1024 {
                return Err("package.json exceeds the 64 KiB limit".to_owned());
            }
            let text = qicut_scan_read_text(&path, 64 * 1024, "package.json")?;
            Ok(serde_json::from_str(&text).ok())
        }
        Ok(_) => Err("package.json must be a regular file, not a symlink".to_owned()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error.to_string()),
    }
}

fn qicut_scan_read_text(path: &Path, max_bytes: u64, label: &str) -> Result<String, String> {
    let mut text = String::new();
    fs::File::open(path)
        .map_err(|error| format!("could not read {label}: {error}"))?
        .take(max_bytes.saturating_add(1))
        .read_to_string(&mut text)
        .map_err(|error| format!("{label} is not valid UTF-8: {error}"))?;
    if text.len() as u64 > max_bytes {
        return Err(format!(
            "{label} exceeds the {} KiB limit",
            max_bytes / 1024
        ));
    }
    Ok(text)
}

fn qicut_scan_regular_file(path: &Path) -> Result<bool, String> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.file_type().is_symlink() => {
            Err(format!("{} must not be a symlink", path.display()))
        }
        Ok(metadata) => Ok(metadata.is_file()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error.to_string()),
    }
}

fn qicut_scan_english_field(manifest: &Value, field: &str) -> Option<String> {
    manifest
        .get(field)
        .and_then(|value| value.get("en"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
}

fn qicut_scan_version_is_valid(value: &str) -> bool {
    Regex::new(r"^\d+\.\d+(?:\.\d+)?(?:[-+][\w.]+)?$")
        .is_ok_and(|regex| regex.is_match(value.trim()))
}

fn qicut_scan_has_license(folder: &Path) -> Result<bool, String> {
    for root in [
        Some(folder.to_path_buf()),
        folder
            .parent()
            .and_then(Path::parent)
            .map(Path::to_path_buf),
    ]
    .into_iter()
    .flatten()
    {
        for filename in ["LICENSE", "LICENSE.md", "LICENSE.txt"] {
            if qicut_scan_regular_file(&root.join(filename))? {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

fn qicut_scan_script_count(folder: &Path) -> Result<usize, String> {
    fn walk(
        folder: &Path,
        directory: &Path,
        depth: usize,
        visited: &mut usize,
        scripts: &mut BTreeSet<PathBuf>,
    ) -> Result<(), String> {
        if depth > 4 || scripts.len() >= 50 || *visited >= QICUT_COMMUNITY_SCAN_ENTRY_LIMIT {
            return Ok(());
        }
        for entry in fs::read_dir(directory).map_err(|error| error.to_string())? {
            if *visited >= QICUT_COMMUNITY_SCAN_ENTRY_LIMIT || scripts.len() >= 50 {
                break;
            }
            *visited += 1;
            let entry = entry.map_err(|error| error.to_string())?;
            let name = entry.file_name();
            let Some(name_str) = name.to_str() else {
                continue;
            };
            if name_str.starts_with('.') || name_str == "node_modules" {
                continue;
            }
            let metadata = entry.file_type().map_err(|error| error.to_string())?;
            if metadata.is_symlink() {
                continue;
            }
            if metadata.is_dir() {
                walk(folder, &entry.path(), depth + 1, visited, scripts)?;
            } else if metadata.is_file() {
                let relative = entry
                    .path()
                    .strip_prefix(folder)
                    .map_err(|error| error.to_string())?
                    .to_path_buf();
                let first = relative
                    .components()
                    .next()
                    .and_then(|part| part.as_os_str().to_str())
                    .unwrap_or_default();
                let extension = relative
                    .extension()
                    .and_then(|part| part.to_str())
                    .unwrap_or_default()
                    .to_ascii_lowercase();
                if first == "scripts"
                    || [
                        "sh", "py", "mjs", "cjs", "js", "ts", "rb", "pl", "ps1", "bat", "cmd",
                    ]
                    .contains(&extension.as_str())
                {
                    scripts.insert(relative);
                }
            }
        }
        Ok(())
    }
    let mut scripts = BTreeSet::new();
    let mut visited = 0;
    walk(folder, folder, 0, &mut visited, &mut scripts)?;
    Ok(scripts.len())
}

#[derive(Clone, Copy)]
enum QiCutScanYamlMode {
    Plain,
    Literal,
    Folded,
    Quoted,
}

fn qicut_scan_skill_frontmatter(text: &str) -> std::collections::BTreeMap<String, String> {
    use std::collections::BTreeMap;

    let text = text.strip_prefix('\u{FEFF}').unwrap_or(text);
    let mut lines = text.lines();
    if lines
        .next()
        .is_none_or(|line| line.trim_end_matches('\r') != "---")
    {
        return BTreeMap::new();
    }
    let mut fields = BTreeMap::new();
    let mut current: Option<(String, QiCutScanYamlMode, Vec<String>)> = None;
    let mut closed = false;
    for raw_line in lines {
        let line = raw_line.trim_end_matches('\r');
        if line.trim() == "---" {
            closed = true;
            break;
        }
        if line.trim().is_empty() {
            if let Some((_, mode, value)) = current.as_mut() {
                if matches!(mode, QiCutScanYamlMode::Literal | QiCutScanYamlMode::Folded) {
                    value.push(String::new());
                } else {
                    qicut_scan_yaml_flush(&mut current, &mut fields);
                }
            }
            continue;
        }
        let indentation = line.len() - line.trim_start().len();
        if indentation > 0 {
            if let Some((_, mode, value)) = current.as_mut() {
                let continuation = line[indentation..].trim_end().to_owned();
                match mode {
                    QiCutScanYamlMode::Literal | QiCutScanYamlMode::Folded => {
                        value.push(continuation)
                    }
                    QiCutScanYamlMode::Plain => value.push(continuation),
                    QiCutScanYamlMode::Quoted => {}
                }
            }
            continue;
        }
        qicut_scan_yaml_flush(&mut current, &mut fields);
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        if key.is_empty()
            || !key
                .chars()
                .next()
                .is_some_and(|character| character.is_ascii_alphabetic())
            || !key.chars().all(|character| {
                character.is_ascii_alphanumeric() || character == '-' || character == '_'
            })
        {
            continue;
        }
        let raw = value.trim();
        let (mode, content) = match raw {
            "|" | "|-" | "|+" => (QiCutScanYamlMode::Literal, String::new()),
            ">" | ">-" | ">+" => (QiCutScanYamlMode::Folded, String::new()),
            value if value.starts_with('\'') && value.ends_with('\'') && value.len() >= 2 => (
                QiCutScanYamlMode::Quoted,
                value[1..value.len() - 1].replace("''", "'"),
            ),
            value if value.starts_with('"') && value.ends_with('"') && value.len() >= 2 => (
                QiCutScanYamlMode::Quoted,
                serde_json::from_str::<String>(value)
                    .unwrap_or_else(|_| value[1..value.len() - 1].to_owned()),
            ),
            value => (QiCutScanYamlMode::Plain, value.to_owned()),
        };
        current = Some((key.to_owned(), mode, vec![content]));
    }
    qicut_scan_yaml_flush(&mut current, &mut fields);
    if closed { fields } else { BTreeMap::new() }
}

fn qicut_scan_yaml_flush(
    current: &mut Option<(String, QiCutScanYamlMode, Vec<String>)>,
    fields: &mut std::collections::BTreeMap<String, String>,
) {
    let Some((key, mode, lines)) = current.take() else {
        return;
    };
    let value = match mode {
        QiCutScanYamlMode::Literal => lines.join("\n"),
        QiCutScanYamlMode::Folded => {
            let mut folded = String::new();
            for (index, line) in lines.iter().enumerate() {
                if index > 0 {
                    if line.is_empty() || lines[index - 1].is_empty() {
                        folded.push('\n');
                    } else {
                        folded.push(' ');
                    }
                }
                folded.push_str(line);
            }
            folded
        }
        QiCutScanYamlMode::Plain => lines.join(" "),
        QiCutScanYamlMode::Quoted => lines.first().cloned().unwrap_or_default(),
    };
    fields.insert(key, value.trim().to_owned());
}
