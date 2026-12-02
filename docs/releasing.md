# Releasing

Two commands, in this order. The first one stops before uploading on purpose;
the second one is plain Cargo.

## 1. Bump, changelog, tag

```bash
cargo release patch --execute
```

`release.toml` sets `publish = false`, so `cargo-release` does everything except
upload the crates:

* bumps `version` in `[workspace.package]`, which both crates inherit;
* rewrites the `necom` requirement in `[workspace.dependencies]` to the new
  version;
* updates the `Current release:` line in `README.md`;
* moves the `## Unreleased` section of `CHANGELOG.md` to the new version and
  opens a fresh empty `Unreleased` on top;
* commits, creates the `v<version>` tag, and pushes both.

Drop `--execute` to preview the diffs without writing anything:

```bash
cargo release patch
```

`patch`, `minor` and `major` are relative to the current workspace version. Pass
an explicit version instead when the bump is not a plain increment:

```bash
cargo release 0.5.0 --execute
```

## 2. Publish

```bash
cargo publish --workspace
```

Since Cargo 1.90 this publishes every crate in the workspace in dependency
order. Cargo packages the whole set first, then verifies each crate against the
others using a temporary local registry under `target/package/tmp-registry`, and
only then uploads.

That verification step is the reason a first release works in a single pass:
`necom-cli` is built against the `necom` that was just packaged, not against
whatever the crates.io index happens to contain. Verifying the two crates
separately — which is what `cargo-release` does — fails on a first release,
because `necom` is not on crates.io yet.

Preview it, including the full verification build:

```bash
cargo publish --workspace --dry-run
```

## Before the first release

```bash
cargo login          # once per machine
```

`CARGO_REGISTRY_TOKEN` must be set if you publish from CI.

crates.io rate-limits **new** crates far more aggressively than new versions of
existing ones: a burst of five, then roughly one per ten minutes. This workspace
publishes two crates, so the first release fits inside the burst.

## When a publish fails halfway

`cargo publish` is not atomic. If it fails on the second crate, the first one is
already published and cannot be taken back.

Do not simply re-run the command. Check which versions actually landed, then
publish only what is missing:

```bash
cargo publish -p necom-cli
```

An existing version cannot be republished. If the content needs to change, bump
again with `cargo release patch --execute` and publish the new version.

## Version policy

Both crates share the workspace version. They are released together, and
`necom-cli` requires the matching `necom`, so a user who installs the binary
gets the library it was built against.
