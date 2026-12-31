use crate::ir::CaptionCueIr;
use std::fmt::Write;

/// Serializes caption cues into standard UTF-8 SubRip (`.srt`) text.
pub fn write_srt(cues: &[CaptionCueIr]) -> String {
    let mut out = String::new();
    for (idx, cue) in cues.iter().enumerate() {
        let start = format_srt_tc(cue.start_secs.max(0.0));
        let end = format_srt_tc(cue.end_secs.max(cue.start_secs + 0.04));
        let _ = writeln!(out, "{}", idx + 1);
        let _ = writeln!(out, "{start} --> {end}");
        let _ = writeln!(out, "{}", cue.text.trim());
        out.push('\n');
    }
    out
}

fn format_srt_tc(secs: f64) -> String {
    let total_ms = (secs * 1000.0).round().max(0.0) as u64;
    let ms = total_ms % 1000;
    let total_s = total_ms / 1000;
    let s = total_s % 60;
    let total_m = total_s / 60;
    let m = total_m % 60;
    let h = total_m / 60;
    format!("{h:02}:{m:02}:{s:02},{ms:03}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::srt_parser::parse_srt;

    #[test]
    fn round_trips_utf8_srt() {
        let cues = vec![
            CaptionCueIr {
                start_secs: 1.25,
                end_secs: 3.5,
                text: "Merhaba dünya".to_string(),
            },
            CaptionCueIr {
                start_secs: 65.0,
                end_secs: 68.75,
                text: "İkinci satır\nDevam".to_string(),
            },
        ];
        let srt = write_srt(&cues);
        let parsed = parse_srt(&srt);
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0].text, "Merhaba dünya");
        assert!((parsed[0].start_secs - 1.25).abs() < 1e-3);
        assert_eq!(parsed[1].text, "İkinci satır\nDevam");
        assert!((parsed[1].end_secs - 68.75).abs() < 1e-3);
    }
}
