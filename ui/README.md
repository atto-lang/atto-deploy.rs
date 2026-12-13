# Atto Deploy Console (Flutter prototype)

Cross-platform desktop and web presentation layer for the existing advisory classifier in ../src/plan.mjs. Paste its JSON output; no network or provider call, credentials, production action or simulated live monitoring. Deployment and rollback buttons are deliberately disabled. No alternate deployment engine. User selection, authenticated inventory and explicit operator authorization must be enforced by the future deployment core, not the UI.

## Run locally

Install Flutter stable and platform prerequisites. From ui, generate platform runners for this source-only package (review generated changes):

    flutter create --platforms=linux,macos,windows,web --project-name atto_deploy_console .
    flutter pub get
    flutter test
    flutter run -d chrome

Use the appropriate desktop target on its native OS. Runners and lockfile still need review/commit and packaging qualification.

## Roadmap

1. Consume versioned planner receipts (including exact Git tree and artifact inventory identities), never infer build impacts from component names.
2. Read-only monitoring through authenticated typed backend: environments, actual artifact inventory, health, event timestamps, rollout stages, dependency topology, logs and explicit stale/unknown states.
3. Deployment selection and confirmation: compare desired vs actual, preview complete plan, bind exact environment/artifact/plan digest, check authorization and approval in deployment service, reject stale plans, use idempotent requests and audited results. No deployment triggered by opening a view. Separate plan/apply; never authorize production action based on GUI or AI output.
4. Rollout monitoring and operator-controlled rollback only when backend supports it, migration compatibility and policy gates verified. No provider credentials in browser storage or Flutter source.
5. Desktop/web CI, widget tests and sandbox environment integration. Current UI is an offline preview, not an operational deployment system.

Existing CLI remains agent-first, using the same planner and future service contracts. Native Atto developer workstation is separate; link deployment context using immutable build identity. Organization governance: https://github.com/atto-lang/.github/blob/main/AGENTS.md
