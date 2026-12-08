FROM rust:1-bookworm AS builder
WORKDIR /src
COPY . .
RUN cargo build --release --bins

FROM debian:bookworm-slim
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates \
    && rm -rf /var/lib/apt/lists/*
COPY --from=builder /src/target/release/clilauncher /usr/local/bin/clilauncher
COPY --from=builder /src/target/release/start-horizon /usr/local/bin/start-horizon
COPY --from=builder /src/target/release/start-horizon-msa /usr/local/bin/start-horizon-msa
COPY config.ini.example config-msa.ini.example /etc/nixlauncher/
ENV XDG_DATA_HOME=/data
RUN mkdir -p /data
ENTRYPOINT ["/usr/local/bin/clilauncher"]
CMD ["--help"]
