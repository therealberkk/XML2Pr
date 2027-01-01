use crate::error::{Error, Result};
use crate::ir::*;
use crate::path_map::{apply_path_mappings, from_premiere_media_path, PathMapping};
use crate::time::{
    audio_sample_rate_from_ticks, FrameRate, PREMIERE_UNITY_AUDIO_GAIN, TICKS_PER_SECOND,
};
use flate2::read::GzDecoder;
use quick_xml::events::Event;
use quick_xml::Reader;
use std::collections::{HashMap, HashSet};
use std::io::Read;

#[derive(Debug, Clone)]
struct PrNode {
    tag: String,
    attrs: Vec<(String, String)>,
    text: String,
    children: Vec<PrNode>,
}

impl PrNode {
    fn attr(&self, key: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    }

    fn child(&self, tag: &str) -> Option<&PrNode> {
        self.children.iter().find(|c| c.tag == tag)
    }

    fn children_named<'a>(&'a self, tag: &'a str) -> impl Iterator<Item = &'a PrNode> {
        self.children.iter().filter(move |c| c.tag == tag)
    }

    fn find_descendant(&self, tag: &str) -> Option<&PrNode> {
        for c in &self.children {
            if c.tag == tag {
                return Some(c);
            }
            if let Some(found) = c.find_descendant(tag) {
                return Some(found);
            }
        }
        None
    }

    fn collect_descendants<'a>(&'a self, tag: &str, out: &mut Vec<&'a PrNode>) {
        for c in &self.children {
            if c.tag == tag {
                out.push(c);
            }
            c.collect_descendants(tag, out);
        }
    }

    fn text_of(&self, tag: &str) -> Option<&str> {
        self.child(tag)
            .map(|c| c.text.trim())
            .filter(|s| !s.is_empty())
    }

    fn descendant_text(&self, tag: &str) -> Option<&str> {
        self.find_descendant(tag)
            .map(|c| c.text.trim())
            .filter(|s| !s.is_empty())
    }
}

struct PrGraph {
    nodes: Vec<PrNode>,
    by_id: HashMap<String, usize>,
    by_uid: HashMap<String, usize>,
}

impl PrGraph {
    fn parse(xml: &str) -> Result<Self> {
        let mut reader = Reader::from_str(xml);
        reader.config_mut().trim_text(false);

        let mut stack: Vec<PrNode> = Vec::new();
        let mut top_nodes: Vec<PrNode> = Vec::new();
        let mut in_root = false;

        loop {
            match reader.read_event() {
                Ok(Event::Start(e)) => {
                    let tag = String::from_utf8_lossy(e.name().as_ref()).into_owned();
                    if !in_root && tag == "PremiereData" {
                        in_root = true;
                        continue;
                    }
                    if !in_root {
                        continue;
                    }
                    let mut attrs = Vec::new();
                    for a in e.attributes().flatten() {
                        let k = String::from_utf8_lossy(a.key.as_ref()).into_owned();
                        let v = a.unescape_value().unwrap_or_default().into_owned();
                        attrs.push((k, v));
                    }
                    stack.push(PrNode {
                        tag,
                        attrs,
                        text: String::new(),
                        children: Vec::new(),
                    });
                }
                Ok(Event::Empty(e)) => {
                    if !in_root {
                        continue;
                    }
                    let tag = String::from_utf8_lossy(e.name().as_ref()).into_owned();
                    let mut attrs = Vec::new();
                    for a in e.attributes().flatten() {
                        let k = String::from_utf8_lossy(a.key.as_ref()).into_owned();
                        let v = a.unescape_value().unwrap_or_default().into_owned();
                        attrs.push((k, v));
                    }
                    let node = PrNode {
                        tag,
                        attrs,
                        text: String::new(),
                        children: Vec::new(),
                    };
                    if let Some(parent) = stack.last_mut() {
                        parent.children.push(node);
                    } else {
                        top_nodes.push(node);
                    }
                }
                Ok(Event::Text(t)) => {
                    if let Some(top) = stack.last_mut()
                        && let Ok(unescaped) = t.unescape()
                    {
                        top.text.push_str(&unescaped);
                    }
                }
                Ok(Event::CData(c)) => {
                    if let Some(top) = stack.last_mut() {
                        top.text.push_str(&String::from_utf8_lossy(c.as_ref()));
                    }
                }
                Ok(Event::End(e)) => {
                    let tag = String::from_utf8_lossy(e.name().as_ref()).into_owned();
                    if stack.is_empty() {
                        if tag == "PremiereData" {
                            break;
                        }
                        continue;
                    }
                    if let Some(node) = stack.pop() {
                        if let Some(parent) = stack.last_mut() {
                            parent.children.push(node);
                        } else {
                            top_nodes.push(node);
                        }
                    }
                }
                Ok(Event::Eof) => break,
                Err(e) => return Err(Error::XmlParse(e.to_string())),
                _ => {}
            }
        }

        if !in_root {
            return Err(Error::InvalidInput(
                "Missing <PremiereData> root element in .prproj file.".to_string(),
            ));
        }

        let mut by_id = HashMap::with_capacity(top_nodes.len());
        let mut by_uid = HashMap::with_capacity(top_nodes.len() / 2);
        for (idx, n) in top_nodes.iter().enumerate() {
            if let Some(id) = n.attr("ObjectID") {
                by_id.insert(id.to_string(), idx);
            }
            if let Some(uid) = n.attr("ObjectUID") {
                by_uid.insert(uid.to_string(), idx);
            }
        }

        Ok(Self {
            nodes: top_nodes,
            by_id,
            by_uid,
        })
    }

    fn get_id(&self, id: &str) -> Option<&PrNode> {
        self.by_id.get(id).map(|&i| &self.nodes[i])
    }

    fn get_uid(&self, uid: &str) -> Option<&PrNode> {
        self.by_uid.get(uid).map(|&i| &self.nodes[i])
    }

    fn resolve_ref<'a>(&'a self, node: &'a PrNode) -> Option<&'a PrNode> {
        if let Some(r) = node.attr("ObjectRef") {
            return self.get_id(r);
        }
        if let Some(u) = node.attr("ObjectURef") {
            return self.get_uid(u);
        }
        None
    }
}

struct ParserCtx<'a> {
    graph: &'a PrGraph,
    mappings: &'a [PathMapping],
    media_by_uid: HashMap<String, MediaAsset>,
    media_order: Vec<String>,
    synthetic_uids: HashMap<String, SyntheticKind>,
    warnings: Vec<ConversionWarning>,
    warned_keys: HashSet<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum SyntheticKind {
    AdjustmentLayer,
    Other(String),
}

impl<'a> ParserCtx<'a> {
    fn warn_once(&mut self, key: &str, code: &str, message: String) {
        if self.warned_keys.insert(key.to_string()) {
            self.warnings.push(ConversionWarning {
                code: code.to_string(),
                message,
            });
        }
    }

    fn extract_media(&mut self) {
        for node in &self.graph.nodes {
            if node.tag != "Media" {
                continue;
            }
            let Some(uid) = node.attr("ObjectUID") else {
                continue;
            };
            let title = node.text_of("Title").unwrap_or("").to_string();
            let raw_path = node
                .text_of("ActualMediaFilePath")
                .or_else(|| node.text_of("FilePath"))
                .unwrap_or("");
            let is_infinite = node
                .text_of("Infinite")
                .map(|s| s.eq_ignore_ascii_case("true"))
                .unwrap_or(false);
            let is_adj = node
                .descendant_text("IsAdjustmentLayer")
                .map(|s| s.eq_ignore_ascii_case("true"))
                .unwrap_or(false)
                || title.eq_ignore_ascii_case("Adjustment Layer");

            let decoded = from_premiere_media_path(raw_path);
            if is_adj {
                self.synthetic_uids
                    .insert(uid.to_string(), SyntheticKind::AdjustmentLayer);
                continue;
            }
            // Note: Still images (.png/.jpg/.psd) also carry `<Infinite>true</Infinite>` in Premiere
            // but have a real file path (`!decoded.is_empty()`). Only treat Media without a real
            // file path as a synthetic Premiere generator (Black Video, Color Matte, Graphics, etc.).
            if decoded.is_empty() {
                let label = if title.is_empty() {
                    "Synthetic Premiere Media".to_string()
                } else {
                    title
                };
                self.synthetic_uids
                    .insert(uid.to_string(), SyntheticKind::Other(label));
                continue;
            }
            let _ = is_infinite;

            let file_path = apply_path_mappings(&decoded, self.mappings);

            let vstream = node
                .child("VideoStream")
                .and_then(|r| self.graph.resolve_ref(r));
            let astream = node
                .child("AudioStream")
                .and_then(|r| self.graph.resolve_ref(r));

            let has_video = vstream.is_some();
            let has_audio = astream.is_some();

            let (width, height) = vstream
                .and_then(|vs| vs.descendant_text("FrameRect"))
                .and_then(parse_frame_rect)
                .unwrap_or((1920, 1080));

            let frame_rate = vstream
                .and_then(|vs| vs.descendant_text("FrameRate"))
                .and_then(|s| s.parse::<i64>().ok())
                .map(FrameRate::from_ticks)
                .unwrap_or_default();

            let v_dur_ticks = vstream
                .and_then(|vs| vs.descendant_text("Duration"))
                .and_then(|s| s.parse::<i64>().ok())
                .unwrap_or(0);
            let a_dur_ticks = astream
                .and_then(|as_| as_.descendant_text("Duration"))
                .and_then(|s| s.parse::<i64>().ok())
                .unwrap_or(0);
            let dur_ticks = v_dur_ticks.max(a_dur_ticks);
            let duration_frames = if dur_ticks > 0 {
                frame_rate.ticks_to_frames(dur_ticks).max(1)
            } else {
                300
            };

            let audio_sample_rate = astream
                .and_then(|as_| as_.descendant_text("FrameRate"))
                .and_then(|s| s.parse::<i64>().ok())
                .map(audio_sample_rate_from_ticks)
                .unwrap_or(48_000);

            let audio_channels = astream
                .and_then(|as_| as_.descendant_text("ChannelType"))
                .and_then(|s| s.parse::<u32>().ok())
                .map(|ct| if ct == 0 { 1 } else { 2 })
                .unwrap_or(if has_audio { 2 } else { 0 });

            let name = if !title.is_empty() {
                title
            } else {
                file_path
                    .rsplit(['/', '\\'])
                    .next()
                    .unwrap_or("Media")
                    .to_string()
            };

            let asset = MediaAsset {
                id: uid.to_string(),
                name,
                file_path,
                frame_rate,
                duration_frames,
                has_video,
                width,
                height,
                has_audio,
                audio_channels,
                audio_sample_rate,
                drop_frame: false,
            };

            self.media_by_uid.insert(uid.to_string(), asset);
            self.media_order.push(uid.to_string());
        }
    }

    fn extract_bins(&self) -> Vec<BinIr> {
        // Find root Project -> RootProjectItem -> Items -> BinProjectItem
        let mut root_bin_uids: Vec<String> = Vec::new();
        for node in &self.graph.nodes {
            if node.tag == "RootProjectItem" {
                let mut items = Vec::new();
                node.collect_descendants("Item", &mut items);
                for it in items {
                    if let Some(u) = it.attr("ObjectURef")
                        && let Some(target) = self.graph.get_uid(u)
                        && target.tag == "BinProjectItem"
                    {
                        root_bin_uids.push(u.to_string());
                    }
                }
            }
        }
        let mut visited = HashSet::new();
        let mut bins = Vec::new();
        for uid in root_bin_uids {
            if let Some(bin) = self.parse_bin(&uid, &mut visited) {
                bins.push(bin);
            }
        }
        bins
    }

    fn parse_bin(&self, bin_uid: &str, visited: &mut HashSet<String>) -> Option<BinIr> {
        if !visited.insert(bin_uid.to_string()) {
            return None;
        }
        let node = self.graph.get_uid(bin_uid)?;
        if node.tag != "BinProjectItem" {
            return None;
        }
        let name = node
            .descendant_text("Name")
            .unwrap_or("Bin")
            .to_string();
        let mut media_ids = Vec::new();
        let mut sequence_ids = Vec::new();
        let mut child_bins = Vec::new();

        let mut items = Vec::new();
        node.collect_descendants("Item", &mut items);
        for it in items {
            let Some(child_uid) = it.attr("ObjectURef") else {
                continue;
            };
            let Some(child) = self.graph.get_uid(child_uid) else {
                continue;
            };
            match child.tag.as_str() {
                "BinProjectItem" => {
                    if let Some(sub) = self.parse_bin(child_uid, visited) {
                        child_bins.push(sub);
                    }
                }
                "ClipProjectItem" => {
                    if let Some(mc_ref) = child.find_descendant("MasterClip")
                        && let Some(mc) = self.graph.resolve_ref(mc_ref)
                    {
                        if let Some(seq_uid) = self.master_clip_sequence_uid(mc) {
                            sequence_ids.push(seq_uid);
                        } else if let Some(m_uid) = self.master_clip_media_uid(mc)
                            && self.media_by_uid.contains_key(&m_uid)
                        {
                            media_ids.push(m_uid);
                        }
                    }
                }
                _ => {}
            }
        }

        Some(BinIr {
            name,
            media_ids,
            sequence_ids,
            child_bins,
        })
    }

    fn master_clip_media_uid(&self, mc: &PrNode) -> Option<String> {
        let mut clip_refs = Vec::new();
        mc.collect_descendants("Clip", &mut clip_refs);
        for cr in clip_refs {
            if let Some(mc_item) = self.graph.resolve_ref(cr)
                && let Some(inner_clip_ref) = mc_item.find_descendant("Clip")
                && let Some(clip_node) = self.graph.resolve_ref(inner_clip_ref)
                && let Some(src_ref) = clip_node.find_descendant("Source")
                && let Some(src) = self.graph.resolve_ref(src_ref)
                && let Some(m_ref) = src.find_descendant("Media")
                && let Some(uid) = m_ref.attr("ObjectURef")
            {
                return Some(uid.to_string());
            }
        }
        None
    }

    fn master_clip_sequence_uid(&self, mc: &PrNode) -> Option<String> {
        let mut clip_refs = Vec::new();
        mc.collect_descendants("Clip", &mut clip_refs);
        for cr in clip_refs {
            if let Some(mc_item) = self.graph.resolve_ref(cr)
                && let Some(inner_clip_ref) = mc_item.find_descendant("Clip")
                && let Some(clip_node) = self.graph.resolve_ref(inner_clip_ref)
                && let Some(src_ref) = clip_node.find_descendant("Source")
                && let Some(src) = self.graph.resolve_ref(src_ref)
                && let Some(s_ref) = src.find_descendant("Sequence")
                && let Some(uid) = s_ref.attr("ObjectURef")
            {
                return Some(uid.to_string());
            }
        }
        None
    }

    fn extract_sequences(&mut self) -> Vec<SequenceIr> {
        // Pre-index all Link nodes: track_item ObjectID -> link ObjectID
        let mut all_links: Vec<Vec<String>> = Vec::new();
        for node in &self.graph.nodes {
            if node.tag == "Link" {
                let mut tis = Vec::new();
                node.collect_descendants("TrackItem", &mut tis);
                let ids: Vec<String> = tis
                    .into_iter()
                    .filter_map(|t| t.attr("ObjectRef").map(|s| s.to_string()))
                    .collect();
                if ids.len() >= 2 {
                    all_links.push(ids);
                }
            }
        }

        let seq_indices: Vec<usize> = self
            .graph
            .nodes
            .iter()
            .enumerate()
            .filter(|(_, n)| n.tag == "Sequence")
            .map(|(i, _)| i)
            .collect();

        let mut sequences = Vec::new();
        for idx in seq_indices {
            if let Some(seq) = self.parse_sequence(idx, &all_links) {
                sequences.push(seq);
            }
        }
        sequences
    }

    fn parse_sequence(&mut self, seq_idx: usize, all_links: &[Vec<String>]) -> Option<SequenceIr> {
        let seq_node = &self.graph.nodes[seq_idx];
        let seq_uid = seq_node
            .attr("ObjectUID")
            .map(|s| s.to_string())
            .unwrap_or_else(|| format!("pr-seq-{seq_idx}"));
        let seq_name = seq_node
            .text_of("Name")
            .unwrap_or("Sequence")
            .to_string();

        // Collect TrackGroup refs via <TrackGroups><TrackGroup><Second ObjectRef="..."/>
        let mut v_group: Option<&PrNode> = None;
        let mut a_group: Option<&PrNode> = None;
        let mut d_group: Option<&PrNode> = None;

        if let Some(tgs) = seq_node.child("TrackGroups") {
            for tg_entry in tgs.children_named("TrackGroup") {
                if let Some(sec) = tg_entry.child("Second")
                    && let Some(tg_node) = self.graph.resolve_ref(sec)
                {
                    match tg_node.tag.as_str() {
                        "VideoTrackGroup" => v_group = Some(tg_node),
                        "AudioTrackGroup" => a_group = Some(tg_node),
                        "DataTrackGroup" => d_group = Some(tg_node),
                        _ => {}
                    }
                }
            }
        }

        let (width, height) = v_group
            .and_then(|vg| vg.descendant_text("FrameRect"))
            .and_then(parse_frame_rect)
            .unwrap_or((1920, 1080));

        let seq_fps = v_group
            .and_then(|vg| vg.descendant_text("FrameRate"))
            .and_then(|s| s.parse::<i64>().ok())
            .map(FrameRate::from_ticks)
            .unwrap_or_default();

        let audio_sample_rate = a_group
            .and_then(|ag| ag.descendant_text("FrameRate"))
            .and_then(|s| s.parse::<i64>().ok())
            .map(audio_sample_rate_from_ticks)
            .unwrap_or(48_000);

        let zero_point_ticks = seq_node
            .descendant_text("MZ.ZeroPoint")
            .and_then(|s| s.parse::<i64>().ok())
            .unwrap_or(0);
        let start_timecode_frames = seq_fps.ticks_to_frames(zero_point_ticks).max(0);

        let vdf = seq_node
            .descendant_text("MZ.Sequence.VideoTimeDisplayFormat")
            .and_then(|s| s.parse::<u32>().ok())
            .unwrap_or(104);
        let drop_frame = matches!(vdf, 102 | 106);

        let markers = self.extract_markers(seq_node, seq_fps);

        // Parse Video Tracks
        let mut seq_item_ids: HashSet<String> = HashSet::new();
        let mut video_tracks: Vec<VideoTrackIr> = Vec::new();
        if let Some(vg) = v_group {
            let mut track_refs = Vec::new();
            vg.collect_descendants("Track", &mut track_refs);
            for (t_idx, tr) in track_refs.into_iter().enumerate() {
                if let Some(track_node) = self.graph.resolve_ref(tr)
                    && track_node.tag == "VideoClipTrack"
                {
                    let vt = self.parse_video_track(
                        track_node,
                        t_idx,
                        seq_fps,
                        &mut seq_item_ids,
                    );
                    video_tracks.push(vt);
                }
            }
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

        // Parse Audio Tracks
        let mut audio_tracks: Vec<AudioTrackIr> = Vec::new();
        if let Some(ag) = a_group {
            let mut track_refs = Vec::new();
            ag.collect_descendants("Track", &mut track_refs);
            for (t_idx, tr) in track_refs.into_iter().enumerate() {
                if let Some(track_node) = self.graph.resolve_ref(tr)
                    && track_node.tag == "AudioClipTrack"
                {
                    let at = self.parse_audio_track(
                        track_node,
                        t_idx,
                        seq_fps,
                        &mut seq_item_ids,
                    );
                    audio_tracks.push(at);
                }
            }
        }

        // Parse Captions from DataTrackGroup if present
        let mut captions: Vec<CaptionCueIr> = Vec::new();
        if let Some(dg) = d_group {
            let mut track_refs = Vec::new();
            dg.collect_descendants("Track", &mut track_refs);
            for tr in track_refs {
                if let Some(track_node) = self.graph.resolve_ref(tr)
                    && track_node.tag == "CaptionDataClipTrack"
                {
                    self.parse_caption_track(track_node, &mut captions);
                }
            }
        }

        // Collect Links belonging to items in this sequence
        let mut links: Vec<LinkGroupIr> = Vec::new();
        for group in all_links {
            let matching: Vec<String> = group
                .iter()
                .filter(|id| seq_item_ids.contains(*id))
                .map(|id| format!("pr-item-{id}"))
                .collect();
            if matching.len() >= 2 {
                links.push(LinkGroupIr {
                    clip_xml_ids: matching,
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

        Some(SequenceIr {
            id: seq_uid,
            name: seq_name,
            frame_rate: seq_fps,
            width,
            height,
            duration_frames: max_end.max(1),
            start_timecode_frames,
            drop_frame,
            audio_sample_rate,
            video_tracks,
            audio_tracks,
            captions,
            links,
            markers,
        })
    }

    fn parse_video_track(
        &mut self,
        track_node: &PrNode,
        track_index: usize,
        seq_fps: FrameRate,
        seq_item_ids: &mut HashSet<String>,
    ) -> VideoTrackIr {
        let locked = track_node
            .descendant_text("IsLocked")
            .map(|s| s.eq_ignore_ascii_case("true"))
            .unwrap_or(false);
        let muted = track_node
            .descendant_text("IsMuted")
            .map(|s| s.eq_ignore_ascii_case("true"))
            .unwrap_or(false);

        let mut clips: Vec<VideoClipItemIr> = Vec::new();
        if let Some(clip_items_node) = track_node.find_descendant("ClipItems") {
            let mut ti_refs = Vec::new();
            clip_items_node.collect_descendants("TrackItem", &mut ti_refs);
            for tr in ti_refs {
                let Some(item_id) = tr.attr("ObjectRef") else {
                    continue;
                };
                let Some(vti) = self.graph.get_id(item_id) else {
                    continue;
                };
                if vti.tag != "VideoClipTrackItem" {
                    continue;
                }
                if let Some(clip) = self.parse_video_clip_item(vti, item_id, seq_fps) {
                    seq_item_ids.insert(item_id.to_string());
                    clips.push(clip);
                }
            }
        }
        clips.sort_by_key(|c| c.start_frame);

        let mut transitions: Vec<TransitionIr> = Vec::new();
        if let Some(trans_items_node) = track_node.find_descendant("TransitionItems") {
            let mut tr_refs = Vec::new();
            trans_items_node.collect_descendants("TrackItem", &mut tr_refs);
            for tr in tr_refs {
                let Some(item_id) = tr.attr("ObjectRef") else {
                    continue;
                };
                let Some(vtr) = self.graph.get_id(item_id) else {
                    continue;
                };
                if vtr.tag != "VideoTransitionTrackItem" {
                    continue;
                }
                if let Some(mut trans) = self.parse_transition_item(vtr, seq_fps, true) {
                    let tidx = transitions.len();
                    for c in &mut clips {
                        if (c.end_frame - trans.cut_frame).abs() <= 1
                            && c.tail_transition_idx.is_none()
                        {
                            c.tail_transition_idx = Some(tidx);
                            trans.has_outgoing_clip = true;
                        }
                        if (c.start_frame - trans.cut_frame).abs() <= 1
                            && c.head_transition_idx.is_none()
                        {
                            c.head_transition_idx = Some(tidx);
                            trans.has_incoming_clip = true;
                        }
                    }
                    transitions.push(trans);
                }
            }
        }

        VideoTrackIr {
            index: track_index,
            enabled: !muted,
            locked,
            clips,
            transitions,
        }
    }

    fn parse_video_clip_item(
        &mut self,
        vti: &PrNode,
        item_id: &str,
        seq_fps: FrameRate,
    ) -> Option<VideoClipItemIr> {
        let start_ticks = vti
            .descendant_text("Start")
            .and_then(|s| s.parse::<i64>().ok())
            .unwrap_or(0);
        let end_ticks = vti
            .descendant_text("End")
            .and_then(|s| s.parse::<i64>().ok())
            .unwrap_or(start_ticks);
        if end_ticks <= start_ticks {
            return None;
        }
        let start_frame = seq_fps.ticks_to_frames(start_ticks).max(0);
        let end_frame = seq_fps.ticks_to_frames(end_ticks).max(start_frame + 1);
        let disabled = vti
            .descendant_text("Disabled")
            .map(|s| s.eq_ignore_ascii_case("true"))
            .unwrap_or(false);

        let subclip = vti
            .find_descendant("SubClip")
            .and_then(|r| self.graph.resolve_ref(r))?;
        let clip_node = subclip
            .child("Clip")
            .and_then(|r| self.graph.resolve_ref(r))?;

        let subclip_name = subclip.text_of("Name").unwrap_or("").to_string();

        let src_node = clip_node
            .find_descendant("Source")
            .and_then(|r| self.graph.resolve_ref(r));

        let mut media_id = String::new();
        let mut nested_sequence_id = None;
        let mut is_adjustment_layer = clip_node
            .descendant_text("IsAdjustmentLayer")
            .map(|s| s.eq_ignore_ascii_case("true"))
            .unwrap_or(false);

        if let Some(src) = src_node {
            if src.tag == "VideoSequenceSource" || src.tag == "SequenceSource" {
                if let Some(s_uid) = src
                    .find_descendant("Sequence")
                    .and_then(|s| s.attr("ObjectURef"))
                {
                    nested_sequence_id = Some(s_uid.to_string());
                }
            } else if let Some(m_uid) = src.find_descendant("Media").and_then(|m| m.attr("ObjectURef")) {
                if self.media_by_uid.contains_key(m_uid) {
                    media_id = m_uid.to_string();
                } else {
                    let syn = self.synthetic_uids.get(m_uid).cloned()?;
                    match syn {
                        SyntheticKind::AdjustmentLayer => {
                            is_adjustment_layer = true;
                        }
                        SyntheticKind::Other(label) => {
                            self.warn_once(
                                &format!("syn:{label}"),
                                "SYNTHETIC_MEDIA_SKIPPED",
                                format!(
                                    "Premiere synthetic item '{label}' (generator/graphic) cannot be transferred to FCP 7 XML and was skipped."
                                ),
                            );
                            return None;
                        }
                    }
                }
            }
        } else if !is_adjustment_layer {
            return None;
        }

        let clip_fps = clip_node
            .descendant_text("FrameRate")
            .and_then(|s| s.parse::<i64>().ok())
            .map(FrameRate::from_ticks)
            .or_else(|| self.media_by_uid.get(&media_id).map(|m| m.frame_rate))
            .unwrap_or(seq_fps);

        let in_ticks = clip_node
            .descendant_text("InPoint")
            .and_then(|s| s.parse::<i64>().ok())
            .unwrap_or(0);
        let out_ticks = clip_node
            .descendant_text("OutPoint")
            .and_then(|s| s.parse::<i64>().ok())
            .unwrap_or(in_ticks + (end_ticks - start_ticks));

        let in_frame = clip_fps.ticks_to_frames(in_ticks).max(0);
        let out_frame = clip_fps.ticks_to_frames(out_ticks).max(in_frame + 1);

        let speed = clip_node
            .descendant_text("PlaybackSpeed")
            .and_then(|s| s.parse::<f64>().ok())
            .filter(|&v| v > 1e-4)
            .unwrap_or(1.0);
        let reverse = clip_node
            .descendant_text("Reverse")
            .map(|s| s.eq_ignore_ascii_case("true"))
            .unwrap_or(false);

        let label_color_index = clip_node
            .descendant_text("asl.clip.label.name")
            .and_then(|s| s.strip_prefix("BE.Prefs.LabelColors."))
            .and_then(|n| n.parse::<u8>().ok());

        let time_remap_keyframes = self.extract_time_remap(clip_node);
        let markers = self.extract_markers(clip_node, clip_fps);

        let mut motion = VideoMotionIr::default();
        let mut crop = VideoCropIr::default();
        let mut blend_mode: Option<String> = None;
        let mut flip_horizontal = false;
        let mut flip_vertical = false;
        let mut opacity = 100.0;
        let mut opacity_keyframes = Vec::new();

        if let Some(comp_ref) = vti
            .find_descendant("ComponentOwner")
            .and_then(|co| co.child("Components"))
            && let Some(chain) = self.graph.resolve_ref(comp_ref)
        {
            self.extract_video_chain(
                chain,
                clip_fps,
                &mut motion,
                &mut crop,
                &mut blend_mode,
                &mut flip_horizontal,
                &mut flip_vertical,
                &mut opacity,
                &mut opacity_keyframes,
            );
        }

        let name = if !subclip_name.is_empty() {
            subclip_name
        } else if is_adjustment_layer {
            "Adjustment Layer".to_string()
        } else if let Some(m) = self.media_by_uid.get(&media_id) {
            m.name.clone()
        } else {
            "Clip".to_string()
        };

        Some(VideoClipItemIr {
            xml_id: format!("pr-item-{item_id}"),
            name,
            media_id,
            nested_sequence_id,
            is_adjustment_layer,
            frame_rate: clip_fps,
            start_frame,
            end_frame,
            in_frame,
            out_frame,
            enabled: !disabled,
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
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn extract_video_chain(
        &mut self,
        chain: &PrNode,
        clip_fps: FrameRate,
        motion: &mut VideoMotionIr,
        crop: &mut VideoCropIr,
        blend_mode: &mut Option<String>,
        flip_horizontal: &mut bool,
        flip_vertical: &mut bool,
        opacity: &mut f64,
        opacity_keyframes: &mut Vec<ScalarKeyframe>,
    ) {
        let mut comp_refs = Vec::new();
        chain.collect_descendants("Component", &mut comp_refs);
        for cr in comp_refs {
            let Some(comp) = self.graph.resolve_ref(cr) else {
                continue;
            };
            if comp.tag != "VideoFilterComponent" {
                continue;
            }
            let bypass = comp
                .descendant_text("Bypass")
                .map(|s| s.eq_ignore_ascii_case("true"))
                .unwrap_or(false);
            if bypass {
                continue;
            }
            let match_name = comp.text_of("MatchName").unwrap_or("");
            let display_name = comp
                .descendant_text("DisplayName")
                .unwrap_or(match_name);

            let mut param_refs = Vec::new();
            comp.collect_descendants("Param", &mut param_refs);

            match match_name {
                "AE.ADBE Motion" => {
                    for pr in param_refs {
                        let Some(pnode) = self.graph.resolve_ref(pr) else {
                            continue;
                        };
                        let pname = pnode.descendant_text("Name").unwrap_or("");
                        match pname {
                            "Position" => {
                                let kfs = parse_point_keyframes(pnode, clip_fps);
                                if !kfs.is_empty() {
                                    motion.center_x = kfs[0].x;
                                    motion.center_y = kfs[0].y;
                                    motion.center_keyframes = kfs;
                                } else if let Some((x, y)) = parse_start_point(pnode) {
                                    motion.center_x = x - 0.5;
                                    motion.center_y = y - 0.5;
                                }
                            }
                            "Scale" => {
                                let kfs = parse_scalar_keyframes(pnode, clip_fps);
                                if !kfs.is_empty() {
                                    motion.scale = kfs[0].value;
                                    motion.scale_keyframes = kfs;
                                } else if let Some(v) = parse_start_scalar(pnode) {
                                    motion.scale = v;
                                }
                            }
                            "Rotation" => {
                                let kfs = parse_scalar_keyframes(pnode, clip_fps);
                                if !kfs.is_empty() {
                                    motion.rotation = kfs[0].value;
                                    motion.rotation_keyframes = kfs;
                                } else if let Some(v) = parse_start_scalar(pnode) {
                                    motion.rotation = v;
                                }
                            }
                            "Anchor Point" => {
                                let kfs = parse_point_keyframes(pnode, clip_fps);
                                if !kfs.is_empty() {
                                    motion.anchor_x = kfs[0].x;
                                    motion.anchor_y = kfs[0].y;
                                    motion.anchor_keyframes = kfs;
                                } else if let Some((x, y)) = parse_start_point(pnode) {
                                    motion.anchor_x = x - 0.5;
                                    motion.anchor_y = y - 0.5;
                                }
                            }
                            _ => {}
                        }
                    }
                }
                "AE.ADBE Opacity" => {
                    for pr in param_refs {
                        let Some(pnode) = self.graph.resolve_ref(pr) else {
                            continue;
                        };
                        let pname = pnode.descendant_text("Name").unwrap_or("");
                        match pname {
                            "Opacity" => {
                                let kfs = parse_scalar_keyframes(pnode, clip_fps);
                                if !kfs.is_empty() {
                                    *opacity = kfs[0].value;
                                    *opacity_keyframes = kfs;
                                } else if let Some(v) = parse_start_scalar(pnode) {
                                    *opacity = v;
                                }
                            }
                            "Blend Mode" => {
                                if let Some(bm_id) = pnode
                                    .descendant_text("CurrentValue")
                                    .and_then(|s| s.parse::<u32>().ok())
                                    .or_else(|| {
                                        parse_start_scalar(pnode).map(|v| v.round() as u32)
                                    })
                                    && let Some(mode_name) = premiere_blend_mode_name(bm_id)
                                {
                                    *blend_mode = Some(mode_name.to_string());
                                }
                            }
                            _ => {}
                        }
                    }
                }
                "AE.ADBE AECrop" => {
                    for pr in param_refs {
                        let Some(pnode) = self.graph.resolve_ref(pr) else {
                            continue;
                        };
                        let pname = pnode.descendant_text("Name").unwrap_or("");
                        let val = parse_start_scalar(pnode).unwrap_or(0.0);
                        match pname {
                            "Left" => crop.left = val,
                            "Top" => crop.top = val,
                            "Right" => crop.right = val,
                            "Bottom" => crop.bottom = val,
                            _ => {}
                        }
                    }
                }
                "AE.ADBE Horizontal Flip" => *flip_horizontal = true,
                "AE.ADBE Vertical Flip" => *flip_vertical = true,
                "" | "AE.ADBE Time Remapping" => {}
                other => {
                    let label = if display_name.is_empty() {
                        other
                    } else {
                        display_name
                    };
                    self.warn_once(
                        &format!("vfx:{other}"),
                        "UNSUPPORTED_PREMIERE_EFFECT",
                        format!(
                            "Premiere video effect '{label}' ({other}) is not supported in FCP 7 XML and was skipped."
                        ),
                    );
                }
            }
        }
    }

    fn parse_audio_track(
        &mut self,
        track_node: &PrNode,
        track_index: usize,
        seq_fps: FrameRate,
        seq_item_ids: &mut HashSet<String>,
    ) -> AudioTrackIr {
        let locked = track_node
            .descendant_text("IsLocked")
            .map(|s| s.eq_ignore_ascii_case("true"))
            .unwrap_or(false);
        let muted = track_node
            .descendant_text("IsMuted")
            .map(|s| s.eq_ignore_ascii_case("true"))
            .unwrap_or(false);

        let mut clips: Vec<AudioClipItemIr> = Vec::new();
        if let Some(clip_items_node) = track_node.find_descendant("ClipItems") {
            let mut ti_refs = Vec::new();
            clip_items_node.collect_descendants("TrackItem", &mut ti_refs);
            for tr in ti_refs {
                let Some(item_id) = tr.attr("ObjectRef") else {
                    continue;
                };
                let Some(ati) = self.graph.get_id(item_id) else {
                    continue;
                };
                if ati.tag != "AudioClipTrackItem" {
                    continue;
                }
                if let Some(clip) = self.parse_audio_clip_item(ati, item_id, seq_fps) {
                    seq_item_ids.insert(item_id.to_string());
                    clips.push(clip);
                }
            }
        }
        clips.sort_by_key(|c| c.start_frame);

        let mut transitions: Vec<TransitionIr> = Vec::new();
        if let Some(trans_items_node) = track_node.find_descendant("TransitionItems") {
            let mut tr_refs = Vec::new();
            trans_items_node.collect_descendants("TrackItem", &mut tr_refs);
            for tr in tr_refs {
                let Some(item_id) = tr.attr("ObjectRef") else {
                    continue;
                };
                let Some(atr) = self.graph.get_id(item_id) else {
                    continue;
                };
                if atr.tag != "AudioTransitionTrackItem" {
                    continue;
                }
                if let Some(mut trans) = self.parse_transition_item(atr, seq_fps, false) {
                    let tidx = transitions.len();
                    for c in &mut clips {
                        if (c.end_frame - trans.cut_frame).abs() <= 1
                            && c.tail_transition_idx.is_none()
                        {
                            c.tail_transition_idx = Some(tidx);
                            trans.has_outgoing_clip = true;
                        }
                        if (c.start_frame - trans.cut_frame).abs() <= 1
                            && c.head_transition_idx.is_none()
                        {
                            c.head_transition_idx = Some(tidx);
                            trans.has_incoming_clip = true;
                        }
                    }
                    transitions.push(trans);
                }
            }
        }

        AudioTrackIr {
            index: track_index,
            enabled: !muted,
            locked,
            clips,
            transitions,
        }
    }

    fn parse_audio_clip_item(
        &mut self,
        ati: &PrNode,
        item_id: &str,
        seq_fps: FrameRate,
    ) -> Option<AudioClipItemIr> {
        let start_ticks = ati
            .descendant_text("Start")
            .and_then(|s| s.parse::<i64>().ok())
            .unwrap_or(0);
        let end_ticks = ati
            .descendant_text("End")
            .and_then(|s| s.parse::<i64>().ok())
            .unwrap_or(start_ticks);
        if end_ticks <= start_ticks {
            return None;
        }
        let start_frame = seq_fps.ticks_to_frames(start_ticks).max(0);
        let end_frame = seq_fps.ticks_to_frames(end_ticks).max(start_frame + 1);
        let disabled = ati
            .descendant_text("Disabled")
            .map(|s| s.eq_ignore_ascii_case("true"))
            .unwrap_or(false);

        let subclip = ati
            .find_descendant("SubClip")
            .and_then(|r| self.graph.resolve_ref(r))?;
        let clip_node = subclip
            .child("Clip")
            .and_then(|r| self.graph.resolve_ref(r))?;
        let subclip_name = subclip.text_of("Name").unwrap_or("").to_string();

        let src_node = clip_node
            .find_descendant("Source")
            .and_then(|r| self.graph.resolve_ref(r))?;

        let mut media_id = String::new();
        let mut nested_sequence_id = None;
        if src_node.tag == "AudioSequenceSource" || src_node.tag == "SequenceSource" {
            if let Some(s_uid) = src_node
                .find_descendant("Sequence")
                .and_then(|s| s.attr("ObjectURef"))
            {
                nested_sequence_id = Some(s_uid.to_string());
            }
        } else {
            let m_uid = src_node
                .find_descendant("Media")
                .and_then(|m| m.attr("ObjectURef"))?;
            if self.media_by_uid.contains_key(m_uid) {
                media_id = m_uid.to_string();
            } else {
                return None;
            }
        }

        // Audio clip timebase in FCP 7 XML uses video frame rate (not 48kHz sample ticks)
        let clip_fps = self
            .media_by_uid
            .get(&media_id)
            .filter(|m| m.has_video)
            .map(|m| m.frame_rate)
            .unwrap_or(seq_fps);

        let in_ticks = clip_node
            .descendant_text("InPoint")
            .and_then(|s| s.parse::<i64>().ok())
            .unwrap_or(0);
        let out_ticks = clip_node
            .descendant_text("OutPoint")
            .and_then(|s| s.parse::<i64>().ok())
            .unwrap_or(in_ticks + (end_ticks - start_ticks));

        let in_frame = clip_fps.ticks_to_frames(in_ticks).max(0);
        let out_frame = clip_fps.ticks_to_frames(out_ticks).max(in_frame + 1);

        let speed = clip_node
            .descendant_text("PlaybackSpeed")
            .and_then(|s| s.parse::<f64>().ok())
            .filter(|&v| v > 1e-4)
            .unwrap_or(1.0);
        let reverse = clip_node
            .descendant_text("Reverse")
            .map(|s| s.eq_ignore_ascii_case("true"))
            .unwrap_or(false);

        let channel_count = ati
            .descendant_text("ChannelType")
            .and_then(|s| s.parse::<u32>().ok())
            .map(|ct| if ct == 0 { 1 } else { 2 })
            .or_else(|| self.media_by_uid.get(&media_id).map(|m| m.audio_channels.clamp(1, 2)))
            .unwrap_or(2);

        let mut level = 1.0;
        let mut level_keyframes = Vec::new();
        if let Some(comp_ref) = ati
            .find_descendant("ComponentOwner")
            .and_then(|co| co.child("Components"))
            && let Some(chain) = self.graph.resolve_ref(comp_ref)
        {
            self.extract_audio_chain(chain, clip_fps, &mut level, &mut level_keyframes);
        }

        let markers = self.extract_markers(clip_node, clip_fps);

        let name = if !subclip_name.is_empty() {
            subclip_name
        } else if let Some(m) = self.media_by_uid.get(&media_id) {
            m.name.clone()
        } else {
            "Audio".to_string()
        };

        Some(AudioClipItemIr {
            xml_id: format!("pr-item-{item_id}"),
            name,
            media_id,
            nested_sequence_id,
            frame_rate: clip_fps,
            start_frame,
            end_frame,
            in_frame,
            out_frame,
            enabled: !disabled,
            source_channel_index: 1,
            channel_count,
            level,
            level_keyframes,
            pan: 0.0,
            speed,
            reverse,
            markers,
            head_transition_idx: None,
            tail_transition_idx: None,
        })
    }

    fn extract_audio_chain(
        &mut self,
        chain: &PrNode,
        clip_fps: FrameRate,
        level: &mut f64,
        level_keyframes: &mut Vec<ScalarKeyframe>,
    ) {
        let mut comp_refs = Vec::new();
        chain.collect_descendants("Component", &mut comp_refs);
        for cr in comp_refs {
            let Some(comp) = self.graph.resolve_ref(cr) else {
                continue;
            };
            if comp.tag != "AudioFilterComponent" {
                continue;
            }
            let bypass = comp
                .descendant_text("Bypass")
                .map(|s| s.eq_ignore_ascii_case("true"))
                .unwrap_or(false);
            if bypass {
                continue;
            }
            let intrinsic = comp
                .descendant_text("Intrinsic")
                .map(|s| s.eq_ignore_ascii_case("true"))
                .unwrap_or(false);
            let match_name = comp
                .text_of("FilterMatchName")
                .or_else(|| comp.text_of("MatchName"))
                .unwrap_or("");

            if intrinsic || match_name.to_ascii_lowercase().contains("volume") {
                let mut param_refs = Vec::new();
                comp.collect_descendants("Param", &mut param_refs);
                for pr in param_refs {
                    let Some(pnode) = self.graph.resolve_ref(pr) else {
                        continue;
                    };
                    let pname = pnode.descendant_text("Name").unwrap_or("");
                    if pname.eq_ignore_ascii_case("Level") || pname.eq_ignore_ascii_case("Volume") {
                        let kfs = parse_scalar_keyframes(pnode, clip_fps);
                        if !kfs.is_empty() {
                            let converted: Vec<ScalarKeyframe> = kfs
                                .into_iter()
                                .map(|mut k| {
                                    k.value = (k.value / PREMIERE_UNITY_AUDIO_GAIN).max(0.0);
                                    k
                                })
                                .collect();
                            *level = converted[0].value;
                            *level_keyframes = converted;
                        } else if let Some(v) = parse_start_scalar(pnode) {
                            *level = (v / PREMIERE_UNITY_AUDIO_GAIN).max(0.0);
                        }
                    }
                }
            } else if !match_name.is_empty() {
                let dn = comp.descendant_text("DisplayName").unwrap_or(match_name);
                self.warn_once(
                    &format!("afx:{match_name}"),
                    "UNSUPPORTED_PREMIERE_AUDIO_EFFECT",
                    format!(
                        "Premiere audio effect '{dn}' ({match_name}) is not supported in FCP 7 XML and was skipped."
                    ),
                );
            }
        }
    }

    fn parse_transition_item(
        &mut self,
        node: &PrNode,
        seq_fps: FrameRate,
        is_video: bool,
    ) -> Option<TransitionIr> {
        let start_ticks = node
            .descendant_text("Start")
            .and_then(|s| s.parse::<i64>().ok())
            .unwrap_or(0);
        let end_ticks = node
            .descendant_text("End")
            .and_then(|s| s.parse::<i64>().ok())
            .unwrap_or(start_ticks);
        if end_ticks <= start_ticks {
            return None;
        }
        let align_ticks = node
            .descendant_text("Alignment")
            .and_then(|s| s.parse::<i64>().ok())
            .unwrap_or((end_ticks - start_ticks) / 2);
        let cut_ticks = (start_ticks + align_ticks).clamp(start_ticks, end_ticks);

        let start_frame = seq_fps.ticks_to_frames(start_ticks).max(0);
        let end_frame = seq_fps.ticks_to_frames(end_ticks).max(start_frame + 1);
        let cut_frame = seq_fps
            .ticks_to_frames(cut_ticks)
            .clamp(start_frame, end_frame);

        let eff_node = node
            .find_descendant("Effect")
            .and_then(|r| self.graph.resolve_ref(r));
        let match_name = eff_node
            .and_then(|e| e.descendant_text("MatchName"))
            .or_else(|| node.descendant_text("MatchName"))
            .unwrap_or(if is_video {
                "AE.ADBE Cross Dissolve"
            } else {
                "Constant Power"
            });
        let display_name = eff_node
            .and_then(|e| e.descendant_text("DisplayName"))
            .or_else(|| node.descendant_text("DisplayName"))
            .unwrap_or(match_name);

        if is_video {
            let mn_low = match_name.trim().to_ascii_lowercase();
            let is_std_dissolve = matches!(
                mn_low.as_str(),
                "ae.adbe cross dissolve" | "cross dissolve" | "ae.ae_impact_dissolve"
            );
            if !is_std_dissolve {
                self.warn_once(
                    &format!("pr-vtr:{match_name}"),
                    "TRANSITION_FALLBACK",
                    format!(
                        "Premiere video transition '{display_name}' ({match_name}) was mapped to Cross Dissolve."
                    ),
                );
            }
            Some(TransitionIr {
                name: "Cross Dissolve".to_string(),
                effect_id: "Cross Dissolve".to_string(),
                start_frame,
                end_frame,
                cut_frame,
                has_outgoing_clip: false,
                has_incoming_clip: false,
            })
        } else {
            let mn_low = match_name.trim().to_ascii_lowercase();
            let (name, effect_id) = if mn_low.contains("constant gain") {
                ("Cross Fade (0dB)", "KGAudioTransCrossFade0dB")
            } else if mn_low.contains("exponential") {
                ("Cross Fade (+3dB)", "KGAudioTransCrossFade3dB")
            } else {
                if !mn_low.contains("constant power") {
                    self.warn_once(
                        &format!("pr-atr:{match_name}"),
                        "AUDIO_TRANSITION_FALLBACK",
                        format!(
                            "Premiere audio transition '{display_name}' ({match_name}) was mapped to Constant Power crossfade."
                        ),
                    );
                }
                ("Cross Fade (+3dB)", "KGAudioTransCrossFade3dB")
            };
            Some(TransitionIr {
                name: name.to_string(),
                effect_id: effect_id.to_string(),
                start_frame,
                end_frame,
                cut_frame,
                has_outgoing_clip: false,
                has_incoming_clip: false,
            })
        }
    }

    fn extract_time_remap(&self, clip_node: &PrNode) -> Vec<TimeRemapKeyframe> {
        let Some(tr_ref) = clip_node.find_descendant("TimeRemapping") else {
            return Vec::new();
        };
        let Some(tr_node) = self.graph.resolve_ref(tr_ref) else {
            return Vec::new();
        };
        let Some(kf_ref) = tr_node.find_descendant("Keyframes") else {
            return Vec::new();
        };
        let Some(param_node) = self.graph.resolve_ref(kf_ref) else {
            return Vec::new();
        };
        let Some(raw) = param_node.descendant_text("Keyframes") else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for entry in raw.split(';') {
            let parts: Vec<&str> = entry.trim().split(',').collect();
            if parts.len() >= 2
                && let (Ok(ticks), Ok(secs)) = (parts[0].parse::<i64>(), parts[1].parse::<f64>())
            {
                out.push(TimeRemapKeyframe {
                    clip_ticks: ticks,
                    source_secs: secs,
                });
            }
        }
        out
    }

    fn extract_markers(&self, owner: &PrNode, fps: FrameRate) -> Vec<MarkerIr> {
        let Some(m_ref) = owner
            .find_descendant("MarkerOwner")
            .and_then(|mo| mo.child("Markers"))
        else {
            return Vec::new();
        };
        let Some(m_list) = self.graph.resolve_ref(m_ref) else {
            return Vec::new();
        };
        let mut refs = Vec::new();
        m_list.collect_descendants("Marker", &mut refs);
        let mut out = Vec::new();
        for r in refs {
            let Some(mnode) = self.graph.resolve_ref(r) else {
                continue;
            };
            let Some(dva_raw) = mnode.descendant_text("DVAMarker") else {
                continue;
            };
            if let Ok(val) = serde_json::from_str::<serde_json::Value>(dva_raw)
                && let Some(dm) = val.get("DVAMarker")
            {
                let start_ticks = dm
                    .get("mStartTime")
                    .and_then(|st| st.get("ticks"))
                    .and_then(|t| t.as_i64())
                    .unwrap_or(0);
                let dur_ticks = dm
                    .get("mDuration")
                    .and_then(|d| d.get("ticks"))
                    .and_then(|t| t.as_i64())
                    .unwrap_or(0);
                let in_frame = fps.ticks_to_frames(start_ticks).max(0);
                let out_frame = if dur_ticks > 0 {
                    Some(fps.ticks_to_frames(start_ticks + dur_ticks).max(in_frame + 1))
                } else {
                    None
                };
                let name = dm
                    .get("mName")
                    .and_then(|s| s.as_str())
                    .unwrap_or("Marker")
                    .to_string();
                let comment = dm
                    .get("mComment")
                    .and_then(|s| s.as_str())
                    .unwrap_or("")
                    .to_string();
                out.push(MarkerIr {
                    name,
                    comment,
                    in_frame,
                    out_frame,
                });
            }
        }
        out
    }

    fn parse_caption_track(&mut self, track_node: &PrNode, out: &mut Vec<CaptionCueIr>) {
        let mut ti_refs = Vec::new();
        if let Some(ci) = track_node.find_descendant("ClipItems") {
            ci.collect_descendants("TrackItem", &mut ti_refs);
        }
        let mut decoded_any = false;
        let mut raw_count = 0usize;
        for tr in ti_refs {
            let Some(item_id) = tr.attr("ObjectRef") else {
                continue;
            };
            let Some(cti) = self.graph.get_id(item_id) else {
                continue;
            };
            if cti.tag != "CaptionDataClipTrackItem" {
                continue;
            }
            raw_count += 1;
            let start_ticks = cti
                .descendant_text("Start")
                .and_then(|s| s.parse::<i64>().ok())
                .unwrap_or(0);
            let end_ticks = cti
                .descendant_text("End")
                .and_then(|s| s.parse::<i64>().ok())
                .unwrap_or(start_ticks);
            if end_ticks <= start_ticks {
                continue;
            }
            let start_secs = (start_ticks as f64) / (TICKS_PER_SECOND as f64);
            let end_secs = (end_ticks as f64) / (TICKS_PER_SECOND as f64);

            // Premiere keeps the text in separate `Block` objects referenced from the clip item
            let mut block_refs = Vec::new();
            cti.collect_descendants("BlockVectorItem", &mut block_refs);
            let text = block_refs
                .into_iter()
                .filter_map(|r| self.graph.resolve_ref(r))
                .chain(std::iter::once(cti))
                .filter_map(|n| n.descendant_text("FormattedTextData"))
                .filter_map(decode_premiere_formatted_text)
                .collect::<Vec<_>>()
                .join("\n");
            if !text.is_empty() {
                decoded_any = true;
                out.push(CaptionCueIr {
                    start_secs,
                    end_secs,
                    text,
                });
            }
        }
        if raw_count > 0 && !decoded_any {
            self.warn_once(
                "captions-undecoded",
                "PREMIERE_CAPTIONS_UNSUPPORTED",
                "Premiere Captions track was detected, but its caption text payload could not be decoded into .srt.".to_string(),
            );
        }
    }
}

/// Parses a Premiere Pro `.prproj` (GZip-compressed or raw XML bytes) into a canonical `ProjectIr`.
pub fn parse_prproj_bytes(
    raw: &[u8],
    fallback_name: &str,
    mappings: &[PathMapping],
) -> Result<ProjectIr> {
    let xml = if raw.len() >= 2 && raw[0] == 0x1f && raw[1] == 0x8b {
        let mut decoder = GzDecoder::new(raw);
        let mut s = String::new();
        decoder.read_to_string(&mut s)?;
        s
    } else {
        String::from_utf8(raw.to_vec())
            .map_err(|e| Error::InvalidInput(format!("Invalid UTF-8 in .prproj XML: {e}")))?
    };

    let graph = PrGraph::parse(&xml)?;
    let mut ctx = ParserCtx {
        graph: &graph,
        mappings,
        media_by_uid: HashMap::new(),
        media_order: Vec::new(),
        synthetic_uids: HashMap::new(),
        warnings: Vec::new(),
        warned_keys: HashSet::new(),
    };

    ctx.extract_media();
    let bins = ctx.extract_bins();
    let sequences = ctx.extract_sequences();

    let project_name = if !fallback_name.trim().is_empty() {
        fallback_name.to_string()
    } else if let Some(first) = sequences.first() {
        first.name.clone()
    } else {
        "Premiere Project".to_string()
    };

    let media: Vec<MediaAsset> = ctx
        .media_order
        .into_iter()
        .filter_map(|uid| ctx.media_by_uid.remove(&uid))
        .collect();

    Ok(ProjectIr {
        name: project_name,
        media,
        bins,
        sequences,
        warnings: ctx.warnings,
    })
}

fn parse_frame_rect(raw: &str) -> Option<(u32, u32)> {
    let parts: Vec<i64> = raw
        .split(',')
        .filter_map(|p| p.trim().parse::<i64>().ok())
        .collect();
    if parts.len() == 4 {
        let w = (parts[2] - parts[0]).unsigned_abs() as u32;
        let h = (parts[3] - parts[1]).unsigned_abs() as u32;
        if w > 0 && h > 0 {
            return Some((w, h));
        }
    }
    None
}

fn parse_start_scalar(param: &PrNode) -> Option<f64> {
    let raw = param.descendant_text("StartKeyframe")?;
    let mut parts = raw.split(',');
    let _ticks = parts.next()?;
    parts.next()?.trim().parse::<f64>().ok()
}

fn parse_start_point(param: &PrNode) -> Option<(f64, f64)> {
    let raw = param.descendant_text("StartKeyframe")?;
    let mut parts = raw.split(',');
    let _ticks = parts.next()?;
    let pt = parts.next()?.trim();
    let (x, y) = pt.split_once(':')?;
    Some((x.trim().parse::<f64>().ok()?, y.trim().parse::<f64>().ok()?))
}

fn parse_scalar_keyframes(param: &PrNode, clip_fps: FrameRate) -> Vec<ScalarKeyframe> {
    let Some(raw) = param.descendant_text("Keyframes") else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in raw.split(';') {
        let parts: Vec<&str> = entry.trim().split(',').collect();
        if parts.len() >= 2
            && let (Ok(ticks), Ok(value)) = (parts[0].parse::<i64>(), parts[1].parse::<f64>())
        {
            let ease = parts
                .get(2)
                .and_then(|s| s.parse::<u32>().ok())
                .map(|m| m == 5)
                .unwrap_or(false);
            out.push(ScalarKeyframe {
                frame: clip_fps.ticks_to_frames(ticks),
                value,
                ease,
            });
        }
    }
    out
}

fn parse_point_keyframes(param: &PrNode, clip_fps: FrameRate) -> Vec<PointKeyframe> {
    let Some(raw) = param.descendant_text("Keyframes") else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in raw.split(';') {
        let parts: Vec<&str> = entry.trim().split(',').collect();
        if parts.len() >= 2
            && let Ok(ticks) = parts[0].parse::<i64>()
            && let Some((xs, ys)) = parts[1].split_once(':')
            && let (Ok(x), Ok(y)) = (xs.trim().parse::<f64>(), ys.trim().parse::<f64>())
        {
            let ease = parts
                .get(2)
                .and_then(|s| s.parse::<u32>().ok())
                .map(|m| m == 5)
                .unwrap_or(false);
            out.push(PointKeyframe {
                frame: clip_fps.ticks_to_frames(ticks),
                x: x - 0.5,
                y: y - 0.5,
                ease,
            });
        }
    }
    out
}

fn premiere_blend_mode_name(id: u32) -> Option<&'static str> {
    match id {
        0 => None, // Normal
        1 => Some("dissolve"),
        2 => Some("darken"),
        3 => Some("multiply"),
        4 => Some("color burn"),
        5 => Some("linear burn"),
        6 => Some("darker color"),
        7 => Some("lighten"),
        8 | 22 => Some("screen"),
        9 => Some("color dodge"),
        10 => Some("add"),
        11 => Some("lighter color"),
        12 | 23 => Some("overlay"),
        13 => Some("soft light"),
        14 => Some("hard light"),
        15 => Some("vivid light"),
        16 => Some("linear light"),
        17 => Some("pin light"),
        18 => Some("hard mix"),
        19 => Some("difference"),
        20 => Some("exclusion"),
        21 => Some("subtract"),
        24 => Some("hue"),
        25 => Some("saturation"),
        26 => Some("color"),
        27 => Some("luminosity"),
        _ => None,
    }
}

/// Decodes UTF-8 caption text from Premiere Pro's base64 `FormattedTextData` binary blob.
/// Supports the standard UTF-16LE / UTF-8 text blocks emitted by Premiere 2024–2027 and XML2Pr.
fn decode_premiere_formatted_text(b64: &str) -> Option<String> {
    let bytes = decode_base64(b64)?;
    // XML2Pr / Premiere FormattedTextData stores a 4-byte little-endian byte length followed by
    // UTF-8 or UTF-16LE text right after the `str ` / `mTxt` marker or inside the 16-byte header.
    // 1. Check XML2Pr/Premiere UTF-8 marker: `"Text"` or UTF-16LE `\0` runs after `0x00,0x00,0x00`
    if let Some(pos) = bytes.windows(4).position(|w| w == b"mTxt") {
        // After "mTxt" (4) + 4-byte len (u32 LE) -> UTF-8 string
        if pos + 8 <= bytes.len() {
            let len = u32::from_le_bytes([
                bytes[pos + 4],
                bytes[pos + 5],
                bytes[pos + 6],
                bytes[pos + 7],
            ]) as usize;
            if len > 0
                && len < 16_384
                && pos + 8 + len <= bytes.len()
                && let Ok(s) = std::str::from_utf8(&bytes[pos + 8..pos + 8 + len])
            {
                let trimmed = s.trim_matches('\0').trim();
                if !trimmed.is_empty() {
                    return Some(trimmed.to_string());
                }
            }
        }
    }
    // 2. Premiere Pro 2027 layout (see `encode_caption_block_b64`): the text is the last field,
    // a u32 LE byte length, UTF-8 bytes, then 1-4 zero bytes up to a 4-byte boundary.
    for pos in (0..bytes.len().saturating_sub(7)).step_by(4) {
        let len_bytes = [bytes[pos], bytes[pos + 1], bytes[pos + 2], bytes[pos + 3]];
        let len = u32::from_le_bytes(len_bytes) as usize;
        let body = &bytes[pos + 4..];
        if len > 0
            && len < body.len()
            && (len + 4) & !3 == body.len()
            && body[len..].iter().all(|&b| b == 0)
            && let Ok(s) = std::str::from_utf8(&body[..len])
            && s.chars().all(|c| !c.is_control() || matches!(c, '\n' | '\r' | '\t'))
            && !s.trim().is_empty()
        {
            return Some(s.trim().to_string());
        }
    }
    // 3. Check Premiere Pro's binary FormattedTextData structure:
    // Header (16 bytes) + uint32 LE char_count + UTF-8/UTF-16 bytes (matching prproj_writer.rs!)
    if bytes.len() >= 20 {
        let len = u32::from_le_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]) as usize;
        if len > 0
            && len < 16_384
            && 20 + len <= bytes.len()
            && let Ok(s) = std::str::from_utf8(&bytes[20..20 + len])
        {
            let trimmed = s.trim_matches('\0').trim();
            if !trimmed.is_empty()
                && trimmed.chars().all(|c| !c.is_control() || c == '\n' || c == '\r')
            {
                return Some(trimmed.to_string());
            }
        }
    }
    None
}

fn decode_base64(input: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(input.len() * 3 / 4);
    let mut buf = 0u32;
    let mut bits = 0u32;
    for b in input.bytes() {
        let val = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' | b'\n' | b'\r' | b' ' | b'\t' => continue,
            _ => return None,
        };
        buf = (buf << 6) | (val as u32);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(((buf >> bits) & 0xff) as u8);
        }
    }
    Some(out)
}
