# Working in this project

Open the repository folder in your editor. Read `AGENTS.md`, the current
[architecture](architecture.md), and `progress/roadmap.json` before implementation.
Run `cargo xtask report` to create the offline dashboard at `progress/index.html`.
The generated `progress/latest.json` contains the same state for tools. These
files are local output and are not committed.

| Work | Command | Evidence |
| --- | --- | --- |
| Normal change | `cargo xtask check` | Format, Clippy, authored tests, native release build |
| One workspace package | `cargo xtask check-fast -p ge-net` | Local iteration only (see below) |
| Fast authored tests | `cargo test --workspace --locked` | No game image or graphics adapter required |
| Coverage | `cargo xtask coverage` | Production LLVM line/function totals and local HTML; 50% line floor |
| Refresh progress | `cargo xtask report` | Current source freshness, declared scope, observed history |
| Asset compatibility | `cargo xtask smoke <disc>` | Disc/index intake only |
| Resource compatibility | `cargo xtask resources <disc>` | Bounded EDB, texture, graph and collision-input audit |
| Navigation changes | `cargo xtask navigation <disc>` / `cargo xtask paths <disc>` | Sampled geometric/runtime diagnostics |
| Rendering changes | `cargo xtask render <disc>` / `cargo xtask viewer <disc>` | Explicit GPU and hidden-window checks |
| Frontend changes | `cargo xtask menu <disc>` / `cargo xtask startup <disc>` | Native menu, startup media/audio, mesh GPU fixtures, source-title loop and outro checks |
| Campaign planning | `cargo xtask gaps <disc>` | Trigger kinds and script opcodes each campaign level uses that the build has no rule for |
| Networking changes | `cargo test --locked -p ge-net -p ge-net-transport` | Synthetic sessions over a seeded link simulator and loopback QUIC; no game image, no public host |
| Distribution | `cargo xtask package` | Asset-free native file allowlist and checksums |

Windows builds compile SDL3 from source for the [gamepad backend](gamepad-backend.md).
They need CMake and the MSVC C toolchain; that page covers the `CMAKE` and
`CMAKE_GENERATOR` settings.

Run Cargo tasks serially. They share build output and coverage profiles. Each
recorded gate regenerates the dashboard. A source/configuration change marks old
receipts stale; the displayed prior result is useful history, not a current pass.
Local evidence and original game data stay under ignored `local/` or as ignored
user-owned images. CI runs synthetic checks without uploading those files.

For dashboard development only, install Bun and Node 24. First run
`cargo xtask report` from the repository root, then run from
`tools/dashboard`:

```powershell
bun install --frozen-lockfile
bun run test
```

Tests use authored scenarios and the generated report. They work on a fresh
checkout without private receipts. Regenerate with `cargo xtask report` after
editing the template. DOM tests check interactions and data, not rendered layout;
browser visual/input inspection remains separate and requires user approval for
computer control. The normal Rust build and offline HTML have no JS dependency.

To view progress from a phone on the same Wi-Fi, serve only the generated
`progress` directory from the repository root:

```powershell
python tools/dashboard/serve.py --bind <computer-LAN-IP> --port 8080
```

Open `http://<computer-LAN-IP>:8080/` on the phone. Keep the terminal running;
Ctrl+C stops the server. Every page request regenerates the report and checks
reference freshness. A refresh error cannot serve the previous verified count.
The server root contains public summaries rather than the image, private evidence
or coverage source listings. This serves the dashboard only; it does not run the
game. The computer and phone must be able to reach one another on the local network.

New Game currently stops at **Preparing player**, within animation preload.
The pose and outer component helpers return, and the initializer builds the
shared transform caches for the actual first- and third-person skeletons. Their
matrix payloads remain unwritten. Preload now performs its narrow cache writes
and creates a distinct temporary animator and skeleton. The same wrapper's
checked fresh-base publication proves its first script body is NULL; its factory
and zero-time callback return. Its nonempty evaluation visits the real node,
releases the shared scratch scope and returns from the bind without sampling a
pose. The caller then writes its parameter, captures the unknown process scalar
and stores a deferred phase expression. Its separate second evaluation returns
through the same MAX guard and releases its scope. Preload now copies current
bone locals, destroys those temporaries and commits their entries before
continuing. Two resident scripts sample real frames and commit to their own
temporary skeletons. The native checkpoint completes all 168 calls and 34
temporary entries, clears the shared flag and returns. The initializer suffix
then runs through its typed game-slot binding, state-cache reset and default
stores, geo-file releases and random selections, and returns. The constructor
then applies the StartPoint pose, zone and name, and publishes the player to
the local user. It waits at the post-publication virtual. Live leases remain subject to cancellation and shutdown cleanup. See
[animation preload](animation-preload.md). Earlier action and helper receipts stay
immutable as later operations change the live owners. See
[player pose setup](player-pose-setup.md) for the current source order and limits.
Keep player and camera readiness false until their real completion paths return.

VS Code's **Run Task** menu exposes these routine commands; Rust Analyzer and
TOML extension recommendations are included. Generated/private directories are
excluded from editor search and watching. Avoid parallel task launches.

Choose one acceptance criterion or observed defect, write a focused authored
fixture, implement within its owning crate, and record the relevant checks.
Report build success, test success, asset compatibility and reference parity
separately. Do not mark an entire criterion implemented because one helper works.
Keep source readers in `ge-assets`, pure membership/animator rules in their
`ge-core/mission` subtrees, and source/runtime lifetime binding in
`apps/goldeneye/src/game/world`. See [world initialization](world-initialization.md).
The acceptance inventory can grow, so its denominator and declared implementation
percentage may change. [Frontend reference comparisons](reference-parity.md)
verify only their declared visual cases. They do not promote broad roadmap
criteria or measure whole-game completion.

## Scoped validation

Set the job limit as above and run one command at a time. For example,
`cargo xtask check-fast -p xtask` checks one exact workspace package name
against locked Cargo metadata, runs locked all-target Clippy with dependency
linting disabled and warnings denied, then runs that package's locked default
test suite (including applicable integration and doc tests). Dependencies may
still build. A failed step stops the command.

This skips workspace formatting, other packages' checks, native release
packaging/build verification, coverage, image checks and reference comparison.
It writes no receipt. Keep running `cargo xtask check` for full validation
and retain both host CI jobs.
