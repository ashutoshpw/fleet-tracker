#!/usr/bin/env bash
# Recreates an empty stock Traccar from deploy/traccar for a fresh contract run.
set -euo pipefail
cd "$(dirname "$0")/../../deploy/traccar"
export POSTGRES_PASSWORD="${POSTGRES_PASSWORD:-contract-local-$(date +%s)}"
export DEVICE_PORTS="${DEVICE_PORTS:-5055-5056}"
docker compose down -v >/dev/null 2>&1 || true
docker compose up -d --wait --wait-timeout 300
