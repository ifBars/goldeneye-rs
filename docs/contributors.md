# Find the owner and the evidence

Read [project instructions](../AGENTS.md) and [architecture](architecture.md).
From the root, run `cargo test --locked -p NAME` with one package below.
Run Cargo commands serially under the project job limit. Tests live alongside
the owner in tests directories or tests.rs modules.

| Task | Package and source | Focused reading or test |
| --- | --- | --- |
| Bounded input and metadata | [ge-assets](../crates/ge-assets/src) | [Formats](asset-formats.md), test filter `disc::tests` |
| Pure rules and frontend | [ge-core](../crates/ge-core/src) | [Menu](main-menu.md), [frame scheduling](frame-scheduling.md) |
| Upload, rendering and readback | [ge-render](../crates/ge-render/src) | [Viewer](native-viewer.md), separate GPU checks |
| Session protocol | [ge-net](../crates/ge-net/src) | [Wire format](networking-wire-format.md), `--test protocol` |
| QUIC sockets and identity | [ge-net-transport](../crates/ge-net-transport/src) | [Network plan](networking-crate-plan.md), `--test loopback` |
| Controller page and LAN server | [ge-phone](../crates/ge-phone/src) | [Phone controllers](phone-controllers.md) |
| Native lifecycle and I/O | [goldeneye](../apps/goldeneye/src) | [Host input](host-input-lifecycle.md), [loading](mission-loading.md) |
| Receipts, reports and packaging | [xtask](../xtask/src) | [Developer commands](development.md), [dashboard tests](../tools/dashboard) |

Run `cargo xtask check` for the workspace gate. Run `cargo xtask report`
before dashboard tests. In tools/dashboard use `bun install --frozen-lockfile`
then `bun run test` with Node 24.

## Reading status

- Use [README status](../README.md#status) for the maintained overview.
  The old developer guide combined an animation preload stop with a later
  post-publication wait. Neither describes the README's later camera checkpoint.
  Keep detailed milestones in their topic notes and link here from guides.
- [Roadmap](../progress/roadmap.json) entries declare scope and plans.
  A prose edit or checked box cannot promote their evidence state.
- Check the refreshed dashboard for source freshness. A stale receipt
  describes its original revision only. Rerun its specific command before
  claiming a current pass. Report generation alone repeats no experiments.
- Authored tests cover their fixtures. A native observation covers the
  exercised path and inputs. Verified comparison additionally requires
  reference inputs, expected results, tolerances and a passing comparator.
