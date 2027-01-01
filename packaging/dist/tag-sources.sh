#!/bin/bash
# Tags are immutable release inputs. Resolve the archive checksum after GitHub creates the tag.
set -euo pipefail
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml)
[[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]
[[ "$GITHUB_REF_NAME" == "v$version" ]]
url="https://github.com/EvilToasterDBU/sevenzip-fm/archive/refs/tags/v$version.tar.gz"
hash=$(curl -fsSL --retry 4 --retry-all-errors "$url" | sha256sum | cut -d' ' -f1)
sed -i "s/^pkgver=.*/pkgver=$version/; s/^sha256sums=.*/sha256sums=('$hash')/" packaging/aur/PKGBUILD
sed -i "/url: .*EvilToasterDBU.*tar.gz/{s|url: .*|url: $url|; n; s|sha256: .*|sha256: $hash|;}" packaging/flatpak/*.yml
