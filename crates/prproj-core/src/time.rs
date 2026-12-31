use serde::{Deserialize, Serialize};

/// Adobe Premiere Pro's universal time unit: 254,016,000,000 ticks per second.
/// Divisible cleanly by 23.976, 24, 25, 29.97, 30, 48, 50, 59.94, 60, and 48000 Hz audio.
pub const TICKS_PER_SECOND: i64 = 254_016_000_000;

/// Premiere's default 0 dB linear gain (0 dB = 10^(-15/20), leaving +15 dB headroom).
pub const PREMIERE_UNITY_AUDIO_GAIN: f64 = 0.177_827_941_003_892_3;

/// Premiere's default static keyframe timestamp sentinel.
pub const DEFAULT_KEYFRAME_TIME: i64 = -91_445_760_000_000_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct FrameRate {
    pub timebase: u32,
    pub ntsc: bool,
}

impl Default for FrameRate {
    fn default() -> Self {
        Self {
            timebase: 30,
            ntsc: false,
        }
    }
}

impl FrameRate {
    pub fn new(timebase: u32, ntsc: bool) -> Self {
        Self {
            timebase: timebase.max(1),
            ntsc,
        }
    }

    /// Exact ticks per single frame in Premiere Pro's 254,016,000,000 ticks/sec timebase.
    pub fn ticks_per_frame(&self) -> i64 {
        let tb = self.timebase as i128;
        let tps = TICKS_PER_SECOND as i128;
        if self.ntsc {
            ((tps * 1001) / (tb * 1000)) as i64
        } else {
            (tps / tb) as i64
        }
    }

    pub fn frames_to_ticks(&self, frames: i64) -> i64 {
        frames.saturating_mul(self.ticks_per_frame())
    }

    pub fn ticks_to_frames(&self, ticks: i64) -> i64 {
        let tpf = self.ticks_per_frame().max(1) as f64;
        ((ticks as f64) / tpf).round() as i64
    }

    /// Reconstructs the closest standard broadcast `FrameRate` from Premiere's ticks-per-frame value.
    pub fn from_ticks(ticks: i64) -> Self {
        if ticks <= 0 {
            return Self::default();
        }
        const CANDIDATES: &[(u32, bool)] = &[
            (24, true),
            (24, false),
            (25, false),
            (30, true),
            (30, false),
            (48, false),
            (50, false),
            (60, true),
            (60, false),
        ];
        let mut best = Self::default();
        let mut best_diff = i64::MAX;
        for &(tb, ntsc) in CANDIDATES {
            let candidate = Self::new(tb, ntsc);
            let diff = (candidate.ticks_per_frame() - ticks).abs();
            if diff < best_diff {
                best_diff = diff;
                best = candidate;
            }
        }
        // If within 0.5% of a known broadcast rate, snap to it; otherwise compute integer fps
        if best_diff * 200 <= best.ticks_per_frame().max(1) {
            best
        } else {
            let fps = ((TICKS_PER_SECOND as f64) / (ticks as f64)).round().clamp(1.0, 240.0) as u32;
            Self::new(fps, false)
        }
    }

    pub fn fps_f64(&self) -> f64 {
        if self.ntsc {
            (self.timebase as f64) * 1000.0 / 1001.0
        } else {
            self.timebase as f64
        }
    }

    pub fn label(&self) -> String {
        match (self.timebase, self.ntsc) {
            (24, true) => "23.976 fps".to_string(),
            (30, true) => "29.97 fps".to_string(),
            (60, true) => "59.94 fps".to_string(),
            (tb, false) => format!("{tb} fps"),
            (tb, true) => format!("{:.3} fps", (tb as f64) * 1000.0 / 1001.0),
        }
    }

    /// Premiere Pro's `MZ.Sequence.VideoTimeDisplayFormat` / `ClipLoggingInfo.TimecodeFormat` enum.
    /// Verified directly against Adobe Premiere Pro 2026 (`01_all_specs.prproj`):
    /// 24=100, 25=101, 29.97DF=102, 29.97NDF=103, 30=104, 50=105, 59.94DF=106, 59.94NDF=107, 60=108, 23.976=110.
    pub fn video_display_format(&self, drop_frame: bool) -> u32 {
        match (self.timebase, self.ntsc, drop_frame) {
            (24, true, _) => 110,
            (24, false, _) => 100,
            (25, _, _) => 101,
            (30, true, true) => 102,
            (30, true, false) => 103,
            (30, false, _) => 104,
            (50, _, _) => 105,
            (60, true, true) => 106,
            (60, true, false) => 107,
            (60, false, _) => 108,
            _ => 104,
        }
    }

    /// Sequence PreviewFormatIdentifier GUID matched from Premiere Pro 2026 reference sequences.
    pub fn preview_format_guid(&self, width: u32, height: u32) -> &'static str {
        if width >= 3840 && height >= 2160 {
            "3a6f151e-9f9d-ebc9-b9b1-d8b0000000ea"
        } else if height > width {
            "33f21e8f-36e7-8a57-746d-1bf3000000ea"
        } else {
            match (self.timebase, self.ntsc) {
                (24, false) => "6665c464-5075-d5c3-06d0-8482000000fa",
                (24, true) | (25, false) | (30, true) => "5a30fa24-41df-90c7-c2df-ad0a000000fa",
                _ => "015de204-b7fe-e1cf-5757-f770000000ea",
            }
        }
    }
}

/// Exact Premiere ticks per audio sample (48000 Hz -> 5,292,000 ticks/sample).
pub fn audio_sample_ticks(sample_rate: u32) -> i64 {
    let sr = sample_rate.max(8000) as i64;
    TICKS_PER_SECOND / sr
}

/// Converts Premiere audio ticks-per-sample back to Hz (e.g. `5,292,000` -> `48000`).
pub fn audio_sample_rate_from_ticks(ticks: i64) -> u32 {
    if ticks <= 0 {
        return 48_000;
    }
    let hz = ((TICKS_PER_SECOND as f64) / (ticks as f64)).round() as u32;
    match hz {
        43_900..=44_300 => 44_100,
        47_800..=48_200 => 48_000,
        95_500..=96_500 => 96_000,
        other => other.clamp(8_000, 192_000),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verified_premiere_frame_ticks() {
        assert_eq!(FrameRate::new(24, true).ticks_per_frame(), 10_594_584_000);
        assert_eq!(FrameRate::new(24, false).ticks_per_frame(), 10_584_000_000);
        assert_eq!(FrameRate::new(25, false).ticks_per_frame(), 10_160_640_000);
        assert_eq!(FrameRate::new(30, true).ticks_per_frame(), 8_475_667_200);
        assert_eq!(FrameRate::new(30, false).ticks_per_frame(), 8_467_200_000);
        assert_eq!(FrameRate::new(50, false).ticks_per_frame(), 5_080_320_000);
        assert_eq!(FrameRate::new(60, true).ticks_per_frame(), 4_237_833_600);
        assert_eq!(FrameRate::new(60, false).ticks_per_frame(), 4_233_600_000);
        assert_eq!(audio_sample_ticks(48_000), 5_292_000);
    }

    #[test]
    fn verified_display_formats() {
        assert_eq!(FrameRate::new(24, true).video_display_format(false), 110);
        assert_eq!(FrameRate::new(24, false).video_display_format(false), 100);
        assert_eq!(FrameRate::new(25, false).video_display_format(false), 101);
        assert_eq!(FrameRate::new(30, true).video_display_format(true), 102);
        assert_eq!(FrameRate::new(30, true).video_display_format(false), 103);
        assert_eq!(FrameRate::new(30, false).video_display_format(false), 104);
        assert_eq!(FrameRate::new(50, false).video_display_format(false), 105);
        assert_eq!(FrameRate::new(60, true).video_display_format(true), 106);
        assert_eq!(FrameRate::new(60, true).video_display_format(false), 107);
        assert_eq!(FrameRate::new(60, false).video_display_format(false), 108);
    }
}
