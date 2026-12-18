//! Kubernetes YAML completions for the manifest editor.
//!
//! The language service is local and schema-driven: it parses the mapping
//! path around the caret, then offers field keys, enum values, resource kinds
//! and API versions for that path. No language server or cluster round-trip is
//! needed, so suggestions stay available offline and against slow clusters.

use std::ops::Range;
use std::rc::Rc;

use anyhow::Result;
use gpui::component::input::language_config::LanguageConfig;
use gpui::component::input::{
    set_language_config, CompletionProvider, IndentationRules, Rope, RopeExt,
};
use gpui::{App, Task, Window};
use lsp_types::{
    CompletionContext as LspCompletionContext, CompletionItem, CompletionItemKind,
    CompletionResponse, CompletionTextEdit, Documentation, Position, TextEdit,
};

use super::yaml_schema::{self, ValueChoice};

/// One completion candidate with the exact document range it replaces.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct YamlCompletion {
    pub label: String,
    pub detail: Option<String>,
    pub documentation: Option<String>,
    pub replacement: Range<usize>,
    pub insert_text: String,
    pub is_value: bool,
}

/// Completion provider attached to the manifest editor's EditorState.
pub struct KubernetesYamlProvider;

impl CompletionProvider for KubernetesYamlProvider {
    fn completions(
        &self,
        text: &Rope,
        offset: usize,
        _trigger: LspCompletionContext,
        _window: &mut Window,
        _cx: &mut App,
    ) -> Task<Result<CompletionResponse>> {
        let source = text.to_string();
        let items = completions_at(&source, offset)
            .into_iter()
            .map(|completion| to_completion_item(text, completion))
            .collect();
        Task::ready(Ok(CompletionResponse::Array(items)))
    }

    fn is_completion_trigger(&self, _offset: usize, new_text: &str, _cx: &mut App) -> bool {
        // Only open automatically for single typed characters, never for a
        // paste or a newline. Ctrl-Space still requests completions on demand.
        let mut chars = new_text.chars();
        matches!((chars.next(), chars.next()), (Some(ch), None) if !ch.is_whitespace())
    }
}

pub fn provider() -> Rc<dyn CompletionProvider> {
    Rc::new(KubernetesYamlProvider)
}

/// Teach the YAML editor when Enter should open a deeper indentation level.
///
/// Mapping keys ending in `:`, block scalars, and sequence items open a new
/// level so typing a manifest line by line keeps valid YAML structure.
pub fn configure_yaml_language(cx: &mut App) {
    let opens =
        regex::Regex::new(r"^\s*(?:-\s|-$|[^#\s][^#]*:\s*$|[^#\s][^#]*:[^#]*[|>][+-]?\d?\s*$)")
            .expect("valid YAML indentation pattern");
    let never = regex::Regex::new(r"[^\s\S]").expect("valid never-matching pattern");
    let config = LanguageConfig::default().indentation_rules(IndentationRules::new(opens, never));
    set_language_config("yaml", config, cx);
}

fn to_completion_item(text: &Rope, completion: YamlCompletion) -> CompletionItem {
    let Position {
        line: start_line,
        character: start_char,
    } = text.offset_to_position(completion.replacement.start);
    let Position {
        line: end_line,
        character: end_char,
    } = text.offset_to_position(completion.replacement.end);
    CompletionItem {
        label: completion.label,
        kind: Some(if completion.is_value {
            CompletionItemKind::VALUE
        } else {
            CompletionItemKind::PROPERTY
        }),
        detail: completion.detail,
        documentation: completion.documentation.map(Documentation::String),
        text_edit: Some(CompletionTextEdit::Edit(TextEdit {
            range: lsp_types::Range {
                start: Position::new(start_line, start_char),
                end: Position::new(end_line, end_char),
            },
            new_text: completion.insert_text,
        })),
        ..Default::default()
    }
}

#[derive(Debug, Clone)]
struct Frame {
    indent: usize,
    key: String,
}

#[derive(Debug)]
struct LineInfo<'a> {
    dash: bool,
    content_col: usize,
    key: Option<String>,
    value: Option<&'a str>,
}

#[derive(Debug)]
struct DocumentContext {
    frames: Vec<Frame>,
    block_scalar: Option<usize>,
    kind: String,
    api_version: String,
}

/// Pure completion entry point, used by the provider and unit tests.
pub fn completions_at(text: &str, offset: usize) -> Vec<YamlCompletion> {
    let offset = offset.min(text.len());
    if !text.is_char_boundary(offset) {
        return Vec::new();
    }
    let line_start = text[..offset].rfind('\n').map_or(0, |index| index + 1);
    let line_end = text[offset..]
        .find('\n')
        .map_or(text.len(), |index| offset + index);
    let raw_line = &text[line_start..line_end];
    let line = raw_line.strip_suffix('\r').unwrap_or(raw_line);
    let col = (offset - line_start).min(line.len());
    let cursor = line_start + col;

    let context = analyze_document(text, line_start, line_end);
    if let Some(base) = context.block_scalar {
        let indent = leading_spaces(line);
        if !line.trim().is_empty() && indent > base {
            return Vec::new();
        }
    }

    let kind = canonical_kind(&context.kind);
    let shape = current_shape(line);
    if col < shape.content_col {
        return Vec::new();
    }
    if has_comment_before(&line[shape.content_col..col]) {
        return Vec::new();
    }

    let content_start_abs = line_start + shape.content_col;
    let content_before = &line[shape.content_col..col];
    let content = &line[shape.content_col..];
    if content.trim_start().starts_with('#') {
        return Vec::new();
    }

    let node_indent = shape.content_col;
    let ancestors: Vec<String> = context
        .frames
        .iter()
        .filter(|frame| frame.indent < node_indent)
        .map(|frame| frame.key.clone())
        .collect();

    let colon_rel = find_unquoted_colon(content);
    if let Some(colon_rel) = colon_rel {
        let colon_abs = content_start_abs + colon_rel;
        if cursor <= colon_abs {
            let key_start_rel =
                content[..colon_rel].len() - content[..colon_rel].trim_start().len();
            let prefix = content[..(cursor - content_start_abs).min(colon_rel)]
                .trim()
                .to_string();
            let mut end_abs = colon_abs + 1;
            while end_abs < line_start + line.len() {
                let byte = line.as_bytes()[end_abs - line_start];
                if byte == b' ' || byte == b'\t' {
                    end_abs += 1;
                } else {
                    break;
                }
            }
            let range = (content_start_abs + key_start_rel)..end_abs;
            return key_completions(
                kind,
                &ancestors,
                &prefix,
                range,
                shape.needs_space_after_dash,
            );
        }
        let key = content[..colon_rel]
            .trim()
            .trim_matches(|ch| ch == '"' || ch == '\'')
            .to_string();
        let mut path = ancestors;
        path.push(key);
        return value_completions(
            line,
            line_start,
            col,
            cursor,
            shape.content_col + colon_rel,
            kind,
            &context.api_version,
            &path,
        );
    }

    if shape.dash {
        if let Some(choices) = yaml_schema::scalar_item_choices(kind, &ancestors) {
            let key_start_rel = content_before.len() - content_before.trim_start().len();
            let token_start = content_start_abs + key_start_rel;
            let prefix = content_before.trim();
            let needs_space = shape.needs_space_after_dash;
            let mut results = Vec::new();
            for choice in choices {
                if !matches_prefix(choice.value, prefix) {
                    continue;
                }
                let insert_text = if needs_space {
                    format!(" {}", choice.value)
                } else {
                    choice.value.to_string()
                };
                results.push(YamlCompletion {
                    label: choice.value.to_string(),
                    detail: Some(choice.detail.to_string()),
                    documentation: Some(choice.doc.to_string()),
                    replacement: token_start..cursor,
                    insert_text,
                    is_value: true,
                });
            }
            return results;
        }
    }

    let key_start_rel = content_before.len() - content_before.trim_start().len();
    let prefix = content_before.trim().to_string();
    let range = (content_start_abs + key_start_rel)..cursor;
    key_completions(
        kind,
        &ancestors,
        &prefix,
        range,
        shape.needs_space_after_dash,
    )
}

struct LineShape {
    content_col: usize,
    dash: bool,
    needs_space_after_dash: bool,
}

fn current_shape(line: &str) -> LineShape {
    let indent = leading_spaces(line);
    let rest = &line[indent..];
    if rest == "-" || rest.starts_with("- ") || rest.starts_with("-\t") {
        let mut content_col = indent + 1;
        let had_space = matches!(line.as_bytes().get(content_col), Some(b' ') | Some(b'\t'));
        while matches!(line.as_bytes().get(content_col), Some(b' ') | Some(b'\t')) {
            content_col += 1;
        }
        LineShape {
            content_col,
            dash: true,
            needs_space_after_dash: !had_space,
        }
    } else {
        LineShape {
            content_col: indent,
            dash: false,
            needs_space_after_dash: false,
        }
    }
}

fn key_completions(
    kind: &str,
    ancestors: &[String],
    prefix: &str,
    range: Range<usize>,
    needs_space_after_dash: bool,
) -> Vec<YamlCompletion> {
    let Some(fields) = yaml_schema::fields_for(kind, ancestors) else {
        return Vec::new();
    };
    let mut matches: Vec<_> = fields
        .iter()
        .filter(|field| matches_prefix(field.name, prefix))
        .collect();
    matches.sort_by_key(|field| !field.name.starts_with(prefix));
    matches
        .into_iter()
        .map(|field| YamlCompletion {
            label: field.name.to_string(),
            detail: Some(field.detail.to_string()),
            documentation: Some(field.doc.to_string()),
            replacement: range.clone(),
            insert_text: if needs_space_after_dash {
                format!(" {}: ", field.name)
            } else {
                format!("{}: ", field.name)
            },
            is_value: false,
        })
        .collect()
}

#[allow(clippy::too_many_arguments)]
fn value_completions(
    line: &str,
    line_start: usize,
    col: usize,
    cursor: usize,
    colon_rel: usize,
    kind: &str,
    api_version: &str,
    path: &[String],
) -> Vec<YamlCompletion> {
    let mut scan = colon_rel + 1;
    let mut had_space = false;
    while scan < line.len() && matches!(line.as_bytes()[scan], b' ' | b'\t') {
        had_space = true;
        scan += 1;
    }
    if scan > col && scan < line.len() {
        return Vec::new();
    }
    let token_start_col = if scan > col { col } else { scan };
    let needs_space = !had_space;
    let raw_prefix = &line[token_start_col..col];

    let mut replacement_start_col = token_start_col;
    let mut prefix = raw_prefix.to_string();
    let mut quote: Option<char> = None;
    if let Some(first) = prefix.chars().next() {
        if first == '"' || first == '\'' {
            quote = Some(first);
            replacement_start_col += first.len_utf8();
            prefix = prefix[first.len_utf8()..].to_string();
        }
    }

    let choices = value_choices(kind, api_version, path);
    if choices.is_empty() {
        return Vec::new();
    }
    let closing = match quote {
        Some(quote_char) if !line[col..].starts_with(quote_char) => quote_char.to_string(),
        _ => String::new(),
    };
    let mut results = Vec::new();
    for choice in choices {
        if !matches_prefix(&choice.value, &prefix) {
            continue;
        }
        let (start_col, insert_text) = match quote {
            Some(quote_char) if needs_space => (
                token_start_col,
                format!(" {quote_char}{}{closing}", choice.value),
            ),
            Some(_) => (replacement_start_col, format!("{}{closing}", choice.value)),
            None if needs_space => (token_start_col, format!(" {}", choice.value)),
            None => (replacement_start_col, choice.value.clone()),
        };
        results.push(YamlCompletion {
            label: choice.value,
            detail: choice.detail,
            documentation: choice.doc,
            replacement: (line_start + start_col)..cursor,
            insert_text,
            is_value: true,
        });
    }
    results
}

fn value_choices(kind: &str, api_version: &str, path: &[String]) -> Vec<ValueChoice> {
    if path.len() == 1 && path[0] == "kind" {
        return yaml_schema::kind_choices(api_version);
    }
    if path.len() == 1 && path[0] == "apiVersion" {
        return yaml_schema::api_version_choices(kind);
    }
    let Some(choices) = yaml_schema::choices_for(kind, path) else {
        return Vec::new();
    };
    choices
        .iter()
        .map(|choice| ValueChoice {
            value: choice.value.to_string(),
            detail: Some(choice.detail.to_string()),
            doc: Some(choice.doc.to_string()),
        })
        .collect()
}

fn matches_prefix(value: &str, prefix: &str) -> bool {
    prefix.is_empty() || value.to_lowercase().starts_with(&prefix.to_lowercase())
}

fn canonical_kind(kind: &str) -> &str {
    yaml_schema::KINDS
        .iter()
        .find(|info| info.name.eq_ignore_ascii_case(kind))
        .map_or("", |info| info.name)
}

fn leading_spaces(line: &str) -> usize {
    line.bytes().take_while(|byte| *byte == b' ').count()
}

fn analyze_document(text: &str, line_start: usize, line_end: usize) -> DocumentContext {
    let mut frames: Vec<Frame> = Vec::new();
    let mut block_scalar: Option<usize> = None;

    if line_start > 0 {
        for raw in text[..line_start].split_inclusive('\n') {
            let line = raw.strip_suffix('\n').unwrap_or(raw);
            let line = line.strip_suffix('\r').unwrap_or(line);
            if let Some(base) = block_scalar {
                if line.trim().is_empty() || leading_spaces(line) > base {
                    continue;
                }
                block_scalar = None;
            }
            let Some(info) = parse_structural_line(line) else {
                continue;
            };
            let node_indent = info.content_col;
            while frames
                .last()
                .is_some_and(|frame| frame.indent >= node_indent)
            {
                frames.pop();
            }
            if let Some(key) = info.key {
                match info.value {
                    None => frames.push(Frame {
                        indent: node_indent,
                        key,
                    }),
                    Some(value) if is_block_scalar_indicator(value) => {
                        block_scalar = Some(node_indent);
                    }
                    Some(_) => {}
                }
            }
        }
    }

    let (kind, api_version) = scan_facts(text, line_start, line_end);
    DocumentContext {
        frames,
        block_scalar,
        kind,
        api_version,
    }
}

fn parse_structural_line(line: &str) -> Option<LineInfo<'_>> {
    let indent = leading_spaces(line);
    let rest = &line[indent..];
    if rest.is_empty() || rest.starts_with('#') {
        return None;
    }
    let mut content_col = indent;
    let mut dash = false;
    if rest == "-" || rest.starts_with("- ") || rest.starts_with("-\t") {
        dash = true;
        content_col = indent + 1;
        while matches!(line.as_bytes().get(content_col), Some(b' ') | Some(b'\t')) {
            content_col += 1;
        }
    }
    let content = &line[content_col.min(line.len())..];
    if content.is_empty() || content.starts_with('#') {
        return Some(LineInfo {
            dash,
            content_col,
            key: None,
            value: None,
        });
    }
    let colon = find_mapping_colon(content);
    let (key, value) = match colon {
        Some(colon) => {
            let key = content[..colon]
                .trim()
                .trim_matches(|ch| ch == '"' || ch == '\'')
                .to_string();
            let value = content[colon + 1..].trim();
            let value = if value.is_empty() { None } else { Some(value) };
            (Some(key), value)
        }
        None => (None, None),
    };
    Some(LineInfo {
        dash,
        content_col,
        key,
        value,
    })
}

fn scan_facts(text: &str, skip_start: usize, skip_end: usize) -> (String, String) {
    let mut kind = String::new();
    let mut api_version = String::new();
    let mut offset = 0usize;
    for raw in text.split_inclusive('\n') {
        let start = offset;
        offset += raw.len();
        if start >= skip_start && start <= skip_end {
            continue;
        }
        let line = raw.strip_suffix('\n').unwrap_or(raw);
        let line = line.strip_suffix('\r').unwrap_or(line);
        if leading_spaces(line) != 0 {
            continue;
        }
        let Some(info) = parse_structural_line(line) else {
            continue;
        };
        if info.dash {
            continue;
        }
        let Some(key) = info.key.as_deref() else {
            continue;
        };
        let Some(value) = info.value else {
            continue;
        };
        match key {
            "kind" => kind = clean_scalar_value(value),
            "apiVersion" => api_version = clean_scalar_value(value),
            _ => {}
        }
    }
    (kind, api_version)
}

fn clean_scalar_value(value: &str) -> String {
    let mut value = value.trim();
    if let Some(index) = find_comment(value) {
        value = value[..index].trim();
    }
    if value.len() >= 2 {
        let bytes = value.as_bytes();
        if (bytes[0] == b'"' && bytes[value.len() - 1] == b'"')
            || (bytes[0] == b'\'' && bytes[value.len() - 1] == b'\'')
        {
            value = &value[1..value.len() - 1];
        }
    }
    value.to_string()
}

fn is_block_scalar_indicator(value: &str) -> bool {
    let token = value.split_whitespace().next().unwrap_or("");
    let mut chars = token.chars();
    match chars.next() {
        Some('|') | Some('>') => chars.all(|ch| ch.is_ascii_digit() || ch == '+' || ch == '-'),
        _ => false,
    }
}

fn find_mapping_colon(text: &str) -> Option<usize> {
    let mut single = false;
    let mut double = false;
    let mut escaped = false;
    for (index, ch) in text.char_indices() {
        if double {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                double = false;
            }
            continue;
        }
        if single {
            if ch == '\'' {
                single = false;
            }
            continue;
        }
        match ch {
            '"' => double = true,
            '\'' => single = true,
            ':' => {
                let next = text[index + 1..].chars().next();
                if next.is_none() || matches!(next, Some(' ') | Some('\t')) {
                    return Some(index);
                }
            }
            _ => {}
        }
    }
    None
}

fn find_unquoted_colon(text: &str) -> Option<usize> {
    let mut single = false;
    let mut double = false;
    let mut escaped = false;
    for (index, ch) in text.char_indices() {
        if double {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                double = false;
            }
            continue;
        }
        if single {
            if ch == '\'' {
                single = false;
            }
            continue;
        }
        match ch {
            '"' => double = true,
            '\'' => single = true,
            ':' => return Some(index),
            _ => {}
        }
    }
    None
}

fn find_comment(text: &str) -> Option<usize> {
    let mut single = false;
    let mut double = false;
    let mut escaped = false;
    let mut previous_space = true;
    for (index, ch) in text.char_indices() {
        if double {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                double = false;
            }
            previous_space = ch.is_whitespace();
            continue;
        }
        if single {
            if ch == '\'' {
                single = false;
            }
            previous_space = ch.is_whitespace();
            continue;
        }
        match ch {
            '"' => double = true,
            '\'' => single = true,
            '#' if previous_space => return Some(index),
            _ => {}
        }
        previous_space = ch.is_whitespace();
    }
    None
}

fn has_comment_before(text: &str) -> bool {
    find_comment(text).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    const MARKER: &str = "<C>";

    fn cursor_source(source: &str) -> (String, usize) {
        let offset = source.find(MARKER).expect("cursor marker");
        (source.replacen(MARKER, "", 1), offset)
    }

    fn completions(source: &str) -> Vec<YamlCompletion> {
        let (text, offset) = cursor_source(source);
        completions_at(&text, offset)
    }

    fn labels(source: &str) -> Vec<String> {
        completions(source)
            .into_iter()
            .map(|completion| completion.label)
            .collect()
    }

    fn apply(source: &str, label: &str) -> String {
        let (text, offset) = cursor_source(source);
        let completion = completions_at(&text, offset)
            .into_iter()
            .find(|completion| completion.label == label)
            .unwrap_or_else(|| panic!("missing completion {label}"));
        format!(
            "{}{}{}",
            &text[..completion.replacement.start],
            completion.insert_text,
            &text[completion.replacement.end..]
        )
    }

    #[test]
    fn offers_root_keys_and_filters_by_prefix() {
        let all = labels("<C>");
        for key in ["apiVersion", "kind", "metadata", "spec"] {
            assert!(all.contains(&key.to_string()), "missing {key} in {all:?}");
        }
        let filtered = completions("sp<C>");
        assert_eq!(filtered.len(), 1);
        assert_eq!(filtered[0].label, "spec");
        assert_eq!(filtered[0].insert_text, "spec: ");
        assert!(!filtered[0].is_value);
    }

    #[test]
    fn suggests_kinds_compatible_with_api_version() {
        let source = "apiVersion: apps/v1\nkind: <C>";
        let result = completions(source);
        let names: Vec<&str> = result.iter().map(|item| item.label.as_str()).collect();
        assert!(names.contains(&"Deployment"));
        assert!(names.contains(&"StatefulSet"));
        assert!(!names.contains(&"Service"));
        assert!(result
            .iter()
            .all(|item| item.detail.as_deref() == Some("apps/v1")));
    }

    #[test]
    fn completes_partial_kind_value() {
        assert_eq!(apply("kind: Deploy<C>", "Deployment"), "kind: Deployment");
        let result = completions("kind: <C>");
        assert!(result.len() > 10);
        assert!(result.iter().any(|item| item.label == "Service"));
    }

    #[test]
    fn recommends_api_version_for_known_kind() {
        let result = completions("kind: Service\napiVersion: <C>");
        assert_eq!(result[0].label, "v1");
        assert_eq!(result[0].detail.as_deref(), Some("Recommended for Service"));
    }

    #[test]
    fn offers_container_keys_in_deployment_template() {
        let source = "apiVersion: apps/v1
kind: Deployment
metadata:
  name: web
spec:
  template:
    spec:
      containers:
        - name: web
          <C>";
        let names = labels(source);
        for key in ["image", "imagePullPolicy", "ports", "env", "resources"] {
            assert!(
                names.contains(&key.to_string()),
                "missing {key} in {names:?}"
            );
        }
        assert!(!names.contains(&"metadata".to_string()));
    }

    #[test]
    fn completes_container_key_after_list_dash() {
        let source = "apiVersion: apps/v1
kind: Deployment
metadata:
  name: web
spec:
  template:
    spec:
      containers:
        - na<C>";
        assert_eq!(
            apply(source, "name"),
            "apiVersion: apps/v1
kind: Deployment
metadata:
  name: web
spec:
  template:
    spec:
      containers:
        - name: "
        );
    }

    #[test]
    fn completes_enum_value_for_image_pull_policy() {
        let source = "kind: Pod
spec:
  containers:
    - name: app
      imagePullPolicy: Al<C>";
        let result = completions(source);
        assert_eq!(result.len(), 1);
        assert_eq!(result[0].label, "Always");
        assert_eq!(result[0].insert_text, "Always");
        assert!(result[0].is_value);
        assert_eq!(
            apply(source, "Always").lines().last(),
            Some("      imagePullPolicy: Always")
        );
    }

    #[test]
    fn inserts_space_after_colon_when_missing() {
        assert_eq!(apply("kind:<C>", "Deployment"), "kind: Deployment");
        assert_eq!(apply("kind:Deploy<C>", "Deployment"), "kind: Deployment");
    }

    #[test]
    fn completes_quoted_values_without_duplicating_quotes() {
        assert_eq!(
            apply("kind: \"De<C>\"", "Deployment"),
            "kind: \"Deployment\""
        );
        assert_eq!(apply("kind: \"<C>", "Deployment"), "kind: \"Deployment\"");
    }

    #[test]
    fn completes_service_and_secret_types() {
        let service = labels("apiVersion: v1\nkind: Service\nspec:\n  type: <C>");
        for value in ["ClusterIP", "NodePort", "LoadBalancer", "ExternalName"] {
            assert!(service.contains(&value.to_string()), "missing {value}");
        }
        let secret = labels("apiVersion: v1\nkind: Secret\ntype: <C>");
        for value in [
            "Opaque",
            "kubernetes.io/tls",
            "kubernetes.io/dockerconfigjson",
        ] {
            assert!(secret.contains(&value.to_string()), "missing {value}");
        }
    }

    #[test]
    fn completes_env_value_from_sources() {
        let source = "kind: Pod
spec:
  containers:
    - name: app
      env:
        - name: CONFIG
          valueFrom:
            <C>";
        let names = labels(source);
        for key in [
            "configMapKeyRef",
            "secretKeyRef",
            "fieldRef",
            "resourceFieldRef",
        ] {
            assert!(
                names.contains(&key.to_string()),
                "missing {key} in {names:?}"
            );
        }
    }

    #[test]
    fn completes_volume_sources_and_volume_mounts() {
        let volumes = labels("kind: Pod\nspec:\n  volumes:\n    - name: data\n      <C>");
        for key in [
            "emptyDir",
            "configMap",
            "secret",
            "persistentVolumeClaim",
            "projected",
        ] {
            assert!(
                volumes.contains(&key.to_string()),
                "missing {key} in {volumes:?}"
            );
        }
        let mounts = labels(
            "kind: Pod\nspec:\n  containers:\n    - name: app\n      volumeMounts:\n        - name: data\n          <C>",
        );
        assert!(mounts.contains(&"mountPath".to_string()));
        assert!(mounts.contains(&"readOnly".to_string()));
    }

    #[test]
    fn completes_scalar_list_items_for_access_modes() {
        let source = "kind: PersistentVolumeClaim
spec:
  accessModes:
    - Re<C>";
        let names = labels(source);
        assert_eq!(names.len(), 4);
        assert_eq!(names[0], "ReadWriteOnce");
        assert_eq!(
            apply(source, "ReadWriteOnce").lines().last(),
            Some("    - ReadWriteOnce")
        );
    }

    #[test]
    fn completes_rbac_rules_and_subjects() {
        let rules =
            labels("kind: Role\nrules:\n  - apiGroups: [\"\"]\n    resources:\n      - po<C>");
        assert!(rules.contains(&"pods".to_string()));
        let subjects = labels("kind: RoleBinding\nsubjects:\n  - kind: <C>");
        for value in ["User", "Group", "ServiceAccount"] {
            assert!(subjects.contains(&value.to_string()), "missing {value}");
        }
    }

    #[test]
    fn completes_boolean_values() {
        let names = labels("kind: Pod\nspec:\n  hostNetwork: <C>");
        assert_eq!(names, vec!["true".to_string(), "false".to_string()]);
    }

    #[test]
    fn suppresses_completions_inside_block_scalars_and_comments() {
        let source = "kind: ConfigMap
data:
  script: |
    echo hello
    <C>";
        assert!(completions(source).is_empty());
        assert!(completions("kind: Pod # comment <C>").is_empty());
    }

    #[test]
    fn replaces_existing_key_without_losing_its_value() {
        assert_eq!(apply("kind: Pod\nspe<C>: x", "spec"), "kind: Pod\nspec: x");
    }

    #[test]
    fn ignores_unrelated_lines() {
        assert!(completions("random text: value\n  unknown<C>").is_empty());
    }
}
