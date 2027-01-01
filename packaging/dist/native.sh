#!/bin/bash
set -euo pipefail
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml)
mkdir -p out stage/usr/share/{applications,kio/servicemenus,licenses/sevenzip-fm} engine
curl -fLsS --retry 4 https://github.com/ip7z/7zip/releases/download/26.07/7z2607-linux-x64.tar.xz -o engine.tar.xz
echo '727abe35ce156da6eb45c369467e2d10ca22939b647fe5c011745d9556a55615  engine.tar.xz' | sha256sum -c
tar xf engine.tar.xz -C engine
install -Dm755 engine/7zz stage/usr/lib/sevenzip-fm/7z
export PATH="$PWD/stage/usr/lib/sevenzip-fm:$PATH"
cargo test --locked --release
cargo build --release --locked
install -Dm755 target/release/sevenzip-fm stage/usr/lib/sevenzip-fm/sevenzip-fm
strip stage/usr/lib/sevenzip-fm/sevenzip-fm
mkdir -p stage/usr/bin
cat > stage/usr/bin/sevenzip-fm <<'LAUNCH'
#!/bin/sh
root=$(dirname "$(readlink -f "$0")")/../lib/sevenzip-fm
export PATH="$root:$PATH"
exec "$root/sevenzip-fm" "$@"
LAUNCH
chmod +x stage/usr/bin/sevenzip-fm
cp LICENSE stage/usr/share/licenses/sevenzip-fm/
cp engine/*.txt stage/usr/share/licenses/sevenzip-fm/
echo '7-Zip source https://github.com/ip7z/7zip/releases/download/26.07/7z2607-src.tar.xz' >stage/usr/share/licenses/sevenzip-fm/SOURCE
cp sevenzip-fm.desktop stage/usr/share/applications/
for f in dolphin/*.desktop; do
  sed -e 's|@BIN@|/usr/bin/sevenzip-fm|g' -e "s|@ARCHIVES@|$(sed -n 's/^MimeType=//p' sevenzip-fm.desktop)|g" "$f" > "stage/usr/share/kio/servicemenus/${f##*/}"
done
mkdir -p stage/DEBIAN
cat >stage/DEBIAN/control <<DEB
Package: sevenzip-fm
Version: $version-1
Architecture: amd64
Maintainer: EvilToasterDBU <15957247+EvilToasterDBU@users.noreply.github.com>
Depends: libgtk-3-0t64, libc6 (>= 2.39), libstdc++6, xdg-utils, xz-utils, bzip2, gzip, zstd, tar
Description: GTK archive manager powered by 7-Zip
Homepage: https://sevenzip.toshta.su
DEB
dpkg-deb --root-owner-group -b stage out/sevenzip-fm.deb
cat > package.spec <<SPEC
Name: sevenzip-fm
Version: $version
Release: 1
Summary: GTK archive manager powered by 7-Zip
License: MIT AND LGPL-2.1-or-later AND LicenseRef-unRAR
Requires: gtk3, xdg-utils, xz, gzip, bzip2, zstd, tar
%description
Archive manager with Dolphin service menus.
%install
cp -a "$PWD/stage/usr" %{buildroot}/
%files
/usr/bin/sevenzip-fm
/usr/lib/sevenzip-fm
/usr/share/licenses/sevenzip-fm
/usr/share/applications/sevenzip-fm.desktop
/usr/share/kio/servicemenus/*.desktop
SPEC
rpmbuild -bb --define "_topdir $PWD/rpmbuild" package.spec
cp rpmbuild/RPMS/x86_64/*.rpm out/sevenzip-fm.rpm
mkdir AppDir
cp -a stage/usr AppDir/
cp packaging/flatpak/icon.svg AppDir/sevenzip-fm.svg
sed 's/^Icon=.*/Icon=sevenzip-fm/' sevenzip-fm.desktop >AppDir/sevenzip-fm.desktop
ln -s usr/bin/sevenzip-fm AppDir/AppRun
curl -fLsS --retry 4 https://github.com/AppImage/appimagetool/releases/download/continuous/appimagetool-x86_64.AppImage -o tool
echo 'e8c1169c4af66c3184d7ee110713d4be04befe671fa358e2c1591ee840553b03  tool' |sha256sum -c
chmod +x tool
ARCH=x86_64 ./tool --appimage-extract-and-run AppDir out/SevenZip-FM.AppImage
