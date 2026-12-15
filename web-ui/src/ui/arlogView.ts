import { formatBytes } from "../charts/scale";
import {
  ARLOG_QUICKSTART_STEPS,
  ARLOG_SKILL_DETAILS,
  ARLOG_TRUST_TIERS,
  DEFAULT_BUNDLE_MANIFEST,
  MAX_MANIFEST_BYTES,
  buildInstallCommand,
  parseBundleManifest,
  type BundleManifest,
} from "../content/arlogToolkit";
import type { DocsSection, StatusNotice } from "../state/store";
import { copyTextWithFeedback } from "./clipboard";

export interface ArlogViewActions {
  readonly openDocs: (section: DocsSection) => void;
  readonly notify: (notice: StatusNotice) => void;
}

function requireEl(id: string): HTMLElement {
  const el = document.getElementById(id);
  if (!el) {
    throw new Error(`Missing required /arlog container element: #${id}`);
  }
  return el;
}

function kindBadgeText(kind: "full_bundle" | "skills_only" | "installer"): string {
  switch (kind) {
    case "full_bundle":
      return "FULL BUNDLE • LINUX x86_64";
    case "skills_only":
      return "PORTABLE • ANY OS";
    case "installer":
      return "VERIFIED INSTALLER";
  }
}

/**
 * Renders the `/arlog` AI Tooling & Packaged Bundle panel strictly via DOM APIs & `textContent`.
 */
export class ArlogToolkitView {
  private readonly actions: ArlogViewActions;
  private manifest: BundleManifest = DEFAULT_BUNDLE_MANIFEST;
  private manifestLoaded = false;
  private manifestStatus = "Embedded defaults (syncing /downloads/manifest.json...)";

  private readonly metaEl = requireEl("arlog-manifest-meta");
  private readonly installCmdEl = requireEl("arlog-install-cmd");
  private readonly btnCopyInstall = requireEl("btn-copy-arlog-install") as HTMLButtonElement;
  private readonly btnOpenDocs = requireEl("btn-arlog-open-docs") as HTMLButtonElement;
  private readonly btnOpenSkillsDocs = requireEl("btn-arlog-open-skills-docs") as HTMLButtonElement;
  private readonly artifactsGrid = requireEl("arlog-artifacts-grid");
  private readonly tiersGrid = requireEl("arlog-tiers-grid");
  private readonly skillsGrid = requireEl("arlog-skills-grid");
  private readonly quickstartList = requireEl("arlog-quickstart-list");

  constructor(actions: ArlogViewActions) {
    this.actions = actions;
    this.bindStaticControls();
    this.renderStaticSections();
    this.renderManifestDrivenSections();
  }

  /**
   * Fetches `/downloads/manifest.json` once (bounded <= 64 KiB, fail-closed validation).
   */
  syncManifestOnce(): void {
    if (this.manifestLoaded) {
      return;
    }
    this.manifestLoaded = true;

    void (async () => {
      try {
        const res = await fetch("/downloads/manifest.json", {
          method: "GET",
          headers: { Accept: "application/json" },
          cache: "no-cache",
        });
        if (!res.ok) {
          throw new Error(`HTTP ${res.status}`);
        }
        const rawText = await res.text();
        if (rawText.length > MAX_MANIFEST_BYTES) {
          throw new Error("manifest exceeds 64 KiB safety cap");
        }
        const parsed = parseBundleManifest(JSON.parse(rawText));
        if (!parsed) {
          throw new Error("manifest failed schema validation");
        }
        this.manifest = parsed;
        this.manifestStatus = `arlog v${parsed.arlog_version} • bundle v${parsed.bundle_version} • ${parsed.skills.length} global skills • SHA-256 verified (${parsed.generated_utc})`;
        this.renderManifestDrivenSections();
      } catch {
        this.manifestStatus = `arlog v${this.manifest.arlog_version} • using verified compile-time defaults (live manifest unavailable)`;
        this.renderManifestDrivenSections();
        this.actions.notify({
          kind: "warn",
          text: "Could not refresh /downloads/manifest.json; showing verified compile-time bundle metadata.",
        });
      }
    })();
  }

  private bindStaticControls(): void {
    const origin = window.location.origin;
    const oneLiner = buildInstallCommand(origin, "skills-only");
    this.installCmdEl.textContent = oneLiner;

    this.btnCopyInstall.addEventListener("click", () => {
      void copyTextWithFeedback(oneLiner, this.btnCopyInstall, (msg) =>
        this.actions.notify({ kind: "warn", text: msg }),
      );
    });

    this.btnOpenDocs.addEventListener("click", () => this.actions.openDocs("arlog"));
    this.btnOpenSkillsDocs.addEventListener("click", () => this.actions.openDocs("skills"));
  }

  private renderManifestDrivenSections(): void {
    this.metaEl.textContent = this.manifestStatus;

    this.artifactsGrid.replaceChildren();
    const hasFullBundle = this.manifest.artifacts.some((a) => a.kind === "full_bundle");
    for (const art of this.manifest.artifacts) {
      const isFeatured =
        art.kind === "full_bundle" || (!hasFullBundle && art.kind === "skills_only");
      const card = document.createElement("article");
      card.className = isFeatured
        ? "bento-card bento-card-featured artifact-card"
        : "bento-card artifact-card";

      const top = document.createElement("div");
      top.className = "bento-top";

      const badge = document.createElement("span");
      badge.className = isFeatured ? "bento-badge bento-badge-live" : "bento-badge";
      badge.textContent = kindBadgeText(art.kind);

      const sizeEl = document.createElement("span");
      sizeEl.className = "mono muted artifact-size";
      sizeEl.textContent = formatBytes(art.size_bytes);

      top.append(badge, sizeEl);

      const title = document.createElement("h3");
      title.className = "bento-title mono artifact-filename";
      title.textContent = art.filename;

      const plat = document.createElement("div");
      plat.className = "artifact-platform";
      plat.textContent = `Target: ${art.platform}`;

      const shaBox = document.createElement("div");
      shaBox.className = "sha-box mono";
      const shaLabel = document.createElement("span");
      shaLabel.className = "sha-label";
      shaLabel.textContent = "SHA-256";
      const shaVal = document.createElement("code");
      shaVal.className = "sha-val";
      shaVal.textContent = art.sha256;
      shaBox.append(shaLabel, shaVal);

      const actionsRow = document.createElement("div");
      actionsRow.className = "artifact-actions";

      const dlLink = document.createElement("a");
      dlLink.className = isFeatured ? "btn btn-primary" : "btn btn-link";
      dlLink.href = art.url;
      dlLink.setAttribute("download", art.filename);
      dlLink.textContent = `Download (${formatBytes(art.size_bytes)})`;

      const copyShaBtn = document.createElement("button");
      copyShaBtn.type = "button";
      copyShaBtn.className = "btn btn-xs";
      copyShaBtn.textContent = "Copy SHA-256";
      copyShaBtn.addEventListener("click", () => {
        void copyTextWithFeedback(art.sha256, copyShaBtn, (msg) =>
          this.actions.notify({ kind: "warn", text: msg }),
        );
      });

      actionsRow.append(dlLink, copyShaBtn);
      card.append(top, title, plat, shaBox, actionsRow);
      this.artifactsGrid.appendChild(card);
    }
  }

  private renderStaticSections(): void {
    // Trust-tier & security boundary cards
    this.tiersGrid.replaceChildren();
    for (const item of ARLOG_TRUST_TIERS) {
      const card = document.createElement("article");
      card.className = "guardrail-card tier-card";

      const head = document.createElement("div");
      head.className = "guardrail-head";

      const badge = document.createElement("span");
      badge.className = "guardrail-bound mono";
      badge.textContent = item.tier;

      const auth = document.createElement("span");
      auth.className = "guardrail-label";
      auth.textContent = item.authority;

      head.append(auth, badge);

      const transport = document.createElement("div");
      transport.className = "tier-transport mono";
      transport.textContent = item.transport;

      const summary = document.createElement("p");
      summary.className = "guardrail-detail";
      summary.textContent = item.summary;

      const ul = document.createElement("ul");
      ul.className = "module-highlights";
      for (const g of item.guarantees) {
        const li = document.createElement("li");
        li.textContent = g;
        ul.appendChild(li);
      }

      card.append(head, transport, summary, ul);
      this.tiersGrid.appendChild(card);
    }

    // 6-Skill global agent suite grid
    this.skillsGrid.replaceChildren();
    for (const sk of ARLOG_SKILL_DETAILS) {
      const card = document.createElement("article");
      card.className = "bento-card";

      const top = document.createElement("div");
      top.className = "bento-top";

      const code = document.createElement("span");
      code.className = "module-code mono";
      code.textContent = sk.name;

      const stage = document.createElement("span");
      stage.className = "bento-badge";
      stage.textContent = sk.stage;

      top.append(code, stage);

      const role = document.createElement("p");
      role.className = "bento-summary";
      role.textContent = sk.role;

      const trig = document.createElement("div");
      trig.className = "skill-trigger";
      const trigLabel = document.createElement("span");
      trigLabel.className = "mono muted";
      trigLabel.textContent = "WHEN: ";
      const trigVal = document.createElement("span");
      trigVal.textContent = sk.triggers;
      trig.append(trigLabel, trigVal);

      const ul = document.createElement("ul");
      ul.className = "module-highlights";
      for (const inv of sk.invariants) {
        const li = document.createElement("li");
        li.textContent = inv;
        ul.appendChild(li);
      }

      card.append(top, role, trig, ul);
      this.skillsGrid.appendChild(card);
    }

    // Quick-start copyable steps
    this.quickstartList.replaceChildren();
    for (const step of ARLOG_QUICKSTART_STEPS) {
      const row = document.createElement("div");
      row.className = "quickstart-card";

      const header = document.createElement("div");
      header.className = "quickstart-header";

      const titleWrap = document.createElement("div");
      titleWrap.className = "quickstart-title-wrap";
      const num = document.createElement("span");
      num.className = "nav-code mono";
      num.textContent = step.step;
      const title = document.createElement("span");
      title.className = "quickstart-title";
      title.textContent = step.title;
      titleWrap.append(num, title);

      const copyBtn = document.createElement("button");
      copyBtn.type = "button";
      copyBtn.className = "btn btn-xs";
      copyBtn.textContent = "Copy";
      copyBtn.addEventListener("click", () => {
        void copyTextWithFeedback(step.command, copyBtn, (msg) =>
          this.actions.notify({ kind: "warn", text: msg }),
        );
      });

      header.append(titleWrap, copyBtn);

      const pre = document.createElement("pre");
      pre.className = "cmd-block mono";
      pre.textContent = step.command;

      const note = document.createElement("p");
      note.className = "quickstart-note";
      note.textContent = step.note;

      row.append(header, pre, note);
      this.quickstartList.appendChild(row);
    }
  }
}
