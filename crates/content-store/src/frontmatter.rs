//! Deterministic key-value frontmatter parser and serializer for Markdown documents.

use std::collections::BTreeMap;

use crate::ContentError;

/// Parsed frontmatter header map and raw Markdown body.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SplitDocument<'a> {
    pub meta: BTreeMap<String, String>,
    pub body: &'a str,
}

/// Splits a `---` delimited frontmatter document into key-value pairs and body text.
pub fn split_frontmatter(raw: &str) -> Result<SplitDocument<'_>, ContentError> {
    let normalized = raw.strip_prefix('\u{feff}').unwrap_or(raw);
    let rest = normalized
        .strip_prefix("---\n")
        .or_else(|| normalized.strip_prefix("---\r\n"))
        .ok_or(ContentError::ParseFailure {
            detail: "missing opening '---' frontmatter fence",
        })?;

    let (header_block, body) = find_closing_fence(rest).ok_or(ContentError::ParseFailure {
        detail: "missing closing '---' frontmatter fence",
    })?;

    let mut meta = BTreeMap::new();
    for line in header_block.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let Some((key, val)) = trimmed.split_once(':') else {
            return Err(ContentError::ParseFailure {
                detail: "frontmatter line missing ':' separator",
            });
        };
        let k = key.trim().to_ascii_lowercase();
        if k.is_empty() {
            return Err(ContentError::ParseFailure {
                detail: "empty frontmatter key",
            });
        }
        let v = strip_optional_quotes(val.trim());
        meta.insert(k, v.to_owned());
    }

    Ok(SplitDocument {
        meta,
        body: body.trim_start_matches(['\r', '\n']),
    })
}

fn find_closing_fence(rest: &str) -> Option<(&str, &str)> {
    let mut offset = 0usize;
    for line in rest.split_inclusive('\n') {
        let trimmed = line.trim_end_matches(['\r', '\n']);
        if trimmed == "---" {
            let header = rest.get(..offset)?;
            let body = rest.get(offset.saturating_add(line.len())..)?;
            return Some((header, body));
        }
        offset = offset.saturating_add(line.len());
    }
    if rest.trim() == "---" {
        return Some(("", ""));
    }
    None
}

fn strip_optional_quotes(raw: &str) -> &str {
    if raw.len() >= 2
        && ((raw.starts_with('"') && raw.ends_with('"'))
            || (raw.starts_with('\'') && raw.ends_with('\'')))
    {
        raw.get(1..raw.len().saturating_sub(1)).unwrap_or(raw)
    } else {
        raw
    }
}

/// Parses a comma-separated tag list from a frontmatter string.
#[must_use]
pub fn parse_csv_tags(raw: &str) -> Vec<String> {
    raw.split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .collect()
}

/// Parses a strict boolean (`true` / `false`) from a frontmatter value.
pub fn parse_bool(raw: Option<&str>) -> Result<bool, ContentError> {
    match raw.map(str::trim) {
        Some("true") => Ok(true),
        Some("false") => Ok(false),
        _ => Err(ContentError::ParseFailure {
            detail: "expected boolean 'true' or 'false' for 'published'",
        }),
    }
}

/// Serializes canonical article frontmatter + Markdown body for atomic disk persistence.
#[must_use]
pub fn serialize_article_markdown(
    input: &crate::ArticleDraftInput,
    published_at: &str,
    updated_at: &str,
) -> String {
    let tags_csv = input.tags.join(", ");
    let preset = input.lab_preset_url.as_deref().unwrap_or("");
    let body = input.raw_markdown.replace("\r\n", "\n");
    let mut out = String::with_capacity(body.len().saturating_add(512));
    out.push_str("---\n");
    out.push_str("slug: ");
    out.push_str(&input.slug);
    out.push('\n');
    out.push_str("lang: ");
    out.push_str(input.lang.code());
    out.push('\n');
    out.push_str("title: ");
    out.push_str(&input.title);
    out.push('\n');
    out.push_str("summary: ");
    out.push_str(&input.summary);
    out.push('\n');
    out.push_str("tags: ");
    out.push_str(&tags_csv);
    out.push('\n');
    out.push_str("lab_preset_url: ");
    out.push_str(preset);
    out.push('\n');
    out.push_str("published: ");
    out.push_str(if input.published { "true" } else { "false" });
    out.push('\n');
    out.push_str("published_at: ");
    out.push_str(published_at);
    out.push('\n');
    out.push_str("updated_at: ");
    out.push_str(updated_at);
    out.push('\n');
    out.push_str("---\n\n");
    out.push_str(body.trim_start_matches('\n'));
    if !out.ends_with('\n') {
        out.push('\n');
    }
    out
}

/// Serializes canonical singleton About Me frontmatter + Markdown body for atomic disk persistence.
#[must_use]
pub fn serialize_about_markdown(input: &crate::AboutDraftInput, updated_at: &str) -> String {
    let body = input.raw_markdown.replace("\r\n", "\n");
    let mut out = String::with_capacity(body.len().saturating_add(256));
    out.push_str("---\n");
    out.push_str("slug: about\n");
    out.push_str("title: ");
    out.push_str(&input.title);
    out.push('\n');
    out.push_str("summary: ");
    out.push_str(&input.summary);
    out.push('\n');
    out.push_str("updated_at: ");
    out.push_str(updated_at);
    out.push('\n');
    out.push_str("---\n\n");
    out.push_str(body.trim_start_matches('\n'));
    if !out.ends_with('\n') {
        out.push('\n');
    }
    out
}
