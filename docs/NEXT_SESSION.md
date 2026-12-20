# Development handoff

Start with README.md and docs/BENCHMARKS.md. The original specification remains in Ember Engineering. The historical drafts are superseded by src/main.rs and .github/workflows/check.yml. Check git status and fetch main before editing. Use the four checks in CONTRIBUTING.md.

M1 is fixture tested. Read-only system-location discovery, SuperTuxKart help parsing, explicit trusted probes, conservative dry-run planning, manual trial scheduling and series reports are implemented. The offline labs include matched stills and temporal RGB residuals. They are deliberately narrow. See ROADMAP.md and docs/KNOWN_ISSUES.md for unmet gates.

Next, verify the installed SuperTuxKart build and PresentMon console in an isolated environment. Neither was found on PATH or in checked standard locations. Confirm help and version behavior before using any candidate. Verify the Black Forest replay and camera, collect stock and native-low controls, then run A/A before one setting trial. Record failures and stop on unexpected writes. Do not infer performance from synthetic data, asset counts or this development GPU. Keep private files out of commits. No redistribution license has been chosen.
