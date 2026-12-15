#!/usr/bin/env bash
set -euo pipefail

if [[ -f "scripts/package-arlog-bundle.sh" ]]; then
  echo "==> Tooling Bundle: verify Global Agent Skills v2.3.2 bundle & installer integrity"
  bash scripts/package-arlog-bundle.sh --verify
fi

if [[ -f "web-ui/package.json" ]]; then
  echo "==> TypeScript (web-ui): typecheck, lint, test, and build"
  (
    cd web-ui
    npm run --if-present typecheck
    npm run --if-present lint
    npm run --if-present test
    npm run --if-present build
  )
fi

echo "==> Rust: format check"
cargo fmt --all -- --check

echo "==> Rust: clippy (warnings as errors)"
cargo clippy --workspace --all-targets -- -D warnings

echo "==> Rust: test suite"
cargo test --workspace

if [[ -f "ops/scripts/test-deploy-pull.sh" ]]; then
  echo "==> Ops: VPS release & deploy-pull acceptance suite"
  bash ops/scripts/test-deploy-pull.sh
fi

echo "==> All quality gates passed."
