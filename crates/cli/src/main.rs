use clap::Parser;
use prproj_core::{convert_file, inspect_xml_file, ConvertOptions, PathMapping};
use std::path::PathBuf;

#[derive(Parser, Debug)]
#[command(
    name = "xml2pr",
    version,
    about = "Convert DaVinci Resolve FCP 7 XML (.xml) timelines directly into Adobe Premiere Pro (.prproj) projects"
)]
struct Args {
    /// Input DaVinci Resolve FCP7 XML file (.xml)
    input: PathBuf,

    /// Output Premiere Pro project file (.prproj). Defaults to <input_stem>.prproj
    #[arg(short, long)]
    output: Option<PathBuf>,

    /// Path prefix remapping in FROM=TO format (repeatable, e.g. --map-path "/Volumes/Work=D:\\Work")
    #[arg(long = "map-path", value_name = "FROM=TO")]
    map_paths: Vec<String>,

    /// Premiere Pro internal schema Version attribute (default: 46; auto-upgrades in all future Premiere versions)
    #[arg(long, default_value_t = 46)]
    schema_version: u32,

    /// Inspect input XML only without writing a .prproj file
    #[arg(long)]
    inspect: bool,

    /// Output report as JSON
    #[arg(long)]
    json: bool,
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

    if args.inspect {
        match inspect_xml_file(&args.input, &mappings) {
            Ok(report) => print_report(&report, None, args.json),
            Err(e) => {
                eprintln!("Error: {e}");
                std::process::exit(1);
            }
        }
        return;
    }

    let output = args
        .output
        .unwrap_or_else(|| args.input.with_extension("prproj"));

    let opts = ConvertOptions {
        path_mappings: mappings,
        project_version: args.schema_version,
    };

    match convert_file(&args.input, &output, &opts) {
        Ok(report) => print_report(&report, Some(&output), args.json),
        Err(e) => {
            eprintln!("Error: {e}");
            std::process::exit(1);
        }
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

    if let Some(p) = out {
        println!(
            "Wrote {} ({} bytes, {} validated Premiere objects)",
            p.display(),
            report.output_bytes,
            report.validated_object_count
        );
    }
}
