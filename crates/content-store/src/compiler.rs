//! Markdown -> classed syntax-highlighted HTML -> strict `ammonia` allowlist sanitizer.

use std::collections::{HashMap, HashSet};

use ammonia::UrlRelative;
use pulldown_cmark::{CodeBlockKind, Event, HeadingLevel, Options, Parser, Tag, TagEnd, html};

use crate::highlight::{CodeLang, highlight_code};
use crate::{
    ContentError, MAX_ARTICLE_MARKDOWN_BYTES, MAX_TOC_HEADINGS, SanitizedHtml, TocHeading,
};

/// Output of compiling a Markdown document into sanitized HTML, TOC, and reading time.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompiledDocument {
    pub html: SanitizedHtml,
    pub toc: Vec<TocHeading>,
    pub reading_mins: u16,
}

/// Compiles raw Markdown into strictly sanitized HTML, heading TOC, and reading time.
///
/// Enforces `MAX_ARTICLE_MARKDOWN_BYTES` before allocating output buffers.
pub fn compile_markdown(raw_markdown: &str) -> Result<CompiledDocument, ContentError> {
    if raw_markdown.len() > MAX_ARTICLE_MARKDOWN_BYTES {
        return Err(ContentError::PayloadTooLarge {
            actual: raw_markdown.len(),
            max: MAX_ARTICLE_MARKDOWN_BYTES,
        });
    }

    let options = Options::ENABLE_TABLES
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_FOOTNOTES
        | Options::ENABLE_TASKLISTS;

    let parser = Parser::new_ext(raw_markdown, options);
    let mut transformed: Vec<Event<'_>> = Vec::new();
    let mut toc: Vec<TocHeading> = Vec::new();
    let mut used_ids: HashMap<String, usize> = HashMap::new();

    let mut in_code_block = false;
    let mut code_lang = CodeLang::Text;
    let mut code_buf = String::new();

    let mut active_heading: Option<(u8, String, Vec<Event<'_>>)> = None;

    for event in parser {
        if in_code_block {
            match event {
                Event::Text(text) | Event::Code(text) => code_buf.push_str(&text),
                Event::End(TagEnd::CodeBlock) => {
                    in_code_block = false;
                    let highlighted = highlight_code(&code_buf, code_lang);
                    let block_html = format!(
                        "<pre class=\"code-block\"><code class=\"{}\">{}</code></pre>\n",
                        code_lang.css_class(),
                        highlighted
                    );
                    transformed.push(Event::Html(block_html.into()));
                    code_buf.clear();
                }
                _ => {}
            }
            continue;
        }

        if let Some((level, mut plain_text, mut buffered)) = active_heading.take() {
            match event {
                Event::End(TagEnd::Heading(_)) => {
                    let id = unique_heading_id(&plain_text, &mut used_ids);
                    if (1..=4).contains(&level) && toc.len() < MAX_TOC_HEADINGS {
                        let clean_text = plain_text.trim().to_owned();
                        if !clean_text.is_empty() {
                            toc.push(TocHeading {
                                id: id.clone(),
                                text: clean_text,
                                level,
                            });
                        }
                    }
                    let mut inner_html = String::new();
                    html::push_html(&mut inner_html, buffered.into_iter());
                    let heading_html = format!("<h{level} id=\"{id}\">{inner_html}</h{level}>\n");
                    transformed.push(Event::Html(heading_html.into()));
                }
                other => {
                    match &other {
                        Event::Text(t) | Event::Code(t) => plain_text.push_str(t),
                        Event::SoftBreak | Event::HardBreak => plain_text.push(' '),
                        _ => {}
                    }
                    buffered.push(other);
                    active_heading = Some((level, plain_text, buffered));
                }
            }
            continue;
        }

        match event {
            Event::Start(Tag::CodeBlock(kind)) => {
                in_code_block = true;
                code_buf.clear();
                code_lang = match kind {
                    CodeBlockKind::Fenced(info) => CodeLang::from_fence(&info),
                    CodeBlockKind::Indented => CodeLang::Text,
                };
            }
            Event::Start(Tag::Heading { level, .. }) => {
                active_heading = Some((heading_level_u8(level), String::new(), Vec::new()));
            }
            other => transformed.push(other),
        }
    }

    let mut raw_html = String::with_capacity(raw_markdown.len().saturating_mul(2));
    html::push_html(&mut raw_html, transformed.into_iter());

    let sanitized = sanitize_html(&raw_html);
    let reading_mins = estimate_reading_mins(raw_markdown);

    Ok(CompiledDocument {
        html: SanitizedHtml(sanitized),
        toc,
        reading_mins,
    })
}

fn sanitize_html(raw_html: &str) -> String {
    let mut builder = ammonia::Builder::default();
    builder.url_relative(UrlRelative::PassThrough);
    builder.url_schemes(HashSet::from(["https", "http", "mailto"]));

    // Permit deterministic heading anchors for TOC navigation.
    builder.add_tag_attributes("h1", ["id"]);
    builder.add_tag_attributes("h2", ["id"]);
    builder.add_tag_attributes("h3", ["id"]);
    builder.add_tag_attributes("h4", ["id"]);

    // Permit ONLY our allowlisted syntax-highlighting classes (zero inline style attributes).
    builder.add_allowed_classes(
        "span",
        [
            "hl-kw", "hl-ty", "hl-str", "hl-num", "hl-cm", "hl-macro", "hl-attr", "hl-key",
            "hl-flag", "hl-var",
        ],
    );
    builder.add_allowed_classes("pre", ["code-block"]);
    builder.add_allowed_classes(
        "code",
        [
            "lang-rust",
            "lang-bash",
            "lang-json",
            "lang-toml",
            "lang-yaml",
            "lang-sql",
            "lang-ts",
            "lang-ini",
            "lang-text",
        ],
    );

    builder.clean(raw_html).to_string()
}

fn heading_level_u8(level: HeadingLevel) -> u8 {
    match level {
        HeadingLevel::H1 => 1,
        HeadingLevel::H2 => 2,
        HeadingLevel::H3 => 3,
        HeadingLevel::H4 => 4,
        HeadingLevel::H5 => 5,
        HeadingLevel::H6 => 6,
    }
}

fn unique_heading_id(raw: &str, used: &mut HashMap<String, usize>) -> String {
    let mut base = String::new();
    let mut prev_hyphen = true;
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() {
            base.push(ch.to_ascii_lowercase());
            prev_hyphen = false;
        } else if !prev_hyphen && (ch.is_whitespace() || ch == '-' || ch == '_') {
            base.push('-');
            prev_hyphen = true;
        }
        if base.len() >= 64 {
            break;
        }
    }
    while base.ends_with('-') {
        base.pop();
    }
    if base.is_empty() {
        base.push_str("section");
    }

    let count = used.entry(base.clone()).or_insert(0);
    let current = *count;
    *count = count.saturating_add(1);
    if current == 0 {
        base
    } else {
        format!("{base}-{current}")
    }
}

fn estimate_reading_mins(raw_markdown: &str) -> u16 {
    let words = raw_markdown.split_whitespace().count();
    let thai_chars = raw_markdown
        .chars()
        .filter(|&c| ('\u{0E00}'..='\u{0E7F}').contains(&c))
        .count();
    let mins = words.div_ceil(220).max(thai_chars.div_ceil(1_000)).max(1);
    u16::try_from(mins).unwrap_or(u16::MAX)
}
