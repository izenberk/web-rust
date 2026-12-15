import { describe, expect, it } from "vitest";
import committedManifest from "../../public/downloads/manifest.json";
import {
  DEFAULT_BUNDLE_MANIFEST,
  MAX_SINGLE_ARCHIVE_BYTES,
  buildInstallCommand,
  parseBundleManifest,
} from "../content/arlogToolkit";
import {
  DOCS_SECTIONS,
  MAX_DOC_SEARCH_CHARS,
  TOOL_DOC_ENTRIES,
  filterDocEntries,
} from "../content/toolsDocs";
import { resolveRoute, routeToPathname } from "../router";
import { createInitialState, reduceState } from "../state/store";

describe("Spec 07 Oracle 5: SPA Router, Manifest Validator & Docs Filter", () => {
  it("resolves explicit /arlog and /docs paths deterministically", () => {
    expect(resolveRoute("/")).toEqual({ tab: "overview", docsSection: "arlog" });
    expect(resolveRoute("/arlog")).toEqual({ tab: "arlog", docsSection: "arlog" });
    expect(resolveRoute("/arlog/")).toEqual({ tab: "arlog", docsSection: "arlog" });
    expect(resolveRoute("/docs")).toEqual({ tab: "docs", docsSection: "arlog" });
    expect(resolveRoute("/docs/")).toEqual({ tab: "docs", docsSection: "arlog" });
    expect(resolveRoute("/docs/arlog")).toEqual({ tab: "docs", docsSection: "arlog" });
    expect(resolveRoute("/docs/skills")).toEqual({ tab: "docs", docsSection: "skills" });
    expect(resolveRoute("/docs/mission-control")).toEqual({
      tab: "docs",
      docsSection: "mission_control",
    });
    expect(resolveRoute("/unknown")).toEqual({ tab: "overview", docsSection: "arlog" });
  });

  it("maps active tabs and docs sections back to canonical pathnames", () => {
    expect(routeToPathname("overview", "arlog")).toBe("/lab");
    expect(routeToPathname("load_arena", "arlog")).toBe("/lab");
    expect(routeToPathname("arlog", "arlog")).toBe("/arlog");
    expect(routeToPathname("docs", "arlog")).toBe("/docs/arlog");
    expect(routeToPathname("docs", "skills")).toBe("/docs/skills");
    expect(routeToPathname("docs", "mission_control")).toBe("/docs/mission-control");
  });

  it("updates store state cleanly on select_docs_section and sync_route", () => {
    let state = createInitialState(resolveRoute("/arlog"));
    expect(state.activeTab).toBe("arlog");

    state = reduceState(state, { type: "select_docs_section", section: "skills" });
    expect(state.activeTab).toBe("docs");
    expect(state.docsSection).toBe("skills");

    state = reduceState(state, {
      type: "sync_route",
      tab: "docs",
      docsSection: "mission_control",
    });
    expect(state.activeTab).toBe("docs");
    expect(state.docsSection).toBe("mission_control");
  });

  it("keeps DEFAULT_BUNDLE_MANIFEST in exact SHA-256 & byte-size parity with public/downloads/manifest.json", () => {
    const parsed = parseBundleManifest(committedManifest as unknown);
    expect(parsed).not.toBeNull();
    expect(parsed?.arlog_version).toBe("2.3.2");
    expect(parsed?.bundle_version).toBe("2.3.2");
    expect(parsed?.arlog_version).toBe(DEFAULT_BUNDLE_MANIFEST.arlog_version);
    expect(parsed?.artifacts).toEqual(DEFAULT_BUNDLE_MANIFEST.artifacts);
    expect(parsed?.artifacts.length).toBe(2);
    const installer = parsed?.artifacts.find((a) => a.kind === "installer");
    expect(installer?.platform).toContain("Bash (Linux / macOS / WSL)");
    expect(installer?.platform).not.toContain("POSIX");
    expect(parsed?.skills).toEqual(DEFAULT_BUNDLE_MANIFEST.skills);
    expect(parsed?.skills.length).toBe(6);
    expect(parsed?.skills.some((s) => s.name === "arlog-ops")).toBe(true);
  });

  it("fails closed on malformed, traversal, bad-hash, or oversized manifest payloads", () => {
    expect(parseBundleManifest(null)).toBeNull();
    expect(parseBundleManifest({ ...DEFAULT_BUNDLE_MANIFEST, schema_version: 2 })).toBeNull();
    expect(parseBundleManifest({ ...DEFAULT_BUNDLE_MANIFEST, artifacts: [] })).toBeNull();

    const first = DEFAULT_BUNDLE_MANIFEST.artifacts[0]!;
    expect(
      parseBundleManifest({
        ...DEFAULT_BUNDLE_MANIFEST,
        artifacts: [{ ...first, sha256: "not-hex" }],
      }),
    ).toBeNull();

    expect(
      parseBundleManifest({
        ...DEFAULT_BUNDLE_MANIFEST,
        artifacts: [{ ...first, url: "https://evil.example/x.tar.gz" }],
      }),
    ).toBeNull();

    expect(
      parseBundleManifest({
        ...DEFAULT_BUNDLE_MANIFEST,
        artifacts: [{ ...first, url: "/downloads/../Cargo.toml" }],
      }),
    ).toBeNull();

    expect(
      parseBundleManifest({
        ...DEFAULT_BUNDLE_MANIFEST,
        artifacts: [{ ...first, size_bytes: MAX_SINGLE_ARCHIVE_BYTES + 1 }],
      }),
    ).toBeNull();
  });

  it("formats safe install commands and rejects unsafe origins", () => {
    expect(buildInstallCommand("https://mc.izenberk.dev")).toBe(
      "curl -fsSL https://mc.izenberk.dev/downloads/install.sh | bash -s -- --base-url https://mc.izenberk.dev",
    );
    expect(buildInstallCommand("http://127.0.0.1:8080", "auto")).toContain("--mode auto");
    expect(buildInstallCommand("https://evil.com;rm -rf /")).toContain(
      "https://mission-control.example",
    );
  });

  it("filters docs entries cleanly across all sections and respects 128-char query cap", () => {
    expect(DOCS_SECTIONS.length).toBe(3);
    expect(filterDocEntries(TOOL_DOC_ENTRIES, "arlog", "").length).toBeGreaterThanOrEqual(4);
    expect(filterDocEntries(TOOL_DOC_ENTRIES, "skills", "").length).toBeGreaterThanOrEqual(3);
    expect(filterDocEntries(TOOL_DOC_ENTRIES, "mission_control", "").length).toBeGreaterThanOrEqual(3);

    const blakeMatches = filterDocEntries(TOOL_DOC_ENTRIES, "arlog", "BLAKE3");
    expect(blakeMatches.length).toBeGreaterThan(0);

    const reportMatches = filterDocEntries(TOOL_DOC_ENTRIES, "arlog", "arlog report");
    expect(reportMatches.length).toBeGreaterThan(0);

    const updateMatches = filterDocEntries(TOOL_DOC_ENTRIES, "arlog", "arlog update");
    expect(updateMatches.length).toBeGreaterThan(0);

    const tzMatches = filterDocEntries(TOOL_DOC_ENTRIES, "arlog", "display_tz");
    expect(tzMatches.length).toBeGreaterThan(0);

    const skillInstallMatches = filterDocEntries(TOOL_DOC_ENTRIES, "arlog", "arlog skill");
    expect(skillInstallMatches.length).toBeGreaterThan(0);

    const staleProofMatches = filterDocEntries(TOOL_DOC_ENTRIES, "arlog", "STALE_PROOF");
    expect(staleProofMatches.length).toBeGreaterThan(0);

    const suiteMatches = filterDocEntries(TOOL_DOC_ENTRIES, "arlog", "arlog_run_proof_suite");
    expect(suiteMatches.length).toBeGreaterThan(0);

    const auditMatches = filterDocEntries(TOOL_DOC_ENTRIES, "arlog", "arlog_get_audit_digest");
    expect(auditMatches.length).toBeGreaterThan(0);

    const claimMatches = filterDocEntries(TOOL_DOC_ENTRIES, "arlog", "arlog claim");
    expect(claimMatches.length).toBeGreaterThan(0);

    const claimViolationMatches = filterDocEntries(
      TOOL_DOC_ENTRIES,
      "arlog",
      "TASK_CLAIM_VIOLATION",
    );
    expect(claimViolationMatches.length).toBeGreaterThan(0);

    const taskHandoffMatches = filterDocEntries(TOOL_DOC_ENTRIES, "arlog", "--task");
    expect(taskHandoffMatches.length).toBeGreaterThan(0);

    const readOnlyMatches = filterDocEntries(TOOL_DOC_ENTRIES, "arlog", "--read-only");
    expect(readOnlyMatches.length).toBeGreaterThan(0);

    // v2.3.2 policy seal, remembered sync remotes, Windows/Node hardening & v2.2/v2.1 oracles
    for (const v23Term of [
      "arlog policy seal",
      "CONFIG_SEAL_MISMATCH",
      "arlog sync remote",
      "--disable-git-fallback",
      "ARLOG_RELAY",
      "NO_COLOR=1",
      "denied_arg_patterns",
      "UNTRUSTED_DATA_NOT_INSTRUCTIONS",
      "TEST_SUITE_MODIFIED",
      "Vitest",
      "%APPDATA%",
      "required_completion_suite",
      "REQUIRED_SUITE_INCOMPLETE",
      "proof_env",
      "env_passed_keys",
      "completion_gate.required_suite",
      "--preset",
      "arlog machine",
      "arlog key",
      "arlog sync",
      "arlog serve",
      "ARLOGBN2",
      "Ed25519",
      "CROSS_ENV_PROOF_MISMATCH",
    ]) {
      expect(filterDocEntries(TOOL_DOC_ENTRIES, "arlog", v23Term).length).toBeGreaterThan(0);
    }

    // Removed v1.3.x orchestration ceremony terms must not appear in v2.3.2 docs
    for (const removed of [
      "master_autonomous",
      "arlog mode",
      "SELF_AUDIT_FORBIDDEN",
      "--role auditor",
      "SPEC_LOCKED",
      "arlog_submit_audit_verdict",
    ]) {
      expect(filterDocEntries(TOOL_DOC_ENTRIES, "arlog", removed).length).toBe(0);
    }

    const xssMatches = filterDocEntries(
      TOOL_DOC_ENTRIES,
      "arlog",
      '<img src=x onerror="alert(1)">',
    );
    expect(xssMatches.length).toBe(0);

    const longQuery = `${"arlog".padEnd(MAX_DOC_SEARCH_CHARS, " ")}extra-ignored`;
    expect(filterDocEntries(TOOL_DOC_ENTRIES, "arlog", longQuery).length).toBeGreaterThan(0);
  });
});
