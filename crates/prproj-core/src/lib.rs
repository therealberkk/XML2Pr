pub mod error;
pub mod fcp7_parser;
pub mod fcp7_writer;
pub mod fcpxml_parser;
pub mod ir;
pub mod otio_parser;
pub mod path_map;
pub mod prproj_parser;
pub mod prproj_writer;
pub mod srt_parser;
pub mod srt_writer;
pub mod time;
pub mod validator;

pub use error::{Error, Result};
pub use fcp7_writer::emit_fcp7_xml;
pub use ir::{ConversionReport, ConversionWarning, ProjectIr, SequenceSummary};
pub use path_map::PathMapping;
pub use prproj_parser::parse_prproj_bytes;
pub use prproj_writer::{emit_prproj, EmitOptions, EmittedProject};
pub use srt_writer::write_srt;

use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::io::Write;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConvertOptions {
    pub path_mappings: Vec<PathMapping>,
    pub project_version: u32,
    /// Optional explicit `.srt` subtitle file to embed as a native Premiere Captions track.
    /// When `None`, XML2Pr automatically checks for a sibling `<input_stem>.srt` file.
    #[serde(default)]
    pub srt_path: Option<PathBuf>,
    /// When `false` (the default), `convert_file` refuses to overwrite an existing `.prproj`
    /// file and returns `Error::OutputExists`.
    #[serde(default)]
    pub overwrite: bool,
}

impl Default for ConvertOptions {
    fn default() -> Self {
        Self {
            path_mappings: Vec::new(),
            project_version: 46,
            srt_path: None,
            overwrite: false,
        }
    }
}

/// Returns `desired` if it does not exist on disk and is not in `reserved`; otherwise appends
/// `_1`, `_2`, ... before the extension until a non-colliding path is found.
pub fn resolve_non_colliding_output_path(desired: &Path, reserved: &HashSet<PathBuf>) -> PathBuf {
    if !desired.exists() && !reserved.contains(desired) {
        return desired.to_path_buf();
    }
    let parent = desired.parent().unwrap_or_else(|| Path::new(""));
    let stem = desired
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("output");
    let ext = desired
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("prproj");
    for n in 1..10_000usize {
        let candidate = parent.join(format!("{stem}_{n}.{ext}"));
        if !candidate.exists() && !reserved.contains(&candidate) {
            return candidate;
        }
    }
    desired.to_path_buf()
}

/// Returns `true` if `path` has a `.prproj` extension.
pub fn is_prproj_path(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| e.eq_ignore_ascii_case("prproj"))
        .unwrap_or(false)
}

/// Returns the default target extension for a given input path:
/// `.prproj` -> `"xml"` (Resolve-ready FCP 7 XML); `.xml`/`.otio`/`.fcpxml` -> `"prproj"`.
pub fn default_output_extension(input_path: &Path) -> &'static str {
    if is_prproj_path(input_path) {
        "xml"
    } else {
        "prproj"
    }
}

/// Plans non-colliding output paths for a batch of input files (`.prproj` for XML/OTIO/FCPXML inputs,
/// `.xml` for `.prproj` inputs).
///
/// - When multiple inputs share the same output directory, file stem, and target extension (e.g.
///   `Client.xml` and `Client.otio`), the source extension is appended (`Client_xml.prproj`,
///   `Client_otio.prproj`) so batch inputs never overwrite each other.
/// - When `avoid_existing_on_disk` is `true`, existing files on disk are never targeted
///   (auto-suffixed with `_1`, `_2`, ...).
pub fn plan_batch_output_paths(
    inputs: &[PathBuf],
    output_dir: Option<&Path>,
    avoid_existing_on_disk: bool,
) -> Vec<PathBuf> {
    let mut stem_counts: HashMap<(PathBuf, String, &'static str), usize> = HashMap::new();
    for input in inputs {
        let dir = output_dir
            .map(Path::to_path_buf)
            .unwrap_or_else(|| input.parent().unwrap_or_else(|| Path::new("")).to_path_buf());
        let stem_key = input
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("output")
            .to_ascii_lowercase();
        let target_ext = default_output_extension(input);
        *stem_counts.entry((dir, stem_key, target_ext)).or_insert(0) += 1;
    }

    let mut reserved: HashSet<PathBuf> = HashSet::new();
    let mut planned = Vec::with_capacity(inputs.len());

    for input in inputs {
        let dir = output_dir
            .map(Path::to_path_buf)
            .unwrap_or_else(|| input.parent().unwrap_or_else(|| Path::new("")).to_path_buf());
        let stem = input
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("output");
        let stem_key = stem.to_ascii_lowercase();
        let target_ext = default_output_extension(input);
        let collides_in_batch = stem_counts
            .get(&(dir.clone(), stem_key, target_ext))
            .copied()
            .unwrap_or(0)
            > 1;

        let base_candidate = if collides_in_batch {
            let ext_tag = input
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("in")
                .to_ascii_lowercase();
            dir.join(format!("{stem}_{ext_tag}.{target_ext}"))
        } else {
            dir.join(format!("{stem}.{target_ext}"))
        };

        let final_path = if avoid_existing_on_disk {
            resolve_non_colliding_output_path(&base_candidate, &reserved)
        } else if reserved.contains(&base_candidate) {
            // Even when overwrite/force is enabled, never let two batch items write the same path
            let parent = base_candidate.parent().unwrap_or_else(|| Path::new(""));
            let bstem = base_candidate
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("output");
            let mut chosen = base_candidate.clone();
            for n in 1..10_000usize {
                let c = parent.join(format!("{bstem}_{n}.{target_ext}"));
                if !reserved.contains(&c) {
                    chosen = c;
                    break;
                }
            }
            chosen
        } else {
            base_candidate
        };

        reserved.insert(final_path.clone());
        planned.push(final_path);
    }

    planned
}

/// Auto-detects and parses FCP 7 XML (`.xml`), OpenTimelineIO (`.otio`), Final Cut Pro X XML
/// (`.fcpxml`), or Adobe Premiere Pro (`.prproj`).
/// For editorial timeline inputs, automatically attaches a sibling `<stem>.srt` subtitle file if present.
pub fn parse_timeline_file(input_path: &Path, mappings: &[PathMapping]) -> Result<ProjectIr> {
    let ext = input_path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();

    let raw_bytes = std::fs::read(input_path)?;
    let is_gzip = raw_bytes.len() >= 2 && raw_bytes[0] == 0x1f && raw_bytes[1] == 0x8b;
    let is_prproj = ext == "prproj"
        || is_gzip
        || raw_bytes
            .windows(13)
            .take(512)
            .any(|w| w == b"<PremiereData");

    if is_prproj {
        let fallback_name = input_path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("Premiere Project");
        return prproj_parser::parse_prproj_bytes(&raw_bytes, fallback_name, mappings);
    }

    let raw = String::from_utf8(raw_bytes)
        .map_err(|e| Error::InvalidInput(format!("Input file is not valid UTF-8: {e}")))?;
    let trimmed = raw.trim_start();
    let is_otio = ext == "otio" || trimmed.starts_with('{');
    let is_fcpxml = ext == "fcpxml" || trimmed.contains("<fcpxml");

    let mut ir = if is_otio {
        let mut ir = otio_parser::parse_otio_json(&raw, mappings)?;
        if ir.name == "OTIO Timeline"
            && let Some(stem) = input_path.file_stem().and_then(|s| s.to_str())
            && !stem.is_empty()
        {
            ir.name = stem.to_string();
            if let Some(first_seq) = ir.sequences.first_mut()
                && first_seq.name == "OTIO Timeline"
            {
                first_seq.name = stem.to_string();
            }
        }
        ir
    } else if is_fcpxml {
        fcpxml_parser::parse_fcpxml(&raw, mappings)?
    } else {
        fcp7_parser::parse_fcp7_xml(&raw, mappings)?
    };

    // Auto-discover sibling `.srt` subtitle file if present
    let sibling_srt = input_path.with_extension("srt");
    if sibling_srt.is_file()
        && let Err(e) = attach_srt_file(&mut ir, &sibling_srt)
    {
        ir.warnings.push(ConversionWarning {
            code: "SRT_READ_FAILED".to_string(),
            message: format!("Subtitles in {} were skipped: {e}", sibling_srt.display()),
        });
    }

    Ok(ir)
}

/// Attaches the cues of `srt_file` to the first sequence, with a warning when the text encoding
/// had to be guessed or no cue could be read.
fn attach_srt_file(ir: &mut ProjectIr, srt_file: &Path) -> Result<()> {
    let (srt_raw, is_utf8) = srt_parser::decode_srt_bytes(std::fs::read(srt_file)?);
    let cues = srt_parser::parse_srt(&srt_raw);
    if cues.is_empty() {
        ir.warnings.push(ConversionWarning {
            code: "SRT_NO_CUES".to_string(),
            message: format!(
                "No subtitles could be read from {}. Save it as a UTF-8 .srt file and try again.",
                srt_file.display()
            ),
        });
        return Ok(());
    }
    if !is_utf8 {
        ir.warnings.push(ConversionWarning {
            code: "SRT_ENCODING_FALLBACK".to_string(),
            message: format!(
                "{} is not UTF-8 and was read as Windows-1254 (Turkish / Western European). If characters look wrong, save it as UTF-8.",
                srt_file.display()
            ),
        });
    }
    if let Some(first_seq) = ir.sequences.first_mut() {
        first_seq.captions = cues;
    }
    Ok(())
}

/// Parses a timeline or `.prproj` file without writing output.
pub fn inspect_xml_file(input_path: &Path, mappings: &[PathMapping]) -> Result<ConversionReport> {
    let ir = parse_timeline_file(input_path, mappings)?;
    Ok(summarize_ir(&ir, 0, 0))
}

fn write_output_bytes(output_path: &Path, bytes: &[u8], overwrite: bool) -> Result<()> {
    if let Some(parent) = output_path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent)?;
    }

    if overwrite {
        std::fs::write(output_path, bytes)?;
    } else {
        let mut file = match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(output_path)
        {
            Ok(f) => f,
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                return Err(Error::OutputExists(output_path.to_path_buf()));
            }
            Err(e) => return Err(Error::Io(e)),
        };
        file.write_all(bytes)?;
    }
    Ok(())
}

/// Writes one `.srt` per captioned sequence beside `output_path`: `<stem>.srt` for a single one,
/// `<stem>_<sequence name>.srt` when there are several. Existing subtitle files are never
/// overwritten, even with `overwrite`, because the user only ever confirmed the `.xml`.
fn write_sidecar_srts(ir: &ProjectIr, output_path: &Path) -> Vec<ConversionWarning> {
    let captioned: Vec<_> = ir
        .sequences
        .iter()
        .filter(|s| !s.captions.is_empty())
        .collect();
    let stem = output_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("output");
    let mut warnings = Vec::new();

    for seq in &captioned {
        let desired = if captioned.len() == 1 {
            output_path.with_extension("srt")
        } else {
            let name = file_name_part(&seq.name);
            output_path.with_file_name(format!("{stem}_{name}.srt"))
        };
        let text = srt_writer::write_srt(&seq.captions);
        // An identical file is left alone, so repeated exports do not pile up copies.
        if std::fs::read(&desired).is_ok_and(|existing| existing == text.as_bytes()) {
            continue;
        }
        let path = resolve_non_colliding_output_path(&desired, &HashSet::new());
        match write_output_bytes(&path, text.as_bytes(), false) {
            Ok(()) if path != desired => warnings.push(ConversionWarning {
                code: "SRT_RENAMED".to_string(),
                message: format!(
                    "{} already exists and was kept. Subtitles of \"{}\" were saved to {}.",
                    desired.display(),
                    seq.name,
                    path.display()
                ),
            }),
            Ok(()) => {}
            Err(e) => warnings.push(ConversionWarning {
                code: "SRT_WRITE_FAILED".to_string(),
                message: format!("Subtitles of \"{}\" could not be saved: {e}", seq.name),
            }),
        }
    }
    warnings
}

/// Makes a sequence name safe inside a file name on Windows and macOS.
fn file_name_part(name: &str) -> String {
    let safe: String = name
        .chars()
        .map(|c| {
            if c.is_control() || r#"<>:"/\|?*"#.contains(c) {
                '_'
            } else {
                c
            }
        })
        .take(60)
        .collect();
    safe.trim().to_string()
}

/// Bidirectional conversion:
/// - `.xml` / `.otio` / `.fcpxml` (+ optional `.srt`) -> validated Adobe Premiere Pro `.prproj`
/// - `.prproj` -> DaVinci Resolve-ready FCP 7 XML (`.xml`) + sidecar `.srt` when Premiere captions exist
pub fn convert_file(
    input_path: &Path,
    output_path: &Path,
    options: &ConvertOptions,
) -> Result<ConversionReport> {
    let mut ir = parse_timeline_file(input_path, &options.path_mappings)?;

    let to_xml = is_prproj_path(input_path)
        || output_path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.eq_ignore_ascii_case("xml"))
            .unwrap_or(false);

    if to_xml {
        let xml = fcp7_writer::emit_fcp7_xml(&ir);
        write_output_bytes(output_path, xml.as_bytes(), options.overwrite)?;

        // Export sidecar .srt when Premiere captions were decoded
        let srt_warnings = write_sidecar_srts(&ir, output_path);
        ir.warnings.extend(srt_warnings);

        return Ok(summarize_ir(&ir, xml.len(), 0));
    }

    if let Some(ref srt_file) = options.srt_path {
        attach_srt_file(&mut ir, srt_file)?;
    }

    let emit_opts = EmitOptions {
        project_version: options.project_version,
        output_dir: output_path.parent(),
    };
    let emitted = emit_prproj(&ir, &emit_opts)?;
    write_output_bytes(output_path, &emitted.gzipped, options.overwrite)?;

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
            let video_transitions: usize = s.video_tracks.iter().map(|t| t.transitions.len()).sum();
            let audio_transitions: usize = s.audio_tracks.iter().map(|t| t.transitions.len()).sum();
            let transition_count = video_transitions + audio_transitions;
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

    let missing_media: Vec<String> = ir
        .media
        .iter()
        .filter(|m| {
            let p = m.file_path.trim();
            !p.is_empty()
                && (p.starts_with('/') || p.contains(":\\") || p.contains(":/"))
                && !Path::new(p).exists()
        })
        .map(|m| m.file_path.clone())
        .collect();

    let mut warnings = ir.warnings.clone();
    for seq in &ir.sequences {
        for (t_idx, track) in seq.audio_tracks.iter().enumerate() {
            if let (_, Some(w)) = prproj_writer::resolve_audio_track_pan(&seq.name, t_idx, track)
                && !warnings
                    .iter()
                    .any(|existing| existing.code == w.code && existing.message == w.message)
            {
                warnings.push(w);
            }
        }
    }

    ConversionReport {
        project_name: ir.name.clone(),
        media_count: ir.media.len(),
        bin_count: count_bins(&ir.bins),
        sequences,
        warnings,
        missing_media,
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

    #[test]
    fn converts_position_scale_rotation_and_opacity_keyframes() {
        let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<xmeml version="5">
  <sequence id="seq-kf">
    <name>KF Test</name>
    <duration>210</duration>
    <rate><timebase>30</timebase><ntsc>FALSE</ntsc></rate>
    <media>
      <video>
        <format><samplecharacteristics><width>1920</width><height>1080</height></samplecharacteristics></format>
        <track>
          <clipitem id="c1">
            <name>clip.mp4</name>
            <duration>300</duration>
            <rate><timebase>30</timebase><ntsc>FALSE</ntsc></rate>
            <start>120</start><end>210</end><in>60</in><out>150</out>
            <file id="f1">
              <name>clip.mp4</name>
              <pathurl>file:///media/sample/clip.mp4</pathurl>
              <rate><timebase>30</timebase><ntsc>FALSE</ntsc></rate>
              <duration>300</duration>
              <media><video><samplecharacteristics><width>1920</width><height>1080</height></samplecharacteristics></video></media>
            </file>
            <filter><effect><effectid>basic</effectid>
              <parameter><parameterid>scale</parameterid><value>100</value>
                <keyframe><when>60</when><value>100</value></keyframe>
                <keyframe><when>120</when><value>150</value></keyframe>
              </parameter>
              <parameter><parameterid>rotation</parameterid><value>0</value>
                <keyframe><when>60</when><value>0</value></keyframe>
                <keyframe><when>120</when><value>15</value></keyframe>
              </parameter>
              <parameter><parameterid>center</parameterid><value><horiz>0</horiz><vert>0</vert></value>
                <keyframe><when>60</when><value><horiz>0</horiz><vert>0</vert></value></keyframe>
                <keyframe><when>120</when><value><horiz>0.1</horiz><vert>-0.2</vert></value></keyframe>
              </parameter>
            </effect></filter>
            <filter><effect><effectid>opacity</effectid>
              <parameter><parameterid>opacity</parameterid><value>100</value>
                <keyframe><when>60</when><value>100</value></keyframe>
                <keyframe><when>120</when><value>25</value></keyframe>
              </parameter>
            </effect></filter>
          </clipitem>
        </track>
      </video>
    </media>
  </sequence>
</xmeml>"#;

        let ir = fcp7_parser::parse_fcp7_xml(xml, &[]).expect("parse keyframed xml");
        let clip = &ir.sequences[0].video_tracks[0].clips[0];
        assert_eq!(clip.motion.scale_keyframes.len(), 2);
        assert_eq!(clip.motion.rotation_keyframes.len(), 2);
        assert_eq!(clip.motion.center_keyframes.len(), 2);
        assert_eq!(clip.opacity_keyframes.len(), 2);
        assert!(!clip.motion.is_default());

        let emitted = emit_prproj(&ir, &EmitOptions::default()).expect("emit & validate keyframes");
        assert!(emitted.xml.contains("<IsTimeVarying>true</IsTimeVarying>"));
        // frame 60 @ 30fps = 508032000000, frame 120 @ 30fps = 1016064000000
        assert!(emitted.xml.contains("508032000000,100.000000"));
        assert!(emitted.xml.contains("1016064000000,150.000000"));
        assert!(emitted.xml.contains("1016064000000,0.6000000000:0.3000000000"));
        assert!(emitted.xml.contains("1016064000000,25.000000"));
    }

    #[test]
    fn converts_audio_keyframes_and_constant_power_crossfade() {
        let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<xmeml version="5">
  <sequence id="seq-aud">
    <name>Audio Test</name>
    <duration>160</duration>
    <rate><timebase>30</timebase><ntsc>FALSE</ntsc></rate>
    <media>
      <video><format><samplecharacteristics><width>1920</width><height>1080</height></samplecharacteristics></format><track/></video>
      <audio>
        <track>
          <clipitem id="a1">
            <name>song.wav</name>
            <duration>300</duration>
            <rate><timebase>30</timebase><ntsc>FALSE</ntsc></rate>
            <start>0</start><end>-1</end><in>0</in><out>42</out>
            <file id="fa">
              <name>song.wav</name>
              <pathurl>file:///media/sample/song.wav</pathurl>
              <rate><timebase>30</timebase><ntsc>FALSE</ntsc></rate>
              <duration>300</duration>
              <media><audio><channelcount>2</channelcount></audio></media>
            </file>
            <sourcetrack><mediatype>audio</mediatype><trackindex>1</trackindex></sourcetrack>
          </clipitem>
          <transitionitem>
            <rate><timebase>30</timebase><ntsc>FALSE</ntsc></rate>
            <start>37</start><end>47</end><alignment>center</alignment>
            <name>Transition</name>
          </transitionitem>
          <clipitem id="a2">
            <name>song.wav</name>
            <duration>300</duration>
            <rate><timebase>30</timebase><ntsc>FALSE</ntsc></rate>
            <start>-1</start><end>160</end><in>63</in><out>181</out>
            <file id="fa"/>
            <sourcetrack><mediatype>audio</mediatype><trackindex>1</trackindex></sourcetrack>
            <filter><effect><effectid>audiolevels</effectid>
              <parameter><parameterid>level</parameterid><value>1</value>
                <keyframe><when>80</when><value>0.251189</value></keyframe>
                <keyframe><when>120</when><value>1</value></keyframe>
              </parameter>
            </effect></filter>
          </clipitem>
        </track>
      </audio>
    </media>
  </sequence>
</xmeml>"#;

        let ir = fcp7_parser::parse_fcp7_xml(xml, &[]).expect("parse audio xml");
        let trk = &ir.sequences[0].audio_tracks[0];
        assert_eq!(trk.transitions.len(), 1);
        assert_eq!(trk.transitions[0].name, "Constant Power");
        assert_eq!(trk.clips[0].end_frame, 42);
        assert_eq!(trk.clips[1].start_frame, 42);
        assert_eq!(trk.clips[1].in_frame, 68);
        assert_eq!(trk.clips[1].level_keyframes.len(), 2);

        let emitted = emit_prproj(&ir, &EmitOptions::default()).expect("emit & validate audio");
        assert!(emitted.xml.contains("<AudioTransitionTrackItem"));
        assert!(emitted.xml.contains("<MatchName>Constant Power</MatchName>"));
        assert!(emitted.xml.contains("<TailTransition"));
        assert!(emitted.xml.contains("<HeadTransition"));
        assert!(emitted.xml.contains("0.0446684")); // -12 dB scaled to Premiere headroom
    }

    #[test]
    fn converts_otio_timeline_with_gaps_transitions_and_timewarp() {
        let otio = r#"{
          "OTIO_SCHEMA": "Timeline.1",
          "name": "OTIO Rough Cut",
          "global_start_time": {"OTIO_SCHEMA": "RationalTime.1", "rate": 24.0, "value": 86400.0},
          "metadata": {
            "Resolve_OTIO": {
              "Timeline Resolution Width": 3840,
              "Timeline Resolution Height": 2160
            }
          },
          "tracks": {
            "OTIO_SCHEMA": "Stack.1",
            "markers": [
              {
                "OTIO_SCHEMA": "Marker.2",
                "name": "Check Cut",
                "comment": "OTIO marker",
                "marked_range": {
                  "OTIO_SCHEMA": "TimeRange.1",
                  "start_time": {"OTIO_SCHEMA": "RationalTime.1", "rate": 24.0, "value": 48.0},
                  "duration": {"OTIO_SCHEMA": "RationalTime.1", "rate": 24.0, "value": 0.0}
                }
              }
            ],
            "children": [
              {
                "OTIO_SCHEMA": "Track.1",
                "name": "V1",
                "kind": "Video",
                "children": [
                  {
                    "OTIO_SCHEMA": "Clip.1",
                    "name": "A001.mov",
                    "source_range": {
                      "OTIO_SCHEMA": "TimeRange.1",
                      "start_time": {"OTIO_SCHEMA": "RationalTime.1", "rate": 24.0, "value": 10.0},
                      "duration": {"OTIO_SCHEMA": "RationalTime.1", "rate": 24.0, "value": 48.0}
                    },
                    "media_references": {
                      "DEFAULT_MEDIA": {
                        "OTIO_SCHEMA": "ExternalReference.1",
                        "target_url": "file:///media/sample/A001.mov",
                        "available_range": {
                          "OTIO_SCHEMA": "TimeRange.1",
                          "start_time": {"OTIO_SCHEMA": "RationalTime.1", "rate": 24.0, "value": 0.0},
                          "duration": {"OTIO_SCHEMA": "RationalTime.1", "rate": 24.0, "value": 240.0}
                        }
                      }
                    },
                    "active_media_reference_key": "DEFAULT_MEDIA"
                  },
                  {
                    "OTIO_SCHEMA": "Transition.1",
                    "name": "Cross Dissolve",
                    "transition_type": "SMPTE_Dissolve",
                    "in_offset": {"OTIO_SCHEMA": "RationalTime.1", "rate": 24.0, "value": 6.0},
                    "out_offset": {"OTIO_SCHEMA": "RationalTime.1", "rate": 24.0, "value": 6.0}
                  },
                  {
                    "OTIO_SCHEMA": "Clip.1",
                    "name": "A002.mov",
                    "source_range": {
                      "OTIO_SCHEMA": "TimeRange.1",
                      "start_time": {"OTIO_SCHEMA": "RationalTime.1", "rate": 24.0, "value": 0.0},
                      "duration": {"OTIO_SCHEMA": "RationalTime.1", "rate": 24.0, "value": 72.0}
                    },
                    "effects": [
                      {"OTIO_SCHEMA": "LinearTimeWarp.1", "time_scalar": 0.5}
                    ],
                    "media_reference": {
                      "OTIO_SCHEMA": "ExternalReference.1",
                      "target_url": "file:///media/sample/A002.mov"
                    }
                  }
                ]
              },
              {
                "OTIO_SCHEMA": "Track.1",
                "name": "A1",
                "kind": "Audio",
                "children": [
                  {
                    "OTIO_SCHEMA": "Gap.1",
                    "source_range": {
                      "OTIO_SCHEMA": "TimeRange.1",
                      "start_time": {"OTIO_SCHEMA": "RationalTime.1", "rate": 24.0, "value": 0.0},
                      "duration": {"OTIO_SCHEMA": "RationalTime.1", "rate": 24.0, "value": 24.0}
                    }
                  },
                  {
                    "OTIO_SCHEMA": "Clip.1",
                    "name": "music.wav",
                    "source_range": {
                      "OTIO_SCHEMA": "TimeRange.1",
                      "start_time": {"OTIO_SCHEMA": "RationalTime.1", "rate": 24.0, "value": 0.0},
                      "duration": {"OTIO_SCHEMA": "RationalTime.1", "rate": 24.0, "value": 96.0}
                    },
                    "media_reference": {
                      "OTIO_SCHEMA": "ExternalReference.1",
                      "target_url": "file:///media/sample/music.wav"
                    }
                  }
                ]
              }
            ]
          }
        }"#;

        let ir = otio_parser::parse_otio_json(otio, &[]).expect("parse otio");
        assert_eq!(ir.sequences.len(), 1);
        let seq = &ir.sequences[0];
        assert_eq!(seq.width, 3840);
        assert_eq!(seq.height, 2160);
        assert_eq!(seq.video_tracks[0].clips.len(), 2);
        assert_eq!(seq.video_tracks[0].transitions.len(), 1);
        assert_eq!(seq.audio_tracks[0].clips[0].start_frame, 24);
        assert_eq!(seq.markers.len(), 1);

        let emitted = emit_prproj(&ir, &EmitOptions::default()).expect("emit & validate otio");
        assert!(emitted.xml.contains("0,0,3840,2160"));
        assert!(emitted.xml.contains("10584000000")); // 24 fps
        assert!(emitted.xml.contains("<PlaybackSpeed>0.500000</PlaybackSpeed>"));
        assert!(emitted.xml.contains("Check Cut"));
    }

    #[test]
    fn converts_fcp7_nested_sequence_and_speed_ramp() {
        let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<xmeml version="5">
  <sequence id="main-seq">
    <name>Main Timeline</name>
    <duration>220</duration>
    <rate><timebase>30</timebase><ntsc>FALSE</ntsc></rate>
    <media>
      <video>
        <format><samplecharacteristics><width>1920</width><height>1080</height></samplecharacteristics></format>
        <track>
          <clipitem id="nest-v1">
            <name>Nested Sequence 01</name>
            <duration>100</duration>
            <rate><timebase>30</timebase><ntsc>FALSE</ntsc></rate>
            <start>0</start><end>100</end><in>0</in><out>100</out>
            <sequence id="inner-seq">
              <name>Nested Sequence 01</name>
              <duration>100</duration>
              <rate><timebase>30</timebase><ntsc>FALSE</ntsc></rate>
              <media>
                <video>
                  <format><samplecharacteristics><width>1920</width><height>1080</height></samplecharacteristics></format>
                  <track>
                    <clipitem id="inner-c1">
                      <name>a.mp4</name>
                      <duration>300</duration>
                      <rate><timebase>30</timebase><ntsc>FALSE</ntsc></rate>
                      <start>0</start><end>100</end><in>0</in><out>100</out>
                      <file id="f-a">
                        <name>a.mp4</name>
                        <pathurl>file:///media/sample/a.mp4</pathurl>
                        <rate><timebase>30</timebase><ntsc>FALSE</ntsc></rate>
                        <duration>300</duration>
                        <media><video><samplecharacteristics><width>1920</width><height>1080</height></samplecharacteristics></video></media>
                      </file>
                    </clipitem>
                  </track>
                </video>
                <audio><track/></audio>
              </media>
            </sequence>
          </clipitem>
          <clipitem id="ramp-v1">
            <name>c.mp4</name>
            <duration>152</duration>
            <rate><timebase>30</timebase><ntsc>FALSE</ntsc></rate>
            <start>100</start><end>152</end><in>99</in><out>151</out>
            <file id="f-c">
              <name>c.mp4</name>
              <pathurl>file:///media/sample/c.mp4</pathurl>
              <rate><timebase>60</timebase><ntsc>FALSE</ntsc></rate>
              <duration>600</duration>
              <media><video><samplecharacteristics><width>1920</width><height>1080</height></samplecharacteristics></video></media>
            </file>
            <filter>
              <effect>
                <name>Time Remap</name>
                <effectid>timeremap</effectid>
                <parameter><parameterid>variablespeed</parameterid><value>1</value></parameter>
                <parameter><parameterid>speed</parameterid><value>196.961</value></parameter>
                <parameter><parameterid>graphdict</parameterid>
                  <keyframe><when>0</when><value>0</value></keyframe>
                  <keyframe><when>99</when><value>236.077</value></keyframe>
                  <keyframe><when>112</when><value>269</value></keyframe>
                  <keyframe><when>130</when><value>278</value></keyframe>
                  <keyframe><when>152</when><value>300</value></keyframe>
                </parameter>
              </effect>
            </filter>
          </clipitem>
        </track>
      </video>
      <audio><track/></audio>
    </media>
  </sequence>
</xmeml>"#;

        let ir = fcp7_parser::parse_fcp7_xml(xml, &[]).expect("parse nested + speed ramp xml");
        assert_eq!(ir.sequences.len(), 2);
        let main = ir.sequences.iter().find(|s| s.id == "main-seq").unwrap();
        assert_eq!(
            main.video_tracks[0].clips[0].nested_sequence_id.as_deref(),
            Some("inner-seq")
        );
        assert_eq!(main.video_tracks[0].clips[1].time_remap_keyframes.len(), 5);

        let emitted = emit_prproj(&ir, &EmitOptions::default()).expect("emit nested + ramp");
        assert!(emitted.xml.contains("<TimeRemapping ObjectID="));
        assert!(emitted.xml.contains("<TimeComponentParam ObjectID="));
        assert!(emitted.xml.contains("948326400000,8.9666666666666668,6,0,0,0,0,0;"));
        assert!(emitted.xml.contains("<Name>Nested Sequence 01</Name>"));
    }

    #[test]
    fn converts_otio_compound_clip_and_speed_ramp() {
        let otio = r#"{
          "OTIO_SCHEMA": "Timeline.1",
          "name": "Resolve OTIO Full",
          "global_start_time": {"OTIO_SCHEMA": "RationalTime.1", "rate": 30.0, "value": 108000.0},
          "tracks": {
            "OTIO_SCHEMA": "Stack.1",
            "children": [
              {
                "OTIO_SCHEMA": "Track.1",
                "name": "Video 1",
                "kind": "Video",
                "children": [
                  {
                    "OTIO_SCHEMA": "Stack.1",
                    "name": "Compound Clip 1",
                    "metadata": {"Resolve_OTIO": {"Sequence Fps": 30.0, "Sequence ID": "{comp-1}"}},
                    "source_range": {
                      "OTIO_SCHEMA": "TimeRange.1",
                      "start_time": {"OTIO_SCHEMA": "RationalTime.1", "rate": 30.0, "value": 0.0},
                      "duration": {"OTIO_SCHEMA": "RationalTime.1", "rate": 30.0, "value": 60.0}
                    },
                    "children": [
                      {
                        "OTIO_SCHEMA": "Track.1",
                        "kind": "Video",
                        "children": [
                          {
                            "OTIO_SCHEMA": "Clip.2",
                            "name": "inner.mp4",
                            "source_range": {
                              "OTIO_SCHEMA": "TimeRange.1",
                              "start_time": {"OTIO_SCHEMA": "RationalTime.1", "rate": 30.0, "value": 0.0},
                              "duration": {"OTIO_SCHEMA": "RationalTime.1", "rate": 30.0, "value": 60.0}
                            },
                            "media_references": {
                              "DEFAULT_MEDIA": {
                                "OTIO_SCHEMA": "ExternalReference.1",
                                "target_url": "/media/sample/inner.mp4",
                                "available_range": {
                                  "OTIO_SCHEMA": "TimeRange.1",
                                  "start_time": {"OTIO_SCHEMA": "RationalTime.1", "rate": 30.0, "value": 0.0},
                                  "duration": {"OTIO_SCHEMA": "RationalTime.1", "rate": 30.0, "value": 300.0}
                                }
                              }
                            },
                            "active_media_reference_key": "DEFAULT_MEDIA"
                          }
                        ]
                      }
                    ]
                  },
                  {
                    "OTIO_SCHEMA": "Clip.2",
                    "name": "ramp.mp4",
                    "source_range": {
                      "OTIO_SCHEMA": "TimeRange.1",
                      "start_time": {"OTIO_SCHEMA": "RationalTime.1", "rate": 30.0, "value": 236.0769230769231},
                      "duration": {"OTIO_SCHEMA": "RationalTime.1", "rate": 30.0, "value": 52.0}
                    },
                    "effects": [
                      {
                        "OTIO_SCHEMA": "TimeEffect.1",
                        "metadata": {
                          "Resolve_OTIO": {
                            "Key Frames": [
                              [0.0, 0.0, false, 0.0, 0.0, 0.0, 0.0],
                              [3.7602150537634406, 8.966666666666667, false, 0.0, 0.0, 0.0, 0.0],
                              [4.36021505376344, 9.266666666666666, false, 0.0, 0.0, 0.0, 0.0],
                              [5.06021505376344, 9.966666666666667, false, 0.0, 0.0, 0.0, 0.0]
                            ],
                            "Speed Ratio": 1.9696
                          }
                        }
                      }
                    ],
                    "media_references": {
                      "DEFAULT_MEDIA": {
                        "OTIO_SCHEMA": "ExternalReference.1",
                        "target_url": "/media/sample/ramp.mp4",
                        "available_range": {
                          "OTIO_SCHEMA": "TimeRange.1",
                          "start_time": {"OTIO_SCHEMA": "RationalTime.1", "rate": 60.0, "value": 0.0},
                          "duration": {"OTIO_SCHEMA": "RationalTime.1", "rate": 60.0, "value": 600.0}
                        }
                      }
                    },
                    "active_media_reference_key": "DEFAULT_MEDIA"
                  }
                ]
              }
            ]
          }
        }"#;

        let ir = otio_parser::parse_otio_json(otio, &[]).expect("parse otio compound + ramp");
        assert_eq!(ir.sequences.len(), 2);
        let main = &ir.sequences[0];
        assert!(main.video_tracks[0].clips[0].nested_sequence_id.is_some());
        let ramp = &main.video_tracks[0].clips[1];
        assert_eq!(ramp.in_frame, 99);
        assert_eq!(ramp.out_frame, 151);
        assert_eq!(ramp.time_remap_keyframes.len(), 5);

        let emitted = emit_prproj(&ir, &EmitOptions::default()).expect("emit otio compound + ramp");
        assert!(emitted.xml.contains("<TimeRemapping ObjectID="));
        assert!(emitted.xml.contains("<Name>Compound Clip 1</Name>"));
    }

    #[test]
    fn converts_crop_blend_flip_ease_freeze_label_adj_layer_and_srt_captions() {
        let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<xmeml version="5">
  <sequence id="mega-seq">
    <name>Mega v0.3</name>
    <duration>200</duration>
    <rate><timebase>30</timebase><ntsc>FALSE</ntsc></rate>
    <media>
      <video>
        <format><samplecharacteristics><width>1920</width><height>1080</height></samplecharacteristics></format>
        <track>
          <clipitem id="c1">
            <name>a.mp4</name>
            <duration>300</duration>
            <rate><timebase>30</timebase><ntsc>FALSE</ntsc></rate>
            <start>0</start><end>90</end><in>0</in><out>90</out>
            <file id="fa">
              <name>a.mp4</name>
              <pathurl>file:///media/sample/a.mp4</pathurl>
              <rate><timebase>30</timebase><ntsc>FALSE</ntsc></rate>
              <duration>300</duration>
              <media><video><samplecharacteristics><width>1920</width><height>1080</height></samplecharacteristics></video></media>
            </file>
            <compositemode>screen</compositemode>
            <labels><label2>Orange</label2></labels>
            <filter><effect><effectid>basic</effectid>
              <parameter><parameterid>scale</parameterid><value>100</value>
                <keyframe><when>10</when><value>100</value><outbez><horiz>8</horiz><vert>0</vert></outbez></keyframe>
                <keyframe><when>40</when><value>120</value><inbez><horiz>8</horiz><vert>3.14</vert></inbez></keyframe>
              </parameter>
            </effect></filter>
            <filter><effect><effectid>crop</effectid>
              <parameter><parameterid>left</parameterid><value>20</value></parameter>
              <parameter><parameterid>top</parameterid><value>10</value></parameter>
              <parameter><parameterid>right</parameterid><value>0</value></parameter>
              <parameter><parameterid>bottom</parameterid><value>0</value></parameter>
            </effect></filter>
            <filter><effect><effectid>flop</effectid></effect></filter>
          </clipitem>
          <clipitem id="c2">
            <name>a.mp4</name>
            <duration>300</duration>
            <rate><timebase>30</timebase><ntsc>FALSE</ntsc></rate>
            <start>90</start><end>150</end><in>90</in><out>150</out>
            <file id="fa"/>
            <filter><effect><effectid>timeremap</effectid>
              <parameter><parameterid>speed</parameterid><value>0</value></parameter>
              <parameter><parameterid>variablespeed</parameterid><value>0</value></parameter>
              <parameter><parameterid>graphdict</parameterid>
                <keyframe><when>0</when><value>90</value></keyframe>
                <keyframe><when>150</when><value>90</value></keyframe>
              </parameter>
            </effect></filter>
          </clipitem>
        </track>
        <track>
          <clipitem id="adj1">
            <name>Adjustment Clip</name>
            <duration>60</duration>
            <rate><timebase>30</timebase><ntsc>FALSE</ntsc></rate>
            <start>30</start><end>90</end><in>0</in><out>60</out>
            <file id="fadj"><name>Adjustment Clip</name><pathurl></pathurl></file>
          </clipitem>
        </track>
      </video>
      <audio><track/></audio>
    </media>
  </sequence>
</xmeml>"#;

        let mut ir = fcp7_parser::parse_fcp7_xml(xml, &[]).expect("parse mega xml");
        ir.sequences[0].captions = srt_parser::parse_srt(
            "1\n00:00:01,000 --> 00:00:03,500\nMerhaba dünya\n",
        );

        let emitted = emit_prproj(&ir, &EmitOptions::default()).expect("emit & validate mega");
        assert!(emitted.xml.contains("<MatchName>AE.ADBE AECrop</MatchName>"));
        assert!(emitted.xml.contains("<MatchName>AE.ADBE Horizontal Flip</MatchName>"));
        assert!(emitted.xml.contains("<CurrentValue>22</CurrentValue>")); // Screen blend mode
        assert!(emitted.xml.contains("5,0,0,0.33333333333333331,0,0.33333333333333331;")); // Easy Ease
        assert!(emitted.xml.contains("<asl.clip.label.name>BE.Prefs.LabelColors.9</asl.clip.label.name>"));
        assert!(emitted.xml.contains("<IsAdjustmentLayer>true</IsAdjustmentLayer>"));
        assert!(emitted.xml.contains("<AdjustmentLayer>true</AdjustmentLayer>"));
        assert!(emitted.xml.contains("<CaptionDataClipTrack"));
        assert!(emitted.xml.contains("<CaptionDataClipTrackItem"));
        assert!(emitted.xml.contains("<TimeRemapping ObjectID="));
    }

    #[test]
    fn converts_fcpxml_with_compound_clip_and_effects() {
        let fcpxml = r#"<?xml version="1.0" encoding="UTF-8"?>
<fcpxml version="1.10">
  <resources>
    <format id="r1" frameDuration="1001/24000s" width="1920" height="1080"/>
    <asset id="r2" name="shot_a.mov" src="file:///media/sample/shot_a.mov" start="0s" duration="10s" hasVideo="1" hasAudio="1" audioChannels="2" audioRate="48000" format="r1"/>
    <media id="r3" name="Compound Intro">
      <sequence format="r1" duration="4s" tcStart="0s">
        <spine>
          <asset-clip name="shot_a.mov" ref="r2" offset="0s" start="1s" duration="4s"/>
        </spine>
      </sequence>
    </media>
  </resources>
  <library>
    <event name="Edit">
      <project name="FCPXML Cut">
        <sequence format="r1" duration="8s" tcStart="3600s" tcFormat="NDF">
          <spine>
            <ref-clip name="Compound Intro" ref="r3" offset="3600s" duration="4s"/>
            <asset-clip name="shot_a.mov" ref="r2" offset="3604s" start="2s" duration="4s">
              <adjust-transform scale="-1.2 1.2" position="10 -5" rotation="5"/>
              <adjust-crop><trim-rect left="15" top="5" right="0" bottom="0"/></adjust-crop>
              <adjust-blend mode="screen" amount="0.8"/>
              <adjust-volume amount="-6dB"/>
            </asset-clip>
          </spine>
        </sequence>
      </project>
    </event>
  </library>
</fcpxml>"#;

        let ir = fcpxml_parser::parse_fcpxml(fcpxml, &[]).expect("parse fcpxml");
        assert_eq!(ir.sequences.len(), 2);
        let main = &ir.sequences[0];
        assert!(main.video_tracks[0].clips[0].nested_sequence_id.is_some());
        let c2 = &main.video_tracks[0].clips[1];
        assert!(c2.flip_horizontal);
        assert!((c2.crop.left - 15.0).abs() < 1e-4);
        assert_eq!(c2.blend_mode.as_deref(), Some("screen"));

        let emitted = emit_prproj(&ir, &EmitOptions::default()).expect("emit & validate fcpxml");
        assert!(emitted.xml.contains("<Name>Compound Intro</Name>"));
        assert!(emitted.xml.contains("<MatchName>AE.ADBE Horizontal Flip</MatchName>"));
        assert!(emitted.xml.contains("<MatchName>AE.ADBE AECrop</MatchName>"));
    }

    #[test]
    fn refuses_overwrite_by_default_and_disambiguates_batch_outputs() {
        let tmp_dir = std::env::temp_dir().join(format!(
            "xml2pr_overwrite_test_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&tmp_dir);
        std::fs::create_dir_all(&tmp_dir).unwrap();

        let src_xml = fixtures_dir().join("resolve_xml/02_resolve_roughcut.xml");
        let client_xml = tmp_dir.join("Client.xml");
        let client_otio = tmp_dir.join("Client.otio");
        let existing_prproj = tmp_dir.join("Client.prproj");
        std::fs::copy(&src_xml, &client_xml).unwrap();
        std::fs::write(&client_otio, "{}").unwrap();
        std::fs::write(&existing_prproj, b"DO_NOT_OVERWRITE_PREMIERE_PROJECT").unwrap();

        // 1. Default ConvertOptions (overwrite: false) MUST refuse overwriting Client.prproj
        let err = convert_file(&client_xml, &existing_prproj, &ConvertOptions::default())
            .expect_err("must refuse overwriting existing .prproj");
        assert!(matches!(err, Error::OutputExists(_)));
        assert_eq!(
            std::fs::read(&existing_prproj).unwrap(),
            b"DO_NOT_OVERWRITE_PREMIERE_PROJECT"
        );

        // 2. Batch planning for Client.xml + Client.otio in same dir disambiguates by extension
        //    and avoids touching existing Client.prproj
        let planned = plan_batch_output_paths(
            &[client_xml.clone(), client_otio.clone()],
            None,
            true,
        );
        assert_eq!(planned[0], tmp_dir.join("Client_xml.prproj"));
        assert_eq!(planned[1], tmp_dir.join("Client_otio.prproj"));

        // 3. Single-file non-colliding resolver skips existing Client.prproj
        let safe = resolve_non_colliding_output_path(&existing_prproj, &HashSet::new());
        assert_eq!(safe, tmp_dir.join("Client_1.prproj"));

        // 4. Explicit overwrite: true replaces the target file
        let force_opts = ConvertOptions {
            overwrite: true,
            ..Default::default()
        };
        let report = convert_file(&client_xml, &existing_prproj, &force_opts)
            .expect("overwrite: true should succeed");
        assert!(report.output_bytes > 100);

        let _ = std::fs::remove_dir_all(&tmp_dir);
    }

    #[test]
    fn warns_on_mixed_and_uniform_audio_pan_and_keeps_mixed_track_centered() {
        let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<xmeml version="5">
  <sequence id="pan-seq">
    <name>Pan Test</name>
    <duration>180</duration>
    <rate><timebase>30</timebase><ntsc>FALSE</ntsc></rate>
    <media>
      <video><track/></video>
      <audio>
        <track>
          <clipitem id="a1">
            <name>dialogue.wav</name><duration>180</duration>
            <rate><timebase>30</timebase><ntsc>FALSE</ntsc></rate>
            <start>0</start><end>60</end><in>0</in><out>60</out>
            <file id="fa1"><name>dialogue.wav</name><pathurl>file:///media/dialogue.wav</pathurl></file>
          </clipitem>
          <clipitem id="a2">
            <name>sfx.wav</name><duration>180</duration>
            <rate><timebase>30</timebase><ntsc>FALSE</ntsc></rate>
            <start>60</start><end>120</end><in>0</in><out>60</out>
            <file id="fa2"><name>sfx.wav</name><pathurl>file:///media/sfx.wav</pathurl></file>
            <filter><effect><effectid>audiopan</effectid><parameter><parameterid>pan</parameterid><value>-1</value></parameter></effect></filter>
          </clipitem>
          <clipitem id="a3">
            <name>music.wav</name><duration>180</duration>
            <rate><timebase>30</timebase><ntsc>FALSE</ntsc></rate>
            <start>120</start><end>180</end><in>0</in><out>60</out>
            <file id="fa3"><name>music.wav</name><pathurl>file:///media/music.wav</pathurl></file>
            <filter><effect><effectid>audiopan</effectid><parameter><parameterid>pan</parameterid><value>1</value></parameter></effect></filter>
          </clipitem>
        </track>
        <track>
          <clipitem id="b1">
            <name>left_only.wav</name><duration>180</duration>
            <rate><timebase>30</timebase><ntsc>FALSE</ntsc></rate>
            <start>0</start><end>60</end><in>0</in><out>60</out>
            <file id="fb1"><name>left_only.wav</name><pathurl>file:///media/left_only.wav</pathurl></file>
            <filter><effect><effectid>audiopan</effectid><parameter><parameterid>pan</parameterid><value>-0.5</value></parameter></effect></filter>
          </clipitem>
        </track>
      </audio>
    </media>
  </sequence>
</xmeml>"#;

        let ir = fcp7_parser::parse_fcp7_xml(xml, &[]).expect("parse pan xml");
        let report = summarize_ir(&ir, 0, 0);

        // Track A1 has mixed pan (0.0, -1.0, +1.0) -> must keep centered (0.0) and warn
        let (a1_pan, a1_warn) =
            prproj_writer::resolve_audio_track_pan("Pan Test", 0, &ir.sequences[0].audio_tracks[0]);
        assert!((a1_pan - 0.0).abs() < 1e-6);
        assert_eq!(a1_warn.unwrap().code, "AUDIO_PAN_MIXED_CLIPS");

        // Track A2 has uniform pan (-0.5) -> applies -0.5 and emits AUDIO_PAN_TRACK_LEVEL
        let (a2_pan, a2_warn) =
            prproj_writer::resolve_audio_track_pan("Pan Test", 1, &ir.sequences[0].audio_tracks[1]);
        assert!((a2_pan - (-0.5)).abs() < 1e-6);
        assert_eq!(a2_warn.unwrap().code, "AUDIO_PAN_TRACK_LEVEL");

        // Both warnings surface in ConversionReport
        assert!(report.warnings.iter().any(|w| w.code == "AUDIO_PAN_MIXED_CLIPS"));
        assert!(report.warnings.iter().any(|w| w.code == "AUDIO_PAN_TRACK_LEVEL"));
    }

    #[test]
    fn warns_when_otio_and_fcpxml_non_dissolve_transitions_fallback() {
        let otio = r#"{
          "OTIO_SCHEMA": "Timeline.1",
          "name": "Wipe OTIO",
          "tracks": {
            "OTIO_SCHEMA": "Stack.1",
            "children": [
              {
                "OTIO_SCHEMA": "Track.1",
                "kind": "Video",
                "children": [
                  {
                    "OTIO_SCHEMA": "Clip.2",
                    "name": "a.mp4",
                    "source_range": {"OTIO_SCHEMA": "TimeRange.1", "start_time": {"OTIO_SCHEMA": "RationalTime.1", "rate": 30.0, "value": 0.0}, "duration": {"OTIO_SCHEMA": "RationalTime.1", "rate": 30.0, "value": 60.0}},
                    "media_references": {"DEFAULT_MEDIA": {"OTIO_SCHEMA": "ExternalReference.1", "target_url": "/media/a.mp4"}},
                    "active_media_reference_key": "DEFAULT_MEDIA"
                  },
                  {
                    "OTIO_SCHEMA": "Transition.1",
                    "name": "Edge Wipe",
                    "transition_type": "Custom_Transition",
                    "in_offset": {"OTIO_SCHEMA": "RationalTime.1", "rate": 30.0, "value": 10.0},
                    "out_offset": {"OTIO_SCHEMA": "RationalTime.1", "rate": 30.0, "value": 10.0}
                  },
                  {
                    "OTIO_SCHEMA": "Clip.2",
                    "name": "b.mp4",
                    "source_range": {"OTIO_SCHEMA": "TimeRange.1", "start_time": {"OTIO_SCHEMA": "RationalTime.1", "rate": 30.0, "value": 0.0}, "duration": {"OTIO_SCHEMA": "RationalTime.1", "rate": 30.0, "value": 60.0}},
                    "media_references": {"DEFAULT_MEDIA": {"OTIO_SCHEMA": "ExternalReference.1", "target_url": "/media/b.mp4"}},
                    "active_media_reference_key": "DEFAULT_MEDIA"
                  }
                ]
              }
            ]
          }
        }"#;
        let otio_ir = otio_parser::parse_otio_json(otio, &[]).expect("parse otio wipe");
        assert!(otio_ir.warnings.iter().any(|w| w.code == "TRANSITION_FALLBACK" && w.message.contains("Edge Wipe")));

        let fcpxml = r#"<?xml version="1.0" encoding="UTF-8"?>
<fcpxml version="1.10">
  <resources>
    <format id="r1" frameDuration="1001/30000s" width="1920" height="1080"/>
    <asset id="r2" name="a.mov" src="file:///media/a.mov" start="0s" duration="10s" hasVideo="1" format="r1"/>
  </resources>
  <library><event name="E"><project name="P"><sequence format="r1" duration="6s" tcStart="0s">
    <spine>
      <asset-clip name="a" ref="r2" offset="0s" duration="3s"/>
      <transition name="Slide" offset="2.5s" duration="1s"/>
      <asset-clip name="b" ref="r2" offset="3s" duration="3s"/>
    </spine>
  </sequence></project></event></library>
</fcpxml>"#;
        let fcpxml_ir = fcpxml_parser::parse_fcpxml(fcpxml, &[]).expect("parse fcpxml slide");
        assert!(fcpxml_ir.warnings.iter().any(|w| w.code == "TRANSITION_FALLBACK" && w.message.contains("Slide")));
    }

    #[test]
    fn round_trips_roughcut_xml_to_prproj_and_back_to_fcp7_xml() {
        let xml_path = fixtures_dir().join("resolve_xml/02_resolve_roughcut.xml");
        let orig_ir = parse_timeline_file(&xml_path, &[]).expect("parse original roughcut");
        let emitted = emit_prproj(&orig_ir, &EmitOptions::default()).expect("emit prproj");

        // Parse the generated GZip .prproj back into IR
        let parsed_ir =
            prproj_parser::parse_prproj_bytes(&emitted.gzipped, "Roughcut", &[])
                .expect("parse prproj back");
        assert_eq!(parsed_ir.sequences.len(), orig_ir.sequences.len());
        assert_eq!(parsed_ir.media.len(), orig_ir.media.len());

        let orig_seq = &orig_ir.sequences[0];
        let back_seq = &parsed_ir.sequences[0];
        assert_eq!(back_seq.width, orig_seq.width);
        assert_eq!(back_seq.height, orig_seq.height);
        assert_eq!(back_seq.frame_rate, orig_seq.frame_rate);
        assert_eq!(
            back_seq.video_tracks.iter().map(|t| t.clips.len()).sum::<usize>(),
            orig_seq.video_tracks.iter().map(|t| t.clips.len()).sum::<usize>()
        );
        assert_eq!(
            back_seq.audio_tracks.iter().map(|t| t.clips.len()).sum::<usize>(),
            orig_seq.audio_tracks.iter().map(|t| t.clips.len()).sum::<usize>()
        );
        assert_eq!(
            back_seq.video_tracks[0].transitions.len(),
            orig_seq.video_tracks[0].transitions.len()
        );

        // Emit Resolve-ready FCP 7 XML and re-parse with fcp7_parser to verify well-formedness
        let fcp7_xml = fcp7_writer::emit_fcp7_xml(&parsed_ir);
        assert!(fcp7_xml.contains("<xmeml version=\"5\">"));
        let reparsed = fcp7_parser::parse_fcp7_xml(&fcp7_xml, &[])
            .expect("reparse emitted FCP 7 XML");
        assert_eq!(reparsed.sequences.len(), 1);
        assert_eq!(reparsed.sequences[0].video_tracks[0].transitions.len(), 1);
        assert_eq!(
            reparsed.sequences[0]
                .video_tracks
                .iter()
                .map(|t| t.clips.len())
                .sum::<usize>(),
            4
        );
    }

    #[test]
    fn round_trips_10_sequence_multi_fps_prproj_to_fcp7_xml() {
        let xml_path = fixtures_dir().join("resolve_xml/probe_all_specs.xml");
        let orig_ir = parse_timeline_file(&xml_path, &[]).expect("parse all_specs");
        let emitted = emit_prproj(&orig_ir, &EmitOptions::default()).expect("emit prproj");

        let parsed_ir =
            prproj_parser::parse_prproj_bytes(&emitted.gzipped, "AllSpecs", &[])
                .expect("parse 10-seq prproj");
        assert_eq!(parsed_ir.sequences.len(), 10);
        assert_eq!(parsed_ir.bins.len(), 3);

        let fcp7_xml = fcp7_writer::emit_fcp7_xml(&parsed_ir);
        let reparsed = fcp7_parser::parse_fcp7_xml(&fcp7_xml, &[])
            .expect("reparse 10-seq emitted FCP 7 XML");
        assert_eq!(reparsed.sequences.len(), 10);
    }

    #[test]
    fn converts_prproj_file_to_xml_with_sidecar_srt_and_overwrite_protection() {
        let tmp_dir = std::env::temp_dir().join(format!(
            "xml2pr_reverse_test_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&tmp_dir);
        std::fs::create_dir_all(&tmp_dir).unwrap();

        let src_xml = fixtures_dir().join("resolve_xml/02_resolve_roughcut.xml");
        let prproj_path = tmp_dir.join("ClientEdit.prproj");
        let srt_in = tmp_dir.join("ClientEdit_in.srt");
        std::fs::write(
            &srt_in,
            "1\n00:00:01,000 --> 00:00:03,000\nMerhaba Resolve\n",
        )
        .unwrap();

        let opts_to_pr = ConvertOptions {
            srt_path: Some(srt_in),
            ..Default::default()
        };
        convert_file(&src_xml, &prproj_path, &opts_to_pr).expect("create prproj with captions");

        // Now convert .prproj -> .xml (Resolve)
        let out_xml = tmp_dir.join("ClientEdit.xml");
        let report = convert_file(&prproj_path, &out_xml, &ConvertOptions::default())
            .expect("convert prproj to xml");
        assert!(report.output_bytes > 500);
        assert!(out_xml.is_file());

        // Verify overwrite protection applies in reverse direction too!
        let err = convert_file(&prproj_path, &out_xml, &ConvertOptions::default())
            .expect_err("must refuse overwriting existing .xml");
        assert!(matches!(err, Error::OutputExists(_)));

        // Verify sidecar .srt was extracted alongside .xml!
        let out_srt = tmp_dir.join("ClientEdit.srt");
        let srt_content = std::fs::read_to_string(&out_srt).unwrap();
        assert!(srt_content.contains("Merhaba Resolve"));

        // Replacing the .xml must not touch a different .srt that is already there
        std::fs::write(&out_srt, "my own subtitles").unwrap();
        let force = ConvertOptions {
            overwrite: true,
            ..Default::default()
        };
        let report = convert_file(&prproj_path, &out_xml, &force).expect("overwrite xml");
        assert_eq!(
            std::fs::read_to_string(&out_srt).unwrap(),
            "my own subtitles"
        );
        let renamed = std::fs::read_to_string(tmp_dir.join("ClientEdit_1.srt")).unwrap();
        assert!(renamed.contains("Merhaba Resolve"));
        assert!(report.warnings.iter().any(|w| w.code == "SRT_RENAMED"));

        let _ = std::fs::remove_dir_all(&tmp_dir);
    }

    #[test]
    fn exports_one_srt_per_captioned_sequence() {
        let tmp_dir =
            std::env::temp_dir().join(format!("xml2pr_multi_srt_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp_dir);
        std::fs::create_dir_all(&tmp_dir).unwrap();

        let src = fixtures_dir().join("resolve_xml/probe_all_specs.xml");
        let mut ir = parse_timeline_file(&src, &[]).unwrap();
        for (i, name) in ["Intro: A/B", "Outro"].into_iter().enumerate() {
            ir.sequences[i].name = name.to_string();
            ir.sequences[i].captions = vec![ir::CaptionCueIr {
                start_secs: 1.0,
                end_secs: 2.0,
                text: format!("caption {name}"),
            }];
        }
        let prproj = tmp_dir.join("Multi.prproj");
        let emitted = emit_prproj(&ir, &EmitOptions::default()).unwrap();
        std::fs::write(&prproj, &emitted.gzipped).unwrap();

        let out_xml = tmp_dir.join("Multi.xml");
        convert_file(&prproj, &out_xml, &ConvertOptions::default()).unwrap();
        let read = |n: &str| std::fs::read_to_string(tmp_dir.join(n)).unwrap();
        assert!(read("Multi_Intro_ A_B.srt").contains("caption Intro: A/B"));
        assert!(read("Multi_Outro.srt").contains("caption Outro"));

        let _ = std::fs::remove_dir_all(&tmp_dir);
    }

    #[test]
    fn reads_sibling_srt_that_is_not_utf8_and_warns() {
        let tmp_dir =
            std::env::temp_dir().join(format!("xml2pr_srt_encoding_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp_dir);
        std::fs::create_dir_all(&tmp_dir).unwrap();

        let xml = tmp_dir.join("Cut.xml");
        std::fs::copy(
            fixtures_dir().join("resolve_xml/02_resolve_roughcut.xml"),
            &xml,
        )
        .unwrap();
        let srt = tmp_dir.join("Cut.srt");

        std::fs::write(&srt, b"1\n00:00:01,000 --> 00:00:02,000\n\xDDyi ak\xFEam\n").unwrap();
        let ir = parse_timeline_file(&xml, &[]).unwrap();
        assert_eq!(ir.sequences[0].captions[0].text, "İyi akşam");
        assert!(ir.warnings.iter().any(|w| w.code == "SRT_ENCODING_FALLBACK"));

        std::fs::write(&srt, "no cues here").unwrap();
        let ir = parse_timeline_file(&xml, &[]).unwrap();
        assert!(ir.sequences[0].captions.is_empty());
        assert!(ir.warnings.iter().any(|w| w.code == "SRT_NO_CUES"));

        let _ = std::fs::remove_dir_all(&tmp_dir);
    }
}
