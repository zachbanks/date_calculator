# syntax=docker/dockerfile:1
# The countdown server: one static-ish binary on a slim Debian base.

FROM rust:1-slim-bookworm AS build
WORKDIR /src
COPY . .
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/src/target \
    cargo build --release --locked -p countdown \
    && cp target/release/countdown /usr/local/bin/countdown

FROM debian:bookworm-slim
LABEL org.opencontainers.image.source="https://github.com/zachbanks/datekit" \
      org.opencontainers.image.description="countdown: self-hosted countdowns with lead-time alerts" \
      org.opencontainers.image.licenses="MIT"

# ca-certificates: the Pushover sender verifies TLS against the system roots.
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates \
    && rm -rf /var/lib/apt/lists/* \
    && useradd --uid 10001 --user-group --no-create-home --home-dir /data \
       --shell /usr/sbin/nologin app \
    && mkdir -p /data && chown app:app /data

COPY --from=build /usr/local/bin/countdown /usr/local/bin/countdown

ENV COUNTDOWN_DB=/data/countdown.db \
    COUNTDOWN_ADDR=0.0.0.0:8787 \
    RUST_LOG=info

USER app
WORKDIR /data
VOLUME ["/data"]
EXPOSE 8787
ENTRYPOINT ["countdown"]
