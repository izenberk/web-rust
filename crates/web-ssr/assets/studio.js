// Notion / Obsidian Hybrid Block & Markdown Studio (/admin/articles/* only).
// Zero runtime dependencies, strict CSP compliant, IME-safe keyboard ergonomics.
(function () {
  "use strict";

  var form = document.getElementById("article-editor-form");
  var rawTextarea = document.getElementById("editor-markdown");
  var blocksWrap = document.getElementById("studio-blocks-wrap");
  var blocksList = document.getElementById("studio-blocks-list");
  var rawWrap = document.getElementById("studio-raw-wrap");
  var slashMenu = document.getElementById("studio-slash-menu");
  var previewOut = document.getElementById("editor-preview-output");
  var previewStatus = document.getElementById("preview-status");
  var statsEl = document.getElementById("studio-stats");
  var dirtyPill = document.getElementById("studio-dirty-pill");
  var csrfInput = document.getElementById("editor-csrf");
  var addTailBtn = document.getElementById("btn-add-tail-block");
  var isDirty = false;
  var isSubmitting = false;

  function markDirty() {
    if (isDirty) return;
    isDirty = true;
    if (dirtyPill) dirtyPill.hidden = false;
  }

  if (!form || !rawTextarea || !blocksWrap || !blocksList || !rawWrap || !slashMenu) {
    return;
  }

  var LANGS = ["rust", "bash", "json", "toml", "yaml", "sql", "ts", "ini", "text"];
  var BLOCK_TYPES = [
    { type: "p", title: "Paragraph", desc: "Plain prose block", key: "/p" },
    { type: "h1", title: "Heading 1", desc: "Top-level heading (# )", key: "/h1" },
    { type: "h2", title: "Heading 2", desc: "Major section heading (## )", key: "/h2" },
    { type: "h3", title: "Heading 3", desc: "Subsection heading (### )", key: "/h3" },
    { type: "code", title: "Code Block", desc: "Syntax-highlighted fenced code (```)", key: "/code" },
    { type: "quote", title: "Callout / Quote", desc: "Highlighted blockquote note (> )", key: "/quote" },
    { type: "ul", title: "Bullet List", desc: "Unordered list items (- )", key: "/list" },
    { type: "ol", title: "Numbered List", desc: "Ordered step-by-step list (1. )", key: "/num" },
    { type: "table", title: "Markdown Table", desc: "Structured comparison table", key: "/table" },
    { type: "hr", title: "Divider", desc: "Horizontal section rule (---)", key: "/hr" },
  ];

  var supportsFieldSizing =
    typeof CSS !== "undefined" && typeof CSS.supports === "function" && CSS.supports("field-sizing", "content");

  function isImeEnter(ev) {
    return !!(ev.isComposing || ev.keyCode === 229);
  }

  function replaceTextRange(textarea, start, end, replacement) {
    var val = textarea.value;
    textarea.value = val.slice(0, start) + replacement + val.slice(end);
    var nextPos = start + replacement.length;
    textarea.setSelectionRange(nextPos, nextPos);
    textarea.dispatchEvent(new Event("input", { bubbles: true }));
  }

  function outdentCurrentLine(textarea) {
    var pos = textarea.selectionStart || 0;
    var end = textarea.selectionEnd || pos;
    var val = textarea.value;
    var lineStart = val.lastIndexOf("\n", pos - 1) + 1;
    var lineSlice = val.slice(lineStart);
    var removeCount = 0;
    if (lineSlice.startsWith("  ")) removeCount = 2;
    else if (lineSlice.startsWith("\t") || lineSlice.startsWith(" ")) removeCount = 1;
    if (removeCount === 0) return;
    textarea.value = val.slice(0, lineStart) + val.slice(lineStart + removeCount);
    var nextStart = Math.max(lineStart, pos - removeCount);
    var nextEnd = Math.max(lineStart, end - removeCount);
    textarea.setSelectionRange(nextStart, nextEnd);
    textarea.dispatchEvent(new Event("input", { bubbles: true }));
  }

  function focusFirstBodyLine() {
    if (currentMode === "markdown") {
      rawTextarea.focus();
      rawTextarea.setSelectionRange(0, 0);
      return;
    }
    if (blocks.length === 0) {
      blocks.push({ type: "p", text: "" });
      renderBlocks(0, 0);
      syncBlocksToRaw();
      return;
    }
    if (blocks[0].type === "hr") {
      blocks.splice(0, 0, { type: "p", text: "" });
      renderBlocks(0, 0);
      syncBlocksToRaw();
      return;
    }
    var first = blocksList.querySelector('[data-block-idx="0"] .block-input');
    if (first) {
      first.focus();
      first.setSelectionRange(0, 0);
    }
  }

  function focusAdjacentBlock(fromIdx, delta) {
    var i = fromIdx + delta;
    while (i >= 0 && i < blocks.length) {
      if (blocks[i].type !== "hr") {
        var target = blocksList.querySelector('[data-block-idx="' + i + '"] .block-input');
        if (target) {
          target.focus();
          var caret = delta > 0 ? 0 : target.value.length;
          target.setSelectionRange(caret, caret);
          return true;
        }
      }
      i += delta;
    }
    return false;
  }

  var blocks = [];
  var activeBlockIndex = 0;
  var currentMode = "blocks"; // "blocks" | "markdown" | "split" | "preview"
  var slashState = { open: false, blockIdx: -1, query: "", selected: 0, items: [] };
  var dragSourceIdx = -1;
  var previewTimer = null;
  var lastPreviewMd = null;

  // --- Markdown <-> Blocks Parser & Serializer ---

  function parseMarkdownToBlocks(md) {
    var normalized = (md || "").replace(/\r\n/g, "\n");
    var lines = normalized.split("\n");
    var result = [];
    var i = 0;

    while (i < lines.length) {
      var line = lines[i];
      if (line.trim() === "") {
        i += 1;
        continue;
      }

      // Fenced code block ```lang
      var fenceMatch = line.match(/^```([A-Za-z0-9_-]*)\s*$/);
      if (fenceMatch) {
        var lang = (fenceMatch[1] || "rust").toLowerCase();
        if (LANGS.indexOf(lang) === -1) lang = "text";
        var codeLines = [];
        i += 1;
        while (i < lines.length && !/^```\s*$/.test(lines[i])) {
          codeLines.push(lines[i]);
          i += 1;
        }
        if (i < lines.length) i += 1;
        result.push({ type: "code", lang: lang, text: codeLines.join("\n") });
        continue;
      }

      // Divider ---
      if (/^(\*\*\*+|---+|___+)\s*$/.test(line.trim())) {
        result.push({ type: "hr", text: "" });
        i += 1;
        continue;
      }

      // Heading 1 / Heading 2 / Heading 3
      var h1Match = line.match(/^#\s+(.*)$/);
      if (h1Match) {
        result.push({ type: "h1", text: h1Match[1] });
        i += 1;
        continue;
      }
      var h2Match = line.match(/^##\s+(.*)$/);
      if (h2Match) {
        result.push({ type: "h2", text: h2Match[1] });
        i += 1;
        continue;
      }
      var h3Match = line.match(/^###\s+(.*)$/);
      if (h3Match) {
        result.push({ type: "h3", text: h3Match[1] });
        i += 1;
        continue;
      }

      // Blockquote >
      if (/^>\s?/.test(line)) {
        var qLines = [];
        while (i < lines.length && /^>\s?/.test(lines[i])) {
          qLines.push(lines[i].replace(/^>\s?/, ""));
          i += 1;
        }
        result.push({ type: "quote", text: qLines.join("\n") });
        continue;
      }

      // Markdown table (| col | ... followed by | --- |)
      if (line.trim().startsWith("|") && i + 1 < lines.length && /^\|[\s:|-]+\|?/.test(lines[i + 1].trim())) {
        var tLines = [];
        while (i < lines.length && lines[i].trim().startsWith("|")) {
          tLines.push(lines[i]);
          i += 1;
        }
        result.push({ type: "table", text: tLines.join("\n") });
        continue;
      }

      // Bullet list (- or *)
      if (/^\s*[-*]\s+/.test(line)) {
        var ulLines = [];
        while (i < lines.length && /^\s*[-*]\s+/.test(lines[i])) {
          ulLines.push(lines[i].replace(/^\s*[-*]\s+/, ""));
          i += 1;
        }
        result.push({ type: "ul", text: ulLines.join("\n") });
        continue;
      }

      // Numbered list (1. )
      if (/^\s*\d+\.\s+/.test(line)) {
        var olLines = [];
        while (i < lines.length && /^\s*\d+\.\s+/.test(lines[i])) {
          olLines.push(lines[i].replace(/^\s*\d+\.\s+/, ""));
          i += 1;
        }
        result.push({ type: "ol", text: olLines.join("\n") });
        continue;
      }

      // Paragraph (accumulate consecutive non-special lines)
      var pLines = [line];
      i += 1;
      while (
        i < lines.length &&
        lines[i].trim() !== "" &&
        !/^```/.test(lines[i]) &&
        !/^#{1,3}\s+/.test(lines[i]) &&
        !/^>\s?/.test(lines[i]) &&
        !/^\s*[-*]\s+/.test(lines[i]) &&
        !/^\s*\d+\.\s+/.test(lines[i]) &&
        !/^(\*\*\*+|---+|___+)\s*$/.test(lines[i].trim())
      ) {
        pLines.push(lines[i]);
        i += 1;
      }
      result.push({ type: "p", text: pLines.join("\n") });
    }

    if (result.length === 0) {
      result.push({ type: "p", text: "" });
    }
    return result;
  }

  function serializeBlocksToMarkdown(list) {
    var chunks = [];
    for (var i = 0; i < list.length; i++) {
      var b = list[i];
      var text = (b.text || "").replace(/\r\n/g, "\n");
      if (b.type === "hr") {
        chunks.push("---");
      } else if (b.type === "h1") {
        if (text.trim()) chunks.push("# " + text.trim());
      } else if (b.type === "h2") {
        if (text.trim()) chunks.push("## " + text.trim());
      } else if (b.type === "h3") {
        if (text.trim()) chunks.push("### " + text.trim());
      } else if (b.type === "code") {
        var lang = b.lang || "rust";
        chunks.push("```" + lang + "\n" + text.replace(/\n+$/, "") + "\n```");
      } else if (b.type === "quote") {
        if (text.trim()) {
          chunks.push(
            text
              .split("\n")
              .map(function (l) {
                return "> " + l;
              })
              .join("\n")
          );
        }
      } else if (b.type === "ul") {
        var ulOut = text
          .split("\n")
          .filter(function (l) {
            return l.trim().length > 0;
          })
          .map(function (l) {
            return "- " + l;
          })
          .join("\n");
        if (ulOut) chunks.push(ulOut);
      } else if (b.type === "ol") {
        var olOut = text
          .split("\n")
          .filter(function (l) {
            return l.trim().length > 0;
          })
          .map(function (l, idx) {
            return String(idx + 1) + ". " + l;
          })
          .join("\n");
        if (olOut) chunks.push(olOut);
      } else if (b.type === "table") {
        if (text.trim()) chunks.push(text.trim());
      } else {
        if (text.trim()) chunks.push(text.trim());
      }
    }
    return chunks.join("\n\n");
  }

  function syncBlocksToRaw() {
    rawTextarea.value = serializeBlocksToMarkdown(blocks);
    markDirty();
    updateStats();
    schedulePreview();
  }

  function updateStats() {
    if (!statsEl) return;
    var text = rawTextarea.value || "";
    var trimmed = text.trim();
    var words = trimmed ? trimmed.split(/\s+/).length : 0;
    var thaiMatches = text.match(/[\u0E00-\u0E7F]/g);
    var thaiChars = thaiMatches ? thaiMatches.length : 0;
    var mins = Math.max(1, Math.ceil(words / 220), Math.ceil(thaiChars / 1000));
    statsEl.textContent = words + " words \u00b7 " + mins + " min read";
  }

  function autoResizeFallback(el) {
    if (supportsFieldSizing || !el) return;
    el.style.height = "auto";
    el.style.height = Math.max(34, el.scrollHeight) + "px";
  }

  // --- Live Debounced Server-Sanitized Preview ---

  function schedulePreview(immediate) {
    if (currentMode !== "split" && currentMode !== "preview") return;
    if (previewTimer) window.clearTimeout(previewTimer);
    previewTimer = window.setTimeout(runServerPreview, immediate ? 10 : 320);
  }

  function runServerPreview() {
    if (!previewOut || !csrfInput) return;
    var md = rawTextarea.value || "";
    if (md === lastPreviewMd) return;
    lastPreviewMd = md;

    if (previewStatus) previewStatus.textContent = "Rendering...";
    var body = new URLSearchParams();
    body.set("csrf_token", csrfInput.value);
    body.set("raw_markdown", md);

    fetch("/admin/articles/preview", {
      method: "POST",
      credentials: "same-origin",
      headers: { "Content-Type": "application/x-www-form-urlencoded" },
      body: body.toString(),
    })
      .then(function (resp) {
        if (!resp.ok) throw new Error("HTTP " + resp.status);
        return resp.text();
      })
      .then(function (sanitizedHtml) {
        previewOut.innerHTML = sanitizedHtml || '<p class="muted">Empty article body.</p>';
        if (previewStatus) previewStatus.textContent = "Synced";
      })
      .catch(function (err) {
        if (previewStatus) previewStatus.textContent = "Preview error (" + err.message + ")";
      });
  }

  // --- Slash Command Palette ---

  function openSlashMenu(blockIdx, anchorEl, query) {
    var q = (query || "").toLowerCase();
    var filtered = BLOCK_TYPES.filter(function (item) {
      return (
        !q ||
        item.title.toLowerCase().indexOf(q) !== -1 ||
        item.type.indexOf(q) !== -1 ||
        item.key.indexOf(q) !== -1
      );
    });
    if (filtered.length === 0) {
      closeSlashMenu();
      return;
    }

    slashState = {
      open: true,
      blockIdx: blockIdx,
      query: q,
      selected: Math.min(slashState.selected, filtered.length - 1),
      items: filtered,
    };
    if (slashState.selected < 0) slashState.selected = 0;

    renderSlashMenuItems();
    var rect = anchorEl.getBoundingClientRect();
    var top = Math.min(window.innerHeight - 310, rect.bottom + 6);
    var left = Math.min(window.innerWidth - 285, Math.max(12, rect.left));
    slashMenu.style.top = Math.max(12, top) + "px";
    slashMenu.style.left = left + "px";
    slashMenu.hidden = false;
  }

  function renderSlashMenuItems() {
    slashMenu.replaceChildren();
    for (var i = 0; i < slashState.items.length; i++) {
      var item = slashState.items[i];
      var btn = document.createElement("button");
      btn.type = "button";
      btn.className = "slash-item";
      btn.setAttribute("role", "option");
      btn.setAttribute("aria-selected", i === slashState.selected ? "true" : "false");

      var left = document.createElement("span");
      var t = document.createElement("div");
      t.className = "slash-item-title";
      t.textContent = item.title;
      var d = document.createElement("div");
      d.className = "slash-item-desc";
      d.textContent = item.desc;
      left.append(t, d);

      var k = document.createElement("span");
      k.className = "slash-item-key mono";
      k.textContent = item.key;

      btn.append(left, k);
      (function (chosen) {
        btn.addEventListener("mousedown", function (ev) {
          ev.preventDefault();
          applySlashSelection(chosen.type);
        });
      })(item);
      slashMenu.appendChild(btn);
    }
  }

  function closeSlashMenu() {
    slashState.open = false;
    slashMenu.hidden = true;
    var openRows = blocksList.querySelectorAll(".studio-block.is-menu-open");
    for (var i = 0; i < openRows.length; i++) {
      openRows[i].classList.remove("is-menu-open");
    }
  }

  function openBlockActionMenu(blockIdx, anchorEl, rowEl) {
    closeSlashMenu();
    if (blockIdx < 0 || blockIdx >= blocks.length) return;
    slashState = { open: true, blockIdx: blockIdx, query: "", selected: 0, items: [] };
    if (rowEl) rowEl.classList.add("is-menu-open");

    slashMenu.replaceChildren();

    var addSection = function (label) {
      var h = document.createElement("div");
      h.className = "block-menu-section mono";
      h.textContent = label;
      slashMenu.appendChild(h);
    };
    var addSep = function () {
      var sep = document.createElement("div");
      sep.className = "block-menu-sep";
      slashMenu.appendChild(sep);
    };
    var addAction = function (title, shortcut, isDanger, onClick) {
      var btn = document.createElement("button");
      btn.type = "button";
      btn.className = isDanger ? "slash-item slash-item-danger" : "slash-item";
      var lbl = document.createElement("span");
      lbl.className = "slash-item-title";
      lbl.textContent = title;
      var sc = document.createElement("span");
      sc.className = "slash-item-key mono";
      sc.textContent = shortcut;
      btn.append(lbl, sc);
      btn.addEventListener("mousedown", function (ev) {
        ev.preventDefault();
        closeSlashMenu();
        onClick();
      });
      slashMenu.appendChild(btn);
    };

    addSection("Actions");
    addAction("Move Up", "Alt+\u2191", false, function () {
      moveBlock(blockIdx, blockIdx - 1);
    });
    addAction("Move Down", "Alt+\u2193", false, function () {
      moveBlock(blockIdx, blockIdx + 1);
    });
    addAction("Duplicate", "", false, function () {
      var copy = {
        type: blocks[blockIdx].type,
        lang: blocks[blockIdx].lang,
        text: blocks[blockIdx].text,
      };
      blocks.splice(blockIdx + 1, 0, copy);
      renderBlocks(blockIdx + 1, 0);
      syncBlocksToRaw();
    });
    addAction("Delete Block", "Del", true, function () {
      removeBlock(blockIdx);
    });

    addSep();
    addSection("Turn Into");
    for (var t = 0; t < BLOCK_TYPES.length; t++) {
      (function (bt) {
        var activeMark = blocks[blockIdx].type === bt.type ? "\u2713" : bt.key;
        addAction(bt.title, activeMark, false, function () {
          blocks[blockIdx].type = bt.type;
          if (bt.type === "code" && !blocks[blockIdx].lang) blocks[blockIdx].lang = "rust";
          if (bt.type === "table" && !(blocks[blockIdx].text || "").trim()) {
            blocks[blockIdx].text = defaultTextForType("table");
          }
          if (bt.type === "hr") {
            blocks[blockIdx].text = "";
            blocks.splice(blockIdx + 1, 0, { type: "p", text: "" });
            renderBlocks(blockIdx + 1, 0);
          } else {
            renderBlocks(blockIdx, (blocks[blockIdx].text || "").length);
          }
          syncBlocksToRaw();
        });
      })(BLOCK_TYPES[t]);
    }

    var rect = anchorEl.getBoundingClientRect();
    var top = Math.min(window.innerHeight - 310, rect.bottom + 4);
    var left = Math.min(window.innerWidth - 285, Math.max(12, rect.left));
    slashMenu.style.top = Math.max(12, top) + "px";
    slashMenu.style.left = left + "px";
    slashMenu.hidden = false;
  }

  function defaultTextForType(type) {
    if (type === "table") {
      return "| Column A | Column B |\n| :--- | :--- |\n| Value 1 | Value 2 |";
    }
    return "";
  }

  function applySlashSelection(newType) {
    var idx = slashState.blockIdx;
    closeSlashMenu();
    if (idx < 0 || idx >= blocks.length) return;
    blocks[idx] = {
      type: newType,
      lang: newType === "code" ? "rust" : undefined,
      text: defaultTextForType(newType),
    };
    if (newType === "hr") {
      blocks.splice(idx + 1, 0, { type: "p", text: "" });
      renderBlocks(idx + 1, 0);
    } else {
      renderBlocks(idx, 0);
    }
    syncBlocksToRaw();
  }

  // --- Inline Formatting Helpers ---

  function wrapSelection(textarea, before, after, placeholder) {
    if (!textarea) return;
    var start = textarea.selectionStart || 0;
    var end = textarea.selectionEnd || 0;
    var val = textarea.value;
    var selected = val.slice(start, end) || placeholder;
    textarea.value = val.slice(0, start) + before + selected + after + val.slice(end);
    var newStart = start + before.length;
    var newEnd = newStart + selected.length;
    textarea.focus();
    textarea.setSelectionRange(newStart, newEnd);
    textarea.dispatchEvent(new Event("input", { bubbles: true }));
  }

  function applyFormatAction(fmt) {
    var target =
      currentMode === "markdown"
        ? rawTextarea
        : blocksList.querySelector('[data-block-idx="' + activeBlockIndex + '"] .block-input');
    if (!target) target = rawTextarea;

    if (fmt === "bold") wrapSelection(target, "**", "**", "bold text");
    else if (fmt === "italic") wrapSelection(target, "*", "*", "italic text");
    else if (fmt === "code") wrapSelection(target, "`", "`", "code");
    else if (fmt === "link") wrapSelection(target, "[", "](https://)", "link text");
  }

  function insertBlockAtActive(type) {
    if (currentMode === "markdown") {
      var snippet =
        type === "h1"
          ? "\n\n# Heading 1\n\n"
          : type === "h2"
            ? "\n\n## Heading 2\n\n"
            : type === "h3"
              ? "\n\n### Heading 3\n\n"
              : type === "code"
                ? "\n\n```rust\n// code\n```\n\n"
                : type === "quote"
                  ? "\n\n> Callout note\n\n"
                  : type === "ul"
                    ? "\n\n- Item 1\n- Item 2\n\n"
                    : type === "table"
                      ? "\n\n| Column A | Column B |\n| :--- | :--- |\n| Value 1 | Value 2 |\n\n"
                      : "\n\n---\n\n";
      wrapSelection(rawTextarea, snippet, "", "");
      return;
    }

    var insertIdx = Math.min(blocks.length, Math.max(0, activeBlockIndex + 1));
    blocks.splice(insertIdx, 0, {
      type: type,
      lang: type === "code" ? "rust" : undefined,
      text: defaultTextForType(type),
    });
    if (type === "hr") {
      blocks.splice(insertIdx + 1, 0, { type: "p", text: "" });
      renderBlocks(insertIdx + 1, 0);
    } else {
      renderBlocks(insertIdx, 0);
    }
    syncBlocksToRaw();
  }

  // --- Block Renderer & Interaction ---

  function placeholderForBlock(type) {
    if (type === "h1") return "Heading 1...";
    if (type === "h2") return "Heading 2...";
    if (type === "h3") return "Heading 3...";
    if (type === "code") return "// Write code... (Tab indents · Ctrl+Enter exits block)";
    if (type === "quote") return "Callout or blockquote... (Enter twice exits)";
    if (type === "ul") return "Bullet item... (Enter next item · Enter twice exits)";
    if (type === "ol") return "Numbered step... (Enter next step · Enter twice exits)";
    if (type === "table") return "| Col A | Col B | (Ctrl+Enter exits table)";
    return "Write prose, or start with #, ##, ###, >, -, 1., ``` or / ...";
  }

  function moveBlock(fromIdx, toIdx) {
    if (toIdx < 0 || toIdx >= blocks.length || fromIdx === toIdx) return;
    var moved = blocks.splice(fromIdx, 1)[0];
    blocks.splice(toIdx, 0, moved);
    renderBlocks(toIdx, 0);
    syncBlocksToRaw();
  }

  function removeBlock(idx) {
    if (blocks.length <= 1) {
      blocks[0] = { type: "p", text: "" };
      renderBlocks(0, 0);
      syncBlocksToRaw();
      return;
    }
    blocks.splice(idx, 1);
    var nextFocus = Math.max(0, idx - 1);
    renderBlocks(nextFocus, (blocks[nextFocus].text || "").length);
    syncBlocksToRaw();
  }

  function renderBlocks(focusIdx, caretPos) {
    blocksList.replaceChildren();
    var frag = document.createDocumentFragment();

    for (var i = 0; i < blocks.length; i++) {
      frag.appendChild(createBlockRow(blocks[i], i));
    }
    blocksList.appendChild(frag);

    if (typeof focusIdx === "number" && focusIdx >= 0 && focusIdx < blocks.length) {
      activeBlockIndex = focusIdx;
      var target = blocksList.querySelector('[data-block-idx="' + focusIdx + '"] .block-input');
      if (target) {
        target.focus();
        var pos = typeof caretPos === "number" ? Math.min(caretPos, target.value.length) : target.value.length;
        target.setSelectionRange(pos, pos);
      }
    }
  }

  function createBlockRow(block, idx) {
    var row = document.createElement("div");
    row.className = "studio-block";
    row.setAttribute("data-block-idx", String(idx));
    row.setAttribute("data-block-type", block.type);
    row.draggable = true;

    row.addEventListener("dragstart", function (ev) {
      dragSourceIdx = idx;
      if (ev.dataTransfer) {
        ev.dataTransfer.effectAllowed = "move";
        ev.dataTransfer.setData("text/plain", String(idx));
      }
    });
    row.addEventListener("dragover", function (ev) {
      ev.preventDefault();
      row.classList.add("is-drag-over");
    });
    row.addEventListener("dragleave", function () {
      row.classList.remove("is-drag-over");
    });
    row.addEventListener("drop", function (ev) {
      ev.preventDefault();
      row.classList.remove("is-drag-over");
      if (dragSourceIdx !== -1 && dragSourceIdx !== idx) {
        moveBlock(dragSourceIdx, idx);
      }
      dragSourceIdx = -1;
    });

    // Left Gutter: + (insert below) and drag handle
    var gutter = document.createElement("div");
    gutter.className = "block-gutter";

    var addBtn = document.createElement("button");
    addBtn.type = "button";
    addBtn.tabIndex = -1;
    addBtn.className = "gutter-btn";
    addBtn.title = "Insert block below";
    addBtn.textContent = "+";
    addBtn.addEventListener("click", function () {
      blocks.splice(idx + 1, 0, { type: "p", text: "" });
      renderBlocks(idx + 1, 0);
      syncBlocksToRaw();
      var newInput = blocksList.querySelector('[data-block-idx="' + (idx + 1) + '"] .block-input');
      if (newInput) openSlashMenu(idx + 1, newInput, "");
    });

    var dragHandle = document.createElement("button");
    dragHandle.type = "button";
    dragHandle.tabIndex = -1;
    dragHandle.className = "gutter-btn gutter-drag";
    dragHandle.title = "Click for block options · Drag to reorder";
    dragHandle.textContent = "\u22ee\u22ee";
    dragHandle.addEventListener("click", function (ev) {
      ev.stopPropagation();
      openBlockActionMenu(idx, dragHandle, row);
    });

    gutter.append(addBtn, dragHandle);

    // Block Body (Zero layout-shifting hover bars!)
    var body = document.createElement("div");
    body.className = "block-body";

    if (block.type === "code") {
      var codeHeader = document.createElement("div");
      codeHeader.className = "block-code-header";

      var badge = document.createElement("span");
      badge.className = "block-code-badge mono";
      badge.textContent = "CODE BLOCK";

      var langSelect = document.createElement("select");
      langSelect.tabIndex = -1;
      langSelect.className = "block-lang-select";
      langSelect.setAttribute("aria-label", "Code language");
      for (var l = 0; l < LANGS.length; l++) {
        var lo = document.createElement("option");
        lo.value = LANGS[l];
        lo.textContent = LANGS[l];
        if (LANGS[l] === (block.lang || "rust")) lo.selected = true;
        langSelect.appendChild(lo);
      }
      langSelect.addEventListener("change", function () {
        blocks[idx].lang = langSelect.value;
        syncBlocksToRaw();
      });

      codeHeader.append(badge, langSelect);
      body.appendChild(codeHeader);
    }

    if (block.type === "hr") {
      var hr = document.createElement("hr");
      hr.className = "block-hr-line";
      body.appendChild(hr);
    } else {
      var input = document.createElement("textarea");
      input.className = "block-input";
      input.rows = block.type === "code" || block.type === "table" ? 4 : 1;
      input.value = block.text || "";
      input.placeholder = placeholderForBlock(block.type);
      input.setAttribute("aria-label", "Block " + (idx + 1) + " (" + block.type + ")");

      input.addEventListener("focus", function () {
        activeBlockIndex = idx;
      });

      input.addEventListener("input", function () {
        var val = input.value;
        blocks[idx].text = val;
        autoResizeFallback(input);

        // Obsidian/Notion live Markdown prefix auto-transforms on paragraph blocks
        if (blocks[idx].type === "p") {
          if (val.startsWith("# ")) {
            blocks[idx] = { type: "h1", text: val.slice(2) };
            renderBlocks(idx, blocks[idx].text.length);
            syncBlocksToRaw();
            return;
          }
          if (val.startsWith("## ")) {
            blocks[idx] = { type: "h2", text: val.slice(3) };
            renderBlocks(idx, blocks[idx].text.length);
            syncBlocksToRaw();
            return;
          }
          if (val.startsWith("### ")) {
            blocks[idx] = { type: "h3", text: val.slice(4) };
            renderBlocks(idx, blocks[idx].text.length);
            syncBlocksToRaw();
            return;
          }
          if (val.startsWith("> ")) {
            blocks[idx] = { type: "quote", text: val.slice(2) };
            renderBlocks(idx, blocks[idx].text.length);
            syncBlocksToRaw();
            return;
          }
          if (val.startsWith("- ") || val.startsWith("* ")) {
            blocks[idx] = { type: "ul", text: val.slice(2) };
            renderBlocks(idx, blocks[idx].text.length);
            syncBlocksToRaw();
            return;
          }
          var olPrefix = val.match(/^\d+\.\s/);
          if (olPrefix) {
            blocks[idx] = { type: "ol", text: val.slice(olPrefix[0].length) };
            renderBlocks(idx, blocks[idx].text.length);
            syncBlocksToRaw();
            return;
          }
          var codeSpace = val.match(/^```([A-Za-z0-9_-]*)\s$/);
          if (codeSpace) {
            var codeLang = (codeSpace[1] || "rust").toLowerCase();
            if (LANGS.indexOf(codeLang) === -1) codeLang = "text";
            blocks[idx] = { type: "code", lang: codeLang, text: "" };
            renderBlocks(idx, 0);
            syncBlocksToRaw();
            return;
          }
          if (val === "--- ") {
            blocks[idx] = { type: "hr", text: "" };
            blocks.splice(idx + 1, 0, { type: "p", text: "" });
            renderBlocks(idx + 1, 0);
            syncBlocksToRaw();
            return;
          }
          if (val.startsWith("/")) {
            openSlashMenu(idx, input, val.slice(1));
          } else if (slashState.open && slashState.blockIdx === idx) {
            closeSlashMenu();
          }
        }
        syncBlocksToRaw();
      });

      input.addEventListener("keydown", function (ev) {
        // Slash command menu navigation (IME-safe Enter handling)
        if (slashState.open && slashState.blockIdx === idx) {
          if (ev.key === "ArrowDown") {
            ev.preventDefault();
            slashState.selected = (slashState.selected + 1) % slashState.items.length;
            renderSlashMenuItems();
            return;
          }
          if (ev.key === "ArrowUp") {
            ev.preventDefault();
            slashState.selected =
              (slashState.selected - 1 + slashState.items.length) % slashState.items.length;
            renderSlashMenuItems();
            return;
          }
          if (ev.key === "Escape") {
            ev.preventDefault();
            closeSlashMenu();
            return;
          }
          if (ev.key === "Enter") {
            ev.preventDefault();
            if (ev.isComposing || ev.keyCode === 229) return;
            var chosen = slashState.items[slashState.selected];
            if (chosen) applySlashSelection(chosen.type);
            return;
          }
        }

        // Alt+ArrowUp / Alt+ArrowDown reorders block
        if (ev.altKey && ev.key === "ArrowUp") {
          ev.preventDefault();
          moveBlock(idx, idx - 1);
          return;
        }
        if (ev.altKey && ev.key === "ArrowDown") {
          ev.preventDefault();
          moveBlock(idx, idx + 1);
          return;
        }

        // Tab / Shift+Tab:
        // - In code/table blocks: indent or outdent 2 spaces.
        // - In all other blocks: jump directly to next/previous block input (skipping gutter chrome).
        if (ev.key === "Tab") {
          ev.preventDefault();
          if (blocks[idx].type === "code" || blocks[idx].type === "table") {
            if (ev.shiftKey) {
              outdentCurrentLine(input);
            } else {
              wrapSelection(input, "  ", "", "");
            }
            return;
          }
          if (ev.shiftKey) {
            if (!focusAdjacentBlock(idx, -1)) {
              var prevField = document.getElementById("editor-summary") || document.getElementById("editor-title");
              if (prevField) prevField.focus();
            }
          } else if (!focusAdjacentBlock(idx, 1)) {
            var saveBtn = document.getElementById("btn-studio-save");
            if (saveBtn) saveBtn.focus();
          }
          return;
        }

        // Ctrl+Enter / Cmd+Enter breaks out of any block (code, table, list, quote) into a new paragraph below
        if ((ev.ctrlKey || ev.metaKey) && ev.key === "Enter") {
          ev.preventDefault();
          blocks.splice(idx + 1, 0, { type: "p", text: "" });
          renderBlocks(idx + 1, 0);
          syncBlocksToRaw();
          return;
        }

        // Inline formatting shortcuts
        if ((ev.ctrlKey || ev.metaKey) && !ev.shiftKey) {
          var k = ev.key.toLowerCase();
          if (k === "b") {
            ev.preventDefault();
            applyFormatAction("bold");
            return;
          }
          if (k === "i") {
            ev.preventDefault();
            applyFormatAction("italic");
            return;
          }
          if (k === "e") {
            ev.preventDefault();
            applyFormatAction("code");
            return;
          }
          if (k === "k") {
            ev.preventDefault();
            applyFormatAction("link");
            return;
          }
        }

        // Notion/Obsidian Enter in Lists & Quotes:
        // Enter adds next item; Enter on an empty line (double-Enter) breaks out into a new Paragraph block.
        if (
          ev.key === "Enter" &&
          !ev.shiftKey &&
          !ev.ctrlKey &&
          !ev.metaKey &&
          (blocks[idx].type === "ul" || blocks[idx].type === "ol" || blocks[idx].type === "quote")
        ) {
          var lPos = input.selectionStart || 0;
          var lEnd = input.selectionEnd || lPos;
          if (lPos === lEnd) {
            var lVal = input.value;
            var lStart = lVal.lastIndexOf("\n", lPos - 1) + 1;
            var lNlAfter = lVal.indexOf("\n", lPos);
            var lLineEnd = lNlAfter === -1 ? lVal.length : lNlAfter;
            var curLine = lVal.slice(lStart, lLineEnd);

            if (curLine.trim() === "") {
              ev.preventDefault();
              if (isImeEnter(ev)) return;

              if (lVal.trim() === "") {
                blocks[idx] = { type: "p", text: "" };
                renderBlocks(idx, 0);
                syncBlocksToRaw();
                return;
              }

              var beforeList = lVal.slice(0, lStart).replace(/\n+$/, "");
              var afterList = lVal.slice(lLineEnd).replace(/^\n+/, "");
              var origType = blocks[idx].type;
              blocks[idx].text = beforeList;
              blocks.splice(idx + 1, 0, { type: "p", text: "" });
              if (afterList) {
                blocks.splice(idx + 2, 0, { type: origType, text: afterList });
              }
              renderBlocks(idx + 1, 0);
              syncBlocksToRaw();
              return;
            }
          }
          return;
        }

        // Code block Enter preserves leading indentation (Obsidian / VS Code style)
        if (
          ev.key === "Enter" &&
          !ev.shiftKey &&
          !ev.ctrlKey &&
          !ev.metaKey &&
          blocks[idx].type === "code"
        ) {
          ev.preventDefault();
          if (isImeEnter(ev)) return;
          var cPos = input.selectionStart || 0;
          var cEnd = input.selectionEnd || cPos;
          var cVal = input.value;
          var cLineStart = cVal.lastIndexOf("\n", cPos - 1) + 1;
          var cPrefix = cVal.slice(cLineStart, cPos);
          var cIndentMatch = cPrefix.match(/^[ \t]*/);
          var cIndent = cIndentMatch ? cIndentMatch[0] : "";
          replaceTextRange(input, cPos, cEnd, "\n" + cIndent);
          return;
        }

        // IME-safe Enter in Paragraph / Headings splits or inserts new block below (Notion model; Shift+Enter = soft line break)
        if (
          ev.key === "Enter" &&
          !ev.shiftKey &&
          !ev.ctrlKey &&
          !ev.metaKey &&
          (blocks[idx].type === "p" ||
            blocks[idx].type === "h1" ||
            blocks[idx].type === "h2" ||
            blocks[idx].type === "h3")
        ) {
          ev.preventDefault();
          if (isImeEnter(ev)) return;

          // ```lang + Enter converts directly into a Code Block
          var codeFence = input.value.trim().match(/^```([A-Za-z0-9_-]*)$/);
          if (blocks[idx].type === "p" && codeFence) {
            var l = (codeFence[1] || "rust").toLowerCase();
            if (LANGS.indexOf(l) === -1) l = "text";
            blocks[idx] = { type: "code", lang: l, text: "" };
            renderBlocks(idx, 0);
            syncBlocksToRaw();
            return;
          }

          // --- + Enter converts into Divider + new paragraph
          if (blocks[idx].type === "p" && input.value.trim() === "---") {
            blocks[idx] = { type: "hr", text: "" };
            blocks.splice(idx + 1, 0, { type: "p", text: "" });
            renderBlocks(idx + 1, 0);
            syncBlocksToRaw();
            return;
          }

          var pos = input.selectionStart || 0;
          var beforeText = input.value.slice(0, pos);
          var afterText = input.value.slice(input.selectionEnd || pos);
          blocks[idx].text = beforeText;
          blocks.splice(idx + 1, 0, { type: "p", text: afterText });
          renderBlocks(idx + 1, 0);
          syncBlocksToRaw();
          return;
        }

        // Notion-style Backspace at start of block: unwrap styled block -> paragraph, or merge with previous text block
        if (ev.key === "Backspace" && input.selectionStart === 0 && input.selectionEnd === 0) {
          if (input.value === "") {
            ev.preventDefault();
            if (blocks[idx].type !== "p") {
              blocks[idx] = { type: "p", text: "" };
              renderBlocks(idx, 0);
              syncBlocksToRaw();
            } else if (blocks.length > 1) {
              removeBlock(idx);
            }
            return;
          }
          if (
            blocks[idx].type === "h1" ||
            blocks[idx].type === "h2" ||
            blocks[idx].type === "h3" ||
            blocks[idx].type === "quote" ||
            blocks[idx].type === "ul" ||
            blocks[idx].type === "ol"
          ) {
            ev.preventDefault();
            blocks[idx] = { type: "p", text: input.value };
            renderBlocks(idx, 0);
            syncBlocksToRaw();
            return;
          }
          if (blocks[idx].type === "p" && idx > 0) {
            var prevBlock = blocks[idx - 1];
            if (prevBlock.type === "hr") {
              ev.preventDefault();
              blocks.splice(idx - 1, 1);
              renderBlocks(idx - 1, 0);
              syncBlocksToRaw();
              return;
            }
            if (
              prevBlock.type === "p" ||
              prevBlock.type === "h1" ||
              prevBlock.type === "h2" ||
              prevBlock.type === "h3"
            ) {
              ev.preventDefault();
              var joinPos = (prevBlock.text || "").length;
              prevBlock.text = (prevBlock.text || "") + input.value;
              blocks.splice(idx, 1);
              renderBlocks(idx - 1, joinPos);
              syncBlocksToRaw();
              return;
            }
          }
        }

        // Smooth ArrowUp / ArrowDown across block boundaries
        if (ev.key === "ArrowUp" && input.selectionStart === 0 && input.selectionEnd === 0 && idx > 0) {
          ev.preventDefault();
          var prev = blocksList.querySelector('[data-block-idx="' + (idx - 1) + '"] .block-input');
          if (prev) {
            prev.focus();
            prev.setSelectionRange(prev.value.length, prev.value.length);
          }
        } else if (
          ev.key === "ArrowDown" &&
          input.selectionStart === input.value.length &&
          idx < blocks.length - 1
        ) {
          ev.preventDefault();
          var next = blocksList.querySelector('[data-block-idx="' + (idx + 1) + '"] .block-input');
          if (next) {
            next.focus();
            next.setSelectionRange(0, 0);
          }
        }
      });

      body.appendChild(input);
      window.requestAnimationFrame(function () {
        autoResizeFallback(input);
      });
    }

    row.append(gutter, body);
    return row;
  }

  // --- View Mode Switcher (Blocks | Markdown | Split | Preview) ---

  function setViewMode(mode) {
    closeSlashMenu();
    if (currentMode === "markdown" && mode !== "markdown") {
      blocks = parseMarkdownToBlocks(rawTextarea.value);
      renderBlocks();
    } else if (mode === "markdown") {
      rawTextarea.value = serializeBlocksToMarkdown(blocks);
    }

    currentMode = mode;
    form.setAttribute("data-studio-mode", mode);

    var showBlocks = mode === "blocks" || mode === "split";
    blocksWrap.hidden = !showBlocks;
    rawWrap.hidden = mode !== "markdown";

    var modeBtns = form.querySelectorAll("[data-view-mode]");
    for (var i = 0; i < modeBtns.length; i++) {
      modeBtns[i].setAttribute(
        "aria-selected",
        modeBtns[i].getAttribute("data-view-mode") === mode ? "true" : "false"
      );
    }

    if (mode === "split" || mode === "preview") {
      schedulePreview(true);
    }
  }

  // --- Bindings & Bootstrap ---

  var modeBtns = form.querySelectorAll("[data-view-mode]");
  for (var m = 0; m < modeBtns.length; m++) {
    modeBtns[m].addEventListener("click", function (ev) {
      var mode = ev.currentTarget.getAttribute("data-view-mode");
      if (mode) setViewMode(mode);
    });
  }

  var fmtBtns = form.querySelectorAll("[data-fmt]");
  for (var f = 0; f < fmtBtns.length; f++) {
    fmtBtns[f].addEventListener("click", function (ev) {
      applyFormatAction(ev.currentTarget.getAttribute("data-fmt"));
    });
  }

  var insBtns = form.querySelectorAll("[data-insert-block]");
  for (var b = 0; b < insBtns.length; b++) {
    insBtns[b].addEventListener("click", function (ev) {
      insertBlockAtActive(ev.currentTarget.getAttribute("data-insert-block"));
    });
  }

  if (addTailBtn) {
    addTailBtn.addEventListener("click", function () {
      blocks.push({ type: "p", text: "" });
      renderBlocks(blocks.length - 1, 0);
      syncBlocksToRaw();
    });
  }

  rawTextarea.addEventListener("input", function () {
    markDirty();
    updateStats();
    schedulePreview();
  });

  form.addEventListener("input", function (ev) {
    if (ev.target && (ev.target.tagName === "INPUT" || ev.target.tagName === "SELECT")) {
      markDirty();
    }
  });
  form.addEventListener("change", function (ev) {
    if (ev.target && (ev.target.tagName === "INPUT" || ev.target.tagName === "SELECT")) {
      markDirty();
    }
  });

  window.addEventListener("beforeunload", function (ev) {
    if (isDirty && !isSubmitting) {
      ev.preventDefault();
      ev.returnValue = "";
    }
  });

  // Notion-style Title -> Summary -> Body flow on Enter (NEVER submits the form)
  var titleInput = document.getElementById("editor-title");
  var summaryInput = document.getElementById("editor-summary");

  if (titleInput) {
    titleInput.addEventListener("keydown", function (ev) {
      if (ev.key === "Enter") {
        ev.preventDefault();
        if (isImeEnter(ev)) return;
        if (summaryInput && !summaryInput.value.trim()) {
          summaryInput.focus();
          summaryInput.setSelectionRange(summaryInput.value.length, summaryInput.value.length);
        } else {
          focusFirstBodyLine();
        }
      }
    });
  }

  if (summaryInput) {
    summaryInput.addEventListener("keydown", function (ev) {
      if (ev.key === "Enter") {
        ev.preventDefault();
        if (isImeEnter(ev)) return;
        focusFirstBodyLine();
      }
    });
  }

  var propInputs = form.querySelectorAll(".prop-val");
  for (var p = 0; p < propInputs.length; p++) {
    (function (pi) {
      propInputs[pi].addEventListener("keydown", function (ev) {
        if (ev.key === "Enter") {
          ev.preventDefault();
          if (isImeEnter(ev)) return;
          if (pi + 1 < propInputs.length) {
            propInputs[pi + 1].focus();
          } else {
            focusFirstBodyLine();
          }
        }
      });
    })(p);
  }

  // Hard form guard: Enter inside any <input> or <select> NEVER implicitly submits the article.
  // Saving happens ONLY via explicit Save button click or Ctrl+S / Cmd+S.
  form.addEventListener("keydown", function (ev) {
    if (ev.key !== "Enter") return;
    var tag = ev.target && ev.target.tagName ? ev.target.tagName.toUpperCase() : "";
    if (tag === "INPUT" || tag === "SELECT") {
      ev.preventDefault();
    }
  });

  rawTextarea.addEventListener("keydown", function (ev) {
    if (ev.key === "Tab") {
      ev.preventDefault();
      if (ev.shiftKey) {
        outdentCurrentLine(rawTextarea);
      } else {
        wrapSelection(rawTextarea, "  ", "", "");
      }
      return;
    }

    if ((ev.ctrlKey || ev.metaKey) && !ev.shiftKey) {
      var k = ev.key.toLowerCase();
      if (k === "b") { ev.preventDefault(); applyFormatAction("bold"); return; }
      if (k === "i") { ev.preventDefault(); applyFormatAction("italic"); return; }
      if (k === "e") { ev.preventDefault(); applyFormatAction("code"); return; }
      if (k === "k") { ev.preventDefault(); applyFormatAction("link"); return; }
    }

    // Obsidian-style Enter in Markdown mode: auto-continue lists/quotes/indentation, clear empty marker on double-Enter
    if (ev.key === "Enter" && !ev.shiftKey && !ev.ctrlKey && !ev.metaKey && !ev.altKey) {
      var pos = rawTextarea.selectionStart || 0;
      var end = rawTextarea.selectionEnd || pos;
      if (pos !== end) return;

      var val = rawTextarea.value;
      var lineStart = val.lastIndexOf("\n", pos - 1) + 1;
      var nlAfter = val.indexOf("\n", pos);
      var lineEnd = nlAfter === -1 ? val.length : nlAfter;
      var lineBefore = val.slice(lineStart, pos);
      var fullLine = val.slice(lineStart, lineEnd);

      // Double-Enter on an empty list/quote prefix exits the list cleanly
      if (pos === lineEnd && /^(\s*)(?:[-*]\s+(?:\[[ xX]\]\s+)?|\d+\.\s+|>\s*)$/.test(fullLine)) {
        ev.preventDefault();
        if (isImeEnter(ev)) return;
        replaceTextRange(rawTextarea, lineStart, lineEnd, "");
        return;
      }

      var taskMatch = lineBefore.match(/^(\s*[-*]\s+)\[[ xX]\]\s+/);
      if (taskMatch) {
        ev.preventDefault();
        if (isImeEnter(ev)) return;
        replaceTextRange(rawTextarea, pos, end, "\n" + taskMatch[1] + "[ ] ");
        return;
      }

      var ulMatch = lineBefore.match(/^(\s*[-*]\s+)/);
      if (ulMatch) {
        ev.preventDefault();
        if (isImeEnter(ev)) return;
        replaceTextRange(rawTextarea, pos, end, "\n" + ulMatch[1]);
        return;
      }

      var olMatch = lineBefore.match(/^(\s*)(\d+)(\.\s+)/);
      if (olMatch) {
        ev.preventDefault();
        if (isImeEnter(ev)) return;
        var nextNum = parseInt(olMatch[2], 10) + 1;
        replaceTextRange(rawTextarea, pos, end, "\n" + olMatch[1] + String(nextNum) + olMatch[3]);
        return;
      }

      var qMatch = lineBefore.match(/^(\s*>\s?)/);
      if (qMatch) {
        ev.preventDefault();
        if (isImeEnter(ev)) return;
        replaceTextRange(rawTextarea, pos, end, "\n" + qMatch[1]);
        return;
      }

      var indentMatch = lineBefore.match(/^([ \t]+)/);
      if (indentMatch) {
        ev.preventDefault();
        if (isImeEnter(ev)) return;
        replaceTextRange(rawTextarea, pos, end, "\n" + indentMatch[1]);
        return;
      }
    }
  });

  // Global Ctrl+S / Cmd+S saves immediately; Escape dismisses floating block/slash menu
  document.addEventListener("keydown", function (ev) {
    if (ev.key === "Escape" && slashState.open) {
      ev.preventDefault();
      closeSlashMenu();
      return;
    }
    if ((ev.ctrlKey || ev.metaKey) && ev.key.toLowerCase() === "s") {
      ev.preventDefault();
      if (currentMode !== "markdown") {
        rawTextarea.value = serializeBlocksToMarkdown(blocks);
      }
      form.requestSubmit();
    }
  });

  // Ensure canonical Markdown is always synced before native submit
  form.addEventListener("submit", function () {
    isSubmitting = true;
    isDirty = false;
    if (dirtyPill) dirtyPill.hidden = true;
    if (currentMode !== "markdown") {
      rawTextarea.value = serializeBlocksToMarkdown(blocks);
    }
  });

  document.addEventListener("click", function (ev) {
    if (slashState.open && !slashMenu.contains(ev.target)) {
      closeSlashMenu();
    }
  });

  // Initialize blocks from existing article Markdown
  blocks = parseMarkdownToBlocks(rawTextarea.value);
  renderBlocks();
  updateStats();
  setViewMode("blocks");
})();
