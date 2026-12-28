FROM rust:1-bookworm AS build
WORKDIR /src
COPY . .
RUN cargo build --release --bin heo

FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates && rm -rf /var/lib/apt/lists/*
COPY --from=build /src/target/release/heo /usr/local/bin/heo
ENV HEO_DATA_DIR=/data
VOLUME /data
EXPOSE 7878
# Binds all interfaces inside the container; protect it with the token and a TLS reverse proxy.
CMD ["heo", "serve", "--bind", "0.0.0.0", "--port", "7878"]
