#!/bin/sh
set -eu

repo=https://github.com/Mvkd108/COMPUSEAGENT_NATIVE
version=${COMPUSE_VERSION:-latest}
destination=${COMPUSE_INSTALL_DIR:-"$HOME/.local/bin"}
from_source=0

while [ "$#" -gt 0 ]; do
    case "$1" in
        --from-source)
            from_source=1
            shift
            ;;
        --version)
            [ "$#" -ge 2 ] || { printf '%s\n' 'Missing value for --version.' >&2; exit 2; }
            version=$2
            shift 2
            ;;
        --install-dir)
            [ "$#" -ge 2 ] || { printf '%s\n' 'Missing value for --install-dir.' >&2; exit 2; }
            destination=$2
            shift 2
            ;;
        latest|v[0-9]*)
            version=$1
            shift
            ;;
        *)
            printf '%s\n' 'Usage: install.sh [latest|vVERSION] [--from-source] [--install-dir DIR]' >&2
            exit 2
            ;;
    esac
done

mkdir -p "$destination"

if [ "$from_source" -eq 1 ]; then
    cargo build --release -p compuse-cli --locked
    staging=$(mktemp "$destination/.compuse.XXXXXXXX")
    trap 'if [ -n "${staging:-}" ]; then rm -f "$staging"; fi' EXIT
    cp target/release/compuse "$staging"
    chmod 755 "$staging"
    mv -f "$staging" "$destination/compuse"
    staging=
    printf 'Installed %s/compuse\n' "$destination"
    case ":${PATH}:" in
        *":$destination:"*) ;;
        *) printf 'Add %s to your PATH to run compuse by name.\n' "$destination" ;;
    esac
    exit 0
fi

os=$(uname -s)
arch=$(uname -m)
case "$os" in
    Darwin)
        asset=compuse-macos-universal.tar.gz
        ;;
    Linux)
        if [ "$arch" != "x86_64" ]; then
            printf 'Unsupported Linux architecture %s; pass --from-source to build locally.\n' "$arch" >&2
            exit 1
        fi
        asset=compuse-linux-x86_64.tar.gz
        ;;
    *)
        printf 'Unsupported platform %s/%s; pass --from-source to build locally.\n' "$os" "$arch" >&2
        exit 1
        ;;
esac

case "$version" in
    latest) release="$repo/releases/latest/download" ;;
    v[0-9]*)
        case "$version" in
            *[!a-zA-Z0-9._-]*) printf '%s\n' 'Invalid release tag.' >&2; exit 2 ;;
        esac
        release="$repo/releases/download/$version"
        ;;
    *) printf '%s\n' 'Usage: install.sh [latest|vVERSION] [--from-source] [--install-dir DIR]' >&2; exit 2 ;;
esac

work=$(mktemp -d "${TMPDIR:-/tmp}/compuse-install.XXXXXXXX")
staging=
trap 'rm -rf "$work"; if [ -n "$staging" ]; then rm -f "$staging"; fi' EXIT
trap 'exit 1' HUP INT TERM

curl --proto '=https' --proto-redir '=https' -fsSL "$release/$asset" -o "$work/$asset"
curl --proto '=https' --proto-redir '=https' -fsSL "$release/SHA256SUMS" -o "$work/SHA256SUMS"
(
    cd "$work"
    awk -v asset="$asset" '$2 == asset && length($1) == 64 && $1 !~ /[^[:xdigit:]]/ { print $1 "  " asset; n++ } END { if (n != 1) exit 1 }' SHA256SUMS > checksum
    if command -v shasum >/dev/null 2>&1; then
        shasum -a 256 -c checksum
    else
        sha256sum -c checksum
    fi
)

staging=$(mktemp "$destination/.compuse.XXXXXXXX")
tar -xOzf "$work/$asset" compuse > "$staging"
chmod 755 "$staging"
mv -f "$staging" "$destination/compuse"
staging=
printf 'Installed %s/compuse\n' "$destination"
case ":${PATH}:" in
    *":$destination:"*) ;;
    *) printf 'Add %s to your PATH to run compuse by name.\n' "$destination" ;;
esac
