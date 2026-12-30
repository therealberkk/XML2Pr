use crate::time::FrameRate;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectIr {
    pub name: String,
    pub media: Vec<MediaAsset>,
    pub bins: Vec<BinIr>,
    pub sequences: Vec<SequenceIr>,
    pub warnings: Vec<ConversionWarning>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BinIr {
    pub name: String,
    pub media_ids: Vec<String>,
    pub sequence_ids: Vec<String>,
    pub child_bins: Vec<BinIr>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MediaAsset {
    /// Canonical deduplicated ID (usually resolved path or XML file id).
    pub id: String,
    pub name: String,
    pub file_path: String,
    pub frame_rate: FrameRate,
    pub duration_frames: i64,
    pub has_video: bool,
    pub width: u32,
    pub height: u32,
    pub has_audio: bool,
    pub audio_channels: u32,
    pub audio_sample_rate: u32,
    pub drop_frame: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SequenceIr {
    pub id: String,
    pub name: String,
    pub frame_rate: FrameRate,
    pub width: u32,
    pub height: u32,
    pub duration_frames: i64,
    pub start_timecode_frames: i64,
    pub drop_frame: bool,
    pub audio_sample_rate: u32,
    pub video_tracks: Vec<VideoTrackIr>,
    pub audio_tracks: Vec<AudioTrackIr>,
    pub links: Vec<LinkGroupIr>,
    pub markers: Vec<MarkerIr>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VideoTrackIr {
    pub index: usize,
    pub enabled: bool,
    pub locked: bool,
    pub clips: Vec<VideoClipItemIr>,
    pub transitions: Vec<TransitionIr>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AudioTrackIr {
    pub index: usize,
    pub enabled: bool,
    pub locked: bool,
    pub clips: Vec<AudioClipItemIr>,
    #[serde(default)]
    pub transitions: Vec<TransitionIr>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScalarKeyframe {
    /// Keyframe time in source clip frames (`<when>` from FCP 7 XML).
    pub frame: i64,
    pub value: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PointKeyframe {
    /// Keyframe time in source clip frames (`<when>` from FCP 7 XML).
    pub frame: i64,
    /// Normalized offset from frame center (0.0 = center -> Premiere 0.5).
    pub x: f64,
    pub y: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TimeRemapKeyframe {
    /// Retimed clip time in Premiere ticks (same timeline coordinate space as InPoint/OutPoint).
    pub clip_ticks: i64,
    /// Corresponding source media time in seconds.
    pub source_secs: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VideoClipItemIr {
    pub xml_id: String,
    pub name: String,
    pub media_id: String,
    /// If `Some`, this clip references a nested `SequenceIr` by `SequenceIr::id` instead of a media file.
    #[serde(default)]
    pub nested_sequence_id: Option<String>,
    pub frame_rate: FrameRate,
    /// Timeline start frame (in sequence frame rate).
    pub start_frame: i64,
    /// Timeline end frame (in sequence frame rate).
    pub end_frame: i64,
    /// Source in-point frame (in clip's frame rate).
    pub in_frame: i64,
    /// Source out-point frame (in clip's frame rate).
    pub out_frame: i64,
    pub enabled: bool,
    pub motion: VideoMotionIr,
    pub opacity: f64,
    #[serde(default)]
    pub opacity_keyframes: Vec<ScalarKeyframe>,
    /// Playback speed ratio (1.0 = 100%, 0.5 = 50%, 2.0 = 200%).
    pub speed: f64,
    pub reverse: bool,
    /// Variable speed ramp keyframes (Premiere Time Remapping).
    #[serde(default)]
    pub time_remap_keyframes: Vec<TimeRemapKeyframe>,
    pub markers: Vec<MarkerIr>,
    /// Indices into parent track's `transitions` vector if attached.
    pub head_transition_idx: Option<usize>,
    pub tail_transition_idx: Option<usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VideoMotionIr {
    pub scale: f64,
    pub rotation: f64,
    /// Normalized offset from center (0.0, 0.0 = center -> Premiere 0.5, 0.5).
    pub center_x: f64,
    pub center_y: f64,
    pub anchor_x: f64,
    pub anchor_y: f64,
    #[serde(default)]
    pub scale_keyframes: Vec<ScalarKeyframe>,
    #[serde(default)]
    pub rotation_keyframes: Vec<ScalarKeyframe>,
    #[serde(default)]
    pub center_keyframes: Vec<PointKeyframe>,
    #[serde(default)]
    pub anchor_keyframes: Vec<PointKeyframe>,
}

impl Default for VideoMotionIr {
    fn default() -> Self {
        Self {
            scale: 100.0,
            rotation: 0.0,
            center_x: 0.0,
            center_y: 0.0,
            anchor_x: 0.0,
            anchor_y: 0.0,
            scale_keyframes: Vec::new(),
            rotation_keyframes: Vec::new(),
            center_keyframes: Vec::new(),
            anchor_keyframes: Vec::new(),
        }
    }
}

impl VideoMotionIr {
    pub fn is_default(&self) -> bool {
        (self.scale - 100.0).abs() < 1e-4
            && self.rotation.abs() < 1e-4
            && self.center_x.abs() < 1e-6
            && self.center_y.abs() < 1e-6
            && self.anchor_x.abs() < 1e-6
            && self.anchor_y.abs() < 1e-6
            && self.scale_keyframes.is_empty()
            && self.rotation_keyframes.is_empty()
            && self.center_keyframes.is_empty()
            && self.anchor_keyframes.is_empty()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AudioClipItemIr {
    pub xml_id: String,
    pub name: String,
    pub media_id: String,
    /// If `Some`, this clip references a nested `SequenceIr` by `SequenceIr::id` instead of a media file.
    #[serde(default)]
    pub nested_sequence_id: Option<String>,
    pub frame_rate: FrameRate,
    pub start_frame: i64,
    pub end_frame: i64,
    pub in_frame: i64,
    pub out_frame: i64,
    pub enabled: bool,
    /// 1-based source channel index from FCP7 XML (`sourcetrack/trackindex`).
    pub source_channel_index: u32,
    /// Number of channels this clip item carries (1 = mono, 2 = stereo).
    pub channel_count: u32,
    /// Linear FCP7 level (1.0 = 0 dB, 0.251 = -12 dB).
    pub level: f64,
    #[serde(default)]
    pub level_keyframes: Vec<ScalarKeyframe>,
    /// Pan (-1.0 left .. 0.0 center .. +1.0 right).
    pub pan: f64,
    pub speed: f64,
    pub reverse: bool,
    pub markers: Vec<MarkerIr>,
    #[serde(default)]
    pub head_transition_idx: Option<usize>,
    #[serde(default)]
    pub tail_transition_idx: Option<usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TransitionIr {
    pub name: String,
    pub effect_id: String,
    pub start_frame: i64,
    pub end_frame: i64,
    /// The edit cut point frame (between start_frame and end_frame).
    pub cut_frame: i64,
    pub has_outgoing_clip: bool,
    pub has_incoming_clip: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MarkerIr {
    pub name: String,
    pub comment: String,
    pub in_frame: i64,
    pub out_frame: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LinkGroupIr {
    pub clip_xml_ids: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConversionWarning {
    pub code: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PreviewClipSpan {
    /// Normalized start position in [0.0, 1.0].
    pub start: f64,
    /// Normalized end position in [0.0, 1.0].
    pub end: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PreviewTrack {
    /// `"video"` or `"audio"`
    pub kind: String,
    pub label: String,
    pub clips: Vec<PreviewClipSpan>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SequenceSummary {
    pub name: String,
    pub fps_label: String,
    pub width: u32,
    pub height: u32,
    pub duration_seconds: f64,
    pub video_track_count: usize,
    pub audio_track_count: usize,
    pub video_clip_count: usize,
    pub audio_clip_count: usize,
    pub transition_count: usize,
    pub marker_count: usize,
    pub preview_tracks: Vec<PreviewTrack>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConversionReport {
    pub project_name: String,
    pub media_count: usize,
    pub bin_count: usize,
    pub sequences: Vec<SequenceSummary>,
    pub warnings: Vec<ConversionWarning>,
    pub output_bytes: usize,
    pub validated_object_count: usize,
}
