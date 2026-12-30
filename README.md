<div align="center">

# XML2Pr

**Convert DaVinci Resolve FCP 7 XML timelines directly into native Adobe Premiere Pro (`.prproj`) projects — offline, without Premiere installed.**

**English** · [Türkçe](README.tr.md)

[![Platform](https://img.shields.io/badge/platform-macOS%20%7C%20Windows-19191b?style=flat-square)](#quick-start)
[![Rust](https://img.shields.io/badge/core-Rust-19191b?style=flat-square)](#architecture)
[![Tauri](https://img.shields.io/badge/desktop-Tauri%202-19191b?style=flat-square)](#architecture)
[![License: MIT](https://img.shields.io/badge/license-MIT-19191b?style=flat-square)](LICENSE)

<br />

<img src="docs/preview.png" alt="XML2Pr desktop app preview — drop zone and miniature timeline" width="100%" />

</div>

---

## Why XML2Pr?

If you cut in **DaVinci Resolve Free** (or canceled your Adobe subscription) but occasionally need to deliver a ready-to-open `.prproj` rough cut to a client or agency, Premiere normally forces you to keep a paid subscription just to run *File → Import XML → Save*.

**XML2Pr** eliminates that roundtrip:

- **100% offline & fast** — written in Rust; converts timelines in milliseconds with zero Adobe software installed.
- **Forward-compatible** — generates clean, valid Premiere Pro project graphs that future versions of Premiere Pro automatically upgrade on open.
- **Frame-accurate tick math** — exact `254,016,000,000` ticks/second integer arithmetic across **23.976, 24, 25, 29.97 DF/NDF, 30, 50, 59.94 DF/NDF, and 60 fps**, plus **1080p, 4K UHD, and 9:16 vertical**.
- **Built-in Graph Integrity Validator** — verifies every `ObjectID`/`ObjectRef` and `ObjectUID`/`ObjectURef` link before compressing to `.prproj`, preventing corrupted project files.
- **Mac ↔ Windows path remapping** — rewrite media folder prefixes (e.g. `/Volumes/Client` → `D:\Client`) so your client's footage relinks cleanly.
- **Tiny native app** — ~11 MB Tauri 2 desktop app (English & Turkish UI) plus a standalone `xml2pr` CLI.

---

## What Transfers (Honest Compatibility)

XML2Pr is built for **rough cuts and clean offline conform handoffs**. DaVinci Resolve's FCP 7 XML export intentionally omits proprietary effects, so XML2Pr focuses on getting the editorial structure 100% right and warning you about anything unsupported.

| Feature | Status | Notes |
| :--- | :---: | :--- |
| Multi-track video & audio (`V1..Vn`, `A1..An`) | Supported | Cuts, gaps, in/out points, disabled clips |
| Frame rates (23.976 – 60 fps, DF & NDF) | Supported | Exact integer tick conversion + Premiere timecode display codes |
| Resolutions (HD, 4K, 9:16 Vertical, custom) | Supported | Preserved from sequence format |
| Linked & unlinked audio/video clips | Supported | Preserves link groups in Premiere timeline |
| Stereo & mono audio channels | Supported | Handles Resolve single-track stereo and mono-on-stereo tracks |
| Audio clip levels (dB) | Supported | Mapped accurately to Premiere's +15 dB headroom scale |
| Cross Dissolve transitions | Supported | Handles Resolve's `-1` transition cut boundaries cleanly |
| Basic Motion & Opacity (static) | Supported | Scale, Position, Rotation, Anchor Point, Opacity |
| Constant speed & reverse | Supported | e.g. 50%, 200%, reversed clips |
| Sequence & clip markers, Bins | Supported | Preserves bin hierarchy and `DVAMarker` comments |
| Color grading (LUTs / Color nodes) | Not supported | Not exported by Resolve FCP 7 XML |
| Fusion comps, Text+, Titles, Adjustment clips | Not supported | Flatten/render before handoff if needed |
| Speed ramps / Optical Flow / Keyframe curves | Not supported | Constant values only for now |
| Compound / Nested clips & 3rd-party plugins | Not supported | Decompose in place before export |

---

## Quick Start

### 1. Export XML from DaVinci Resolve
You do **not** need to render from the Deliver page.
1. Open your timeline in DaVinci Resolve.
2. Go to **File → Export → Timeline…** (`Shift + Cmd + O` on macOS / `Shift + Ctrl + O` on Windows).
3. Choose **FCP 7 XML Files (`.xml`)** and save.

### 2. Convert with XML2Pr Desktop App
1. Open **XML2Pr** (macOS `.dmg` / `.app` or Windows `.exe` / `.msi` from [Releases](../../releases)).
2. Drop your `.xml` file onto the window — XML2Pr immediately displays a proportional miniature timeline preview of your tracks and cuts.
3. *(Optional)* Click the settings icon in the top-right to switch language (**English / Türkçe**) or configure **Mac ↔ Windows** media path remapping.
4. Click **Create `.prproj`** and **Show in Folder**.

### 3. Convert with the CLI (`xml2pr`)
```bash
# Basic conversion (outputs timeline.prproj next to timeline.xml)
xml2pr timeline.xml

# Custom output path
xml2pr timeline.xml -o delivery/rough_cut.prproj

# Mac -> Windows media path remapping (repeatable)
xml2pr timeline.xml -o delivery/rough_cut.prproj \
  --map-path "/Volumes/ClientDrive=D:\\ClientDrive"

# Inspect timeline metadata as JSON without writing a file
xml2pr timeline.xml --inspect --json
```

---

## Architecture

```text
Resolve FCP 7 XML (.xml)
        │
        ▼
  fcp7_parser.rs        Parses xmeml v4/v5, resolves -1 transition cuts, links & tracks
        │
        ▼
   Canonical IR         Format-agnostic timeline model (ready for future FCPXML / OTIO)
        │
        ▼
  prproj_writer.rs      Builds Premiere XML object graph with exact 254,016,000,000 ticks/sec
        │
        ▼
   validator.rs         Verifies XML well-formedness & every ObjectRef / ObjectURef target
        │
        ▼
   GZip → .prproj       Standard Premiere Pro project file
```

### Repository Layout
```text
├── crates/
│   ├── prproj-core/    # Zero-UI Rust engine (parser, IR, .prproj emitter, validator)
│   └── cli/            # Standalone `xml2pr` command-line binary
├── app/                # Tauri 2 + TypeScript desktop app (EN / TR)
├── fixtures/           # Sanitized FCP 7 XML test fixtures
└── .github/workflows/  # CI & automated macOS / Windows release builds
```

---

## Build From Source

### Prerequisites
- [Rust](https://rustup.rs/) (stable)
- [Node.js](https://nodejs.org/) 20+ (only needed for the Tauri desktop app)

### Run Tests & Build CLI
```bash
cargo test --workspace
cargo build --release -p xml2pr
# Binary: target/release/xml2pr
```

### Build Desktop App (macOS / Windows)
```bash
cd app
npm install
npx tauri build
```

---

## Contributing

Contributions are welcome — especially sample FCP 7 XML edge cases from different DaVinci Resolve versions, keyframe support, or additional input parsers (FCPXML / OTIO). See [CONTRIBUTING.md](CONTRIBUTING.md).

## License

[MIT](LICENSE)
