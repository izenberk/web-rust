---
slug: arlog-v2-1-zero-knowledge-e2ee-ledger-sync
title: Zero-Knowledge Multi-Machine Sync for AI Execution Ledgers: Inside arlog v2.1
summary: How arlog v2.1 adds Ed25519 device attestation, E2EE ARLOGBN2 snapshots over Git orphan refs and a zero-knowledge SSE relay, deterministic divergence forks, and cross-machine proof verification—while keeping the MCP core 100% offline.
tags: rust, arlog, cryptography, distributed-systems, security
lab_preset_url:
published: true
published_at: 2026-12-10T10:00:00Z
updated_at: 2026-12-10T10:00:00Z
---

## Why Single-Machine Ledgers Hit a Wall

In [the inaugural `arlog` design note](/articles/local-first-ai-execution-ledger), we built a daemonless, BLAKE3 hash-chained execution ledger so AI coding agents could never fake a green build or lose settled decisions across context compactions.

That local-first model works cleanly on one workstation—until you actually switch machines. Most systems engineers move between a desktop workstation, a laptop, and a remote Linux box over SSH or Tailscale. When `.arlog/` lives only on disk:

- Switching machines breaks continuity of active task claims, locked spec pointers, rationales, and OS-verified proofs.
- Naively committing `.arlog/` into normal Git commits pollutes repository history with execution metadata and creates painful merge conflicts on append-only JSONL files.
- Uploading ledger state to a third-party hosted SaaS destroys the core local-first guarantee and exposes proprietary rationales, diffs, and command outputs to an untrusted server.

**`arlog v2.1`** solves multi-machine execution without sacrificing the local-first security model—by keeping the MCP core **100% offline** and introducing end-to-end encrypted, cryptographically attested synchronization strictly under **Tier-2 `HumanCli`**.

## Rule One: The MCP Core Stays 100% Offline

A deliberate design constraint in `arlog v2.1` is what it refuses to put inside the MCP server.

AI agents still interact with the exact same **11 strict JSON-RPC 2.0 MCP tools** (6 read/audit tools exposed under `arlog mcp --read-only` plus 5 Tier-1 write/proof tools). None of those tools open network sockets, unlock keystores, enroll devices, or push snapshots.

Every identity, key, sync, and relay operation—`arlog machine`, `arlog key`, `arlog sync`, and `arlog serve`—remains strictly **Tier-2 `HumanCli`**. Even if a prompt-injected agent controls every MCP call inside a coding session, it has zero authority to exfiltrate keys, enroll a rogue workstation, or modify sync peers.

## Per-Machine Ed25519 Attestation & External Keystores

Once more than one workstation writes to the same workspace ledger, a BLAKE3 hash chain alone proves tamper-evidence, not *authorship*. `arlog v2.1` layers **Ed25519 event attestation** directly onto the chain:

- **External `0600` Keystore:** Device Ed25519 private keys and workspace E2EE keys live strictly **outside** `.arlog/` and the Git repository (`$ARLOG_KEYSTORE_DIR` or `~/.arlog/keystore` with `0600` permissions).
- **Machine-Local Policy:** `.arlog/config.json` (your proof allowlist, `proof_suites`, and `display_tz`) is strictly machine-local and is **never** exported or overwritten by sync. A remote peer can never silently widen your local command allowlist.
- **Trusted Peer Registry (`.arlog/machines.json`):** Workstations enroll up to `32` trusted peer public keys. Whenever `.arlog/machines.json` is present, `arlog verify` and `arlog_verify_chain` verify both the full BLAKE3 hash chain from `GENESIS` and every Ed25519 event signature—failing closed with `UNTRUSTED_MACHINE_SIGNATURE` and exit code `3` if a tampered or revoked signature appears.
- **Machine-Provenance Claims:** Single-writer task claims now carry `actor@machine_id` provenance across synced hosts, so a laptop session immediately sees which workstation owns the active claim before mutating anything (`TASK_CLAIM_VIOLATION` on conflicts).

```bash
# Initialize this workstation's external Ed25519 + E2EE keys and enroll in .arlog/machines.json
arlog machine init --id workstation-main --name "Primary Linux Box"

# Inspect trusted peers or trust a second workstation's public key
arlog machine list
arlog machine trust --id laptop-dev --pubkey <43-CHAR-B64URL> --name "Travel Laptop"
```

## Signed E2EE `ARLOGBN2` Snapshots Across Three Transports

Every sync transport in `arlog v2.1` moves the exact same signed, end-to-end encrypted **`ARLOGBN2`** snapshot envelope (capped at `<= 64 MiB`). Because encryption and Ed25519 signing happen at the snapshot boundary, you can switch transports without changing your security assumptions:

| Transport | Commands | Best Fit |
| :--- | :--- | :--- |
| **Git Orphan Refs** | `arlog sync push/pull/status --remote origin` | Zero extra infrastructure; writes strictly to `refs/arlog/<ws>/machines/<machine_id>` without touching working branches |
| **Zero-Knowledge Live Relay** | `arlog sync push/pull/watch --relay <URL>` | Real-time multi-machine sync over LAN, Tailscale, WireGuard, or SSH tunnels via HTTP/1.1 + SSE |
| **Air-Gapped Portable Bundles** | `arlog sync export --out <P>` / `import --in <P>` | Offline transfers across isolated networks or non-Git workspaces |

### Deterministic Convergence Without Silent Overwrites

When two machines sync after working sequentially, `arlog sync pull` verifies the Ed25519 signature, decrypts the `ARLOGBN2` payload, checks the BLAKE3 chain, and **fast-forwards** the linear history atomically.

When two machines both appended events while offline, `arlog` never attempts heuristic JSONL merging or last-writer-wins overwrites. Instead, it **deterministically creates a `<= 64 B` auto-fork branch** anchored at the divergence point so both histories remain intact, verifiable, and inspectable with `arlog status` and `arlog verify`.

### Live Foreground Sync (`arlog sync watch`)

For engineers switching continuously between machines, `arlog sync watch --relay <URL>` runs a tightly bounded foreground watcher:

- **Stat-Only Local Poller:** Checks `.arlog/` metadata every `250ms` with a `2s` quiet / `10s` max debounce window before sealing and pushing a new `ARLOGBN2` snapshot.
- **Live SSE + Fallback Poll:** Subscribes to server-sent events from the relay for instant peer pulls, backed by a `30s` fallback poll (configurable `5..=300` seconds) and exponential reconnect backoff.
- **Per-Peer Quarantine:** Untrusted, revoked, or tampered peer snapshots are isolated into per-peer quarantine rather than halting or corrupting your local working branch.
- **Once-at-Startup Passphrase Handling:** Unlocks the keystore once at startup and scrubs key material on drop via `Zeroizing`.

## Inside the Zero-Knowledge Relay (`arlog serve`)

`arlog serve` embeds a minimal, private-network-only HTTP/1.1 + SSE relay directly inside the same Rust binary—no database daemon, no third-party cloud, and zero visibility into ledger plaintext:

- **Pinned Workspace Root Authority:** A workspace is bootstrapped once on the relay host with its workspace ULID and a pinned 43-character Base64URL **workspace root Ed25519 public key** (`arlog key init-root` -> `arlog serve bootstrap`).
- **Hard Resource Ceilings:** Binds `127.0.0.1:8787` by default with a `2 GiB` storage quota, `<= 32` concurrent connections, `<= 24` live SSE subscribers, and `<= 64 MiB` per snapshot. It is explicitly designed to sit behind a private network (LAN, Tailscale, WireGuard, or an SSH tunnel).
- **Monotonic Revocation:** If a laptop is lost or retired, running `arlog machine revoke --id laptop-dev --reason "Retired" --relay <URL>` signs a root-authorized revocation, **evicts the device's live SSE session on the relay first**, and then updates `.arlog/machines.json` locally.
- **Argon2id Recovery Tokens:** Both workspace E2EE keys (`arlog-rec-v2:` / `arlog-rec-v2p:`) and root authority keys (`arlog-root-v2:` / `arlog-root-v2p:`) export as checksummed, optionally Argon2id-wrapped recovery tokens for cold backup or bootstrapping a new workstation.

```bash
# 1. On your trusted workstation: create the dedicated workspace root Ed25519 key
arlog key init-root

# 2. On your private relay host (behind Tailscale / WireGuard / LAN)
arlog serve bootstrap \
  --data-dir /var/lib/arlog-relay \
  --workspace-id <WORKSPACE_ULID> \
  --root-pubkey <ROOT_PUBKEY_B64URL>
arlog serve run --data-dir /var/lib/arlog-relay --bind 127.0.0.1:8787

# 3. Enroll your workstation on the relay and start live E2EE sync
arlog machine enroll --relay http://100.64.0.10:8787 --id workstation-main
arlog sync watch --relay http://100.64.0.10:8787
```

## Cross-Machine Proofs & `EnvFingerprint`

Syncing a ledger across machines raises one last subtle verification question: *if my Linux desktop ran `cargo test --workspace` on commit `abc1234` and recorded a `GREEN` proof, should my laptop trust that proof when marking the task `COMPLETED`?*

In `arlog v2.1`, every OS-verified proof records both **`GitStateBinding`** (commit `HEAD` + `.gitignore`-aware BLAKE3 working-tree digest) and **`EnvFingerprint`**:

- An **Ed25519-attested remote `GREEN` proof** on a matching clean `HEAD` is accepted by default so you do not have to re-run expensive test suites just because you switched machines.
- If the OS, architecture, or toolchain fingerprint differs from the current host, `arlog` surfaces a `CROSS_ENV_PROOF_MISMATCH` signal in handoffs and audit digests rather than hiding environment drift.
- Workstations with strict local verification requirements can opt into `require_local_env_proof` in machine-local `.arlog/config.json` to require a fresh local proof before completion.

## Getting Started With `arlog v2.1`

Every tool, checksum, and the built-in `arlog-ops` v2.1 skill (`SKILL.md` + `references/cli.md`) is packaged and verified on [/tools/arlog](/tools/arlog). Install the Linux `x86_64` bundle (or portable 5-stage workflow skills) with SHA-256 verification directly from the tools page, run `arlog init`, and add `arlog machine init` whenever you are ready to bridge multiple workstations with zero-knowledge sync.
