#!/bin/sh
set -eu

REPO="lbertrand/tellywatch"
BIN_NAME="tellywatch"
INSTALL_DIR="${TELLYWATCH_INSTALL_DIR:-${HOME}/.local/bin}"

log() {
  printf '%s\n' "$*"
}

err() {
  printf 'error: %s\n' "$*" >&2
  exit 1
}

need_cmd() {
  command -v "$1" >/dev/null 2>&1 || err "Required command '$1' is not installed."
}

detect_target() {
  os=$(uname -s)
  arch=$(uname -m)

  case "${os}:${arch}" in
    Darwin:arm64|Darwin:aarch64)
      printf 'aarch64-apple-darwin'
      ;;
    Darwin:x86_64)
      printf 'x86_64-apple-darwin'
      ;;
    Linux:x86_64|Linux:amd64)
      printf 'x86_64-unknown-linux-gnu'
      ;;
    *)
      err "Unsupported platform (${os}/${arch}). Download a release binary from https://github.com/${REPO}/releases or build from source with 'cargo run --release'."
      ;;
  esac
}

resolve_version() {
  if [ -n "${TELLYWATCH_VERSION:-}" ]; then
    printf '%s' "${TELLYWATCH_VERSION}"
    return
  fi

  api_url="https://api.github.com/repos/${REPO}/releases/latest"
  tag=$(curl -fsSL "${api_url}" | sed -n 's/.*"tag_name":[[:space:]]*"\([^"]*\)".*/\1/p' | head -n 1)
  [ -n "${tag}" ] || err "Could not determine latest release tag from ${api_url}."
  printf '%s' "${tag}"
}

verify_sha256() {
  archive_path=$1
  archive_name=$2
  sums_path=$3

  expected=$(awk -v name="${archive_name}" '$2 == name || $2 == ("*" name) { print $1; exit }' "${sums_path}")
  [ -n "${expected}" ] || err "Checksum entry for ${archive_name} not found in SHA256SUMS.txt."

  if command -v shasum >/dev/null 2>&1; then
    actual=$(shasum -a 256 "${archive_path}" | awk '{ print $1 }')
  elif command -v sha256sum >/dev/null 2>&1; then
    actual=$(sha256sum "${archive_path}" | awk '{ print $1 }')
  else
    err "Neither 'shasum' nor 'sha256sum' is available to verify download integrity."
  fi

  [ "${expected}" = "${actual}" ] || err "SHA-256 mismatch for ${archive_name} (expected ${expected}, got ${actual})."
}

main() {
  need_cmd curl
  need_cmd tar
  need_cmd awk
  need_cmd sed

  target=$(detect_target)
  version=$(resolve_version)
  stem="${BIN_NAME}-${version}-${target}"
  archive="${stem}.tar.gz"
  base_url="https://github.com/${REPO}/releases/download/${version}"

  tmp_dir=$(mktemp -d)
  trap 'rm -rf "${tmp_dir}"' EXIT INT TERM

  log "Downloading ${BIN_NAME} ${version} (${target})..."
  curl -fsSL "${base_url}/${archive}" -o "${tmp_dir}/${archive}"
  curl -fsSL "${base_url}/SHA256SUMS.txt" -o "${tmp_dir}/SHA256SUMS.txt"

  verify_sha256 "${tmp_dir}/${archive}" "${archive}" "${tmp_dir}/SHA256SUMS.txt"
  log "Verified SHA-256 checksum."

  tar -xzf "${tmp_dir}/${archive}" -C "${tmp_dir}"
  mkdir -p "${INSTALL_DIR}"

  src_bin="${tmp_dir}/${stem}/${BIN_NAME}"
  [ -f "${src_bin}" ] || err "Expected binary not found at ${src_bin}."

  cp "${src_bin}" "${INSTALL_DIR}/${BIN_NAME}"
  chmod +x "${INSTALL_DIR}/${BIN_NAME}"

  log "Installed ${BIN_NAME} to ${INSTALL_DIR}/${BIN_NAME}"

  case ":${PATH}:" in
    *":${INSTALL_DIR}:"*)
      log "Run '${BIN_NAME}' to start TellyWatch."
      ;;
    *)
      log "Add ${INSTALL_DIR} to your PATH:"
      log "  export PATH=\"${INSTALL_DIR}:\$PATH\""
      ;;
  esac
}

main "$@"
