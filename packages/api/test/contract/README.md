# Comparison with stock Traccar

These tests send the same requests to a stock Traccar and to Fleet and expect the same status, headers and body.
Both start empty, so ids are the same. **The database of that Traccar is erased**, so give the tests one of its own:

```sh
docker network create fleet-contract
docker run -d --name contract-db --network fleet-contract -p 127.0.0.1:15432:5432 \
  -e POSTGRES_USER=traccar -e POSTGRES_PASSWORD=traccar -e POSTGRES_DB=traccar postgres:17-alpine
docker run -d --name contract-traccar --network fleet-contract -p 127.0.0.1:18082:8082 \
  -e CONFIG_USE_ENVIRONMENT_VARIABLES=true \
  -e DATABASE_DRIVER=org.postgresql.Driver -e DATABASE_URL=jdbc:postgresql://contract-db:5432/traccar \
  -e DATABASE_USER=traccar -e DATABASE_PASSWORD=traccar \
  -e WEB_URL=http://localhost:18082 -e JAVA_TOOL_OPTIONS=-XX:-OmitStackTraceInFastThrow \
  traccar/traccar:6.18.1

export TRACCAR_URL=http://localhost:18082
export TRACCAR_DATABASE_URL=postgres://traccar:traccar@localhost:15432/traccar
bun test test/contract
```

Fleet itself uses a new database on the Postgres of `TEST_DATABASE_URL`. Without `TRACCAR_URL` and
`TRACCAR_DATABASE_URL` the tests are skipped.

`OmitStackTraceInFastThrow` has to be off: otherwise Java drops the text of errors that it has thrown often.

What the comparison leaves out is written in `harness.ts` (stack traces, order inside `attributes`, times of the last
minutes, tokens) and next to the tests that need it. The wanted differences are listed in `packages/api/README.md`.
