pub mod error;
pub mod fcp7_parser;
pub mod ir;
pub mod path_map;
pub mod prproj_writer;
pub mod time;
pub mod validator;

pub use error::{Error, Result};
pub use ir::{ConversionReport, ConversionWarning, ProjectIr, SequenceSummary};
pub use path_map::PathMapping;
pub use prproj_writer::{emit_prproj, EmitOptions, EmittedProject};

use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConvertOptions {
    pub path_mappings: Vec<PathMapping>,
    pub project_version: u32,
}

impl Default for ConvertOptions {
    fn default() -> Self {
        Self {
            path_mappings: Vec::new(),
            project_version: 46,
        }
    }
}

/// Parses a DaVinci Resolve / FCP7 XML file without writing output, returning summary info for UI preview.
pub fn inspect_xml_file(input_path: &Path, mappings: &[PathMapping]) -> Result<ConversionReport> {
    let xml = std::fs::read_to_string(input_path)?;
    let ir = fcp7_parser::parse_fcp7_xml(&xml, mappings)?;
    Ok(summarize_ir(&ir, 0, 0))
}

/// Converts a DaVinci Resolve / FCP7 XML file into a validated, GZip-compressed `.prproj` file.
pub fn convert_file(
    input_path: &Path,
    output_path: &Path,
    options: &ConvertOptions,
) -> Result<ConversionReport> {
    let xml = std::fs::read_to_string(input_path)?;
    let ir = fcp7_parser::parse_fcp7_xml(&xml, &options.path_mappings)?;

    let emit_opts = EmitOptions {
        project_version: options.project_version,
        output_dir: output_path.parent(),
    };
    let emitted = emit_prproj(&ir, &emit_opts)?;

    if let Some(parent) = output_path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }
    std::fs::write(output_path, &emitted.gzipped)?;

    let total_objects = emitted.validation.object_id_count + emitted.validation.object_uid_count;
    Ok(summarize_ir(&ir, emitted.gzipped.len(), total_objects))
}

fn summarize_ir(
    ir: &ProjectIr,
    output_bytes: usize,
    validated_object_count: usize,
) -> ConversionReport {
    let sequences = ir
        .sequences
        .iter()
        .map(|s| {
            let duration_seconds = (s.duration_frames as f64) / s.frame_rate.fps_f64();
            let video_clip_count = s.video_tracks.iter().map(|t| t.clips.len()).sum();
            let audio_clip_count = s.audio_tracks.iter().map(|t| t.clips.len()).sum();
            let transition_count = s.video_tracks.iter().map(|t| t.transitions.len()).sum();
            let clip_markers: usize = s
                .video_tracks
                .iter()
                .flat_map(|t| t.clips.iter())
                .map(|c| c.markers.len())
                .sum();
            let total_frames = s.duration_frames.max(1) as f64;
            let mut preview_tracks = Vec::new();
            // Video tracks top-to-bottom (highest V track first, just like an NLE timeline)
            for (i, vt) in s.video_tracks.iter().enumerate().rev() {
                if vt.clips.is_empty() && s.video_tracks.len() > 1 {
                    continue;
                }
                let clips = vt
                    .clips
                    .iter()
                    .map(|c| ir::PreviewClipSpan {
                        start: (c.start_frame as f64 / total_frames).clamp(0.0, 1.0),
                        end: (c.end_frame as f64 / total_frames).clamp(0.0, 1.0),
                    })
                    .collect();
                preview_tracks.push(ir::PreviewTrack {
                    kind: "video".to_string(),
                    label: format!("V{}", i + 1),
                    clips,
                });
            }
            // Audio tracks top-to-bottom (A1, A2, ...)
            for (i, at) in s.audio_tracks.iter().enumerate() {
                if at.clips.is_empty() && s.audio_tracks.len() > 1 {
                    continue;
                }
                let clips = at
                    .clips
                    .iter()
                    .map(|c| ir::PreviewClipSpan {
                        start: (c.start_frame as f64 / total_frames).clamp(0.0, 1.0),
                        end: (c.end_frame as f64 / total_frames).clamp(0.0, 1.0),
                    })
                    .collect();
                preview_tracks.push(ir::PreviewTrack {
                    kind: "audio".to_string(),
                    label: format!("A{}", i + 1),
                    clips,
                });
            }

            SequenceSummary {
                name: s.name.clone(),
                fps_label: s.frame_rate.label(),
                width: s.width,
                height: s.height,
                duration_seconds,
                video_track_count: s.video_tracks.len(),
                audio_track_count: s.audio_tracks.len(),
                video_clip_count,
                audio_clip_count,
                transition_count,
                marker_count: s.markers.len() + clip_markers,
                preview_tracks,
            }
        })
        .collect();

    ConversionReport {
        project_name: ir.name.clone(),
        media_count: ir.media.len(),
        bin_count: count_bins(&ir.bins),
        sequences,
        warnings: ir.warnings.clone(),
        output_bytes,
        validated_object_count,
    }
}

fn count_bins(bins: &[ir::BinIr]) -> usize {
    bins.iter().map(|b| 1 + count_bins(&b.child_bins)).sum()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn fixtures_dir() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .parent()
            .unwrap()
            .join("fixtures")
    }

    #[test]
    fn converts_real_resolve_roughcut_xml_and_validates_graph() {
        let input = fixtures_dir().join("resolve_xml/02_resolve_roughcut.xml");
        let xml = std::fs::read_to_string(&input).expect("read fixture");
        let ir = fcp7_parser::parse_fcp7_xml(&xml, &[]).expect("parse resolve xml");

        assert_eq!(ir.sequences.len(), 1);
        let seq = &ir.sequences[0];
        assert_eq!(seq.name, "Timeline 1 (Resolve)");
        assert_eq!(seq.video_tracks.len(), 3);
        assert_eq!(seq.audio_tracks.len(), 3);
        assert_eq!(seq.video_tracks[0].transitions.len(), 1);
        assert_eq!(seq.video_tracks[0].clips[0].end_frame, 42);
        assert_eq!(seq.video_tracks[0].clips[1].start_frame, 42);
        assert_eq!(seq.video_tracks[0].clips[1].in_frame, 68);
        assert_eq!(ir.media.len(), 4);

        let emitted = emit_prproj(&ir, &EmitOptions::default()).expect("emit & validate prproj");
        assert!(emitted.gzipped.len() > 2000);
        assert!(emitted.validation.object_id_count > 60);
    }

    #[test]
    fn converts_probe_all_specs_10_sequences_and_validates_graph() {
        let input = fixtures_dir().join("resolve_xml/probe_all_specs.xml");
        let xml = std::fs::read_to_string(&input).expect("read probe fixture");
        let ir = fcp7_parser::parse_fcp7_xml(&xml, &[]).expect("parse probe xml");

        assert_eq!(ir.sequences.len(), 10);
        assert_eq!(ir.bins.len(), 3);
        assert_eq!(ir.media.len(), 4);

        let emitted = emit_prproj(&ir, &EmitOptions::default()).expect("emit & validate 10 seqs");
        assert!(emitted.xml.contains("10594584000")); // 23.976
        assert!(emitted.xml.contains("4233600000"));  // 60 fps
        assert!(emitted.xml.contains("0,0,3840,2160")); // 4K
        assert!(emitted.xml.contains("0,0,1080,1920")); // 9:16 Vertical
    }
}
