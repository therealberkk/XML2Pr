<div align="center">

# XML2Pr

**Convert FCP 7 XML (`.xml` / `xmeml`), OpenTimelineIO (`.otio`), and Final Cut Pro X XML (`.fcpxml`) timelines — plus `.srt` subtitles — directly into native Adobe Premiere Pro (`.prproj`) projects, offline without Premiere installed.**

**English** · [Türkçe](README.tr.md)

[![Platform](https://img.shields.io/badge/platform-macOS%20%7C%20Windows-19191b?style=flat-square)](#quick-start)
[![Rust](https://img.shields.io/badge/core-Rust-19191b?style=flat-square)](#architecture)
[![Tauri](https://img.shields.io/badge/desktop-Tauri%202-19191b?style=flat-square)](#architecture)
[![License: AGPL v3](https://img.shields.io/badge/license-AGPL--3.0-19191b?style=flat-square)](LICENSE)

<br />

<img src="docs/app-preview-v3.png" alt="XML2Pr desktop app preview — drop zone and miniature timeline" width="100%" />

</div>

---

## Why XML2Pr?

If you cut in **DaVinci Resolve** or **Final Cut Pro** (or canceled your Adobe subscription) but occasionally need to deliver a ready-to-open `.prproj` timeline to a client or agency, Premiere normally forces you to keep a paid subscription just to run *File → Import XML → Save*.

**XML2Pr** eliminates that roundtrip:

- **100% offline & fast** — written in Rust; converts timelines in milliseconds with zero Adobe software installed.
- **Universal timeline inputs (`.xml`, `.otio`, `.fcpxml`) + `.srt` captions** — auto-detects FCP 7 XML, OpenTimelineIO, and Final Cut Pro X XML. With DaVinci Resolve `.otio` or `.fcpxml`, even **Compound Clips** transfer cleanly into native Premiere **Nested Sequences** (which Resolve's FCP 7 XML strips to Media Offline). Sibling `.srt` files automatically convert into a native Premiere **Captions track**.
- **Deep editorial fidelity** — transfers **Position, Scale, Rotation, Anchor Point & Opacity keyframes** (with **Bezier Easy Ease** curves), **Crop**, **Blend Modes** (`Screen`, `Multiply`, `Overlay`, `Add`…), **Horizontal/Vertical Flip**, **Audio Volume keyframes & Pan**, **`Cmd+D` Constant Power audio crossfades**, **Speed Ramps (Time Remapping)**, **Freeze Frames**, **Adjustment Layers**, **Clip Label Colors**, and **Nested / Compound Clips**.
- **Batch conversion & offline media check** — drop multiple `.xml`, `.otio`, and `.fcpxml` files together in the desktop app, or pass multiple files / folders to the `xml2pr` CLI; flags missing media files before handoff.
- **Built on a clean, minimal `.prproj` schema** — generates a standard Premiere Pro project graph (`Version="46"`). Historically, newer Premiere Pro releases auto-upgrade older project files on open, though compatibility with future Adobe format changes cannot be guaranteed.
- **Frame-accurate tick math** — exact `254,016,000,000` ticks/second integer arithmetic across **23.976, 24, 25, 29.97 DF/NDF, 30, 50, 59.94 DF/NDF, and 60 fps**, plus **1080p, 4K UHD, and 9:16 vertical**.
- **Built-in Graph Integrity Validator** — verifies every `ObjectID`/`ObjectRef` and `ObjectUID`/`ObjectURef` link before compressing to `.prproj`, preventing corrupted project files.
- **Mac ↔ Windows path remapping** — rewrite media folder prefixes (e.g. `/Volumes/Client` → `D:\Client`) so your client's footage relinks cleanly.
- **Tiny native app** — ~11 MB Tauri 2 desktop app (English & Turkish UI) plus a standalone `xml2pr` CLI.

---

## Demo

<div align="center">
<img src="docs/xml2pr-batch-demo-v3.gif" alt="XML2Pr batch conversion demo — drag .xml, .otio and .fcpxml files together, convert to .prproj, reveal in Finder" width="700" />
</div>

---

## Tested Versions

Every release is verified against real DaVinci Resolve exports opened directly in Adobe Premiere Pro:

| Software | Tested Version | Platform | Result |
| :--- | :--- | :--- | :--- |
| **DaVinci Resolve** | `21.2.2` *(FCP 7 XML v5 & OpenTimelineIO `.otio` via File → Export → Timeline)* | macOS (Apple Silicon) | Verified |
| **Adobe Premiere Pro** | `Premiere Pro 2027` (`27.0.1`, build `27.0.1.7`, schema `Version="46"`) | macOS (Apple Silicon) | Verified — opens with zero warnings |

> [!NOTE]
> **Other NLEs & rough-cut tools:** Although XML2Pr is primarily built and verified against **DaVinci Resolve**, the engine reads standard **FCP 7 XML (`xmeml` v4 / v5)**, **OpenTimelineIO (`.otio`)**, and **Final Cut Pro X XML (`.fcpxml` v1.8–v1.11)** — meaning it also works with exports from Final Cut Pro, CapCut, Descript, Gling, TimeBolt, Shotcut, Kdenlive, Vegas Pro, or Premiere Pro itself. If you hit an edge case from another tool, feel free to share an anonymized sample file via [Issues](../../issues).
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

XML2Pr focuses on **editorial timelines and offline conform handoffs**. Unsupported proprietary effects (like Fairlight Reverb/EQ, Color LUTs, or Fusion comps) are skipped safely and reported as warnings.

| Feature | Status | Notes |
| :--- | :---: | :--- |
| Multi-track video & audio (`V1..Vn`, `A1..An`) | Supported | Cuts, gaps, in/out points, disabled clips, track lock/mute |
| Frame rates (23.976 – 60 fps, DF & NDF) | Supported | Exact integer tick conversion + Premiere timecode display codes |
| Resolutions (HD, 4K, 9:16 Vertical, custom) | Supported | Preserved from sequence format |
| Linked & unlinked audio/video clips | Supported | Preserves link groups in Premiere timeline |
| Stereo & mono audio channels | Supported | Handles Resolve single-track stereo and mono-on-stereo tracks |
| Audio clip levels (dB), **Volume keyframes** & **Pan** | Supported | Mapped accurately to Premiere's +15 dB headroom & stereo balance |
| **Audio Crossfades (`Cmd+D` Constant Power)** | Supported | Converts Resolve audio transitions to Premiere Constant Power |
| Video Cross Dissolve transitions | Supported | Handles Resolve's `-1` transition cut boundaries cleanly |
| **Position, Scale, Rotation, Anchor Point & Opacity keyframes** | Supported | Static & animated keyframes + **Bezier Easy Ease** curves |
| **Crop, Blend Modes & Horizontal/Vertical Flip** | Supported | `AE.ADBE AECrop`, Screen/Multiply/Overlay/Add…, H/V Flip |
| **Speed Ramps (Time Remapping)**, constant speed, reverse & **Freeze Frame** | Supported | Maps Resolve Retime curves & Freeze Frame to native Premiere Time Remapping |
| **Nested / Compound Clips** | Supported | Native Premiere Nested Sequences via `.otio` (`Stack.1`), `.fcpxml` (`<ref-clip>`) & FCP 7 XML `<sequence>`* |
| **Adjustment Clips → Premiere Adjustment Layers** | Supported | Synthetic Premiere Adjustment Layer placed at exact timeline range |
| **Subtitles (`.srt`) → Native Premiere Captions Track** | Supported | Full UTF-8 support; auto-detects sibling `<name>.srt` or CLI `--srt` |
| **Clip Label Colors**, Sequence & Clip Markers, Bins | Supported | Preserves label colors, bin hierarchy, and `DVAMarker` comments |
| **OpenTimelineIO (`.otio`)** & **Final Cut Pro X (`.fcpxml`)** | Supported | Auto-detected alongside `.xml` |
| **Batch conversion & Offline Media Check** | Supported | Multi-file drag & drop queue + pre-flight missing media warning |
| Color grading (LUTs / Color nodes) | Not supported | Not exported by Resolve XML / OTIO |
| Fusion comps, Text+, stylized titles | Not supported | Flatten/render before handoff if needed |
| Fairlight / Audio FX (Reverb, EQ, Compressor, VST/AU) | Not supported | Not exported by Resolve XML / OTIO — bounce audio stems if needed |

*\*Note on Resolve Compound Clips:* DaVinci Resolve's FCP 7 `.xml` exporter omits Compound Clip contents (leaving an empty `<pathurl>`). Export your timeline as **OpenTimelineIO (`.otio`)** from Resolve to convert Compound Clips into fully editable Premiere Pro Nested Sequences.

---

## Quick Start

### 1. Export from DaVinci Resolve (or Final Cut Pro)
You do **not** need to render from the Deliver page.
1. Open your timeline in DaVinci Resolve.
2. Go to **File → Export → Timeline…** (`Shift + Cmd + O` on macOS / `Shift + Ctrl + O` on Windows).
3. Choose **OpenTimelineIO (`.otio`)** *(recommended — preserves Compound Clips)*, **FCP 7 XML (`.xml`)**, or **FCPXML (`.fcpxml`)** and save.
4. *(Optional — Subtitles)* Export your subtitles via **File → Export → Subtitle… (`.srt`)** using the same filename in the same folder — XML2Pr will automatically embed them as a native Premiere Captions track.

### 2. Convert with XML2Pr Desktop App
1. Download **XML2Pr** for macOS (`.dmg`) or Windows (`.exe` / `.msi`) from [Releases](../../releases).
2. Drop **one** `.xml` / `.otio` / `.fcpxml` file for a proportional miniature timeline preview — or drop **multiple files together** to batch-convert them in one click.
3. *(Optional)* Click the settings icon in the top-right to switch language (**English / Türkçe**) or configure **Mac ↔ Windows** media path remapping.
4. Click **Create `.prproj`** (or **Convert N files**) and **Show in Folder**.

### 3. Convert with the CLI (`xml2pr`)
```bash
# Single file conversion (.xml, .otio, or .fcpxml — outputs next to input)
xml2pr timeline.xml
xml2pr timeline.otio
xml2pr timeline.fcpxml

# Embed an explicit .srt subtitle file as a native Premiere Captions track
# (a sibling timeline.srt in the same folder is also auto-detected!)
xml2pr timeline.otio --srt subtitles.srt -o delivery/edit.prproj

# Batch convert multiple files or an entire folder into an output directory
xml2pr roughcut.xml nested_ramp.otio cut.fcpxml -o delivery/
xml2pr ./exports_folder -o ./premiere_projects

# Mac -> Windows media path remapping (repeatable)
xml2pr timeline.otio -o delivery/rough_cut.prproj \
  --map-path "/Volumes/ClientDrive=D:\\ClientDrive"

# Inspect timeline metadata & offline media check as JSON without writing a file
xml2pr timeline.otio --inspect --json
```

---

## Architecture

```text
FCP 7 XML (.xml)       ──▶  fcp7_parser.rs   ┐
OpenTimelineIO (.otio) ──▶  otio_parser.rs   ├──▶  Canonical IR  ──▶  prproj_writer.rs  ──▶  validator.rs  ──▶  GZip → .prproj
FCPXML (.fcpxml)       ──▶  fcpxml_parser.rs │          ▲
SubRip (.srt)          ──▶  srt_parser.rs    ┘──────────┘
```

- **`fcp7_parser.rs`** — Parses `xmeml` v4/v5, resolves `-1` transition cuts, keyframes (+ Bezier ease), Crop, Blend Mode, Flip, nested `<sequence>` clips, Freeze Frame, Adjustment Clips, and `timeremap` speed ramps.
- **`otio_parser.rs`** — Parses `.otio` timelines including Resolve `Stack.1` Compound Clips, `TimeEffect.1` speed ramps, `FreezeFrame.1`, Transform/Opacity/Crop/Volume keyframes (+ Bezier ease), Adjustment Clips, audio crossfades, link groups, and markers.
- **`fcpxml_parser.rs`** — Parses Final Cut Pro X `.fcpxml` v1.8–v1.11 resources, spines, connected lanes, `<ref-clip>` compound clips, transform/crop/blend/volume adjustments, and `<timeMap>`.
- **`srt_parser.rs`** — Parses UTF-8 `.srt` subtitle files into native Premiere `CaptionDataClipTrack` cues.
- **`prproj_writer.rs`** — Topologically orders nested sequences and builds the Premiere XML object graph with exact `254,016,000,000` ticks/sec math.
- **`validator.rs`** — Verifies XML well-formedness and every `ObjectRef` / `ObjectURef` target before GZip compression.

### Repository Layout
```text
├── crates/
│   ├── prproj-core/    # Zero-UI Rust engine (FCP7, OTIO, FCPXML & SRT parsers, IR, .prproj emitter, validator)
│   └── cli/            # Standalone `xml2pr` command-line binary (single, batch & --srt)
├── app/                # Tauri 2 + TypeScript desktop app (EN / TR, single preview, batch queue & offline check)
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

XML2Pr was originally built to solve my own editing workflow. I'm sharing it publicly in case it helps other editors facing the same problem. Contributions, bug reports and sample XML / OTIO / FCPXML files are welcome.

Especially helpful: edge cases from different NLEs, compatibility reports on Windows or older Premiere Pro versions, and additional caption/title styling options. See [CONTRIBUTING.md](CONTRIBUTING.md).

## License

[GNU AGPL v3.0](LICENSE)
