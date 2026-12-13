# atto-deploy.rs

Dependency-aware deployment planning for `atto deploy`. Integrate the existing workspace planner in atto-proof-of-concepts #12, not a competing implementation. Compare actual deployed artifact inventory against desired exact Git trees; distinguish rebuild, verify, redeploy, migration, retirement and infrastructure reconciliation. Never execute a plan implicitly. Use atto-arch as the graph authority and std.theatre.deployment for runtime upgrades.

## Integration

Normative language semantics: [atto-spec](https://github.com/atto-lang/atto-spec), including [Theater](https://github.com/atto-lang/atto-spec/blob/main/architecture/atto-theater-v1.md), [workspace deployment](https://github.com/atto-lang/atto-spec/blob/main/architecture/theater-workspace-deployment-v1.md) and [actor upgrades](https://github.com/atto-lang/atto-spec/blob/main/architecture/actor-deployment-api-v1.md). Follow [organization governance](https://github.com/atto-lang/.github/blob/main/AGENTS.md).

Status: initial repository scope only; no compiler, provider or production deployment support claimed.

## Repository interfaces

`src/` retains the existing JavaScript reference and contains a reserved Rust library; `cli/` is a compilable Rust scaffold that refuses deployment operations. `tests/` contains the existing reference tests (moved from `test/`); CLI scaffold tests live in `cli/tests/`. `mcp/`, `agent/`, `web/`, `proto/`, and `formal/` are reserved interface boundaries, not implementations. The root CLI descriptor uses the current packaging shape and is not release-qualified. The MCP descriptor is a draft inventory only. Existing reference commands and donor pins remain authoritative for preview experiments. No production apply capability is added.

## CLI contract

Intended command: `atto deploy`; v1 records a launcher planning route, not production deployment support. The launcher README documents `atto deploy plan INPUT.json` and a separately gated read-only `plan --live INPUT.json` path through the topology planner. These are launcher-side preview contracts, not claims that the standalone Rust scaffold implements them. Planning must not apply changes implicitly. Preserve declared side effects, exact artifact identity and unsupported/no-verdict outcomes.

### Specification and qualification

Candidate v1 sources: [commands](https://github.com/atto-lang/atto-cli-spec.md/blob/35de2dfed406db2ad4b74a78ce99ae7b6ff81362/spec/commands-v1.md), [dispatch](https://github.com/atto-lang/atto-cli-spec.md/blob/35de2dfed406db2ad4b74a78ce99ae7b6ff81362/spec/dispatch-v1.md), [manifest/distribution](https://github.com/atto-lang/atto-cli-spec.md/blob/35de2dfed406db2ad4b74a78ce99ae7b6ff81362/spec/cli-manifest-v1.md), [Rust repository layout](https://github.com/atto-lang/atto-cli-spec.md/blob/35de2dfed406db2ad4b74a78ce99ae7b6ff81362/spec/repository-layout-v1.md), [conformance](https://github.com/atto-lang/atto-cli-spec.md/blob/35de2dfed406db2ad4b74a78ce99ae7b6ff81362/spec/conformance-v1.md). These are contract requirements, not release evidence. The component owns its parser; generic dispatch preserves native arguments and structured stdout. Managed installation requires a reviewed exact-version catalog, verified artifacts and qualified direct/launcher operation tests; layout/help alone is not qualification. Record unsupported and not-executed cases explicitly.

### Detailed arguments and options

The companion [command reference PR #3](https://github.com/atto-lang/atto-deploy.rs/pull/3) adds `docs/CLI_REFERENCE.md` with repository-local source/README evidence and outstanding qualification gaps. That document is a separate candidate, not an installed interface. Use it alongside the [central recovered command reference PR #6](https://github.com/atto-lang/atto-cli-spec.md/pull/6). Once both documentation changes are integrated, keep the local reference and central registry synchronized; do not duplicate or independently redefine flag semantics.
