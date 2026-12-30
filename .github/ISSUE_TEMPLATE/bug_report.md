---
name: Bug report
about: Report a timeline conversion mismatch, parser error, or desktop/CLI bug
title: "[Bug] "
labels: bug
---

### Environment

- **XML2Pr version:** (e.g. `v0.3.0`)
- **Interface:** Desktop app / CLI
- **Operating system:** (e.g. macOS 15 Apple Silicon / Windows 11 x64)
- **Source NLE and version:** (e.g. DaVinci Resolve 21.2.2, Final Cut Pro 11, etc.)
- **Input format:** `.xml` (FCP 7) / `.otio` / `.fcpxml` / `.srt`
- **Target Adobe Premiere Pro version:** (e.g. Premiere Pro 27.0.1)

### What happened?

Describe the conversion error, warning message, or unexpected timeline result when opening the `.prproj` in Premiere Pro.

### Expected behavior

Describe what should appear on the Premiere Pro timeline.

### Reproduction steps

1. Export timeline from the source NLE using ...
2. Run XML2Pr (include exact CLI command if using `xml2pr`)
3. Open the resulting `.prproj` in Premiere Pro

### Sample file (anonymized)

Attach or paste a minimal `.xml`, `.otio`, `.fcpxml`, or `.srt` file that reproduces the issue. Remove any private client names, media titles, or personal paths before uploading.
