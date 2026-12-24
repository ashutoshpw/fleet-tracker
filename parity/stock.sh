#!/usr/bin/env bash
# Starts disposable stock Traccar 6.18.1 servers for the comparisons in packages/api/test and parity/stream, and prints the
# variables that those tests read:
#
#   eval "$(parity/stock.sh contract reports stream)"     any of the three
#   parity/stock.sh stop
#
# The tests erase the databases of these servers.
set -euo pipefail

image=traccar/traccar:${TRACCAR_VERSION:-6.18.1}

database() { # name port
  docker run -d --name "stock-$1-db" --network fleet-stock -p "127.0.0.1:$2:5432" \
    -e POSTGRES_USER=traccar -e POSTGRES_PASSWORD=traccar -e POSTGRES_DB=traccar postgres:17-alpine >&2
  for _ in $(seq 60); do
    docker exec "stock-$1-db" pg_isready -q -h 127.0.0.1 -U traccar && return
    sleep 0.5
  done
  echo "stock-$1-db does not start" >&2
  exit 1
}

traccar() { # name database port [docker options]
  docker run -d --name "stock-$1" --network fleet-stock -p "127.0.0.1:$3:8082" -e CONFIG_USE_ENVIRONMENT_VARIABLES=true \
    -e DATABASE_DRIVER=org.postgresql.Driver -e "DATABASE_URL=jdbc:postgresql://stock-$2-db:5432/traccar" \
    -e DATABASE_USER=traccar -e DATABASE_PASSWORD=traccar "${@:4}" "$image" >&2
}

wait_for() { # port
  for _ in $(seq 180); do
    curl -fsS -o /dev/null "http://localhost:$1/api/server" 2>/dev/null && return
    sleep 0.5
  done
  echo "Traccar on port $1 does not start" >&2
  exit 1
}

if [[ ${1:-} == stop ]]; then
  docker ps -aq --filter name='^stock-' | xargs -r docker rm -fv >/dev/null
  docker network rm fleet-stock >/dev/null 2>&1 || true
  exit
fi

docker network inspect fleet-stock >/dev/null 2>&1 || docker network create fleet-stock >&2
for part in "$@"; do
  case $part in
    contract)
      database contract 15432
      traccar contract contract 18182 -e WEB_URL=http://localhost:18182 -e JAVA_TOOL_OPTIONS=-XX:-OmitStackTraceInFastThrow
      wait_for 18182
      echo "export TRACCAR_URL=http://localhost:18182"
      echo "export TRACCAR_DATABASE_URL=postgres://traccar:traccar@localhost:15432/traccar"
      ;;
    reports)
      database reports 15433
      traccar reports reports 18183 -e REPORT_EXCEL_ENABLED=true -e GEOCODER_ENABLE=false
      wait_for 18183
      traccar reports-variant reports 18184 -e REPORT_EXCEL_ENABLED=true -e GEOCODER_ENABLE=false -e REPORT_TRIP_NEW_LOGIC=false \
        -e REPORT_PERIOD_LIMIT=864000 -e REPORT_FAST_THRESHOLD=172800 -e REPORT_MAX_POSITIONS=25
      wait_for 18184
      echo "export REPORTS_TRACCAR_URL=http://localhost:18183 REPORTS_TRACCAR_VARIANT_URL=http://localhost:18184"
      echo "export REPORTS_TRACCAR_DATABASE_URL=postgres://traccar:traccar@localhost:15433/traccar"
      ;;
    stream)
      database stream 15434
      traccar stream stream 18185 -p 127.0.0.1:15155:5055 -e GEOCODER_ENABLE=false
      wait_for 18185
      curl -fsS -o /dev/null -H 'Content-Type: application/json' http://localhost:18185/api/users \
        -d '{"name":"Admin","email":"admin@fleet.test","password":"admin"}'
      echo "export STOCK_URL=http://localhost:18185 STOCK_DEVICE_URL=http://localhost:15155"
      echo "export STOCK_PSQL='docker exec stock-stream-db psql -U traccar traccar'"
      ;;
    *)
      echo "Unknown server: $part" >&2
      exit 1
      ;;
  esac
done
