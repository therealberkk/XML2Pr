use crate::ir::*;
use crate::path_map::encode_pathurl;
use crate::time::{FrameRate, TICKS_PER_SECOND};
use std::collections::{HashMap, HashSet};
use std::fmt::Write;

/// Serializes a canonical `ProjectIr` into a DaVinci Resolve-compatible Final Cut Pro 7 XML (`<xmeml version="5">`).
pub fn emit_fcp7_xml(ir: &ProjectIr) -> String {
    let media_map: HashMap<&str, &MediaAsset> =
        ir.media.iter().map(|m| (m.id.as_str(), m)).collect();
    let seq_map: HashMap<&str, &SequenceIr> =
        ir.sequences.iter().map(|s| (s.id.as_str(), s)).collect();

    // Identify which sequences are only used as nested sequences so we still include all top-level sequences cleanly
    let mut nested_ids: HashSet<&str> = HashSet::new();
    for s in &ir.sequences {
        for vt in &s.video_tracks {
            for c in &vt.clips {
                if let Some(ref nid) = c.nested_sequence_id {
                    nested_ids.insert(nid.as_str());
                }
            }
        }
        for at in &s.audio_tracks {
            for c in &at.clips {
                if let Some(ref nid) = c.nested_sequence_id {
                    nested_ids.insert(nid.as_str());
                }
            }
        }
    }

    let mut ctx = Fcp7WriteCtx {
        out: String::with_capacity(64 * 1024),
        media_map,
        seq_map,
        emitted_files: HashSet::new(),
        emitted_seqs: HashSet::new(),
    };

    ctx.out.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    ctx.out.push_str("<!DOCTYPE xmeml>\n");
    ctx.out.push_str("<xmeml version=\"5\">\n");
    ctx.out.push_str("\t<project>\n");
    let _ = writeln!(ctx.out, "\t\t<name>{}</name>", xml_escape(&ir.name));
    ctx.out.push_str("\t\t<children>\n");

    // Emit bins if present
    for bin in &ir.bins {
        ctx.write_bin(bin, 3);
    }

    // Emit top-level sequences first (skipping ones already emitted inside bins)
    for seq in &ir.sequences {
        if !nested_ids.contains(seq.id.as_str()) && !ctx.emitted_seqs.contains(seq.id.as_str()) {
            ctx.write_sequence(seq, 3);
        }
    }
    // Fallback: if all sequences referenced each other or were nested, emit any remaining
    for seq in &ir.sequences {
        if !ctx.emitted_seqs.contains(seq.id.as_str()) {
            ctx.write_sequence(seq, 3);
        }
    }

    ctx.out.push_str("\t\t</children>\n");
    ctx.out.push_str("\t</project>\n");
    ctx.out.push_str("</xmeml>\n");
    ctx.out
}

struct Fcp7WriteCtx<'a> {
    out: String,
    media_map: HashMap<&'a str, &'a MediaAsset>,
    seq_map: HashMap<&'a str, &'a SequenceIr>,
    emitted_files: HashSet<String>,
    emitted_seqs: HashSet<String>,
}

impl<'a> Fcp7WriteCtx<'a> {
    fn write_bin(&mut self, bin: &BinIr, depth: usize) {
        let ind = "\t".repeat(depth);
        let _ = writeln!(self.out, "{ind}<bin>");
        let _ = writeln!(self.out, "{ind}\t<name>{}</name>", xml_escape(&bin.name));
        let _ = writeln!(self.out, "{ind}\t<children>");
        for child in &bin.child_bins {
            self.write_bin(child, depth + 2);
        }
        for sid in &bin.sequence_ids {
            if let Some(&seq) = self.seq_map.get(sid.as_str())
                && !self.emitted_seqs.contains(seq.id.as_str())
            {
                self.write_sequence(seq, depth + 2);
            }
        }
        let _ = writeln!(self.out, "{ind}\t</children>");
        let _ = writeln!(self.out, "{ind}</bin>");
    }

    fn write_sequence(&mut self, seq: &SequenceIr, depth: usize) {
        self.emitted_seqs.insert(seq.id.clone());
        let ind = "\t".repeat(depth);
        let _ = writeln!(self.out, "{ind}<sequence id=\"{}\">", xml_escape(&seq.id));
        let _ = writeln!(self.out, "{ind}\t<name>{}</name>", xml_escape(&seq.name));
        let _ = writeln!(self.out, "{ind}\t<duration>{}</duration>", seq.duration_frames.max(1));
        self.write_rate(seq.frame_rate, depth + 1);

        // Timecode
        let df_str = if seq.drop_frame { "DF" } else { "NDF" };
        let tc_str = format_timecode(seq.start_timecode_frames, seq.frame_rate, seq.drop_frame);
        let _ = writeln!(self.out, "{ind}\t<timecode>");
        self.write_rate(seq.frame_rate, depth + 2);
        let _ = writeln!(self.out, "{ind}\t\t<string>{tc_str}</string>");
        let _ = writeln!(self.out, "{ind}\t\t<frame>{}</frame>", seq.start_timecode_frames);
        let _ = writeln!(self.out, "{ind}\t\t<displayformat>{df_str}</displayformat>");
        let _ = writeln!(self.out, "{ind}\t</timecode>");

        // Build lookup for link groups: clip_xml_id -> (mediatype, trackindex_1based, clipindex_1based)
        let mut clip_loc: HashMap<&str, (&str, usize, usize)> = HashMap::new();
        for (ti, vt) in seq.video_tracks.iter().enumerate() {
            for (ci, c) in vt.clips.iter().enumerate() {
                clip_loc.insert(c.xml_id.as_str(), ("video", ti + 1, ci + 1));
            }
        }
        for (ti, at) in seq.audio_tracks.iter().enumerate() {
            for (ci, c) in at.clips.iter().enumerate() {
                clip_loc.insert(c.xml_id.as_str(), ("audio", ti + 1, ci + 1));
            }
        }
        let mut links_for_clip: HashMap<&str, Vec<&str>> = HashMap::new();
        for lg in &seq.links {
            for id in &lg.clip_xml_ids {
                links_for_clip
                    .entry(id.as_str())
                    .or_default()
                    .extend(lg.clip_xml_ids.iter().map(|s| s.as_str()));
            }
        }

        let _ = writeln!(self.out, "{ind}\t<media>");
        // Video
        let _ = writeln!(self.out, "{ind}\t\t<video>");
        let _ = writeln!(self.out, "{ind}\t\t\t<format>");
        let _ = writeln!(self.out, "{ind}\t\t\t\t<samplecharacteristics>");
        self.write_rate(seq.frame_rate, depth + 5);
        let _ = writeln!(self.out, "{ind}\t\t\t\t\t<width>{}</width>", seq.width);
        let _ = writeln!(self.out, "{ind}\t\t\t\t\t<height>{}</height>", seq.height);
        let _ = writeln!(self.out, "{ind}\t\t\t\t\t<pixelaspectratio>square</pixelaspectratio>");
        let _ = writeln!(self.out, "{ind}\t\t\t\t\t<fielddominance>none</fielddominance>");
        let _ = writeln!(self.out, "{ind}\t\t\t\t</samplecharacteristics>");
        let _ = writeln!(self.out, "{ind}\t\t\t</format>");

        for vt in &seq.video_tracks {
            let _ = writeln!(self.out, "{ind}\t\t\t<track>");
            let mut emitted_transitions: HashSet<usize> = HashSet::new();
            for clip in &vt.clips {
                if let Some(ht) = clip.head_transition_idx
                    && emitted_transitions.insert(ht)
                    && let Some(tr) = vt.transitions.get(ht)
                {
                    self.write_transition(tr, seq.frame_rate, true, depth + 4);
                }
                self.write_video_clip(
                    clip,
                    seq.frame_rate,
                    &clip_loc,
                    &links_for_clip,
                    depth + 4,
                );
                if let Some(tt) = clip.tail_transition_idx
                    && emitted_transitions.insert(tt)
                    && let Some(tr) = vt.transitions.get(tt)
                {
                    self.write_transition(tr, seq.frame_rate, true, depth + 4);
                }
            }
            for (ti, tr) in vt.transitions.iter().enumerate() {
                if emitted_transitions.insert(ti) {
                    self.write_transition(tr, seq.frame_rate, true, depth + 4);
                }
            }
            let _ = writeln!(
                self.out,
                "{ind}\t\t\t\t<enabled>{}</enabled>",
                if vt.enabled { "TRUE" } else { "FALSE" }
            );
            let _ = writeln!(
                self.out,
                "{ind}\t\t\t\t<locked>{}</locked>",
                if vt.locked { "TRUE" } else { "FALSE" }
            );
            let _ = writeln!(self.out, "{ind}\t\t\t</track>");
        }
        let _ = writeln!(self.out, "{ind}\t\t</video>");

        // Audio
        let _ = writeln!(self.out, "{ind}\t\t<audio>");
        let _ = writeln!(self.out, "{ind}\t\t\t<format>");
        let _ = writeln!(self.out, "{ind}\t\t\t\t<samplecharacteristics>");
        let _ = writeln!(self.out, "{ind}\t\t\t\t\t<depth>16</depth>");
        let _ = writeln!(
            self.out,
            "{ind}\t\t\t\t\t<samplerate>{}</samplerate>",
            seq.audio_sample_rate
        );
        let _ = writeln!(self.out, "{ind}\t\t\t\t</samplecharacteristics>");
        let _ = writeln!(self.out, "{ind}\t\t\t</format>");

        for at in &seq.audio_tracks {
            let _ = writeln!(self.out, "{ind}\t\t\t<track>");
            let mut emitted_transitions: HashSet<usize> = HashSet::new();
            for clip in &at.clips {
                if let Some(ht) = clip.head_transition_idx
                    && emitted_transitions.insert(ht)
                    && let Some(tr) = at.transitions.get(ht)
                {
                    self.write_transition(tr, seq.frame_rate, false, depth + 4);
                }
                self.write_audio_clip(
                    clip,
                    seq.frame_rate,
                    &clip_loc,
                    &links_for_clip,
                    depth + 4,
                );
                if let Some(tt) = clip.tail_transition_idx
                    && emitted_transitions.insert(tt)
                    && let Some(tr) = at.transitions.get(tt)
                {
                    self.write_transition(tr, seq.frame_rate, false, depth + 4);
                }
            }
            for (ti, tr) in at.transitions.iter().enumerate() {
                if emitted_transitions.insert(ti) {
                    self.write_transition(tr, seq.frame_rate, false, depth + 4);
                }
            }
            let _ = writeln!(
                self.out,
                "{ind}\t\t\t\t<enabled>{}</enabled>",
                if at.enabled { "TRUE" } else { "FALSE" }
            );
            let _ = writeln!(
                self.out,
                "{ind}\t\t\t\t<locked>{}</locked>",
                if at.locked { "TRUE" } else { "FALSE" }
            );
            let _ = writeln!(self.out, "{ind}\t\t\t</track>");
        }
        let _ = writeln!(self.out, "{ind}\t\t</audio>");
        let _ = writeln!(self.out, "{ind}\t</media>");

        for m in &seq.markers {
            self.write_marker(m, depth + 1);
        }

        let _ = writeln!(self.out, "{ind}</sequence>");
    }

    fn write_video_clip(
        &mut self,
        clip: &VideoClipItemIr,
        seq_fps: FrameRate,
        clip_loc: &HashMap<&str, (&str, usize, usize)>,
        links_for_clip: &HashMap<&str, Vec<&str>>,
        depth: usize,
    ) {
        let ind = "\t".repeat(depth);
        let _ = writeln!(
            self.out,
            "{ind}<clipitem id=\"{}\">",
            xml_escape(&clip.xml_id)
        );
        let _ = writeln!(self.out, "{ind}\t<name>{}</name>", xml_escape(&clip.name));
        let _ = writeln!(
            self.out,
            "{ind}\t<enabled>{}</enabled>",
            if clip.enabled { "TRUE" } else { "FALSE" }
        );
        let dur = self
            .media_map
            .get(clip.media_id.as_str())
            .map(|m| m.duration_frames.max(clip.out_frame))
            .unwrap_or_else(|| clip.out_frame.max(clip.end_frame - clip.start_frame));
        let _ = writeln!(self.out, "{ind}\t<duration>{dur}</duration>");
        self.write_rate(seq_fps, depth + 1);

        let start_val = if clip.head_transition_idx.is_some() {
            -1
        } else {
            clip.start_frame
        };
        let end_val = if clip.tail_transition_idx.is_some() {
            -1
        } else {
            clip.end_frame
        };
        let _ = writeln!(self.out, "{ind}\t<start>{start_val}</start>");
        let _ = writeln!(self.out, "{ind}\t<end>{end_val}</end>");
        let _ = writeln!(self.out, "{ind}\t<in>{}</in>", clip.in_frame);
        let _ = writeln!(self.out, "{ind}\t<out>{}</out>", clip.out_frame);

        if let Some(ref bm) = clip.blend_mode {
            let _ = writeln!(self.out, "{ind}\t<compositemode>{}</compositemode>", xml_escape(bm));
        }

        if let Some(lidx) = clip.label_color_index {
            let _ = writeln!(
                self.out,
                "{ind}\t<labels><label2>{}</label2></labels>",
                premiere_label_to_fcp7(lidx)
            );
        }

        if let Some(ref nid) = clip.nested_sequence_id
            && let Some(&nested_seq) = self.seq_map.get(nid.as_str())
        {
            self.write_sequence(nested_seq, depth + 1);
        } else if clip.is_adjustment_layer {
            let _ = writeln!(
                self.out,
                "{ind}\t<file id=\"adj-{}\"><name>Adjustment Clip</name><pathurl></pathurl></file>",
                xml_escape(&clip.xml_id)
            );
        } else if let Some(&asset) = self.media_map.get(clip.media_id.as_str()) {
            self.write_file(asset, depth + 1);
        }

        // Motion filter
        if !clip.motion.is_default() {
            self.write_motion_filter(&clip.motion, depth + 1);
        }
        // Opacity filter
        if (clip.opacity - 100.0).abs() > 1e-3 || !clip.opacity_keyframes.is_empty() {
            self.write_opacity_filter(clip.opacity, &clip.opacity_keyframes, depth + 1);
        }
        // Crop filter
        if !clip.crop.is_default() {
            self.write_crop_filter(&clip.crop, depth + 1);
        }
        // Flips
        if clip.flip_horizontal {
            let _ = writeln!(
                self.out,
                "{ind}\t<filter><effect><name>Flop</name><effectid>flop</effectid></effect></filter>"
            );
        }
        if clip.flip_vertical {
            let _ = writeln!(
                self.out,
                "{ind}\t<filter><effect><name>Flip</name><effectid>flip</effectid></effect></filter>"
            );
        }
        // Speed / Reverse / TimeRemapping
        if !clip.time_remap_keyframes.is_empty()
            || (clip.speed - 1.0).abs() > 1e-4
            || clip.reverse
        {
            self.write_timeremap_filter(
                clip.speed,
                clip.reverse,
                &clip.time_remap_keyframes,
                clip.frame_rate,
                depth + 1,
            );
        }

        self.write_links(&clip.xml_id, clip_loc, links_for_clip, depth + 1);
        for m in &clip.markers {
            self.write_marker(m, depth + 1);
        }

        let _ = writeln!(self.out, "{ind}</clipitem>");
    }

    fn write_audio_clip(
        &mut self,
        clip: &AudioClipItemIr,
        seq_fps: FrameRate,
        clip_loc: &HashMap<&str, (&str, usize, usize)>,
        links_for_clip: &HashMap<&str, Vec<&str>>,
        depth: usize,
    ) {
        let ind = "\t".repeat(depth);
        let _ = writeln!(
            self.out,
            "{ind}<clipitem id=\"{}\">",
            xml_escape(&clip.xml_id)
        );
        let _ = writeln!(self.out, "{ind}\t<name>{}</name>", xml_escape(&clip.name));
        let _ = writeln!(
            self.out,
            "{ind}\t<enabled>{}</enabled>",
            if clip.enabled { "TRUE" } else { "FALSE" }
        );
        let dur = self
            .media_map
            .get(clip.media_id.as_str())
            .map(|m| m.duration_frames.max(clip.out_frame))
            .unwrap_or_else(|| clip.out_frame.max(clip.end_frame - clip.start_frame));
        let _ = writeln!(self.out, "{ind}\t<duration>{dur}</duration>");
        self.write_rate(seq_fps, depth + 1);

        let start_val = if clip.head_transition_idx.is_some() {
            -1
        } else {
            clip.start_frame
        };
        let end_val = if clip.tail_transition_idx.is_some() {
            -1
        } else {
            clip.end_frame
        };
        let _ = writeln!(self.out, "{ind}\t<start>{start_val}</start>");
        let _ = writeln!(self.out, "{ind}\t<end>{end_val}</end>");
        let _ = writeln!(self.out, "{ind}\t<in>{}</in>", clip.in_frame);
        let _ = writeln!(self.out, "{ind}\t<out>{}</out>", clip.out_frame);

        if let Some(ref nid) = clip.nested_sequence_id
            && let Some(&nested_seq) = self.seq_map.get(nid.as_str())
        {
            self.write_sequence(nested_seq, depth + 1);
        } else if let Some(&asset) = self.media_map.get(clip.media_id.as_str()) {
            self.write_file(asset, depth + 1);
        }

        let _ = writeln!(self.out, "{ind}\t<sourcetrack>");
        let _ = writeln!(self.out, "{ind}\t\t<mediatype>audio</mediatype>");
        let _ = writeln!(
            self.out,
            "{ind}\t\t<trackindex>{}</trackindex>",
            clip.source_channel_index.max(1)
        );
        let _ = writeln!(self.out, "{ind}\t</sourcetrack>");

        if (clip.level - 1.0).abs() > 1e-4 || !clip.level_keyframes.is_empty() {
            self.write_audio_levels_filter(clip.level, &clip.level_keyframes, depth + 1);
        }
        if clip.pan.abs() > 1e-4 {
            let _ = writeln!(self.out, "{ind}\t<filter><effect><name>Audio Pan</name><effectid>audiopan</effectid><parameter><parameterid>pan</parameterid><value>{:.4}</value></parameter></effect></filter>", clip.pan);
        }
        if (clip.speed - 1.0).abs() > 1e-4 || clip.reverse {
            self.write_timeremap_filter(clip.speed, clip.reverse, &[], clip.frame_rate, depth + 1);
        }

        self.write_links(&clip.xml_id, clip_loc, links_for_clip, depth + 1);
        for m in &clip.markers {
            self.write_marker(m, depth + 1);
        }

        let _ = writeln!(self.out, "{ind}</clipitem>");
    }

    fn write_file(&mut self, asset: &MediaAsset, depth: usize) {
        let ind = "\t".repeat(depth);
        let fid = format!("file-{}", asset.id);
        if !self.emitted_files.insert(fid.clone()) {
            let _ = writeln!(self.out, "{ind}<file id=\"{}\" />", xml_escape(&fid));
            return;
        }
        let _ = writeln!(self.out, "{ind}<file id=\"{}\">", xml_escape(&fid));
        let _ = writeln!(self.out, "{ind}\t<name>{}</name>", xml_escape(&asset.name));
        let _ = writeln!(
            self.out,
            "{ind}\t<pathurl>{}</pathurl>",
            xml_escape(&encode_pathurl(&asset.file_path))
        );
        self.write_rate(asset.frame_rate, depth + 1);
        let _ = writeln!(
            self.out,
            "{ind}\t<duration>{}</duration>",
            asset.duration_frames.max(1)
        );
        let _ = writeln!(self.out, "{ind}\t<media>");
        if asset.has_video {
            let _ = writeln!(self.out, "{ind}\t\t<video>");
            let _ = writeln!(self.out, "{ind}\t\t\t<samplecharacteristics>");
            self.write_rate(asset.frame_rate, depth + 4);
            let _ = writeln!(self.out, "{ind}\t\t\t\t<width>{}</width>", asset.width);
            let _ = writeln!(self.out, "{ind}\t\t\t\t<height>{}</height>", asset.height);
            let _ = writeln!(self.out, "{ind}\t\t\t</samplecharacteristics>");
            let _ = writeln!(self.out, "{ind}\t\t</video>");
        }
        if asset.has_audio {
            let _ = writeln!(self.out, "{ind}\t\t<audio>");
            let _ = writeln!(self.out, "{ind}\t\t\t<samplecharacteristics>");
            let _ = writeln!(self.out, "{ind}\t\t\t\t<depth>16</depth>");
            let _ = writeln!(
                self.out,
                "{ind}\t\t\t\t<samplerate>{}</samplerate>",
                asset.audio_sample_rate
            );
            let _ = writeln!(self.out, "{ind}\t\t\t</samplecharacteristics>");
            let _ = writeln!(
                self.out,
                "{ind}\t\t\t<channelcount>{}</channelcount>",
                asset.audio_channels.max(1)
            );
            let _ = writeln!(self.out, "{ind}\t\t</audio>");
        }
        let _ = writeln!(self.out, "{ind}\t</media>");
        let _ = writeln!(self.out, "{ind}</file>");
    }

    fn write_transition(
        &mut self,
        tr: &TransitionIr,
        seq_fps: FrameRate,
        is_video: bool,
        depth: usize,
    ) {
        let ind = "\t".repeat(depth);
        let align = if tr.cut_frame <= tr.start_frame {
            "start"
        } else if tr.cut_frame >= tr.end_frame {
            "end"
        } else {
            "center"
        };
        let (eff_type, eff_cat) = if is_video {
            ("transition", "Dissolve")
        } else {
            ("transition", "Cross Fade")
        };
        let _ = writeln!(self.out, "{ind}<transitionitem>");
        let _ = writeln!(self.out, "{ind}\t<start>{}</start>", tr.start_frame);
        let _ = writeln!(self.out, "{ind}\t<end>{}</end>", tr.end_frame);
        let _ = writeln!(self.out, "{ind}\t<alignment>{align}</alignment>");
        self.write_rate(seq_fps, depth + 1);
        let _ = writeln!(self.out, "{ind}\t<effect>");
        let _ = writeln!(self.out, "{ind}\t\t<name>{}</name>", xml_escape(&tr.name));
        let _ = writeln!(
            self.out,
            "{ind}\t\t<effectid>{}</effectid>",
            xml_escape(&tr.effect_id)
        );
        let _ = writeln!(self.out, "{ind}\t\t<effecttype>{eff_type}</effecttype>");
        let _ = writeln!(self.out, "{ind}\t\t<mediatype>{}</mediatype>", if is_video { "video" } else { "audio" });
        let _ = writeln!(self.out, "{ind}\t\t<effectcategory>{eff_cat}</effectcategory>");
        let _ = writeln!(self.out, "{ind}\t</effect>");
        let _ = writeln!(self.out, "{ind}</transitionitem>");
    }

    fn write_motion_filter(&mut self, m: &VideoMotionIr, depth: usize) {
        let ind = "\t".repeat(depth);
        let _ = writeln!(self.out, "{ind}<filter><effect>");
        let _ = writeln!(self.out, "{ind}\t<name>Basic Motion</name>");
        let _ = writeln!(self.out, "{ind}\t<effectid>basic</effectid>");
        let _ = writeln!(self.out, "{ind}\t<effecttype>motion</effecttype>");
        let _ = writeln!(self.out, "{ind}\t<mediatype>video</mediatype>");

        // Scale
        self.write_scalar_param("scale", "Scale", m.scale, &m.scale_keyframes, depth + 1);
        // Rotation
        self.write_scalar_param(
            "rotation",
            "Rotation",
            m.rotation,
            &m.rotation_keyframes,
            depth + 1,
        );
        // Center
        self.write_point_param(
            "center",
            "Center",
            m.center_x,
            m.center_y,
            &m.center_keyframes,
            depth + 1,
        );
        // Anchor
        self.write_point_param(
            "anchorpoint",
            "Anchor Point",
            m.anchor_x,
            m.anchor_y,
            &m.anchor_keyframes,
            depth + 1,
        );

        let _ = writeln!(self.out, "{ind}</effect></filter>");
    }

    fn write_opacity_filter(&mut self, opacity: f64, kfs: &[ScalarKeyframe], depth: usize) {
        let ind = "\t".repeat(depth);
        let _ = writeln!(self.out, "{ind}<filter><effect>");
        let _ = writeln!(self.out, "{ind}\t<name>Opacity</name>");
        let _ = writeln!(self.out, "{ind}\t<effectid>opacity</effectid>");
        let _ = writeln!(self.out, "{ind}\t<effecttype>motion</effecttype>");
        let _ = writeln!(self.out, "{ind}\t<mediatype>video</mediatype>");
        self.write_scalar_param("opacity", "opacity", opacity, kfs, depth + 1);
        let _ = writeln!(self.out, "{ind}</effect></filter>");
    }

    fn write_crop_filter(&mut self, c: &VideoCropIr, depth: usize) {
        let ind = "\t".repeat(depth);
        let _ = writeln!(self.out, "{ind}<filter><effect>");
        let _ = writeln!(self.out, "{ind}\t<name>Crop</name>");
        let _ = writeln!(self.out, "{ind}\t<effectid>crop</effectid>");
        let _ = writeln!(self.out, "{ind}\t<effecttype>motion</effecttype>");
        let _ = writeln!(self.out, "{ind}\t<mediatype>video</mediatype>");
        self.write_scalar_param("left", "left", c.left, &[], depth + 1);
        self.write_scalar_param("top", "top", c.top, &[], depth + 1);
        self.write_scalar_param("right", "right", c.right, &[], depth + 1);
        self.write_scalar_param("bottom", "bottom", c.bottom, &[], depth + 1);
        let _ = writeln!(self.out, "{ind}</effect></filter>");
    }

    fn write_audio_levels_filter(&mut self, level: f64, kfs: &[ScalarKeyframe], depth: usize) {
        let ind = "\t".repeat(depth);
        let _ = writeln!(self.out, "{ind}<filter><effect>");
        let _ = writeln!(self.out, "{ind}\t<name>Audio Levels</name>");
        let _ = writeln!(self.out, "{ind}\t<effectid>audiolevels</effectid>");
        let _ = writeln!(self.out, "{ind}\t<effecttype>audiolevels</effecttype>");
        let _ = writeln!(self.out, "{ind}\t<mediatype>audio</mediatype>");
        self.write_scalar_param("level", "Level", level, kfs, depth + 1);
        let _ = writeln!(self.out, "{ind}</effect></filter>");
    }

    fn write_timeremap_filter(
        &mut self,
        speed: f64,
        reverse: bool,
        kfs: &[TimeRemapKeyframe],
        clip_fps: FrameRate,
        depth: usize,
    ) {
        let ind = "\t".repeat(depth);
        let _ = writeln!(self.out, "{ind}<filter><effect>");
        let _ = writeln!(self.out, "{ind}\t<name>Time Remap</name>");
        let _ = writeln!(self.out, "{ind}\t<effectid>timeremap</effectid>");
        let _ = writeln!(self.out, "{ind}\t<effecttype>motion</effecttype>");
        let _ = writeln!(self.out, "{ind}\t<mediatype>video</mediatype>");
        let _ = writeln!(
            self.out,
            "{ind}\t<parameter><parameterid>variablespeed</parameterid><value>{}</value></parameter>",
            if kfs.is_empty() { 0 } else { 1 }
        );
        let _ = writeln!(
            self.out,
            "{ind}\t<parameter><parameterid>speed</parameterid><value>{:.4}</value></parameter>",
            speed * 100.0
        );
        let _ = writeln!(
            self.out,
            "{ind}\t<parameter><parameterid>reverse</parameterid><value>{}</value></parameter>",
            if reverse { "TRUE" } else { "FALSE" }
        );
        if !kfs.is_empty() {
            let fps_f = clip_fps.fps_f64();
            let _ = writeln!(self.out, "{ind}\t<parameter><parameterid>graphdict</parameterid>");
            for kf in kfs {
                let when_f = ((kf.clip_ticks as f64) / (TICKS_PER_SECOND as f64) * fps_f).round() as i64;
                let src_f = kf.source_secs * fps_f;
                let _ = writeln!(
                    self.out,
                    "{ind}\t\t<keyframe><when>{when_f}</when><value>{src_f:.4}</value></keyframe>"
                );
            }
            let _ = writeln!(self.out, "{ind}\t</parameter>");
        }
        let _ = writeln!(self.out, "{ind}</effect></filter>");
    }

    fn write_scalar_param(
        &mut self,
        id: &str,
        name: &str,
        val: f64,
        kfs: &[ScalarKeyframe],
        depth: usize,
    ) {
        let ind = "\t".repeat(depth);
        let _ = writeln!(self.out, "{ind}<parameter>");
        let _ = writeln!(self.out, "{ind}\t<parameterid>{id}</parameterid>");
        let _ = writeln!(self.out, "{ind}\t<name>{name}</name>");
        let _ = writeln!(self.out, "{ind}\t<value>{val:.6}</value>");
        for kf in kfs {
            let bez = if kf.ease {
                "<inbez><horiz>5</horiz><vert>0</vert></inbez><outbez><horiz>5</horiz><vert>0</vert></outbez>"
            } else {
                ""
            };
            let _ = writeln!(
                self.out,
                "{ind}\t<keyframe><when>{}</when><value>{:.6}</value>{bez}</keyframe>",
                kf.frame, kf.value
            );
        }
        let _ = writeln!(self.out, "{ind}</parameter>");
    }

    #[allow(clippy::too_many_arguments)]
    fn write_point_param(
        &mut self,
        id: &str,
        name: &str,
        x: f64,
        y: f64,
        kfs: &[PointKeyframe],
        depth: usize,
    ) {
        let ind = "\t".repeat(depth);
        let _ = writeln!(self.out, "{ind}<parameter>");
        let _ = writeln!(self.out, "{ind}\t<parameterid>{id}</parameterid>");
        let _ = writeln!(self.out, "{ind}\t<name>{name}</name>");
        let _ = writeln!(
            self.out,
            "{ind}\t<value><horiz>{x:.6}</horiz><vert>{y:.6}</vert></value>"
        );
        for kf in kfs {
            let bez = if kf.ease {
                "<inbez><horiz>5</horiz><vert>0</vert></inbez><outbez><horiz>5</horiz><vert>0</vert></outbez>"
            } else {
                ""
            };
            let _ = writeln!(
                self.out,
                "{ind}\t<keyframe><when>{}</when><value><horiz>{:.6}</horiz><vert>{:.6}</vert></value>{bez}</keyframe>",
                kf.frame, kf.x, kf.y
            );
        }
        let _ = writeln!(self.out, "{ind}</parameter>");
    }

    fn write_links(
        &mut self,
        clip_id: &str,
        clip_loc: &HashMap<&str, (&str, usize, usize)>,
        links_for_clip: &HashMap<&str, Vec<&str>>,
        depth: usize,
    ) {
        let Some(peers) = links_for_clip.get(clip_id) else {
            return;
        };
        let ind = "\t".repeat(depth);
        let mut seen = HashSet::new();
        for &peer in peers {
            if !seen.insert(peer) {
                continue;
            }
            if let Some(&(mtype, tidx, cidx)) = clip_loc.get(peer) {
                let _ = writeln!(self.out, "{ind}<link>");
                let _ = writeln!(
                    self.out,
                    "{ind}\t<linkclipref>{}</linkclipref>",
                    xml_escape(peer)
                );
                let _ = writeln!(self.out, "{ind}\t<mediatype>{mtype}</mediatype>");
                let _ = writeln!(self.out, "{ind}\t<trackindex>{tidx}</trackindex>");
                let _ = writeln!(self.out, "{ind}\t<clipindex>{cidx}</clipindex>");
                let _ = writeln!(self.out, "{ind}</link>");
            }
        }
    }

    fn write_marker(&mut self, m: &MarkerIr, depth: usize) {
        let ind = "\t".repeat(depth);
        let _ = writeln!(self.out, "{ind}<marker>");
        let _ = writeln!(self.out, "{ind}\t<name>{}</name>", xml_escape(&m.name));
        let _ = writeln!(
            self.out,
            "{ind}\t<comment>{}</comment>",
            xml_escape(&m.comment)
        );
        let _ = writeln!(self.out, "{ind}\t<in>{}</in>", m.in_frame);
        let _ = writeln!(
            self.out,
            "{ind}\t<out>{}</out>",
            m.out_frame.unwrap_or(-1)
        );
        let _ = writeln!(self.out, "{ind}</marker>");
    }

    fn write_rate(&mut self, fps: FrameRate, depth: usize) {
        let ind = "\t".repeat(depth);
        let _ = writeln!(
            self.out,
            "{ind}<rate><timebase>{}</timebase><ntsc>{}</ntsc></rate>",
            fps.timebase,
            if fps.ntsc { "TRUE" } else { "FALSE" }
        );
    }
}

fn format_timecode(frames: i64, fps: FrameRate, drop_frame: bool) -> String {
    let tb = fps.timebase.max(1) as i64;
    let f = frames.max(0);
    let ff = f % tb;
    let total_s = f / tb;
    let ss = total_s % 60;
    let total_m = total_s / 60;
    let mm = total_m % 60;
    let hh = total_m / 60;
    let sep = if drop_frame { ';' } else { ':' };
    format!("{hh:02}:{mm:02}:{ss:02}{sep}{ff:02}")
}

fn premiere_label_to_fcp7(idx: u8) -> &'static str {
    match idx {
        0 => "Violet",
        1 => "Iris",
        2 => "Caribbean",
        3 => "Lavender",
        4 => "Cerulean",
        5 => "Forest",
        6 => "Rose",
        7 => "Mango",
        8 => "Purple",
        9 => "Orange",
        10 => "Teal",
        11 => "Magenta",
        12 => "Tan",
        13 => "Green",
        14 => "Brown",
        15 => "Yellow",
        _ => "Forest",
    }
}

fn xml_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(ch),
        }
    }
    out
}
