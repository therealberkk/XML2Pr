# Contributing to XML2Pr

Contributions, bug reports, and anonymized timeline fixtures are welcome. XML2Pr is designed around a deterministic, zero-UI Rust core (`prproj-core`), so most conversion fixes and format improvements can be developed and verified directly through automated tests.

## Prerequisites

- [Rust](https://rustup.rs/) (stable toolchain)
- [Node.js](https://nodejs.org/) 20+ (22 is used in CI; required only when modifying the desktop app)
- Platform dependencies for [Tauri 2](https://v2.tauri.app/start/prerequisites/) when running or building the desktop UI

## Repository Structure

```text
crates/
  prproj-core/   # Parsers (FCP 7 XML, OTIO, FCPXML, SRT), IR, .prproj writer, graph validator
  cli/           # Standalone `xml2pr` CLI binary
app/             # Tauri 2 + TypeScript desktop interface (EN / TR)
fixtures/        # Sanitized editorial XML fixtures used by automated tests
docs/            # Screenshots and demo assets referenced by README files
```

## Development Workflow

```bash
# Run all core unit and fixture graph-validation tests
cargo test --workspace

# Run Clippy with warnings denied (matches CI)
cargo clippy --workspace --all-targets -- -D warnings

# Run the CLI against a fixture
cargo run -p xml2pr -- fixtures/resolve_xml/02_resolve_roughcut.xml -o /tmp/roughcut.prproj

# Inspect a timeline as JSON without writing a file
cargo run -p xml2pr -- fixtures/resolve_xml/02_resolve_roughcut.xml --inspect --json

# Build or run the Tauri desktop app locally
cd app
npm install
npm run build
npm run tauri dev
```

## Reporting Conversion Bugs

If an `.xml`, `.otio`, `.fcpxml`, or `.srt` file fails to convert or opens with unexpected timing, links, or effects in Adobe Premiere Pro:

1. **Anonymize private data first.** Replace client names, project titles, and personal drive paths inside the sample file before uploading.
2. Open a [Bug Report](.github/ISSUE_TEMPLATE/bug_report.md) with:
   - XML2Pr version and interface used (Desktop app or CLI)
   - Source NLE name, version, and export format (`.xml`, `.otio`, `.fcpxml`, `.srt`)
   - Target Adobe Premiere Pro version and operating system
   - Minimal anonymized reproduction file
   - Expected timeline behavior versus actual result in Premiere Pro

Sample files from Windows Premiere Pro installations, older Premiere Pro schema versions, live Final Cut Pro `.fcpxml` exports, and non-Resolve FCP 7 XML exporters are especially helpful.

## Submitting Pull Requests

1. Keep changes focused and add unit tests in `crates/prproj-core` for new parser behavior, writer nodes, or bug fixes.
2. Ensure every generated `.prproj` passes `validator::validate_prproj_xml` with zero dangling references.
3. Verify all checks pass before opening a PR:
   ```bash
   cargo test --workspace
   cargo clippy --workspace --all-targets -- -D warnings
   cd app && npm run build
   ```
4. If you change user-facing behavior, CLI options, or supported features, update both [README.md](README.md) and [README.tr.md](README.tr.md).
5. If you verify a conversion fix manually in Adobe Premiere Pro, note the exact Premiere Pro version and platform in your pull request description.

## License

By contributing to XML2Pr, you agree that your contributions will be licensed under the [GNU Affero General Public License v3.0](LICENSE).
