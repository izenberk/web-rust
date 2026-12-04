//! Pure-Rust deterministic classed syntax highlighter (`hl-*` CSS classes, zero inline styles).

/// Normalized code language identifier supported by the external syntax stylesheet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CodeLang {
    Rust,
    Bash,
    Json,
    Toml,
    Yaml,
    Sql,
    TypeScript,
    Ini,
    Text,
}

impl CodeLang {
    /// Parses a Markdown code fence info string into a bounded allowlisted language variant.
    #[must_use]
    pub fn from_fence(info: &str) -> Self {
        let token = info
            .split(|c: char| c.is_whitespace() || c == ',' || c == '{')
            .next()
            .unwrap_or("")
            .trim()
            .to_ascii_lowercase();
        match token.as_str() {
            "rust" | "rs" => Self::Rust,
            "bash" | "sh" | "shell" | "zsh" => Self::Bash,
            "json" | "jsonc" => Self::Json,
            "toml" => Self::Toml,
            "yaml" | "yml" => Self::Yaml,
            "sql" => Self::Sql,
            "ts" | "typescript" | "js" | "javascript" => Self::TypeScript,
            "ini" | "systemd" => Self::Ini,
            _ => Self::Text,
        }
    }

    /// Returns the safe allowlisted CSS class (`lang-*`) for `<code>`.
    #[must_use]
    pub const fn css_class(self) -> &'static str {
        match self {
            Self::Rust => "lang-rust",
            Self::Bash => "lang-bash",
            Self::Json => "lang-json",
            Self::Toml => "lang-toml",
            Self::Yaml => "lang-yaml",
            Self::Sql => "lang-sql",
            Self::TypeScript => "lang-ts",
            Self::Ini => "lang-ini",
            Self::Text => "lang-text",
        }
    }

    /// Returns a human-readable badge label for the code block header.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Rust => "rust",
            Self::Bash => "bash",
            Self::Json => "json",
            Self::Toml => "toml",
            Self::Yaml => "yaml",
            Self::Sql => "sql",
            Self::TypeScript => "ts",
            Self::Ini => "ini",
            Self::Text => "text",
        }
    }
}

/// Highlights `code` into HTML using strictly allowlisted `<span class="hl-*">` classes.
#[must_use]
pub fn highlight_code(code: &str, lang: CodeLang) -> String {
    let mut out = String::with_capacity(code.len().saturating_mul(2));
    match lang {
        CodeLang::Rust => highlight_rust(code, &mut out),
        CodeLang::Bash => highlight_bash(code, &mut out),
        CodeLang::Json => highlight_json(code, &mut out),
        CodeLang::Toml | CodeLang::Ini => highlight_toml(code, &mut out),
        CodeLang::Yaml => highlight_yaml(code, &mut out),
        CodeLang::Sql => highlight_sql(code, &mut out),
        CodeLang::TypeScript => highlight_ts(code, &mut out),
        CodeLang::Text => push_escaped(&mut out, code),
    }
    out
}

fn push_escaped(out: &mut String, s: &str) {
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(ch),
        }
    }
}

fn push_span(out: &mut String, cls: &'static str, text: &str) {
    out.push_str("<span class=\"");
    out.push_str(cls);
    out.push_str("\">");
    push_escaped(out, text);
    out.push_str("</span>");
}

fn highlight_rust(code: &str, out: &mut String) {
    const KEYWORDS: &[&str] = &[
        "as", "async", "await", "break", "const", "continue", "crate", "dyn", "else", "enum",
        "extern", "false", "fn", "for", "if", "impl", "in", "let", "loop", "match", "mod", "move",
        "mut", "pub", "ref", "return", "self", "Self", "static", "struct", "super", "trait",
        "true", "type", "unsafe", "use", "where", "while",
    ];
    highlight_c_like(code, out, KEYWORDS, true);
}

fn highlight_ts(code: &str, out: &mut String) {
    const KEYWORDS: &[&str] = &[
        "as",
        "async",
        "await",
        "break",
        "case",
        "catch",
        "class",
        "const",
        "continue",
        "default",
        "else",
        "enum",
        "export",
        "extends",
        "false",
        "finally",
        "for",
        "from",
        "function",
        "if",
        "implements",
        "import",
        "in",
        "interface",
        "let",
        "new",
        "null",
        "of",
        "private",
        "public",
        "readonly",
        "return",
        "static",
        "switch",
        "this",
        "throw",
        "true",
        "try",
        "type",
        "typeof",
        "undefined",
        "void",
        "while",
    ];
    highlight_c_like(code, out, KEYWORDS, false);
}

fn highlight_c_like(code: &str, out: &mut String, keywords: &[&str], rust_mode: bool) {
    let bytes = code.as_bytes();
    let mut i = 0usize;
    while let Some(&b) = bytes.get(i) {
        // Line comment //
        if b == b'/' && bytes.get(i.saturating_add(1)) == Some(&b'/') {
            let start = i;
            while let Some(&c) = bytes.get(i) {
                if c == b'\n' {
                    break;
                }
                i = i.saturating_add(1);
            }
            if let Some(slice) = code.get(start..i) {
                push_span(out, "hl-cm", slice);
            }
            continue;
        }
        // Block comment /* ... */
        if b == b'/' && bytes.get(i.saturating_add(1)) == Some(&b'*') {
            let start = i;
            i = i.saturating_add(2);
            while i < bytes.len() {
                if bytes.get(i) == Some(&b'*') && bytes.get(i.saturating_add(1)) == Some(&b'/') {
                    i = i.saturating_add(2);
                    break;
                }
                i = i.saturating_add(1);
            }
            if let Some(slice) = code.get(start..i) {
                push_span(out, "hl-cm", slice);
            }
            continue;
        }
        // Rust attribute #[...] or #![...]
        if rust_mode
            && b == b'#'
            && (bytes.get(i.saturating_add(1)) == Some(&b'[')
                || (bytes.get(i.saturating_add(1)) == Some(&b'!')
                    && bytes.get(i.saturating_add(2)) == Some(&b'[')))
        {
            let start = i;
            let mut depth = 0usize;
            while let Some(&c) = bytes.get(i) {
                if c == b'[' {
                    depth = depth.saturating_add(1);
                } else if c == b']' {
                    depth = depth.saturating_sub(1);
                    i = i.saturating_add(1);
                    if depth == 0 {
                        break;
                    }
                    continue;
                }
                i = i.saturating_add(1);
            }
            if let Some(slice) = code.get(start..i) {
                push_span(out, "hl-attr", slice);
            }
            continue;
        }
        // Double-quoted string
        if b == b'"' {
            let start = i;
            i = scan_quoted(bytes, i, b'"');
            if let Some(slice) = code.get(start..i) {
                push_span(out, "hl-str", slice);
            }
            continue;
        }
        // Single-quoted string in TS (avoid breaking Rust lifetimes like 'a)
        if !rust_mode && (b == b'\'' || b == b'`') {
            let start = i;
            i = scan_quoted(bytes, i, b);
            if let Some(slice) = code.get(start..i) {
                push_span(out, "hl-str", slice);
            }
            continue;
        }
        // Numbers
        if b.is_ascii_digit() {
            let start = i;
            while let Some(&c) = bytes.get(i) {
                if c.is_ascii_alphanumeric() || c == b'_' || c == b'.' {
                    i = i.saturating_add(1);
                } else {
                    break;
                }
            }
            if let Some(slice) = code.get(start..i) {
                push_span(out, "hl-num", slice);
            }
            continue;
        }
        // Identifiers / keywords / types / Rust macros
        if b.is_ascii_alphabetic() || b == b'_' {
            let start = i;
            while let Some(&c) = bytes.get(i) {
                if c.is_ascii_alphanumeric() || c == b'_' {
                    i = i.saturating_add(1);
                } else {
                    break;
                }
            }
            let ident = code.get(start..i).unwrap_or("");
            if rust_mode && bytes.get(i) == Some(&b'!') {
                i = i.saturating_add(1);
                if let Some(macro_tok) = code.get(start..i) {
                    push_span(out, "hl-macro", macro_tok);
                }
            } else if keywords.contains(&ident) {
                push_span(out, "hl-kw", ident);
            } else if ident.bytes().next().is_some_and(|c| c.is_ascii_uppercase()) {
                push_span(out, "hl-ty", ident);
            } else {
                push_escaped(out, ident);
            }
            continue;
        }

        // Advance one valid UTF-8 scalar
        if let Some(rest) = code.get(i..)
            && let Some(ch) = rest.chars().next()
        {
            push_escaped(out, rest.get(..ch.len_utf8()).unwrap_or(""));
            i = i.saturating_add(ch.len_utf8());
        } else {
            break;
        }
    }
}

fn highlight_bash(code: &str, out: &mut String) {
    const COMMANDS: &[&str] = &[
        "arlog",
        "awk",
        "bash",
        "cargo",
        "cd",
        "chmod",
        "cp",
        "curl",
        "echo",
        "export",
        "git",
        "grep",
        "mkdir",
        "mv",
        "npm",
        "set",
        "sha256sum",
        "sudo",
        "systemctl",
        "tar",
    ];
    for line in code.split_inclusive('\n') {
        let trimmed = line.trim_start();
        if trimmed.starts_with('#') {
            push_span(out, "hl-cm", line);
            continue;
        }
        let bytes = line.as_bytes();
        let mut i = 0usize;
        while let Some(&b) = bytes.get(i) {
            if b == b'"' || b == b'\'' {
                let start = i;
                i = scan_quoted(bytes, i, b);
                if let Some(slice) = line.get(start..i) {
                    push_span(out, "hl-str", slice);
                }
                continue;
            }
            if b == b'$' {
                let start = i;
                i = i.saturating_add(1);
                if bytes.get(i) == Some(&b'{') {
                    while let Some(&c) = bytes.get(i) {
                        i = i.saturating_add(1);
                        if c == b'}' {
                            break;
                        }
                    }
                } else {
                    while let Some(&c) = bytes.get(i) {
                        if c.is_ascii_alphanumeric() || c == b'_' {
                            i = i.saturating_add(1);
                        } else {
                            break;
                        }
                    }
                }
                if let Some(slice) = line.get(start..i) {
                    push_span(out, "hl-var", slice);
                }
                continue;
            }
            if b == b'-'
                && (i == 0 || bytes.get(i.saturating_sub(1)).is_some_and(|c| *c == b' '))
                && bytes
                    .get(i.saturating_add(1))
                    .is_some_and(|c| c.is_ascii_alphanumeric() || *c == b'-')
            {
                let start = i;
                while let Some(&c) = bytes.get(i) {
                    if c.is_ascii_alphanumeric() || c == b'-' || c == b'_' {
                        i = i.saturating_add(1);
                    } else {
                        break;
                    }
                }
                if let Some(slice) = line.get(start..i) {
                    push_span(out, "hl-flag", slice);
                }
                continue;
            }
            if b.is_ascii_alphabetic() || b == b'_' {
                let start = i;
                while let Some(&c) = bytes.get(i) {
                    if c.is_ascii_alphanumeric() || c == b'_' {
                        i = i.saturating_add(1);
                    } else {
                        break;
                    }
                }
                let word = line.get(start..i).unwrap_or("");
                if bytes.get(i) == Some(&b'=') {
                    push_span(out, "hl-var", word);
                } else if COMMANDS.contains(&word) {
                    push_span(out, "hl-kw", word);
                } else {
                    push_escaped(out, word);
                }
                continue;
            }
            if let Some(rest) = line.get(i..)
                && let Some(ch) = rest.chars().next()
            {
                push_escaped(out, rest.get(..ch.len_utf8()).unwrap_or(""));
                i = i.saturating_add(ch.len_utf8());
            } else {
                break;
            }
        }
    }
}

fn highlight_json(code: &str, out: &mut String) {
    let bytes = code.as_bytes();
    let mut i = 0usize;
    while let Some(&b) = bytes.get(i) {
        if b == b'"' {
            let start = i;
            i = scan_quoted(bytes, i, b'"');
            let mut look = i;
            while bytes
                .get(look)
                .is_some_and(|c| *c == b' ' || *c == b'\t' || *c == b'\r' || *c == b'\n')
            {
                look = look.saturating_add(1);
            }
            let cls = if bytes.get(look) == Some(&b':') {
                "hl-key"
            } else {
                "hl-str"
            };
            if let Some(slice) = code.get(start..i) {
                push_span(out, cls, slice);
            }
            continue;
        }
        if b.is_ascii_digit()
            || (b == b'-'
                && bytes
                    .get(i.saturating_add(1))
                    .is_some_and(u8::is_ascii_digit))
        {
            let start = i;
            i = i.saturating_add(1);
            while let Some(&c) = bytes.get(i) {
                if c.is_ascii_digit() || matches!(c, b'.' | b'e' | b'E' | b'+' | b'-') {
                    i = i.saturating_add(1);
                } else {
                    break;
                }
            }
            if let Some(slice) = code.get(start..i) {
                push_span(out, "hl-num", slice);
            }
            continue;
        }
        if b.is_ascii_alphabetic() {
            let start = i;
            while bytes.get(i).is_some_and(u8::is_ascii_alphabetic) {
                i = i.saturating_add(1);
            }
            let word = code.get(start..i).unwrap_or("");
            if matches!(word, "true" | "false" | "null") {
                push_span(out, "hl-kw", word);
            } else {
                push_escaped(out, word);
            }
            continue;
        }
        if let Some(rest) = code.get(i..)
            && let Some(ch) = rest.chars().next()
        {
            push_escaped(out, rest.get(..ch.len_utf8()).unwrap_or(""));
            i = i.saturating_add(ch.len_utf8());
        } else {
            break;
        }
    }
}

fn highlight_toml(code: &str, out: &mut String) {
    for line in code.split_inclusive('\n') {
        let trimmed = line.trim();
        if trimmed.starts_with('#') || trimmed.starts_with(';') {
            push_span(out, "hl-cm", line);
        } else if trimmed.starts_with('[') && trimmed.ends_with(']') {
            push_span(out, "hl-attr", line);
        } else if let Some((left, right)) = line.split_once('=') {
            push_span(out, "hl-key", left);
            out.push('=');
            highlight_json(right, out);
        } else {
            push_escaped(out, line);
        }
    }
}

fn highlight_yaml(code: &str, out: &mut String) {
    for line in code.split_inclusive('\n') {
        if line.trim_start().starts_with('#') {
            push_span(out, "hl-cm", line);
        } else if let Some((left, right)) = line.split_once(':') {
            push_span(out, "hl-key", left);
            out.push(':');
            highlight_json(right, out);
        } else {
            push_escaped(out, line);
        }
    }
}

fn highlight_sql(code: &str, out: &mut String) {
    const KEYWORDS: &[&str] = &[
        "AND",
        "AS",
        "AUTOINCREMENT",
        "BY",
        "CREATE",
        "DEFAULT",
        "DESC",
        "EXISTS",
        "FROM",
        "IF",
        "INDEX",
        "INSERT",
        "INTEGER",
        "INTO",
        "KEY",
        "NOT",
        "NULL",
        "ON",
        "OR",
        "ORDER",
        "PRAGMA",
        "PRIMARY",
        "SELECT",
        "TABLE",
        "TEXT",
        "UNIQUE",
        "UPDATE",
        "VALUES",
        "WHERE",
    ];
    let bytes = code.as_bytes();
    let mut i = 0usize;
    while let Some(&b) = bytes.get(i) {
        if b == b'-' && bytes.get(i.saturating_add(1)) == Some(&b'-') {
            let start = i;
            while let Some(&c) = bytes.get(i) {
                if c == b'\n' {
                    break;
                }
                i = i.saturating_add(1);
            }
            if let Some(slice) = code.get(start..i) {
                push_span(out, "hl-cm", slice);
            }
            continue;
        }
        if b == b'\'' {
            let start = i;
            i = scan_quoted(bytes, i, b'\'');
            if let Some(slice) = code.get(start..i) {
                push_span(out, "hl-str", slice);
            }
            continue;
        }
        if b.is_ascii_alphabetic() || b == b'_' {
            let start = i;
            while bytes
                .get(i)
                .is_some_and(|c| c.is_ascii_alphanumeric() || *c == b'_')
            {
                i = i.saturating_add(1);
            }
            let word = code.get(start..i).unwrap_or("");
            let upper = word.to_ascii_uppercase();
            if KEYWORDS.contains(&upper.as_str()) {
                push_span(out, "hl-kw", word);
            } else {
                push_escaped(out, word);
            }
            continue;
        }
        if let Some(rest) = code.get(i..)
            && let Some(ch) = rest.chars().next()
        {
            push_escaped(out, rest.get(..ch.len_utf8()).unwrap_or(""));
            i = i.saturating_add(ch.len_utf8());
        } else {
            break;
        }
    }
}

fn scan_quoted(bytes: &[u8], start: usize, quote: u8) -> usize {
    let mut i = start.saturating_add(1);
    while let Some(&c) = bytes.get(i) {
        if c == b'\\' && quote != b'\'' {
            i = i.saturating_add(2);
            continue;
        }
        i = i.saturating_add(1);
        if c == quote {
            break;
        }
    }
    i.min(bytes.len())
}
