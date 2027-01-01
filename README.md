**English** · [Русский (README-RUS)](README-RUS.md)

# SevenZip FM

Author: **EvilToasterDBU aka toshtaru**

[Downloads and repositories](https://sevenzip.toshta.su/) · [Signed release files](https://github.com/EvilToasterDBU/sevenzip-fm/releases/latest)

Linux packages for **x86_64 and AArch64** are available for pacman, APT, DNF and Flatpak. The AppImage includes 7-Zip and needs GTK 3 and glibc 2.39 or newer. The ARM build for Arch Linux includes Dolphin service menus with static labels. The x86_64 Arch package also ships the dynamic KIO label plugin.

SevenZip FM is a Linux archive manager built with Rust and GTK 3. It runs the system `7z` command directly and adds archive actions to KDE Dolphin. The interface uses Russian for Russian locales and English for all others.

![SevenZip FM showing the contents of a ZIP archive in dark mode](docs/window.png)

## Features

- Browse archives and local folders side by side. Press **F9** to toggle the second pane.
- Drag files and folders from Dolphin into the current archive folder, or drag archive entries out to Dolphin.
- Create encrypted archives, split volumes, test archive integrity and calculate SHA-256 checksums.
- Use light or dark mode with system icons. File icons inside archives are chosen by name without extracting the files.
- Create a 7z or ZIP archive directly from Dolphin's context menu. Existing archives are preserved by adding a number to the new name.

## Install with updates

For Arch, CachyOS, EndeavourOS, Garuda, Ubuntu 24.04+, Debian 13+ and Fedora on x86_64 or AArch64, run the [signed repository installer](https://sevenzip.toshta.su/install.sh) in Fish or Bash.

~~~sh
curl -fsSL https://sevenzip.toshta.su/install.sh | bash
~~~

The installer verifies the repository key fingerprint and asks for administrator privileges. Review the script before running it if desired. On Arch it performs a full system upgrade with pacman -Syu.


Choose one installation method. If you previously used `./install.sh`, the local copy in `~/.local/bin` may take precedence over a system package.

### Verify the signing key

Download the key and compare the **entire fingerprint** with the value below. Stop if it does not match.

```sh
curl -fsSLo sevenzip.asc https://sevenzip.toshta.su/packages.asc
gpg --show-keys --fingerprint sevenzip.asc
```

Package signing key fingerprint: `10E1 742F B9C8 398A 4307 A006 E5F2 A58A 9428 09A3`. [Public key](site/packages.asc).

### Arch Linux / CachyOS / Arch Linux ARM

Add the `[sevenzip]` section to `/etc/pacman.conf` only once. Update with `sudo pacman -Syu`.

```sh
sudo pacman-key --add sevenzip.asc
sudo pacman-key --lsign-key 10E1742FB9C8398A4307A006E5F2A58A942809A3
grep -Fqx '[sevenzip]' /etc/pacman.conf || printf '%s\n' '' '[sevenzip]' 'SigLevel = Required DatabaseRequired' 'Server = https://sevenzip.toshta.su/arch/$arch' | sudo tee -a /etc/pacman.conf >/dev/null
sudo pacman -Syu sevenzip-fm
```

### Ubuntu 24.04+ / Debian 13+

```sh
sudo install -Dm644 sevenzip.asc /etc/apt/keyrings/sevenzip.asc
echo 'deb [arch=amd64,arm64 signed-by=/etc/apt/keyrings/sevenzip.asc] https://sevenzip.toshta.su/apt/ ./' | sudo tee /etc/apt/sources.list.d/sevenzip.list
sudo apt update
sudo apt install sevenzip-fm
```

### Fedora

```sh
sudo install -Dm644 sevenzip.asc /etc/pki/rpm-gpg/sevenzip.asc
printf '%s\n' '[sevenzip]' 'name=SevenZip FM' 'baseurl=https://sevenzip.toshta.su/rpm/' 'enabled=1' 'gpgcheck=1' 'repo_gpgcheck=1' 'gpgkey=file:///etc/pki/rpm-gpg/sevenzip.asc' | sudo tee /etc/yum.repos.d/sevenzip.repo >/dev/null
sudo dnf install sevenzip-fm
```

### Flatpak

Enable Flathub for the Freedesktop 25.08 runtime. The app comes from the SevenZip FM repository. Update with `flatpak update --user`.

```sh
flatpak remote-add --user --if-not-exists sevenzip https://sevenzip.toshta.su/sevenzip.flatpakrepo
flatpak install --user sevenzip io.github.EvilToasterDBU.SevenZipFM
flatpak run io.github.EvilToasterDBU.SevenZipFM
```

### AppImage

Download the [AppImage](https://sevenzip.toshta.su/#downloads) for your architecture, mark it as executable in file properties and open it. Download a new version to update. AppImage and Flatpak do not install Dolphin menus.

## Build and install

Arch Linux users can build the [PKGBUILD](packaging/aur/PKGBUILD) for the tagged release with `makepkg -si` in `packaging/aur`. Use either the package or the per-user installer below to avoid duplicate Dolphin plugins.

On Arch Linux or CachyOS, install the build tools, runtime dependencies and optional KDE integration dependencies.

```sh
sudo pacman -S --needed base-devel git rust gtk3 7zip desktop-file-utils xdg-utils cmake qt6-base kio kcoreaddons
git clone https://github.com/EvilToasterDBU/sevenzip-fm.git
cd sevenzip-fm
./install.sh
```

The installer builds a release binary in `~/.local/bin` and registers the application and Dolphin service menus for the current user. It leaves file associations unchanged. Run `./install.sh --default` to make SevenZip FM the default handler for all supported archive types, or choose individual types in Dolphin.

To try the application without installing it, run `cargo run --release -- .` or pass an archive path instead of `.`. With no argument, SevenZip FM opens your home folder.

## Using the file manager

| Shortcut | Action |
| --- | --- |
| Enter / Backspace | Open the selection / go up one level |
| Ctrl+Page Down | Try to open the selected file as an archive |
| F2 | Rename |
| F3 / F4 | Preview the first MiB as text / open with the default application |
| F5 / F6 | Copy / move |
| F7 | Create a folder |
| F9 | Toggle the second pane |
| Ctrl+R | Refresh |

Drag from empty space to select a group of rows. Ctrl-click toggles individual items and Shift-click selects a range. To extract the whole archive, clear the selection first. Deleting entries from an archive is permanent. Changes to temporary copies opened in external editors are not written back.

## Dolphin integration

Right-click local files in the same folder and choose **SevenZip FM**. Quick creation uses the file stem, the folder name or the parent folder name for a group. The optional KIO plugin previews the resulting names. Restart Dolphin or sign back into Plasma if generic labels remain after installation.

The same actions are available from the terminal.

```sh
sevenzip-fm --add file1 file2
sevenzip-fm --quick-7z folder
sevenzip-fm --quick-zip file1 file2
sevenzip-fm --extract-here archive.zip
sevenzip-fm --extract-folder archive.7z archive.tar.gz
```

Quick extraction renames incoming files on conflicts. The interactive extraction dialog skips existing files by default.

## Formats and limitations

- Compressed TAR archives are unpacked to a temporary TAR for browsing. Adding or deleting entries recompresses the archive and verifies the result before replacing the original. Install GNU tar and the matching compressor (`xz`, `gzip`, `bzip2`, `zstd` or `lzma`). Keep enough space for temporary copies and the new archive.
- Viewing and extracting RAR files uses 7-Zip. Editing unencrypted RAR archives requires the separate RARLAB `rar` executable in `PATH` or `~/.local/bin`. It is not bundled.
- Dragging files out uses temporary storage. Wait for the copy to finish before closing the application. Drag and drop supports regular local files and folders without symbolic links.
- Nested archive navigation and cancellation are not supported. Archive listings assume UTF-8 filenames without line breaks.

## Development

```sh
cargo test --locked
cargo test --locked -- --include-ignored
cargo clippy --all-targets -- -D warnings
```

The second command includes the GTK test and requires a graphical session.

## License

[MIT](LICENSE). External archivers are distributed separately under their own licenses.
