FROM rust:1.100.0-bookworm AS chef
RUN cargo install cargo-chef --locked --version 0.1.72
WORKDIR /app

FROM chef AS planner
COPY . .
RUN cargo chef prepare --recipe-path recipe.json

FROM chef AS builder
COPY --from=planner /app/recipe.json recipe.json
RUN cargo chef cook --release --locked --features serve,vector --recipe-path recipe.json
COPY . .
RUN cargo build --release --locked --features serve,vector --bin labelize

# The GNU archive and the runtime image ship the same Bookworm build.
FROM scratch AS linux-dist
COPY --from=builder /app/target/release/labelize /labelize
COPY licenses/Unifont-OFL.txt /Unifont-OFL.txt

FROM debian:bookworm-slim AS runtime
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates curl \
    && rm -rf /var/lib/apt/lists/* \
    && useradd --system --uid 10001 --no-create-home --shell /usr/sbin/nologin labelize

COPY --from=linux-dist /labelize /usr/local/bin/labelize
COPY --from=linux-dist /Unifont-OFL.txt /usr/share/doc/labelize/Unifont-OFL.txt

USER labelize
EXPOSE 8080
ENTRYPOINT ["labelize"]
CMD ["serve", "--host", "0.0.0.0", "--port", "8080"]
