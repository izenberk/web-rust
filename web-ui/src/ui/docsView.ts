import {
  DOCS_SECTIONS,
  MAX_DOC_SEARCH_CHARS,
  TOOL_DOC_ENTRIES,
  filterDocEntries,
} from "../content/toolsDocs";
import type { DocsSection, StatusNotice } from "../state/store";
import { copyTextWithFeedback } from "./clipboard";

export interface DocsViewActions {
  readonly selectSection: (section: DocsSection) => void;
  readonly openArlogBundle: () => void;
  readonly notify: (notice: StatusNotice) => void;
}

function requireEl(id: string): HTMLElement {
  const el = document.getElementById(id);
  if (!el) {
    throw new Error(`Missing required /docs container element: #${id}`);
  }
  return el;
}

/**
 * Renders the `/docs` interactive documentation hub strictly via DOM APIs & `textContent`.
 */
export class ToolsDocsView {
  private readonly actions: DocsViewActions;
  private activeSection: DocsSection = "arlog";
  private searchQuery = "";

  private readonly tabsContainer = requireEl("docs-section-tabs");
  private readonly searchInput = requireEl("docs-search-input") as HTMLInputElement;
  private readonly btnClearSearch = requireEl("btn-docs-clear-search") as HTMLButtonElement;
  private readonly btnOpenArlog = requireEl("btn-docs-open-arlog") as HTMLButtonElement;
  private readonly matchMeta = requireEl("docs-match-meta");
  private readonly sectionDesc = requireEl("docs-section-desc");
  private readonly entriesList = requireEl("docs-entries-list");

  constructor(actions: DocsViewActions) {
    this.actions = actions;
    this.searchInput.maxLength = MAX_DOC_SEARCH_CHARS;
    this.bindEvents();
    this.renderSectionTabs();
    this.renderEntries();
  }

  setSection(section: DocsSection): void {
    if (this.activeSection === section) {
      return;
    }
    this.activeSection = section;
    this.renderSectionTabs();
    this.renderEntries();
  }

  private bindEvents(): void {
    this.searchInput.addEventListener("input", () => {
      this.searchQuery = this.searchInput.value.slice(0, MAX_DOC_SEARCH_CHARS);
      this.renderEntries();
    });

    this.btnClearSearch.addEventListener("click", () => {
      this.searchQuery = "";
      this.searchInput.value = "";
      this.renderEntries();
      this.searchInput.focus();
    });

    this.btnOpenArlog.addEventListener("click", () => {
      this.actions.openArlogBundle();
    });
  }

  private renderSectionTabs(): void {
    this.tabsContainer.replaceChildren();
    for (const sec of DOCS_SECTIONS) {
      const btn = document.createElement("button");
      btn.type = "button";
      btn.className =
        sec.id === this.activeSection ? "docs-tab docs-tab-active" : "docs-tab";
      btn.dataset.docsSection = sec.id;

      const code = document.createElement("span");
      code.className = "docs-tab-code mono";
      code.textContent = sec.code;

      const label = document.createElement("span");
      label.className = "docs-tab-label";
      label.textContent = sec.label;

      const path = document.createElement("span");
      path.className = "docs-tab-path mono";
      path.textContent = sec.path;

      btn.append(code, label, path);
      btn.addEventListener("click", () => {
        this.actions.selectSection(sec.id);
      });
      this.tabsContainer.appendChild(btn);
    }

    const currentMeta = DOCS_SECTIONS.find((s) => s.id === this.activeSection);
    this.sectionDesc.textContent = currentMeta ? currentMeta.description : "";
  }

  private renderEntries(): void {
    const filtered = filterDocEntries(TOOL_DOC_ENTRIES, this.activeSection, this.searchQuery);
    const totalInSection = TOOL_DOC_ENTRIES.filter((e) => e.section === this.activeSection).length;

    const trimmed = this.searchQuery.trim();
    this.btnClearSearch.hidden = trimmed.length === 0;
    this.matchMeta.textContent =
      trimmed.length > 0
        ? `Showing ${filtered.length} / ${totalInSection} docs matching "${trimmed}"`
        : `${totalInSection} reference guides`;

    this.entriesList.replaceChildren();
    if (filtered.length === 0) {
      const empty = document.createElement("div");
      empty.className = "info-card docs-empty mono";
      empty.textContent = `No documentation entries matched "${trimmed}" in this section. Try switching tabs or clearing the filter.`;
      this.entriesList.appendChild(empty);
      return;
    }

    for (const entry of filtered) {
      const card = document.createElement("article");
      card.className = "info-card doc-card";

      const top = document.createElement("div");
      top.className = "bento-top";

      const metaLeft = document.createElement("div");
      metaLeft.className = "module-title-meta mono";
      const code = document.createElement("span");
      code.className = "module-code";
      code.textContent = entry.code;
      const badge = document.createElement("span");
      badge.className = "bento-badge bento-badge-live";
      badge.textContent = entry.badge;
      metaLeft.append(code, badge);

      const tagsWrap = document.createElement("div");
      tagsWrap.className = "tag-list mono";
      for (const tag of entry.tags) {
        const chip = document.createElement("span");
        chip.className = "tech-chip";
        chip.textContent = tag;
        tagsWrap.appendChild(chip);
      }

      top.append(metaLeft, tagsWrap);

      const title = document.createElement("h3");
      title.className = "doc-card-title";
      title.textContent = entry.title;

      const summary = document.createElement("p");
      summary.className = "doc-card-summary";
      summary.textContent = entry.summary;

      card.append(top, title, summary);

      if (entry.bullets && entry.bullets.length > 0) {
        const ul = document.createElement("ul");
        ul.className = "module-highlights doc-bullets";
        for (const b of entry.bullets) {
          const li = document.createElement("li");
          li.textContent = b;
          ul.appendChild(li);
        }
        card.appendChild(ul);
      }

      if (entry.tableHeaders && entry.tableRows && entry.tableRows.length > 0) {
        const wrap = document.createElement("div");
        wrap.className = "table-wrap doc-table-wrap";

        const table = document.createElement("table");
        table.className = "data-table doc-table mono";

        const thead = document.createElement("thead");
        const htr = document.createElement("tr");
        for (const h of entry.tableHeaders) {
          const th = document.createElement("th");
          th.textContent = h;
          htr.appendChild(th);
        }
        thead.appendChild(htr);

        const tbody = document.createElement("tbody");
        for (const r of entry.tableRows) {
          const tr = document.createElement("tr");
          const td1 = document.createElement("td");
          td1.className = "doc-col-primary";
          td1.textContent = r.col1;
          const td2 = document.createElement("td");
          td2.textContent = r.col2;
          const td3 = document.createElement("td");
          td3.className = "muted";
          td3.textContent = r.col3;
          tr.append(td1, td2, td3);
          tbody.appendChild(tr);
        }

        table.append(thead, tbody);
        wrap.appendChild(table);
        card.appendChild(wrap);
      }

      if (entry.snippet) {
        const snipWrap = document.createElement("div");
        snipWrap.className = "doc-snippet-wrap";

        const snipHead = document.createElement("div");
        snipHead.className = "doc-snippet-head";
        const snipLabel = document.createElement("span");
        snipLabel.className = "mono muted";
        snipLabel.textContent = entry.snippetTitle ?? "Reference Snippet";

        const copyBtn = document.createElement("button");
        copyBtn.type = "button";
        copyBtn.className = "btn btn-xs";
        copyBtn.textContent = "Copy";
        const snippetText = entry.snippet;
        copyBtn.addEventListener("click", () => {
          void copyTextWithFeedback(snippetText, copyBtn, (msg) =>
            this.actions.notify({ kind: "warn", text: msg }),
          );
        });

        snipHead.append(snipLabel, copyBtn);

        const pre = document.createElement("pre");
        pre.className = "arch-diagram mono doc-pre";
        pre.textContent = snippetText;

        snipWrap.append(snipHead, pre);
        card.appendChild(snipWrap);
      }

      this.entriesList.appendChild(card);
    }
  }
}
