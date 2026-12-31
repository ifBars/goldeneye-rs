# Third-party credits

The rewrite uses open-source dependencies. Their licenses apply to those
dependencies; the project's MIT license does not replace them.

Rust versions are pinned in Cargo.lock. Direct dependencies include nod, wgpu,
winit, cpal, jpeg-decoder, png, serde, clap, anyhow, sha2 and pollster. Cargo
downloads their code separately; it is not vendored in this repository.

The native executable on Windows also links SDL3, which the `sdl3` crate builds
from source (zlib License). SDL's bundled HIDAPI is used under its BSD-style
option. `cargo xtask notices` copies both texts from the downloaded
`sdl3-src` crate. SDL contains other permissively licensed components; review
them for the enabled subsystems before distributing binaries.

The networking transport crate, `ge-net-transport`, adds quinn, rustls, rcgen,
tokio and bytes, all MIT and/or Apache-2.0 (rustls also ISC). Its TLS provider
is ring, under Apache-2.0 and ISC. The native executable does not link this
crate yet; the generated notices list it because they cover the workspace.
`ge-net` itself has no dependencies.

`ge-phone` adds tungstenite and httparse (MIT and/or Apache-2.0), getrandom (MIT
and/or Apache-2.0) and qrcodegen (MIT). jpeg-encoder is (MIT or Apache-2.0) and
IJG: this software is based in part on the work of the Independent JPEG Group.
The native executable links them.

`cargo xtask notices` collects license and notice texts for the current Rust
build host into THIRD_PARTY_NOTICES.md. `cargo xtask package` regenerates and
includes that file with the executable. The generated document stays out of Git
to avoid duplicating the same license texts throughout source history. Review
the resolved dependency set again when distributing for another platform.
Review the target toolchain and system-runtime terms before distributing binaries.
Public CI publishes source-check reports, not executable packages.

Some published crates omit their workspace-root licenses. The unmodified copies
under [third-party/](../third-party/README.md) fill those gaps. That directory
contains license supplements, not vendored game or library implementations.

The optional dashboard test tools are pinned in tools/dashboard/bun.lock:

| Package | License |
| --- | --- |
| happy-dom | MIT |
| @types/node | MIT |
| @types/whatwg-mimetype | MIT |
| @types/ws | MIT |
| buffer-image-size | MIT |
| entities | BSD-2-Clause |
| undici-types | MIT |
| whatwg-mimetype | MIT |
| ws | MIT |

These packages are development dependencies. No node_modules contents are
committed or bundled into the native executable or generated dashboard.

Format research can refer to other projects, including vgmstream. A format
reference is not a license to copy its implementation; copied code would require
its own provenance and applicable notices.
