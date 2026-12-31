use prproj_core::{
    convert_file, default_output_extension, inspect_xml_file, plan_batch_output_paths,
    resolve_non_colliding_output_path, ConversionReport, ConversionWarning, ConvertOptions,
    PathMapping,
};
use serde::Serialize;
use std::collections::HashSet;
use std::path::PathBuf;
use std::time::Instant;

#[derive(Debug, Serialize)]
struct InspectResponse {
    report: ConversionReport,
    default_output_path: String,
}

#[derive(Debug, Serialize)]
struct ConvertResponse {
    report: ConversionReport,
    output_path: String,
    elapsed_ms: u64,
}

#[derive(Debug, Serialize)]
struct BatchItemResult {
    input_path: String,
    output_path: Option<String>,
    ok: bool,
    output_bytes: usize,
    warnings: Vec<ConversionWarning>,
    missing_media: Vec<String>,
    error: Option<String>,
}

#[derive(Debug, Serialize)]
struct BatchConvertResponse {
    results: Vec<BatchItemResult>,
    succeeded: usize,
    failed: usize,
    elapsed_ms: u64,
}

#[tauri::command]
fn inspect_xml(
    input_path: String,
    path_mappings: Vec<PathMapping>,
) -> Result<InspectResponse, String> {
    let input = PathBuf::from(&input_path);
    let report = inspect_xml_file(&input, &path_mappings).map_err(|e| e.to_string())?;
    let default_out = resolve_non_colliding_output_path(
        &input.with_extension(default_output_extension(&input)),
        &HashSet::new(),
    );
    Ok(InspectResponse {
        report,
        default_output_path: default_out.to_string_lossy().into_owned(),
    })
}

#[tauri::command]
fn convert_xml(
    input_path: String,
    output_path: String,
    path_mappings: Vec<PathMapping>,
    project_version: Option<u32>,
    overwrite: Option<bool>,
) -> Result<ConvertResponse, String> {
    let start = Instant::now();
    let input = PathBuf::from(&input_path);
    let requested_output = PathBuf::from(&output_path);
    let allow_overwrite = overwrite.unwrap_or(false);
    let final_output = if allow_overwrite {
        requested_output
    } else {
        resolve_non_colliding_output_path(&requested_output, &HashSet::new())
    };
    let opts = ConvertOptions {
        path_mappings,
        project_version: project_version.unwrap_or(46),
        srt_path: None,
        overwrite: allow_overwrite,
    };
    let report = convert_file(&input, &final_output, &opts).map_err(|e| e.to_string())?;
    let elapsed_ms = start.elapsed().as_millis() as u64;
    Ok(ConvertResponse {
        report,
        output_path: final_output.to_string_lossy().into_owned(),
        elapsed_ms,
    })
}

#[tauri::command]
fn convert_batch(
    input_paths: Vec<String>,
    output_dir: Option<String>,
    path_mappings: Vec<PathMapping>,
    project_version: Option<u32>,
) -> BatchConvertResponse {
    let start = Instant::now();
    let opts = ConvertOptions {
        path_mappings,
        project_version: project_version.unwrap_or(46),
        srt_path: None,
        overwrite: false,
    };
    let custom_dir = output_dir.filter(|s| !s.trim().is_empty()).map(PathBuf::from);
    let inputs: Vec<PathBuf> = input_paths.iter().map(PathBuf::from).collect();
    let planned_outputs = plan_batch_output_paths(&inputs, custom_dir.as_deref(), true);

    let mut results = Vec::with_capacity(input_paths.len());
    let mut succeeded = 0usize;
    let mut failed = 0usize;

    for ((raw, input), output) in input_paths
        .into_iter()
        .zip(inputs.iter())
        .zip(planned_outputs)
    {
        match convert_file(input, &output, &opts) {
            Ok(report) => {
                succeeded += 1;
                results.push(BatchItemResult {
                    input_path: raw,
                    output_path: Some(output.to_string_lossy().into_owned()),
                    ok: true,
                    output_bytes: report.output_bytes,
                    warnings: report.warnings,
                    missing_media: report.missing_media,
                    error: None,
                });
            }
            Err(e) => {
                failed += 1;
                results.push(BatchItemResult {
                    input_path: raw,
                    output_path: None,
                    ok: false,
                    output_bytes: 0,
                    warnings: Vec::new(),
                    missing_media: Vec::new(),
                    error: Some(e.to_string()),
                });
            }
        }
    }

    BatchConvertResponse {
        results,
        succeeded,
        failed,
        elapsed_ms: start.elapsed().as_millis() as u64,
    }
}

#[tauri::command]
fn reveal_in_folder(path: String) -> Result<(), String> {
    tauri_plugin_opener::reveal_item_in_dir(&path).map_err(|e| e.to_string())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(tauri::generate_handler![
            inspect_xml,
            convert_xml,
            convert_batch,
            reveal_in_folder
        ])
        .run(tauri::generate_context!())
        .expect("error while running XML2Pr");
}
