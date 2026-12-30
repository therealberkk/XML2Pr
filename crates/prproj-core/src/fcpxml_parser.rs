use crate::error::{Error, Result};
use crate::ir::*;
use crate::path_map::{apply_path_mappings, decode_pathurl, PathMapping};
use crate::time::{FrameRate, TICKS_PER_SECOND};
use quick_xml::events::Event;
use quick_xml::Reader;
use std::collections::{BTreeMap, HashMap, HashSet};

#[derive(Debug, Clone)]
struct FcpNode {
    tag: String,
    attrs: HashMap<String, String>,
    children: Vec<FcpNode>,
}

impl FcpNode {
    fn attr(&self, key: &str) -> Option<&str> {
        self.attrs.get(key).map(|s| s.as_str())
    }

    fn child(&self, tag: &str) -> Option<&FcpNode> {
        self.children.iter().find(|c| c.tag == tag)
    }

    fn children_named<'a>(&'a self, tag: &'a str) -> impl Iterator<Item = &'a FcpNode> {
        self.children.iter().filter(move |c| c.tag == tag)
    }
}

fn parse_dom(xml: &str) -> Result<FcpNode> {
    let mut reader = Reader::from_str(xml);
    reader.config_mut().trim_text(true);
    let mut stack: Vec<FcpNode> = Vec::new();
    let mut root: Option<FcpNode> = None;

    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => {
                let tag = String::from_utf8_lossy(e.name().as_ref()).to_string();
                let mut attrs = HashMap::new();
                for a in e.attributes().flatten() {
                    let k = String::from_utf8_lossy(a.key.as_ref()).to_string();
                    let v = a.unescape_value().unwrap_or_default().to_string();
                    attrs.insert(k, v);
                }
                stack.push(FcpNode {
                    tag,
                    attrs,
                    children: Vec::new(),
                });
            }
            Ok(Event::Empty(e)) => {
                let tag = String::from_utf8_lossy(e.name().as_ref()).to_string();
                let mut attrs = HashMap::new();
                for a in e.attributes().flatten() {
                    let k = String::from_utf8_lossy(a.key.as_ref()).to_string();
                    let v = a.unescape_value().unwrap_or_default().to_string();
                    attrs.insert(k, v);
                }
                let node = FcpNode {
                    tag,
                    attrs,
                    children: Vec::new(),
                };
                if let Some(parent) = stack.last_mut() {
                    parent.children.push(node);
                } else {
                    root = Some(node);
                }
            }
            Ok(Event::End(_)) => {
                if let Some(node) = stack.pop() {
                    if let Some(parent) = stack.last_mut() {
                        parent.children.push(node);
                    } else {
                        root = Some(node);
                    }
                }
            }
            Ok(Event::Eof) => break,
            Err(e) => return Err(Error::InvalidInput(format!("Invalid FCPXML: {e}"))),
            _ => {}
        }
    }

    root.ok_or_else(|| Error::InvalidInput("Empty FCPXML document.".to_string()))
}

/// Parses an FCPXML rational time string such as `"1001/30000s"`, `"10s"`, `"0s"` into seconds.
fn parse_fcpxml_secs(s: &str) -> f64 {
    let trimmed = s.trim().trim_end_matches('s');
    if let Some((num, den)) = trimmed.split_once('/') {
        let n: f64 = num.trim().parse().unwrap_or(0.0);
        let d: f64 = den.trim().parse().unwrap_or(1.0);
        if d.abs() > 1e-12 {
            return n / d;
        }
    }
    trimmed.parse().unwrap_or(0.0)
}

fn fps_from_frame_duration(fd: &str) -> FrameRate {
    let secs = parse_fcpxml_secs(fd);
    if secs <= 0.0 {
        return FrameRate::default();
    }
    let rate = 1.0 / secs;
    if (rate - 23.976).abs() < 0.03 {
        FrameRate::new(24, true)
    } else if (rate - 24.0).abs() < 0.03 {
        FrameRate::new(24, false)
    } else if (rate - 25.0).abs() < 0.03 {
        FrameRate::new(25, false)
    } else if (rate - 29.97).abs() < 0.03 {
        FrameRate::new(30, true)
    } else if (rate - 30.0).abs() < 0.03 {
        FrameRate::new(30, false)
    } else if (rate - 50.0).abs() < 0.03 {
        FrameRate::new(50, false)
    } else if (rate - 59.94).abs() < 0.03 {
        FrameRate::new(60, true)
    } else if (rate - 60.0).abs() < 0.03 {
        FrameRate::new(60, false)
    } else {
        FrameRate::new(rate.round().max(1.0) as u32, false)
    }
}

#[derive(Debug, Clone)]
struct FormatResource {
    width: u32,
    height: u32,
    frame_rate: FrameRate,
}

#[derive(Debug, Clone)]
struct AssetResource {
    name: String,
    file_path: String,
    frame_rate: FrameRate,
    duration_secs: f64,
    start_secs: f64,
    has_video: bool,
    has_audio: bool,
    width: u32,
    height: u32,
    audio_channels: u32,
    audio_sample_rate: u32,
}

struct FcpxmlState {
    formats: HashMap<String, FormatResource>,
    assets: HashMap<String, AssetResource>,
    compound_nodes: HashMap<String, FcpNode>,
    media_map: HashMap<String, MediaAsset>,
    media_order: Vec<String>,
    sequences: Vec<SequenceIr>,
    nested_by_res_id: HashMap<String, String>,
    warnings: Vec<ConversionWarning>,
    warned_keys: HashSet<String>,
    clip_counter: usize,
    seq_counter: usize,
}

impl FcpxmlState {
    fn new() -> Self {
        Self {
            formats: HashMap::new(),
            assets: HashMap::new(),
            compound_nodes: HashMap::new(),
            media_map: HashMap::new(),
            media_order: Vec::new(),
            sequences: Vec::new(),
            nested_by_res_id: HashMap::new(),
            warnings: Vec::new(),
            warned_keys: HashSet::new(),
            clip_counter: 0,
            seq_counter: 0,
        }
    }

    fn warn_once(&mut self, key: &str, code: &str, message: String) {
        if self.warned_keys.insert(key.to_string()) {
            self.warnings.push(ConversionWarning {
                code: code.to_string(),
                message,
            });
        }
    }

    fn next_id(&mut self, prefix: &str) -> String {
        self.clip_counter += 1;
        format!("fcpxml-{prefix}-{}", self.clip_counter)
    }

    fn ensure_media_asset(&mut self, asset_ref: &str) -> Option<String> {
        let res = self.assets.get(asset_ref)?.clone();
        let canonical = res.file_path.clone();
        let dur_frames = (res.duration_secs * res.frame_rate.fps_f64()).round().max(1.0) as i64;
        if let Some(existing) = self.media_map.get_mut(&canonical) {
            existing.has_video |= res.has_video;
            existing.has_audio |= res.has_audio;
            existing.duration_frames = existing.duration_frames.max(dur_frames);
        } else {
            self.media_order.push(canonical.clone());
            self.media_map.insert(
                canonical.clone(),
                MediaAsset {
                    id: canonical.clone(),
                    name: res.name,
                    file_path: res.file_path,
                    frame_rate: res.frame_rate,
                    duration_frames: dur_frames,
                    has_video: res.has_video,
                    width: res.width,
                    height: res.height,
                    has_audio: res.has_audio,
                    audio_channels: res.audio_channels,
                    audio_sample_rate: res.audio_sample_rate,
                    drop_frame: false,
                },
            );
        }
        Some(canonical)
    }

    fn resolve_compound(&mut self, res_id: &str, fallback_fps: FrameRate) -> Option<String> {
        if let Some(existing) = self.nested_by_res_id.get(res_id) {
            return Some(existing.clone());
        }
        let media_node = self.compound_nodes.get(res_id)?.clone();
        let name = media_node
            .attr("name")
            .unwrap_or("Compound Clip")
            .to_string();
        let seq_node = media_node.child("sequence")?.clone();
        self.seq_counter += 1;
        let seq_id = format!("fcpxml-nest-{}", self.seq_counter);
        self.nested_by_res_id.insert(res_id.to_string(), seq_id.clone());
        let seq = self.parse_sequence(&seq_node, seq_id.clone(), name, fallback_fps);
        self.sequences.push(seq);
        Some(seq_id)
    }

    fn parse_sequence(
        &mut self,
        seq_node: &FcpNode,
        seq_id: String,
        seq_name: String,
        fallback_fps: FrameRate,
    ) -> SequenceIr {
        let fmt = seq_node
            .attr("format")
            .and_then(|fid| self.formats.get(fid))
            .cloned()
            .unwrap_or(FormatResource {
                width: 1920,
                height: 1080,
                frame_rate: fallback_fps,
            });
        let seq_fps = fmt.frame_rate;
        let fps_f = seq_fps.fps_f64();
        let tc_start_secs = seq_node
            .attr("tcStart")
            .map(parse_fcpxml_secs)
            .unwrap_or(3600.0);
        let start_tc_frames = (tc_start_secs * fps_f).round() as i64;
        let drop_frame = seq_node
            .attr("tcFormat")
            .map(|t| t.eq_ignore_ascii_case("DF"))
            .unwrap_or(false);
        let audio_sample_rate = seq_node
            .attr("audioRate")
            .and_then(|r| {
                let s = r.trim_end_matches('k');
                s.parse::<u32>().ok().map(|v| if v < 1000 { v * 1000 } else { v })
            })
            .unwrap_or(48_000);

        let mut video_lanes: BTreeMap<i32, Vec<VideoClipItemIr>> = BTreeMap::new();
        let mut video_trans_lanes: BTreeMap<i32, Vec<TransitionIr>> = BTreeMap::new();
        let mut audio_lanes: BTreeMap<i32, Vec<AudioClipItemIr>> = BTreeMap::new();
        let mut links: Vec<LinkGroupIr> = Vec::new();
        let mut markers: Vec<MarkerIr> = Vec::new();

        if let Some(spine) = seq_node.child("spine") {
            let mut cursor_secs = 0.0f64;
            let mut pending_tr_idx: Option<usize> = None;

            for item in &spine.children {
                match item.tag.as_str() {
                    "gap" => {
                        let dur_secs = item.attr("duration").map(parse_fcpxml_secs).unwrap_or(0.0);
                        let gap_start_secs = item
                            .attr("offset")
                            .map(|o| (parse_fcpxml_secs(o) - tc_start_secs).max(0.0))
                            .unwrap_or(cursor_secs);
                        let gap_in_secs = item.attr("start").map(parse_fcpxml_secs).unwrap_or(0.0);
                        // Parse connected clips attached to this gap!
                        self.parse_connected_children(
                            item,
                            gap_start_secs,
                            gap_in_secs,
                            seq_fps,
                            &mut video_lanes,
                            &mut audio_lanes,
                            &mut links,
                            &mut markers,
                        );
                        cursor_secs = gap_start_secs + dur_secs;
                        pending_tr_idx = None;
                    }
                    "transition" => {
                        let tr_dur = item.attr("duration").map(parse_fcpxml_secs).unwrap_or(0.5);
                        let tr_off = item
                            .attr("offset")
                            .map(|o| (parse_fcpxml_secs(o) - tc_start_secs).max(0.0))
                            .unwrap_or((cursor_secs - tr_dur * 0.5).max(0.0));
                        let start_f = (tr_off * fps_f).round() as i64;
                        let end_f = ((tr_off + tr_dur) * fps_f).round() as i64;
                        let cut_f = (start_f + end_f) / 2;
                        let tlist = video_trans_lanes.entry(0).or_default();
                        let tidx = tlist.len();
                        let has_out = if let Some(prev) =
                            video_lanes.get_mut(&0).and_then(|v| v.last_mut())
                            && (prev.end_frame - cut_f).abs() <= 2
                        {
                            prev.tail_transition_idx = Some(tidx);
                            true
                        } else {
                            false
                        };
                        let tr_name = item
                            .attr("name")
                            .filter(|s| !s.trim().is_empty())
                            .or_else(|| {
                                item.child("filter-video")
                                    .and_then(|fv| fv.attr("name"))
                                    .filter(|s| !s.trim().is_empty())
                            })
                            .unwrap_or("Cross Dissolve")
                            .to_string();
                        if !tr_name.trim().eq_ignore_ascii_case("Cross Dissolve") {
                            self.warn_once(
                                &format!("fcpxml-vtr:{tr_name}"),
                                "TRANSITION_FALLBACK",
                                format!(
                                    "FCPXML video transition '{tr_name}' was mapped to Premiere Cross Dissolve."
                                ),
                            );
                        }
                        tlist.push(TransitionIr {
                            name: tr_name,
                            effect_id: "Cross Dissolve".to_string(),
                            start_frame: start_f,
                            end_frame: end_f,
                            cut_frame: cut_f,
                            has_outgoing_clip: has_out,
                            has_incoming_clip: false,
                        });
                        pending_tr_idx = Some(tidx);
                    }
                    "asset-clip" | "clip" | "ref-clip" | "video" => {
                        let dur_secs = item.attr("duration").map(parse_fcpxml_secs).unwrap_or(0.0);
                        let clip_start_secs = item
                            .attr("offset")
                            .map(|o| (parse_fcpxml_secs(o) - tc_start_secs).max(0.0))
                            .unwrap_or(cursor_secs);
                        let clip_in_secs = item.attr("start").map(parse_fcpxml_secs).unwrap_or(0.0);

                        let head_tr = pending_tr_idx.take();
                        let placed = self.parse_clip_element(
                            item,
                            0,
                            clip_start_secs,
                            dur_secs,
                            seq_fps,
                            head_tr,
                            &mut video_lanes,
                            &mut audio_lanes,
                            &mut links,
                        );
                        if placed
                            && let Some(ti) = head_tr
                            && let Some(tr) =
                                video_trans_lanes.get_mut(&0).and_then(|v| v.get_mut(ti))
                        {
                            tr.has_incoming_clip = true;
                        }

                        self.parse_connected_children(
                            item,
                            clip_start_secs,
                            clip_in_secs,
                            seq_fps,
                            &mut video_lanes,
                            &mut audio_lanes,
                            &mut links,
                            &mut markers,
                        );

                        cursor_secs = (clip_start_secs + dur_secs).max(cursor_secs);
                    }
                    _ => {}
                }
            }
        }

        let mut video_tracks: Vec<VideoTrackIr> = Vec::new();
        for (idx, (lane, clips)) in video_lanes.into_iter().enumerate() {
            let transitions = video_trans_lanes.remove(&lane).unwrap_or_default();
            video_tracks.push(VideoTrackIr {
                index: idx,
                enabled: true,
                locked: false,
                clips,
                transitions,
            });
        }
        if video_tracks.is_empty() {
            video_tracks.push(VideoTrackIr {
                index: 0,
                enabled: true,
                locked: false,
                clips: Vec::new(),
                transitions: Vec::new(),
            });
        }

        let mut audio_tracks: Vec<AudioTrackIr> = Vec::new();
        // Order audio lanes: lane 0 (primary linked) first, then -1, -2, ...
        let mut ordered_a_keys: Vec<i32> = audio_lanes.keys().copied().collect();
        ordered_a_keys.sort_by_key(|&k| if k == 0 { 0 } else { k.abs() });
        for (idx, lane) in ordered_a_keys.into_iter().enumerate() {
            if let Some(clips) = audio_lanes.remove(&lane) {
                audio_tracks.push(AudioTrackIr {
                    index: idx,
                    enabled: true,
                    locked: false,
                    clips,
                    transitions: Vec::new(),
                });
            }
        }

        let max_end = video_tracks
            .iter()
            .flat_map(|t| t.clips.iter().map(|c| c.end_frame))
            .chain(
                audio_tracks
                    .iter()
                    .flat_map(|t| t.clips.iter().map(|c| c.end_frame)),
            )
            .max()
            .unwrap_or(1);

        SequenceIr {
            id: seq_id,
            name: seq_name,
            frame_rate: seq_fps,
            width: fmt.width,
            height: fmt.height,
            duration_frames: max_end.max(1),
            start_timecode_frames: start_tc_frames,
            drop_frame,
            audio_sample_rate,
            video_tracks,
            audio_tracks,
            captions: Vec::new(),
            links,
            markers,
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn parse_connected_children(
        &mut self,
        parent: &FcpNode,
        parent_tl_start_secs: f64,
        parent_src_start_secs: f64,
        seq_fps: FrameRate,
        video_lanes: &mut BTreeMap<i32, Vec<VideoClipItemIr>>,
        audio_lanes: &mut BTreeMap<i32, Vec<AudioClipItemIr>>,
        links: &mut Vec<LinkGroupIr>,
        markers: &mut Vec<MarkerIr>,
    ) {
        let fps_f = seq_fps.fps_f64();
        for ch in &parent.children {
            match ch.tag.as_str() {
                "marker" | "chapter-marker" => {
                    let m_start = ch.attr("start").map(parse_fcpxml_secs).unwrap_or(0.0);
                    let tl_secs = (parent_tl_start_secs + (m_start - parent_src_start_secs)).max(0.0);
                    let in_frame = (tl_secs * fps_f).round() as i64;
                    markers.push(MarkerIr {
                        name: ch.attr("value").unwrap_or("Marker").to_string(),
                        comment: ch.attr("note").unwrap_or("").to_string(),
                        in_frame,
                        out_frame: None,
                    });
                }
                "asset-clip" | "clip" | "ref-clip" | "video" | "audio" => {
                    let lane: i32 = ch.attr("lane").and_then(|l| l.parse().ok()).unwrap_or(1);
                    let off_secs = ch.attr("offset").map(parse_fcpxml_secs).unwrap_or(parent_src_start_secs);
                    let dur_secs = ch.attr("duration").map(parse_fcpxml_secs).unwrap_or(0.0);
                    let child_tl_start = (parent_tl_start_secs + (off_secs - parent_src_start_secs)).max(0.0);
                    self.parse_clip_element(
                        ch,
                        lane,
                        child_tl_start,
                        dur_secs,
                        seq_fps,
                        None,
                        video_lanes,
                        audio_lanes,
                        links,
                    );
                }
                _ => {}
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn parse_clip_element(
        &mut self,
        node: &FcpNode,
        lane: i32,
        tl_start_secs: f64,
        dur_secs: f64,
        seq_fps: FrameRate,
        head_transition_idx: Option<usize>,
        video_lanes: &mut BTreeMap<i32, Vec<VideoClipItemIr>>,
        audio_lanes: &mut BTreeMap<i32, Vec<AudioClipItemIr>>,
        links: &mut Vec<LinkGroupIr>,
    ) -> bool {
        let fps_f = seq_fps.fps_f64();
        let start_frame = (tl_start_secs * fps_f).round() as i64;
        let dur_frames = (dur_secs * fps_f).round().max(1.0) as i64;
        let end_frame = start_frame + dur_frames;
        let enabled = node.attr("enabled").map(|e| e != "0").unwrap_or(true);
        let clip_name = node.attr("name").unwrap_or("Clip").to_string();
        let raw_in_secs = node.attr("start").map(parse_fcpxml_secs).unwrap_or(0.0);

        // Compound clip (`<ref-clip ref="rX"/>`)
        if node.tag == "ref-clip"
            && let Some(ref_id) = node.attr("ref")
            && let Some(nested_seq_id) = self.resolve_compound(ref_id, seq_fps)
        {
            let in_frame = (raw_in_secs * fps_f).round().max(0.0) as i64;
            let out_frame = in_frame + dur_frames;
            let v_id = self.next_id("vnest");
            video_lanes.entry(lane.max(0)).or_default().push(VideoClipItemIr {
                xml_id: v_id,
                name: clip_name,
                media_id: String::new(),
                nested_sequence_id: Some(nested_seq_id),
                is_adjustment_layer: false,
                frame_rate: seq_fps,
                start_frame,
                end_frame,
                in_frame,
                out_frame,
                enabled,
                motion: VideoMotionIr::default(),
                crop: VideoCropIr::default(),
                blend_mode: None,
                flip_horizontal: false,
                flip_vertical: false,
                label_color_index: None,
                opacity: 100.0,
                opacity_keyframes: Vec::new(),
                speed: 1.0,
                reverse: false,
                time_remap_keyframes: Vec::new(),
                markers: Vec::new(),
                head_transition_idx,
                tail_transition_idx: None,
            });
            return true;
        }

        // Regular asset reference (on element itself or inner `<video>` / `<audio>`)
        let asset_ref = node
            .attr("ref")
            .or_else(|| node.child("video").and_then(|v| v.attr("ref")))
            .or_else(|| node.child("audio").and_then(|a| a.attr("ref")));
        let Some(ref_id) = asset_ref else {
            return false;
        };
        let Some(res) = self.assets.get(ref_id).cloned() else {
            return false;
        };
        let Some(media_id) = self.ensure_media_asset(ref_id) else {
            return false;
        };

        let rel_in_secs = (raw_in_secs - res.start_secs).max(0.0);
        let in_frame = (rel_in_secs * res.frame_rate.fps_f64()).round() as i64;
        let out_frame = in_frame + (dur_secs * res.frame_rate.fps_f64()).round().max(1.0) as i64;

        let (motion, crop, blend_mode, opacity, flip_h, flip_v) = parse_fcpxml_video_adjusts(node);
        let (speed, reverse, time_remap_keyframes) =
            parse_fcpxml_timemap(node, res.start_secs, rel_in_secs);
        let audio_level = parse_fcpxml_volume(node);

        let is_audio_only = node.tag == "audio" || (!res.has_video && res.has_audio);
        let mut linked_ids: Vec<String> = Vec::new();

        if !is_audio_only && res.has_video {
            let v_id = self.next_id("v");
            linked_ids.push(v_id.clone());
            video_lanes.entry(lane.max(0)).or_default().push(VideoClipItemIr {
                xml_id: v_id,
                name: clip_name.clone(),
                media_id: media_id.clone(),
                nested_sequence_id: None,
                is_adjustment_layer: false,
                frame_rate: res.frame_rate,
                start_frame,
                end_frame,
                in_frame,
                out_frame,
                enabled,
                motion,
                crop,
                blend_mode,
                flip_horizontal: flip_h,
                flip_vertical: flip_v,
                label_color_index: None,
                opacity,
                opacity_keyframes: Vec::new(),
                speed,
                reverse,
                time_remap_keyframes,
                markers: Vec::new(),
                head_transition_idx,
                tail_transition_idx: None,
            });
        }

        if res.has_audio {
            let a_id = self.next_id("a");
            linked_ids.push(a_id.clone());
            let a_lane = if lane < 0 { lane } else { 0 };
            audio_lanes.entry(a_lane).or_default().push(AudioClipItemIr {
                xml_id: a_id,
                name: clip_name,
                media_id,
                nested_sequence_id: None,
                frame_rate: res.frame_rate,
                start_frame,
                end_frame,
                in_frame,
                out_frame,
                enabled,
                source_channel_index: 1,
                channel_count: res.audio_channels.clamp(1, 2),
                level: audio_level,
                level_keyframes: Vec::new(),
                pan: 0.0,
                speed,
                reverse,
                markers: Vec::new(),
                head_transition_idx: None,
                tail_transition_idx: None,
            });
        }

        if linked_ids.len() >= 2 {
            links.push(LinkGroupIr {
                clip_xml_ids: linked_ids,
            });
        }

        true
    }
}

fn parse_two_floats(s: &str) -> Option<(f64, f64)> {
    let mut it = s.split_whitespace();
    let a: f64 = it.next()?.parse().ok()?;
    let b: f64 = it.next()?.parse().ok()?;
    Some((a, b))
}

fn parse_fcpxml_video_adjusts(
    node: &FcpNode,
) -> (VideoMotionIr, VideoCropIr, Option<String>, f64, bool, bool) {
    let mut motion = VideoMotionIr::default();
    let mut crop = VideoCropIr::default();
    let mut blend_mode: Option<String> = None;
    let mut opacity = 100.0;
    let mut flip_h = false;
    let mut flip_v = false;

    if let Some(tr) = node.child("adjust-transform") {
        if let Some(s) = tr.attr("scale")
            && let Some((sx, sy)) = parse_two_floats(s)
        {
            if sx < 0.0 {
                flip_h = true;
            }
            if sy < 0.0 {
                flip_v = true;
            }
            motion.scale = sx.abs() * 100.0;
        }
        if let Some(p) = tr.attr("position")
            && let Some((px, py)) = parse_two_floats(p)
        {
            // FCPXML position is normalized in % of frame height (-100..100, +Y up)
            motion.center_x = px / 100.0;
            motion.center_y = -py / 100.0;
        }
        if let Some(r) = tr.attr("rotation").and_then(|v| v.parse::<f64>().ok()) {
            motion.rotation = -r;
        }
    }

    if let Some(cr) = node.child("adjust-crop")
        && let Some(trim) = cr.child("trim-rect")
    {
        crop.left = trim.attr("left").and_then(|v| v.parse().ok()).unwrap_or(0.0);
        crop.right = trim.attr("right").and_then(|v| v.parse().ok()).unwrap_or(0.0);
        crop.top = trim.attr("top").and_then(|v| v.parse().ok()).unwrap_or(0.0);
        crop.bottom = trim.attr("bottom").and_then(|v| v.parse().ok()).unwrap_or(0.0);
    }

    if let Some(bl) = node.child("adjust-blend") {
        if let Some(amt) = bl.attr("amount").and_then(|v| v.parse::<f64>().ok()) {
            opacity = (amt * 100.0).clamp(0.0, 100.0);
        }
        if let Some(mode) = bl.attr("mode")
            && !mode.eq_ignore_ascii_case("normal")
        {
            blend_mode = Some(mode.to_string());
        }
    }

    (motion, crop, blend_mode, opacity, flip_h, flip_v)
}

fn parse_fcpxml_volume(node: &FcpNode) -> f64 {
    if let Some(vol) = node.child("adjust-volume")
        && let Some(amt) = vol.attr("amount")
    {
        let db: f64 = amt.trim_end_matches("dB").trim().parse().unwrap_or(0.0);
        if db <= -96.0 {
            return 1e-5;
        }
        return 10f64.powf(db / 20.0);
    }
    1.0
}

fn parse_fcpxml_timemap(
    node: &FcpNode,
    asset_start_secs: f64,
    _rel_in_secs: f64,
) -> (f64, bool, Vec<TimeRemapKeyframe>) {
    let Some(tm) = node.child("timeMap") else {
        return (1.0, false, Vec::new());
    };
    let mut kfs: Vec<TimeRemapKeyframe> = Vec::new();
    for pt in tm.children_named("timept") {
        let clip_secs = pt.attr("time").map(parse_fcpxml_secs).unwrap_or(0.0);
        let src_secs = (pt.attr("value").map(parse_fcpxml_secs).unwrap_or(0.0) - asset_start_secs).max(0.0);
        kfs.push(TimeRemapKeyframe {
            clip_ticks: (clip_secs * TICKS_PER_SECOND as f64).round() as i64,
            source_secs: src_secs,
        });
    }
    if kfs.len() >= 2 {
        // Check if purely constant speed (only 2 points)
        if kfs.len() == 2 {
            let dt = (kfs[1].clip_ticks - kfs[0].clip_ticks) as f64 / TICKS_PER_SECOND as f64;
            let ds = kfs[1].source_secs - kfs[0].source_secs;
            if dt.abs() > 1e-6 && ds.abs() > 1e-6 {
                let ratio = ds / dt;
                if (ratio - 1.0).abs() > 1e-3 {
                    return (ratio.abs(), ratio < 0.0, Vec::new());
                }
            }
            // Freeze frame (ds == 0 across dt > 0) -> use TimeRemapping!
            if dt > 1e-4 && ds.abs() <= 1e-6 {
                return (1.0, false, kfs);
            }
            return (1.0, false, Vec::new());
        }
        kfs.sort_by_key(|k| k.clip_ticks);
        kfs.dedup_by_key(|k| k.clip_ticks);
        return (1.0, false, kfs);
    }
    (1.0, false, Vec::new())
}

/// Parses a Final Cut Pro X XML (`.fcpxml` v1.8–v1.11) document into `ProjectIr`.
pub fn parse_fcpxml(xml: &str, mappings: &[PathMapping]) -> Result<ProjectIr> {
    let root = parse_dom(xml)?;
    if root.tag != "fcpxml" {
        return Err(Error::InvalidInput(format!(
            "Expected <fcpxml> root element, found <{}>.",
            root.tag
        )));
    }

    let mut state = FcpxmlState::new();

    // 1. Index `<resources>`
    if let Some(res) = root.child("resources") {
        for ch in &res.children {
            match ch.tag.as_str() {
                "format" => {
                    if let Some(id) = ch.attr("id") {
                        let width = ch.attr("width").and_then(|v| v.parse().ok()).unwrap_or(1920);
                        let height = ch.attr("height").and_then(|v| v.parse().ok()).unwrap_or(1080);
                        let frame_rate = ch
                            .attr("frameDuration")
                            .map(fps_from_frame_duration)
                            .unwrap_or_default();
                        state.formats.insert(
                            id.to_string(),
                            FormatResource {
                                width,
                                height,
                                frame_rate,
                            },
                        );
                    }
                }
                "asset" => {
                    if let Some(id) = ch.attr("id") {
                        let raw_src = ch
                            .attr("src")
                            .or_else(|| ch.child("media-rep").and_then(|mr| mr.attr("src")))
                            .unwrap_or("");
                        let decoded = decode_pathurl(raw_src);
                        let file_path = apply_path_mappings(&decoded, mappings);
                        let fmt = ch
                            .attr("format")
                            .and_then(|fid| state.formats.get(fid))
                            .cloned()
                            .unwrap_or(FormatResource {
                                width: 1920,
                                height: 1080,
                                frame_rate: FrameRate::default(),
                            });
                        let name = ch
                            .attr("name")
                            .filter(|s| !s.is_empty())
                            .map(|s| s.to_string())
                            .unwrap_or_else(|| {
                                file_path
                                    .rsplit(['/', '\\'])
                                    .next()
                                    .unwrap_or(id)
                                    .to_string()
                            });
                        let has_video = ch.attr("hasVideo").map(|v| v != "0").unwrap_or(true);
                        let has_audio = ch.attr("hasAudio").map(|v| v != "0").unwrap_or(false);
                        let audio_channels = ch
                            .attr("audioChannels")
                            .and_then(|v| v.parse().ok())
                            .unwrap_or(2);
                        let audio_sample_rate = ch
                            .attr("audioRate")
                            .and_then(|v| v.parse().ok())
                            .unwrap_or(48_000);
                        let duration_secs =
                            ch.attr("duration").map(parse_fcpxml_secs).unwrap_or(10.0);
                        let start_secs = ch.attr("start").map(parse_fcpxml_secs).unwrap_or(0.0);
                        state.assets.insert(
                            id.to_string(),
                            AssetResource {
                                name,
                                file_path,
                                frame_rate: fmt.frame_rate,
                                duration_secs,
                                start_secs,
                                has_video,
                                has_audio,
                                width: fmt.width,
                                height: fmt.height,
                                audio_channels,
                                audio_sample_rate,
                            },
                        );
                    }
                }
                "media" => {
                    if let Some(id) = ch.attr("id") {
                        state.compound_nodes.insert(id.to_string(), ch.clone());
                    }
                }
                _ => {}
            }
        }
    }

    // 2. Find all `<project>` -> `<sequence>` nodes recursively
    let mut projects_found: Vec<(String, FcpNode)> = Vec::new();
    fn collect_projects(node: &FcpNode, out: &mut Vec<(String, FcpNode)>) {
        if node.tag == "project"
            && let Some(seq) = node.child("sequence")
        {
            let name = node.attr("name").unwrap_or("FCPXML Sequence").to_string();
            out.push((name, seq.clone()));
            return;
        }
        for ch in &node.children {
            collect_projects(ch, out);
        }
    }
    collect_projects(&root, &mut projects_found);

    if projects_found.is_empty() {
        return Err(Error::InvalidInput(
            "No <project><sequence> found in FCPXML document.".to_string(),
        ));
    }

    let mut top_sequences = Vec::new();
    let project_name = projects_found[0].0.clone();
    for (pname, seq_node) in projects_found {
        state.seq_counter += 1;
        let sid = format!("fcpxml-seq-{}", state.seq_counter);
        let seq = state.parse_sequence(&seq_node, sid, pname, FrameRate::default());
        top_sequences.push(seq);
    }

    // Place main project sequences first, followed by nested compound sequences
    let mut all_sequences = top_sequences;
    all_sequences.extend(state.sequences);

    // Deduplicate any leftover sequence IDs cleanly
    let mut seen_seq = HashSet::new();
    all_sequences.retain(|s| seen_seq.insert(s.id.clone()));

    let media: Vec<MediaAsset> = state
        .media_order
        .into_iter()
        .filter_map(|id| state.media_map.remove(&id))
        .collect();

    Ok(ProjectIr {
        name: project_name,
        media,
        bins: Vec::new(),
        sequences: all_sequences,
        warnings: state.warnings,
    })
}
