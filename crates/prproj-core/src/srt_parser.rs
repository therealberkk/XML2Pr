use crate::ir::CaptionCueIr;

/// Windows-1254 characters for bytes `0x80..=0x9F`; the rest of the code page is Latin-1 except
/// for the six Turkish letters handled in `decode_srt_bytes`.
const CP1254_HIGH: [char; 32] = [
    '€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8d}', '\u{8e}',
    '\u{8f}', '\u{90}', '‘', '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{9d}',
    '\u{9e}', 'Ÿ',
];

/// Decodes subtitle bytes as UTF-8, or as Windows-1254 when they are not valid UTF-8.
/// The flag is `true` when the input was UTF-8.
// shortcut: other legacy code pages (Cyrillic, Greek, ...) are misread, add encoding_rs if users need them
pub fn decode_srt_bytes(bytes: Vec<u8>) -> (String, bool) {
    match String::from_utf8(bytes) {
        Ok(text) => (text, true),
        Err(e) => {
            let text = e
                .as_bytes()
                .iter()
                .map(|&b| match b {
                    0x80..=0x9F => CP1254_HIGH[usize::from(b - 0x80)],
                    0xD0 => 'Ğ',
                    0xDD => 'İ',
                    0xDE => 'Ş',
                    0xF0 => 'ğ',
                    0xFD => 'ı',
                    0xFE => 'ş',
                    _ => char::from(b),
                })
                .collect();
            (text, false)
        }
    }
}

/// Parses a standard SubRip (`.srt`) subtitle file into `CaptionCueIr` entries.
/// Strips basic HTML formatting tags (`<i>`, `<b>`, `<u>`, `<font ...>`) cleanly.
pub fn parse_srt(input: &str) -> Vec<CaptionCueIr> {
    let normalized = input
        .trim_start_matches('\u{feff}')
        .replace("\r\n", "\n")
        .replace('\r', "\n");

    let mut cues = Vec::new();
    for block in normalized.split("\n\n") {
        let lines: Vec<&str> = block
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .collect();
        if lines.is_empty() {
            continue;
        }

        // Find the timestamp line (`HH:MM:SS,mmm --> HH:MM:SS,mmm`)
        let Some(tc_idx) = lines.iter().position(|l| l.contains("-->")) else {
            continue;
        };
        let Some((start_secs, end_secs)) = parse_srt_range(lines[tc_idx]) else {
            continue;
        };
        if end_secs <= start_secs {
            continue;
        }

        let text_lines = &lines[tc_idx + 1..];
        if text_lines.is_empty() {
            continue;
        }
        let raw_text = text_lines.join("\n");
        let text = strip_simple_html_tags(&raw_text).trim().to_string();
        if !text.is_empty() {
            cues.push(CaptionCueIr {
                start_secs,
                end_secs,
                text,
            });
        }
    }

    cues.sort_by(|a, b| a.start_secs.total_cmp(&b.start_secs));
    cues
}

fn parse_srt_range(line: &str) -> Option<(f64, f64)> {
    let (left, right) = line.split_once("-->")?;
    let start = parse_srt_timestamp(left.trim())?;
    // Ignore optional VTT/SRT cue settings after the end timestamp
    let end_tok = right.split_whitespace().next()?;
    let end = parse_srt_timestamp(end_tok.trim())?;
    Some((start, end))
}

fn parse_srt_timestamp(ts: &str) -> Option<f64> {
    let ts = ts.replace(',', ".");
    let parts: Vec<&str> = ts.split(':').collect();
    match parts.as_slice() {
        [h, m, s] => {
            let hh: f64 = h.parse().ok()?;
            let mm: f64 = m.parse().ok()?;
            let ss: f64 = s.parse().ok()?;
            Some(hh * 3600.0 + mm * 60.0 + ss)
        }
        [m, s] => {
            let mm: f64 = m.parse().ok()?;
            let ss: f64 = s.parse().ok()?;
            Some(mm * 60.0 + ss)
        }
        _ => None,
    }
}

fn strip_simple_html_tags(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut in_tag = false;
    for ch in s.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    out
}

/// Maps Resolve / FCP7 / FCPXML color names to Premiere Pro `BE.Prefs.LabelColors.N` (`0..=15`).
pub fn map_label_color_name(name: &str) -> Option<u8> {
    match name.trim().to_ascii_lowercase().as_str() {
        "violet" | "lavender" | "iris" => Some(0),
        "blue" | "cerulean" | "sky" => Some(1),
        "navy" | "caribbean" | "teal" | "cyan" => Some(2),
        "green" | "forest" | "olive" | "lime" => Some(5),
        "yellow" | "amber" | "mango" => Some(4),
        "orange" | "apricot" => Some(9),
        "pink" | "rose" | "magenta" => Some(6),
        "purple" | "fuchsia" => Some(7),
        "tan" | "beige" | "brown" | "chocolate" => Some(3),
        "red" | "crimson" => Some(8),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_utf8_turkish_srt_cues() {
        let srt = "\u{feff}1\r\n00:00:01,500 --> 00:00:04,250\r\n<i>Merhaba dünya</i>\r\n\r\n2\r\n00:00:05,000 --> 00:00:08,000\r\nİkinci satır\r\nÜçüncü satır\r\n";
        let cues = parse_srt(srt);
        assert_eq!(cues.len(), 2);
        assert!((cues[0].start_secs - 1.5).abs() < 1e-6);
        assert!((cues[0].end_secs - 4.25).abs() < 1e-6);
        assert_eq!(cues[0].text, "Merhaba dünya");
        assert_eq!(cues[1].text, "İkinci satır\nÜçüncü satır");
    }
}
