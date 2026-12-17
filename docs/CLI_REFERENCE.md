# Deploy CLI reference

The Rust scaffold accepts standalone `atto-deploy -h/--help` or `--version` as sole arguments; all other requests fail with exit 2, no action taken. Source: `cli/src/main.rs`, blob e96f9e3ada0f6acb350bb1215edbd2d666db5603.

Current [launcher](https://github.com/atto-lang/atto-cli) route: `atto deploy plan INPUT.json` or `atto deploy plan --live INPUT.json`. The former delegates advisory planning to the topology extension; the latter reads an exact target/candidate descriptor and requests current inventory via the read-only planning API. ATTO_TOPOLOGY_CLI selects the extension; live mode uses ATTO_CONTROL_URL and ATTO_CONTROL_TOKEN. Neither is an apply operation. See [topology planner #38](https://github.com/atto-lang/atto-deploy-stack.rs/pull/38).

Historical candidates: `atto workspace-plan --base-graph BASE.json --head-graph HEAD.json --changed-paths CHANGES.json` ([launcher #51](https://github.com/atto-lang/atto-cli/pull/51)); staged rollout planning, canary, stale-promotion refusal, abort/restart, rollback, recovery, queued-message accounting; dependency-aware rebuild/redeploy using actual deployed artifact inventory versus desired Git tree. No exact CLI spelling for the latter actions is ratified here. Zed-first candidate [#61](https://github.com/atto-lang/atto-cli/pull/61) and link profiles [#62](https://github.com/atto-lang/atto-cli/pull/62) require separate review. Explicit plan versus execution boundary; never implicitly apply.

Central recovery: [atto-cli-spec.md #6](https://github.com/atto-lang/atto-cli-spec.md/pull/6). Source inspection only; binaries and CI not executed in this pass. Do not infer release qualification or backend parity.
