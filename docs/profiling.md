# Profiling envelope decode

Use a clean commit. From the repository root set CARGO_BUILD_JOBS to the
[project limit](../AGENTS.md) and run commands serially, with coverage and
other builds stopped. Record `rustc -Vv`, CPU, OS and power mode alongside
each local run.

```sh
cargo run --locked --profile profiling -p ge-net --example envelope_bench
```

The separate optimized profile keeps debug symbols. The example encodes
one authored 270-byte packet before timing. It measures borrowed envelope
decoding only, excluding payload interpretation, allocation of the packet,
file writes, sockets and session work. Three warmup batches precede ten
timed batches of one million operations. The decoder borrows its input,
so the harness does not count allocations. Each invocation appends ten
JSON lines to ignored `local/envelope.jsonl` with HEAD and per-batch timings.

Compare median throughput and spread across repeated clean runs on the
same idle host, compiler, profile and input. Alternate baseline and candidate.
Keep profiler runs separate from timing samples. On Linux use
`perf record -g --call-graph dwarf -o local/perf.data -- target/profiling/examples/envelope_bench`
then `perf report -i local/perf.data`. On Windows use Visual Studio Performance
Profiler CPU Usage with the built example executable, matching PDB and
repository root as working directory. Save traces under local/.
Treat samples as performance observations only. No CI threshold, receipt,
compatibility or reference comparison follows from them.
