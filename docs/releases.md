# Publishing SevenZip FM

The two GitHub Actions workflows build Linux binaries, sign the packages and repository metadata, publish release assets, and deploy GitHub Pages. The Flatpak remote is hosted by this project, independently of Flathub.

1. Update the version in Cargo.toml and Cargo.lock. Refresh the Flatpak cargo sources when dependencies change, update AppStream release metadata and check the pinned 7-Zip and appimagetool URLs and SHA-256 values.
2. Run `cargo test --locked -- --include-ignored` with a graphical session, then push the reviewed changes to main.
3. Tag that commit with the corresponding version, for example `v0.1.1`, and push the tag. The tag workflow resolves the source archive checksum and uses it for Arch and Flatpak. Update the tracked PKGBUILD, .SRCINFO and Flatpak source pins after tagging for local builds.
4. Check the Linux packages and Publish signed packages runs. Verify the SHA256SUMS signature against the public key in site/packages.asc. Check the downloads on both architectures.

Manual builds use the committed version and checksums. To publish a successful manual build, run Publish signed packages with its run ID. Publishing an existing version replaces its assets. Use a new version for code changes.

The private package signing key belongs in the PACKAGE_SIGNING_KEY Actions secret. Never commit it. The Pages source must be GitHub Actions. The site domain is sevenzip.toshta.su.
