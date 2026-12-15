// Progressive enhancement for izenberk.com editorial pages (strict CSP, zero runtime deps).
(function () {
  "use strict";

  // 1. DBeaver-style OS/arch detection for /tools/arlog instant download hero
  function detectPlatform() {
    var ua = (navigator.userAgent || "").toLowerCase();
    var uad = navigator.userAgentData;
    var platform = ((uad && uad.platform) || navigator.platform || "").toLowerCase();

    var isMac = platform.indexOf("mac") !== -1 || ua.indexOf("macintosh") !== -1;
    var isWin = platform.indexOf("win") !== -1 || ua.indexOf("windows") !== -1;
    var isLinux = platform.indexOf("linux") !== -1 || ua.indexOf("linux") !== -1;
    var isArm = ua.indexOf("arm") !== -1 || ua.indexOf("aarch64") !== -1;

    if (isLinux && !isArm) {
      return { key: "linux-x64", label: "Linux x86_64" };
    }
    if (isLinux && isArm) {
      return { key: "linux-arm64", label: "Linux ARM64" };
    }
    if (isMac) {
      return { key: "macos", label: "macOS" };
    }
    if (isWin) {
      return { key: "windows", label: "Windows" };
    }
    return null;
  }

  function enhanceDownloadHero() {
    var hero = document.getElementById("dl-hero");
    if (!hero) return;
    var detected = detectPlatform();
    if (!detected) return;

    var cards = document.querySelectorAll("[data-dl-platform]");
    var matched = null;
    var portable = null;
    for (var i = 0; i < cards.length; i++) {
      var key = cards[i].getAttribute("data-dl-platform");
      if (key === detected.key) matched = cards[i];
      if (key === "portable") portable = cards[i];
    }

    var target = matched;
    if (!target) return;

    var url = target.getAttribute("data-dl-url");
    var title = target.getAttribute("data-dl-title");
    var subtitle = target.getAttribute("data-dl-subtitle");
    var filename = target.getAttribute("data-dl-filename");
    var size = target.getAttribute("data-dl-size");

    var btn = document.getElementById("dl-primary-btn");
    var lbl = document.getElementById("dl-primary-label");
    var sz = document.getElementById("dl-primary-size");
    var det = document.getElementById("dl-detected-label");
    var hTitle = document.getElementById("dl-hero-title");
    var hSub = document.getElementById("dl-hero-sub");
    var fMeta = document.getElementById("dl-primary-file");

    if (btn && url) btn.setAttribute("href", url);
    if (lbl && title) lbl.textContent = title;
    if (sz && size) sz.textContent = size;
    if (hTitle && title) hTitle.textContent = title;
    if (hSub && subtitle) hSub.textContent = subtitle;
    if (fMeta && filename) fMeta.textContent = filename + " \u00b7 SHA-256 verified";
    if (det) {
      det.textContent = "Detected: " + detected.label + " \u00b7 Native bundle";
    }
    target.classList.add("variation-card-detected");
    var topRow = target.querySelector(".variation-top");
    if (topRow && !topRow.querySelector(".variation-rec-pill")) {
      var pill = document.createElement("span");
      pill.className = "variation-rec-pill mono";
      pill.textContent = "YOUR OS";
      topRow.appendChild(pill);
    }
  }

  function copyWithFeedback(btn, text) {
    var orig = btn.getAttribute("data-orig-label") || btn.textContent;
    btn.setAttribute("data-orig-label", orig);
    if (!navigator.clipboard || !navigator.clipboard.writeText) {
      btn.textContent = "Select & Copy";
      return;
    }
    navigator.clipboard.writeText(text).then(
      function () {
        btn.textContent = "Copied";
        btn.classList.add("btn-copied");
        window.setTimeout(function () {
          btn.textContent = orig;
          btn.classList.remove("btn-copied");
        }, 1600);
      },
      function () {
        btn.textContent = "Copy Failed";
      }
    );
  }

  // 2. One-click clipboard copy buttons (inline text or target element ID)
  function bindCopyButtons() {
    var buttons = document.querySelectorAll("[data-copy-text]");
    for (var i = 0; i < buttons.length; i++) {
      buttons[i].addEventListener("click", function (ev) {
        var btn = ev.currentTarget;
        var text = btn.getAttribute("data-copy-text") || "";
        copyWithFeedback(btn, text);
      });
    }
    var targetButtons = document.querySelectorAll("[data-copy-target]");
    for (var j = 0; j < targetButtons.length; j++) {
      targetButtons[j].addEventListener("click", function (ev) {
        var btn = ev.currentTarget;
        var targetId = btn.getAttribute("data-copy-target") || "";
        var el = targetId ? document.getElementById(targetId) : null;
        if (!el) return;
        copyWithFeedback(btn, el.textContent || "");
      });
    }
  }

  // 2b. Progressive copy button on every rendered prose code block
  function enhanceProseCodeBlocks() {
    var blocks = document.querySelectorAll(".prose pre.code-block");
    for (var i = 0; i < blocks.length; i++) {
      var pre = blocks[i];
      if (!pre.parentNode || pre.parentNode.classList.contains("code-block-wrap")) continue;
      var wrap = document.createElement("div");
      wrap.className = "code-block-wrap";
      pre.parentNode.insertBefore(wrap, pre);
      wrap.appendChild(pre);

      var btn = document.createElement("button");
      btn.type = "button";
      btn.className = "code-copy-btn mono";
      btn.textContent = "Copy";
      btn.setAttribute("aria-label", "Copy code block");
      (function (targetPre, copyBtn) {
        copyBtn.addEventListener("click", function () {
          var codeEl = targetPre.querySelector("code");
          copyWithFeedback(copyBtn, (codeEl ? codeEl.textContent : targetPre.textContent) || "");
        });
      })(pre, btn);
      wrap.appendChild(btn);
    }
  }

  // 2c. Sticky TOC scroll-spy highlighting active section while reading
  function bindTocScrollSpy() {
    if (typeof IntersectionObserver === "undefined") return;
    var links = document.querySelectorAll(".toc-rail .toc-item a[href^='#']");
    if (links.length === 0) return;

    var linkById = {};
    var targets = [];
    for (var i = 0; i < links.length; i++) {
      var href = links[i].getAttribute("href") || "";
      var id = href.slice(1);
      var heading = id ? document.getElementById(id) : null;
      if (heading) {
        linkById[id] = links[i];
        targets.push(heading);
      }
    }
    if (targets.length === 0) return;

    var setActive = function (activeId) {
      for (var k = 0; k < links.length; k++) {
        var isMatch = links[k] === linkById[activeId];
        links[k].classList.toggle("toc-active", isMatch);
        if (isMatch) {
          links[k].setAttribute("aria-current", "location");
        } else {
          links[k].removeAttribute("aria-current");
        }
      }
    };

    var observer = new IntersectionObserver(
      function (entries) {
        for (var j = 0; j < entries.length; j++) {
          if (entries[j].isIntersecting && entries[j].target.id) {
            setActive(entries[j].target.id);
            break;
          }
        }
      },
      { rootMargin: "-76px 0px -68% 0px", threshold: 0 }
    );

    for (var t = 0; t < targets.length; t++) {
      observer.observe(targets[t]);
    }
    setActive(targets[0].id);
  }

  // 3. Owner Article Studio helpers (auto-slug, live server preview, delete confirm)
  function bindAdminStudio() {
    var form = document.getElementById("article-editor-form");
    if (form && form.getAttribute("data-autoslug") === "true") {
      var titleInput = document.getElementById("editor-title");
      var slugInput = document.getElementById("editor-slug");
      var manualSlug = !!(slugInput && slugInput.value);
      if (slugInput) {
        slugInput.addEventListener("input", function () {
          manualSlug = slugInput.value.trim().length > 0;
        });
      }
      if (titleInput && slugInput) {
        titleInput.addEventListener("input", function () {
          if (manualSlug) return;
          slugInput.value = titleInput.value
            .toLowerCase()
            .replace(/[^a-z0-9]+/g, "-")
            .replace(/^-+|-+$/g, "")
            .slice(0, 80);
        });
      }
    }

    var previewBtn = document.getElementById("btn-preview-md");
    if (previewBtn) {
      previewBtn.addEventListener("click", function () {
        var md = document.getElementById("editor-markdown");
        var csrf = document.getElementById("editor-csrf");
        var status = document.getElementById("preview-status");
        var out = document.getElementById("editor-preview-output");
        if (!md || !csrf || !out) return;

        if (status) status.textContent = "Compiling...";
        var body = new URLSearchParams();
        body.set("csrf_token", csrf.value);
        body.set("raw_markdown", md.value);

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
            out.innerHTML = sanitizedHtml;
            if (status) status.textContent = "Up to date";
          })
          .catch(function (err) {
            if (status) status.textContent = "Preview failed (" + err.message + ")";
          });
      });
    }

    var delDialog = document.getElementById("confirm-delete-dialog");
    var delBody = document.getElementById("confirm-delete-body");
    var pendingDeleteForm = null;

    if (delDialog && typeof delDialog.showModal === "function") {
      if (!("closedBy" in HTMLDialogElement.prototype)) {
        var pressedOutside = false;
        var isOutside = function (e) {
          var r = delDialog.getBoundingClientRect();
          return e.clientX < r.left || e.clientX > r.right || e.clientY < r.top || e.clientY > r.bottom;
        };
        delDialog.addEventListener("pointerdown", function (e) {
          pressedOutside = isOutside(e);
        });
        delDialog.addEventListener("pointerup", function (e) {
          if (pressedOutside && isOutside(e)) delDialog.close("cancel");
        });
      }

      delDialog.addEventListener("close", function () {
        var choice = delDialog.returnValue;
        delDialog.returnValue = "";
        var formToSubmit = pendingDeleteForm;
        pendingDeleteForm = null;
        if (choice === "delete" && formToSubmit) {
          formToSubmit.setAttribute("data-confirmed", "true");
          formToSubmit.submit();
        }
      });
    }

    var delForms = document.querySelectorAll("[data-confirm-delete]");
    for (var i = 0; i < delForms.length; i++) {
      delForms[i].addEventListener("submit", function (ev) {
        var targetForm = ev.currentTarget;
        if (targetForm.getAttribute("data-confirmed") === "true") {
          return;
        }
        var slug = targetForm.getAttribute("data-confirm-delete") || "this article";
        if (delDialog && typeof delDialog.showModal === "function") {
          ev.preventDefault();
          pendingDeleteForm = targetForm;
          if (delBody) {
            delBody.textContent =
              "Permanently delete '" + slug + "' from VPS disk? This cannot be undone.";
          }
          delDialog.showModal();
        } else if (!window.confirm("Permanently delete article '" + slug + "' from disk?")) {
          ev.preventDefault();
        }
      });
    }
  }

  enhanceDownloadHero();
  bindCopyButtons();
  enhanceProseCodeBlocks();
  bindTocScrollSpy();
  bindAdminStudio();
})();
