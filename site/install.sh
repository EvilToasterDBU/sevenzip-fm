#!/usr/bin/env bash
# SevenZip FM signed repository installer. Run with:
# curl -fsSL https://sevenzip.toshta.su/install.sh | bash
set -euo pipefail

readonly BASE=https://sevenzip.toshta.su
readonly FINGERPRINT=10E1742FB9C8398A4307A006E5F2A58A942809A3

die() { printf 'SevenZip FM: %s\n' "$*" >&2; exit 1; }

version_at_least() {
    [[ $1 =~ ^([0-9]+)(\.([0-9]+))? ]] || return 1
    local major=$((10#${BASH_REMATCH[1]})) minor=$((10#${BASH_REMATCH[3]:-0}))
    (( major > $2 || (major == $2 && minor >= $3) ))
}

detect_distro() {
    local file=${1:-/etc/os-release} ID= VERSION_ID=
    [[ -r "$file" ]] || return 1
    . "$file"
    case "$ID" in
        arch|cachyos|endeavouros|garuda) printf '%s\n' arch ;;
        ubuntu) version_at_least "${VERSION_ID:-0}" 24 4 || return 1
            printf '%s\n' apt ;;
        debian) version_at_least "${VERSION_ID:-0}" 13 0 || return 1
            printf '%s\n' apt ;;
        fedora) printf '%s\n' dnf ;;
        *) return 1 ;;
    esac
}

root_run() {
    if (( EUID == 0 )); then "$@" </dev/tty
    else sudo "$@" </dev/tty
    fi
}

verify_key() {
    local key=$1 home=$2 fingerprints
    mkdir -m 700 "$home"
    fingerprints=$(gpg --batch --homedir "$home" --show-keys --with-colons "$key" |
        awk -F: '
            $1 == "pub" { count++; primary=1; next }
            $1 == "fpr" && primary { print $10; primary=0 }
            END { if (count != 1) exit 1 }
        ') || die "Cannot read signing key"
    [[ "$fingerprints" == "$FINGERPRINT" ]] || die "Signing key fingerprint does not match"
}

install_arch() {
    local key=$1 tmp=$2 config=${3:-/etc/pacman.conf} stanza
    if awk '/^[[:space:]]*\[sevenzip\][[:space:]]*$/ {found=1} END {exit !found}' "$config"; then
        stanza=$(awk '
            /^[[:space:]]*\[/ { active=($0 ~ /^[[:space:]]*\[sevenzip\][[:space:]]*$/) }
            active { print }
        ' "$config")
        [[ "$stanza" == *"$BASE/arch/\$arch"* || "$stanza" == *"$BASE/arch/$(uname -m)"* ]] ||
            die "A different [sevenzip] repository already exists in $config"
        grep -Eq '^[[:space:]]*SigLevel[[:space:]]*=[[:space:]]*Required[[:space:]]+DatabaseRequired([[:space:]]|$)' <<<"$stanza" ||
            die "Existing [sevenzip] repository must require package and database signatures"
    else
        printf '\n[sevenzip]\nSigLevel = Required DatabaseRequired\nServer = %s/arch/$arch\n' "$BASE" >"$tmp/arch.conf"
    fi
    root_run pacman-key --add "$key"
    root_run pacman-key --lsign-key "$FINGERPRINT"
    if [[ -f "$tmp/arch.conf" ]]; then
        root_run sh -c 'cat "$1" >> "$2"' sh "$tmp/arch.conf" "$config"
    fi
    # Arch requires a full system upgrade when synchronizing package databases.
    root_run pacman -Syu sevenzip-fm
}

install_apt() {
    local key=$1 tmp=$2
    printf 'deb [signed-by=/etc/apt/keyrings/sevenzip.asc] %s/apt/ ./\n' "$BASE" >"$tmp/sevenzip.list"
    root_run install -d -m 755 /etc/apt/keyrings /etc/apt/sources.list.d
    root_run install -m 644 "$key" /etc/apt/keyrings/sevenzip.asc
    root_run install -m 644 "$tmp/sevenzip.list" /etc/apt/sources.list.d/sevenzip.list
    root_run apt-get update
    root_run apt-get install sevenzip-fm
}

install_dnf() {
    local key=$1 tmp=$2
    cat >"$tmp/sevenzip.repo" <<REPO
[sevenzip]
name=SevenZip FM
baseurl=$BASE/rpm/
enabled=1
gpgcheck=1
repo_gpgcheck=1
gpgkey=file:///etc/pki/rpm-gpg/sevenzip.asc
REPO
    root_run install -d -m 755 /etc/pki/rpm-gpg /etc/yum.repos.d
    root_run install -m 644 "$key" /etc/pki/rpm-gpg/sevenzip.asc
    root_run rpm --import /etc/pki/rpm-gpg/sevenzip.asc
    root_run install -m 644 "$tmp/sevenzip.repo" /etc/yum.repos.d/sevenzip.repo
    root_run dnf install sevenzip-fm
}

main() {
    local distro arch tmp
    distro=$(detect_distro) ||
        die "Unsupported distribution. Supported systems are Arch, CachyOS, EndeavourOS, Garuda, Ubuntu 24.04+, Debian 13+ and Fedora."
    arch=$(uname -m)
    case "$arch" in x86_64|aarch64) ;; *) die "Unsupported architecture: $arch" ;; esac
    if [[ $# == 1 && "${1:-}" == --dry-run ]]; then
        printf 'Distribution backend: %s\nArchitecture: %s\nRepository: %s\n' "$distro" "$arch" "$BASE"
        return
    fi
    [[ $# == 0 ]] || die "Usage: install.sh [--dry-run]"
    command -v curl >/dev/null || die "curl is required"
    case "$distro" in
        arch) command -v pacman >/dev/null || die "pacman is required" ;;
        apt) command -v apt-get >/dev/null || die "apt-get is required" ;;
        dnf) command -v dnf >/dev/null || die "dnf is required" ;;
    esac
    if (( EUID != 0 )); then command -v sudo >/dev/null || die "sudo is required"; fi
    ( : </dev/tty ) 2>/dev/null || die "Run this installer in an interactive terminal"
    if ! command -v gpg >/dev/null; then
        case "$distro" in
            arch) root_run pacman -Syu --needed gnupg ;;
            apt) root_run apt-get update; root_run apt-get install gnupg ca-certificates ;;
            dnf) root_run dnf install gnupg2 ca-certificates ;;
        esac
    fi
    tmp=$(mktemp -d)
    trap "rm -rf -- $(printf '%q' "$tmp")" EXIT
    curl -fsSL "$BASE/packages.asc" -o "$tmp/packages.asc"
    verify_key "$tmp/packages.asc" "$tmp/gnupg"
    case "$distro" in
        arch) install_arch "$tmp/packages.asc" "$tmp" ;;
        apt) install_apt "$tmp/packages.asc" "$tmp" ;;
        dnf) install_dnf "$tmp/packages.asc" "$tmp" ;;
    esac
    printf 'SevenZip FM installed. Future updates are available through your system package manager.\n'
}
if [[ -z "${BASH_SOURCE[0]:-}" || "${BASH_SOURCE[0]}" == "$0" ]]; then
    main "$@"
fi
