# Third-party notices

Disker is distributed as a single executable that includes the following third-party work.

## Rune

The UI framework, https://github.com/anomalyco/rune, MIT License, Copyright (c) 2026 Anomaly. Rune's own third-party notices, covering the assets and libraries it bundles, are in `THIRD_PARTY_NOTICES.md` at the pinned revision named in `Cargo.toml`.

## Fonts

Inter (Copyright The Inter Project Authors) and IBM Plex Mono (Copyright IBM Corp.), bundled by Rune, both under the SIL Open Font License 1.1.

## Rust crates

Every other dependency is listed with its exact version in `Cargo.lock`. They are published on crates.io under the MIT, Apache-2.0, BSD, Zlib, ISC or Unicode licenses; `cargo tree --format "{p} {l}"` prints the license of each.
