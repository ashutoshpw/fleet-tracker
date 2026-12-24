#!/usr/bin/env bash
# Runs tests/brokers.rs against real brokers in Docker, one at a time, and removes the containers afterwards.
# Usage: crates/providers/tests/brokers.sh [redis] [amqp] [mqtt] [kafka]
set -euo pipefail
cd "$(dirname "$0")/.."

certs=$(mktemp -d)
container=
cleanup() {
  [ -z "$container" ] || docker rm -f "$container" >/dev/null 2>&1 || true
  rm -rf "$certs"
}
trap cleanup EXIT

# A throwaway certificate authority and a certificate for localhost.
openssl req -x509 -newkey rsa:2048 -nodes -days 2 -subj "/CN=fleet test" \
  -keyout "$certs/ca.key" -out "$certs/ca.crt" 2>/dev/null
openssl req -newkey rsa:2048 -nodes -subj "/CN=localhost" -keyout "$certs/server.key" -out "$certs/server.csr" 2>/dev/null
printf 'subjectAltName=DNS:localhost\nbasicConstraints=CA:FALSE\n' > "$certs/server.ext"
openssl x509 -req -in "$certs/server.csr" -CA "$certs/ca.crt" -CAkey "$certs/ca.key" -CAcreateserial -days 2 \
  -extfile "$certs/server.ext" -out "$certs/server.crt" 2>/dev/null
openssl pkcs12 -export -in "$certs/server.crt" -inkey "$certs/server.key" -passout pass:fleet-test -out "$certs/server.p12"
echo -n fleet-test > "$certs/password"
chmod -R a+rX "$certs"

run() { # name, ready message, docker arguments
  local name=$1 ready=$2
  shift 2
  container="fleet-test-$name"
  docker rm -f "$container" >/dev/null 2>&1 || true
  docker run -d --name "$container" -v "$certs:/certs:ro" "$@" >/dev/null
  for _ in $(seq 60); do
    if docker logs "$container" 2>&1 | grep -q "$ready"; then return; fi
    sleep 1
  done
  docker logs "$container" | tail -30
  exit 1
}

check() {
  SSL_CERT_FILE="$certs/ca.crt" cargo test -p fleet-providers --test brokers -- --ignored --exact "$1"
  docker rm -f "$container" >/dev/null
  container=
}

[ $# -gt 0 ] || set -- redis amqp mqtt kafka
for broker in "$@"; do
  case $broker in
    redis)
      run redis 'Ready to accept connections tls' -p 16379:6379 -p 16380:6380 redis:8-alpine \
        redis-server --save '' --tls-port 6380 --tls-cert-file /certs/server.crt --tls-key-file /certs/server.key \
        --tls-ca-cert-file /certs/ca.crt --tls-auth-clients no
      ;;
    amqp)
      cat > "$certs/rabbitmq.conf" <<'CONF'
listeners.tcp.default = 5672
listeners.ssl.default = 5671
ssl_options.cacertfile = /certs/ca.crt
ssl_options.certfile = /certs/server.crt
ssl_options.keyfile = /certs/server.key
ssl_options.verify = verify_none
loopback_users = none
CONF
      chmod a+r "$certs/rabbitmq.conf"
      run rabbitmq 'Server startup complete' -p 15672:5672 -p 15671:5671 \
        -e RABBITMQ_DEFAULT_USER=fleet -e 'RABBITMQ_DEFAULT_PASS=p@ss' -e RABBITMQ_DEFAULT_VHOST=fleet \
        -v "$certs/rabbitmq.conf:/etc/rabbitmq/rabbitmq.conf:ro" rabbitmq:4-alpine
      ;;
    mqtt)
      cat > "$certs/mosquitto.conf" <<'CONF'
password_file /tmp/passwords
listener 1883
listener 8883
certfile /certs/server.crt
keyfile /certs/server.key
CONF
      chmod a+r "$certs/mosquitto.conf"
      run mosquitto 'running' -p 11883:1883 -p 18883:8883 eclipse-mosquitto:2 sh -c \
        'mosquitto_passwd -b -c /tmp/passwords fleet p@ss && chmod 644 /tmp/passwords && exec mosquitto -c /certs/mosquitto.conf'
      ;;
    kafka)
      run kafka 'Kafka Server started' -p 19092:19092 -p 19093:19093 \
        -e KAFKA_NODE_ID=1 -e KAFKA_PROCESS_ROLES=broker,controller \
        -e KAFKA_CONTROLLER_QUORUM_VOTERS=1@localhost:9094 -e KAFKA_CONTROLLER_LISTENER_NAMES=CONTROLLER \
        -e KAFKA_LISTENERS=PLAINTEXT://:19092,SSL://:19093,CONTROLLER://:9094 \
        -e KAFKA_ADVERTISED_LISTENERS=PLAINTEXT://localhost:19092,SSL://localhost:19093 \
        -e KAFKA_LISTENER_SECURITY_PROTOCOL_MAP=PLAINTEXT:PLAINTEXT,SSL:SSL,CONTROLLER:PLAINTEXT \
        -e KAFKA_OFFSETS_TOPIC_REPLICATION_FACTOR=1 -e KAFKA_NUM_PARTITIONS=4 \
        -e KAFKA_SSL_KEYSTORE_TYPE=PKCS12 -e KAFKA_SSL_KEYSTORE_FILENAME=server.p12 \
        -e KAFKA_SSL_KEYSTORE_CREDENTIALS=password -e KAFKA_SSL_KEY_CREDENTIALS=password \
        -v "$certs:/etc/kafka/secrets:ro" apache/kafka:4.1.0
      ;;
  esac
  check "$broker"
done
