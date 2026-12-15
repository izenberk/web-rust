# Technical Spec 19: Automated Pull-Only CI/CD Pipeline (GitHub Actions CI + Hardened `systemd` Pull Timer)

- **Status:** `LOCKED` (User-approved Zero-SSH Pull-Only `systemd` timer + `v*` tag release & `main` CI workflow)
- **Owner Mode:** `agent-delegated`
- **Task:** `cicd-pull-automation`
- **Target Paths:**
  - `docs/specs/19-automated-pull-cicd.md`
  - `docs/DEPLOY_SPEC.md`
  - `.github/workflows/ci.yml`
  - `.github/workflows/release.yml`
  - `ops/scripts/deploy-pull.sh`
  - `ops/scripts/test-deploy-pull.sh`
  - `ops/systemd/mission-control-updater.service.template`
  - `ops/systemd/mission-control-updater.timer.template`

---

## 1. Scope & Explicit Non-Goals

### In Scope
1. **Continuous Integration on `main` (`.github/workflows/ci.yml`):**
   - Triggers on `push` to `main` and `pull_request` targeting `main`.
   - Strictly read-only (`permissions: contents: read`, `persist-credentials: false`, zero SSH/push tooling).
   - Runs the full verification pipeline: Global Agent Skills bundle verify (`package-arlog-bundle.sh --verify`), `web-ui` (`npm ci`, `typecheck`, `test`, `build`), Rust (`cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo test --workspace --locked`), and `bash ops/scripts/test-deploy-pull.sh`.
2. **Release Pipeline Enhancement (`.github/workflows/release.yml`):**
   - Retains `push: tags: ["v*"]` trigger and strict split between read-only `build` (`contents: read`) and `publish` (`contents: write`).
   - Adds `workflow_dispatch` with an explicit `tag` input validated against the exact semver regex (`^v[0-9]+\.[0-9]+\.[0-9]+([-.][A-Za-z0-9.]+)?$`, `<= 64 B`) so releases can be triggered manually from GitHub Actions UI without SSH or local pushes.
   - Adds `/tools/agent-skills` (`id="inspect-skills"`) to the static release binary smoke test.
3. **Unattended-Safe Pull Script (`ops/scripts/deploy-pull.sh`):**
   - **Exclusive `flock` Concurrency Guard:** Acquires a non-blocking exclusive lock on `${OPT_DIR}/deploy.lock`; overlapping invocations exit `0` immediately without racing binary swaps or restarts.
   - **Idempotent SHA-256 Skip:** After downloading and strictly validating the `<= 256 B` `.sha256` manifest, compares its 64-hex digest against the live `${OPT_DIR}/app` SHA-256 before downloading the full binary. When unchanged (and `FORCE_DEPLOY != 1`), exits `0` immediately with zero binary transfer and zero service restart.
   - **Automatic Rollback (`AUTO_ROLLBACK=1` default) & Failed-SHA Quarantine:** If `systemctl restart` fails or `/health` fails all retries after a binary swap and `${OPT_DIR}/app.prev` exists:
     - When `AUTO_ROLLBACK=1`, automatically restores `app.prev` → `app`, restarts the service, verifies rollback `/health`, records the broken SHA-256 in `${OPT_DIR}/.failed-release.sha256` (`chmod 600`), and exits `3` so `systemd` logs the failure while keeping the service online.
     - Subsequent unattended timer ticks skip any release whose SHA-256 matches `.failed-release.sha256` (preventing infinite crash-loops) until either a newer release with a different SHA-256 is published or an operator explicitly runs with `FORCE_DEPLOY=1`.
     - Successful deploys remove any stale `.failed-release.sha256` quarantine file.
4. **VPS `systemd` Updater Unit & Timer (`ops/systemd/` + `docs/DEPLOY_SPEC.md`):**
   - `mission-control-updater.service.template` (`Type=oneshot`, `TimeoutStartSec=180`, `AUTO_ROLLBACK=1`, filesystem hardening compatible with least-privilege `sudo -n /usr/bin/systemctl restart mission-control`, cgroup bounds `MemoryMax=256M`, `CPUQuota=50%`, `TasksMax=32`).
   - `mission-control-updater.timer.template` (`OnBootSec=2min`, `OnUnitActiveSec=3min`, `RandomizedDelaySec=30s`, `Persistent=true`).
   - Update `docs/DEPLOY_SPEC.md` with clear, zero-secret VPS bootstrap instructions for enabling the updater timer.

### Explicit Non-Goals
- No SSH keys, deploy keys, or push credentials in GitHub Actions (strictly preserves Zero-SSH Pull-Only security boundary).
- No auto-tagging or auto-deploying arbitrary `main` commits without a `v*` release tag.
- No new Rust or Node dependencies.

---

## 2. Failure Matrix

| Adversarial Input / Fault | Detection Mechanism | Required Behavior | Max Resource Impact |
| :--- | :--- | :--- | :--- |
| Overlapping `systemd` timer + manual `deploy-pull.sh` run | Non-blocking `flock -n` on `${OPT_DIR}/deploy.lock` | Second caller logs lock-held notice and exits `0` without touching binaries | Zero disk/network write |
| Unchanged `latest` release polled every 3 minutes | Compare remote `.sha256` against local `${OPT_DIR}/app` SHA-256 before binary GET | Exit `0` cleanly; skip binary download & `systemctl restart` | `<= 1 MiB` metadata + `<= 256 B` sha256 |
| Newly released binary fails `/health` during unattended deploy | Healthcheck retry exhaustion + `AUTO_ROLLBACK=1` | Restore `app.prev`, restart service, write bad SHA to `.failed-release.sha256`, exit `3` | Bounded single swap |
| Broken release remains `latest` on subsequent timer polls | Compare remote SHA against `${OPT_DIR}/.failed-release.sha256` | Skip quarantined release cleanly (exit `0` with warning) until fixed release or `FORCE_DEPLOY=1` | Zero binary download / zero outage |
| Invalid `workflow_dispatch` `tag` input in `release.yml` | Semver regex & `<= 64 B` length check before checkout | Fail workflow immediately in read-only `build` job | Zero artifacts published |
| `NoNewPrivileges=true` accidentally breaking `sudo` in updater unit | `test-deploy-pull.sh` unit-template oracle | Assert updater unit omits `NoNewPrivileges=true` while keeping filesystem/cgroup hardening | Zero runtime surprise |

---

## 3. Falsifiable Acceptance Oracles

1. `bash ops/scripts/test-deploy-pull.sh` exits `0` and verifies:
   - Strict YAML & hygiene checks on `.github/workflows/ci.yml`, `.github/workflows/release.yml`, `mission-control.service.template`, `mission-control-updater.service.template`, and `mission-control-updater.timer.template` (zero SSH, zero secrets).
   - Idempotent SHA-256 skip: second run against identical release makes **zero** binary downloads and **zero** restarts.
   - `FORCE_DEPLOY=1` overrides idempotent skip cleanly.
   - `flock` concurrency guard skips cleanly when lock is held.
   - `AUTO_ROLLBACK=1` restores `app.prev`, restarts service, writes `.failed-release.sha256`, exits `3`; subsequent poll skips quarantined SHA without re-downloading or restarting; new fixed release deploys and clears quarantine.
   - `AUTO_ROLLBACK=0` preserves manual rollback exit `3` + rollback command guidance.
2. `./scripts/quality-gates.sh` exits `0` cleanly.
3. `arlog_run_proof` records fresh OS-verified `GREEN` proofs after all edits, and `cicd-pull-automation` is marked `COMPLETED`.
