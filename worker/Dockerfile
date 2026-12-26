# Varlıklar derleme sırasında indirilip sha256 ile doğrulanır: sabit sürüm +
# doğrulama, bozuk/eksik varlıkla sessizce devam etmeyi engeller.
FROM debian:trixie-slim AS assets
RUN apt-get update \
    && apt-get install -y --no-install-recommends curl ca-certificates \
    && rm -rf /var/lib/apt/lists/*

ARG ORIENTATION_MODEL_URL="https://huggingface.co/PaddlePaddle/PP-LCNet_x1_0_doc_ori_onnx/resolve/main/inference.onnx"
ARG ORIENTATION_MODEL_SHA256="af9a0a4f317ff0709ce752067807f819cb15d883f8ecad89f28df1c6ee2d9c92"
RUN mkdir -p /models \
    && curl -fsSL "$ORIENTATION_MODEL_URL" -o /models/doc_orientation.onnx \
    && echo "$ORIENTATION_MODEL_SHA256  /models/doc_orientation.onnx" | sha256sum -c -

ARG EMBEDDING_MODEL_BASE="https://huggingface.co/onnx-community/embeddinggemma-2-ONNX/resolve/main"
ARG EMBEDDING_ONNX_SHA256="f9eeba97acddf139b8ee2ddf04bc30dceafa88de93fadf74d7644e0d61a477a9"
ARG EMBEDDING_DATA_SHA256="c3975f2d1ab7a1878ae31a7d7a9b7804a827aff3800b60dfceafce21cac3df49"
ARG EMBEDDING_TOKENIZER_SHA256="4d777ef5bdc1aa36227abdfb77c3e49e7b9c892d16e1b6bda41c393504828be4"
RUN mkdir -p /models/embeddinggemma2/onnx \
    && curl -fsSL "${EMBEDDING_MODEL_BASE}/onnx/model_q4.onnx" -o /models/embeddinggemma2/onnx/model_q4.onnx \
    && curl -fsSL "${EMBEDDING_MODEL_BASE}/onnx/model_q4.onnx_data" -o /models/embeddinggemma2/onnx/model_q4.onnx_data \
    && curl -fsSL "${EMBEDDING_MODEL_BASE}/tokenizer.json" -o /models/embeddinggemma2/tokenizer.json \
    && echo "${EMBEDDING_ONNX_SHA256}  /models/embeddinggemma2/onnx/model_q4.onnx" | sha256sum -c - \
    && echo "${EMBEDDING_DATA_SHA256}  /models/embeddinggemma2/onnx/model_q4.onnx_data" | sha256sum -c - \
    && echo "${EMBEDDING_TOKENIZER_SHA256}  /models/embeddinggemma2/tokenizer.json" | sha256sum -c -

ARG TARGETARCH
ARG PDFIUM_VERSION="8066"
ARG PDFIUM_SHA256_ARM64="0e6f90dccbc6b81fd5d7106abaf164c4222178f024c204d00d526b60fd2ad535"
ARG PDFIUM_SHA256_AMD64="0b43f405477cf2cfc4dbff06905093c3309756c6bca1fb9da99234a2ca97fed2"
RUN case "$TARGETARCH" in \
        arm64) PDFIUM_ARCH="arm64"; PDFIUM_SHA256="$PDFIUM_SHA256_ARM64" ;; \
        amd64) PDFIUM_ARCH="x64";   PDFIUM_SHA256="$PDFIUM_SHA256_AMD64" ;; \
        *) echo "Desteklenmeyen TARGETARCH: $TARGETARCH" >&2; exit 1 ;; \
    esac \
    && curl -fsSL "https://github.com/bblanchon/pdfium-binaries/releases/download/chromium/${PDFIUM_VERSION}/pdfium-linux-${PDFIUM_ARCH}.tgz" -o /tmp/pdfium.tgz \
    && echo "${PDFIUM_SHA256}  /tmp/pdfium.tgz" | sha256sum -c - \
    && tar -xzf /tmp/pdfium.tgz -C /tmp \
    && cp /tmp/lib/libpdfium.so /libpdfium.so

# Binary kaynaktan derlenir: imaja derlenmiş artifact kopyalanmadığı için içerik
# her zaman kaynakla tutarlı kalır.
FROM rust:trixie AS builder
RUN apt-get update \
    && apt-get install -y --no-install-recommends pkg-config libssl-dev g++ \
    && rm -rf /var/lib/apt/lists/*
WORKDIR /app
COPY . .
RUN cargo build --release -p worker --bin worker

FROM debian:trixie-slim

# Çalışan imajın hangi commit'e ait olduğunu görünür kılar; deploy tazelik kapısı
# bu değeri okur.
ARG GIT_SHA=unknown
ENV KEPCE_GIT_SHA=$GIT_SHA

# libgomp1: pdfium/onnxruntime OpenMP bağımlılığı.
RUN apt-get update \
    && apt-get install -y ca-certificates libssl3 libstdc++6 libgomp1 \
    && rm -rf /var/lib/apt/lists/*

WORKDIR /app

COPY --from=assets /models /app/models
# pdfium çalışma zamanında dinamik yüklenir (Pdfium::bind_to_system_library).
COPY --from=assets /libpdfium.so /usr/lib/libpdfium.so
RUN ldconfig

COPY --from=builder /app/target/release/worker /app/kepce-worker
COPY config /app/config

# `nobody` /app kök dizinine yazamaz; önbellek dizini volume ile kalıcı tutulur.
RUN mkdir -p /app/cache \
    && chown nobody:nogroup /app/cache

USER nobody:nogroup
CMD ["/app/kepce-worker"]
