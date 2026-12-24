# Report tests

`bun test test/reports` runs unit tests and API tests. The comparison with stock Traccar needs two servers of its own on
one database, **which is erased**:

```sh
docker network create fleet-reports
docker run -d --name reports-db --network fleet-reports -p 127.0.0.1:15433:5432 \
  -e POSTGRES_USER=traccar -e POSTGRES_PASSWORD=traccar -e POSTGRES_DB=traccar postgres:17-alpine

traccar() {
  docker run -d --name $1 --network fleet-reports -p 127.0.0.1:$2:8082 -e CONFIG_USE_ENVIRONMENT_VARIABLES=true \
    -e DATABASE_DRIVER=org.postgresql.Driver -e DATABASE_URL=jdbc:postgresql://reports-db:5432/traccar \
    -e DATABASE_USER=traccar -e DATABASE_PASSWORD=traccar -e REPORT_EXCEL_ENABLED=true "${@:3}" traccar/traccar:6.18.1
}
traccar reports-traccar 18083
# Wait until it answers, then start the second one.
traccar reports-traccar-variant 18084 -e REPORT_TRIP_NEW_LOGIC=false -e REPORT_PERIOD_LIMIT=864000 \
  -e REPORT_FAST_THRESHOLD=172800 -e REPORT_MAX_POSITIONS=25

export REPORTS_TRACCAR_URL=http://localhost:18083 REPORTS_TRACCAR_VARIANT_URL=http://localhost:18084
export REPORTS_TRACCAR_DATABASE_URL=postgres://traccar:traccar@localhost:15433/traccar
bun test test/reports
```

`fixture.ts` writes the same devices, positions and events into both databases. `comparison.test.ts` compares every report as
JSON, `workbooks.test.ts` compares the Excel files cell by cell, with styles, widths and links.

Left out on purpose: the order of devices that a request names (Traccar has none), and the order inside `attributes`.
`java-format.json` holds numbers as Java's `%.1f` and `%f` print them.
