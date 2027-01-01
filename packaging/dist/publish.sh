#!/bin/bash
set -euo pipefail
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml)
fingerprint=$(gpg --show-keys --with-colons site/packages.asc | awk -F: '$1=="fpr"{print $10;exit}')
sign() { gpg --batch --yes -u "$fingerprint" --detach-sign -o "$1.sig" "$1"; }
mkdir -p site/{arch/x86_64,arch/aarch64,apt,rpm} release
cp -r docs/window.png packaging/flatpak/icon.svg site/
cp input/arch/* site/arch/x86_64/
cp input/native-x86_64/sevenzip-fm.deb site/apt/
cp input/native-x86_64/sevenzip-fm.rpm site/rpm/
cp input/native-x86_64/*.AppImage input/flatpak-x86_64/*.flatpak release/
cp input/arch-arm/* site/arch/aarch64/
cp input/native-aarch64/sevenzip-fm.deb site/apt/sevenzip-fm-aarch64.deb
cp input/native-aarch64/sevenzip-fm.rpm site/rpm/sevenzip-fm-aarch64.rpm
cp input/native-aarch64/*.AppImage release/SevenZip-FM-aarch64.AppImage
cp input/flatpak-aarch64/*.flatpak release/sevenzip-fm-aarch64.flatpak
for arch in x86_64 aarch64; do
(
 cd "site/arch/$arch"
 cp sevenzip.db.tar.gz sevenzip.db
 cp sevenzip.files.tar.gz sevenzip.files
 for file in *.pkg.tar.zst sevenzip.db sevenzip.files; do sign "$file"; done
)
done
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
 rpmsign --define "_gpg_name $fingerprint" --define "__gpg /usr/bin/gpg" --addsign *.rpm
 createrepo_c .
 gpg --batch -u "$fingerprint" -ba -o repodata/repomd.xml.asc repodata/repomd.xml
)
ostree init --mode=archive-z2 --repo=site/flatpak
flatpak build-import-bundle --gpg-sign="$fingerprint" site/flatpak release/sevenzip-fm.flatpak
flatpak build-import-bundle --gpg-sign="$fingerprint" site/flatpak release/sevenzip-fm-aarch64.flatpak
flatpak build-update-repo --gpg-sign="$fingerprint" --title="SevenZip FM" site/flatpak
(
 export XDG_DATA_HOME="$RUNNER_TEMP/flatpak-verify"
 flatpak remote-add --user --gpg-import=site/packages.asc sevenzip "file://$PWD/site/flatpak"
 flatpak install --noninteractive --user --no-deps sevenzip io.github.EvilToasterDBU.SevenZipFM
)
cat >site/sevenzip.flatpakrepo <<REPO
[Flatpak Repo]
Title=SevenZip FM
Url=https://sevenzip.toshta.su/flatpak/
Homepage=https://sevenzip.toshta.su/
GPGKey=$(gpg --export "$fingerprint" | base64 -w0)
REPO
cp site/arch/*/*.pkg.tar.zst* site/apt/*.deb site/rpm/*.rpm release/
(
 cd release
 sha256sum *.AppImage *.flatpak *.deb *.rpm *.pkg.tar.zst > SHA256SUMS
 sign SHA256SUMS
)
cp release/SHA256SUMS* site/
cp site/packages.asc release/
sed -i "s/@VERSION@/$version/g" site/index.html
