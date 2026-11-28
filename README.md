[![license](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue.svg)](#license)
[![release](https://img.shields.io/github/v/tag/Remade-With-Rust/freehold-design)](https://github.com/Remade-With-Rust/freehold-design/tags)
[![pure Rust](https://img.shields.io/badge/pure-Rust-b7410e.svg)](#release-status)
[![remade with rust](https://img.shields.io/badge/remade--with--rust-portfolio-orange.svg)](https://github.com/remade-with-rust)

### In The Wild
> [MATA Network](https://mata.network) ships Freehold Design as part of its default creative toolkit, providing sovereign resources in a distributed cloud.

Freehold tools run locally and keep files on the user's machine: no account and no upload. Freehold Design runs as a desktop app, and an agent can drive it over its CLI and its MCP server.

MATA builds Freehold into its tooling. **Download:** Windows and Apple silicon Mac builds, with SHA-256 checksums, are on [mata.network/freehold/#design](https://mata.network/freehold/#design) and on this repo's [Releases](https://github.com/Remade-With-Rust/freehold-design/releases) page.

# Freehold Design

## Print and page layout for brochures, books and brand guides.

Freehold Design lays out pages: master pages, type, and print-ready output. It is written in pure Rust. It saves `.free-design` and exports PDF/X (checked with `validate-pdf`) and HTML.

## On Remade With Rust crates

Round -2 moved Design's JPEG decoder. The gate linked the old and new picture code into one program and ran 2,522 JPEGs through every call, including 128 copied unchanged out of real PDFs and decks. **The trade-offs, and the move we held back, are below.**

| component | replaced | gated on | result | trade-off |
|---|---|---|---|---|
| `rusty_jpeg` 0.4.14 | rusty_jpeg 0.4.7 | 2,522 JPEGs; encoder on 1,990 pictures | nothing lost, no panic; every intact file identical in every call, including the 98 real pictures that decode; q90 encode PSNR mean +0.009 dB | **arithmetic-coded JPEGs stay refused**: rusty_jpeg reads them, but PDF export passes JPEGs through to krilla, which can't. Cut-short files are filled grey past the cut (up to 128-248 levels there). Worst encode -0.15 dB |

Held back: SVG raster on `rusty_svgtree`. PDF export draws SVG through krilla-svg, which takes only a usvg tree, so moving the screen alone would split screen from PDF. resvg and usvg stay until rusty_svgtree can feed a PDF exporter.

## Release status

- **Pre-alpha:** expect rough edges and keep copies of important files. Release builds are not code-signed yet, so Windows SmartScreen and macOS Gatekeeper warn on first launch.
- **Permissive licence:** MIT OR Apache-2.0.
- **Pure Rust:** the app, its CLI and every house crate in the table are written in Rust.
- **Signed releases:** every release is a signed `freehold-design-*` tag. This one is `freehold-design-v0.18.0-2`.
- **Built and tested:** `build-freehold -Test` on the tag's commit: 3,936 passed, 0 failed, 7 ignored.
- **Binary scan:** `scan-binary` found no third-party brand names or links in either program.
- **Supply chain:** **`cargo deny`'s advisory check fails on this release** on three advisories published after round -1: zip RUSTSEC-2026-0545 (AES entries; Design builds zip with `deflate` only) and RUSTSEC-2026-0548 (`ZipStreamReader`, which Design never calls), and chrono RUSTSEC-2026-0543 (unmaintained). The exceptions other Freehold tools carry are not yet added here. Bans, licences and sources: ok. `cargo audit` on round -1: 0 vulnerabilities, 6 allowed warnings.
- **Gated before it moved:** before each crate move, the old build and the new one ran side by side on the same files. Anything the new crate lost is in the table above, with the fallback that was kept or the reason none was.

## Drive it from an agent

Every Freehold CLI has the same shape:

```sh
freehold-design-cli commands [FILTER]            # every command, its id and its parameters
freehold-design-cli describe <command-id>        # one command's full parameter schema
freehold-design-cli run --in brochure.free-design --cmd '<command-id>={...}'
freehold-design-cli script steps.jsonl --in brochure.free-design --save brochure.free-design
freehold-design-cli mcp                          # MCP server on stdio, headless
```

Commands are the API: the menu items are thin wrappers over the same command ids. Read `commands` first rather than guessing ids. A headless session's work is lost when the process exits unless you save.

**MCP.** `freehold-design-cli mcp` serves Design's commands on stdio, headless by default. With `--connect` it is a client of the running app's control channel, which is off unless the app is started with `--control PORT` and needs a token. **Confine file access:** `--automation-read-root DIR` and `--automation-write-root DIR` limit every file the agent may read or write. Pass the project's asset folder, not the home folder. The server is named `freehold-design`, with resources `freehold-design://`.

## Build from a tag

Build from the latest `freehold-*` tag. Its `Cargo.toml` takes the craft-libs crates from folders beside it (the `[patch."https://github.com/storytold/craft-libs"]` section, and `[patch.crates-io]` for vendored crates): `../craft-libs` (tag `freehold-craft-libs-c5a1cbf-3`) and `../craft-libs-92d392c` (tag `freehold-craft-libs-92d392c-1`). Each is a tag of [freehold-craft-libs](https://github.com/Remade-With-Rust/freehold-craft-libs); check them out beside the tool before you build.

```sh
git clone https://github.com/Remade-With-Rust/freehold-design
git -C freehold-design checkout freehold-design-v0.18.0-2
git clone https://github.com/Remade-With-Rust/freehold-craft-libs craft-libs
git -C craft-libs checkout freehold-craft-libs-c5a1cbf-3
git clone https://github.com/Remade-With-Rust/freehold-craft-libs craft-libs-92d392c
git -C craft-libs-92d392c checkout freehold-craft-libs-92d392c-1
cd freehold-design
cargo build --release --locked
```

Official releases also set the optional `CRAFT_FONTS_DIR` build input to a craft-fonts checkout; NOTICE lists the fonts that embeds. LICENSE-MIT, LICENSE-APACHE and NOTICE are on the tag.

## The Remade With Rust ecosystem

<!-- ORG BOILERPLATE — keep identical across repos -->

**Remade With Rust** is an initiative by **[Mata Network](https://www.mata.network/)**
to rebuild essential C and C++ tools in Rust — for the memory safety, the
predictable performance, and the freedom of a permissive license. Each project
keeps the wire protocols and file formats people already use, in Rust code
you can depend on.

We build the core in the open, test it against real files, and open-source it
so the community can extend it. No copyleft. No surprises. Just the tools we rely on, made faster and
safer.

| Project | What it is |
|---|---|
| 🎬 **[remade_ffmpeg_rs](https://github.com/Remade-With-Rust/remade_ffmpeg_rs)** | **Our FFmpeg alternative.** Drop-in `ffmpeg` and `ffprobe` binaries — demux → decode → filter → encode → mux, rebuilt as composable Rust crates with **zero GPL/LGPL**. Apache-2.0. `rusty_h264` is its H.264 codec. |
| 🧠 **[FFAI](https://github.com/Remade-With-Rust/FFAI)** | **Our sister project: media *for* AI.** "The AI media toolkit, remade with rust." Embedded ASR + TTS (**Mercury**), OCR (**Carmenta**) and vision-language captioning (**Argus**) behind an ffmpeg-style, swap-by-name architecture — no Python, no CUDA. MIT OR Apache-2.0. |
| 🌐 **[Mata Network](https://www.mata.network/)** | **The home page.** *"Stop sacrificing your privacy for convenience."* Sovereign, self-hostable privacy infrastructure — wallet & identity, password manager, contact manager, and a browser extension that stops information leaking as you browse. Remade With Rust is its open-source arm. |

→ All projects: **[github.com/Remade-With-Rust](https://github.com/Remade-With-Rust)**

<!-- /ORG BOILERPLATE -->

## License

MIT OR Apache-2.0, at your option ([LICENSE-MIT](https://github.com/Remade-With-Rust/freehold-design/blob/freehold-design-v0.18.0-2/LICENSE-MIT), [LICENSE-APACHE](https://github.com/Remade-With-Rust/freehold-design/blob/freehold-design-v0.18.0-2/LICENSE-APACHE)).

Copyright notices for all code in this app, including code it builds on, are kept unchanged in the licence files and [NOTICE](https://github.com/Remade-With-Rust/freehold-design/blob/freehold-design-v0.18.0-2/NOTICE) on every release tag. Other projects' names and logos were removed from this build.

Third-party material bundled with the program is listed in [NOTICE](NOTICE), with the per-item list in ASSETS.md. The licence files are on the tag.

## About Mata Network

Freehold Design is part of the [remade-with-rust](https://github.com/remade-with-rust)
portfolio from [Mata Network](https://www.mata.network/): the default creative
toolkit for MATA's sovereign, distributed cloud.
