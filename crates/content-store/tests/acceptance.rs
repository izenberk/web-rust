//! Acceptance oracles for `content-store` (Spec 09 Oracles 1–4 + boundary & XSS invariants).

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use content_store::{
    ArticleDraftInput, ArticleLang, ContentError, ContentStore, MAX_ARTICLE_MARKDOWN_BYTES,
    compile_markdown, validate_lab_preset_url, validate_slug,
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
            lang: ArticleLang::En,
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
                lang: ArticleLang::En,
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
            lang: ArticleLang::En,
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

#[test]
fn oracle_5_bilingual_crud_dedup_and_filename_isolation() {
    let dir = temp_data_dir("bilingual-crud");
    let store = ContentStore::load_or_seed(dir.clone()).expect("seed");

    // Seed includes all 4 lab guides in both EN and TH.
    let snap = store.snapshot();
    for slug in [
        "lab-01-load-arena",
        "lab-02-sympathy-lab",
        "lab-03-binary-wal",
        "lab-04-raft-chaos",
    ] {
        assert_eq!(
            snap.published_langs_for_slug(slug),
            (true, true),
            "{slug} must be seeded in both EN and TH"
        );
    }
    // Canonical listing deduplicates bilingual slugs to 1 entry per slug (3 legacy + 4 lab = 7).
    assert_eq!(snap.canonical_published_articles(None).len(), 7);
    assert_eq!(
        snap.canonical_published_articles(Some(ArticleLang::Th))
            .len(),
        4
    );

    // Create EN + TH for a new custom slug independently.
    store
        .create_article(ArticleDraftInput {
            slug: "dual-lang-demo".to_owned(),
            lang: ArticleLang::En,
            title: "Dual Language Demo".to_owned(),
            summary: "English version".to_owned(),
            tags: vec!["rust".to_owned()],
            lab_preset_url: Some("/lab?tab=raft".to_owned()),
            published: true,
            raw_markdown: "## English\n\nHello world.".to_owned(),
        })
        .expect("create en");
    store
        .create_article(ArticleDraftInput {
            slug: "dual-lang-demo".to_owned(),
            lang: ArticleLang::Th,
            title: "ตัวอย่างบทความสองภาษา".to_owned(),
            summary: "เวอร์ชันภาษาไทย".to_owned(),
            tags: vec!["rust".to_owned()],
            lab_preset_url: Some("/lab?tab=raft".to_owned()),
            published: true,
            raw_markdown: "## ภาษาไทย\n\nสวัสดีโลก".to_owned(),
        })
        .expect("create th");

    assert!(dir.join("dual-lang-demo.md").is_file());
    assert!(dir.join("dual-lang-demo.th.md").is_file());

    // Duplicate (slug, th) must fail with SlugAlreadyExists.
    assert!(matches!(
        store.create_article(ArticleDraftInput {
            slug: "dual-lang-demo".to_owned(),
            lang: ArticleLang::Th,
            title: "Duplicate".to_owned(),
            summary: "Duplicate".to_owned(),
            tags: vec![],
            lab_preset_url: None,
            published: true,
            raw_markdown: "dup".to_owned(),
        }),
        Err(ContentError::SlugAlreadyExists { .. })
    ));

    // Updating TH must leave EN completely untouched.
    store
        .update_article_lang(
            "dual-lang-demo",
            ArticleLang::Th,
            ArticleDraftInput {
                slug: "dual-lang-demo".to_owned(),
                lang: ArticleLang::Th,
                title: "อัปเดตภาษาไทย".to_owned(),
                summary: "เวอร์ชันภาษาไทยอัปเดตแล้ว".to_owned(),
                tags: vec!["rust".to_owned()],
                lab_preset_url: Some("/lab?tab=raft".to_owned()),
                published: true,
                raw_markdown: "## อัปเดต\n\nเนื้อหาใหม่".to_owned(),
            },
        )
        .expect("update th");

    let snap2 = store.snapshot();
    assert_eq!(
        snap2
            .find_published_article_lang("dual-lang-demo", ArticleLang::En)
            .expect("en intact")
            .title,
        "Dual Language Demo"
    );
    assert_eq!(
        snap2
            .find_published_article_lang("dual-lang-demo", ArticleLang::Th)
            .expect("th updated")
            .title,
        "อัปเดตภาษาไทย"
    );

    // Deleting TH leaves EN intact on disk and in cache.
    store
        .delete_article_lang("dual-lang-demo", ArticleLang::Th)
        .expect("delete th");
    assert!(!dir.join("dual-lang-demo.th.md").exists());
    assert!(dir.join("dual-lang-demo.md").is_file());
    assert_eq!(
        store.snapshot().published_langs_for_slug("dual-lang-demo"),
        (true, false)
    );

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn oracle_6_additive_seeded_manifest_preserves_legacy_edits_and_deletions() {
    let dir = temp_data_dir("manifest-upgrade");
    fs::create_dir_all(&dir).expect("mkdir");

    // Simulate a legacy <= v1.1.0 VPS directory:
    // - No .seeded-manifest yet
    // - Owner edited dual-runtime-tail-latency.md
    // - Owner deleted local-first-ai-execution-ledger.md and arlog-v2-1...md
    fs::write(
        dir.join("dual-runtime-tail-latency.md"),
        "---\nslug: dual-runtime-tail-latency\ntitle: Owner Edited Title\nsummary: Preserved edit\ntags: rust\npublished: true\npublished_at: 2026-12-04T02:00:00Z\nupdated_at: 2026-12-10T02:00:00Z\n---\n\nEdited body.\n",
    )
    .expect("write legacy edited file");

    let store = ContentStore::load_or_seed(dir.clone()).expect("upgrade boot");
    let snap = store.snapshot();

    // Owner edit must NOT be overwritten.
    assert_eq!(
        snap.find_published_article("dual-runtime-tail-latency")
            .expect("edited legacy article kept")
            .title,
        "Owner Edited Title"
    );
    // Deleted legacy articles must NOT be resurrected.
    assert!(
        snap.find_any_article("local-first-ai-execution-ledger")
            .is_none(),
        "deleted legacy article must not resurrect on upgrade"
    );
    // Newly shipped Lab Guides (4 EN + 4 TH) MUST be seeded automatically.
    assert_eq!(
        snap.published_langs_for_slug("lab-04-raft-chaos"),
        (true, true)
    );
    assert!(dir.join(".seeded-manifest").is_file());

    // Delete a newly seeded lab guide and reboot — must stay deleted.
    store
        .delete_article_lang("lab-04-raft-chaos", ArticleLang::Th)
        .expect("delete lab-04 th");
    drop(store);

    let rebooted = ContentStore::load_or_seed(dir.clone()).expect("reboot");
    assert_eq!(
        rebooted
            .snapshot()
            .published_langs_for_slug("lab-04-raft-chaos"),
        (true, false),
        "deleted lab guide must stay deleted after reboot"
    );

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn oracle_7_thai_reading_time_and_filename_lang_mismatch_fail_closed() {
    let thai_body = format!("## หัวข้อภาษาไทย\n\n{}", "ทดสอบภาษาไทย".repeat(200));
    let compiled = compile_markdown(&thai_body).expect("compile thai");
    assert!(
        compiled.reading_mins >= 2,
        "Thai reading time should account for Thai chars, got {}",
        compiled.reading_mins
    );
    assert_eq!(compiled.toc.len(), 1);
    assert_eq!(compiled.toc[0].id, "section");

    let dir = temp_data_dir("lang-mismatch");
    let store = ContentStore::load_or_seed(dir.clone()).expect("seed");
    let baseline_count = store.snapshot().all_articles.len();
    drop(store);

    // Write a .th.md file whose frontmatter claims lang: en -> must be skipped fail-closed.
    fs::write(
        dir.join("mismatched-lang.th.md"),
        "---\nslug: mismatched-lang\nlang: en\ntitle: Bad\nsummary: Bad\ntags: rust\npublished: true\n---\n\nBody\n",
    )
    .expect("write mismatched");

    let reloaded = ContentStore::load_or_seed(dir.clone()).expect("boot skips mismatched file");
    assert_eq!(reloaded.snapshot().all_articles.len(), baseline_count);
    assert!(
        reloaded
            .snapshot()
            .find_any_article("mismatched-lang")
            .is_none()
    );

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn redteam_corrupt_oversized_and_dir_manifest_never_resurrect_or_crash() {
    let dir = temp_data_dir("rt-manifest");
    let store = ContentStore::load_or_seed(dir.clone()).expect("initial seed");
    store
        .delete_article_lang("lab-04-raft-chaos", ArticleLang::Th)
        .expect("delete lab-04 th");
    drop(store);

    // 1. Corrupt non-UTF-8 .seeded-manifest -> boots cleanly, does NOT resurrect deleted seed.
    fs::write(dir.join(".seeded-manifest"), [0xFFu8, 0xFE, 0x00, 0x80]).expect("write corrupt");
    let reloaded = ContentStore::load_or_seed(dir.clone()).expect("boot with corrupt manifest");
    assert_eq!(
        reloaded
            .snapshot()
            .published_langs_for_slug("lab-04-raft-chaos"),
        (true, false),
        "corrupt manifest must never resurrect deleted seed article"
    );
    drop(reloaded);

    // 2. Oversized (> 16 KiB) .seeded-manifest -> boots cleanly, does NOT resurrect deleted seed.
    fs::write(dir.join(".seeded-manifest"), "a\n".repeat(10_000)).expect("write huge manifest");
    let reloaded2 = ContentStore::load_or_seed(dir.clone()).expect("boot with huge manifest");
    assert_eq!(
        reloaded2
            .snapshot()
            .published_langs_for_slug("lab-04-raft-chaos"),
        (true, false),
        "oversized manifest must never resurrect deleted seed article"
    );
    drop(reloaded2);

    // 3. Directory at .seeded-manifest -> boots cleanly without EISDIR failure.
    fs::remove_file(dir.join(".seeded-manifest")).expect("rm file");
    fs::create_dir(dir.join(".seeded-manifest")).expect("mkdir manifest");
    let reloaded3 = ContentStore::load_or_seed(dir.clone()).expect("boot with dir manifest");
    assert_eq!(
        reloaded3
            .snapshot()
            .published_langs_for_slug("lab-04-raft-chaos"),
        (true, false)
    );

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn redteam_additive_seeding_respects_max_articles_and_ignores_symlinks() {
    let dir = temp_data_dir("rt-cap-symlink");
    fs::create_dir_all(&dir).expect("mkdir");

    // Pre-populate MAX_ARTICLES (500) owner articles (`z-000.md`..`z-499.md`) without manifest.
    for i in 0..content_store::MAX_ARTICLES {
        let slug = format!("z-{i:03}");
        let body = format!(
            "---\nslug: {slug}\ntitle: Owner {i}\nsummary: Summary {i}\ntags: rust\npublished: true\n---\n\nBody {i}\n"
        );
        fs::write(dir.join(format!("{slug}.md")), body).expect("write owner file");
    }

    let store = ContentStore::load_or_seed(dir.clone()).expect("boot at cap");
    let snap = store.snapshot();
    assert_eq!(snap.all_articles.len(), content_store::MAX_ARTICLES);
    assert!(
        snap.find_published_article("z-499").is_some(),
        "additive seeding must not evict existing owner articles at MAX_ARTICLES"
    );
    assert!(
        snap.find_published_article("lab-01-load-arena").is_none(),
        "no new seed file written when already at MAX_ARTICLES"
    );
    drop(store);

    // Symlink test in a separate dir
    let sym_dir = temp_data_dir("rt-symlink");
    let store_sym = ContentStore::load_or_seed(sym_dir.clone()).expect("seed");
    let baseline = store_sym.snapshot().all_articles.len();
    drop(store_sym);
    #[cfg(unix)]
    {
        let _ = std::os::unix::fs::symlink("/etc/hosts", sym_dir.join("symlink-leak.md"));
        let reloaded = ContentStore::load_or_seed(sym_dir.clone()).expect("boot skips symlink");
        assert_eq!(reloaded.snapshot().all_articles.len(), baseline);
        assert!(
            reloaded
                .snapshot()
                .find_any_article("symlink-leak")
                .is_none()
        );
    }

    let _ = fs::remove_dir_all(&dir);
    let _ = fs::remove_dir_all(&sym_dir);
}

#[test]
fn redteam_cross_lang_rename_and_collision_rejection() {
    let dir = temp_data_dir("rt-rename");
    let store = ContentStore::load_or_seed(dir.clone()).expect("seed");

    store
        .create_article(ArticleDraftInput {
            slug: "move-me".to_owned(),
            lang: ArticleLang::En,
            title: "Move EN".to_owned(),
            summary: "Move summary".to_owned(),
            tags: vec!["rust".to_owned()],
            lab_preset_url: None,
            published: true,
            raw_markdown: "EN".to_owned(),
        })
        .expect("create en");

    // Rename (move-me, En) -> (move-me, Th) succeeds and removes old .md file
    store
        .update_article_lang(
            "move-me",
            ArticleLang::En,
            ArticleDraftInput {
                slug: "move-me".to_owned(),
                lang: ArticleLang::Th,
                title: "ย้ายเป็นไทย".to_owned(),
                summary: "สรุป".to_owned(),
                tags: vec!["rust".to_owned()],
                lab_preset_url: None,
                published: true,
                raw_markdown: "TH".to_owned(),
            },
        )
        .expect("cross-lang rename succeeds");
    assert!(!dir.join("move-me.md").exists());
    assert!(dir.join("move-me.th.md").is_file());

    // Add EN again, then try colliding rename (move-me, En) -> (move-me, Th) -> Conflict
    store
        .create_article(ArticleDraftInput {
            slug: "move-me".to_owned(),
            lang: ArticleLang::En,
            title: "Fresh EN".to_owned(),
            summary: "Fresh".to_owned(),
            tags: vec!["rust".to_owned()],
            lab_preset_url: None,
            published: true,
            raw_markdown: "EN2".to_owned(),
        })
        .expect("create fresh en");

    assert!(matches!(
        store.update_article_lang(
            "move-me",
            ArticleLang::En,
            ArticleDraftInput {
                slug: "move-me".to_owned(),
                lang: ArticleLang::Th,
                title: "Collide".to_owned(),
                summary: "Collide".to_owned(),
                tags: vec![],
                lab_preset_url: None,
                published: true,
                raw_markdown: "X".to_owned(),
            },
        ),
        Err(ContentError::SlugAlreadyExists { .. })
    ));

    let _ = fs::remove_dir_all(&dir);
}
