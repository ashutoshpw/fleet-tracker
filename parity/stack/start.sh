#!/usr/bin/env bash
# Runs all of Fleet on this machine: a new database, the web app with its API on port 3100, and the Rust server on 18082
# (HTTP) and 15055 (OsmAnd). Clients use http://localhost:18082, which carries the whole Traccar contract.
#
#   parity/stack/start.sh        needs a built server (FLEET_SERVER) and `bun run --filter @fleet/web build`
#   parity/stack/start.sh stop
#
# The database `fleet_stack` on TEST_DATABASE_URL is made anew each time.
set -euo pipefail
cd "$(dirname "$0")/../.."

run=${FLEET_STACK_DIR:-/tmp/fleet-stack}
admin=${TEST_DATABASE_URL:-postgres://fleet_super:fleet@localhost:5433/postgres}
server=${FLEET_SERVER:-target/debug/fleet-server}
mkdir -p "$run"

stop() {
  for part in server web; do
    if [[ -f $run/$part.pid ]]; then
      kill "$(cat "$run/$part.pid")" 2>/dev/null || true
      rm "$run/$part.pid"
    fi
  done
  sleep 1
}

wait_for() {
  for _ in $(seq 60); do
    curl -fsS -o /dev/null "$1" 2>/dev/null && return
    sleep 0.5
  done
  echo "$1 does not answer" >&2
  tail -n 40 "$run"/*.log >&2
  exit 1
}

alive() {
  kill -0 "$(cat "$run/$1.pid")" 2>/dev/null && return
  echo "The $1 has stopped. Is its port taken?" >&2
  tail -n 40 "$run/$1.log" >&2
  exit 1
}

stop
[[ ${1:-start} == stop ]] && exit

# The role is an ordinary one, as on a managed Postgres.
psql "$admin" -v ON_ERROR_STOP=1 -q <<'SQL'
DROP DATABASE IF EXISTS fleet_stack WITH (FORCE);
SELECT 'CREATE ROLE fleet_stack LOGIN CREATEROLE PASSWORD ''stack'''
  WHERE NOT EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'fleet_stack') \gexec
CREATE DATABASE fleet_stack OWNER fleet_stack;
SQL

host=${admin#*@}
export DATABASE_URL=postgres://fleet_stack:stack@${host%%/*}/fleet_stack
export FLEET_INTERNAL_SECRET=stack-secret
export WEB_URL=http://localhost:3100 FLEET_WEB_ORIGIN=http://localhost:3100 FLEET_SERVER_URL=http://localhost:18082
export GEOCODER_ENABLE=${GEOCODER_ENABLE:-false} INNGEST_DEV=1
export FLEET_MODE=${FLEET_MODE:-saas}

bun run --filter @fleet/db migrate

(cd apps/web && exec node_modules/.bin/next start --port 3100) >"$run/web.log" 2>&1 &
echo $! >"$run/web.pid"
WEB_PORT=18082 OSMAND_PORT=15055 MEDIA_PATH=$run/media "$server" >"$run/server.log" 2>&1 &
echo $! >"$run/server.pid"

wait_for http://localhost:3100/api/server
wait_for http://localhost:18082/healthz
wait_for http://localhost:18082/api/server
alive web
alive server

if [[ -n ${FLEET_DEMO:-} ]]; then
  curl -fsS -o /dev/null -H 'Content-Type: application/json' http://localhost:3100/api/users \
    -d '{"name":"Admin","email":"admin@fleet.test","password":"admin"}'
  node apps/web/scripts/seed-demo.mjs http://localhost:18082 http://localhost:15055
fi
echo "Fleet runs at http://localhost:18082 (web app http://localhost:3100, OsmAnd http://localhost:15055)"
