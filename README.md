# atto-deploy.rs

Dependency-aware deployment planning for `atto deploy`. Integrate the existing workspace planner in atto-proof-of-concepts #12, not a competing implementation. Compare actual deployed artifact inventory against desired exact Git trees; distinguish rebuild, verify, redeploy, migration, retirement and infrastructure reconciliation. Never execute a plan implicitly. Use atto-arch as the graph authority and std.theatre.deployment for runtime upgrades.

## Integration

Normative language semantics: [atto-spec](https://github.com/atto-lang/atto-spec), including [Theater](https://github.com/atto-lang/atto-spec/blob/main/architecture/atto-theater-v1.md), [workspace deployment](https://github.com/atto-lang/atto-spec/blob/main/architecture/theater-workspace-deployment-v1.md) and [actor upgrades](https://github.com/atto-lang/atto-spec/blob/main/architecture/actor-deployment-api-v1.md). Follow [organization governance](https://github.com/atto-lang/.github/blob/main/AGENTS.md).

Status: initial repository scope only; no compiler, provider or production deployment support claimed.

## Repository interfaces

`src/` retains the existing JavaScript reference and contains a reserved Rust library; `cli/` is a compilable Rust scaffold that refuses deployment operations. `tests/` contains the existing reference tests (moved from `test/`); CLI scaffold tests live in `cli/tests/`. `mcp/`, `agent/`, `web/`, `proto/`, and `formal/` are reserved interface boundaries, not implementations. The root CLI descriptor uses the current packaging shape and is not release-qualified. The MCP descriptor is a draft inventory only. Existing reference commands and donor pins remain authoritative for preview experiments. No production apply capability is added.
