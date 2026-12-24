#!/usr/bin/env bash
# Recreates an empty stock Traccar from deploy/traccar for a fresh contract run.
#
# It runs as its own compose project (fleet-contract), so it never touches the
# containers or volumes of a real install made from the same files. It still
# refuses to run where deploy/traccar/.env exists, since that marks a real
# install; set FORCE=1 to run there anyway.
set -euo pipefail
cd "$(dirname "$0")/../../deploy/traccar"

if [[ -e .env && "${FORCE:-}" != "1" ]]; then
  echo "deploy/traccar/.env exists, so this looks like a real Traccar install." >&2
  echo "reset.sh deletes the fleet-contract project's data and is meant for a throwaway copy." >&2
  echo "Run it from another checkout, or set FORCE=1 if you're sure." >&2
  exit 1
fi

export POSTGRES_PASSWORD="${POSTGRES_PASSWORD:-contract-local-$(date +%s)}"
export DEVICE_PORTS="${DEVICE_PORTS:-5055-5056}"
compose=(docker compose -p fleet-contract)
"${compose[@]}" down -v >/dev/null 2>&1 || true
"${compose[@]}" up -d --wait --wait-timeout 300
