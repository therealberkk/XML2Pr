# Contributing to XML2Pr

Thank you for helping make XML2Pr more reliable for editors everywhere.

## Development Setup

```bash
# Run core Rust unit & fixture validation tests
cargo test --workspace

# Run CLI locally
cargo run -p xml2pr -- fixtures/resolve_xml/02_resolve_roughcut.xml -o /tmp/test.prproj

# Run Tauri desktop app in dev mode
cd app
npm install
npm run tauri dev
```

## Reporting Conversion Bugs

If a DaVinci Resolve XML fails to convert or opens unexpectedly in Premiere Pro:

1. Anonymize any private client paths or filenames inside the `.xml` file.
2. Open a [Bug Report](.github/ISSUE_TEMPLATE/bug_report.md) with:
   - DaVinci Resolve version & OS
   - Adobe Premiere Pro version & OS
   - Minimal `.xml` reproduction snippet
   - Expected vs. actual timeline behavior

## Code Style & Checks

Before opening a pull request, make sure all checks pass:

```bash
cargo test --workspace
cargo clippy --workspace --all-targets
cd app && npm run build
```
