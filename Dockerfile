# Build-only foundation image; do not deploy until migration acceptance gates pass.
FROM rust:1.85-bookworm AS builder
WORKDIR /app
COPY Cargo.toml rust-toolchain.toml ./
COPY services ./services
RUN cargo build --release -p endurance-api

FROM debian:bookworm-slim
RUN useradd --system --uid 10001 --create-home endurance
COPY --from=builder /app/target/release/endurance-api /usr/local/bin/endurance-api
USER endurance
EXPOSE 8080
ENV BIND_ADDR=0.0.0.0:8080
ENTRYPOINT ["/usr/local/bin/endurance-api"]
