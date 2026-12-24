# Tutorial: Docker

[All tutorials](README.md) · [Documentation index](../README.md)

Run the Labelize HTTP service (REST API + web playground) in a container.
Pre-built multi-arch images (`linux/amd64` + `linux/arm64`) are published on
every release.

## 1. Run the service

```bash
# Docker Hub
docker run -p 8080:8080 goodboy008/labelize:latest

# or GitHub Container Registry
docker run -p 8080:8080 ghcr.io/goodboy008/labelize:latest
```

Available tags:

| Tag | Meaning |
|-----|---------|
| `latest` | newest stable release |
| `1.6.0` / `1.6` / `1` | pinned release versions |
| `edge` | current `main` branch |

## 2. Verify it's up

```bash
curl http://localhost:8080/health
# {"status":"ok"}
```

Open <http://localhost:8080/> in a browser for the interactive playground —
paste ZPL/EPL/TSPL/CPCL/DPL, pick a label size, download PNG or PDF.

## 3. Convert a label

```bash
curl -X POST http://localhost:8080/convert \
  -H "Content-Type: application/zpl" \
  -d '^XA^FO50,50^A0N,40,40^FDHello Docker^FS^XZ' \
  -o label.png
```

The `Content-Type` header selects the parser (`application/zpl`,
`application/epl`, or `application/tspl`; without one, the body is sniffed).
Query parameters (`width`, `height`, `dpmm`, `output`,
`antialias`) are the same as the native service — see the
[HTTP service tutorial](http-service.md#convert-label-bytes) for the full table.

## 4. Run with Compose

A `docker-compose.yaml` ships in the repo root:

```bash
git clone https://github.com/GOODBOY008/labelize
cd labelize
docker compose up -d --build
```

This builds the image from source (useful for custom forks or offline
environments) and starts it on port 8080.

## 5. Receive jobs like a network printer

Publish a second port and pass `--printer-port` to preview what an
application prints, without a physical printer:

```bash
docker run -p 127.0.0.1:8080:8080 -p 127.0.0.1:9100:9100 goodboy008/labelize:latest \
  serve --host 0.0.0.0 --port 8080 --printer-port 9100
```

Print to `127.0.0.1:9100` and open <http://127.0.0.1:8080/printer>.
The explicit `--host` allows Docker to forward traffic inside the container.
Both host mappings use loopback because the printer and job history have
no authentication. See the [network printer options](../USAGE.md#network-printer).

## 6. Production notes

- The container listens on `0.0.0.0:8080`; map `-p 8080:8080` or adjust to
  taste. Put a TLS-terminating reverse proxy in front for public exposure.
- Conversion requests are stateless. If you enable the network printer,
  each instance keeps its own temporary history.
- Pin a version tag (`docker.io/goodboy008/labelize:1.6.0`) rather than
  `latest` for reproducible deployments.

## 7. What's next

- [HTTP service tutorial](http-service.md) — full API reference
- [CLI tutorial](cli.md) — one-off conversions without a server
