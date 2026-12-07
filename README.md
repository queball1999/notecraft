# NoteCraft

NoteCraft is a free, open-source note-taking app with the freeform canvas and ink of OneNote (2020-era look), stored in OneNote's own file format, so a NoteCraft notebook opens in OneNote and the other way round, with markdown as an import and export format. It is written in pure Rust with egui and wgpu, and it runs on Windows, macOS, and Linux.

NoteCraft is a related but independent project. It follows the patterns of the ArtCraft apps ([WordCraft](https://github.com/storytold/wordcraft), [DeckCraft](https://github.com/storytold/deckcraft), [GridCraft](https://github.com/storytold/gridcraft)) and uses their shared libraries (craft-libs) and CI workflows (craft-common-actions), but it is developed separately and is not an official ArtCraft app.

> Status: pre-alpha. NoteCraft opens, edits, and saves real notebooks, with ink, links, search, note tags, and OneNote import and export. Features that are not wired up yet show a "Coming Soon" badge. See [ROADMAP.md](ROADMAP.md) for where things stand, [CHANGELOG.md](CHANGELOG.md) for what each release holds, and the Unreleased section there for the v0.0.4 beta work (not released).

## What it does and will do

- A freeform canvas per page: place text, ink, images, and attachments anywhere, then pan and zoom.
- Pen, highlighter, eraser, shapes, and text boxes, with pressure-sensitive ink.
- Notebooks, section groups, sections, and pages, in the familiar OneNote layout.
- OneNote's own file format on disk (`.one` sections, `.onetoc2`, `.onepkg`), with markdown import and export: open a markdown notebook and it is converted (once asked, with a backup), and any notebook, section, or page can be saved as markdown.
- Page links (`[[Page Name]]`), search across notebooks, and OneNote's note tags with Find Tags.
- Four theme presets (2016, 2019, 2021, Microsoft 365), each in light and dark.
- Print, PDF, and HTML export; import of OneNote files (`.one`, `.onetoc2`, `.onepkg`) and saving or exporting in OneNote's format; recycle bin and page versions; and, later, handwriting recognition and recording.

Features that are not wired up yet show a "Coming Soon" badge in the app. The goal is OneNote parity first; extras OneNote does not have are listed in [docs/post-parity.md](docs/post-parity.md) for later.

## Notes are just files

A notebook is a folder with a `.onetoc2` table of contents. A section is a `.one` file, and section groups are subfolders. This is OneNote's own format, so you can sync the folder with any tool and open it in OneNote (maintainer decision, 2026-12-07; the switch of the default is PR 3.21 in [build_plan/05](build_plan/05-phase-3-polish-parity.md)). Markdown is the import and export format: a notebook of plain `.md` files, or `.notecraft` files (markdown with a canvas block), opens after a one-time conversion that keeps a backup, and any notebook, section, or page can be saved as markdown. See [docs/onenote-write.md](docs/onenote-write.md) for the native format and [docs/markdown.md](docs/markdown.md) for the markdown format.

```text
My Notebook/
|-- Open Notebook.onetoc2    <- table of contents
|-- Work.one                 <- a section: its pages, ink, pictures, files
|-- Reading list.one
`-- Projects/                <- section group
    |-- Alpha.one
    `-- Beta.one
```

## Building

Requires Rust 1.95 or newer.

```sh
cargo run -p notecraft          # desktop app
cargo run -p notecraft-cli -- --version
cargo xtask ci              # everything CI runs
```


## Installing

Release builds (Linux `.deb`, `.rpm`, AppImage, tarball, and Flatpak bundle; Windows; macOS) are on the [Releases](https://github.com/Queball1999/notecraft/releases) page. Steps per artifact, and a fix for Flatpak's "ldconfig failed, exit status 256", are in [docs/install.md](docs/install.md).

## Documentation

| Doc | What it covers |
|---|---|
| [SCRD.md](SCRD.md) | The full system spec |
| [ROADMAP.md](ROADMAP.md) | Stage summary and progress log |
| [AGENTS.md](AGENTS.md) | Binding rules for contributors and agents |
| [CONTRIBUTING.md](CONTRIBUTING.md) | How to set up, build, test, and send a PR |
| [docs/install.md](docs/install.md) | Installing release builds, Linux troubleshooting |
| [docs/](docs/) | Parity, format, architecture, automation, release docs |
| [build_plan/](build_plan/README.md) | Phase-by-phase execution plan |

## License

NoteCraft is dual-licensed under either of

- MIT license ([LICENSE-MIT](LICENSE-MIT))
- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE))

at your option. Unless you explicitly state otherwise, any contribution you submit for inclusion in NoteCraft, as defined in the Apache-2.0 license, is dual licensed as above, without any additional terms or conditions.

Microsoft, OneNote, Office, and Microsoft 365 are trademarks of the Microsoft group of companies. NoteCraft is an independent open-source project. It is not affiliated with, sponsored by, or endorsed by Microsoft Corporation. These names are used only to describe the workflow NoteCraft is compatible with. NoteCraft contains no Microsoft code, artwork, icons, fonts, or templates.
