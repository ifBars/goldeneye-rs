# Choosing inspection tools

Start with the locked reader and authored tests. Only nod is part of the
build. The other rows describe optional upstream capabilities based on
source and documentation review. No cross-tool image comparison was run.

| Project and reviewed source | License | Requirements and useful scope |
| --- | --- | --- |
| [nod 1.4.4](https://docs.rs/crate/nod/1.4.4) | MIT OR Apache-2.0 | Already pinned by Cargo. [Disc wrapper](../crates/ge-assets/src/disc.rs) owns component, directory and read checks. No separate CLI needed. |
| [DolphinTool c0e9ed3](https://github.com/dolphin-emu/dolphin/tree/c0e9ed325a686c258f027355a357ca069d0a6229/Source/Core/DolphinTool) | GPL-2.0-or-later (ToolMain.cpp) | A Dolphin distribution including the CLI, or a separate native build. Use the header command for container information. It cannot validate our nested directory checks. |
| [WiiKit a60fb59](https://github.com/vs-sr-dev/wiikit/tree/a60fb598e1e1482be8e674187b088bc5a81cd4f4) | MIT | Python with the package on its import path and upstream format dependencies. The disc module's info mode supports ISO, WBFS, RVZ and WIA. Useful for a second view of disc metadata. |
| [Eurochef 71dca6b](https://github.com/eurotools/eurochef/tree/71dca6b7b6f673e7c3027d7f88579b8b7d6c3f61) | MIT | Separate Rust workspace for EngineX format research on authored sample files. Unnecessary for container headers. |
| [eurochef-GE eee5cef](https://github.com/Coockie1173/eurochef-GE/tree/eee5cef6ef17e156e116888ef6a4dc4d6e87fe45) | MIT | Separate game-specific project. No installation needed. Keep its code, data and outputs outside this workflow. |

Verify nod with `cargo tree --locked -p nod`. For optional tools record the
distribution version and package source or run `git rev-parse HEAD` in the
separate checkout. Check local help (`DolphinTool header --help` or
`python -m wiikit.disc --help`) before relying on flags. Record the actual
revision even if it differs from the table. No automatic installation.

Use only an independently authored or explicitly freely licensed test
image with known metadata. Record its provenance, compare common fields
such as container type and logical size against the fixture manifest,
and distinguish logical size from compressed file size. Mark unavailable
fields as unknown. Agreement says nothing about payload parsing or gameplay.
Keep to metadata. Skip extraction, executable analysis and game-specific
imports. Tool licenses do not confer rights to inputs. Follow the
[asset and licensing rules](legal.md) for all contributions.
