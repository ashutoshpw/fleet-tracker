#!/usr/bin/env bash
# Checks a running stock Traccar end to end: makes a test user and device,
# sends one OsmAnd reading the way the Fleet apps do, and reads it back.
# Meant for a fresh, empty Traccar (CI, or the VM before first real use).
# Usage: ./smoke-test.sh [web base URL] [OsmAnd base URL]
set -euo pipefail

WEB="${1:-http://127.0.0.1:8082}"
OSMAND="${2:-http://127.0.0.1:5055}"
EMAIL="smoke-$(date +%s)@example.test"
PASS="$(head -c 18 /dev/urandom | base64 | tr -dc 'A-Za-z0-9')"
DEVICE="9$(date +%s)"

echo "Waiting for Traccar at $WEB"
for _ in $(seq 1 60); do
  curl -sf -o /dev/null "$WEB/api/server" && break
  sleep 3
done
curl -sf -o /dev/null "$WEB/api/server"

# The first user on an empty server becomes the admin.
curl -sf -o /dev/null -H 'Content-Type: application/json' \
  -d "{\"name\":\"smoke\",\"email\":\"$EMAIL\",\"password\":\"$PASS\"}" "$WEB/api/users"
curl -sf -o /dev/null -u "$EMAIL:$PASS" -H 'Content-Type: application/json' \
  -d "{\"name\":\"smoke phone\",\"uniqueId\":\"$DEVICE\"}" "$WEB/api/devices"

TS="$(date +%s)"
code="$(curl -s -o /dev/null -w '%{http_code}' -X POST \
  "$OSMAND/?id=$DEVICE&timestamp=$TS&lat=28.6139&lon=77.209&speed=19.43844&bearing=90&altitude=216.5&accuracy=4.5&batt=81&charge=false")"
[ "$code" = "200" ] || { echo "OsmAnd send returned $code, expected 200"; exit 1; }

code="$(curl -s -o /dev/null -w '%{http_code}' -X POST "$OSMAND/?id=unknown-$TS&timestamp=$TS&lat=1&lon=1")"
[ "$code" = "400" ] || { echo "Unknown device returned $code, expected 400"; exit 1; }

for _ in $(seq 1 10); do
  body="$(curl -sf -u "$EMAIL:$PASS" "$WEB/api/positions")"
  if echo "$body" | grep -q '"latitude":28.6139' && echo "$body" | grep -q '"speed":19.43844'; then
    echo "OK: Traccar stored the reading: $body"
    exit 0
  fi
  sleep 2
done
echo "Reading not found in /api/positions: $body"
exit 1
