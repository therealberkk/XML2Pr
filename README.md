<div align="center">

# XML2Pr

**Bidirectional timeline converter for Premiere Pro and DaVinci Resolve.**

A free, open-source desktop app and CLI converting DaVinci Resolve XML, OpenTimelineIO, and FCPXML into native `.prproj` projects, and `.prproj` projects back into Resolve-ready FCP 7 XML (`.xml`). Fully offline. No Adobe installation required.

**English** · [Türkçe](README.tr.md)

[Download](#download) · [Quick Start](#quick-start) · [Features](#key-features) · [Compatibility](#compatibility) · [CLI](#cli) · [Building](#building-from-source) · [Contributing](#contributing)

[![Release](https://img.shields.io/github/v/release/therealberkk/XML2Pr?style=flat-square&color=19191b&label=release)](https://github.com/therealberkk/XML2Pr/releases/latest)
[![Platform](https://img.shields.io/badge/platform-macOS%20%7C%20Windows-19191b?style=flat-square)](#download)
[![Core](https://img.shields.io/badge/core-Rust-19191b?style=flat-square)](#technical-architecture)
[![License](https://img.shields.io/badge/license-AGPL--3.0-19191b?style=flat-square)](LICENSE)

<br />

[![Download for macOS](https://img.shields.io/badge/Download_for_macOS-Apple_Silicon_%26_Intel-ededed?style=for-the-badge&labelColor=19191b&logo=apple&logoColor=ffffff)](https://github.com/therealberkk/XML2Pr/releases/latest)
&nbsp;
[![Download for Windows](https://img.shields.io/badge/Download_for_Windows-x64_Installer-ededed?style=for-the-badge&labelColor=19191b&logo=data%3Aimage%2Fsvg%2Bxml%3Bbase64%2CPHN2ZyB4bWxucz0iaHR0cDovL3d3dy53My5vcmcvMjAwMC9zdmciIHZpZXdCb3g9IjAgMCAxNiAxNiIgZmlsbD0iI2ZmZmZmZiI%2BPHBhdGggZD0iTTAgMGg3LjV2Ny41SDB6bTguNSAwSDE2djcuNUg4LjV6TTAgOC41aDcuNVYxNkgwem04LjUgMEgxNlYxNkg4LjV6Ii8%2BPC9zdmc%2B)](https://github.com/therealberkk/XML2Pr/releases/latest)
&nbsp;
[![CLI Binaries](https://img.shields.io/badge/CLI_Binaries-macOS_%26_Windows-232326?style=for-the-badge&labelColor=19191b&logo=data%3Aimage%2Fsvg%2Bxml%3Bbase64%2CPHN2ZyB4bWxucz0iaHR0cDovL3d3dy53My5vcmcvMjAwMC9zdmciIHZpZXdCb3g9IjAgMCAxNiAxNiIgZmlsbD0ibm9uZSIgc3Ryb2tlPSIjZmZmZmZmIiBzdHJva2Utd2lkdGg9IjIiIHN0cm9rZS1saW5lY2FwPSJyb3VuZCIgc3Ryb2tlLWxpbmVqb2luPSJyb3VuZCI%2BPHBhdGggZD0iTTIgNGw0IDQtNCA0TTggMTJoNiIvPjwvc3ZnPg%3D%3D)](#download)

<br />

<img src="docs/app-preview-v4.png" alt="XML2Pr desktop interface showing the drop zone and proportional miniature timeline preview" width="100%" />

</div>

---

## Demo

| Batch Timeline to Premiere Pro (`.xml`, `.otio`, `.fcpxml` → `.prproj`) | Premiere Pro to DaVinci Resolve (`.prproj` → `.xml`) |
| :---: | :---: |
| <img src="docs/xml2pr-batch-demo-v3.gif" alt="XML2Pr batch conversion workflow showing .xml, .otio, and .fcpxml files converted into .prproj projects and revealed in Finder" width="100%" /> | <img src="docs/xml2pr-prproj-to-xml-demo.gif" alt="XML2Pr reverse workflow showing a Premiere Pro .prproj file previewed and exported to DaVinci Resolve FCP 7 XML" width="100%" /> |

### Timeline Comparison (DaVinci Resolve to Premiere Pro)

| DaVinci Resolve `21.2.2` Source Timeline | Adobe Premiere Pro `27.0.1` Converted `.prproj` |
| :---: | :---: |
| <img src="docs/resolve-timeline.png" alt="Source rough cut timeline in DaVinci Resolve 21.2.2" width="100%" /> | <img src="docs/premiere-timeline.png" alt="Converted .prproj timeline opened in Adobe Premiere Pro 27.0.1" width="100%" /> |

---

## Overview

XML2Pr works in both directions entirely offline, with no Adobe installation, network requests, or cloud uploads:

- **To Premiere Pro (`.xml`, `.otio`, `.fcpxml` + `.srt` → `.prproj`):** Generates validated GZip-compressed Adobe Premiere Pro project files directly from DaVinci Resolve or other editorial interchange exports.
- **From Premiere Pro (`.prproj` → `.xml` + `.srt`):** Reads client-delivered `.prproj` files directly and exports DaVinci Resolve-ready FCP 7 XML (`<xmeml version="5">`), plus a sidecar `.srt` when Premiere captions can be decoded.

Every generated `.prproj` passes an internal XML object-graph check (`ObjectID`/`ObjectRef` and `ObjectUID`/`ObjectURef` integrity) before compression, and atomic overwrite protection prevents accidental replacement of existing project files.

---

## Key Features

- **Automatic bidirectional detection:** Drop `.xml`, `.otio`, or `.fcpxml` to create `.prproj`; drop `.prproj` to inspect its sequences and export Resolve-ready `.xml`.
- **Editorial fidelity beyond cuts:** Transfers multi-track video and audio layouts, linked clips, Cross Dissolve and Constant Power transitions, transform and audio keyframes, Easy Ease curves, crop, blend modes, flips, speed ramps, freeze frames, adjustment layers, nested sequences, markers, bins, and clip labels.
- **Exact Premiere timebase math:** Uses Premiere Pro's `254,016,000,000` ticks-per-second integer arithmetic across 23.976, 24, 25, 29.97 DF/NDF, 30, 50, 59.94 DF/NDF, and 60 fps with 48 kHz audio alignment.
- **Desktop app and CLI:** Compact native Tauri 2 desktop interface (English and Turkish) with proportional miniature timeline preview, drag-and-drop batch queues with per-file warning reporting, and a standalone `xml2pr` CLI binary.
- **Cross-platform path remapping, offline check, and overwrite safety:** Enforces directory boundaries when rewriting folder prefixes (for example `/Volumes/Client` to `D:\Client`), flags missing local media before delivery, and protects existing `.prproj` and `.xml` files from accidental overwrite.

### Native Premiere Pro Captions (`.srt` ↔ Captions Track)

Pair a SubRip subtitle file with any timeline input to generate an editable native Premiere Pro captions track (`CaptionDataClipTrack`) with full UTF-8 support:

```text
timeline.otio
timeline.srt
→ timeline.prproj with an editable Premiere Pro captions track
```

- Sibling `<name>.srt` files in the same folder are detected automatically in both the desktop app and CLI, or can be specified explicitly with `--srt`.
- `.srt` files must be paired with a timeline input (`.xml`, `.otio`, or `.fcpxml`); they are not standalone timeline inputs.
- When converting `.prproj` → `.xml`, decodable Premiere caption payloads are automatically written alongside the XML as a UTF-8 `.srt` file.
- Captions use Premiere Pro's default caption track style. Custom font, color, and position styling are not transferred.

> [!TIP]
> **Exporting from DaVinci Resolve with Compound Clips:** Choose **OpenTimelineIO (`.otio`)** instead of FCP 7 XML. DaVinci Resolve's FCP 7 XML exporter omits Compound Clip contents and writes an empty `<pathurl>`, causing Media Offline clips in Premiere Pro. Resolve's `.otio` export preserves full Compound Clip track structures (`Stack.1`), which XML2Pr converts into editable Premiere Pro Nested Sequences.

---

## Download

Desktop installers include the release version in their filenames, so the installer links below open the latest GitHub Release page. Standalone CLI binaries use stable filenames and download directly.

| Platform | Desktop Installer | Standalone CLI (Direct Download) |
| :--- | :--- | :--- |
| macOS (Apple Silicon) | [Download `aarch64.dmg` (Latest Release)](https://github.com/therealberkk/XML2Pr/releases/latest) | [xml2pr-cli-macos-arm64](https://github.com/therealberkk/XML2Pr/releases/latest/download/xml2pr-cli-macos-arm64) |
| macOS (Intel) | [Download `x64.dmg` (Latest Release)](https://github.com/therealberkk/XML2Pr/releases/latest) | [xml2pr-cli-macos-x64](https://github.com/therealberkk/XML2Pr/releases/latest/download/xml2pr-cli-macos-x64) |
| Windows (x64) | [Download `x64-setup.exe` / `.msi` (Latest Release)](https://github.com/therealberkk/XML2Pr/releases/latest) | [xml2pr-cli-windows-x64.exe](https://github.com/therealberkk/XML2Pr/releases/latest/download/xml2pr-cli-windows-x64.exe) |

> [!NOTE]
> Release binaries are currently unsigned. On macOS, right-click the app and choose **Open** (or allow it in *System Settings -> Privacy & Security*) on first launch. On Windows, choose **More info -> Run anyway** if SmartScreen prompts.

---

## Quick Start

### Resolve / Interchange → Premiere Pro (`.prproj`)

1. **Export from DaVinci Resolve** (no Deliver render needed): open your timeline and choose **File -> Export -> Timeline...** (`Shift + Cmd + O` on macOS, `Shift + Ctrl + O` on Windows). Save as **OpenTimelineIO (`.otio`)** (recommended if using Compound Clips) or **FCP 7 XML Files (`.xml`)**.
2. **Optional subtitles:** export via **File -> Export -> Subtitle... (`.srt`)** using the same filename in the same folder.
3. **Convert in XML2Pr:** drop one or more `.xml`, `.otio`, or `.fcpxml` files onto the window, review the miniature timeline preview or batch queue, and click **Create `.prproj`**.

### Premiere Pro (`.prproj`) → DaVinci Resolve (`.xml`)

1. Drop a `.prproj` file onto XML2Pr, review its sequences, track layout, and any unsupported-effect warnings, and click **Create `.xml`**.
2. In DaVinci Resolve, choose **File -> Import -> Timeline...** (`Shift + Cmd + I` on macOS, `Shift + Ctrl + I` on Windows) and select the generated `.xml` file.

In the desktop app, click the top-right **Settings** icon to switch between **English** and **Türkçe** or configure persistent **Media path remapping** rules (`Source folder` -> `Target folder`).

---

## CLI

```bash
# Convert a timeline to Premiere Pro (.prproj written beside the input)
xml2pr timeline.otio

# Convert a Premiere Pro project back to Resolve-ready FCP 7 XML (.xml)
xml2pr client_cut.prproj

# Explicit output path and paired .srt captions
xml2pr timeline.otio --srt subtitles.srt -o delivery/rough_cut.prproj

# Batch convert multiple files or a directory into an output folder
xml2pr roughcut.xml nested_ramp.otio cut.fcpxml -o delivery/
xml2pr ./premiere_projects -o ./resolve_xmls

# Remap macOS paths to Windows drive letters (repeatable)
xml2pr timeline.otio -o delivery/rough_cut.prproj \
  --map-path "/Volumes/ClientDrive=D:\ClientDrive"

# Inspect metadata, warnings, and missing media paths as JSON without writing a file
xml2pr client_cut.prproj --inspect --json
```

<details>
<summary>Complete CLI Options Reference</summary>

| Flag | Description |
| :--- | :--- |
| `<INPUTS>...` | One or more `.xml`, `.otio`, `.fcpxml`, or `.prproj` files, or directories containing them |
| `-o, --output <OUTPUT>` | Output file (single input) or output directory (batch mode) |
| `--srt <FILE>` | Optional `.srt` subtitle file to embed as a Premiere Captions track |
| `--map-path <FROM=TO>` | Directory-boundary prefix replacement rule for media paths (repeatable) |
| `--schema-version <N>` | Internal `<Project Version="...">` attribute when writing `.prproj` (default: `46`) |
| `--inspect` | Parse and report timeline metadata without writing output |
| `-f, --force` | Overwrite existing output files instead of refusing |
| `--json` | Print conversion or inspection report as JSON |
| `-V, --version` | Print CLI version |

</details>

---

## Compatibility

Implementation status and verification status are listed separately. Passing internal XML graph validation ensures structural integrity, not visual or temporal fidelity inside an NLE; only features explicitly checked inside Adobe Premiere Pro or DaVinci Resolve are marked **Verified**.

- **Support:** `Supported` · `Partial` · `Format-dependent` · `Unsupported`
- **Verification:** `Verified` (manually tested in Premiere Pro `27.0.1` or DaVinci Resolve `21.2.2`) · `Automated tests only` (covered by `prproj-core` tests, not manually verified in an NLE) · `Implemented` (in source code without dedicated automated or manual verification) · `N/A`

| Feature | Support | Verification | Notes |
| :--- | :--- | :--- | :--- |
| Premiere Pro `.prproj` → Resolve `.xml` | Supported | Verified | Multi-sequence, multi-track cuts, transitions, still images, and warnings verified importing into DaVinci Resolve `21.2.2` |
| Multi-track video & audio (`V1..Vn`, `A1..An`) | Supported | Verified | Cuts, gaps, and in/out points verified; disabled clips and track lock/mute are implemented |
| Frame rates (23.976, 24, 25, 29.97 DF/NDF, 30, 50, 59.94 DF, 60 fps) | Supported | Verified | Verified via 10-sequence suite (`59.94 NDF` is automated tests only) |
| Resolutions (1080p, 4K UHD, 9:16 Vertical, custom) | Supported | Verified | Preserved from sequence format characteristics |
| Linked video & audio clips | Supported | Verified | Preserves `<Link>` groups across `.xml`, Resolve `.otio`, and `.prproj` (`.fcpxml` automated tests only) |
| Stereo & mono audio tracks | Supported | Verified | Handles single-track stereo, split-stereo links, and mono clips on stereo tracks |
| Audio clip levels (dB) & volume keyframes | Supported | Verified | Scaled to Premiere's +15 dB headroom (`0 dB = 0.177828`) |
| Audio crossfades (`Cmd+D` Constant Power) | Supported | Verified | `Constant Power` verified; `Constant Gain` and `Exponential Fade` are implemented |
| Video Cross Dissolve transitions | Supported | Verified | Resolves FCP 7 XML `-1` cut boundaries; non-dissolve transitions emit `TRANSITION_FALLBACK` warnings across `.xml`, `.otio`, `.fcpxml`, and `.prproj` |
| Position, Scale, Rotation, Anchor Point, Opacity | Supported | Verified | Static and keyframed in `.xml`, `.otio`, and `.prproj`; static only in `.fcpxml` (automated tests only) |
| Bezier / Easy Ease keyframe curves | Partial | Verified | Maps Resolve `<inbez>`/`<outbez>` and OTIO `InBez`/`OutBez` to uniform `33.3%` Easy Ease; custom tangent handles are approximated |
| Crop (`Left`, `Top`, `Right`, `Bottom`) | Supported | Verified | Mapped via `AE.ADBE AECrop` across `.xml`, `.otio`, `.fcpxml`, and `.prproj` |
| Speed Ramps (variable Time Remapping) | Partial | Verified | Linear speed segments transfer via `<TimeRemapping>`; curved ramp handles are not preserved |
| Freeze Frame (Frame Hold) | Supported | Verified | Emitted via `<TimeRemapping>` hold curve (extendable by +1,000,000 frames) |
| Constant speed & reverse playback | Supported | Verified | Applies `<PlaybackSpeed>` and `<Reverse>` |
| Nested / Compound Clips | Format-dependent | Verified (`.otio`) | Resolve `.otio` (`Stack.1`) verified as Nested Sequences; FCP 7 XML `<sequence>`, `.prproj` `SequenceSource`, and `.fcpxml` `<ref-clip>` are automated tests only; Resolve FCP 7 XML strips Compound Clips |
| Subtitles (`.srt`) ↔ Captions track | Partial | Verified | Native `CaptionDataClipTrack` with UTF-8 verified; reverse `.prproj` → `.srt` extraction is automated tests only; default Premiere style only |
| Sequence/clip markers & Bins | Supported | Verified | Preserves `DVAMarker` entries and bin hierarchies |
| Blend Modes (`Screen`, `Multiply`, `Overlay`, etc.) | Supported | Automated tests only | Mapped via `AE.ADBE Opacity` Blend Mode enum |
| Horizontal & Vertical Flip | Supported | Automated tests only | Mapped via `AE.ADBE Horizontal Flip` and `AE.ADBE Vertical Flip` |
| Adjustment Clips | Supported | Automated tests only | Converted between Resolve Adjustment Clips and Premiere `Adjustment Layer` items |
| Clip label colors | Supported | Automated tests only | Mapped via Premiere `BE.Prefs.LabelColors` |
| Audio Pan | Partial | Automated tests only | Uniform clip pan sets track `Balance` with a warning; tracks with mixed clip pan stay centered (`0.00`) with a warning |
| Final Cut Pro X XML (`.fcpxml`) | Partial | Automated tests only | Static transform, crop, blend, volume, connected lanes, video transitions, `<ref-clip>`, `<timeMap>`; animated keyframes and audio transitions not yet parsed |
| Color grading (Lumetri, LUTs, Resolve Color nodes) | Unsupported | N/A | Skipped with warnings where detected in `.prproj` |
| Essential Graphics, Fusion compositions, Text+, synthetic generators | Unsupported | N/A | Premiere `Graphic`, `Black Video`, and `Color Matte` items are skipped with warnings; render or flatten if needed |
| Audio effects (Reverb, EQ, Compressor, VST/AU) | Unsupported | N/A | Skipped with warnings; bounce audio stems if needed |
| Optical Flow & third-party video plugins | Unsupported | N/A | Skipped with explicit conversion warnings |

---

## Known Limitations

- **Resolve FCP 7 XML omits Compound Clips:** This is a DaVinci Resolve export limitation. Export `.otio` whenever a Resolve timeline contains Compound Clips.
- **No proprietary audio, color, or graphics effects:** Lumetri Color, Essential Graphics (`.mogrt`), Fairlight plugins, VST/AU state, Color page grades, Fusion graphs, and third-party plugins (such as Film Impact) cannot be transferred between NLEs; XML2Pr emits warnings whenever unsupported effects or synthetic Premiere generators are skipped.
- **FCPXML scope:** `fcpxml_parser.rs` currently handles static transform/crop/blend/volume attributes, connected lanes, video transitions, `<ref-clip>` compound clips, and `<timeMap>`. Animated FCPXML keyframes and audio transitions are not yet parsed, and live Final Cut Pro exports have not been manually tested.
- **Approximated curves and track-level pan:** Eased keyframes use uniform `33.3%` Easy Ease rather than custom tangent velocities, curved speed ramp easing handles are omitted, and mixed per-clip pan on a single audio track is kept centered with a warning.
- **Older and future Premiere Pro versions:** Generated `.prproj` files default to schema `Version="46"` (Premiere Pro 2027). Older Premiere versions reject higher schema numbers (`--schema-version` is available in the CLI for testing, though older versions are untested). Future Adobe format changes cannot be guaranteed.
- **Windows and code signing:** Windows installers and CLI binaries are built in CI and have not been manually verified against a Windows Premiere Pro installation. Release binaries are unsigned.

---

## Tested Software Versions

| Software | Version | Platform | Verification Scope |
| :--- | :--- | :--- | :--- |
| DaVinci Resolve | `21.2.2` | macOS (Apple Silicon) | FCP 7 XML v5 and OpenTimelineIO (`.otio`) exports, plus importing `.prproj` → `.xml` output via `File -> Import -> Timeline...` |
| Adobe Premiere Pro | `2027` (`27.0.1`, build `27.0.1.7`, schema `Version="46"`) | macOS (Apple Silicon) | Manually opened generated `.prproj` files with zero warnings across rough cuts, 10-sequence multi-FPS suite, transform/audio keyframes, Easy Ease, crop, speed ramps, freeze frames, `.otio` nested clips, Constant Power crossfades, and UTF-8 `.srt` captions |
| Windows Desktop & CLI | CI build (`windows-latest`, x64) | Windows x64 | Built and staged in GitHub Actions; not yet manually verified in Premiere Pro on Windows |

> [!NOTE]
> Exports from other tools that emit standard FCP 7 XML (`xmeml` v4/v5), OTIO, or FCPXML (such as Final Cut Pro, Descript, Gling, TimeBolt, Shotcut, Kdenlive, or Vegas Pro) may also work. If you encounter an exporter quirk, open an issue with an anonymized sample file.

<details>
<summary>Real-World Conversion Examples (Included Test Fixtures)</summary>

Both sanitized fixtures live in `fixtures/resolve_xml/` and are validated by automated tests (including `.xml` → `.prproj` → `.xml` round-trip tests):

1. **Multi-Track Rough Cut (`02_resolve_roughcut.xml`)** (DaVinci Resolve `21.2.2`, `1920x1080` at `30 fps`):
   - 3 video tracks (`V1` linked cuts + Resolve `-1` Cross Dissolve, `V2`/`V3` B-roll), 3 audio tracks (`A1` linked stereo, `A2` mono voiceover on stereo track, `A3` cut stereo music), 4 media files.
   - Output: `14.2 KB` `.prproj`, `238` validated Premiere objects.
   - Command: `xml2pr fixtures/resolve_xml/02_resolve_roughcut.xml -o roughcut.prproj`

2. **Multi-FPS & Multi-Aspect Suite (`probe_all_specs.xml`)** (10 sequences in one project):
   - Frame rates: `23.976`, `24`, `25`, `29.97 DF`, `29.97 NDF`, `30`, `50`, `59.94 DF`, and `60 fps`.
   - Resolutions: `1920x1080`, `3840x2160` (60 fps), `1080x1920` (9:16 vertical), plus 3 bins, Cross Dissolve, `-12 dB` level, `120%` scale, `5°` rotation, `75%` opacity, `50%` speed, and markers.
   - Output: `27.0 KB` `.prproj`, `714` validated Premiere objects (all 10 sequences verified opening in Premiere Pro `27.0.1`).
   - Command: `xml2pr fixtures/resolve_xml/probe_all_specs.xml -o all_specs.prproj`

</details>

---

## Technical Architecture

XML2Pr isolates all parsing, canonical timeline representation, serialization, and structural graph validation inside a zero-UI Rust core crate (`prproj-core`).

<details>
<summary>Core Pipeline and Repository Layout</summary>

```text
FCP 7 XML (.xml)       --> fcp7_parser.rs   \                              /--> prproj_writer.rs --> validator.rs --> GZip (.prproj)
OpenTimelineIO (.otio) --> otio_parser.rs    +--> Canonical IR (ir.rs) ---+--> fcp7_writer.rs   ---------------------> FCP 7 XML (.xml)
FCPXML (.fcpxml)       --> fcpxml_parser.rs /          ^                   \--> srt_writer.rs    ---------------------> SubRip (.srt)
Premiere (.prproj)     --> prproj_parser.rs/           |
SubRip (.srt)          --> srt_parser.rs  /------------+
```

1. **Parsers (`fcp7_parser.rs`, `otio_parser.rs`, `fcpxml_parser.rs`, `prproj_parser.rs`, `srt_parser.rs`):** Auto-detect input format, normalize file URLs, apply directory-boundary `PathMapping` rules, resolve transition overlaps, and construct a format-agnostic `ProjectIr`.
2. **Timebase (`time.rs`):** Converts frame indices, rational times, and Premiere's `254,016,000,000` ticks/second integer arithmetic bidirectionally alongside `VideoTimeDisplayFormat` enums.
3. **Writers (`prproj_writer.rs`, `fcp7_writer.rs`, `srt_writer.rs`):** Serialize `ProjectIr` either to relational Premiere XML nodes injected into `assets/base_project.xml`, or to Resolve-ready `<xmeml version="5">` XML with sidecar `.srt` captions.
4. **Validator (`validator.rs`):** Parses generated `.prproj` XML prior to GZip compression to ensure well-formedness, unique `ObjectID`/`ObjectUID` keys, and zero dangling `ObjectRef`/`ObjectURef` pointers.

```text
├── crates/
│   ├── prproj-core/    # Zero-UI Rust engine (parsers, IR, writers, validator)
│   └── cli/            # Standalone `xml2pr` CLI binary
├── app/                # Tauri 2 + TypeScript desktop app (EN / TR UI)
├── docs/               # README screenshots and demo GIFs
├── fixtures/           # Sanitized FCP 7 XML test fixtures
└── .github/workflows/  # CI and multi-platform release workflows
```

</details>

---

## Building from Source

Requires [Rust](https://rustup.rs/) (stable). Building the desktop app additionally requires [Node.js](https://nodejs.org/) 20+ (22 in CI) and [Tauri 2 prerequisites](https://v2.tauri.app/start/prerequisites/).

```bash
cargo test --workspace
cargo build --release -p xml2pr
```

<details>
<summary>Linter Checks and Desktop App Packaging</summary>

```bash
# Strict Clippy checks (matches CI)
cargo clippy --workspace --all-targets -- -D warnings
cargo clippy --manifest-path app/src-tauri/Cargo.toml --all-targets -- -D warnings

# Build and package the Tauri 2 desktop application
cd app
npm install
npm run build
npx tauri build
```

</details>

---

## Contributing

XML2Pr was originally built to solve my own editing workflow. I am sharing it publicly in case it helps other editors facing the same problem. Contributions, bug reports, and anonymized sample timeline files (`.xml`, `.otio`, `.fcpxml`, `.prproj`, `.srt`) are welcome.

Compatibility reports from Windows Premiere Pro installations, older Premiere Pro releases, live Final Cut Pro `.fcpxml` exports, and non-Resolve FCP 7 XML tools are particularly helpful. See [CONTRIBUTING.md](CONTRIBUTING.md) and [CHANGELOG.md](CHANGELOG.md).

---

## License

XML2Pr is licensed under the [GNU Affero General Public License v3.0](LICENSE).

Converted `.prproj`, `.xml`, and `.srt` files produced by XML2Pr are your own work and are not covered by the AGPL license.
