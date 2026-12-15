FROM rust:bookworm AS builder
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY src ./src
RUN cargo build --release --locked

FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates curl \
    && rm -rf /var/lib/apt/lists/* \
    && useradd -u 1000 -m -s /usr/sbin/nologin sh2reports
COPY --from=builder /src/target/release/sh2-reports /usr/local/bin/sh2-reports
USER 1000:1000
EXPOSE 8097
HEALTHCHECK --interval=30s --timeout=5s --start-period=5s --retries=3 \
    CMD curl -fsS http://127.0.0.1:8097/api/v1/health || exit 1
ENTRYPOINT ["/usr/local/bin/sh2-reports"]
CMD ["serve"]
