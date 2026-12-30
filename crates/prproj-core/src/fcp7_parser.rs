use crate::error::{Error, Result};
use crate::ir::*;
use crate::path_map::{apply_path_mappings, decode_pathurl, PathMapping};
use crate::srt_parser::map_label_color_name;
use crate::time::FrameRate;
use quick_xml::events::Event;
use quick_xml::Reader;
use std::collections::{HashMap, HashSet};

/// Lightweight DOM tree node used internally to parse arbitrary FCP7 XML (`xmeml`) cleanly.
#[derive(Debug, Clone)]
struct XmlNode {
    tag: String,
    attrs: HashMap<String, String>,
    text: String,
    children: Vec<XmlNode>,
}

impl XmlNode {
    fn child(&self, tag: &str) -> Option<&XmlNode> {
        self.children.iter().find(|c| c.tag == tag)
    }

    fn children_named<'a>(&'a self, tag: &'a str) -> impl Iterator<Item = &'a XmlNode> {
        self.children.iter().filter(move |c| c.tag == tag)
    }

    fn text_of(&self, tag: &str) -> Option<&str> {
        self.child(tag).map(|c| c.text.trim()).filter(|s| !s.is_empty())
    }

    fn i64_of(&self, tag: &str) -> Option<i64> {
        self.text_of(tag)?.parse::<i64>().ok()
    }

    fn u32_of(&self, tag: &str) -> Option<u32> {
        self.text_of(tag)?.parse::<u32>().ok()
    }

    fn f64_of(&self, tag: &str) -> Option<f64> {
        self.text_of(tag)?.parse::<f64>().ok()
    }

    fn bool_of(&self, tag: &str) -> Option<bool> {
        match self.text_of(tag)?.to_ascii_uppercase().as_str() {
            "TRUE" | "1" => Some(true),
            "FALSE" | "0" => Some(false),
            _ => None,
        }
    }

    fn attr(&self, key: &str) -> Option<&str> {
        self.attrs.get(key).map(|s| s.as_str())
    }
}

fn parse_dom(xml: &str) -> Result<XmlNode> {
    let mut reader = Reader::from_str(xml);
    reader.config_mut().trim_text(false);

    let mut stack: Vec<XmlNode> = Vec::new();
    let mut root: Option<XmlNode> = None;

    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => {
                let tag = String::from_utf8_lossy(e.name().as_ref()).into_owned();
                let mut attrs = HashMap::new();
                for a in e.attributes().flatten() {
                    let k = String::from_utf8_lossy(a.key.as_ref()).into_owned();
                    let v = a.unescape_value().map(|s| s.into_owned()).unwrap_or_default();
                    attrs.insert(k, v);
                }
                stack.push(XmlNode {
                    tag,
                    attrs,
                    text: String::new(),
                    children: Vec::new(),
                });
            }
            Ok(Event::Empty(e)) => {
                let tag = String::from_utf8_lossy(e.name().as_ref()).into_owned();
                let mut attrs = HashMap::new();
                for a in e.attributes().flatten() {
                    let k = String::from_utf8_lossy(a.key.as_ref()).into_owned();
                    let v = a.unescape_value().map(|s| s.into_owned()).unwrap_or_default();
                    attrs.insert(k, v);
                }
                let node = XmlNode {
                    tag,
                    attrs,
                    text: String::new(),
                    children: Vec::new(),
                };
                if let Some(parent) = stack.last_mut() {
                    parent.children.push(node);
                } else {
                    root = Some(node);
                }
            }
            Ok(Event::Text(e)) => {
                if let Some(top) = stack.last_mut()
                    && let Ok(t) = e.unescape() {
                        top.text.push_str(&t);
                    }
            }
            Ok(Event::CData(e)) => {
                if let Some(top) = stack.last_mut() {
                    top.text.push_str(&String::from_utf8_lossy(e.as_ref()));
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
            Err(e) => return Err(Error::XmlParse(e.to_string())),
            _ => {}
        }
    }

    root.ok_or_else(|| Error::InvalidInput("Empty XML document".to_string()))
}

struct ParserState<'a> {
    mappings: &'a [PathMapping],
    /// Maps XML `<file id="...">` -> canonical `MediaAsset.id`
    xml_file_id_to_canonical: HashMap<String, String>,
    /// Maps canonical media id (normalized file path or xml id) -> MediaAsset
    media_map: HashMap<String, MediaAsset>,
    media_order: Vec<String>,
    sequences: Vec<SequenceIr>,
    nested_seq_ids: HashSet<String>,
    warnings: Vec<ConversionWarning>,
    warned_effects: HashSet<String>,
    seq_counter: usize,
}

impl<'a> ParserState<'a> {
    fn new(mappings: &'a [PathMapping]) -> Self {
        Self {
            mappings,
            xml_file_id_to_canonical: HashMap::new(),
            media_map: HashMap::new(),
            media_order: Vec::new(),
            sequences: Vec::new(),
            nested_seq_ids: HashSet::new(),
            warnings: Vec::new(),
            warned_effects: HashSet::new(),
            seq_counter: 0,
        }
    }

    fn warn_once(&mut self, key: &str, code: &str, msg: String) {
        if self.warned_effects.insert(key.to_string()) {
            self.warnings.push(ConversionWarning {
                code: code.to_string(),
                message: msg,
            });
        }
    }

    /// Recursively collects all `<file id="...">` definitions across the document first,
    /// so forward/backward `<file id="..."/>` references always resolve regardless of order.
    fn index_all_files(&mut self, node: &XmlNode) {
        if node.tag == "file"
            && let Some(xml_id) = node.attr("id")
                && (node.child("pathurl").is_some() || node.child("name").is_some()) {
                    self.register_file_node(xml_id, node);
                }
        for ch in &node.children {
            self.index_all_files(ch);
        }
    }

    fn register_file_node(&mut self, xml_id: &str, node: &XmlNode) -> String {
        let name = node
            .text_of("name")
            .unwrap_or(xml_id)
            .to_string();
        if node.child("pathurl").is_some()
            && node.text_of("pathurl").is_none()
            && !name.eq_ignore_ascii_case("Adjustment Clip")
        {
            self.warn_once(
                &format!("compound-empty-path:{name}"),
                "RESOLVE_COMPOUND_CLIP_XML",
                format!(
                    "'{name}' has an empty media path in FCP 7 XML (DaVinci Resolve omits Compound Clip contents in FCP 7 XML). Export as OpenTimelineIO (.otio) to convert Compound Clips into Premiere Nested Sequences."
                ),
            );
        }
        let raw_path = node
            .text_of("pathurl")
            .map(decode_pathurl)
            .unwrap_or_else(|| name.clone());
        let mapped_path = apply_path_mappings(&raw_path, self.mappings);

        // Deduplicate media assets by their resolved file path (if non-empty), else by xml_id
        let canonical_id = if !mapped_path.is_empty() {
            mapped_path.clone()
        } else {
            xml_id.to_string()
        };

        self.xml_file_id_to_canonical
            .insert(xml_id.to_string(), canonical_id.clone());

        let frame_rate = parse_rate(node.child("rate")).unwrap_or_default();
        let duration_frames = node.i64_of("duration").unwrap_or(0);
        let drop_frame = node
            .child("timecode")
            .and_then(|tc| tc.text_of("displayformat"))
            .map(|d| d.eq_ignore_ascii_case("DF"))
            .unwrap_or(false);

        let mut has_video = false;
        let mut width = 1920u32;
        let mut height = 1080u32;
        let mut has_audio = false;
        let mut audio_channels = 2u32;
        let mut audio_sample_rate = 48_000u32;

        if let Some(media) = node.child("media") {
            if let Some(v) = media.child("video") {
                has_video = true;
                if let Some(sc) = v.child("samplecharacteristics") {
                    if let Some(w) = sc.u32_of("width") {
                        width = w;
                    }
                    if let Some(h) = sc.u32_of("height") {
                        height = h;
                    }
                }
            }
            if let Some(a) = media.child("audio") {
                has_audio = true;
                if let Some(cc) = a.u32_of("channelcount") {
                    audio_channels = cc.max(1);
                }
                if let Some(sc) = a.child("samplecharacteristics")
                    && let Some(sr) = sc.u32_of("samplerate") {
                        audio_sample_rate = sr;
                    }
            }
        }

        if let Some(existing) = self.media_map.get_mut(&canonical_id) {
            if has_video {
                existing.has_video = true;
                existing.width = width;
                existing.height = height;
            }
            if has_audio {
                existing.has_audio = true;
                existing.audio_channels = existing.audio_channels.max(audio_channels);
                existing.audio_sample_rate = audio_sample_rate;
            }
            if duration_frames > existing.duration_frames {
                existing.duration_frames = duration_frames;
            }
        } else {
            self.media_order.push(canonical_id.clone());
            self.media_map.insert(
                canonical_id.clone(),
                MediaAsset {
                    id: canonical_id.clone(),
                    name,
                    file_path: mapped_path,
                    frame_rate,
                    duration_frames,
                    has_video,
                    width,
                    height,
                    has_audio,
                    audio_channels,
                    audio_sample_rate,
                    drop_frame,
                },
            );
        }

        canonical_id
    }

    fn resolve_file_ref(&mut self, file_node: &XmlNode) -> Option<String> {
        let xml_id = file_node.attr("id")?;
        if let Some(cid) = self.xml_file_id_to_canonical.get(xml_id) {
            return Some(cid.clone());
        }
        if file_node.child("pathurl").is_some() || file_node.child("name").is_some() {
            return Some(self.register_file_node(xml_id, file_node));
        }
        None
    }

    fn parse_bin(&mut self, bin_node: &XmlNode) -> BinIr {
        let name = bin_node.text_of("name").unwrap_or("Bin").to_string();
        let mut media_ids = Vec::new();
        let mut sequence_ids = Vec::new();
        let mut child_bins = Vec::new();

        if let Some(children) = bin_node.child("children") {
            for ch in &children.children {
                match ch.tag.as_str() {
                    "bin" => child_bins.push(self.parse_bin(ch)),
                    "sequence" => {
                        let seq = self.parse_sequence(ch);
                        sequence_ids.push(seq.id.clone());
                        self.sequences.push(seq);
                    }
                    "clip" => {
                        if let Some(mid) = self.find_first_file_in_clip(ch)
                            && !media_ids.contains(&mid) {
                                media_ids.push(mid);
                            }
                    }
                    _ => {}
                }
            }
        }

        BinIr {
            name,
            media_ids,
            sequence_ids,
            child_bins,
        }
    }

    fn find_first_file_in_clip(&mut self, node: &XmlNode) -> Option<String> {
        if node.tag == "file" {
            return self.resolve_file_ref(node);
        }
        for ch in &node.children {
            if let Some(mid) = self.find_first_file_in_clip(ch) {
                return Some(mid);
            }
        }
        None
    }

    fn parse_sequence(&mut self, seq_node: &XmlNode) -> SequenceIr {
        self.seq_counter += 1;
        let id = seq_node
            .attr("id")
            .map(|s| s.to_string())
            .unwrap_or_else(|| format!("seq-{}", self.seq_counter));
        let name = seq_node
            .text_of("name")
            .unwrap_or("Untitled Sequence")
            .to_string();
        let frame_rate = parse_rate(seq_node.child("rate")).unwrap_or_default();
        let duration_frames = seq_node.i64_of("duration").unwrap_or(0);

        let mut start_timecode_frames = frame_rate.timebase as i64 * 3600; // default 01:00:00:00
        let mut drop_frame = false;
        if let Some(tc) = seq_node.child("timecode") {
            if let Some(f) = tc.i64_of("frame") {
                start_timecode_frames = f;
            }
            if let Some(df) = tc.text_of("displayformat") {
                drop_frame = df.eq_ignore_ascii_case("DF");
            }
        }

        let mut width = 1920u32;
        let mut height = 1080u32;
        let mut audio_sample_rate = 48_000u32;
        let mut video_tracks = Vec::new();
        let mut audio_tracks = Vec::new();
        let mut raw_links: Vec<Vec<String>> = Vec::new();

        if let Some(media) = seq_node.child("media") {
            if let Some(video) = media.child("video") {
                if let Some(sc) = video
                    .child("format")
                    .and_then(|f| f.child("samplecharacteristics"))
                {
                    if let Some(w) = sc.u32_of("width") {
                        width = w;
                    }
                    if let Some(h) = sc.u32_of("height") {
                        height = h;
                    }
                }
                for (t_idx, track_node) in video.children_named("track").enumerate() {
                    let track = self.parse_video_track(t_idx, track_node, frame_rate, &mut raw_links);
                    video_tracks.push(track);
                }
            }

            if let Some(audio) = media.child("audio") {
                if let Some(sc) = audio
                    .child("format")
                    .and_then(|f| f.child("samplecharacteristics"))
                    && let Some(sr) = sc.u32_of("samplerate") {
                        audio_sample_rate = sr;
                    }
                for (t_idx, track_node) in audio.children_named("track").enumerate() {
                    let track = self.parse_audio_track(t_idx, track_node, frame_rate, &mut raw_links);
                    audio_tracks.push(track);
                }
            }
        }

        // Deduplicate & merge link groups using connected components
        let links = build_link_groups(&raw_links);
        let markers = parse_markers(seq_node);

        // Compute sequence duration from actual clip extents if XML duration is 0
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
        let final_duration = duration_frames.max(max_end);

        SequenceIr {
            id,
            name,
            frame_rate,
            width,
            height,
            duration_frames: final_duration,
            start_timecode_frames,
            drop_frame,
            audio_sample_rate,
            video_tracks,
            audio_tracks,
            captions: Vec::new(),
            links,
            markers,
        }
    }

    fn parse_video_track(
        &mut self,
        index: usize,
        track_node: &XmlNode,
        seq_rate: FrameRate,
        raw_links: &mut Vec<Vec<String>>,
    ) -> VideoTrackIr {
        let enabled = track_node.bool_of("enabled").unwrap_or(true);
        let locked = track_node.bool_of("locked").unwrap_or(false);

        enum TrackEntry {
            Clip(Box<VideoClipItemIr>, bool, bool), // (clip, start_was_neg1, end_was_neg1)
            Transition(TransitionIr),
        }

        let mut entries: Vec<TrackEntry> = Vec::new();

        for ch in &track_node.children {
            match ch.tag.as_str() {
                "clipitem" => {
                    if let Some((clip, start_neg, end_neg)) =
                        self.parse_video_clipitem(ch, seq_rate, raw_links)
                    {
                        entries.push(TrackEntry::Clip(Box::new(clip), start_neg, end_neg));
                    }
                }
                "transitionitem" => {
                    if let Some(tr) = self.parse_transition(ch) {
                        entries.push(TrackEntry::Transition(tr));
                    }
                }
                _ => {}
            }
        }

        // Resolve Resolve/FCP7 `-1` boundaries adjacent to transitions and attach Head/TailTransition indices.
        let mut clips: Vec<VideoClipItemIr> = Vec::new();
        let mut transitions: Vec<TransitionIr> = Vec::new();

        for i in 0..entries.len() {
            match &entries[i] {
                TrackEntry::Clip(c, start_neg, end_neg) => {
                    let mut clip = (**c).clone();

                    // Check preceding transition
                    if i > 0
                        && let TrackEntry::Transition(tr) = &entries[i - 1] {
                            let tr_idx = transitions.len().saturating_sub(1);
                            if *start_neg {
                                clip.start_frame = tr.cut_frame;
                                let post_overlap = (tr.end_frame - tr.cut_frame).max(0);
                                clip.in_frame += post_overlap;
                            }
                            if (clip.start_frame - tr.cut_frame).abs() <= 1 {
                                clip.head_transition_idx = Some(tr_idx);
                                if let Some(t_mut) = transitions.get_mut(tr_idx) {
                                    t_mut.has_incoming_clip = true;
                                }
                            }
                        }

                    // Check following transition
                    if i + 1 < entries.len()
                        && let TrackEntry::Transition(tr) = &entries[i + 1] {
                            let next_tr_idx = transitions.len();
                            if *end_neg {
                                clip.end_frame = tr.cut_frame;
                                let pre_overlap = (tr.cut_frame - tr.start_frame).max(0);
                                clip.out_frame = (clip.out_frame - pre_overlap).max(clip.in_frame);
                            }
                            if (clip.end_frame - tr.cut_frame).abs() <= 1 {
                                clip.tail_transition_idx = Some(next_tr_idx);
                            }
                        }

                    // Fallback sanity: if end <= start (e.g. malformed -1 without transition), compute from in/out
                    if clip.end_frame <= clip.start_frame {
                        let dur = (clip.out_frame - clip.in_frame).max(1);
                        clip.end_frame = clip.start_frame + dur;
                    }

                    clips.push(clip);
                }
                TrackEntry::Transition(tr) => {
                    let mut t = tr.clone();
                    if let Some(prev) = clips.last()
                        && (prev.end_frame - t.cut_frame).abs() <= 1 {
                            t.has_outgoing_clip = true;
                        }
                    transitions.push(t);
                }
            }
        }

        VideoTrackIr {
            index,
            enabled,
            locked,
            clips,
            transitions,
        }
    }

    fn resolve_nested_sequence(&mut self, seq_node: &XmlNode) -> String {
        if let Some(existing_id) = seq_node.attr("id")
            && self.nested_seq_ids.contains(existing_id)
        {
            return existing_id.to_string();
        }
        let seq = self.parse_sequence(seq_node);
        let id = seq.id.clone();
        self.nested_seq_ids.insert(id.clone());
        self.sequences.push(seq);
        id
    }

    fn parse_video_clipitem(
        &mut self,
        node: &XmlNode,
        seq_rate: FrameRate,
        raw_links: &mut Vec<Vec<String>>,
    ) -> Option<(VideoClipItemIr, bool, bool)> {
        let name = node.text_of("name").unwrap_or("Clip").to_string();
        let is_adjustment_layer = name.eq_ignore_ascii_case("Adjustment Clip")
            && node
                .child("file")
                .and_then(|f| f.text_of("pathurl"))
                .is_none();

        let (media_id, nested_sequence_id) = if is_adjustment_layer {
            (String::new(), None)
        } else if let Some(seq_node) = node.child("sequence") {
            let sid = self.resolve_nested_sequence(seq_node);
            (String::new(), Some(sid))
        } else {
            let file_node = node.child("file")?;
            let mid = self.resolve_file_ref(file_node)?;
            if let Some(asset) = self.media_map.get_mut(&mid) {
                asset.has_video = true;
            }
            (mid, None)
        };

        let fallback_id = nested_sequence_id.as_deref().unwrap_or(&media_id);
        let xml_id = node
            .attr("id")
            .unwrap_or(fallback_id)
            .to_string();
        let frame_rate = parse_rate(node.child("rate")).unwrap_or(seq_rate);
        let raw_start = node.i64_of("start").unwrap_or(0);
        let raw_end = node.i64_of("end").unwrap_or(-1);
        let in_frame = node.i64_of("in").unwrap_or(0).max(0);
        let out_frame = node.i64_of("out").unwrap_or(in_frame + 1);
        let enabled = node.bool_of("enabled").unwrap_or(true);

        let blend_mode = node
            .text_of("compositemode")
            .filter(|m| !m.eq_ignore_ascii_case("normal"))
            .map(|m| m.to_string());
        let label_color_index = node
            .child("labels")
            .and_then(|l| l.text_of("label2").or_else(|| l.text_of("label")))
            .and_then(map_label_color_name);

        let mut motion = VideoMotionIr::default();
        let mut crop = VideoCropIr::default();
        let mut flip_horizontal = false;
        let mut flip_vertical = false;
        let mut opacity = 100.0;
        let mut opacity_keyframes: Vec<ScalarKeyframe> = Vec::new();
        let mut speed = 1.0;
        let mut reverse = false;
        let mut time_remap_keyframes: Vec<TimeRemapKeyframe> = Vec::new();

        for filter in node.children_named("filter") {
            if let Some(effect) = filter.child("effect") {
                let eid = effect.text_of("effectid").unwrap_or("");
                let ename = effect.text_of("name").unwrap_or(eid);
                match eid {
                    "basic" => {
                        for p in effect.children_named("parameter") {
                            match p.text_of("parameterid").unwrap_or("") {
                                "scale" => {
                                    if let Some(v) = p.f64_of("value") {
                                        motion.scale = v;
                                    }
                                    motion.scale_keyframes = parse_scalar_keyframes(p, None);
                                }
                                "rotation" => {
                                    if let Some(v) = p.f64_of("value") {
                                        motion.rotation = v;
                                    }
                                    motion.rotation_keyframes = parse_scalar_keyframes(p, None);
                                }
                                "center" => {
                                    if let Some(val) = p.child("value") {
                                        motion.center_x = val.f64_of("horiz").unwrap_or(0.0);
                                        motion.center_y = val.f64_of("vert").unwrap_or(0.0);
                                    }
                                    motion.center_keyframes = parse_point_keyframes(p);
                                }
                                "anchorpoint" | "centerOffset" => {
                                    if let Some(val) = p.child("value") {
                                        motion.anchor_x = val.f64_of("horiz").unwrap_or(0.0);
                                        motion.anchor_y = val.f64_of("vert").unwrap_or(0.0);
                                    }
                                    motion.anchor_keyframes = parse_point_keyframes(p);
                                }
                                _ => {}
                            }
                        }
                    }
                    "opacity" => {
                        for p in effect.children_named("parameter") {
                            if p.text_of("parameterid") == Some("opacity") {
                                if let Some(v) = p.f64_of("value") {
                                    opacity = v.clamp(0.0, 100.0);
                                }
                                opacity_keyframes =
                                    parse_scalar_keyframes(p, Some((0.0, 100.0)));
                            }
                        }
                    }
                    "timeremap" => {
                        let mut variable_speed = false;
                        let mut graph_kfs: Vec<TimeRemapKeyframe> = Vec::new();
                        let mut const_speed = 1.0;
                        let mut is_zero_speed = false;
                        let mut const_reverse = false;

                        for p in effect.children_named("parameter") {
                            match p.text_of("parameterid").unwrap_or("") {
                                "speed" => {
                                    if let Some(v) = p.f64_of("value") {
                                        if v.abs() <= 0.001 {
                                            is_zero_speed = true;
                                        } else {
                                            const_speed = v.abs() / 100.0;
                                            if v < 0.0 {
                                                const_reverse = true;
                                            }
                                        }
                                    }
                                }
                                "reverse" => {
                                    if let Some(r) = p.bool_of("value") {
                                        const_reverse = r;
                                    }
                                }
                                "variablespeed" => {
                                    if let Some(vs) = p.bool_of("value") {
                                        variable_speed = vs;
                                    }
                                }
                                "graphdict" => {
                                    let tpf = frame_rate.ticks_per_frame() as f64;
                                    let fps_f = frame_rate.fps_f64();
                                    for kf in p.children_named("keyframe") {
                                        if let (Some(when_f), Some(val_f)) =
                                            (kf.f64_of("when"), kf.f64_of("value"))
                                        {
                                            let clip_ticks = (when_f * tpf).round() as i64;
                                            let source_secs = (val_f / fps_f).max(0.0);
                                            graph_kfs.push(TimeRemapKeyframe {
                                                clip_ticks,
                                                source_secs,
                                            });
                                        }
                                    }
                                }
                                _ => {}
                            }
                        }

                        if is_zero_speed && !graph_kfs.is_empty() {
                            // Resolve Freeze Frame: speed=0 with constant source frame in graphdict!
                            let hold_sec = graph_kfs[0].source_secs;
                            let end_ticks = frame_rate
                                .frames_to_ticks(out_frame.max(in_frame + 1) + 1_000_000);
                            time_remap_keyframes = vec![
                                TimeRemapKeyframe {
                                    clip_ticks: 0,
                                    source_secs: hold_sec,
                                },
                                TimeRemapKeyframe {
                                    clip_ticks: end_ticks,
                                    source_secs: hold_sec,
                                },
                            ];
                            speed = 1.0;
                            reverse = false;
                        } else if variable_speed && graph_kfs.len() >= 2 {
                            graph_kfs.sort_by_key(|k| k.clip_ticks);
                            graph_kfs.dedup_by_key(|k| k.clip_ticks);
                            time_remap_keyframes = graph_kfs;
                            speed = 1.0;
                            reverse = const_reverse;
                        } else {
                            speed = const_speed;
                            reverse = const_reverse;
                        }
                    }
                    "crop" => {
                        for p in effect.children_named("parameter") {
                            let val = p.f64_of("value").unwrap_or(0.0).clamp(0.0, 100.0);
                            match p.text_of("parameterid").unwrap_or("") {
                                "left" => crop.left = val,
                                "top" => crop.top = val,
                                "right" => crop.right = val,
                                "bottom" => crop.bottom = val,
                                _ => {}
                            }
                        }
                    }
                    "flop" => {
                        let mut found_dir = false;
                        for p in effect.children_named("parameter") {
                            if p.text_of("parameterid") == Some("direction") {
                                let v = p.text_of("value").unwrap_or("1");
                                match v {
                                    "1" | "horizontal" => {
                                        flip_horizontal = true;
                                        found_dir = true;
                                    }
                                    "2" | "vertical" => {
                                        flip_vertical = true;
                                        found_dir = true;
                                    }
                                    "3" | "both" => {
                                        flip_horizontal = true;
                                        flip_vertical = true;
                                        found_dir = true;
                                    }
                                    _ => {}
                                }
                            }
                        }
                        if !found_dir {
                            flip_horizontal = true;
                        }
                    }
                    other if !other.is_empty() => {
                        self.warn_once(
                            other,
                            "UNSUPPORTED_VIDEO_EFFECT",
                            format!("Video effect '{ename}' ({other}) is not mapped in Premiere."),
                        );
                    }
                    _ => {}
                }
            }
        }

        collect_links(node, &xml_id, raw_links);
        let markers = parse_markers(node);

        Some((
            VideoClipItemIr {
                xml_id,
                name,
                media_id,
                nested_sequence_id,
                is_adjustment_layer,
                frame_rate,
                start_frame: raw_start.max(0),
                end_frame: raw_end.max(0),
                in_frame,
                out_frame,
                enabled,
                motion,
                crop,
                blend_mode,
                flip_horizontal,
                flip_vertical,
                label_color_index,
                opacity,
                opacity_keyframes,
                speed,
                reverse,
                time_remap_keyframes,
                markers,
                head_transition_idx: None,
                tail_transition_idx: None,
            },
            raw_start < 0,
            raw_end < 0,
        ))
    }

    fn parse_audio_track(
        &mut self,
        index: usize,
        track_node: &XmlNode,
        seq_rate: FrameRate,
        raw_links: &mut Vec<Vec<String>>,
    ) -> AudioTrackIr {
        let enabled = track_node.bool_of("enabled").unwrap_or(true);
        let locked = track_node.bool_of("locked").unwrap_or(false);

        enum AudioTrackEntry {
            Clip(Box<AudioClipItemIr>, bool, bool),
            Transition(TransitionIr),
        }

        let mut entries: Vec<AudioTrackEntry> = Vec::new();
        for ch in &track_node.children {
            match ch.tag.as_str() {
                "clipitem" => {
                    if let Some((clip, start_neg, end_neg)) =
                        self.parse_audio_clipitem(ch, seq_rate, raw_links)
                    {
                        entries.push(AudioTrackEntry::Clip(Box::new(clip), start_neg, end_neg));
                    }
                }
                "transitionitem" => {
                    if let Some(tr) = self.parse_audio_transition(ch) {
                        entries.push(AudioTrackEntry::Transition(tr));
                    }
                }
                _ => {}
            }
        }

        let mut clips: Vec<AudioClipItemIr> = Vec::new();
        let mut transitions: Vec<TransitionIr> = Vec::new();

        for i in 0..entries.len() {
            match &entries[i] {
                AudioTrackEntry::Clip(c, start_neg, end_neg) => {
                    let mut clip = (**c).clone();

                    if i > 0
                        && let AudioTrackEntry::Transition(tr) = &entries[i - 1]
                    {
                        let tr_idx = transitions.len().saturating_sub(1);
                        if *start_neg {
                            clip.start_frame = tr.cut_frame;
                            let post_overlap = (tr.end_frame - tr.cut_frame).max(0);
                            clip.in_frame += post_overlap;
                        }
                        if (clip.start_frame - tr.cut_frame).abs() <= 1 {
                            clip.head_transition_idx = Some(tr_idx);
                            if let Some(t_mut) = transitions.get_mut(tr_idx) {
                                t_mut.has_incoming_clip = true;
                            }
                        }
                    }

                    if i + 1 < entries.len()
                        && let AudioTrackEntry::Transition(tr) = &entries[i + 1]
                    {
                        let next_tr_idx = transitions.len();
                        if *end_neg {
                            clip.end_frame = tr.cut_frame;
                            let pre_overlap = (tr.cut_frame - tr.start_frame).max(0);
                            clip.out_frame = (clip.out_frame - pre_overlap).max(clip.in_frame);
                        }
                        if (clip.end_frame - tr.cut_frame).abs() <= 1 {
                            clip.tail_transition_idx = Some(next_tr_idx);
                        }
                    }

                    if clip.end_frame <= clip.start_frame {
                        let dur = (clip.out_frame - clip.in_frame).max(1);
                        clip.end_frame = clip.start_frame + dur;
                    }

                    clips.push(clip);
                }
                AudioTrackEntry::Transition(tr) => {
                    let mut t = tr.clone();
                    if let Some(prev) = clips.last()
                        && (prev.end_frame - t.cut_frame).abs() <= 1
                    {
                        t.has_outgoing_clip = true;
                    }
                    transitions.push(t);
                }
            }
        }

        AudioTrackIr {
            index,
            enabled,
            locked,
            clips,
            transitions,
        }
    }

    fn parse_audio_clipitem(
        &mut self,
        node: &XmlNode,
        seq_rate: FrameRate,
        raw_links: &mut Vec<Vec<String>>,
    ) -> Option<(AudioClipItemIr, bool, bool)> {
        let (media_id, nested_sequence_id) = if let Some(seq_node) = node.child("sequence") {
            let sid = self.resolve_nested_sequence(seq_node);
            (String::new(), Some(sid))
        } else {
            let file_node = node.child("file")?;
            let mid = self.resolve_file_ref(file_node)?;
            if let Some(asset) = self.media_map.get_mut(&mid) {
                asset.has_audio = true;
            }
            (mid, None)
        };

        let fallback_id = nested_sequence_id.as_deref().unwrap_or(&media_id);
        let xml_id = node.attr("id").unwrap_or(fallback_id).to_string();
        let name = node.text_of("name").unwrap_or("Audio Clip").to_string();
        let frame_rate = parse_rate(node.child("rate")).unwrap_or(seq_rate);
        let raw_start = node.i64_of("start").unwrap_or(0);
        let raw_end = node.i64_of("end").unwrap_or(-1);
        let in_frame = node.i64_of("in").unwrap_or(0).max(0);
        let out_frame = node.i64_of("out").unwrap_or(in_frame + 1);
        let enabled = node.bool_of("enabled").unwrap_or(true);

        let source_channel_index = node
            .child("sourcetrack")
            .and_then(|st| st.u32_of("trackindex"))
            .unwrap_or(1)
            .max(1);

        let mut level = 1.0;
        let mut level_keyframes: Vec<ScalarKeyframe> = Vec::new();
        let mut pan = 0.0;
        let mut speed = 1.0;
        let mut reverse = false;

        for filter in node.children_named("filter") {
            if let Some(effect) = filter.child("effect") {
                let eid = effect.text_of("effectid").unwrap_or("");
                match eid {
                    "audiolevels" => {
                        for p in effect.children_named("parameter") {
                            if p.text_of("parameterid") == Some("level") {
                                if let Some(v) = p.f64_of("value") {
                                    level = v.max(0.0);
                                }
                                level_keyframes = parse_scalar_keyframes(p, Some((0.0, 100.0)));
                            }
                        }
                    }
                    "audiopan" => {
                        for p in effect.children_named("parameter") {
                            if p.text_of("parameterid") == Some("pan")
                                && let Some(v) = p.f64_of("value") {
                                    pan = v.clamp(-1.0, 1.0);
                                }
                        }
                    }
                    "timeremap" => {
                        for p in effect.children_named("parameter") {
                            if p.text_of("parameterid") == Some("speed")
                                && let Some(v) = p.f64_of("value")
                                    && v.abs() > 0.001 {
                                        speed = v.abs() / 100.0;
                                        if v < 0.0 {
                                            reverse = true;
                                        }
                                    }
                        }
                    }
                    _ => {}
                }
            }
        }

        collect_links(node, &xml_id, raw_links);
        let markers = parse_markers(node);

        // Refined after full sequence link resolution in `parse_fcp7_xml`.
        let channel_count = 1;

        Some((
            AudioClipItemIr {
                xml_id,
                name,
                media_id,
                nested_sequence_id,
                frame_rate,
                start_frame: raw_start.max(0),
                end_frame: raw_end.max(0),
                in_frame,
                out_frame,
                enabled,
                source_channel_index,
                channel_count,
                level,
                level_keyframes,
                pan,
                speed,
                reverse,
                markers,
                head_transition_idx: None,
                tail_transition_idx: None,
            },
            raw_start < 0,
            raw_end < 0,
        ))
    }

    fn parse_audio_transition(&mut self, node: &XmlNode) -> Option<TransitionIr> {
        let start_frame = node.i64_of("start")?;
        let end_frame = node.i64_of("end")?;
        let alignment = node.text_of("alignment").unwrap_or("center");
        let cut_frame = match alignment {
            "start" | "start-black" => start_frame,
            "end" | "end-black" => end_frame,
            _ => (start_frame + end_frame) / 2,
        };
        let (name, effect_id) = if let Some(eff) = node.child("effect") {
            let id = eff.text_of("effectid").unwrap_or("Constant Power").to_string();
            let low = id.to_ascii_lowercase();
            let mapped = if low.contains("0db") || low.contains("gain") {
                "Constant Gain"
            } else if low.contains("exp") {
                "Exponential Fade"
            } else {
                "Constant Power"
            };
            (mapped.to_string(), mapped.to_string())
        } else {
            // DaVinci Resolve omits <effect> on audio <transitionitem>; default to Premiere Cmd+D Constant Power.
            ("Constant Power".to_string(), "Constant Power".to_string())
        };

        Some(TransitionIr {
            name,
            effect_id,
            start_frame,
            end_frame,
            cut_frame,
            has_outgoing_clip: false,
            has_incoming_clip: false,
        })
    }

    fn parse_transition(&mut self, node: &XmlNode) -> Option<TransitionIr> {
        let start_frame = node.i64_of("start")?;
        let end_frame = node.i64_of("end")?;
        let alignment = node.text_of("alignment").unwrap_or("center");
        let cut_frame = match alignment {
            "start" | "start-black" => start_frame,
            "end" | "end-black" => end_frame,
            _ => (start_frame + end_frame) / 2,
        };
        let (name, effect_id) = if let Some(eff) = node.child("effect") {
            let n = eff.text_of("name").unwrap_or("Cross Dissolve").to_string();
            let id = eff.text_of("effectid").unwrap_or("Cross Dissolve").to_string();
            (n, id)
        } else {
            ("Cross Dissolve".to_string(), "Cross Dissolve".to_string())
        };

        let eff_norm = effect_id.trim().to_ascii_lowercase();
        let name_norm = name.trim().to_ascii_lowercase();
        let is_cross_dissolve = matches!(
            eff_norm.as_str(),
            "cross dissolve" | "crossdissolve" | "cross_dissolve" | "crossdissolve2"
        ) || (eff_norm == "dissolve"
            && (name_norm.is_empty() || name_norm == "cross dissolve"));
        if !is_cross_dissolve {
            self.warn_once(
                &format!("vtr:{effect_id}:{name}"),
                "TRANSITION_FALLBACK",
                format!(
                    "Video transition '{name}' was mapped to Premiere Cross Dissolve."
                ),
            );
        }

        Some(TransitionIr {
            name,
            effect_id,
            start_frame,
            end_frame,
            cut_frame,
            has_outgoing_clip: false,
            has_incoming_clip: false,
        })
    }
}

fn parse_scalar_keyframes(
    param_node: &XmlNode,
    clamp_range: Option<(f64, f64)>,
) -> Vec<ScalarKeyframe> {
    let mut list: Vec<ScalarKeyframe> = param_node
        .children_named("keyframe")
        .filter_map(|kf| {
            let frame = kf.i64_of("when")?;
            let raw = kf.f64_of("value")?;
            let value = match clamp_range {
                Some((lo, hi)) => raw.clamp(lo, hi),
                None => raw,
            };
            let ease = kf.child("inbez").is_some() || kf.child("outbez").is_some();
            Some(ScalarKeyframe { frame, value, ease })
        })
        .collect();
    list.sort_by_key(|k| k.frame);
    let mut deduped: Vec<ScalarKeyframe> = Vec::with_capacity(list.len());
    for kf in list {
        if let Some(last) = deduped.last_mut()
            && last.frame == kf.frame
        {
            *last = kf;
        } else {
            deduped.push(kf);
        }
    }
    deduped
}

fn parse_point_keyframes(param_node: &XmlNode) -> Vec<PointKeyframe> {
    let mut list: Vec<PointKeyframe> = param_node
        .children_named("keyframe")
        .filter_map(|kf| {
            let frame = kf.i64_of("when")?;
            let val = kf.child("value")?;
            let x = val.f64_of("horiz").unwrap_or(0.0);
            let y = val.f64_of("vert").unwrap_or(0.0);
            let ease = kf.child("inbez").is_some() || kf.child("outbez").is_some();
            Some(PointKeyframe { frame, x, y, ease })
        })
        .collect();
    list.sort_by_key(|k| k.frame);
    let mut deduped: Vec<PointKeyframe> = Vec::with_capacity(list.len());
    for kf in list {
        if let Some(last) = deduped.last_mut()
            && last.frame == kf.frame
        {
            *last = kf;
        } else {
            deduped.push(kf);
        }
    }
    deduped
}

fn parse_rate(rate_node: Option<&XmlNode>) -> Option<FrameRate> {
    let n = rate_node?;
    let tb = n.u32_of("timebase")?;
    let ntsc = n.bool_of("ntsc").unwrap_or(false);
    Some(FrameRate::new(tb, ntsc))
}

fn parse_markers(node: &XmlNode) -> Vec<MarkerIr> {
    node.children_named("marker")
        .filter_map(|m| {
            let in_frame = m.i64_of("in")?;
            let out_frame = m.i64_of("out").filter(|&v| v >= 0);
            Some(MarkerIr {
                name: m.text_of("name").unwrap_or("").to_string(),
                comment: m.text_of("comment").unwrap_or("").to_string(),
                in_frame,
                out_frame,
            })
        })
        .collect()
}

fn collect_links(node: &XmlNode, self_id: &str, raw_links: &mut Vec<Vec<String>>) {
    let mut refs: Vec<String> = node
        .children_named("link")
        .filter_map(|l| l.text_of("linkclipref").map(|s| s.to_string()))
        .collect();
    if refs.len() > 1 {
        if !refs.iter().any(|r| r == self_id) {
            refs.push(self_id.to_string());
        }
        raw_links.push(refs);
    }
}

fn build_link_groups(raw_links: &[Vec<String>]) -> Vec<LinkGroupIr> {
    // Union-find over string IDs to produce clean, deduplicated Link groups
    let mut parent: HashMap<String, String> = HashMap::new();
    let mut order: Vec<String> = Vec::new();

    fn find(parent: &mut HashMap<String, String>, x: &str) -> String {
        let p = parent.get(x).cloned().unwrap_or_else(|| x.to_string());
        if p == x {
            p
        } else {
            let root = find(parent, &p);
            parent.insert(x.to_string(), root.clone());
            root
        }
    }

    for group in raw_links {
        if group.len() < 2 {
            continue;
        }
        for id in group {
            if !parent.contains_key(id) {
                parent.insert(id.clone(), id.clone());
                order.push(id.clone());
            }
        }
        let first_root = find(&mut parent, &group[0]);
        for id in &group[1..] {
            let r = find(&mut parent, id);
            if r != first_root {
                parent.insert(r, first_root.clone());
            }
        }
    }

    let mut buckets: HashMap<String, Vec<String>> = HashMap::new();
    let mut bucket_order: Vec<String> = Vec::new();
    for id in order {
        let r = find(&mut parent, &id);
        if !buckets.contains_key(&r) {
            bucket_order.push(r.clone());
        }
        buckets.entry(r).or_default().push(id);
    }

    bucket_order
        .into_iter()
        .filter_map(|r| {
            let ids = buckets.remove(&r)?;
            if ids.len() >= 2 {
                Some(LinkGroupIr { clip_xml_ids: ids })
            } else {
                None
            }
        })
        .collect()
}

/// Parses a DaVinci Resolve / FCP7 `xmeml` document into our canonical `ProjectIr`.
pub fn parse_fcp7_xml(xml: &str, mappings: &[PathMapping]) -> Result<ProjectIr> {
    let root = parse_dom(xml)?;
    if root.tag != "xmeml" {
        return Err(Error::InvalidInput(format!(
            "Expected root tag <xmeml>, found <{}>. Export as Final Cut Pro 7 XML (.xml) from DaVinci Resolve.",
            root.tag
        )));
    }

    let mut state = ParserState::new(mappings);
    state.index_all_files(&root);

    let mut project_name = "Converted Project".to_string();
    let mut bins = Vec::new();

    if let Some(proj) = root.child("project") {
        if let Some(n) = proj.text_of("name") {
            project_name = n.to_string();
        }
        if let Some(children) = proj.child("children") {
            for ch in &children.children {
                match ch.tag.as_str() {
                    "bin" => bins.push(state.parse_bin(ch)),
                    "sequence" => {
                        let seq = state.parse_sequence(ch);
                        state.sequences.push(seq);
                    }
                    _ => {}
                }
            }
        }
    } else {
        // Direct `<xmeml><sequence>...</sequence></xmeml>` (standard DaVinci Resolve Timeline export)
        for ch in &root.children {
            match ch.tag.as_str() {
                "sequence" => {
                    let seq = state.parse_sequence(ch);
                    if project_name == "Converted Project" {
                        project_name = seq.name.clone();
                    }
                    state.sequences.push(seq);
                }
                "bin" => bins.push(state.parse_bin(ch)),
                _ => {}
            }
        }
    }

    if state.sequences.is_empty() {
        return Err(Error::InvalidInput(
            "No <sequence> found in XML file.".to_string(),
        ));
    }

    // Refine audio clip channel_count: if an audio track's clips reference a 2-channel media asset
    // and are NOT paired with a sibling channel-2 audio clip in the same link group, treat as stereo (2ch)
    // when Resolve exported stereo as a single track!
    for seq in &mut state.sequences {
        // Collect which xml_ids are audio clips and their (media_id, source_channel_index)
        let mut audio_ch_by_id: HashMap<String, (String, u32)> = HashMap::new();
        for at in &seq.audio_tracks {
            for c in &at.clips {
                audio_ch_by_id.insert(c.xml_id.clone(), (c.media_id.clone(), c.source_channel_index));
            }
        }

        // Check if any clip is part of a split-stereo link pair (ch1 + ch2 of same media)
        let mut split_stereo_ids: HashSet<String> = HashSet::new();
        for lg in &seq.links {
            let mut per_media: HashMap<&str, HashSet<u32>> = HashMap::new();
            for id in &lg.clip_xml_ids {
                if let Some((mid, ch)) = audio_ch_by_id.get(id) {
                    per_media.entry(mid.as_str()).or_default().insert(*ch);
                }
            }
            for (mid, chs) in per_media {
                if chs.len() >= 2 {
                    for id in &lg.clip_xml_ids {
                        if let Some((m, _)) = audio_ch_by_id.get(id)
                            && m == mid {
                                split_stereo_ids.insert(id.clone());
                            }
                    }
                }
            }
        }

        for at in &mut seq.audio_tracks {
            for c in &mut at.clips {
                let asset_ch = if c.nested_sequence_id.is_some() {
                    2
                } else {
                    state
                        .media_map
                        .get(&c.media_id)
                        .map(|m| m.audio_channels)
                        .unwrap_or(1)
                };
                if asset_ch >= 2 && c.source_channel_index == 1 && !split_stereo_ids.contains(&c.xml_id) {
                    c.channel_count = 2;
                } else {
                    c.channel_count = 1;
                }
            }
        }
    }

    let media: Vec<MediaAsset> = state
        .media_order
        .into_iter()
        .filter_map(|id| state.media_map.remove(&id))
        .collect();

    Ok(ProjectIr {
        name: project_name,
        media,
        bins,
        sequences: state.sequences,
        warnings: state.warnings,
    })
}
