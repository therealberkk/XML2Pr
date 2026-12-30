use crate::error::{Error, Result};
use crate::ir::*;
use crate::path_map::{apply_path_mappings, decode_pathurl, PathMapping};
use crate::srt_parser::map_label_color_name;
use crate::time::{FrameRate, TICKS_PER_SECOND};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap, HashSet};

#[derive(Debug, Clone, Copy)]
struct RationalTime {
    value: f64,
    rate: f64,
}

impl RationalTime {
    fn from_json(v: &Value) -> Option<Self> {
        let value = v.get("value")?.as_f64()?;
        let rate = v.get("rate")?.as_f64()?;
        if rate <= 0.0 {
            return None;
        }
        Some(Self { value, rate })
    }

    fn secs(self) -> f64 {
        self.value / self.rate
    }

    fn to_frames_at(self, target_fps: FrameRate) -> i64 {
        (self.secs() * target_fps.fps_f64()).round() as i64
    }
}

fn fps_from_rate(rate: f64) -> FrameRate {
    if (rate - 23.976).abs() < 0.02 || (rate - 24000.0 / 1001.0).abs() < 0.01 {
        FrameRate::new(24, true)
    } else if (rate - 24.0).abs() < 0.02 {
        FrameRate::new(24, false)
    } else if (rate - 25.0).abs() < 0.02 {
        FrameRate::new(25, false)
    } else if (rate - 29.97).abs() < 0.02 || (rate - 30000.0 / 1001.0).abs() < 0.01 {
        FrameRate::new(30, true)
    } else if (rate - 30.0).abs() < 0.02 {
        FrameRate::new(30, false)
    } else if (rate - 50.0).abs() < 0.02 {
        FrameRate::new(50, false)
    } else if (rate - 59.94).abs() < 0.02 || (rate - 60000.0 / 1001.0).abs() < 0.01 {
        FrameRate::new(60, true)
    } else if (rate - 60.0).abs() < 0.02 {
        FrameRate::new(60, false)
    } else {
        FrameRate::new(rate.round().max(1.0) as u32, false)
    }
}

fn parse_range(v: &Value) -> Option<(RationalTime, RationalTime)> {
    let start = RationalTime::from_json(v.get("start_time")?)?;
    let dur = RationalTime::from_json(v.get("duration")?)?;
    Some((start, dur))
}

fn extract_active_media_ref(clip: &Value) -> Option<&Value> {
    if let Some(refs) = clip.get("media_references").and_then(|r| r.as_object()) {
        let active_key = clip
            .get("active_media_reference_key")
            .and_then(|k| k.as_str())
            .unwrap_or("DEFAULT_MEDIA");
        if let Some(found) = refs.get(active_key) {
            return Some(found);
        }
        if let Some((_, first)) = refs.iter().next() {
            return Some(first);
        }
    }
    clip.get("media_reference")
}

fn parse_otio_markers(node: &Value, target_fps: FrameRate) -> Vec<MarkerIr> {
    let Some(arr) = node.get("markers").and_then(|m| m.as_array()) else {
        return Vec::new();
    };
    arr.iter()
        .filter_map(|m| {
            let (st, dur) = parse_range(m.get("marked_range")?)?;
            let in_frame = st.to_frames_at(target_fps);
            let dur_f = dur.to_frames_at(target_fps);
            let out_frame = if dur_f > 0 {
                Some(in_frame + dur_f)
            } else {
                None
            };
            let comment = m
                .get("comment")
                .and_then(|s| s.as_str())
                .filter(|s| !s.is_empty())
                .or_else(|| {
                    m.get("metadata")
                        .and_then(|md| md.get("Resolve_OTIO"))
                        .and_then(|rm| rm.get("Note"))
                        .and_then(|s| s.as_str())
                })
                .unwrap_or("")
                .to_string();
            Some(MarkerIr {
                name: m
                    .get("name")
                    .and_then(|s| s.as_str())
                    .unwrap_or("")
                    .to_string(),
                comment,
                in_frame,
                out_frame,
            })
        })
        .collect()
}

fn resolve_link_group_id(node: &Value) -> Option<String> {
    let rm = node.get("metadata")?.get("Resolve_OTIO")?;
    let val = rm.get("Link Group ID")?;
    if let Some(i) = val.as_i64() {
        Some(i.to_string())
    } else {
        val.as_str().map(|s| s.to_string())
    }
}

fn resolve_audio_channels(node: &Value) -> Option<u32> {
    let arr = node
        .get("metadata")?
        .get("Resolve_OTIO")?
        .get("Channels")?
        .as_array()?;
    if arr.is_empty() {
        None
    } else {
        Some(arr.len() as u32)
    }
}

fn db_to_linear(db: f64) -> f64 {
    if db <= -99.0 {
        1e-5
    } else {
        10f64.powf(db / 20.0)
    }
}

struct OtioState<'a> {
    mappings: &'a [PathMapping],
    default_width: u32,
    default_height: u32,
    media_map: HashMap<String, MediaAsset>,
    media_order: Vec<String>,
    sequences: Vec<SequenceIr>,
    nested_by_key: HashMap<String, String>,
    warnings: Vec<ConversionWarning>,
    warned_keys: HashSet<String>,
    clip_counter: usize,
    seq_counter: usize,
}

impl<'a> OtioState<'a> {
    fn new(mappings: &'a [PathMapping], width: u32, height: u32) -> Self {
        Self {
            mappings,
            default_width: width,
            default_height: height,
            media_map: HashMap::new(),
            media_order: Vec::new(),
            sequences: Vec::new(),
            nested_by_key: HashMap::new(),
            warnings: Vec::new(),
            warned_keys: HashSet::new(),
            clip_counter: 0,
            seq_counter: 0,
        }
    }

    fn warn_once(&mut self, key: &str, code: &str, msg: String) {
        if self.warned_keys.insert(key.to_string()) {
            self.warnings.push(ConversionWarning {
                code: code.to_string(),
                message: msg,
            });
        }
    }

    fn next_clip_id(&mut self, prefix: &str) -> String {
        self.clip_counter += 1;
        format!("otio-{prefix}-{}", self.clip_counter)
    }

    fn parse_nested_stack(&mut self, stack: &Value, parent_fps: FrameRate) -> String {
        let resolve_seq_id = stack
            .get("metadata")
            .and_then(|m| m.get("Resolve_OTIO"))
            .and_then(|rm| rm.get("Sequence ID"))
            .and_then(|s| s.as_str())
            .filter(|s| !s.is_empty())
            .map(|s| s.to_string());

        if let Some(ref key) = resolve_seq_id
            && let Some(existing_id) = self.nested_by_key.get(key)
        {
            return existing_id.clone();
        }

        let nested_fps = stack
            .get("metadata")
            .and_then(|m| m.get("Resolve_OTIO"))
            .and_then(|rm| rm.get("Sequence Fps"))
            .and_then(|v| v.as_f64())
            .filter(|&r| r > 0.0)
            .map(fps_from_rate)
            .unwrap_or(parent_fps);

        let name = stack
            .get("name")
            .and_then(|s| s.as_str())
            .filter(|s| !s.is_empty())
            .unwrap_or("Compound Clip")
            .to_string();

        self.seq_counter += 1;
        let seq_id = format!("otio-nest-{}", self.seq_counter);
        if let Some(key) = resolve_seq_id {
            self.nested_by_key.insert(key, seq_id.clone());
        }

        let nested_seq = self.parse_stack_to_sequence(stack, seq_id.clone(), name, nested_fps, 0, Vec::new());
        self.sequences.push(nested_seq);
        seq_id
    }

    fn parse_stack_to_sequence(
        &mut self,
        tracks_stack: &Value,
        seq_id: String,
        seq_name: String,
        seq_fps: FrameRate,
        start_tc_frames: i64,
        extra_markers: Vec<MarkerIr>,
    ) -> SequenceIr {
        let track_list = tracks_stack
            .get("children")
            .and_then(|c| c.as_array())
            .cloned()
            .unwrap_or_default();

        let mut video_tracks: Vec<VideoTrackIr> = Vec::new();
        let mut audio_tracks: Vec<AudioTrackIr> = Vec::new();
        let mut link_groups_map: HashMap<String, Vec<String>> = HashMap::new();

        for tr in &track_list {
            let kind = tr.get("kind").and_then(|s| s.as_str()).unwrap_or("Video");
            let enabled = tr.get("enabled").and_then(|b| b.as_bool()).unwrap_or(true);
            let locked = tr
                .get("metadata")
                .and_then(|m| m.get("Resolve_OTIO"))
                .and_then(|rm| rm.get("Locked"))
                .and_then(|b| b.as_bool())
                .unwrap_or(false);
            let children = tr
                .get("children")
                .and_then(|c| c.as_array())
                .cloned()
                .unwrap_or_default();

            if kind.eq_ignore_ascii_case("Video") {
                let t_idx = video_tracks.len();
                let mut clips: Vec<VideoClipItemIr> = Vec::new();
                let mut transitions: Vec<TransitionIr> = Vec::new();
                let mut cursor: i64 = 0;
                let mut pending_head_tr: Option<usize> = None;

                for item in &children {
                    let item_schema = item
                        .get("OTIO_SCHEMA")
                        .and_then(|s| s.as_str())
                        .unwrap_or("");

                    if item_schema.starts_with("Gap.") {
                        if let Some((_, dur)) = item.get("source_range").and_then(parse_range) {
                            cursor += dur.to_frames_at(seq_fps).max(0);
                        }
                        pending_head_tr = None;
                    } else if item_schema.starts_with("Transition.") {
                        let in_off = item
                            .get("in_offset")
                            .and_then(RationalTime::from_json)
                            .map(|rt| rt.to_frames_at(seq_fps))
                            .unwrap_or(0)
                            .max(0);
                        let out_off = item
                            .get("out_offset")
                            .and_then(RationalTime::from_json)
                            .map(|rt| rt.to_frames_at(seq_fps))
                            .unwrap_or(0)
                            .max(0);
                        let tr_name = item
                            .get("name")
                            .and_then(|s| s.as_str())
                            .filter(|s| !s.is_empty())
                            .unwrap_or("Cross Dissolve")
                            .to_string();
                        let tr_type = item
                            .get("transition_type")
                            .and_then(|s| s.as_str())
                            .unwrap_or("");
                        if !is_otio_cross_dissolve(&tr_name, tr_type) {
                            let label = if !tr_name.eq_ignore_ascii_case("Cross Dissolve") {
                                tr_name.as_str()
                            } else {
                                tr_type
                            };
                            self.warn_once(
                                &format!("otio-vtr:{label}"),
                                "TRANSITION_FALLBACK",
                                format!(
                                    "OTIO video transition '{label}' was mapped to Premiere Cross Dissolve."
                                ),
                            );
                        }
                        let tr_idx = transitions.len();
                        let has_out = if let Some(prev) = clips.last_mut()
                            && (prev.end_frame - cursor).abs() <= 1
                        {
                            prev.tail_transition_idx = Some(tr_idx);
                            true
                        } else {
                            false
                        };
                        transitions.push(TransitionIr {
                            name: tr_name,
                            effect_id: "Cross Dissolve".to_string(),
                            start_frame: (cursor - in_off).max(0),
                            end_frame: cursor + out_off,
                            cut_frame: cursor,
                            has_outgoing_clip: has_out,
                            has_incoming_clip: false,
                        });
                        pending_head_tr = Some(tr_idx);
                    } else if item_schema.starts_with("Stack.") {
                        // Nested / Compound Clip!
                        let nested_seq_id = self.parse_nested_stack(item, seq_fps);
                        let (in_frame, tl_dur, clip_fps) =
                            if let Some((sr_start, sr_dur)) =
                                item.get("source_range").and_then(parse_range)
                            {
                                let cfps = fps_from_rate(sr_start.rate);
                                (
                                    sr_start.to_frames_at(cfps).max(0),
                                    sr_dur.to_frames_at(seq_fps).max(1),
                                    cfps,
                                )
                            } else {
                                let ndur = self
                                    .sequences
                                    .iter()
                                    .find(|s| s.id == nested_seq_id)
                                    .map(|s| s.duration_frames.max(1))
                                    .unwrap_or(1);
                                (0, ndur, seq_fps)
                            };
                        let start_frame = cursor;
                        let end_frame = cursor + tl_dur;
                        cursor = end_frame;
                        let out_frame = in_frame + tl_dur;

                        let clip_name = item
                            .get("name")
                            .and_then(|s| s.as_str())
                            .filter(|s| !s.is_empty())
                            .unwrap_or("Compound Clip")
                            .to_string();
                        let clip_enabled =
                            item.get("enabled").and_then(|b| b.as_bool()).unwrap_or(true);
                        let (motion, crop, blend_mode, flip_h, flip_v, opacity, opacity_keyframes) =
                            parse_resolve_video_effects(item, in_frame);
                        let label_color_index = resolve_clip_label(item);
                        let markers = parse_otio_markers(item, clip_fps);

                        let head_transition_idx = pending_head_tr.take();
                        if let Some(ti) = head_transition_idx
                            && let Some(tr_mut) = transitions.get_mut(ti)
                        {
                            tr_mut.has_incoming_clip = true;
                        }

                        let xml_id = self.next_clip_id("vnest");
                        if let Some(lg) = resolve_link_group_id(item) {
                            link_groups_map.entry(lg).or_default().push(xml_id.clone());
                        }
                        clips.push(VideoClipItemIr {
                            xml_id,
                            name: clip_name,
                            media_id: String::new(),
                            nested_sequence_id: Some(nested_seq_id),
                            is_adjustment_layer: false,
                            frame_rate: clip_fps,
                            start_frame,
                            end_frame,
                            in_frame,
                            out_frame,
                            enabled: clip_enabled,
                            motion,
                            crop,
                            blend_mode,
                            flip_horizontal: flip_h,
                            flip_vertical: flip_v,
                            label_color_index,
                            opacity,
                            opacity_keyframes,
                            speed: 1.0,
                            reverse: false,
                            time_remap_keyframes: Vec::new(),
                            markers,
                            head_transition_idx,
                            tail_transition_idx: None,
                        });
                    } else if item_schema.starts_with("Clip.") {
                        let Some((src_start, src_dur)) =
                            item.get("source_range").and_then(parse_range)
                        else {
                            continue;
                        };
                        let clip_fps = fps_from_rate(src_start.rate);
                        let tl_dur = src_dur.to_frames_at(seq_fps).max(1);
                        let start_frame = cursor;
                        let end_frame = cursor + tl_dur;
                        cursor = end_frame;

                        let raw_name = item.get("name").and_then(|s| s.as_str()).unwrap_or("");
                        let is_adj = raw_name.eq_ignore_ascii_case("Adjustment Clip")
                            || item
                                .get("effects")
                                .and_then(|e| e.as_array())
                                .map(|arr| {
                                    arr.iter().any(|ef| {
                                        ef.get("metadata")
                                            .and_then(|m| m.get("Resolve_OTIO"))
                                            .and_then(|rm| rm.get("Type"))
                                            .and_then(|v| v.as_i64())
                                            == Some(74)
                                    })
                                })
                                .unwrap_or(false);

                        if is_adj {
                            let clip_enabled =
                                item.get("enabled").and_then(|b| b.as_bool()).unwrap_or(true);
                            let xml_id = self.next_clip_id("vadj");
                            let head_transition_idx = pending_head_tr.take();
                            if let Some(ti) = head_transition_idx
                                && let Some(tr_mut) = transitions.get_mut(ti)
                            {
                                tr_mut.has_incoming_clip = true;
                            }
                            clips.push(VideoClipItemIr {
                                xml_id,
                                name: "Adjustment Layer".to_string(),
                                media_id: String::new(),
                                nested_sequence_id: None,
                                is_adjustment_layer: true,
                                frame_rate: clip_fps,
                                start_frame,
                                end_frame,
                                in_frame: 0,
                                out_frame: tl_dur,
                                enabled: clip_enabled,
                                motion: VideoMotionIr::default(),
                                crop: VideoCropIr::default(),
                                blend_mode: None,
                                flip_horizontal: false,
                                flip_vertical: false,
                                label_color_index: resolve_clip_label(item),
                                opacity: 100.0,
                                opacity_keyframes: Vec::new(),
                                speed: 1.0,
                                reverse: false,
                                time_remap_keyframes: Vec::new(),
                                markers: parse_otio_markers(item, clip_fps),
                                head_transition_idx,
                                tail_transition_idx: None,
                            });
                            continue;
                        }

                        let Some(mref) = extract_active_media_ref(item) else {
                            pending_head_tr = None;
                            continue;
                        };
                        let ref_schema = mref
                            .get("OTIO_SCHEMA")
                            .and_then(|s| s.as_str())
                            .unwrap_or("");
                        if !ref_schema.starts_with("ExternalReference.") {
                            pending_head_tr = None;
                            continue;
                        }
                        let Some(raw_url) = mref.get("target_url").and_then(|s| s.as_str()) else {
                            pending_head_tr = None;
                            continue;
                        };

                        let decoded = decode_pathurl(raw_url);
                        let mapped_path = apply_path_mappings(&decoded, self.mappings);
                        let clip_name = item
                            .get("name")
                            .and_then(|s| s.as_str())
                            .filter(|s| !s.is_empty())
                            .map(|s| s.to_string())
                            .unwrap_or_else(|| {
                                mapped_path
                                    .rsplit(['/', '\\'])
                                    .next()
                                    .unwrap_or("Clip")
                                    .to_string()
                            });

                        let (avail_start_secs, media_fps, avail_dur_media_frames) = mref
                            .get("available_range")
                            .and_then(parse_range)
                            .map(|(s, d)| {
                                let mfps = fps_from_rate(d.rate);
                                (s.secs(), mfps, d.to_frames_at(mfps).max(1))
                            })
                            .unwrap_or((0.0, clip_fps, src_dur.to_frames_at(clip_fps).max(1)));

                        let src_offset_secs = (src_start.secs() - avail_start_secs).max(0.0);
                        let mut in_frame = (src_offset_secs * clip_fps.fps_f64()).round() as i64;
                        let mut out_frame = in_frame + src_dur.to_frames_at(clip_fps).max(1);

                        let (speed, reverse, time_remap_keyframes) =
                            self.parse_otio_time_effects(
                                item,
                                src_offset_secs,
                                src_dur.secs(),
                                clip_fps,
                                &mut in_frame,
                                &mut out_frame,
                            );

                        let media_id = mapped_path.clone();
                        if let Some(existing) = self.media_map.get_mut(&media_id) {
                            existing.has_video = true;
                            existing.duration_frames =
                                existing.duration_frames.max(avail_dur_media_frames);
                        } else {
                            self.media_order.push(media_id.clone());
                            self.media_map.insert(
                                media_id.clone(),
                                MediaAsset {
                                    id: media_id.clone(),
                                    name: clip_name.clone(),
                                    file_path: mapped_path,
                                    frame_rate: media_fps,
                                    duration_frames: avail_dur_media_frames.max(out_frame),
                                    has_video: true,
                                    width: self.default_width,
                                    height: self.default_height,
                                    has_audio: false,
                                    audio_channels: 2,
                                    audio_sample_rate: 48_000,
                                    drop_frame: false,
                                },
                            );
                        }

                        let (motion, crop, blend_mode, flip_h, flip_v, opacity, opacity_keyframes) =
                            parse_resolve_video_effects(item, in_frame);
                        let label_color_index = resolve_clip_label(item);
                        let markers = parse_otio_markers(item, clip_fps);
                        let clip_enabled =
                            item.get("enabled").and_then(|b| b.as_bool()).unwrap_or(true);

                        let head_transition_idx = pending_head_tr.take();
                        if let Some(ti) = head_transition_idx
                            && let Some(tr_mut) = transitions.get_mut(ti)
                        {
                            tr_mut.has_incoming_clip = true;
                        }

                        let xml_id = self.next_clip_id("v");
                        if let Some(lg) = resolve_link_group_id(item) {
                            link_groups_map.entry(lg).or_default().push(xml_id.clone());
                        }
                        clips.push(VideoClipItemIr {
                            xml_id,
                            name: clip_name,
                            media_id,
                            nested_sequence_id: None,
                            is_adjustment_layer: false,
                            frame_rate: clip_fps,
                            start_frame,
                            end_frame,
                            in_frame,
                            out_frame,
                            enabled: clip_enabled,
                            motion,
                            crop,
                            blend_mode,
                            flip_horizontal: flip_h,
                            flip_vertical: flip_v,
                            label_color_index,
                            opacity,
                            opacity_keyframes,
                            speed,
                            reverse,
                            time_remap_keyframes,
                            markers,
                            head_transition_idx,
                            tail_transition_idx: None,
                        });
                    }
                }

                video_tracks.push(VideoTrackIr {
                    index: t_idx,
                    enabled,
                    locked,
                    clips,
                    transitions,
                });
            } else if kind.eq_ignore_ascii_case("Audio") {
                let t_idx = audio_tracks.len();
                let mut clips: Vec<AudioClipItemIr> = Vec::new();
                let mut transitions: Vec<TransitionIr> = Vec::new();
                let mut cursor: i64 = 0;
                let mut pending_head_tr: Option<usize> = None;

                for item in &children {
                    let item_schema = item
                        .get("OTIO_SCHEMA")
                        .and_then(|s| s.as_str())
                        .unwrap_or("");

                    if item_schema.starts_with("Gap.") {
                        if let Some((_, dur)) = item.get("source_range").and_then(parse_range) {
                            cursor += dur.to_frames_at(seq_fps).max(0);
                        }
                        pending_head_tr = None;
                    } else if item_schema.starts_with("Transition.") {
                        let in_off = item
                            .get("in_offset")
                            .and_then(RationalTime::from_json)
                            .map(|rt| rt.to_frames_at(seq_fps))
                            .unwrap_or(0)
                            .max(0);
                        let out_off = item
                            .get("out_offset")
                            .and_then(RationalTime::from_json)
                            .map(|rt| rt.to_frames_at(seq_fps))
                            .unwrap_or(0)
                            .max(0);
                        let tr_name = item
                            .get("name")
                            .and_then(|s| s.as_str())
                            .unwrap_or("");
                        let tr_type = item
                            .get("transition_type")
                            .and_then(|s| s.as_str())
                            .unwrap_or("");
                        if !is_otio_audio_crossfade(tr_name, tr_type) {
                            let label = if !tr_name.is_empty() { tr_name } else { tr_type };
                            self.warn_once(
                                &format!("otio-atr:{label}"),
                                "AUDIO_TRANSITION_FALLBACK",
                                format!(
                                    "OTIO audio transition '{label}' was mapped to Premiere Constant Power."
                                ),
                            );
                        }
                        let tr_idx = transitions.len();
                        let has_out = if let Some(prev) = clips.last_mut()
                            && (prev.end_frame - cursor).abs() <= 1
                        {
                            prev.tail_transition_idx = Some(tr_idx);
                            true
                        } else {
                            false
                        };
                        transitions.push(TransitionIr {
                            name: "Constant Power".to_string(),
                            effect_id: "Constant Power".to_string(),
                            start_frame: (cursor - in_off).max(0),
                            end_frame: cursor + out_off,
                            cut_frame: cursor,
                            has_outgoing_clip: has_out,
                            has_incoming_clip: false,
                        });
                        pending_head_tr = Some(tr_idx);
                    } else if item_schema.starts_with("Stack.") {
                        let nested_seq_id = self.parse_nested_stack(item, seq_fps);
                        let (in_frame, tl_dur, clip_fps) =
                            if let Some((sr_start, sr_dur)) =
                                item.get("source_range").and_then(parse_range)
                            {
                                let cfps = fps_from_rate(sr_start.rate);
                                (
                                    sr_start.to_frames_at(cfps).max(0),
                                    sr_dur.to_frames_at(seq_fps).max(1),
                                    cfps,
                                )
                            } else {
                                let ndur = self
                                    .sequences
                                    .iter()
                                    .find(|s| s.id == nested_seq_id)
                                    .map(|s| s.duration_frames.max(1))
                                    .unwrap_or(1);
                                (0, ndur, seq_fps)
                            };
                        let start_frame = cursor;
                        let end_frame = cursor + tl_dur;
                        cursor = end_frame;
                        let out_frame = in_frame + tl_dur;

                        let clip_name = item
                            .get("name")
                            .and_then(|s| s.as_str())
                            .filter(|s| !s.is_empty())
                            .unwrap_or("Compound Clip")
                            .to_string();
                        let clip_enabled =
                            item.get("enabled").and_then(|b| b.as_bool()).unwrap_or(true);
                        let (level, level_keyframes) = parse_resolve_audio_effects(item, in_frame);
                        let markers = parse_otio_markers(item, clip_fps);

                        let head_transition_idx = pending_head_tr.take();
                        if let Some(ti) = head_transition_idx
                            && let Some(tr_mut) = transitions.get_mut(ti)
                        {
                            tr_mut.has_incoming_clip = true;
                        }

                        let xml_id = self.next_clip_id("anest");
                        if let Some(lg) = resolve_link_group_id(item) {
                            link_groups_map.entry(lg).or_default().push(xml_id.clone());
                        }
                        clips.push(AudioClipItemIr {
                            xml_id,
                            name: clip_name,
                            media_id: String::new(),
                            nested_sequence_id: Some(nested_seq_id),
                            frame_rate: clip_fps,
                            start_frame,
                            end_frame,
                            in_frame,
                            out_frame,
                            enabled: clip_enabled,
                            source_channel_index: 1,
                            channel_count: 2,
                            level,
                            level_keyframes,
                            pan: 0.0,
                            speed: 1.0,
                            reverse: false,
                            markers,
                            head_transition_idx,
                            tail_transition_idx: None,
                        });
                    } else if item_schema.starts_with("Clip.") {
                        let Some((src_start, src_dur)) =
                            item.get("source_range").and_then(parse_range)
                        else {
                            continue;
                        };
                        let clip_fps = fps_from_rate(src_start.rate);
                        let tl_dur = src_dur.to_frames_at(seq_fps).max(1);
                        let start_frame = cursor;
                        let end_frame = cursor + tl_dur;
                        cursor = end_frame;

                        let Some(mref) = extract_active_media_ref(item) else {
                            pending_head_tr = None;
                            continue;
                        };
                        let Some(raw_url) = mref.get("target_url").and_then(|s| s.as_str()) else {
                            pending_head_tr = None;
                            continue;
                        };

                        let decoded = decode_pathurl(raw_url);
                        let mapped_path = apply_path_mappings(&decoded, self.mappings);
                        let clip_name = item
                            .get("name")
                            .and_then(|s| s.as_str())
                            .filter(|s| !s.is_empty())
                            .map(|s| s.to_string())
                            .unwrap_or_else(|| {
                                mapped_path
                                    .rsplit(['/', '\\'])
                                    .next()
                                    .unwrap_or("Audio")
                                    .to_string()
                            });

                        let (avail_start_secs, media_fps, avail_dur_media_frames) = mref
                            .get("available_range")
                            .and_then(parse_range)
                            .map(|(s, d)| {
                                let mfps = fps_from_rate(d.rate);
                                (s.secs(), mfps, d.to_frames_at(mfps).max(1))
                            })
                            .unwrap_or((0.0, clip_fps, src_dur.to_frames_at(clip_fps).max(1)));

                        let in_frame =
                            ((src_start.secs() - avail_start_secs).max(0.0) * clip_fps.fps_f64())
                                .round() as i64;
                        let out_frame = in_frame + src_dur.to_frames_at(clip_fps).max(1);
                        let ch_count = resolve_audio_channels(item).unwrap_or(2);

                        let media_id = mapped_path.clone();
                        if let Some(existing) = self.media_map.get_mut(&media_id) {
                            existing.has_audio = true;
                            existing.audio_channels = ch_count;
                            existing.duration_frames =
                                existing.duration_frames.max(avail_dur_media_frames);
                        } else {
                            self.media_order.push(media_id.clone());
                            self.media_map.insert(
                                media_id.clone(),
                                MediaAsset {
                                    id: media_id.clone(),
                                    name: clip_name.clone(),
                                    file_path: mapped_path,
                                    frame_rate: media_fps,
                                    duration_frames: avail_dur_media_frames.max(out_frame),
                                    has_video: false,
                                    width: self.default_width,
                                    height: self.default_height,
                                    has_audio: true,
                                    audio_channels: ch_count,
                                    audio_sample_rate: 48_000,
                                    drop_frame: false,
                                },
                            );
                        }

                        let mut dummy_in = in_frame;
                        let mut dummy_out = out_frame;
                        let (speed, reverse, _) = self.parse_otio_time_effects(
                            item,
                            (src_start.secs() - avail_start_secs).max(0.0),
                            src_dur.secs(),
                            clip_fps,
                            &mut dummy_in,
                            &mut dummy_out,
                        );
                        let (level, level_keyframes) = parse_resolve_audio_effects(item, in_frame);
                        let markers = parse_otio_markers(item, clip_fps);
                        let clip_enabled =
                            item.get("enabled").and_then(|b| b.as_bool()).unwrap_or(true);

                        let head_transition_idx = pending_head_tr.take();
                        if let Some(ti) = head_transition_idx
                            && let Some(tr_mut) = transitions.get_mut(ti)
                        {
                            tr_mut.has_incoming_clip = true;
                        }

                        let xml_id = self.next_clip_id("a");
                        if let Some(lg) = resolve_link_group_id(item) {
                            link_groups_map.entry(lg).or_default().push(xml_id.clone());
                        }
                        clips.push(AudioClipItemIr {
                            xml_id,
                            name: clip_name,
                            media_id,
                            nested_sequence_id: None,
                            frame_rate: clip_fps,
                            start_frame,
                            end_frame,
                            in_frame,
                            out_frame,
                            enabled: clip_enabled,
                            source_channel_index: 1,
                            channel_count: ch_count,
                            level,
                            level_keyframes,
                            pan: 0.0,
                            speed,
                            reverse,
                            markers,
                            head_transition_idx,
                            tail_transition_idx: None,
                        });
                    }
                }

                audio_tracks.push(AudioTrackIr {
                    index: t_idx,
                    enabled,
                    locked,
                    clips,
                    transitions,
                });
            }
        }

        let links: Vec<LinkGroupIr> = link_groups_map
            .into_values()
            .filter(|ids| ids.len() >= 2)
            .map(|clip_xml_ids| LinkGroupIr { clip_xml_ids })
            .collect();

        let mut markers = extra_markers;
        markers.extend(parse_otio_markers(tracks_stack, seq_fps));

        let max_end = video_tracks
            .iter()
            .flat_map(|t| t.clips.iter().map(|c| c.end_frame))
            .chain(
                audio_tracks
                    .iter()
                    .flat_map(|t| t.clips.iter().map(|c| c.end_frame)),
            )
            .max()
            .unwrap_or(0);

        SequenceIr {
            id: seq_id,
            name: seq_name,
            frame_rate: seq_fps,
            width: self.default_width,
            height: self.default_height,
            duration_frames: max_end.max(1),
            start_timecode_frames: start_tc_frames,
            drop_frame: false,
            audio_sample_rate: 48_000,
            video_tracks,
            audio_tracks,
            captions: Vec::new(),
            links,
            markers,
        }
    }

    fn parse_otio_time_effects(
        &mut self,
        clip: &Value,
        in_src_secs: f64,
        tl_dur_secs: f64,
        clip_fps: FrameRate,
        in_frame: &mut i64,
        out_frame: &mut i64,
    ) -> (f64, bool, Vec<TimeRemapKeyframe>) {
        let mut speed = 1.0;
        let mut reverse = false;
        let mut remap_kfs: Vec<TimeRemapKeyframe> = Vec::new();

        let Some(effects) = clip.get("effects").and_then(|e| e.as_array()) else {
            return (speed, reverse, remap_kfs);
        };

        for eff in effects {
            let schema = eff
                .get("OTIO_SCHEMA")
                .and_then(|s| s.as_str())
                .unwrap_or("");
            if schema.starts_with("LinearTimeWarp.") {
                if let Some(ts) = eff.get("time_scalar").and_then(|v| v.as_f64())
                    && ts.abs() > 1e-4
                {
                    speed = ts.abs();
                    reverse = ts < 0.0;
                }
            } else if schema.starts_with("FreezeFrame.") {
                let end_ticks =
                    clip_fps.frames_to_ticks((*out_frame).max(*in_frame + 1) + 1_000_000);
                remap_kfs = vec![
                    TimeRemapKeyframe {
                        clip_ticks: 0,
                        source_secs: in_src_secs.max(0.0),
                    },
                    TimeRemapKeyframe {
                        clip_ticks: end_ticks,
                        source_secs: in_src_secs.max(0.0),
                    },
                ];
                speed = 1.0;
                reverse = false;
            } else if schema.starts_with("TimeEffect.") {
                if let Some(rm) = eff.get("metadata").and_then(|m| m.get("Resolve_OTIO")) {
                    // Check for variable speed ramp Key Frames: [[clip_sec, src_sec, ...], ...]
                    if let Some(kf_arr) = rm.get("Key Frames").and_then(|k| k.as_array()) {
                        let mut pts: Vec<(f64, f64)> = Vec::new();
                        for entry in kf_arr {
                            if let Some(arr) = entry.as_array()
                                && arr.len() >= 2
                                && let (Some(ct), Some(st)) = (arr[0].as_f64(), arr[1].as_f64())
                            {
                                pts.push((ct.max(0.0), st.max(0.0)));
                            }
                        }
                        if pts.len() >= 2 {
                            pts.sort_by(|a, b| a.0.total_cmp(&b.0));
                            // Find the clip-time corresponding to `in_src_secs` via piecewise linear inversion
                            let in_clip_secs = invert_time_curve(&pts, in_src_secs);
                            let fps_f = clip_fps.fps_f64();
                            let new_in = (in_clip_secs * fps_f).round() as i64;
                            let dur_f = (tl_dur_secs * fps_f).round().max(1.0) as i64;
                            *in_frame = new_in.max(0);
                            *out_frame = *in_frame + dur_f;

                            // Ensure an explicit keyframe at in_clip_secs for clean Premiere ramp alignment
                            let has_in_pt = pts.iter().any(|(ct, _)| (ct - in_clip_secs).abs() < 1e-3);
                            if !has_in_pt && in_clip_secs > 1e-4 {
                                pts.push((in_clip_secs, in_src_secs));
                                pts.sort_by(|a, b| a.0.total_cmp(&b.0));
                            }

                            remap_kfs = pts
                                .into_iter()
                                .map(|(ct, st)| TimeRemapKeyframe {
                                    clip_ticks: (ct * TICKS_PER_SECOND as f64).round() as i64,
                                    source_secs: st,
                                })
                                .collect();
                            remap_kfs.dedup_by_key(|k| k.clip_ticks);
                            speed = 1.0;
                            continue;
                        }
                    }
                    if let Some(sr) = rm.get("Speed Ratio").and_then(|v| v.as_f64())
                        && sr.abs() > 1e-4
                    {
                        speed = sr.abs();
                        reverse = sr < 0.0;
                    }
                }
            } else if !schema.is_empty() {
                // Only warn for non-Resolve-intrinsic effects
                let is_resolve_known = eff
                    .get("metadata")
                    .and_then(|m| m.get("Resolve_OTIO"))
                    .and_then(|rm| rm.get("Effect Name"))
                    .and_then(|s| s.as_str())
                    .map(|en| {
                        matches!(
                            en,
                            "Transform"
                                | "Composite"
                                | "Cropping"
                                | "Dynamic Zoom"
                                | "Fairlight Clip Volume and Fades"
                                | "Volume"
                        )
                    })
                    .unwrap_or(false);
                if !is_resolve_known {
                    let ename = eff
                        .get("effect_name")
                        .and_then(|s| s.as_str())
                        .filter(|s| !s.is_empty())
                        .unwrap_or(schema);
                    self.warn_once(
                        ename,
                        "UNSUPPORTED_OTIO_EFFECT",
                        format!("OTIO effect '{ename}' is not mapped in Premiere."),
                    );
                }
            }
        }

        (speed, reverse, remap_kfs)
    }
}

/// Piecewise-linear inversion of Resolve OTIO `TimeEffect.1` curve `[(clip_sec, src_sec)]`:
/// given a target `src_sec`, returns the corresponding `clip_sec`.
fn invert_time_curve(pts: &[(f64, f64)], target_src_secs: f64) -> f64 {
    if pts.len() < 2 {
        return target_src_secs.max(0.0);
    }
    for win in pts.windows(2) {
        let (c0, s0) = win[0];
        let (c1, s1) = win[1];
        let lo = s0.min(s1);
        let hi = s0.max(s1);
        if target_src_secs >= lo - 1e-6 && target_src_secs <= hi + 1e-6 {
            let ds = s1 - s0;
            if ds.abs() < 1e-9 {
                return c0;
            }
            let t = ((target_src_secs - s0) / ds).clamp(0.0, 1.0);
            return c0 + t * (c1 - c0);
        }
    }
    if target_src_secs <= pts[0].1 {
        pts[0].0
    } else {
        pts[pts.len() - 1].0
    }
}

fn resolve_clip_label(node: &Value) -> Option<u8> {
    let rm = node.get("metadata")?.get("Resolve_OTIO")?;
    let color = rm
        .get("Clip Color")
        .or_else(|| rm.get("Color"))
        .and_then(|s| s.as_str())?;
    map_label_color_name(color)
}

fn parse_resolve_kf_map(param: &Value, in_frame: i64) -> Vec<(i64, f64, bool)> {
    let Some(obj) = param.get("Key Frames").and_then(|k| k.as_object()) else {
        return Vec::new();
    };
    let mut out: Vec<(i64, f64, bool)> = obj
        .iter()
        .filter_map(|(k, v)| {
            let rel_f: i64 = k.parse().ok()?;
            // Skip Resolve's sentinel negative keyframes far outside clip bounds (e.g. -107984)
            if in_frame + rel_f < 0 {
                return None;
            }
            let val = v.get("Value")?.as_f64()?;
            let ease = v.get("InBez").is_some() || v.get("OutBez").is_some();
            Some((in_frame + rel_f, val, ease))
        })
        .collect();
    out.sort_by_key(|(f, _, _)| *f);
    out
}

#[allow(clippy::type_complexity)]
fn parse_resolve_video_effects(
    clip: &Value,
    in_frame: i64,
) -> (
    VideoMotionIr,
    VideoCropIr,
    Option<String>,
    bool,
    bool,
    f64,
    Vec<ScalarKeyframe>,
) {
    let mut motion = VideoMotionIr::default();
    let mut crop = VideoCropIr::default();
    let mut blend_mode: Option<String> = None;
    let mut flip_h = false;
    let mut flip_v = false;
    let mut opacity = 100.0;
    let mut opacity_keyframes: Vec<ScalarKeyframe> = Vec::new();

    let Some(effects) = clip.get("effects").and_then(|e| e.as_array()) else {
        return (motion, crop, blend_mode, flip_h, flip_v, opacity, opacity_keyframes);
    };

    let mut pan_kfs: Vec<(i64, f64, bool)> = Vec::new();
    let mut tilt_kfs: Vec<(i64, f64, bool)> = Vec::new();

    for eff in effects {
        let Some(rm) = eff.get("metadata").and_then(|m| m.get("Resolve_OTIO")) else {
            continue;
        };
        if rm.get("Enabled").and_then(|b| b.as_bool()) == Some(false) {
            continue;
        }
        let ename = rm.get("Effect Name").and_then(|s| s.as_str()).unwrap_or("");
        let Some(params) = rm.get("Parameters").and_then(|p| p.as_array()) else {
            continue;
        };

        match ename {
            "Transform" => {
                for p in params {
                    let pid = p.get("Parameter ID").and_then(|s| s.as_str()).unwrap_or("");
                    let pval = p.get("Parameter Value").and_then(|v| v.as_f64());
                    let kfs = parse_resolve_kf_map(p, in_frame);
                    match pid {
                        "transformationZoomX" => {
                            if let Some(v) = pval {
                                if v < 0.0 {
                                    flip_h = true;
                                }
                                motion.scale = v.abs() * 100.0;
                            }
                            if kfs.len() >= 2 {
                                motion.scale_keyframes = kfs
                                    .into_iter()
                                    .map(|(f, v, ease)| ScalarKeyframe {
                                        frame: f,
                                        value: v.abs() * 100.0,
                                        ease,
                                    })
                                    .collect();
                            }
                        }
                        "transformationZoomY" => {
                            if let Some(v) = pval
                                && v < 0.0
                            {
                                flip_v = true;
                            }
                        }
                        "transformationFlipH" => {
                            if p.get("Parameter Value").and_then(|v| v.as_bool()) == Some(true)
                                || pval.map(|v| v > 0.5).unwrap_or(false)
                            {
                                flip_h = true;
                            }
                        }
                        "transformationFlipV" => {
                            if p.get("Parameter Value").and_then(|v| v.as_bool()) == Some(true)
                                || pval.map(|v| v > 0.5).unwrap_or(false)
                            {
                                flip_v = true;
                            }
                        }
                        "transformationPan" => {
                            if let Some(v) = pval {
                                motion.center_x = v;
                            }
                            if !kfs.is_empty() {
                                pan_kfs = kfs;
                            }
                        }
                        "transformationTilt" => {
                            // Resolve OTIO Tilt is +Y up; Premiere / FCP7 Center Y is +Y down.
                            if let Some(v) = pval {
                                motion.center_y = -v;
                            }
                            if !kfs.is_empty() {
                                tilt_kfs = kfs.into_iter().map(|(f, v, e)| (f, -v, e)).collect();
                            }
                        }
                        "transformationRotationAngle" => {
                            if let Some(v) = pval {
                                motion.rotation = -v;
                            }
                            if kfs.len() >= 2 {
                                motion.rotation_keyframes = kfs
                                    .into_iter()
                                    .map(|(f, v, ease)| ScalarKeyframe {
                                        frame: f,
                                        value: -v,
                                        ease,
                                    })
                                    .collect();
                            }
                        }
                        _ => {}
                    }
                }
            }
            "Cropping" => {
                for p in params {
                    let pid = p.get("Parameter ID").and_then(|s| s.as_str()).unwrap_or("");
                    let v = p
                        .get("Parameter Value")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(0.0);
                    let pct = if v <= 1.0 { v * 100.0 } else { v }.clamp(0.0, 100.0);
                    match pid {
                        "cropLeft" => crop.left = pct,
                        "cropRight" => crop.right = pct,
                        "cropTop" => crop.top = pct,
                        "cropBottom" => crop.bottom = pct,
                        _ => {}
                    }
                }
            }
            "Composite" => {
                for p in params {
                    match p.get("Parameter ID").and_then(|s| s.as_str()).unwrap_or("") {
                        "opacity" => {
                            if let Some(v) = p.get("Parameter Value").and_then(|v| v.as_f64()) {
                                opacity = v.clamp(0.0, 100.0);
                            }
                            let kfs = parse_resolve_kf_map(p, in_frame);
                            if kfs.len() >= 2 {
                                opacity_keyframes = kfs
                                    .into_iter()
                                    .map(|(f, v, ease)| ScalarKeyframe {
                                        frame: f,
                                        value: v.clamp(0.0, 100.0),
                                        ease,
                                    })
                                    .collect();
                            }
                        }
                        "compositeMode" => {
                            if let Some(m) = p.get("Parameter Value").and_then(|v| v.as_str())
                                && !m.eq_ignore_ascii_case("normal")
                            {
                                blend_mode = Some(m.to_string());
                            }
                        }
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }

    // Merge Pan & Tilt keyframes onto a unified frame axis when animated
    if pan_kfs.len() >= 2 || tilt_kfs.len() >= 2 {
        let mut frames: BTreeMap<i64, (Option<f64>, Option<f64>, bool)> = BTreeMap::new();
        for (f, x, ease) in &pan_kfs {
            let entry = frames.entry(*f).or_insert((None, None, false));
            entry.0 = Some(*x);
            entry.2 |= *ease;
        }
        for (f, y, ease) in &tilt_kfs {
            let entry = frames.entry(*f).or_insert((None, None, false));
            entry.1 = Some(*y);
            entry.2 |= *ease;
        }
        let mut last_x = motion.center_x;
        let mut last_y = motion.center_y;
        motion.center_keyframes = frames
            .into_iter()
            .map(|(f, (ox, oy, ease))| {
                if let Some(x) = ox {
                    last_x = x;
                }
                if let Some(y) = oy {
                    last_y = y;
                }
                PointKeyframe {
                    frame: f,
                    x: last_x,
                    y: last_y,
                    ease,
                }
            })
            .collect();
    }

    (motion, crop, blend_mode, flip_h, flip_v, opacity, opacity_keyframes)
}

fn parse_resolve_audio_effects(clip: &Value, in_frame: i64) -> (f64, Vec<ScalarKeyframe>) {
    let mut level = 1.0;
    let mut level_keyframes: Vec<ScalarKeyframe> = Vec::new();

    let Some(effects) = clip.get("effects").and_then(|e| e.as_array()) else {
        return (level, level_keyframes);
    };

    for eff in effects {
        let Some(rm) = eff.get("metadata").and_then(|m| m.get("Resolve_OTIO")) else {
            continue;
        };
        if rm.get("Enabled").and_then(|b| b.as_bool()) == Some(false) {
            continue;
        }
        let ename = rm.get("Effect Name").and_then(|s| s.as_str()).unwrap_or("");
        if ename != "Fairlight Clip Volume and Fades" && ename != "Volume" {
            continue;
        }
        let Some(params) = rm.get("Parameters").and_then(|p| p.as_array()) else {
            continue;
        };
        for p in params {
            if p.get("Parameter ID").and_then(|s| s.as_str()) == Some("volume") {
                if let Some(db) = p.get("Parameter Value").and_then(|v| v.as_f64()) {
                    level = db_to_linear(db);
                }
                let kfs = parse_resolve_kf_map(p, in_frame);
                if !kfs.is_empty() {
                    level_keyframes = kfs
                        .into_iter()
                        .map(|(f, db, ease)| ScalarKeyframe {
                            frame: f,
                            value: db_to_linear(db),
                            ease,
                        })
                        .collect();
                }
            }
        }
    }

    (level, level_keyframes)
}

/// Parses an OpenTimelineIO (`.otio`) JSON timeline (e.g. DaVinci Resolve OTIO export)
/// into our canonical `ProjectIr`.
pub fn parse_otio_json(json_str: &str, mappings: &[PathMapping]) -> Result<ProjectIr> {
    let root: Value = serde_json::from_str(json_str)
        .map_err(|e| Error::InvalidInput(format!("Invalid OTIO JSON: {e}")))?;

    let schema = root
        .get("OTIO_SCHEMA")
        .and_then(|s| s.as_str())
        .unwrap_or("");
    if !schema.starts_with("Timeline.") {
        return Err(Error::InvalidInput(format!(
            "Expected OTIO Timeline schema, found '{schema}'."
        )));
    }

    let seq_name = root
        .get("name")
        .and_then(|s| s.as_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("OTIO Timeline")
        .to_string();

    // Determine sequence frame rate & start timecode
    let mut seq_fps = FrameRate::default();
    let mut start_tc_frames: i64 = 108_000;
    let mut found_rate = false;

    if let Some(gst) = root.get("global_start_time").and_then(RationalTime::from_json) {
        seq_fps = fps_from_rate(gst.rate);
        start_tc_frames = gst.value.round() as i64;
        found_rate = true;
    }

    // Check Resolve_OTIO metadata for resolution & frame rate hints
    let mut width: u32 = 1920;
    let mut height: u32 = 1080;
    if let Some(meta) = root.get("metadata")
        && let Some(resolve_meta) = meta.get("Resolve_OTIO")
    {
        if let Some(w) = resolve_meta
            .get("Timeline Resolution Width")
            .and_then(|v| v.as_u64().or_else(|| v.as_str()?.parse().ok()))
        {
            width = w as u32;
        }
        if let Some(h) = resolve_meta
            .get("Timeline Resolution Height")
            .and_then(|v| v.as_u64().or_else(|| v.as_str()?.parse().ok()))
        {
            height = h as u32;
        }
        if !found_rate
            && let Some(r) = resolve_meta
                .get("Timeline Frame Rate")
                .and_then(|v| v.as_f64().or_else(|| v.as_str()?.parse().ok()))
            && r > 0.0
        {
            seq_fps = fps_from_rate(r);
            start_tc_frames = seq_fps.timebase as i64 * 3600;
            found_rate = true;
        }
    }

    let tracks_stack = root
        .get("tracks")
        .ok_or_else(|| Error::InvalidInput("OTIO Timeline missing 'tracks' stack.".to_string()))?;
    let track_list = tracks_stack
        .get("children")
        .and_then(|c| c.as_array())
        .ok_or_else(|| Error::InvalidInput("OTIO tracks stack missing 'children'.".to_string()))?;

    // If global_start_time wasn't present, infer sequence FPS from first clip's source_range rate
    if !found_rate {
        'outer: for tr in track_list {
            if let Some(children) = tr.get("children").and_then(|c| c.as_array()) {
                for ch in children {
                    if let Some((st, _)) = ch.get("source_range").and_then(parse_range) {
                        seq_fps = fps_from_rate(st.rate);
                        start_tc_frames = seq_fps.timebase as i64 * 3600;
                        break 'outer;
                    }
                }
            }
        }
    }

    let root_markers = parse_otio_markers(&root, seq_fps);
    let mut state = OtioState::new(mappings, width, height);
    let main_seq = state.parse_stack_to_sequence(
        tracks_stack,
        "otio-seq-1".to_string(),
        seq_name.clone(),
        seq_fps,
        start_tc_frames,
        root_markers,
    );

    // Put main timeline first in `sequences` (so Premiere Root Bin shows it first),
    // followed by any nested Compound Clip sequences; `emit_prproj` topologically orders emission!
    let mut all_sequences = Vec::with_capacity(1 + state.sequences.len());
    all_sequences.push(main_seq);
    all_sequences.extend(state.sequences);

    let media: Vec<MediaAsset> = state
        .media_order
        .into_iter()
        .filter_map(|id| state.media_map.remove(&id))
        .collect();

    Ok(ProjectIr {
        name: seq_name,
        media,
        bins: Vec::new(),
        sequences: all_sequences,
        warnings: state.warnings,
    })
}

fn is_otio_cross_dissolve(name: &str, transition_type: &str) -> bool {
    let n = name.trim().to_ascii_lowercase();
    let t = transition_type.trim().to_ascii_lowercase();
    let name_ok = matches!(
        n.as_str(),
        "" | "cross dissolve" | "crossdissolve" | "smpte_dissolve" | "smpte dissolve"
    );
    let type_ok = matches!(
        t.as_str(),
        "" | "smpte_dissolve" | "cross dissolve" | "crossdissolve"
    );
    name_ok && type_ok
}

fn is_otio_audio_crossfade(name: &str, transition_type: &str) -> bool {
    let n = name.trim().to_ascii_lowercase();
    let t = transition_type.trim().to_ascii_lowercase();
    let name_ok = matches!(
        n.as_str(),
        "" | "constant power"
            | "crossfade"
            | "cross fade"
            | "audio crossfade"
            | "cross fade (+3db)"
            | "cross fade (0db)"
            | "smpte_dissolve"
    );
    let type_ok = matches!(t.as_str(), "" | "smpte_dissolve" | "constant power");
    name_ok && type_ok
}
