use prproj_core::{convert_file, inspect_xml_file, ConversionReport, ConvertOptions, PathMapping};
use serde::Serialize;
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

#[tauri::command]
fn inspect_xml(
    input_path: String,
    path_mappings: Vec<PathMapping>,
) -> Result<InspectResponse, String> {
    let input = PathBuf::from(&input_path);
    let report = inspect_xml_file(&input, &path_mappings).map_err(|e| e.to_string())?;
    let default_out = input.with_extension("prproj");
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
) -> Result<ConvertResponse, String> {
    let start = Instant::now();
    let input = PathBuf::from(&input_path);
    let output = PathBuf::from(&output_path);
    let opts = ConvertOptions {
        path_mappings,
        project_version: project_version.unwrap_or(46),
    };
    let report = convert_file(&input, &output, &opts).map_err(|e| e.to_string())?;
    let elapsed_ms = start.elapsed().as_millis() as u64;
    Ok(ConvertResponse {
        report,
        output_path: output.to_string_lossy().into_owned(),
        elapsed_ms,
    })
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
            reveal_in_folder
        ])
        .run(tauri::generate_context!())
        .expect("error while running XML2Pr");
}
