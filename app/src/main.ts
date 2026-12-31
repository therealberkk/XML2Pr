import { invoke } from "@tauri-apps/api/core";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { open, save } from "@tauri-apps/plugin-dialog";
import { COPY, detectInitialLang, persistLang, type Lang } from "./i18n";

interface PathMapping {
  from: string;
  to: string;
}

interface PreviewClipSpan {
  start: number;
  end: number;
}

interface PreviewTrack {
  kind: "video" | "audio" | string;
  label: string;
  clips: PreviewClipSpan[];
}

interface SequenceSummary {
  name: string;
  fps_label: string;
  width: number;
  height: number;
  duration_seconds: number;
  video_track_count: number;
  audio_track_count: number;
  video_clip_count: number;
  audio_clip_count: number;
  transition_count: number;
  marker_count: number;
  preview_tracks: PreviewTrack[];
}

interface ConversionWarning {
  code: string;
  message: string;
}

interface ConversionReport {
  project_name: string;
  media_count: number;
  bin_count: number;
  sequences: SequenceSummary[];
  warnings: ConversionWarning[];
  missing_media: string[];
  output_bytes: number;
  validated_object_count: number;
}

interface InspectResponse {
  report: ConversionReport;
  default_output_path: string;
}

interface ConvertResponse {
  report: ConversionReport;
  output_path: string;
  elapsed_ms: number;
}

interface BatchItemResult {
  input_path: string;
  output_path: string | null;
  ok: boolean;
  output_bytes: number;
  warnings: ConversionWarning[];
  missing_media: string[];
  error: string | null;
}

interface BatchConvertResponse {
  results: BatchItemResult[];
  succeeded: number;
  failed: number;
  elapsed_ms: number;
}

interface BatchEntry {
  path: string;
  status: "ready" | "ok" | "warn" | "err";
  meta: string;
  outputPath?: string;
  warnings?: ConversionWarning[];
  missingMedia?: string[];
}

const STORAGE_KEY = "xml2pr_path_mappings_v1";

let lang: Lang = detectInitialLang();
let currentInputPath: string | null = null;
let currentOutputPath: string | null = null;
let userPickedOutputPath = false;
let currentReport: ConversionReport | null = null;
let selectedSeqIndex = 0;
let lastWrittenPath: string | null = null;
let lastConvertResult: ConvertResponse | null = null;

// Batch state
let batchEntries: BatchEntry[] = [];
let batchOutputDir: string | null = null;
let lastBatchRevealPath: string | null = null;
let lastBatchResp: BatchConvertResponse | null = null;

let pathMappings: PathMapping[] = loadMappings();

// Elements
const emptyState = document.getElementById("empty-state")!;
const dropHeadingEl = document.getElementById("drop-heading")!;
const dropSubEl = document.getElementById("drop-sub")!;
const loadedState = document.getElementById("loaded-state")!;
const batchState = document.getElementById("batch-state")!;
const errorBanner = document.getElementById("error-banner")!;
const projNameEl = document.getElementById("proj-name")!;
const projMetaEl = document.getElementById("proj-meta")!;
const seqSwitcherEl = document.getElementById("seq-switcher")!;
const timelineCardEl = document.getElementById("timeline-card")!;
const tlSeqNameEl = document.getElementById("tl-seq-name")!;
const tlSpecsEl = document.getElementById("tl-specs")!;
const timelineTracksEl = document.getElementById("timeline-tracks")!;
const warningsBox = document.getElementById("warnings-box")!;
const destLabelEl = document.getElementById("dest-label")!;
const outputNameEl = document.getElementById("output-name")!;
const convertBar = document.getElementById("convert-bar")!;
const doneBar = document.getElementById("done-bar")!;
const doneMetaEl = document.getElementById("done-meta")!;

const btnReplace = document.getElementById("btn-replace")!;
const btnChangeOut = document.getElementById("btn-change-out")!;
const btnConvert = document.getElementById("btn-convert") as HTMLButtonElement;
const btnReveal = document.getElementById("btn-reveal")!;
const btnNew = document.getElementById("btn-new")!;

// Batch elements
const batchTitleEl = document.getElementById("batch-title")!;
const batchListEl = document.getElementById("batch-list")!;
const batchWarningsBox = document.getElementById("batch-warnings-box")!;
const batchDestLabelEl = document.getElementById("batch-dest-label")!;
const batchOutNameEl = document.getElementById("batch-out-name")!;
const btnBatchAdd = document.getElementById("btn-batch-add")!;
const btnBatchClear = document.getElementById("btn-batch-clear")!;
const btnBatchOut = document.getElementById("btn-batch-out")!;
const batchConvertBar = document.getElementById("batch-convert-bar")!;
const btnBatchConvert = document.getElementById("btn-batch-convert") as HTMLButtonElement;
const batchDoneBar = document.getElementById("batch-done-bar")!;
const batchDoneMetaEl = document.getElementById("batch-done-meta")!;
const btnBatchNew = document.getElementById("btn-batch-new")!;
const btnBatchReveal = document.getElementById("btn-batch-reveal")!;

// Settings elements
const btnSettings = document.getElementById("btn-settings")!;
const settingsDot = document.getElementById("settings-dot")!;
const settingsSheet = document.getElementById("settings-sheet")!;
const sheetBackdrop = document.getElementById("sheet-backdrop")!;
const sheetTitleEl = document.getElementById("sheet-title")!;
const langLabelEl = document.getElementById("lang-label")!;
const langEnBtn = document.getElementById("lang-en")!;
const langTrBtn = document.getElementById("lang-tr")!;
const mappingHeadingEl = document.getElementById("mapping-heading")!;
const sheetDescEl = document.getElementById("sheet-desc")!;
const btnCloseSettings = document.getElementById("btn-close-settings")!;
const btnSaveSettings = document.getElementById("btn-save-settings")!;
const btnAddMapping = document.getElementById("btn-add-mapping")!;
const mappingRowsEl = document.getElementById("mapping-rows")!;

function t() {
  return COPY[lang];
}

function isPrprojInput(p: string | null): boolean {
  return !!p && p.toLowerCase().endsWith(".prproj");
}

function isSupportedTimelinePath(p: string): boolean {
  const low = p.toLowerCase();
  return (
    low.endsWith(".xml") ||
    low.endsWith(".otio") ||
    low.endsWith(".fcpxml") ||
    low.endsWith(".prproj")
  );
}

function currentConvertLabel(): string {
  const c = t();
  return isPrprojInput(currentInputPath) ? c.convertXmlBtn : c.convertBtn;
}

function currentBatchConvertLabel(): string {
  const c = t();
  const prCount = batchEntries.filter((e) => isPrprojInput(e.path)).length;
  if (prCount === 0) return c.batchCreateBtn(batchEntries.length);
  if (prCount === batchEntries.length) return c.batchCreateXmlBtn(batchEntries.length);
  return c.batchConvertMixedBtn(batchEntries.length);
}

function applyLanguage() {
  const c = t();
  document.documentElement.lang = lang;
  dropHeadingEl.textContent = c.dropHeading;
  dropSubEl.textContent = c.dropSub;
  emptyState.setAttribute("aria-label", c.dropAria);

  btnSettings.setAttribute("aria-label", c.settingsAria);
  btnSettings.title = c.settingsAria;
  sheetTitleEl.textContent = c.settingsTitle;
  btnCloseSettings.setAttribute("aria-label", c.closeAria);
  langLabelEl.textContent = c.languageLabel;
  mappingHeadingEl.textContent = c.mappingHeading;
  sheetDescEl.textContent = c.mappingDesc;
  btnAddMapping.textContent = c.addMapping;
  btnSaveSettings.textContent = c.done;

  langEnBtn.classList.toggle("active", lang === "en");
  langTrBtn.classList.toggle("active", lang === "tr");

  btnReplace.textContent = c.replace;
  destLabelEl.textContent = c.outputLabel;
  batchDestLabelEl.textContent = c.outputLabel;
  btnChangeOut.title = c.changeOutputTitle;
  btnConvert.textContent = btnConvert.disabled ? c.convertingBtn : currentConvertLabel();
  btnNew.textContent = c.newFileBtn;
  btnReveal.textContent = c.revealBtn;
  btnBatchAdd.textContent = c.batchAddMore;
  btnBatchClear.textContent = c.batchClear;
  btnBatchNew.textContent = c.newFileBtn;
  btnBatchReveal.textContent = c.revealBtn;
  timelineCardEl.setAttribute("aria-label", c.timelineAria);
  seqSwitcherEl.setAttribute("aria-label", c.sequencesAria);

  if (currentReport) {
    renderLoaded();
  }
  if (lastConvertResult) {
    renderDoneMeta(lastConvertResult);
  }
  if (batchEntries.length > 0) {
    renderBatch();
  }
  if (!settingsSheet.classList.contains("hidden")) {
    renderMappings();
  }
}

function setLanguage(next: Lang) {
  if (lang === next) return;
  lang = next;
  persistLang(lang);
  applyLanguage();
}

function loadMappings(): PathMapping[] {
  try {
    const raw = localStorage.getItem(STORAGE_KEY);
    if (!raw) return [];
    const parsed = JSON.parse(raw);
    if (Array.isArray(parsed)) return parsed;
  } catch {
    // ignore corrupt storage
  }
  return [];
}

function saveMappings() {
  localStorage.setItem(STORAGE_KEY, JSON.stringify(pathMappings));
  updateSettingsIndicator();
}

function activeMappings(): PathMapping[] {
  return pathMappings
    .map((m) => ({ from: m.from.trim(), to: m.to.trim() }))
    .filter((m) => m.from.length > 0 && m.to.length > 0);
}

function updateSettingsIndicator() {
  if (activeMappings().length > 0) {
    settingsDot.classList.remove("hidden");
  } else {
    settingsDot.classList.add("hidden");
  }
}

function renderMappings() {
  const c = t();
  mappingRowsEl.innerHTML = "";
  if (pathMappings.length === 0) {
    pathMappings.push({ from: "", to: "" });
  }
  pathMappings.forEach((m, idx) => {
    const row = document.createElement("div");
    row.className = "mapping-row";

    const fromInput = document.createElement("input");
    fromInput.type = "text";
    fromInput.placeholder = c.fromPlaceholder;
    fromInput.value = m.from;
    fromInput.setAttribute("aria-label", c.fromAria);
    fromInput.addEventListener("input", () => {
      pathMappings[idx].from = fromInput.value;
      saveMappings();
    });

    const arrow = document.createElement("span");
    arrow.className = "mapping-arrow";
    arrow.textContent = "→";

    const toInput = document.createElement("input");
    toInput.type = "text";
    toInput.placeholder = c.toPlaceholder;
    toInput.value = m.to;
    toInput.setAttribute("aria-label", c.toAria);
    toInput.addEventListener("input", () => {
      pathMappings[idx].to = toInput.value;
      saveMappings();
    });

    const delBtn = document.createElement("button");
    delBtn.type = "button";
    delBtn.className = "icon-btn";
    delBtn.setAttribute("aria-label", c.removeAria);
    delBtn.textContent = "×";
    delBtn.addEventListener("click", () => {
      pathMappings.splice(idx, 1);
      saveMappings();
      renderMappings();
    });

    row.append(fromInput, arrow, toInput, delBtn);
    mappingRowsEl.appendChild(row);
  });
  updateSettingsIndicator();
}

function formatDuration(seconds: number): string {
  const total = Math.max(0, Math.round(seconds));
  const h = Math.floor(total / 3600);
  const m = Math.floor((total % 3600) / 60);
  const s = total % 60;
  const pad = (n: number) => String(n).padStart(2, "0");
  return h > 0 ? `${pad(h)}:${pad(m)}:${pad(s)}` : `${pad(m)}:${pad(s)}`;
}

function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(2)} MB`;
}

function basename(path: string): string {
  return path.split(/[\\/]/).pop() || path;
}

function showError(msg: string) {
  errorBanner.textContent = msg;
  errorBanner.classList.remove("hidden");
}

function clearError() {
  errorBanner.classList.add("hidden");
  errorBanner.textContent = "";
}

function resetToEmpty() {
  clearError();
  currentInputPath = null;
  currentOutputPath = null;
  userPickedOutputPath = false;
  currentReport = null;
  lastWrittenPath = null;
  lastConvertResult = null;
  batchEntries = [];
  batchOutputDir = null;
  lastBatchRevealPath = null;
  lastBatchResp = null;
  batchWarningsBox.classList.add("hidden");
  batchWarningsBox.textContent = "";
  loadedState.classList.add("hidden");
  batchState.classList.add("hidden");
  emptyState.classList.remove("hidden");
}

async function handleSelectedPaths(paths: string[], appendToBatch = false) {
  const valid = paths.filter(isSupportedTimelinePath);
  if (valid.length === 0) {
    if (paths.length > 0) showError(t().invalidDropError);
    return;
  }

  if (!appendToBatch && valid.length === 1 && batchEntries.length === 0) {
    await loadXmlFile(valid[0]);
    return;
  }

  clearError();
  const existing = new Set(batchEntries.map((e) => e.path));
  for (const p of valid) {
    if (!existing.has(p)) {
      batchEntries.push({ path: p, status: "ready", meta: "" });
      existing.add(p);
    }
  }
  currentInputPath = null;
  currentReport = null;
  lastBatchResp = null;
  emptyState.classList.add("hidden");
  loadedState.classList.add("hidden");
  batchState.classList.remove("hidden");
  batchDoneBar.classList.add("hidden");
  batchConvertBar.classList.remove("hidden");
  renderBatch();
}

function renderBatch() {
  const c = t();
  batchTitleEl.textContent = c.batchFilesCount(batchEntries.length);
  batchOutNameEl.textContent = batchOutputDir ? basename(batchOutputDir) : c.batchSameFolder;
  btnBatchConvert.textContent = currentBatchConvertLabel();
  btnBatchConvert.disabled = batchEntries.length === 0;

  batchListEl.innerHTML = "";
  batchEntries.forEach((entry, idx) => {
    const row = document.createElement("div");
    row.className = "batch-row";

    const name = document.createElement("span");
    name.className = "batch-file";
    const inName = basename(entry.path);
    const outName = entry.outputPath ? basename(entry.outputPath) : null;
    const expectedExt = isPrprojInput(entry.path) ? ".xml" : ".prproj";
    const defaultOutName = inName.replace(/\.[^.]+$/, "") + expectedExt;
    name.textContent =
      outName && outName !== defaultOutName ? `${inName} → ${outName}` : inName;
    name.title = entry.outputPath ? `${entry.path} → ${entry.outputPath}` : entry.path;

    const right = document.createElement("div");
    right.className = "batch-row-right";

    const status = document.createElement("span");
    status.className =
      entry.status === "ok"
        ? "batch-status ok"
        : entry.status === "warn"
          ? "batch-status warn"
          : entry.status === "err"
            ? "batch-status err"
            : "batch-status";
    if (entry.status === "ok" || entry.status === "warn") {
      const parts = [entry.meta];
      const wCount = entry.warnings?.length ?? 0;
      const mCount = entry.missingMedia?.length ?? 0;
      if (wCount > 0) parts.push(c.batchWarnCount(wCount));
      if (mCount > 0) parts.push(c.batchOfflineCount(mCount));
      status.textContent = parts.filter(Boolean).join(" · ");
    } else {
      status.textContent = entry.meta || c.batchReady;
    }

    const removeBtn = document.createElement("button");
    removeBtn.type = "button";
    removeBtn.className = "icon-btn";
    removeBtn.style.width = "24px";
    removeBtn.style.height = "24px";
    removeBtn.textContent = "×";
    removeBtn.addEventListener("click", () => {
      batchEntries.splice(idx, 1);
      if (batchEntries.length === 0) {
        resetToEmpty();
      } else {
        batchDoneBar.classList.add("hidden");
        batchConvertBar.classList.remove("hidden");
        renderBatch();
      }
    });

    right.append(status, removeBtn);
    row.append(name, right);
    batchListEl.appendChild(row);
  });

  const batchNoticeLines: string[] = [];
  for (const entry of batchEntries) {
    const fileLabel = basename(entry.path);
    const notes: string[] = (entry.warnings ?? []).map((w) => w.message);
    if (entry.missingMedia && entry.missingMedia.length > 0) {
      notes.push(c.missingMediaHint(entry.missingMedia.length));
    }
    if (notes.length > 0) {
      batchNoticeLines.push(`${fileLabel}: ${notes.join(" ")}`);
    }
  }
  if (batchNoticeLines.length > 0) {
    batchWarningsBox.textContent = batchNoticeLines.join("\n");
    batchWarningsBox.classList.remove("hidden");
  } else {
    batchWarningsBox.classList.add("hidden");
    batchWarningsBox.textContent = "";
  }

  if (lastBatchResp) {
    const warnedCount = batchEntries.filter((e) => e.status === "warn").length;
    const summaryParts = [`${lastBatchResp.succeeded}/${lastBatchResp.results.length}`];
    if (warnedCount > 0) {
      summaryParts.push(c.batchDoneWithWarnings(warnedCount));
    }
    summaryParts.push(`${lastBatchResp.elapsed_ms} ms`);
    batchDoneMetaEl.textContent = summaryParts.join(" · ");
    const checkIcon = batchDoneBar.querySelector(".done-check");
    checkIcon?.classList.toggle("warn", warnedCount > 0 || lastBatchResp.failed > 0);
  }
}

async function runBatchConvert() {
  if (batchEntries.length === 0) return;
  clearError();
  btnBatchConvert.disabled = true;
  btnBatchConvert.textContent = t().convertingBtn;

  try {
    const resp = await invoke<BatchConvertResponse>("convert_batch", {
      inputPaths: batchEntries.map((e) => e.path),
      outputDir: batchOutputDir,
      pathMappings: activeMappings(),
      projectVersion: 46,
    });

    lastBatchResp = resp;
    lastBatchRevealPath = null;
    resp.results.forEach((res, idx) => {
      const entry = batchEntries[idx];
      if (!entry) return;
      if (res.ok) {
        const hasIssues = res.warnings.length > 0 || res.missing_media.length > 0;
        entry.status = hasIssues ? "warn" : "ok";
        entry.meta = formatBytes(res.output_bytes);
        entry.outputPath = res.output_path ?? undefined;
        entry.warnings = res.warnings;
        entry.missingMedia = res.missing_media;
        if (!lastBatchRevealPath && res.output_path) {
          lastBatchRevealPath = res.output_path;
        }
      } else {
        entry.status = "err";
        entry.meta = res.error ?? "Error";
        entry.warnings = [];
        entry.missingMedia = [];
      }
    });

    renderBatch();
    batchConvertBar.classList.add("hidden");
    batchDoneBar.classList.remove("hidden");
  } catch (err) {
    showError(String(err));
  } finally {
    btnBatchConvert.disabled = false;
    btnBatchConvert.textContent = currentBatchConvertLabel();
  }
}

async function loadXmlFile(path: string) {
  clearError();
  try {
    const res = await invoke<InspectResponse>("inspect_xml", {
      inputPath: path,
      pathMappings: activeMappings(),
    });

    currentInputPath = path;
    currentOutputPath = res.default_output_path;
    userPickedOutputPath = false;
    currentReport = res.report;
    selectedSeqIndex = 0;
    lastWrittenPath = null;
    lastConvertResult = null;
    batchEntries = [];

    renderLoaded();
    emptyState.classList.add("hidden");
    batchState.classList.add("hidden");
    loadedState.classList.remove("hidden");
    doneBar.classList.add("hidden");
    convertBar.classList.remove("hidden");
    btnConvert.disabled = false;
    btnConvert.textContent = currentConvertLabel();
  } catch (err) {
    showError(String(err));
  }
}

function renderLoaded() {
  if (!currentReport || !currentOutputPath) return;
  const c = t();

  projNameEl.textContent = currentReport.project_name;
  const metaParts = [
    c.unitSequence(currentReport.sequences.length),
    c.unitMedia(currentReport.media_count),
  ];
  if (currentReport.bin_count > 0) {
    metaParts.push(c.unitBin(currentReport.bin_count));
  }
  projMetaEl.textContent = metaParts.join(" · ");

  if (currentReport.sequences.length > 1) {
    seqSwitcherEl.innerHTML = "";
    currentReport.sequences.forEach((seq, idx) => {
      const tab = document.createElement("button");
      tab.type = "button";
      tab.role = "tab";
      tab.className = idx === selectedSeqIndex ? "seq-tab active" : "seq-tab";
      tab.setAttribute("aria-selected", String(idx === selectedSeqIndex));
      tab.textContent = seq.name;
      tab.addEventListener("click", () => {
        selectedSeqIndex = idx;
        renderLoaded();
      });
      seqSwitcherEl.appendChild(tab);
    });
    seqSwitcherEl.classList.remove("hidden");
  } else {
    seqSwitcherEl.classList.add("hidden");
  }

  const seq = currentReport.sequences[selectedSeqIndex] || currentReport.sequences[0];
  if (seq) {
    renderTimeline(seq);
  }

  const notes: string[] = currentReport.warnings.map((w) => w.message);
  if (currentReport.missing_media && currentReport.missing_media.length > 0) {
    notes.push(c.missingMediaHint(currentReport.missing_media.length));
  }
  if (notes.length > 0) {
    warningsBox.textContent = notes.join(" ");
    warningsBox.classList.remove("hidden");
  } else {
    warningsBox.classList.add("hidden");
  }

  outputNameEl.textContent = basename(currentOutputPath);
}

function renderTimeline(seq: SequenceSummary) {
  const c = t();
  tlSeqNameEl.textContent = seq.name;

  const specParts = [
    `${seq.width}×${seq.height}`,
    seq.fps_label,
    formatDuration(seq.duration_seconds),
  ];
  if (seq.transition_count > 0) {
    specParts.push(c.unitTransition(seq.transition_count));
  }
  tlSpecsEl.textContent = specParts.join(" · ");

  timelineTracksEl.innerHTML = "";
  const videos = seq.preview_tracks.filter((tr) => tr.kind === "video");
  const audios = seq.preview_tracks.filter((tr) => tr.kind === "audio");

  for (const tr of videos) {
    timelineTracksEl.appendChild(buildTrackRow(tr));
  }
  if (videos.length > 0 && audios.length > 0) {
    const div = document.createElement("div");
    div.className = "tl-divider";
    timelineTracksEl.appendChild(div);
  }
  for (const tr of audios) {
    timelineTracksEl.appendChild(buildTrackRow(tr));
  }
}

function buildTrackRow(track: PreviewTrack): HTMLElement {
  const row = document.createElement("div");
  row.className = "tl-track-row";

  const label = document.createElement("span");
  label.className = "tl-track-label";
  label.textContent = track.label;

  const lane = document.createElement("div");
  lane.className = "tl-lane";

  for (const clip of track.clips) {
    const bar = document.createElement("div");
    bar.className = `tl-clip ${track.kind === "video" ? "video" : "audio"}`;
    const leftPct = clip.start * 100;
    const widthPct = Math.max(0.8, (clip.end - clip.start) * 100);
    bar.style.left = `${leftPct}%`;
    bar.style.width = `calc(${widthPct}% - 1px)`;
    lane.appendChild(bar);
  }

  row.append(label, lane);
  return row;
}

function renderDoneMeta(res: ConvertResponse) {
  doneMetaEl.textContent = `${formatBytes(res.report.output_bytes)} · ${res.elapsed_ms} ms`;
}

async function pickInputFiles(appendToBatch = false) {
  const selected = await open({
    multiple: true,
    title: t().openDialogTitle,
    filters: [
      {
        name: "Timeline / Premiere (XML / OTIO / FCPXML / .prproj)",
        extensions: ["xml", "otio", "fcpxml", "prproj"],
      },
    ],
  });
  if (Array.isArray(selected) && selected.length > 0) {
    await handleSelectedPaths(selected, appendToBatch);
  }
}

async function pickBatchOutputDir() {
  const selected = await open({
    directory: true,
    multiple: false,
    title: t().openFolderTitle,
  });
  if (typeof selected === "string" && selected.length > 0) {
    batchOutputDir = selected;
    batchDoneBar.classList.add("hidden");
    batchConvertBar.classList.remove("hidden");
    renderBatch();
  }
}

async function pickOutputFile() {
  if (!currentOutputPath) return;
  const toXml = isPrprojInput(currentInputPath);
  const selected = await save({
    title: toXml ? t().saveXmlDialogTitle : t().saveDialogTitle,
    defaultPath: currentOutputPath,
    filters: toXml
      ? [{ name: "Final Cut Pro 7 XML (DaVinci Resolve)", extensions: ["xml"] }]
      : [{ name: "Premiere Pro Project", extensions: ["prproj"] }],
  });
  if (selected) {
    const ext = toXml ? ".xml" : ".prproj";
    currentOutputPath = selected.toLowerCase().endsWith(ext) ? selected : `${selected}${ext}`;
    userPickedOutputPath = true;
    outputNameEl.textContent = basename(currentOutputPath);
    doneBar.classList.add("hidden");
    convertBar.classList.remove("hidden");
  }
}

async function runConvert() {
  if (!currentInputPath || !currentOutputPath) return;
  clearError();
  btnConvert.disabled = true;
  btnConvert.textContent = t().convertingBtn;

  try {
    const res = await invoke<ConvertResponse>("convert_xml", {
      inputPath: currentInputPath,
      outputPath: currentOutputPath,
      pathMappings: activeMappings(),
      projectVersion: 46,
      overwrite: userPickedOutputPath,
    });

    lastWrittenPath = res.output_path;
    currentOutputPath = res.output_path;
    currentReport = res.report;
    lastConvertResult = res;
    renderLoaded();
    renderDoneMeta(res);
    convertBar.classList.add("hidden");
    doneBar.classList.remove("hidden");
  } catch (err) {
    showError(String(err));
  } finally {
    btnConvert.disabled = false;
    btnConvert.textContent = currentConvertLabel();
  }
}

function openSettings() {
  renderMappings();
  settingsSheet.classList.remove("hidden");
}

function closeSettings() {
  settingsSheet.classList.add("hidden");
}

// Event listeners
emptyState.addEventListener("click", () => void pickInputFiles(false));
emptyState.addEventListener("keydown", (e) => {
  if (e.key === "Enter" || e.key === " ") {
    e.preventDefault();
    void pickInputFiles(false);
  }
});

btnReplace.addEventListener("click", () => void pickInputFiles(false));
btnChangeOut.addEventListener("click", () => void pickOutputFile());
btnConvert.addEventListener("click", () => void runConvert());
btnNew.addEventListener("click", resetToEmpty);
btnReveal.addEventListener("click", () => {
  if (lastWrittenPath) {
    void invoke("reveal_in_folder", { path: lastWrittenPath });
  }
});

btnBatchAdd.addEventListener("click", () => void pickInputFiles(true));
btnBatchClear.addEventListener("click", resetToEmpty);
btnBatchOut.addEventListener("click", () => void pickBatchOutputDir());
btnBatchConvert.addEventListener("click", () => void runBatchConvert());
btnBatchNew.addEventListener("click", resetToEmpty);
btnBatchReveal.addEventListener("click", () => {
  if (lastBatchRevealPath) {
    void invoke("reveal_in_folder", { path: lastBatchRevealPath });
  }
});

btnSettings.addEventListener("click", openSettings);
btnCloseSettings.addEventListener("click", closeSettings);
btnSaveSettings.addEventListener("click", closeSettings);
sheetBackdrop.addEventListener("click", closeSettings);
langEnBtn.addEventListener("click", () => setLanguage("en"));
langTrBtn.addEventListener("click", () => setLanguage("tr"));
btnAddMapping.addEventListener("click", () => {
  pathMappings.push({ from: "", to: "" });
  renderMappings();
});

window.addEventListener("keydown", (e) => {
  if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === "o") {
    e.preventDefault();
    void pickInputFiles(batchEntries.length > 0);
  } else if ((e.metaKey || e.ctrlKey) && e.key === "Enter") {
    if (currentInputPath && !convertBar.classList.contains("hidden") && !btnConvert.disabled) {
      e.preventDefault();
      void runConvert();
    } else if (
      batchEntries.length > 0 &&
      !batchConvertBar.classList.contains("hidden") &&
      !btnBatchConvert.disabled
    ) {
      e.preventDefault();
      void runBatchConvert();
    }
  } else if (e.key === "Escape" && !settingsSheet.classList.contains("hidden")) {
    closeSettings();
  }
});

async function initDragDrop() {
  const webview = getCurrentWebview();
  await webview.onDragDropEvent((event) => {
    if (event.payload.type === "over") {
      emptyState.classList.add("drag-over");
    } else if (event.payload.type === "drop") {
      emptyState.classList.remove("drag-over");
      const inBatch = batchEntries.length > 0;
      void handleSelectedPaths(event.payload.paths, inBatch);
    } else {
      emptyState.classList.remove("drag-over");
    }
  });
}

// Reliable window dragging on macOS & Windows titlebar
const titlebarEl = document.querySelector(".titlebar");
titlebarEl?.addEventListener("mousedown", (e) => {
  const evt = e as MouseEvent;
  if (evt.button !== 0) return;
  if ((evt.target as HTMLElement)?.closest("button")) return;
  void getCurrentWindow().startDragging();
});

applyLanguage();
updateSettingsIndicator();
void initDragDrop();
