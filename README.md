# Omnia GHCR probe

Read-only live validation of the OCI error behavior discussed in [Omnia PR #642](https://github.com/augentic/omnia/pull/642), fixing [issue #585](https://github.com/augentic/omnia/issues/585).

## Checks

Using `wasm-pkg-client 0.16.3` and the committed Cargo lockfile:

| Operation | Expected result |
| --- | --- |
| List existing `omnia:identity` versions | Success; validates credentials and routing |
| List a fresh, nonexistent `omnia:verify-probe-x...` package | Typed `PackageNotFound` |
| Read deliberately nonexistent `omnia:identity@999999.0.0` | `RegistryError` containing `manifest unknown` |

Each operation has a 45-second bound. Every expectation is asserted. Results appear in the logs and the GitHub Actions job summary, including failures.

The client routes to `ghcr.io/augentic/omnia/<name>`, matching the metadata served by `https://omnia.host/.well-known/wasm-pkg/registry.json`.

This validates the live client/registry contract, not the whole Omnia publishing flow. The missing-version check establishes the read-error shape; it does not delete an existing release or simulate a listed-release deletion race. Nothing is published, created, or deleted on GHCR.

## Authentication

CI runs on pushes and pull requests using its automatic `GITHUB_TOKEN` with only `contents: read` and `packages: read`. The existing-package control uses public `omnia/identity`, so no personal access token, cross-repository access grant, or package-setting change is required. No personal access token is stored in this repository.

For a local run, securely provide `GHCR_USERNAME` and `GHCR_TOKEN`, then run `cargo run --locked`. Use a short-lived classic PAT with `read:packages`. Never put credentials in source, command arguments, or logs.
