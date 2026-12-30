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

const STORAGE_KEY = "xml2pr_path_mappings_v1";

let lang: Lang = detectInitialLang();
let currentInputPath: string | null = null;
let currentOutputPath: string | null = null;
let currentReport: ConversionReport | null = null;
let selectedSeqIndex = 0;
let lastWrittenPath: string | null = null;
let lastConvertResult: ConvertResponse | null = null;
let pathMappings: PathMapping[] = loadMappings();

// Elements
const emptyState = document.getElementById("empty-state")!;
const dropHeadingEl = document.getElementById("drop-heading")!;
const dropSubEl = document.getElementById("drop-sub")!;
const loadedState = document.getElementById("loaded-state")!;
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
  btnChangeOut.title = c.changeOutputTitle;
  btnConvert.textContent = btnConvert.disabled ? c.convertingBtn : c.convertBtn;
  btnNew.textContent = c.newFileBtn;
  btnReveal.textContent = c.revealBtn;
  timelineCardEl.setAttribute("aria-label", c.timelineAria);
  seqSwitcherEl.setAttribute("aria-label", c.sequencesAria);

  if (currentReport) {
    renderLoaded();
  }
  if (lastConvertResult) {
    renderDoneMeta(lastConvertResult);
  }
  if (!settingsSheet.classList.contains("hidden")) {
    renderMappings();
  }
}

function setLanguage(next: Lang) {
  if (lang === next) return;
  lang = next;
  persistLang(lang);
  // Reliable window dragging on macOS & Windows titlebar
const titlebarEl = document.querySelector(".titlebar");
titlebarEl?.addEventListener("mousedown", (e) => {
  const evt = e as MouseEvent;
  if (evt.button !== 0) return;
  if ((evt.target as HTMLElement)?.closest("button")) return;
  void getCurrentWindow().startDragging();
});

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
  currentReport = null;
  lastWrittenPath = null;
  lastConvertResult = null;
  loadedState.classList.add("hidden");
  emptyState.classList.remove("hidden");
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
    currentReport = res.report;
    selectedSeqIndex = 0;
    lastWrittenPath = null;
    lastConvertResult = null;

    renderLoaded();
    emptyState.classList.add("hidden");
    loadedState.classList.remove("hidden");
    doneBar.classList.add("hidden");
    convertBar.classList.remove("hidden");
    btnConvert.disabled = false;
    btnConvert.textContent = t().convertBtn;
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

  if (currentReport.warnings.length > 0) {
    warningsBox.textContent = currentReport.warnings.map((w) => w.message).join(" ");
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

async function pickInputFile() {
  const selected = await open({
    multiple: false,
    title: t().openDialogTitle,
    filters: [{ name: "FCP 7 XML", extensions: ["xml"] }],
  });
  if (typeof selected === "string" && selected.length > 0) {
    await loadXmlFile(selected);
  }
}

async function pickOutputFile() {
  if (!currentOutputPath) return;
  const selected = await save({
    title: t().saveDialogTitle,
    defaultPath: currentOutputPath,
    filters: [{ name: "Premiere Pro Project", extensions: ["prproj"] }],
  });
  if (selected) {
    currentOutputPath = selected.endsWith(".prproj") ? selected : `${selected}.prproj`;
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
    });

    lastWrittenPath = res.output_path;
    lastConvertResult = res;
    renderDoneMeta(res);
    convertBar.classList.add("hidden");
    doneBar.classList.remove("hidden");
  } catch (err) {
    showError(String(err));
  } finally {
    btnConvert.disabled = false;
    btnConvert.textContent = t().convertBtn;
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
emptyState.addEventListener("click", () => void pickInputFile());
emptyState.addEventListener("keydown", (e) => {
  if (e.key === "Enter" || e.key === " ") {
    e.preventDefault();
    void pickInputFile();
  }
});

btnReplace.addEventListener("click", () => void pickInputFile());
btnChangeOut.addEventListener("click", () => void pickOutputFile());
btnConvert.addEventListener("click", () => void runConvert());
btnNew.addEventListener("click", resetToEmpty);
btnReveal.addEventListener("click", () => {
  if (lastWrittenPath) {
    void invoke("reveal_in_folder", { path: lastWrittenPath });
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
    void pickInputFile();
  } else if ((e.metaKey || e.ctrlKey) && e.key === "Enter") {
    if (currentInputPath && !convertBar.classList.contains("hidden") && !btnConvert.disabled) {
      e.preventDefault();
      void runConvert();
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
      const xmlPath = event.payload.paths.find((p) =>
        p.toLowerCase().endsWith(".xml")
      );
      if (xmlPath) {
        void loadXmlFile(xmlPath);
      } else if (event.payload.paths.length > 0) {
        showError(t().invalidDropError);
      }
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
