#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

cleanup() {
  echo ""
  echo "Stopping Red Union dev services..."
  kill 0 2>/dev/null || true
}
trap cleanup EXIT INT TERM

echo "Starting Red Union Control Plane (127.0.0.1:8080)..."
(cd "$ROOT_DIR" && cargo build -p red-union-control-plane && sudo "$ROOT_DIR/target/debug/red-union-control-plane") &

echo "Starting Red Union Frontend (0.0.0.0:5173)..."
(cd "$ROOT_DIR/frontend" && npm run dev -- --host 0.0.0.0) &

wait
