import {
  PROJECT_OVERVIEW,
  isSafeExternalUrl,
  type ProjectOverviewConfig,
} from "../content/projectOverview";
import type { ActiveTab } from "../state/store";

function requireEl(id: string): HTMLElement {
  const el = document.getElementById(id);
  if (!el) {
    throw new Error(`Missing required overview container element: #${id}`);
  }
  return el;
}

/**
 * Populates the Mission Control Demo Project Overview strictly via textContent & DOM APIs
 * (zero innerHTML, zero inline styles, strict CSP compliant).
 */
export function renderProjectOverview(
  onSelectTab: (tab: ActiveTab) => void,
  config: ProjectOverviewConfig = PROJECT_OVERVIEW,
): void {
  requireEl("overview-status").textContent = config.statusLabel;
  requireEl("overview-meta").textContent = config.metaLabel;
  requireEl("overview-title").textContent = config.title;
  requireEl("overview-subtitle").textContent = config.subtitle;
  requireEl("overview-desc").textContent = config.description;
  requireEl("overview-author").textContent = config.authorCredit;

  // External project & author links
  const linksEl = requireEl("overview-links");
  linksEl.replaceChildren();
  for (const link of config.links) {
    if (!isSafeExternalUrl(link.href)) {
      continue;
    }
    const a = document.createElement("a");
    a.className = "btn btn-link";
    a.href = link.href;
    a.target = "_blank";
    a.rel = "noopener noreferrer";
    a.textContent = `${link.label} ↗`;
    a.title = link.hint;
    linksEl.appendChild(a);
  }

  // Live architecture metrics strip
  const metricsEl = requireEl("overview-metrics-grid");
  metricsEl.replaceChildren();
  for (const item of config.metrics) {
    const card = document.createElement("div");
    card.className = "proof-card";

    const val = document.createElement("div");
    val.className = "proof-val mono";
    val.textContent = item.value;

    const lbl = document.createElement("div");
    lbl.className = "proof-label";
    lbl.textContent = item.label;

    const det = document.createElement("div");
    det.className = "proof-detail";
    det.textContent = item.detail;

    card.append(val, lbl, det);
    metricsEl.appendChild(card);
  }

  // Lab Modules Bento Grid
  const modulesEl = requireEl("overview-modules-grid");
  modulesEl.replaceChildren();
  for (const mod of config.modules) {
    const isLive = mod.status === "live";
    const card = document.createElement("article");
    card.className = isLive ? "bento-card bento-card-featured" : "bento-card bento-card-planned";

    const top = document.createElement("div");
    top.className = "bento-top";

    const codeWrap = document.createElement("div");
    codeWrap.className = "module-title-meta mono";

    const code = document.createElement("span");
    code.className = "module-code";
    code.textContent = `MOD_${mod.code}`;

    const badge = document.createElement("span");
    badge.className = isLive ? "bento-badge bento-badge-live" : "bento-badge";
    badge.textContent = mod.badge;

    codeWrap.append(code, badge);
    top.appendChild(codeWrap);

    const title = document.createElement("h3");
    title.className = "bento-title";
    title.textContent = mod.title;

    const summary = document.createElement("p");
    summary.className = "bento-summary";
    summary.textContent = mod.summary;

    const ul = document.createElement("ul");
    ul.className = "module-highlights";
    for (const h of mod.highlights) {
      const li = document.createElement("li");
      li.textContent = h;
      ul.appendChild(li);
    }

    const tags = document.createElement("div");
    tags.className = "tag-list mono";
    for (const t of mod.tags) {
      const chip = document.createElement("span");
      chip.className = isLive ? "tech-chip" : "tech-chip tech-chip-skill";
      chip.textContent = t;
      tags.appendChild(chip);
    }

    card.append(top, title, summary, ul, tags);

    if (mod.launchTab) {
      const targetTab = mod.launchTab;
      const ctaRow = document.createElement("div");
      ctaRow.className = "bento-actions";
      const btn = document.createElement("button");
      btn.type = "button";
      btn.className = "btn btn-primary";
      btn.textContent = "Open 01_LOAD_ARENA →";
      btn.addEventListener("click", () => onSelectTab(targetTab));
      ctaRow.appendChild(btn);
      card.appendChild(ctaRow);
    }

    modulesEl.appendChild(card);
  }

  // Public Safety Guardrails
  const guardEl = requireEl("overview-guardrails-grid");
  guardEl.replaceChildren();
  for (const g of config.guardrails) {
    const item = document.createElement("div");
    item.className = "guardrail-card";

    const head = document.createElement("div");
    head.className = "guardrail-head";

    const lbl = document.createElement("span");
    lbl.className = "guardrail-label";
    lbl.textContent = g.label;

    const bound = document.createElement("span");
    bound.className = "guardrail-bound mono";
    bound.textContent = g.bound;

    head.append(lbl, bound);

    const det = document.createElement("p");
    det.className = "guardrail-detail";
    det.textContent = g.detail;

    item.append(head, det);
    guardEl.appendChild(item);
  }
}
