#!/bin/bash
set -euo pipefail
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml)
fingerprint=$(gpg --show-keys --with-colons site/packages.asc | awk -F: '$1=="fpr"{print $10;exit}')
sign() { gpg --batch --yes -u "$fingerprint" --detach-sign -o "$1.sig" "$1"; }
mkdir -p site/{arch/x86_64,apt,rpm} release
cp -r docs/window.png packaging/flatpak/icon.svg site/
cp input/arch/* site/arch/x86_64/
cp input/native/sevenzip-fm.deb site/apt/
cp input/native/sevenzip-fm.rpm site/rpm/
cp input/native/*.AppImage input/flatpak/*.flatpak release/
(
 cd site/arch/x86_64
 cp sevenzip.db.tar.gz sevenzip.db
 cp sevenzip.files.tar.gz sevenzip.files
 for file in *.pkg.tar.zst sevenzip.db sevenzip.files; do sign "$file"; done
)
(
 cd site/apt
 apt-ftparchive packages . >Packages
 gzip -n -c Packages >Packages.gz
 apt-ftparchive release . > ../Release
 mv ../Release .
 gpg --batch -u "$fingerprint" --clearsign -o InRelease Release
 gpg --batch -u "$fingerprint" -ba -o Release.gpg Release
)
(
 cd site/rpm
 rpmsign --define "_gpg_name $fingerprint" --define "__gpg /usr/bin/gpg" --addsign sevenzip-fm.rpm
 createrepo_c .
 gpg --batch -u "$fingerprint" -ba -o repodata/repomd.xml.asc repodata/repomd.xml
)
ostree init --mode=archive-z2 --repo=site/flatpak
flatpak build-import-bundle --ref=app/io.github.EvilToasterDBU.SevenZipFM/x86_64/stable --gpg-sign="$fingerprint" site/flatpak release/sevenzip-fm.flatpak
flatpak build-update-repo --gpg-sign="$fingerprint" --title="SevenZip FM" site/flatpak
cat >site/sevenzip.flatpakrepo <<REPO
[Flatpak Repo]
Title=SevenZip FM
Url=https://sevenzip.toshta.su/flatpak/
Homepage=https://sevenzip.toshta.su/
GPGKey=$(gpg --export "$fingerprint" | base64 -w0)
REPO
cp site/arch/x86_64/*.pkg.tar.zst* site/apt/*.deb site/rpm/*.rpm release/
(
 cd release
 sha256sum *.AppImage *.flatpak *.deb *.rpm *.pkg.tar.zst > SHA256SUMS
 sign SHA256SUMS
)
cp release/SHA256SUMS* site/
cp site/packages.asc release/
sed -i "s/@VERSION@/$version/g" site/index.html
