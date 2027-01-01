use serde::{Deserialize, Serialize};
use std::path::{Component, Path};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PathMapping {
    pub from: String,
    pub to: String,
}

/// Decodes a `file://localhost/...` or `file:///...` URL from FCP7 XML into a clean OS path string.
pub fn decode_pathurl(raw: &str) -> String {
    let trimmed = raw.trim();
    let stripped = if let Some(rest) = trimmed.strip_prefix("file://localhost") {
        rest
    } else if let Some(rest) = trimmed.strip_prefix("file://") {
        rest
    } else {
        trimmed
    };

    let decoded = percent_decode(stripped);

    // Handle Windows drive letter URLs like `/C:/Videos/clip.mp4` -> `C:\Videos\clip.mp4`
    let bytes = decoded.as_bytes();
    if bytes.len() >= 3 && bytes[0] == b'/' && bytes[1].is_ascii_alphabetic() && bytes[2] == b':' {
        return decoded[1..].replace('/', "\\");
    }

    decoded
}

/// Applies optional prefix remappings (e.g. Mac `/Volumes/Client` -> Windows `D:\Client`),
/// matching strictly on directory boundaries so `/Volumes/Client` never matches `/Volumes/ClientBackup`.
pub fn apply_path_mappings(path: &str, mappings: &[PathMapping]) -> String {
    let norm_in = path.replace('\\', "/");
    for m in mappings {
        if m.from.is_empty() {
            continue;
        }
        let norm_from_raw = m.from.replace('\\', "/");
        let norm_from = if norm_from_raw == "/" {
            "/"
        } else {
            norm_from_raw.trim_end_matches('/')
        };
        if norm_from.is_empty() {
            continue;
        }

        let Some(rest) = strip_path_prefix_boundary(&norm_in, norm_from) else {
            continue;
        };

        let target_is_windows = is_windows_path(&m.to);
        let combined = if target_is_windows {
            let base = m.to.trim_end_matches(['\\', '/']);
            let suffix = rest.replace('/', "\\");
            if suffix.is_empty() || suffix.starts_with('\\') {
                format!("{base}{suffix}")
            } else {
                format!("{base}\\{suffix}")
            }
        } else {
            let base = if m.to == "/" {
                ""
            } else {
                m.to.trim_end_matches('/')
            };
            if rest.is_empty() {
                if base.is_empty() {
                    "/".to_string()
                } else {
                    base.to_string()
                }
            } else if rest.starts_with('/') {
                format!("{base}{rest}")
            } else {
                format!("{base}/{rest}")
            }
        };
        return combined;
    }
    path.to_string()
}

/// Strips `prefix` from `path` only when the match ends on a path boundary
/// (either exact match or followed by `/`). Matches Windows drive letters case-insensitively.
fn strip_path_prefix_boundary<'a>(path: &'a str, prefix: &str) -> Option<&'a str> {
    if prefix == "/" {
        return path.strip_prefix('/');
    }

    let rest = if is_windows_path(prefix) && is_windows_path(path) {
        if !path.as_bytes()[0].eq_ignore_ascii_case(&prefix.as_bytes()[0]) {
            return None;
        }
        path.get(1..)?.strip_prefix(&prefix[1..])?
    } else {
        path.strip_prefix(prefix)?
    };

    if rest.is_empty() || rest.starts_with('/') {
        Some(rest)
    } else {
        None
    }
}

pub fn is_windows_path(path: &str) -> bool {
    let b = path.as_bytes();
    (b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':') || path.starts_with("\\\\")
}

/// Formats a media file path into Premiere Pro's `<ActualMediaFilePath>` / `<FilePath>` convention.
/// On macOS/POSIX, Premiere prefixes absolute paths with `//` (resulting in `///Users/...`).
/// On Windows, Premiere stores standard Windows paths (`C:\...`).
pub fn to_premiere_media_path(path: &str) -> String {
    if is_windows_path(path) {
        path.replace('/', "\\")
    } else if path.starts_with("///") {
        path.to_string()
    } else if path.starts_with('/') {
        format!("//{path}")
    } else {
        path.to_string()
    }
}

/// Converts Premiere Pro's `<ActualMediaFilePath>` / `<FilePath>` back to a standard OS path.
/// Returns `""` for synthetic non-path generator IDs (such as `"1112293707"` for Black Video).
pub fn from_premiere_media_path(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    if let Some(rest) = trimmed.strip_prefix("///") {
        return format!("/{rest}");
    }
    if trimmed.starts_with("file://") {
        return decode_pathurl(trimmed);
    }
    if is_windows_path(trimmed) || trimmed.starts_with('/') {
        return trimmed.to_string();
    }
    // Synthetic Premiere generator IDs (e.g. numeric Black Video / Color Matte IDs) have no separators
    if !trimmed.contains('/') && !trimmed.contains('\\') {
        return String::new();
    }
    trimmed.to_string()
}

/// Encodes an OS file path into an FCP 7 XML `<pathurl>` (`file://localhost/...`).
pub fn encode_pathurl(path: &str) -> String {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    if trimmed.starts_with("file://") {
        return trimmed.to_string();
    }
    let posix = if is_windows_path(trimmed) {
        let slashed = trimmed.replace('\\', "/");
        if slashed.starts_with('/') {
            slashed
        } else {
            format!("/{slashed}")
        }
    } else {
        trimmed.to_string()
    };

    let mut encoded = String::with_capacity(posix.len() + 24);
    encoded.push_str("file://localhost");
    for b in posix.bytes() {
        let safe = b.is_ascii_alphanumeric()
            || matches!(b, b'/' | b'-' | b'_' | b'.' | b'~' | b':');
        if safe {
            encoded.push(b as char);
        } else {
            encoded.push_str(&format!("%{b:02X}"));
        }
    }
    encoded
}

/// Computes a POSIX-style relative path from `project_dir` to `media_path` when both are on the same OS style.
pub fn compute_relative_path(project_dir: Option<&Path>, media_path: &str) -> Option<String> {
    let proj_dir = project_dir?;
    if is_windows_path(media_path) {
        return None;
    }
    let media = Path::new(media_path);
    if !media.is_absolute() || !proj_dir.is_absolute() {
        return None;
    }

    let proj_comps: Vec<Component<'_>> = proj_dir.components().collect();
    let media_comps: Vec<Component<'_>> = media.components().collect();

    let mut common = 0;
    while common < proj_comps.len()
        && common < media_comps.len()
        && proj_comps[common] == media_comps[common]
    {
        common += 1;
    }
    if common == 0 {
        return None;
    }

    let mut parts: Vec<String> = Vec::new();
    for _ in common..proj_comps.len() {
        parts.push("..".to_string());
    }
    for comp in &media_comps[common..] {
        parts.push(comp.as_os_str().to_string_lossy().to_string());
    }
    Some(parts.join("/"))
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len()
            && let (Some(h), Some(l)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2])) {
                out.push((h << 4) | l);
                i += 3;
                continue;
            }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_mac_and_windows_urls() {
        assert_eq!(
            decode_pathurl("file:///Users/editor/My%20Videos/clip%201.mp4"),
            "/Users/editor/My Videos/clip 1.mp4"
        );
        assert_eq!(
            decode_pathurl("file://localhost/Users/editor/test.mp4"),
            "/Users/editor/test.mp4"
        );
        assert_eq!(
            decode_pathurl("file://localhost/C:/Media/clip%20A.mp4"),
            r"C:\Media\clip A.mp4"
        );
    }

    #[test]
    fn remaps_mac_to_windows() {
        let maps = vec![PathMapping {
            from: "/Volumes/Drive".to_string(),
            to: r"D:\ClientProject".to_string(),
        }];
        assert_eq!(
            apply_path_mappings("/Volumes/Drive/Footage/A001.mp4", &maps),
            r"D:\ClientProject\Footage\A001.mp4"
        );
    }

    #[test]
    fn respects_directory_boundaries_when_remapping() {
        let maps = vec![
            PathMapping {
                from: "/Volumes/Client".to_string(),
                to: r"D:\Client".to_string(),
            },
            PathMapping {
                from: r"E:\Archive\".to_string(),
                to: "/Volumes/Archive".to_string(),
            },
        ];
        // Sibling prefix must NOT be rewritten
        assert_eq!(
            apply_path_mappings("/Volumes/ClientBackup/clip.mp4", &maps),
            "/Volumes/ClientBackup/clip.mp4"
        );
        // Exact directory match and child path both rewrite cleanly
        assert_eq!(
            apply_path_mappings("/Volumes/Client", &maps),
            r"D:\Client"
        );
        assert_eq!(
            apply_path_mappings("/Volumes/Client/Sub/clip.mp4", &maps),
            r"D:\Client\Sub\clip.mp4"
        );
        // Windows trailing-slash rule and case-insensitive drive letter, sibling excluded
        assert_eq!(
            apply_path_mappings(r"e:\Archive\2026\shot.mov", &maps),
            "/Volumes/Archive/2026/shot.mov"
        );
        assert_eq!(
            apply_path_mappings(r"E:\ArchiveOld\shot.mov", &maps),
            r"E:\ArchiveOld\shot.mov"
        );
    }

    #[test]
    fn premiere_media_path_format() {
        assert_eq!(
            to_premiere_media_path("/Users/editor/clip.mp4"),
            "///Users/editor/clip.mp4"
        );
        assert_eq!(
            to_premiere_media_path(r"D:\Project\clip.mp4"),
            r"D:\Project\clip.mp4"
        );
    }

    // `/Users/...` is not an absolute path on Windows
    #[cfg(unix)]
    #[test]
    fn relative_path_works() {
        assert_eq!(
            compute_relative_path(
                Some(Path::new("/Users/editor/proj/prproj")),
                "/Users/editor/proj/media/clip.mp4"
            ),
            Some("../media/clip.mp4".to_string())
        );
    }
}
