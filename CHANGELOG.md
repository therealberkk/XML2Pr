# Changelog

All notable changes to XML2Pr are documented in this file.

The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project uses [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.4.1] - 2027-01-01

### Fixed
- **Existing `.srt` files are never overwritten**: Replacing an `.xml` (Save dialog or `--force`) no longer replaces a different `.srt` beside it. The subtitles are saved as `<name>_1.srt` with an `SRT_RENAMED` warning.
- **Premiere captions are now read from `.prproj`**: Caption text is stored in separate `Block` objects, which the parser did not follow, so no `.srt` was written. A test that hid this now checks the file.
- **Captions of every sequence are exported**: A `.prproj` with several captioned sequences now writes one `<name>_<sequence>.srt` per sequence instead of only the first. A failed `.srt` write is reported as a warning.
- **Subtitles that are not UTF-8 are no longer skipped silently**: They are read as Windows-1254 (Turkish / Western European) with a warning, and an `.srt` without readable cues is reported.

## [0.4.0] - 2026-12-31

### Added
- **Bidirectional Premiere Pro (`.prproj`) to DaVinci Resolve XML (`.xml`) conversion**:
  - New `prproj_parser.rs` reads GZip-compressed or uncompressed `.prproj` files directly without Adobe Premiere Pro installed. Extracts sequences (resolution, frame rate, drop-frame, start timecode, 48 kHz audio), multi-track video/audio cuts, linked clip groups, transitions, markers, bins, still images, Motion/Opacity/Audio Volume (static and keyframed), Crop, Blend Modes, Horizontal/Vertical Flip, Speed/Reverse/`TimeRemapping`, Nested Sequences, Adjustment Layers, and decodable Premiere Captions.
  - New `fcp7_writer.rs` serializes timelines into DaVinci Resolve-compatible Final Cut Pro 7 XML (`<xmeml version="5">`) with the same atomic overwrite protection.
  - New `srt_writer.rs` automatically exports a sidecar UTF-8 `.srt` subtitle file alongside `.xml` when Premiere captions are decoded.
  - Explicit warnings for unsupported Premiere-only effects, non-standard transitions, and synthetic generators (`Black Video`, `Color Matte`, `Graphic`) so nothing drops silently.
- **Automatic direction detection in Desktop App and CLI**:
  - Dropping `.xml`, `.otio`, or `.fcpxml` outputs `.prproj`; dropping `.prproj` previews the Premiere timeline and outputs Resolve-ready `.xml` (both single and batch queues supported).
- **Updated visual assets**: Added `.prproj` to `.xml` conversion demo GIF (`docs/xml2pr-prproj-to-xml-demo.gif`) and updated desktop preview (`docs/app-preview-v4.png`).

## [0.3.1] - 2026-12-30

### Fixed
- **Overwrite protection for existing `.prproj` files**: `convert_file` now defaults to `overwrite: false` using atomic `create_new(true)` writes and returns `Error::OutputExists` instead of clobbering existing Premiere Pro projects. Added `-f, --force` to the CLI for explicit overwrites, and added batch stem disambiguation (`Client.xml` + `Client.otio` -> `Client_xml.prproj` + `Client_otio.prproj`) plus non-colliding suffixing (`_1`, `_2`, ...) in the desktop app.
- **Batch warnings & offline media visibility**: Desktop batch conversion now returns and displays per-file `warnings` and `missing_media` counts with amber status badges and a dedicated warning summary panel instead of showing plain green success when conversions contain fallbacks or missing files.
- **Transition fallback warnings**: OTIO (`Transition.1`), FCPXML (`<transition>`), and FCP 7 XML parsers now consistently emit `TRANSITION_FALLBACK` (and `AUDIO_TRANSITION_FALLBACK`) warnings whenever a non-Cross-Dissolve video transition or non-Constant-Power OTIO audio transition is mapped to Premiere defaults.
- **Mixed audio pan safety and warnings**: Tracks with clips having differing pan values (e.g. Center + Left + Right) now keep the Premiere track panner centered (`0.00`) and emit `AUDIO_PAN_MIXED_CLIPS` instead of shifting every clip on the track. Uniform non-zero clip pan applies at track level with an explicit `AUDIO_PAN_TRACK_LEVEL` warning.
- **Directory boundary matching in path remapping**: `apply_path_mappings` now enforces strict directory boundaries (so `/Volumes/Client` no longer matches `/Volumes/ClientBackup`), handles trailing slashes cleanly, and matches Windows drive letters case-insensitively.

## [0.3.0] - 2026-12-30

### Added
- **Final Cut Pro X XML (`.fcpxml`) parser** (implemented and unit-tested): supports static transform, crop, blend mode, volume, connected lanes, video transitions, `<ref-clip>` compound clips, and `<timeMap>`.
- **SubRip (`.srt`) to native Premiere Pro Captions**: parses UTF-8 `.srt` files and writes native `CaptionDataClipTrack` structures with `FormattedTextData` and verified `BinaryHash` checksums. Supports automatic sibling `<name>.srt` detection and the `--srt` CLI option.
- **Crop (`AE.ADBE AECrop`)**: maps `Left`, `Top`, `Right`, and `Bottom` crop percentages across `.xml`, Resolve `.otio`, and `.fcpxml`.
- **Blend Modes (`AE.ADBE Opacity`)**: maps composite blend modes (`Screen`, `Multiply`, `Overlay`, `Add`, `Darken`, `Lighten`, and others).
- **Horizontal and Vertical Flip**: maps video flip attributes to `AE.ADBE Horizontal Flip` and `AE.ADBE Vertical Flip`.
- **Bezier / Easy Ease keyframe curves**: maps Resolve `<inbez>`/`<outbez>` and OTIO `InBez`/`OutBez` easing flags to Premiere Easy Ease (`33.3%` handle influence).
- **Freeze Frame (Frame Hold)**: converts Resolve frame holds into extendable `<TimeRemapping>` hold curves (+1,000,000 frames).
- **Adjustment Clips**: converts Resolve Adjustment Clips into synthetic Premiere `Adjustment Layer` items.
- **Audio Pan**: maps clip pan values to audio track stereo panner balance (`Balance`).
- **Clip label colors**: maps clip labels to Premiere `BE.Prefs.LabelColors` entries.
- **Pre-flight missing media check**: reports local media paths not found on disk before conversion in both the desktop app and CLI JSON inspection output.

### Changed
- Switched project license from MIT to GNU Affero General Public License v3.0 (`AGPL-3.0-only`).
- Updated the batch conversion demo GIF in `docs/xml2pr-batch-demo-v3.gif` to show `.xml`, `.otio`, and `.fcpxml` inputs together.
- Rewrote and expanded project documentation (`README.md`, `README.tr.md`, `CONTRIBUTING.md`, `CHANGELOG.md`, and GitHub issue/PR templates).

### Fixed
- Included required `BinaryHash` attributes on Premiere caption payload nodes so captions render actual UTF-8 subtitle text instead of placeholder `"Type your caption"` entries.
- Extended Freeze Frame hold tails so frame holds can be trimmed freely on the Premiere timeline.

## [0.2.0] - 2026-12-30

### Added
- **OpenTimelineIO (`.otio`) parser** with `Resolve_OTIO` metadata support.
- **Video transform keyframes**: animates Position, Scale, Rotation, Anchor Point, and Opacity from `.xml` and `.otio`.
- **Audio volume keyframes** and **audio crossfades** (`Constant Power`, `Constant Gain`, `Exponential Fade`).
- **Nested / Compound Clips**: converts `.otio` `Stack.1` and FCP 7 XML `<sequence>` references into Premiere Nested Sequences using topological emission ordering.
- **Speed Ramps (`TimeRemapping`)**: converts linear variable speed segments from `.xml` `graphdict` and `.otio` `TimeEffect.1`.
- **Batch conversion mode**: convert multiple timeline files or entire directories in both the desktop application and CLI.

## [0.1.0] - 2026-12-30

### Added
- Initial Rust conversion core (`prproj-core`) translating FCP 7 XML (`xmeml` v4/v5) into GZip-compressed Adobe Premiere Pro `.prproj` files (`Version="46"`).
- Exact integer Premiere tick arithmetic (`254,016,000,000` ticks/second) covering 23.976, 24, 25, 29.97 DF/NDF, 30, 50, 59.94 DF/NDF, and 60 fps plus 48 kHz audio alignment.
- Multi-track video and audio layouts, linked clips, stereo/mono channel handling, Cross Dissolve transitions, static transform properties, constant clip speed/reverse, audio dB levels, markers, and bin hierarchies.
- Built-in structural XML graph validator (`ObjectID`/`ObjectRef` and `ObjectUID`/`ObjectURef` verification) run prior to output compression.
- Standalone `xml2pr` CLI with `--output`, `--map-path`, `--schema-version`, `--inspect`, and `--json`.
- Tauri 2 desktop application for macOS and Windows with English and Turkish UI, proportional miniature timeline preview, and media path remapping settings.
- GitHub Actions CI and multi-platform release workflows.

[Unreleased]: https://github.com/therealberkk/XML2Pr/compare/v0.4.1...HEAD
[0.4.1]: https://github.com/therealberkk/XML2Pr/compare/v0.4.0...v0.4.1
[0.4.0]: https://github.com/therealberkk/XML2Pr/compare/v0.3.1...v0.4.0
[0.3.1]: https://github.com/therealberkk/XML2Pr/compare/v0.3.0...v0.3.1
[0.3.0]: https://github.com/therealberkk/XML2Pr/compare/v0.2.0...v0.3.0
[0.2.0]: https://github.com/therealberkk/XML2Pr/compare/v0.1.0...v0.2.0
[0.1.0]: https://github.com/therealberkk/XML2Pr/releases/tag/v0.1.0
