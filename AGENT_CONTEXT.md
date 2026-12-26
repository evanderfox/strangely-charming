# Strangely Charming release context

This is the public source repository for EvanderFox’s Strangely Charming. Version 1.0.7 fixes nine bugs and replaces four textures with original artwork. A collected gravestone stays on disk until a later session finds its receipt in the player’s save, so a crash cannot lose the gear. It follows 1.0.6, which republished the 1.0.4 Outerlands treasure and combat rebalance with attestations from the current GitHub owner, evanderfox, and decoded journal packets into typed messages for compatibility with the stock SDK's pinned Serde stack. Both include the 1.0.3 safeguard that keeps existing Gazetteer photos when a save acknowledgement reuses a filename. It uses EvanderFox’s ivy-cross artwork for the three existing gravestone IDs. Earlier Git tags retain the legacy Horizon versions.

The native package starts at the repository root. Keep Cargo.toml, Cargo.lock and sunrise-mod.toml in sync. Native builds use the exact Sunrise commit from the manifest. The checked-in page.toml and page images describe the Sunrise Discover listing. Follow the [official publishing guide](https://playsunrise.net/docs/publish-a-mod).

The scope of original and third-party material is in [LICENSING.md](LICENSING.md). The package must carry LICENSE and NOTICE.md. Keep screenshots, private playtest profiles, local save data, unreleased assets and machine-specific tooling outside native package content.

The public 1.0.x line takes fixes for the original Sunrise feature set. Expanded development builds belong to a separate local line.
