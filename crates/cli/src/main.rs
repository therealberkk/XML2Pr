use clap::Parser;
use prproj_core::{
    convert_file, default_output_extension, inspect_xml_file, plan_batch_output_paths,
    ConvertOptions, PathMapping,
};
use std::path::{Path, PathBuf};

#[derive(Parser, Debug)]
#[command(
    name = "xml2pr",
    version,
    about = "Convert FCP 7 XML (.xml), OpenTimelineIO (.otio), or FCPXML (.fcpxml) into Adobe Premiere Pro (.prproj), or convert .prproj into Resolve-ready FCP 7 XML (.xml)"
)]
struct Args {
    /// One or more input .xml / .otio / .fcpxml / .prproj files, or folders containing them
    #[arg(required = true)]
    inputs: Vec<PathBuf>,

    /// Output file (single input) or output directory (batch mode)
    #[arg(short, long)]
    output: Option<PathBuf>,

    /// Optional .srt subtitle file to embed as a native Premiere Pro Captions track (sibling <name>.srt is auto-detected)
    #[arg(long = "srt", value_name = "FILE")]
    srt: Option<PathBuf>,

    /// Path prefix remapping in FROM=TO format (repeatable, e.g. --map-path "/Volumes/Work=D:\\Work")
    #[arg(long = "map-path", value_name = "FROM=TO")]
    map_paths: Vec<String>,

    /// Premiere Pro internal schema Version attribute (default: 46)
    #[arg(long, default_value_t = 46)]
    schema_version: u32,

    /// Inspect input timelines only without writing .prproj files
    #[arg(long)]
    inspect: bool,

    /// Overwrite existing .prproj output files instead of failing
    #[arg(short, long)]
    force: bool,

    /// Output report as JSON
    #[arg(long)]
    json: bool,
}

fn collect_input_files(raw_inputs: &[PathBuf]) -> Vec<PathBuf> {
    let mut files = Vec::new();
    for p in raw_inputs {
        if p.is_dir() {
            if let Ok(entries) = std::fs::read_dir(p) {
                let mut dir_files: Vec<PathBuf> = entries
                    .flatten()
                    .map(|e| e.path())
                    .filter(|path| is_supported_timeline(path))
                    .collect();
                dir_files.sort();
                files.extend(dir_files);
            }
        } else {
            files.push(p.clone());
        }
    }
    files
}

fn is_supported_timeline(path: &Path) -> bool {
    path.is_file()
        && path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| {
                e.eq_ignore_ascii_case("xml")
                    || e.eq_ignore_ascii_case("otio")
                    || e.eq_ignore_ascii_case("fcpxml")
                    || e.eq_ignore_ascii_case("prproj")
            })
            .unwrap_or(false)
}

fn main() {
    let args = Args::parse();

    let mut mappings = Vec::new();
    for raw in &args.map_paths {
        if let Some((from, to)) = raw.split_once('=') {
            mappings.push(PathMapping {
                from: from.to_string(),
                to: to.to_string(),
            });
        } else {
            eprintln!("Error: invalid --map-path '{raw}', expected FROM=TO");
            std::process::exit(2);
        }
    }

    let files = collect_input_files(&args.inputs);
    if files.is_empty() {
        eprintln!("Error: no .xml, .otio, .fcpxml, or .prproj files found.");
        std::process::exit(1);
    }

    let batch_mode = files.len() > 1 || args.inputs.iter().any(|p| p.is_dir());

    if args.inspect {
        let mut reports = Vec::new();
        for f in &files {
            match inspect_xml_file(f, &mappings) {
                Ok(r) => {
                    if args.json {
                        reports.push(r);
                    } else {
                        print_report(&r, None, false);
                    }
                }
                Err(e) => {
                    eprintln!("Error inspecting {}: {e}", f.display());
                    std::process::exit(1);
                }
            }
        }
        if args.json {
            if reports.len() == 1 {
                println!("{}", serde_json::to_string_pretty(&reports[0]).unwrap());
            } else {
                println!("{}", serde_json::to_string_pretty(&reports).unwrap());
            }
        }
        return;
    }

    let opts = ConvertOptions {
        path_mappings: mappings,
        project_version: args.schema_version,
        srt_path: args.srt.clone(),
        overwrite: args.force,
    };

    let mut ok_count = 0usize;
    let mut err_count = 0usize;
    let mut json_reports = Vec::new();

    let planned_outputs: Vec<PathBuf> = if batch_mode {
        plan_batch_output_paths(&files, args.output.as_deref(), false)
    } else {
        vec![args.output.clone().unwrap_or_else(|| {
            files[0].with_extension(default_output_extension(&files[0]))
        })]
    };

    for (f, out_path) in files.iter().zip(planned_outputs.iter()) {
        match convert_file(f, out_path, &opts) {
            Ok(report) => {
                ok_count += 1;
                if args.json {
                    json_reports.push(report);
                } else {
                    print_report(&report, Some(out_path), false);
                }
            }
            Err(e) => {
                err_count += 1;
                eprintln!("Error converting {}: {e}", f.display());
            }
        }
    }

    if args.json {
        if json_reports.len() == 1 {
            println!("{}", serde_json::to_string_pretty(&json_reports[0]).unwrap());
        } else {
            println!("{}", serde_json::to_string_pretty(&json_reports).unwrap());
        }
    } else if batch_mode {
        println!(
            "Batch complete: {ok_count}/{} converted ({err_count} failed).",
            files.len()
        );
    }

    if err_count > 0 {
        std::process::exit(1);
    }
}

fn print_report(report: &prproj_core::ConversionReport, out: Option<&PathBuf>, json: bool) {
    if json {
        println!("{}", serde_json::to_string_pretty(report).unwrap());
        return;
    }

    println!("Project: {}", report.project_name);
    println!(
        "Media: {} | Bins: {} | Sequences: {}",
        report.media_count,
        report.bin_count,
        report.sequences.len()
    );
    for seq in &report.sequences {
        println!(
            "  - {} [{}x{} @ {}, {:.2}s] V:{} ({} clips, {} transitions) | A:{} ({} clips) | Markers: {}",
            seq.name,
            seq.width,
            seq.height,
            seq.fps_label,
            seq.duration_seconds,
            seq.video_track_count,
            seq.video_clip_count,
            seq.transition_count,
            seq.audio_track_count,
            seq.audio_clip_count,
            seq.marker_count
        );
    }

    if !report.warnings.is_empty() {
        println!("Warnings ({}):", report.warnings.len());
        for w in &report.warnings {
            println!("  [{}] {}", w.code, w.message);
        }
    }

    if !report.missing_media.is_empty() {
        println!(
            "Offline media ({} not found on this machine — use --map-path if delivering cross-platform):",
            report.missing_media.len()
        );
        for m in report.missing_media.iter().take(5) {
            println!("  - {m}");
        }
        if report.missing_media.len() > 5 {
            println!("  ... and {} more", report.missing_media.len() - 5);
        }
    }

    if let Some(p) = out {
        if report.validated_object_count > 0 {
            println!(
                "Wrote {} ({} bytes, {} validated Premiere objects)",
                p.display(),
                report.output_bytes,
                report.validated_object_count
            );
        } else {
            println!("Wrote {} ({} bytes)", p.display(), report.output_bytes);
        }
    }
}
