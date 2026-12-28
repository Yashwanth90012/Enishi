FROM node:24-bookworm-slim AS ui
WORKDIR /app/web
COPY web/package.json web/package-lock.json ./
RUN npm ci --no-audit --no-fund
COPY docs/PASSPORT.md /app/docs/PASSPORT.md
COPY web/ ./
RUN npm run typecheck && npm run build

FROM rust:1-slim-trixie AS api
WORKDIR /app
COPY Cargo.lock Cargo.toml ./
COPY src/ src/
COPY fixtures/ fixtures/
RUN cargo build --locked --release --bin enishi

FROM debian:trixie-slim
WORKDIR /app
COPY --from=api /app/target/release/enishi /app/enishi
COPY --from=ui /app/web/dist/ /app/web/dist/
ENV PORT=8000 ENISHI_HOST=0.0.0.0 ENISHI_HOSTED=1
EXPOSE 8000
USER 65534:65534
ENTRYPOINT ["/app/enishi","serve"]
