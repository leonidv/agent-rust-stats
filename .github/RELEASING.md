# Publishing a release

Use `v` followed by the exact Cargo package version, e.g. `v0.1.0` for `version = "0.1.0"`. Prereleases follow the same convention (`v0.2.0-rc.1`). Publish new versions with new tags; do not move a release tag.

## Before the first release


- Create the GitHub Actions environment `crates-io`. Add an environment secret named `CARGO_REGISTRY_TOKEN` containing a crates.io API token authorized to publish `agent-rust-stats`. For the first release, the account and token must be able to publish a **new** crate; subsequent releases require permission to publish updates.
- Restrict who can create release tags with a repository tag ruleset. Consider requiring a reviewer for the `crates-io` environment. Branch tests and pull requests do not need registry credentials.

## Release a version

1. Update the version in `Cargo.toml`, refresh `Cargo.lock` and commit both as needed. Push the release commit.
2. From that commit, create and push just the matching tag. For version `0.1.0`:

   ```sh
   git tag -a v0.1.0 -m "Release 0.1.0"
   git push origin v0.1.0
   ```

3. Open **Actions → Publish to crates.io**. The workflow tests the tagged revision, checks the tag against `Cargo.toml`, runs a dry run, and only then publishes. A branch push runs tests but never publishes. Once published, users can install the crate with `cargo install agent-rust-stats --locked`.
