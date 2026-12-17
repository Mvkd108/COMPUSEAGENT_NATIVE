#!/usr/bin/env bash
set -euo pipefail

REPO="Mvkd108/COMPUSEAGENT_NATIVE"
VERSION="${COMPUSE_VERSION:-latest}"
FROM_SOURCE=0
INSTALL_DIR="${HOME}/.local/bin"

while [[ $# -gt 0 ]]; do
  case "$1" in
    --from-source)
      FROM_SOURCE=1
      shift
      ;;
    --version)
      VERSION="$2"
      shift 2
      ;;
    --install-dir)
      INSTALL_DIR="$2"
      shift 2
      ;;
    *)
      echo "unknown argument: $1" >&2
      exit 1
      ;;
  esac
done

mkdir -p "${INSTALL_DIR}"
TARGET_BIN="${INSTALL_DIR}/compuse"

if [[ "${FROM_SOURCE}" -eq 1 ]]; then
  echo "Building compuse from source..."
  cargo build --release -p compuse-cli --locked
  install -m 0755 "target/release/compuse" "${TARGET_BIN}"
else
  OS="$(uname -s)"
  ARCH="$(uname -m)"
  if [[ "${OS}" != "Linux" || "${ARCH}" != "x86_64" ]]; then
    echo "Unsupported platform ${OS}/${ARCH}; pass --from-source to build locally." >&2
    exit 1
  fi
  ASSET="compuse-linux-x86_64.tar.gz"
  if [[ "${VERSION}" == "latest" ]]; then
    BASE_URL="https://github.com/${REPO}/releases/latest/download"
  else
    BASE_URL="https://github.com/${REPO}/releases/download/${VERSION}"
  fi
  TMP_DIR="$(mktemp -d)"
  trap 'rm -rf "${TMP_DIR}"' EXIT
  echo "Downloading ${BASE_URL}/${ASSET}..."
  curl -fsSL "${BASE_URL}/${ASSET}" -o "${TMP_DIR}/${ASSET}"
  curl -fsSL "${BASE_URL}/SHA256SUMS" -o "${TMP_DIR}/SHA256SUMS"
  (
    cd "${TMP_DIR}"
    grep " ${ASSET}\$" SHA256SUMS | sha256sum -c -
  )
  tar -xzf "${TMP_DIR}/${ASSET}" -C "${TMP_DIR}"
  install -m 0755 "${TMP_DIR}/compuse" "${TARGET_BIN}"
fi

echo "Installed ${TARGET_BIN}"
if [[ ":${PATH}:" != *":${INSTALL_DIR}:"* ]]; then
  echo "Add ${INSTALL_DIR} to your PATH: export PATH=\"${INSTALL_DIR}:\$PATH\""
fi
"${TARGET_BIN}" setup
