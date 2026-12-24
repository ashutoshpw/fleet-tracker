# syntax=docker/dockerfile:1
# Build from the root of the repository: docker build -f crates/server/Dockerfile -t fleet-server .
ARG RUST_VERSION=1.97

FROM rust:${RUST_VERSION}-slim-trixie AS build
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY crates crates
RUN --mount=type=cache,target=/usr/local/cargo/registry --mount=type=cache,target=/src/target \
    cargo build --release --locked -p fleet-server --bin fleet-server \
    && cp target/release/fleet-server /fleet-server && strip /fleet-server && mkdir -p /data/media

FROM gcr.io/distroless/cc-debian13:nonroot
COPY --from=build /fleet-server /usr/local/bin/fleet-server
COPY --from=build --chown=nonroot:nonroot /data /data
ENV MEDIA_PATH=/data/media
VOLUME /data
# HTTP for the API, browsers and the web app, and the port of the OsmAnd protocol.
EXPOSE 8082 5055
HEALTHCHECK --interval=30s --timeout=6s --start-period=40s CMD ["fleet-server", "health"]
# A stop finishes the positions that are under way, which may take up to 25 seconds.
STOPSIGNAL SIGTERM
ENTRYPOINT ["fleet-server"]
