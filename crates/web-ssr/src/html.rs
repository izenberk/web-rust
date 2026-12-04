//! Auto-escaping HTML and XML buffer enforcing compile-time separation of plain text vs. `SanitizedHtml`.

use content_store::SanitizedHtml;

/// Bounded, auto-escaping HTML/XML builder.
///
/// Raw HTML interpolation is restricted to static string literals (`raw`) and
/// `content_store::SanitizedHtml` (`sanitized`), preventing accidental XSS.
#[derive(Debug, Default)]
pub struct HtmlBuf {
    inner: String,
}

impl HtmlBuf {
    /// Creates an empty HTML buffer with pre-reserved byte capacity.
    #[must_use]
    pub fn with_capacity(cap: usize) -> Self {
        Self {
            inner: String::with_capacity(cap),
        }
    }

    /// Appends a static trusted markup fragment (tag skeletons owned by `web-ssr`).
    pub fn raw(&mut self, static_markup: &'static str) {
        self.inner.push_str(static_markup);
    }

    /// Appends `ammonia`-sanitized HTML produced strictly by `content-store`.
    pub fn sanitized(&mut self, html: &SanitizedHtml) {
        self.inner.push_str(html.as_str());
    }

    /// Appends HTML-escaped untrusted text (`& < > " '`).
    pub fn text(&mut self, text: &str) {
        push_escaped(&mut self.inner, text);
    }

    /// Appends an HTML-escaped attribute value (` name="escaped"`).
    pub fn attr(&mut self, name: &'static str, value: &str) {
        self.inner.push(' ');
        self.inner.push_str(name);
        self.inner.push_str("=\"");
        push_escaped(&mut self.inner, value);
        self.inner.push('"');
    }

    /// Appends an unsigned integer as ASCII digits.
    pub fn u64(&mut self, n: u64) {
        use std::fmt::Write as _;
        let _ = write!(self.inner, "{n}");
    }

    /// Appends JSON-LD payload safely escaped against `</script>` breakouts.
    pub fn json_ld(&mut self, json: &str) {
        for ch in json.chars() {
            match ch {
                '<' => self.inner.push_str("\\u003c"),
                '>' => self.inner.push_str("\\u003e"),
                '&' => self.inner.push_str("\\u0026"),
                _ => self.inner.push(ch),
            }
        }
    }

    /// Consumes the buffer and returns the rendered HTML/XML string.
    #[must_use]
    pub fn into_string(self) -> String {
        self.inner
    }
}

fn push_escaped(out: &mut String, text: &str) {
    for ch in text.chars() {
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
