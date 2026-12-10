//! Acceptance oracles for `content-store` (Spec 09 Oracles 1–4 + boundary & XSS invariants).

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use content_store::{
    ArticleDraftInput, ContentError, ContentStore, MAX_ARTICLE_MARKDOWN_BYTES, compile_markdown,
    validate_lab_preset_url, validate_slug,
};

static COUNTER: AtomicU64 = AtomicU64::new(0);

fn temp_data_dir(label: &str) -> PathBuf {
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "web-rust-content-store-{label}-{}-{n}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    dir
}

#[test]
fn oracle_1_sanitizes_xss_and_preserves_syntax_classes() {
    let hostile = r#"
## Attack Heading

<script>alert('xss')</script>
<img src="x" onerror="alert(1)" />
<span style="color:red" class="evil-class">styled</span>
<a href="javascript:alert(2)">rawbad</a>

[bad](javascript:alert(1))

```rust
pub fn main() {
    println!("hello");
}
```
"#;

    let compiled = compile_markdown(hostile).expect("compile succeeds");
    let html = compiled.html.as_str();

    assert!(
        !html.contains("<script"),
        "script tag must be stripped: {html}"
    );
    assert!(
        !html.contains("onerror"),
        "inline event handler must be stripped: {html}"
    );
    assert!(
        !html.contains("javascript:"),
        "javascript scheme must be stripped: {html}"
    );
    assert!(!html.contains("style="), "inline style must be stripped");
    assert!(
        !html.contains("evil-class"),
        "disallowed class must be stripped"
    );

    assert!(
        html.contains("<h2 id=\"attack-heading\">"),
        "heading anchor preserved"
    );
    assert!(
        html.contains("<pre class=\"code-block\">"),
        "code block class preserved"
    );
    assert!(
        html.contains("class=\"lang-rust\""),
        "language class preserved"
    );
    assert!(
        html.contains("<span class=\"hl-kw\">pub</span>"),
        "syntax highlight span preserved"
    );
    assert!(
        html.contains("<span class=\"hl-macro\">println!</span>"),
        "macro highlight preserved"
    );
    assert_eq!(compiled.toc.len(), 1);
    assert_eq!(compiled.toc[0].id, "attack-heading");
}

#[test]
fn oracle_2_atomic_persistence_restart_durability_and_no_overwrite() {
    let dir = temp_data_dir("atomic");
    let store = ContentStore::load_or_seed(dir.clone()).expect("initial seed loads");
    assert!(
        store.snapshot().published_articles.len() >= 3,
        "seed articles should populate empty directory"
    );
    assert!(
        store
            .snapshot()
            .find_published_article("arlog-v2-1-zero-knowledge-e2ee-ledger-sync")
            .is_some(),
        "arlog v2.1 seed article should compile and be published"
    );

    let created = store
        .create_article(ArticleDraftInput {
            slug: "custom-vps-note".to_owned(),
            title: "Custom VPS Note".to_owned(),
            summary: "Persisted across simulated binary restart.".to_owned(),
            tags: vec!["rust".to_owned(), "ops".to_owned()],
            lab_preset_url: Some("/lab?mode=contention_mutex&concurrency=8".to_owned()),
            published: true,
            raw_markdown: "## Live Write\n\nSaved directly from the website.".to_owned(),
        })
        .expect("create succeeds");
    assert_eq!(created.slug, "custom-vps-note");

    // Ensure no leftover .tmp files exist.
    for entry in fs::read_dir(&dir).expect("read dir").flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        assert!(!name.contains(".tmp."), "stray tmp file found: {name}");
    }

    // Update the article and verify change persists across a fresh reload.
    store
        .update_article(
            "custom-vps-note",
            ArticleDraftInput {
                slug: "custom-vps-note".to_owned(),
                title: "Updated VPS Note".to_owned(),
                summary: "Updated summary.".to_owned(),
                tags: vec!["rust".to_owned()],
                lab_preset_url: None,
                published: true,
                raw_markdown: "## Updated\n\nStill durable.".to_owned(),
            },
        )
        .expect("update succeeds");

    drop(store);

    let reloaded = ContentStore::load_or_seed(dir.clone()).expect("reload succeeds");
    let found = reloaded
        .snapshot()
        .find_published_article("custom-vps-note")
        .cloned()
        .expect("updated article must survive restart");
    assert_eq!(found.title, "Updated VPS Note");

    reloaded
        .delete_article("custom-vps-note")
        .expect("delete succeeds");
    assert!(
        reloaded
            .snapshot()
            .find_any_article("custom-vps-note")
            .is_none()
    );

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn oracle_3_corrupt_file_is_skipped_on_startup() {
    let dir = temp_data_dir("corrupt");
    let store = ContentStore::load_or_seed(dir.clone()).expect("initial seed");
    let expected_valid = store.snapshot().all_articles.len();
    drop(store);

    fs::write(
        dir.join("broken-article.md"),
        "not valid frontmatter at all",
    )
    .expect("write corrupt file");

    let reloaded = ContentStore::load_or_seed(dir.clone()).expect("must boot despite corrupt file");
    assert_eq!(reloaded.snapshot().all_articles.len(), expected_valid);
    assert!(
        reloaded
            .snapshot()
            .find_any_article("broken-article")
            .is_none()
    );

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn oracle_4_draft_isolation_and_input_bounds() {
    let dir = temp_data_dir("drafts");
    let store = ContentStore::load_or_seed(dir.clone()).expect("seed");

    store
        .create_article(ArticleDraftInput {
            slug: "secret-draft".to_owned(),
            title: "Unpublished Draft".to_owned(),
            summary: "Must not leak publicly.".to_owned(),
            tags: vec!["private-tag".to_owned()],
            lab_preset_url: None,
            published: false,
            raw_markdown: "Draft body".to_owned(),
        })
        .expect("create draft");

    let snap = store.snapshot();
    assert!(snap.find_any_article("secret-draft").is_some());
    assert!(snap.find_published_article("secret-draft").is_none());
    assert!(!snap.all_tags.iter().any(|t| t == "private-tag"));

    // Slug traversal & invalid preset rejections.
    assert!(matches!(
        validate_slug("../etc/passwd"),
        Err(ContentError::InvalidSlug)
    ));
    assert!(matches!(
        validate_slug("UpperCase"),
        Err(ContentError::InvalidSlug)
    ));
    assert!(matches!(
        validate_slug("double--dash"),
        Err(ContentError::InvalidSlug)
    ));
    assert!(matches!(
        validate_lab_preset_url(Some("https://evil.example/lab")),
        Err(ContentError::InvalidPresetUrl)
    ));

    // Oversized markdown rejection before compiling.
    let huge = "a".repeat(MAX_ARTICLE_MARKDOWN_BYTES + 1);
    assert!(matches!(
        compile_markdown(&huge),
        Err(ContentError::PayloadTooLarge { .. })
    ));

    let _ = fs::remove_dir_all(&dir);
}
