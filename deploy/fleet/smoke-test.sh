#!/usr/bin/env bash
# Starts the self-hosted installation as a throwaway project, sends one position through it, and removes it again.
# Needs the two images, which docker compose builds when they can't be pulled.
set -euo pipefail
cd "$(dirname "$0")"

env=$(mktemp)
secret() { openssl rand -hex 16; }
cat >"$env" <<EOF
POSTGRES_PASSWORD=$(secret)
FLEET_INTERNAL_SECRET=$(secret)
INNGEST_EVENT_KEY=$(secret)
INNGEST_SIGNING_KEY=$(secret)
WEB_URL=http://localhost:18082
GEOCODER_ENABLE=false
FLEET_WEB_PORT=18082
FLEET_OSMAND_PORT=15055
COMPOSE_PROFILES=
EOF

# `env_file: .env` in the compose files needs a file of that name.
if [[ -e .env ]]; then
  echo "deploy/fleet/.env exists, so this looks like a real installation. Run the test from another checkout." >&2
  exit 1
fi
cp "$env" .env

compose=(docker compose -p fleet-smoke -f compose.yaml -f compose.self-host.yaml)
finish() {
  status=$?
  if ((status)); then "${compose[@]}" ps -a; "${compose[@]}" logs --no-color --tail 60; fi
  "${compose[@]}" down -v >/dev/null 2>&1 || true
  rm -f .env "$env"
  exit "$status"
}
trap finish EXIT

"${compose[@]}" up -d --wait --wait-timeout 240 server web postgres inngest

api=http://localhost:18082/api
jar=$(mktemp)
json=(-H 'Content-Type: application/json')
for _ in $(seq 60); do curl -fsS -o /dev/null $api/server 2>/dev/null && break; sleep 1; done
curl -fsS -o /dev/null "${json[@]}" $api/users -d '{"name":"Admin","email":"admin@fleet.test","password":"admin"}'
curl -fsS -o /dev/null -c "$jar" $api/session -d 'email=admin@fleet.test&password=admin'
curl -fsS -o /dev/null -b "$jar" "${json[@]}" $api/devices -d '{"name":"Phone","uniqueId":"smoke-1"}'
for _ in $(seq 20); do
  curl -fsS -o /dev/null "http://localhost:15055/?id=smoke-1&lat=28.6139&lon=77.209&timestamp=$(date +%s)" 2>/dev/null && break
  sleep 0.5
done
for _ in $(seq 30); do
  positions=$(curl -fsS -b "$jar" -H 'Accept: application/json' $api/positions)
  [[ $positions == *28.6139* ]] && break
  sleep 1
done
[[ $positions == *28.6139* ]] || { echo "The position did not arrive: $positions" >&2; exit 1; }

# The jobs are mounted. Without a signature, Inngest's own code refuses the call.
curl -sS -i $api/inngest | grep -qi '^x-inngest-sdk-handled: true'
echo "Fleet works: a position went from the device port to the API."
