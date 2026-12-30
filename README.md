<div align="center">

# XML2Pr

**Convert timelines into native Premiere Pro projects.**

A free, open-source desktop app and CLI for DaVinci Resolve XML, OpenTimelineIO, and FCPXML. Fully offline. No Adobe installation required.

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

<img src="docs/app-preview-v3.png" alt="XML2Pr desktop interface showing the drop zone and proportional miniature timeline preview" width="100%" />

</div>

---

## Demo

<div align="center">
<img src="docs/xml2pr-batch-demo-v3.gif" alt="XML2Pr batch conversion workflow showing .xml, .otio, and .fcpxml files converted into .prproj projects and revealed in Finder" width="700" />
</div>

### Timeline Comparison (DaVinci Resolve to Premiere Pro)

| DaVinci Resolve `21.2.2` Source Timeline | Adobe Premiere Pro `27.0.1` Converted `.prproj` |
| :---: | :---: |
| <img src="docs/resolve-timeline.png" alt="Source rough cut timeline in DaVinci Resolve 21.2.2" width="100%" /> | <img src="docs/premiere-timeline.png" alt="Converted .prproj timeline opened in Adobe Premiere Pro 27.0.1" width="100%" /> |

---

## Overview

XML2Pr writes native GZip-compressed Adobe Premiere Pro project files (`.prproj`) directly from editorial interchange exports (`.xml`, `.otio`, `.fcpxml`) and paired SubRip subtitles (`.srt`). It runs entirely locally with no Adobe software, network requests, or cloud uploads.

It is intended for freelance editors cutting in DaVinci Resolve who deliver editable `.prproj` handoffs, post-production teams moving sequences between macOS and Windows drive layouts, and developers automating timeline conversion via CLI. Every output passes an internal XML object-graph check (`ObjectID`/`ObjectRef` and `ObjectUID`/`ObjectURef` integrity) before compression.

---

## Key Features

- **Multi-format timeline input:** Auto-detects FCP 7 XML (`.xml` v4/v5), OpenTimelineIO (`.otio` with `Resolve_OTIO` metadata), and Final Cut Pro X XML (`.fcpxml`).
- **Editorial fidelity beyond cuts:** Transfers multi-track video and audio layouts, linked clips, Cross Dissolve and Constant Power transitions, transform and audio keyframes, Easy Ease curves, crop, blend modes, flips, speed ramps, freeze frames, adjustment layers, nested compound clips, markers, bins, and clip labels.
- **Exact Premiere timebase math:** Uses Premiere Pro's `254,016,000,000` ticks-per-second integer arithmetic across 23.976, 24, 25, 29.97 DF/NDF, 30, 50, 59.94 DF/NDF, and 60 fps with 48 kHz audio alignment.
- **Desktop app and CLI:** Compact native Tauri 2 desktop interface (English and Turkish) with proportional miniature timeline preview, drag-and-drop batch queues, and a standalone `xml2pr` CLI binary.
- **Cross-platform path remapping and offline check:** Rewrites media folder prefixes (for example `/Volumes/Client` to `D:\Client`) and reports local files missing on disk before delivery.

### Native Premiere Pro Captions from `.srt`

Pair a SubRip subtitle file with any timeline input to generate an editable native Premiere Pro captions track (`CaptionDataClipTrack`) with full UTF-8 support:

```text
timeline.otio
timeline.srt
→ timeline.prproj with an editable Premiere Pro captions track
```

- Sibling `<name>.srt` files in the same folder are detected automatically in both the desktop app and CLI, or can be specified explicitly with `--srt`.
- `.srt` files must be paired with a timeline input (`.xml`, `.otio`, or `.fcpxml`); they are not standalone timeline inputs.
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

1. **Export from DaVinci Resolve** (no Deliver render needed): open your timeline and choose **File -> Export -> Timeline...** (`Shift + Cmd + O` on macOS, `Shift + Ctrl + O` on Windows). Save as **OpenTimelineIO (`.otio`)** (recommended if using Compound Clips) or **FCP 7 XML Files (`.xml`)**.
2. **Optional subtitles:** export via **File -> Export -> Subtitle... (`.srt`)** using the same filename in the same folder.
3. **Convert in XML2Pr:** drop one or more `.xml`, `.otio`, or `.fcpxml` files onto the window, review the miniature timeline preview or batch queue, and click **Create `.prproj`**.

In the desktop app, click the top-right **Settings** icon to switch between **English** and **Türkçe** or configure persistent **Media path remapping** rules (`Source folder` -> `Target folder`).

---

## CLI

```bash
# Convert a single timeline (writes <input>.prproj beside the input file)
xml2pr timeline.otio

# Explicit output path and paired .srt captions
xml2pr timeline.otio --srt subtitles.srt -o delivery/rough_cut.prproj

# Batch convert multiple files or a directory into an output folder
xml2pr roughcut.xml nested_ramp.otio cut.fcpxml -o delivery/
xml2pr ./resolve_exports -o ./premiere_projects

# Remap macOS paths to Windows drive letters (repeatable)
xml2pr timeline.otio -o delivery/rough_cut.prproj \
  --map-path "/Volumes/ClientDrive=D:\ClientDrive"

# Inspect metadata and missing media paths as JSON without writing a file
xml2pr timeline.otio --inspect --json
```

<details>
<summary>Complete CLI Options Reference</summary>

| Flag | Description |
| :--- | :--- |
| `<INPUTS>...` | One or more `.xml`, `.otio`, or `.fcpxml` files, or directories containing them |
| `-o, --output <OUTPUT>` | Output `.prproj` file (single input) or output directory (batch mode) |
| `--srt <FILE>` | Optional `.srt` subtitle file to embed as a Premiere Captions track |
| `--map-path <FROM=TO>` | Prefix replacement rule for media paths (repeatable) |
| `--schema-version <N>` | Internal `<Project Version="...">` attribute (default: `46`) |
| `--inspect` | Parse and report timeline metadata without writing output |
| `-f, --force` | Overwrite existing `.prproj` files instead of refusing |
| `--json` | Print conversion or inspection report as JSON |
| `-V, --version` | Print CLI version |

</details>

---

## Compatibility

Implementation status and verification status are listed separately. Passing internal XML graph validation ensures structural integrity, not visual or temporal fidelity inside Premiere Pro; only features explicitly checked inside Adobe Premiere Pro are marked **Verified**.

- **Support:** `Supported` · `Partial` · `Format-dependent` · `Unsupported`
- **Verification:** `Verified` (manually tested in Premiere Pro `27.0.1`) · `Automated tests only` (covered by `prproj-core` tests, not manually verified in Premiere Pro) · `Implemented` (in source code without dedicated automated or manual verification) · `N/A`

| Feature | Support | Verification | Notes |
| :--- | :--- | :--- | :--- |
| Multi-track video & audio (`V1..Vn`, `A1..An`) | Supported | Verified | Cuts, gaps, and in/out points verified; disabled clips and track lock/mute are implemented |
| Frame rates (23.976, 24, 25, 29.97 DF/NDF, 30, 50, 59.94 DF, 60 fps) | Supported | Verified | Verified via 10-sequence suite (`59.94 NDF` is automated tests only) |
| Resolutions (1080p, 4K UHD, 9:16 Vertical, custom) | Supported | Verified | Preserved from sequence format characteristics |
| Linked video & audio clips | Supported | Verified | Preserves Premiere `<Link>` groups across `.xml` and Resolve `.otio` (`.fcpxml` automated tests only) |
| Stereo & mono audio tracks | Supported | Verified | Handles single-track stereo, split-stereo links, and mono clips on stereo tracks |
| Audio clip levels (dB) & volume keyframes | Supported | Verified | Scaled to Premiere's +15 dB headroom (`0 dB = 0.177828`) |
| Audio crossfades (`Cmd+D` Constant Power) | Supported | Verified | `Constant Power` verified; `Constant Gain` and `Exponential Fade` are implemented |
| Video Cross Dissolve transitions | Supported | Verified | Resolves FCP 7 XML `-1` cut boundaries; non-dissolve transitions fall back with a warning |
| Position, Scale, Rotation, Anchor Point, Opacity | Supported | Verified | Static and keyframed in `.xml` and `.otio`; static only in `.fcpxml` (automated tests only) |
| Bezier / Easy Ease keyframe curves | Partial | Verified | Maps Resolve `<inbez>`/`<outbez>` and OTIO `InBez`/`OutBez` to uniform `33.3%` Easy Ease; custom tangent handles are approximated |
| Crop (`Left`, `Top`, `Right`, `Bottom`) | Supported | Verified | Mapped to `AE.ADBE AECrop` across `.xml`, `.otio`, and `.fcpxml` |
| Speed Ramps (variable Time Remapping) | Partial | Verified | Linear speed segments transfer via `<TimeRemapping>`; curved ramp handles are not preserved |
| Freeze Frame (Frame Hold) | Supported | Verified | Emitted via `<TimeRemapping>` hold curve (extendable by +1,000,000 frames) |
| Constant speed & reverse playback | Supported | Verified | Applies `<PlaybackSpeed>` and `<Reverse>` |
| Nested / Compound Clips | Format-dependent | Verified (`.otio`) | Resolve `.otio` (`Stack.1`) verified as Nested Sequences; FCP 7 XML `<sequence>` and `.fcpxml` `<ref-clip>` are automated tests only; Resolve FCP 7 XML strips Compound Clips |
| Subtitles (`.srt`) to Captions track | Partial | Verified | Native `CaptionDataClipTrack` with UTF-8 verified; uses default Premiere style only |
| Sequence/clip markers & Bins | Supported | Verified | Preserves `DVAMarker` entries and `.xml` bin hierarchies |
| Blend Modes (`Screen`, `Multiply`, `Overlay`, etc.) | Supported | Automated tests only | Mapped to `AE.ADBE Opacity` Blend Mode enum |
| Horizontal & Vertical Flip | Supported | Automated tests only | Mapped to `AE.ADBE Horizontal Flip` and `AE.ADBE Vertical Flip` |
| Adjustment Clips | Supported | Automated tests only | Converted to synthetic Premiere `Adjustment Layer` items (`.xml` and `.otio`) |
| Clip label colors | Supported | Automated tests only | Mapped to Premiere `BE.Prefs.LabelColors` |
| Audio Pan | Partial | Automated tests only | Uniform clip pan sets track `Balance` with a warning; tracks with mixed clip pan stay centered (`0.00`) with a warning |
| Final Cut Pro X XML (`.fcpxml`) | Partial | Automated tests only | Static transform, crop, blend, volume, connected lanes, video transitions, `<ref-clip>`, `<timeMap>`; animated keyframes and audio transitions not yet parsed |
| Color grading (LUTs, Resolve Color nodes) | Unsupported | N/A | Not exported by Resolve XML or OTIO |
| Fusion compositions, Text+, stylized titles | Unsupported | N/A | Render or flatten before handoff if needed |
| Audio effects (Reverb, EQ, Compressor, VST/AU) | Unsupported | N/A | Not exported by Resolve XML or OTIO; bounce audio stems if needed |
| Optical Flow & third-party video plugins | Unsupported | N/A | Skipped with conversion warnings |

---

## Known Limitations

- **Resolve FCP 7 XML omits Compound Clips:** This is a DaVinci Resolve export limitation. Export `.otio` whenever a Resolve timeline contains Compound Clips.
- **No proprietary audio, color, or Fusion effects:** Fairlight plugins (Reverb, EQ, Dynamics), VST/AU state, Color page grades, and Fusion graphs are not present in Resolve XML or OTIO exports.
- **FCPXML scope:** `fcpxml_parser.rs` currently handles static transform/crop/blend/volume attributes, connected lanes, video transitions, `<ref-clip>` compound clips, and `<timeMap>`. Animated FCPXML keyframes and audio transitions are not yet parsed, and live Final Cut Pro exports have not been manually tested.
- **Approximated curves and track-level pan:** Eased keyframes use uniform `33.3%` Easy Ease rather than custom tangent velocities, curved speed ramp easing handles are omitted, and clip pan sets the enclosing audio track balance.
- **Older and future Premiere Pro versions:** Generated `.prproj` files default to schema `Version="46"` (Premiere Pro 2027). Older Premiere versions reject higher schema numbers (`--schema-version` is available in the CLI for testing, though older versions are untested). Future Adobe format changes cannot be guaranteed.
- **Windows and code signing:** Windows installers and CLI binaries are built in CI and have not been manually verified against a Windows Premiere Pro installation. Release binaries are unsigned.

---

## Tested Software Versions

| Software | Version | Platform | Verification Scope |
| :--- | :--- | :--- | :--- |
| DaVinci Resolve | `21.2.2` | macOS (Apple Silicon) | FCP 7 XML v5 and OpenTimelineIO (`.otio`) exports |
| Adobe Premiere Pro | `2027` (`27.0.1`, build `27.0.1.7`, schema `Version="46"`) | macOS (Apple Silicon) | Manually opened generated `.prproj` files with zero warnings across rough cuts, 10-sequence multi-FPS suite, transform/audio keyframes, Easy Ease, crop, speed ramps, freeze frames, `.otio` nested clips, Constant Power crossfades, and UTF-8 `.srt` captions |
| Windows Desktop & CLI | CI build (`windows-latest`, x64) | Windows x64 | Built and staged in GitHub Actions; not yet manually verified in Premiere Pro on Windows |

> [!NOTE]
> Exports from other tools that emit standard FCP 7 XML (`xmeml` v4/v5), OTIO, or FCPXML (such as Final Cut Pro, Descript, Gling, TimeBolt, Shotcut, Kdenlive, or Vegas Pro) may also work. If you encounter an exporter quirk, open an issue with an anonymized sample file.

<details>
<summary>Real-World Conversion Examples (Included Test Fixtures)</summary>

Both sanitized fixtures live in `fixtures/resolve_xml/` and are validated by automated tests:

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

XML2Pr isolates all parsing, timeline representation, `.prproj` serialization, and structural graph validation inside a zero-UI Rust core crate (`prproj-core`).

<details>
<summary>Core Pipeline and Repository Layout</summary>

```text
FCP 7 XML (.xml)       --> fcp7_parser.rs   \
OpenTimelineIO (.otio) --> otio_parser.rs    +--> Canonical IR (ir.rs) --> prproj_writer.rs --> validator.rs --> GZip (.prproj)
FCPXML (.fcpxml)       --> fcpxml_parser.rs /          ^
SubRip (.srt)          --> srt_parser.rs   /-----------+
```

1. **Parsers (`fcp7_parser.rs`, `otio_parser.rs`, `fcpxml_parser.rs`, `srt_parser.rs`):** Auto-detect input format, normalize file URLs, apply `PathMapping` rules, resolve transition overlaps, and build a format-agnostic `ProjectIr`.
2. **Timebase (`time.rs`):** Converts frame indices and rational times into Premiere's `254,016,000,000` ticks/second integer arithmetic and `VideoTimeDisplayFormat` enums.
3. **Writer (`prproj_writer.rs`):** Topologically sorts nested sequences so child sequences emit before parent references, builds relational Premiere XML nodes (`Media`, `MasterClip`, `Sequence`, tracks, filter chains, `TimeRemapping`, `CaptionDataClipTrack`), and injects them into `assets/base_project.xml`.
4. **Validator (`validator.rs`):** Parses generated XML prior to GZip compression to ensure well-formedness, unique `ObjectID`/`ObjectUID` keys, and zero dangling `ObjectRef`/`ObjectURef` pointers.

```text
├── crates/
│   ├── prproj-core/    # Zero-UI Rust engine (parsers, IR, .prproj writer, validator)
│   └── cli/            # Standalone `xml2pr` CLI binary
├── app/                # Tauri 2 + TypeScript desktop app (EN / TR UI)
├── docs/               # README screenshots and demo GIF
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
# Strict Clippy check (matches CI)
cargo clippy --workspace --all-targets -- -D warnings

# Build and package the Tauri 2 desktop application
cd app
npm install
npm run build
npx tauri build
```

</details>

---

## Contributing

XML2Pr was originally built to solve my own editing workflow. I am sharing it publicly in case it helps other editors facing the same problem. Contributions, bug reports, and anonymized sample timeline files (`.xml`, `.otio`, `.fcpxml`, `.srt`) are welcome.

Compatibility reports from Windows Premiere Pro installations, older Premiere Pro releases, live Final Cut Pro `.fcpxml` exports, and non-Resolve FCP 7 XML tools are particularly helpful. See [CONTRIBUTING.md](CONTRIBUTING.md) and [CHANGELOG.md](CHANGELOG.md).

---

## License

XML2Pr is licensed under the [GNU Affero General Public License v3.0](LICENSE).

Converted `.prproj` project files produced by XML2Pr are your own work and are not covered by the AGPL license.
