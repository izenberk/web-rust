//! Atomic Markdown disk repository + lock-free `ArcSwap<SiteCache>` snapshot store.

use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use arc_swap::ArcSwap;

static TMP_FILE_SEQ: AtomicU64 = AtomicU64::new(0);

use crate::compiler::{CompiledDocument, compile_markdown};
use crate::frontmatter::{
    parse_bool, parse_csv_tags, serialize_about_markdown, serialize_article_markdown,
    split_frontmatter,
};
use crate::model::{
    now_iso_utc, validate_lab_preset_url, validate_slug, validate_summary, validate_tags,
    validate_title,
};
use crate::{
    AboutDraftInput, AboutRecord, ArticleDraftInput, ArticleRecord, ContentError,
    MAX_ARTICLE_FILE_BYTES, MAX_ARTICLE_MARKDOWN_BYTES, MAX_ARTICLES, SiteCache, ToolRecord,
};

const ABOUT_DISK_FILENAME: &str = "_about.md";

const SEED_ARTICLES: &[(&str, &str)] = &[
    (
        "arlog-v2-1-zero-knowledge-e2ee-ledger-sync",
        include_str!("../../../content/articles/arlog-v2-1-zero-knowledge-e2ee-ledger-sync.md"),
    ),
    (
        "dual-runtime-tail-latency",
        include_str!("../../../content/articles/dual-runtime-tail-latency.md"),
    ),
    (
        "local-first-ai-execution-ledger",
        include_str!("../../../content/articles/local-first-ai-execution-ledger.md"),
    ),
];

const EMBEDDED_TOOLS: &[&str] = &[
    include_str!("../../../content/tools/arlog.md"),
    include_str!("../../../content/tools/agent-skills.md"),
    include_str!("../../../content/tools/mission-control.md"),
    include_str!("../../../content/tools/my-env.md"),
];

const EMBEDDED_ABOUT: &str = include_str!("../../../content/about.md");

/// Thread-safe content store combining serialized atomic disk writes with lock-free RAM reads.
pub struct ContentStore {
    data_dir: PathBuf,
    writer_lock: Mutex<()>,
    tools: Vec<ToolRecord>,
    cache: ArcSwap<SiteCache>,
}

impl ContentStore {
    /// Loads embedded static pages (Tools, fallback About), initializes `data_dir`, seeds inaugural
    /// articles if `data_dir` has zero `.md` files, loads optional persisted `_about.md`, and compiles all valid on-disk articles.
    ///
    /// Malformed `.md` files on disk are skipped with `tracing::error!` so the server stays online.
    pub fn load_or_seed(data_dir: PathBuf) -> Result<Self, ContentError> {
        let tools = compile_embedded_tools()?;
        let fallback_about = compile_about_document(EMBEDDED_ABOUT)?;

        fs::create_dir_all(&data_dir).map_err(|_| ContentError::IoFailure {
            context: "failed to create article data directory",
        })?;

        if !dir_has_markdown_files(&data_dir)? {
            for (slug, raw) in SEED_ARTICLES {
                let target = data_dir.join(format!("{slug}.md"));
                atomic_write_file(&data_dir, &target, raw.as_bytes())?;
            }
        }

        let about = load_about_from_dir(&data_dir, fallback_about);
        let articles = load_articles_from_dir(&data_dir)?;
        let cache = build_site_cache(articles, &tools, &about);

        Ok(Self {
            data_dir,
            writer_lock: Mutex::new(()),
            tools,
            cache: ArcSwap::from_pointee(cache),
        })
    }

    /// Returns a lock-free owned handle to the active `SiteCache`.
    #[must_use]
    pub fn snapshot(&self) -> Arc<SiteCache> {
        self.cache.load_full()
    }

    /// Returns the configured VPS article directory path.
    #[must_use]
    pub fn data_dir(&self) -> &Path {
        &self.data_dir
    }

    /// Compiles and sanitizes raw Markdown for live preview without touching disk or cache.
    pub fn preview_markdown(&self, raw_markdown: &str) -> Result<CompiledDocument, ContentError> {
        compile_markdown(raw_markdown)
    }

    /// Creates a new article atomically on disk and promotes the updated `SiteCache`.
    pub fn create_article(&self, input: ArticleDraftInput) -> Result<ArticleRecord, ContentError> {
        let _guard = self
            .writer_lock
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);

        let current = self.cache.load();
        if current.all_articles.len() >= MAX_ARTICLES {
            return Err(ContentError::ArticleLimitReached { max: MAX_ARTICLES });
        }

        let validated = validate_input(input)?;
        if current
            .all_articles
            .iter()
            .any(|a| a.slug == validated.slug)
        {
            return Err(ContentError::SlugAlreadyExists {
                slug: validated.slug,
            });
        }

        let now = now_iso_utc();
        let compiled = compile_markdown(&validated.raw_markdown)?;
        let serialized = serialize_article_markdown(&validated, &now, &now);
        if serialized.len() > MAX_ARTICLE_FILE_BYTES {
            return Err(ContentError::PayloadTooLarge {
                actual: serialized.len(),
                max: MAX_ARTICLE_FILE_BYTES,
            });
        }

        let record = ArticleRecord {
            slug: validated.slug.clone(),
            title: validated.title,
            summary: validated.summary,
            tags: validated.tags,
            lab_preset_url: validated.lab_preset_url,
            published: validated.published,
            published_at: now.clone(),
            updated_at: now,
            reading_mins: compiled.reading_mins,
            raw_markdown: validated.raw_markdown,
            compiled_html: compiled.html,
            toc: compiled.toc,
        };

        let mut next_articles = current.all_articles.clone();
        next_articles.push(record.clone());
        let next_cache = build_site_cache(next_articles, &self.tools, &current.about);

        let target = self.data_dir.join(format!("{}.md", record.slug));
        atomic_write_file(&self.data_dir, &target, serialized.as_bytes())?;
        self.cache.store(Arc::new(next_cache));

        Ok(record)
    }

    /// Updates an existing article atomically on disk (supporting optional slug rename) and promotes `SiteCache`.
    pub fn update_article(
        &self,
        existing_slug: &str,
        input: ArticleDraftInput,
    ) -> Result<ArticleRecord, ContentError> {
        let _guard = self
            .writer_lock
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);

        let existing_slug = validate_slug(existing_slug)?;
        let validated = validate_input(input)?;
        let current = self.cache.load();

        let existing = current
            .all_articles
            .iter()
            .find(|a| a.slug == existing_slug)
            .ok_or_else(|| ContentError::ArticleNotFound {
                slug: existing_slug.clone(),
            })?;

        if validated.slug != existing_slug
            && current
                .all_articles
                .iter()
                .any(|a| a.slug == validated.slug)
        {
            return Err(ContentError::SlugAlreadyExists {
                slug: validated.slug,
            });
        }

        let now = now_iso_utc();
        let published_at = if !existing.published && validated.published {
            now.clone()
        } else {
            existing.published_at.clone()
        };

        let compiled = compile_markdown(&validated.raw_markdown)?;
        let serialized = serialize_article_markdown(&validated, &published_at, &now);
        if serialized.len() > MAX_ARTICLE_FILE_BYTES {
            return Err(ContentError::PayloadTooLarge {
                actual: serialized.len(),
                max: MAX_ARTICLE_FILE_BYTES,
            });
        }

        let record = ArticleRecord {
            slug: validated.slug.clone(),
            title: validated.title,
            summary: validated.summary,
            tags: validated.tags,
            lab_preset_url: validated.lab_preset_url,
            published: validated.published,
            published_at,
            updated_at: now,
            reading_mins: compiled.reading_mins,
            raw_markdown: validated.raw_markdown,
            compiled_html: compiled.html,
            toc: compiled.toc,
        };

        let mut next_articles: Vec<ArticleRecord> = current
            .all_articles
            .iter()
            .filter(|a| a.slug != existing_slug)
            .cloned()
            .collect();
        next_articles.push(record.clone());
        let next_cache = build_site_cache(next_articles, &self.tools, &current.about);

        let new_target = self.data_dir.join(format!("{}.md", record.slug));
        atomic_write_file(&self.data_dir, &new_target, serialized.as_bytes())?;

        if record.slug != existing_slug {
            let old_target = self.data_dir.join(format!("{existing_slug}.md"));
            let _ = fs::remove_file(old_target);
            sync_dir(&self.data_dir);
        }

        self.cache.store(Arc::new(next_cache));
        Ok(record)
    }

    /// Deletes an article from disk and atomically updates `SiteCache`.
    pub fn delete_article(&self, slug: &str) -> Result<(), ContentError> {
        let _guard = self
            .writer_lock
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);

        let slug = validate_slug(slug)?;
        let current = self.cache.load();
        if !current.all_articles.iter().any(|a| a.slug == slug) {
            return Err(ContentError::ArticleNotFound { slug });
        }

        let next_articles: Vec<ArticleRecord> = current
            .all_articles
            .iter()
            .filter(|a| a.slug != slug)
            .cloned()
            .collect();
        let next_cache = build_site_cache(next_articles, &self.tools, &current.about);

        let target = self.data_dir.join(format!("{slug}.md"));
        if target.exists() {
            fs::remove_file(&target).map_err(|_| ContentError::IoFailure {
                context: "failed to remove article file",
            })?;
            sync_dir(&self.data_dir);
        }

        self.cache.store(Arc::new(next_cache));
        Ok(())
    }

    /// Updates the singleton About Me page (`/about`) atomically as `_about.md` and promotes `SiteCache`.
    pub fn update_about(&self, input: AboutDraftInput) -> Result<AboutRecord, ContentError> {
        let _guard = self
            .writer_lock
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);

        let title = validate_title(&input.title)?;
        let summary = validate_summary(&input.summary)?;
        let raw_markdown = input.raw_markdown.replace("\r\n", "\n");
        if raw_markdown.len() > MAX_ARTICLE_MARKDOWN_BYTES {
            return Err(ContentError::PayloadTooLarge {
                actual: raw_markdown.len(),
                max: MAX_ARTICLE_MARKDOWN_BYTES,
            });
        }

        let validated = AboutDraftInput {
            title,
            summary,
            raw_markdown,
        };
        let compiled = compile_markdown(&validated.raw_markdown)?;
        let now = now_iso_utc();
        let serialized = serialize_about_markdown(&validated, &now);
        if serialized.len() > MAX_ARTICLE_FILE_BYTES {
            return Err(ContentError::PayloadTooLarge {
                actual: serialized.len(),
                max: MAX_ARTICLE_FILE_BYTES,
            });
        }

        let record = AboutRecord {
            title: validated.title,
            summary: validated.summary,
            updated_at: now,
            raw_markdown: validated.raw_markdown,
            compiled_html: compiled.html,
        };

        let current = self.cache.load();
        let next_cache = build_site_cache(current.all_articles.clone(), &self.tools, &record);

        let target = self.data_dir.join(ABOUT_DISK_FILENAME);
        atomic_write_file(&self.data_dir, &target, serialized.as_bytes())?;
        self.cache.store(Arc::new(next_cache));

        Ok(record)
    }
}

fn validate_input(input: ArticleDraftInput) -> Result<ArticleDraftInput, ContentError> {
    let slug = validate_slug(&input.slug)?;
    let title = validate_title(&input.title)?;
    let summary = validate_summary(&input.summary)?;
    let tags = validate_tags(&input.tags)?;
    let lab_preset_url = validate_lab_preset_url(input.lab_preset_url.as_deref())?;
    let raw_markdown = input.raw_markdown.replace("\r\n", "\n");
    if raw_markdown.len() > MAX_ARTICLE_MARKDOWN_BYTES {
        return Err(ContentError::PayloadTooLarge {
            actual: raw_markdown.len(),
            max: MAX_ARTICLE_MARKDOWN_BYTES,
        });
    }
    Ok(ArticleDraftInput {
        slug,
        title,
        summary,
        tags,
        lab_preset_url,
        published: input.published,
        raw_markdown,
    })
}

fn dir_has_markdown_files(dir: &Path) -> Result<bool, ContentError> {
    let entries = fs::read_dir(dir).map_err(|_| ContentError::IoFailure {
        context: "failed to list article data directory",
    })?;
    for entry in entries.flatten() {
        let path = entry.path();
        if is_visible_markdown_file(&path) {
            return Ok(true);
        }
    }
    Ok(false)
}

fn is_visible_markdown_file(path: &Path) -> bool {
    let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
        return false;
    };
    !name.starts_with('.') && name != ABOUT_DISK_FILENAME && name.ends_with(".md") && path.is_file()
}

fn load_articles_from_dir(dir: &Path) -> Result<Vec<ArticleRecord>, ContentError> {
    let entries = fs::read_dir(dir).map_err(|_| ContentError::IoFailure {
        context: "failed to read article directory",
    })?;
    let mut paths: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| is_visible_markdown_file(p))
        .collect();
    paths.sort();

    let mut articles = Vec::new();
    for path in paths {
        if articles.len() >= MAX_ARTICLES {
            tracing::warn!(
                max = MAX_ARTICLES,
                "reached MAX_ARTICLES cap while scanning data_dir; skipping remaining files"
            );
            break;
        }
        match read_and_parse_article_file(&path) {
            Ok(record) => {
                if articles
                    .iter()
                    .any(|a: &ArticleRecord| a.slug == record.slug)
                {
                    tracing::error!(
                        path = %path.display(),
                        slug = %record.slug,
                        "skipping duplicate article slug on disk"
                    );
                    continue;
                }
                articles.push(record);
            }
            Err(err) => {
                tracing::error!(
                    path = %path.display(),
                    error = %err,
                    "skipping malformed article file on startup"
                );
            }
        }
    }

    Ok(articles)
}

fn read_and_parse_article_file(path: &Path) -> Result<ArticleRecord, ContentError> {
    let meta = fs::metadata(path).map_err(|_| ContentError::IoFailure {
        context: "failed to stat article file",
    })?;
    if meta.len() > MAX_ARTICLE_FILE_BYTES as u64 {
        return Err(ContentError::PayloadTooLarge {
            actual: usize::try_from(meta.len()).unwrap_or(usize::MAX),
            max: MAX_ARTICLE_FILE_BYTES,
        });
    }
    let raw = fs::read_to_string(path).map_err(|_| ContentError::IoFailure {
        context: "failed to read UTF-8 article file",
    })?;
    parse_article_document(&raw)
}

fn parse_article_document(raw: &str) -> Result<ArticleRecord, ContentError> {
    let split = split_frontmatter(raw)?;
    let slug = validate_slug(split.meta.get("slug").map(String::as_str).ok_or(
        ContentError::ParseFailure {
            detail: "missing slug",
        },
    )?)?;
    let title = validate_title(split.meta.get("title").map(String::as_str).ok_or(
        ContentError::ParseFailure {
            detail: "missing title",
        },
    )?)?;
    let summary = validate_summary(split.meta.get("summary").map(String::as_str).ok_or(
        ContentError::ParseFailure {
            detail: "missing summary",
        },
    )?)?;
    let raw_tags = split
        .meta
        .get("tags")
        .map(|s| parse_csv_tags(s))
        .unwrap_or_default();
    let tags = validate_tags(&raw_tags)?;
    let lab_preset_url =
        validate_lab_preset_url(split.meta.get("lab_preset_url").map(String::as_str))?;
    let published = parse_bool(split.meta.get("published").map(String::as_str))?;
    let now = now_iso_utc();
    let published_at = split
        .meta
        .get("published_at")
        .filter(|s| !s.trim().is_empty())
        .cloned()
        .unwrap_or_else(|| now.clone());
    let updated_at = split
        .meta
        .get("updated_at")
        .filter(|s| !s.trim().is_empty())
        .cloned()
        .unwrap_or_else(|| published_at.clone());

    let compiled = compile_markdown(split.body)?;
    Ok(ArticleRecord {
        slug,
        title,
        summary,
        tags,
        lab_preset_url,
        published,
        published_at,
        updated_at,
        reading_mins: compiled.reading_mins,
        raw_markdown: split.body.to_owned(),
        compiled_html: compiled.html,
        toc: compiled.toc,
    })
}

fn compile_embedded_tools() -> Result<Vec<ToolRecord>, ContentError> {
    let mut tools = Vec::with_capacity(EMBEDDED_TOOLS.len());
    for raw in EMBEDDED_TOOLS {
        let split = split_frontmatter(raw)?;
        let slug = validate_slug(split.meta.get("slug").map(String::as_str).unwrap_or(""))?;
        let category = split
            .meta
            .get("category")
            .cloned()
            .unwrap_or_else(|| "tool".to_owned());
        let name = validate_title(split.meta.get("name").map(String::as_str).unwrap_or(""))?;
        let tagline =
            validate_summary(split.meta.get("tagline").map(String::as_str).unwrap_or(""))?;
        let version = split.meta.get("version").cloned().unwrap_or_default();
        let summary =
            validate_summary(split.meta.get("summary").map(String::as_str).unwrap_or(""))?;
        let install_snippet = split
            .meta
            .get("install_snippet")
            .cloned()
            .unwrap_or_default();
        let sort_order = split
            .meta
            .get("sort_order")
            .and_then(|s| s.parse::<u16>().ok())
            .unwrap_or(100);
        let compiled = compile_markdown(split.body)?;
        tools.push(ToolRecord {
            slug,
            category,
            name,
            tagline,
            version,
            summary,
            install_snippet,
            compiled_html: compiled.html,
            toc: compiled.toc,
            sort_order,
        });
    }
    tools.sort_by_key(|t| t.sort_order);
    Ok(tools)
}

fn load_about_from_dir(dir: &Path, fallback: AboutRecord) -> AboutRecord {
    let path = dir.join(ABOUT_DISK_FILENAME);
    if !path.is_file() {
        return fallback;
    }
    let Ok(meta) = fs::metadata(&path) else {
        return fallback;
    };
    if meta.len() > MAX_ARTICLE_FILE_BYTES as u64 {
        tracing::error!(path = %path.display(), "oversized _about.md on disk; using fallback");
        return fallback;
    }
    match fs::read_to_string(&path).and_then(|raw| {
        compile_about_document(&raw).map_err(|err| std::io::Error::other(err.to_string()))
    }) {
        Ok(record) => record,
        Err(err) => {
            tracing::error!(
                path = %path.display(),
                error = %err,
                "malformed _about.md on disk; using embedded fallback"
            );
            fallback
        }
    }
}

fn compile_about_document(raw: &str) -> Result<AboutRecord, ContentError> {
    let split = split_frontmatter(raw)?;
    let title = validate_title(
        split
            .meta
            .get("title")
            .map(String::as_str)
            .unwrap_or("About"),
    )?;
    let summary = validate_summary(
        split
            .meta
            .get("summary")
            .map(String::as_str)
            .unwrap_or("About"),
    )?;
    let updated_at = split
        .meta
        .get("updated_at")
        .filter(|s| !s.trim().is_empty())
        .cloned()
        .unwrap_or_else(now_iso_utc);
    let compiled = compile_markdown(split.body)?;
    Ok(AboutRecord {
        title,
        summary,
        updated_at,
        raw_markdown: split.body.to_owned(),
        compiled_html: compiled.html,
    })
}

fn build_site_cache(
    mut all_articles: Vec<ArticleRecord>,
    tools: &[ToolRecord],
    about: &AboutRecord,
) -> SiteCache {
    all_articles.sort_by(|a, b| {
        b.updated_at
            .cmp(&a.updated_at)
            .then_with(|| a.slug.cmp(&b.slug))
    });

    let mut published_articles: Vec<ArticleRecord> = all_articles
        .iter()
        .filter(|a| a.published)
        .cloned()
        .collect();
    published_articles.sort_by(|a, b| {
        b.published_at
            .cmp(&a.published_at)
            .then_with(|| a.slug.cmp(&b.slug))
    });

    let mut tag_set = BTreeSet::new();
    for article in &published_articles {
        for tag in &article.tags {
            tag_set.insert(tag.clone());
        }
    }

    SiteCache {
        published_articles,
        all_articles,
        tools: tools.to_vec(),
        about: about.clone(),
        all_tags: tag_set.into_iter().collect(),
        generated_at_iso: now_iso_utc(),
    }
}

fn atomic_write_file(dir: &Path, target: &Path, bytes: &[u8]) -> Result<(), ContentError> {
    let file_name = target
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or(ContentError::InvalidSlug)?;
    let pid = std::process::id();
    let seq = TMP_FILE_SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp_path = dir.join(format!(".{file_name}.tmp.{pid}.{seq}"));

    let write_res = (|| -> std::io::Result<()> {
        let mut file = File::create(&tmp_path)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        Ok(())
    })();

    if write_res.is_err() {
        let _ = fs::remove_file(&tmp_path);
        return Err(ContentError::IoFailure {
            context: "failed to write and fsync temporary article file",
        });
    }

    if fs::rename(&tmp_path, target).is_err() {
        let _ = fs::remove_file(&tmp_path);
        return Err(ContentError::IoFailure {
            context: "failed to atomically rename temporary article file",
        });
    }

    sync_dir(dir);
    Ok(())
}

fn sync_dir(dir: &Path) {
    if let Ok(d) = File::open(dir) {
        let _ = d.sync_all();
    }
}
