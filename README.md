<div align="center">

# XML2Pr

**Convert FCP 7 XML (`.xml` / `xmeml`) and OpenTimelineIO (`.otio`) timelines from DaVinci Resolve — and other NLEs or rough-cut tools — directly into native Adobe Premiere Pro (`.prproj`) projects, offline without Premiere installed.**

**English** · [Türkçe](README.tr.md)

[![Platform](https://img.shields.io/badge/platform-macOS%20%7C%20Windows-19191b?style=flat-square)](#quick-start)
[![Rust](https://img.shields.io/badge/core-Rust-19191b?style=flat-square)](#architecture)
[![Tauri](https://img.shields.io/badge/desktop-Tauri%202-19191b?style=flat-square)](#architecture)
[![License: MIT](https://img.shields.io/badge/license-MIT-19191b?style=flat-square)](LICENSE)

<br />

<img src="docs/app-preview-v2.png" alt="XML2Pr desktop app preview — drop zone and miniature timeline" width="100%" />

</div>

---

## Why XML2Pr?

If you cut in **DaVinci Resolve** (or canceled your Adobe subscription) but occasionally need to deliver a ready-to-open `.prproj` timeline to a client or agency, Premiere normally forces you to keep a paid subscription just to run *File → Import XML → Save*.

**XML2Pr** eliminates that roundtrip:

- **100% offline & fast** — written in Rust; converts timelines in milliseconds with zero Adobe software installed.
- **Both FCP 7 XML (`.xml`) & OpenTimelineIO (`.otio`)** — auto-detects input format. With DaVinci Resolve `.otio` exports, even **Compound Clips** transfer cleanly into native Premiere **Nested Sequences** (which Resolve's FCP 7 XML strips to Media Offline).
- **Editorial fidelity beyond basic cuts** — transfers **Position, Scale, Rotation, Anchor Point & Opacity keyframes**, **Audio Volume keyframes**, **`Cmd+D` Constant Power audio crossfades**, **Speed Ramps (Time Remapping)**, and **Nested / Compound Clips**.
- **Batch conversion** — drop multiple `.xml` and `.otio` files together in the desktop app, or pass multiple files / folders straight to the `xml2pr` CLI.
- **Built on a clean, minimal `.prproj` schema** — generates a standard Premiere Pro project graph (`Version="46"`). Historically, newer Premiere Pro releases auto-upgrade older project files on open, though compatibility with future Adobe format changes cannot be guaranteed.
- **Frame-accurate tick math** — exact `254,016,000,000` ticks/second integer arithmetic across **23.976, 24, 25, 29.97 DF/NDF, 30, 50, 59.94 DF/NDF, and 60 fps**, plus **1080p, 4K UHD, and 9:16 vertical**.
- **Built-in Graph Integrity Validator** — verifies every `ObjectID`/`ObjectRef` and `ObjectUID`/`ObjectURef` link before compressing to `.prproj`, preventing corrupted project files.
- **Mac ↔ Windows path remapping** — rewrite media folder prefixes (e.g. `/Volumes/Client` → `D:\Client`) so your client's footage relinks cleanly.
- **Tiny native app** — ~11 MB Tauri 2 desktop app (English & Turkish UI) plus a standalone `xml2pr` CLI.

---

## Demo

<div align="center">
<img src="docs/xml2pr-batch-demo.gif" alt="XML2Pr batch conversion demo — drag .xml and .otio files together, convert to .prproj, reveal in Finder" width="700" />
</div>

---

## Tested Versions

Every release is verified against real DaVinci Resolve exports opened directly in Adobe Premiere Pro:

| Software | Tested Version | Platform | Result |
| :--- | :--- | :--- | :--- |
| **DaVinci Resolve** | `21.2.2` *(FCP 7 XML v5 & OpenTimelineIO `.otio` via File → Export → Timeline)* | macOS (Apple Silicon) | Verified |
| **Adobe Premiere Pro** | `Premiere Pro 2027` (`27.0.1`, build `27.0.1.7`, schema `Version="46"`) | macOS (Apple Silicon) | Verified — opens with zero warnings |

> [!NOTE]
> **Other NLEs & rough-cut tools:** Although XML2Pr is primarily built and verified against **DaVinci Resolve**, the engine reads standard **FCP 7 XML (`xmeml` v4 / v5)** and **OpenTimelineIO (`.otio`)** — meaning it also works with exports from tools like Descript, Gling, TimeBolt, Shotcut, Kdenlive, Vegas Pro, or Premiere Pro itself. If you hit an edge case from another tool, feel free to share an anonymized sample file via [Issues](../../issues).
>
> **Older Premiere Pro versions:** Older releases refuse higher project schema versions (`Version="46"`). You can experiment with `--schema-version` in the CLI, though older versions have not yet been verified. Reports from Windows and additional versions are very welcome.

---

## Real Conversion Examples

Both fixtures below live in `fixtures/resolve_xml/` so you can inspect and run them yourself right after cloning:

### 1. Multi-Track Rough Cut (`02_resolve_roughcut.xml`)
Exported directly from **DaVinci Resolve 21.2.2** (`1920×1080 @ 30 fps`):
- **Input:** 3 video tracks (`V1` linked cuts + Cross Dissolve with Resolve `-1` boundaries, `V2` & `V3` unlinked B-roll), 3 audio tracks (`A1` linked stereo, `A2` mono clip on stereo track, `A3` cut stereo music), 4 media assets.
- **Output:** `14.4 KB` `.prproj` · **238 validated Premiere objects** · converted in **~5 ms**.
- **Command:**
  ```bash
  xml2pr fixtures/resolve_xml/02_resolve_roughcut.xml -o roughcut.prproj
  ```

### 2. Multi-FPS & Multi-Aspect Suite (`probe_all_specs.xml`)
10 sequences in a single project testing every broadcast/web spec:
- **Frame rates:** `23.976`, `24`, `25`, `29.97 DF`, `29.97 NDF`, `30`, `50`, `59.94 DF`, `60 fps`
- **Aspect ratios:** `1920×1080` (HD), `3840×2160` (4K UHD @ 60 fps), `1080×1920` (9:16 Vertical)
- **Editorial features:** 3 Bins, linked stereo & mono tracks, Cross Dissolve, `-12 dB` audio level, `120%` Scale / `5°` Rotation / `75%` Opacity, `50%` constant speed, sequence & clip markers.
- **Output:** `27.4 KB` `.prproj` · **714 validated Premiere objects** · verified opening all 10 sequences cleanly in Premiere Pro 2027.
- **Command:**
  ```bash
  xml2pr fixtures/resolve_xml/probe_all_specs.xml -o all_specs.prproj
  ```

---

## Timeline Comparison (DaVinci Resolve → Premiere Pro)

| Source Timeline in DaVinci Resolve `21.2.2` | Converted `.prproj` in Adobe Premiere Pro `27.0.1` |
| :---: | :---: |
| <img src="docs/resolve-timeline.png" alt="Source rough cut timeline in DaVinci Resolve 21.2.2" width="100%" /> | <img src="docs/premiere-timeline.png" alt="Converted .prproj rough cut timeline opened in Adobe Premiere Pro 27.0.1" width="100%" /> |

---

## What Transfers (Honest Compatibility)

XML2Pr focuses on **editorial timelines and offline conform handoffs**. Unsupported proprietary effects are skipped safely and reported as warnings.

| Feature | Status | Notes |
| :--- | :---: | :--- |
| Multi-track video & audio (`V1..Vn`, `A1..An`) | Supported | Cuts, gaps, in/out points, disabled clips |
| Frame rates (23.976 – 60 fps, DF & NDF) | Supported | Exact integer tick conversion + Premiere timecode display codes |
| Resolutions (HD, 4K, 9:16 Vertical, custom) | Supported | Preserved from sequence format |
| Linked & unlinked audio/video clips | Supported | Preserves link groups in Premiere timeline |
| Stereo & mono audio channels | Supported | Handles Resolve single-track stereo and mono-on-stereo tracks |
| Audio clip levels (dB) & **Audio Volume keyframes** | Supported | Mapped accurately to Premiere's +15 dB headroom scale |
| **Audio Crossfades (`Cmd+D` Constant Power)** | Supported | Converts Resolve audio transitions to Premiere Constant Power |
| Video Cross Dissolve transitions | Supported | Handles Resolve's `-1` transition cut boundaries cleanly |
| **Position, Scale, Rotation, Anchor Point & Opacity keyframes** | Supported | Static values and keyframed animations (`.xml` and Resolve `.otio`) |
| Constant speed, reverse & **Speed Ramps (Time Remapping)** | Supported | Maps Resolve Retime speed points to native Premiere Time Remapping |
| **Nested / Compound Clips** | Supported | Native Premiere Nested Sequences via Resolve `.otio` (`Stack.1`) & FCP 7 XML `<sequence>`* |
| **OpenTimelineIO (`.otio`)** | Supported | Auto-detected alongside `.xml`; preserves Resolve Compound Clips, keyframes & speed ramps |
| **Batch conversion** | Supported | Multi-file drag & drop queue in Desktop UI; multiple files or folders in CLI |
| Sequence & clip markers, Bins | Supported | Preserves bin hierarchy and `DVAMarker` comments |
| Color grading (LUTs / Color nodes) | Not supported | Not exported by Resolve XML / OTIO |
| Fusion comps, Text+, Titles, Adjustment clips | Not supported | Flatten/render before handoff if needed |
| Bezier easing handles & Optical Flow | Partial | Linear keyframe positions transfer; easing curves use Premiere defaults |
| 3rd-party video/audio plugins | Not supported | Skipped with conversion warnings |

*\*Note on Resolve Compound Clips:* DaVinci Resolve's FCP 7 `.xml` exporter omits Compound Clip contents (leaving an empty `<pathurl>`). Export your timeline as **OpenTimelineIO (`.otio`)** from Resolve to convert Compound Clips into fully editable Premiere Pro Nested Sequences.

---

## Quick Start

### 1. Export from DaVinci Resolve
You do **not** need to render from the Deliver page.
1. Open your timeline in DaVinci Resolve.
2. Go to **File → Export → Timeline…** (`Shift + Cmd + O` on macOS / `Shift + Ctrl + O` on Windows).
3. Choose **FCP 7 XML Files (`.xml`)** or **OpenTimelineIO (`.otio`)** *(recommended if your timeline contains Compound Clips)* and save.

### 2. Convert with XML2Pr Desktop App
1. Download **XML2Pr** for macOS (`.dmg`) or Windows (`.exe` / `.msi`) from [Releases](../../releases).
2. Drop **one** `.xml` / `.otio` file for a proportional miniature timeline preview — or drop **multiple `.xml` and `.otio` files together** to batch-convert them in one click.
3. *(Optional)* Click the settings icon in the top-right to switch language (**English / Türkçe**) or configure **Mac ↔ Windows** media path remapping.
4. Click **Create `.prproj`** (or **Convert N files**) and **Show in Folder**.

### 3. Convert with the CLI (`xml2pr`)
```bash
# Single file conversion (.xml or .otio — outputs next to input)
xml2pr timeline.xml
xml2pr timeline.otio

# Custom output path
xml2pr timeline.otio -o delivery/rough_cut.prproj

# Batch convert multiple files or an entire folder into an output directory
xml2pr roughcut.xml nested_ramp.otio -o delivery/
xml2pr ./exports_folder -o ./premiere_projects

# Mac -> Windows media path remapping (repeatable)
xml2pr timeline.otio -o delivery/rough_cut.prproj \
  --map-path "/Volumes/ClientDrive=D:\\ClientDrive"

# Inspect timeline metadata as JSON without writing a file
xml2pr timeline.otio --inspect --json
```

---

## Architecture

```text
FCP 7 XML (.xml)  ──▶  fcp7_parser.rs   ┐
                                        ├──▶  Canonical IR  ──▶  prproj_writer.rs  ──▶  validator.rs  ──▶  GZip → .prproj
OpenTimelineIO (.otio) ─▶ otio_parser.rs ┘
```

- **`fcp7_parser.rs`** — Parses `xmeml` v4/v5, resolves `-1` transition cuts, keyframes, nested `<sequence>` clips, and `timeremap` speed ramps.
- **`otio_parser.rs`** — Parses `.otio` timelines including Resolve `Stack.1` Compound Clips, `TimeEffect.1` speed ramps, Transform/Opacity/Volume keyframes, audio crossfades, link groups, and markers.
- **`prproj_writer.rs`** — Topologically orders nested sequences and builds the Premiere XML object graph with exact `254,016,000,000` ticks/sec math.
- **`validator.rs`** — Verifies XML well-formedness and every `ObjectRef` / `ObjectURef` target before GZip compression.

### Repository Layout
```text
├── crates/
│   ├── prproj-core/    # Zero-UI Rust engine (FCP7 & OTIO parsers, IR, .prproj emitter, validator)
│   └── cli/            # Standalone `xml2pr` command-line binary (single & batch)
├── app/                # Tauri 2 + TypeScript desktop app (EN / TR, single preview & batch queue)
├── docs/               # README preview assets & batch demo GIF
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

XML2Pr was originally built to solve my own editing workflow. I'm sharing it publicly in case it helps other editors facing the same problem. Contributions, bug reports and sample XML / OTIO files are welcome.

Especially helpful: FCP 7 XML / OTIO edge cases from different NLEs, compatibility reports on Windows or older Premiere Pro versions, Bezier keyframe easing, and FCPXML support. See [CONTRIBUTING.md](CONTRIBUTING.md).

## License

[MIT](LICENSE)
