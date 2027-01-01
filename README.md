# atto-deploy.rs

Dependency-aware deployment planning for `atto deploy`. Integrate the existing workspace planner in atto-proof-of-concepts #12, not a competing implementation. Compare actual deployed artifact inventory against desired exact Git trees; distinguish rebuild, verify, redeploy, migration, retirement and infrastructure reconciliation. Never execute a plan implicitly. Use the Architecture IR and graph verifier in [atto-spec](https://github.com/atto-lang/atto-spec) (folded from archived `atto-arch` and `atto-arch-verifier`) as the graph authority and `std.theatre.deployment` for runtime upgrades.

## Provider adapters (`providers/`, folded from archived `atto-deploy-providers`)

`providers/` contains the folded history and reference modules from archived `atto-lang/atto-deploy-providers` (preserved as tags `atto-deploy-providers/heads/*` and `atto-deploy-providers/pull/*`):
- Signed Ed25519 outcome receipt verifier (`providers/src/receipt.mjs`, `providers/docs/receipt-v1.md`, `providers/test/receipt.test.mjs`, `providers/test/journal.integration.mjs`)
- Fail-closed Cloudflare edge quota ledger, authenticated settlement, crash recovery, and Z3 induction proofs (`providers/src/quota-*.mjs`, `providers/test/quota-*.test.mjs`, `providers/verification/`)

## Integration

Normative language semantics: [atto-spec](https://github.com/atto-lang/atto-spec), including [Theater](https://github.com/atto-lang/atto-spec/blob/main/architecture/atto-theater-v1.md), [workspace deployment](https://github.com/atto-lang/atto-spec/blob/main/architecture/theater-workspace-deployment-v1.md) and [actor upgrades](https://github.com/atto-lang/atto-spec/blob/main/architecture/actor-deployment-api-v1.md). Follow [organization governance](https://github.com/atto-lang/.github/blob/main/AGENTS.md).

Status: `atto-deploy` can stage, ramp, promote and roll back actor code in one or several running processes of the LLVM, Cranelift, Java and .NET compilers, on this machine or on others through SSH ([command reference](docs/CLI_REFERENCE.md)). Finding the machines of a service, planning in Rust and provider support are not implemented, and no production support is claimed.

## Repository interfaces

`src/` retains the existing JavaScript reference and contains the Rust client for a process's control socket (`control.rs`); `cli/` is the `atto-deploy` command. `tests/` contains the existing reference tests (moved from `test/`); CLI scaffold tests live in `cli/tests/`. `mcp/`, `agent/`, `web/`, `proto/`, and `formal/` are reserved interface boundaries, not implementations. The root CLI descriptor uses the current packaging shape and is not release-qualified. The MCP descriptor is a draft inventory only. Existing reference commands and donor pins remain authoritative for preview experiments.

## CLI contract

Intended command: `atto deploy`; v1 records a launcher planning route, not production deployment support. The launcher README documents `atto deploy plan INPUT.json` and a separately gated read-only `plan --live INPUT.json` path through the topology planner. These are launcher-side preview contracts, not claims that the standalone Rust scaffold implements them. Planning must not apply changes implicitly. Preserve declared side effects, exact artifact identity and unsupported/no-verdict outcomes.

### Specification and qualification

Candidate v1 sources: [commands](https://github.com/atto-lang/atto-cli-spec.md/blob/35de2dfed406db2ad4b74a78ce99ae7b6ff81362/spec/commands-v1.md), [dispatch](https://github.com/atto-lang/atto-cli-spec.md/blob/35de2dfed406db2ad4b74a78ce99ae7b6ff81362/spec/dispatch-v1.md), [manifest/distribution](https://github.com/atto-lang/atto-cli-spec.md/blob/35de2dfed406db2ad4b74a78ce99ae7b6ff81362/spec/cli-manifest-v1.md), [Rust repository layout](https://github.com/atto-lang/atto-cli-spec.md/blob/35de2dfed406db2ad4b74a78ce99ae7b6ff81362/spec/repository-layout-v1.md), [conformance](https://github.com/atto-lang/atto-cli-spec.md/blob/35de2dfed406db2ad4b74a78ce99ae7b6ff81362/spec/conformance-v1.md). These are contract requirements, not release evidence. The component owns its parser; generic dispatch preserves native arguments and structured stdout. Managed installation requires a reviewed exact-version catalog, verified artifacts and qualified direct/launcher operation tests; layout/help alone is not qualification. Record unsupported and not-executed cases explicitly.

### Detailed arguments and options

The companion [command reference PR #3](https://github.com/atto-lang/atto-deploy.rs/pull/3) adds `docs/CLI_REFERENCE.md` with repository-local source/README evidence and outstanding qualification gaps. That document is a separate candidate, not an installed interface. Use it alongside the [central recovered command reference PR #6](https://github.com/atto-lang/atto-cli-spec.md/pull/6). Once both documentation changes are integrated, keep the local reference and central registry synchronized; do not duplicate or independently redefine flag semantics.


<!-- atto-cli-bootstrap:begin -->

## AttoLang CLI component

AttoLang dependency-aware deployment CLI.

### Responsibilities

Deployment planning, validation, orchestration and actor upgrades.

### Command-line interface

Target launcher interface:

```bash
atto deploy --help
```

Command availability depends on implementation,
launcher registration and release qualification.

### Architecture requirements

- All user-facing executables must be written in Rust.
- Use flags-2-env for command-line argument parsing.
- Maintain a versioned .cli-flags.toml.
- Use atto-cli-core.rs for shared CLI infrastructure.
- Support independent installation and versioning.
- Support delegation from the canonical atto launcher.
- Preserve argument ordering, boundaries and exit codes.
- Do not require Python for CLI execution.
- Preserve explicit error handling.
- Reject unsupported operations instead of silently succeeding.

### Installation and distribution

Qualified components should support:

- Atto managed component catalogs.
- Versioned HTTPS release archives.
- Homebrew, where an approved package exists.
- Local Rust source builds.

Installation instructions must distinguish available
release channels from planned distribution methods.

### Testing and conformance

Maintain appropriate:

- Rust unit tests.
- Integration tests.
- CLI argument parsing tests.
- Positive and negative acceptance tests.
- Property-based tests.
- Direct executable conformance tests.
- Launcher-mediated conformance tests.
- Cross-backend equivalence tests.
- Formal models and verification where applicable.

Tests must distinguish:

- PASSED
- FAILED
- UNSUPPORTED
- NOT_EXECUTED
- INCONCLUSIVE

A source-only check, skipped test or zero-step CI
workflow does not establish executable conformance.

### Repository metadata

| Property | Desired value |
| --- | --- |
| Repository | atto-lang/atto-deploy.rs |
| Language | Rust |
| Category | deployment |
| Homepage | https://atto-lang.github.io |
| Topics | atto-lang, rust, cli, developer-tools, deployment |

### Related repositories

- [AttoLang](https://github.com/atto-lang)
- [atto-cli](https://github.com/atto-lang/atto-cli)
- [atto-cli-core.rs](https://github.com/atto-lang/atto-cli-core.rs)
- [atto-spec](https://github.com/atto-lang/atto-spec)
- [atto-cli-spec.md](https://github.com/atto-lang/atto-cli-spec.md)
- [atto-cli-conformance](https://github.com/atto-lang/atto-cli-conformance)
- [atto-platform-conformance](https://github.com/atto-lang/atto-platform-conformance)
- [atto-tooling-conformance](https://github.com/atto-lang/atto-tooling-conformance)
- [atto-formal-verification](https://github.com/atto-lang/atto-formal-verification)
- [flags-2-env](https://github.com/flags-2-env/flags-2-env)

### Implementation status

Consult the repository implementation, exact-commit
test evidence and qualified release catalog.

This documentation does not independently establish
feature availability or backend parity.

<!-- atto-cli-bootstrap:end -->
