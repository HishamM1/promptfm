#!/bin/sh
set -eu

fail() {
    printf 'PromptFM: %s\n' "$*" >&2
    exit 1
}

[ "$#" -eq 0 ] || fail 'Use PROMPTFM_VERSION and PROMPTFM_INSTALL_DIR to configure installation.'
for utility in curl tar mktemp uname; do
    command -v "$utility" >/dev/null 2>&1 || fail "Required command missing: $utility"
done
if command -v sha256sum >/dev/null 2>&1; then
    hash_command=sha256sum
elif command -v shasum >/dev/null 2>&1; then
    hash_command=shasum
else
    fail 'SHA-256 verification requires sha256sum or shasum.'
fi

case "$(uname -s)" in
    Linux)
        if command -v ldd >/dev/null 2>&1 && ldd --version 2>&1 | grep -qi musl; then
            fail 'Linux downloads require glibc; musl systems must build from source.'
        fi
        platform=unknown-linux-gnu
        ;;
    Darwin) platform=apple-darwin ;;
    *) fail 'Supported systems are Linux (glibc) and macOS.' ;;
esac
case "$(uname -m)" in
    x86_64|amd64) architecture=x86_64 ;;
    aarch64|arm64) architecture=aarch64 ;;
    *) fail 'Supported architectures are x86_64 and aarch64.' ;;
esac

repository=https://github.com/HishamM1/promptfm
version=${PROMPTFM_VERSION:-}
if [ -z "$version" ]; then
    release_url=$(curl --proto '=https' --tlsv1.2 -fsSL -o /dev/null -w '%{url_effective}' "$repository/releases/latest")
    case "$release_url" in
        "$repository"/releases/tag/v*) version=${release_url##*/} ;;
        *) fail 'Could not resolve the latest published release.' ;;
    esac
fi
printf '%s\n' "$version" | grep -Eq '^v[0-9]+\.[0-9]+\.[0-9]+$' || fail 'PROMPTFM_VERSION must be a stable version such as v0.1.0.'

install_dir=${PROMPTFM_INSTALL_DIR:-${HOME:?HOME must be set}/.local/bin}
case "$install_dir" in
    /*) ;;
    *) fail 'PROMPTFM_INSTALL_DIR must be an absolute path.' ;;
esac
[ ! -d "$install_dir/promptfm" ] || fail 'The destination promptfm is a directory.'
umask 077
temporary_dir=$(mktemp -d "${TMPDIR:-/tmp}/promptfm-install.XXXXXX")
install_tmp=
trap 'rm -rf "$temporary_dir"; if [ -n "$install_tmp" ]; then rm -f "$install_tmp"; fi' 0
trap 'exit 1' HUP INT TERM
archive="promptfm-$architecture-$platform-$version.tar.gz"
release_base="$repository/releases/download/$version"
printf 'Downloading PromptFM %s for %s-%s\n' "$version" "$architecture" "$platform"
curl --proto '=https' --tlsv1.2 -fsSL "$release_base/$archive" -o "$temporary_dir/$archive"
curl --proto '=https' --tlsv1.2 -fsSL "$release_base/$archive.sha256" -o "$temporary_dir/checksum"
read -r expected_hash expected_archive < "$temporary_dir/checksum" || fail 'The release checksum is malformed.'
printf '%s\n' "$expected_hash" | grep -Eq '^[0-9a-f]{64}$' || fail 'The release checksum is malformed.'
[ "$expected_archive" = "$archive" ] || fail 'The checksum names an unexpected archive.'
if [ "$hash_command" = sha256sum ]; then
    actual_hash=$(sha256sum "$temporary_dir/$archive")
else
    actual_hash=$(shasum -a 256 "$temporary_dir/$archive")
fi
actual_hash=${actual_hash%% *}
[ "$actual_hash" = "$expected_hash" ] || fail 'Release checksum verification failed.'
tar -xzf "$temporary_dir/$archive" -C "$temporary_dir" promptfm
[ -f "$temporary_dir/promptfm" ] && [ ! -L "$temporary_dir/promptfm" ] || fail 'The archive does not contain a regular promptfm binary.'
mkdir -p "$install_dir"
install_tmp=$(mktemp "$install_dir/.promptfm.XXXXXX")
cp "$temporary_dir/promptfm" "$install_tmp"
chmod 755 "$install_tmp"
mv -f "$install_tmp" "$install_dir/promptfm"
install_tmp=
printf 'Installed %s/promptfm\nAdd %s to PATH if needed, then run promptfm install.\n' "$install_dir" "$install_dir"
