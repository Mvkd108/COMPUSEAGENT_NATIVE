#!/bin/sh
set -eu

case "$(uname -s)" in
    Darwin) ;;
    *) printf '%s\n' 'This installer is for macOS.' >&2; exit 1 ;;
esac

if [ "$#" -gt 1 ]; then
    printf '%s\n' 'Usage: install.sh [latest|vVERSION]' >&2
    exit 2
fi
version=${1:-latest}
repo=https://github.com/Mvkd108/COMPUSEAGENT_NATIVE
case "$version" in
    latest) release="$repo/releases/latest/download" ;;
    v[0-9]*)
        case "$version" in
            *[!a-zA-Z0-9._-]*) printf '%s\n' 'Invalid release tag.' >&2; exit 2 ;;
        esac
        release="$repo/releases/download/$version"
        ;;
    *) printf '%s\n' 'Usage: install.sh [latest|vVERSION]' >&2; exit 2 ;;
esac

asset=compuse-macos-universal.tar.gz
work=$(mktemp -d "${TMPDIR:-/tmp}/compuse-install.XXXXXXXX")
staging=
trap 'rm -rf "$work"; if [ -n "$staging" ]; then rm -f "$staging"; fi' EXIT
trap 'exit 1' HUP INT TERM
curl --proto '=https' --proto-redir '=https' -fsSL "$release/$asset" -o "$work/$asset"
curl --proto '=https' --proto-redir '=https' -fsSL "$release/SHA256SUMS" -o "$work/SHA256SUMS"
(
    cd "$work"
    awk -v asset="$asset" '$2 == asset && length($1) == 64 && $1 !~ /[^[:xdigit:]]/ { print $1 "  " asset; n++ } END { if (n != 1) exit 1 }' SHA256SUMS > checksum
    shasum -a 256 -c checksum
)

destination=${COMPUSE_INSTALL_DIR:-"$HOME/.local/bin"}
mkdir -p "$destination"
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
