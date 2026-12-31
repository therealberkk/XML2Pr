export type Lang = "en" | "tr";

export interface Copy {
  dropHeading: string;
  dropSub: string;
  dropAria: string;
  settingsAria: string;
  settingsTitle: string;
  languageLabel: string;
  mappingHeading: string;
  mappingDesc: string;
  fromPlaceholder: string;
  toPlaceholder: string;
  fromAria: string;
  toAria: string;
  removeAria: string;
  addMapping: string;
  done: string;
  closeAria: string;
  replace: string;
  outputLabel: string;
  changeOutputTitle: string;
  convertBtn: string;
  convertXmlBtn: string;
  convertingBtn: string;
  newFileBtn: string;
  revealBtn: string;
  openDialogTitle: string;
  openFolderTitle: string;
  saveDialogTitle: string;
  saveXmlDialogTitle: string;
  invalidDropError: string;
  timelineAria: string;
  sequencesAria: string;
  batchAddMore: string;
  batchClear: string;
  batchSameFolder: string;
  batchReady: string;
  batchCreateBtn: (n: number) => string;
  batchCreateXmlBtn: (n: number) => string;
  batchConvertMixedBtn: (n: number) => string;
  batchFilesCount: (n: number) => string;
  batchWarnCount: (n: number) => string;
  batchOfflineCount: (n: number) => string;
  batchDoneWithWarnings: (n: number) => string;
  unitSequence: (n: number) => string;
  unitMedia: (n: number) => string;
  unitBin: (n: number) => string;
  unitTransition: (n: number) => string;
  unitObject: (n: number) => string;
  missingMediaHint: (n: number) => string;
}

export const COPY: Record<Lang, Copy> = {
  en: {
    dropHeading: "Drop XML, OTIO, FCPXML or .prproj",
    dropSub: "single or multiple files · click to choose",
    dropAria: "Drop or choose one or more XML, OTIO, FCPXML, or Premiere Pro (.prproj) files",
    settingsAria: "Settings",
    settingsTitle: "Settings",
    languageLabel: "Language",
    mappingHeading: "Media path remapping",
    mappingDesc:
      "Rewrites folder prefixes automatically when editing on Mac and delivering to Windows (or vice versa).",
    fromPlaceholder: "/Volumes/Project",
    toPlaceholder: "D:\\Project",
    fromAria: "Source folder",
    toAria: "Target folder",
    removeAria: "Remove mapping",
    addMapping: "+ Add mapping",
    done: "Done",
    closeAria: "Close",
    replace: "Change",
    outputLabel: "Output",
    changeOutputTitle: "Change output location",
    convertBtn: "Create .prproj",
    convertXmlBtn: "Create .xml",
    convertingBtn: "Creating…",
    newFileBtn: "New file",
    revealBtn: "Show in Folder",
    openDialogTitle: "Choose XML, OTIO, FCPXML or .prproj files",
    openFolderTitle: "Choose output folder",
    saveDialogTitle: "Save .prproj",
    saveXmlDialogTitle: "Save Resolve XML (.xml)",
    invalidDropError: "Drop FCP 7 XML (.xml), OpenTimelineIO (.otio), FCPXML (.fcpxml), or Premiere Pro (.prproj) files.",
    timelineAria: "Timeline preview",
    sequencesAria: "Sequences",
    batchAddMore: "Add",
    batchClear: "Clear",
    batchSameFolder: "Same folder as source",
    batchReady: "Ready",
    batchCreateBtn: (n) => `Create ${n} .prproj`,
    batchCreateXmlBtn: (n) => `Create ${n} .xml`,
    batchConvertMixedBtn: (n) => `Convert ${n} files`,
    batchFilesCount: (n) => `${n} files`,
    batchWarnCount: (n) => (n === 1 ? "1 warning" : `${n} warnings`),
    batchOfflineCount: (n) => `${n} offline`,
    batchDoneWithWarnings: (n) => (n === 1 ? "1 with warnings" : `${n} with warnings`),
    unitSequence: (n) => (n === 1 ? "1 sequence" : `${n} sequences`),
    unitMedia: (n) => `${n} media`,
    unitBin: (n) => (n === 1 ? "1 bin" : `${n} bins`),
    unitTransition: (n) => (n === 1 ? "1 transition" : `${n} transitions`),
    unitObject: (n) => `${n} objects`,
    missingMediaHint: (n) =>
      n === 1
        ? "1 media file not found on this disk (check path remapping in Settings if needed)."
        : `${n} media files not found on this disk (check path remapping in Settings if needed).`,
  },
  tr: {
    dropHeading: "XML, OTIO, FCPXML veya .prproj bırak",
    dropSub: "tek veya çoklu dosya · seçmek için tıkla",
    dropAria: "Bir veya birden fazla XML, OTIO, FCPXML ya da Premiere Pro (.prproj) dosyası seç veya sürükle",
    settingsAria: "Ayarlar",
    settingsTitle: "Ayarlar",
    languageLabel: "Dil",
    mappingHeading: "Medya yolu eşleme",
    mappingDesc:
      "Mac'te kurgulayıp Windows'ta açılacak projeler için klasör önekini otomatik dönüştürür.",
    fromPlaceholder: "/Volumes/Proje",
    toPlaceholder: "D:\\Proje",
    fromAria: "Kaynak klasör",
    toAria: "Hedef klasör",
    removeAria: "Eşlemeyi kaldır",
    addMapping: "+ Eşleme ekle",
    done: "Tamam",
    closeAria: "Kapat",
    replace: "Değiştir",
    outputLabel: "Çıktı",
    changeOutputTitle: "Kayıt konumunu değiştir",
    convertBtn: ".prproj Oluştur",
    convertXmlBtn: ".xml Oluştur",
    convertingBtn: "Oluşturuluyor…",
    newFileBtn: "Yeni dosya",
    revealBtn: "Klasörde Göster",
    openDialogTitle: "XML, OTIO, FCPXML veya .prproj Seç",
    openFolderTitle: "Çıkış klasörü seç",
    saveDialogTitle: ".prproj Kaydet",
    saveXmlDialogTitle: "Resolve XML (.xml) Kaydet",
    invalidDropError: "FCP 7 XML (.xml), OpenTimelineIO (.otio), FCPXML (.fcpxml) veya Premiere Pro (.prproj) dosyası bırakın.",
    timelineAria: "Zaman çizelgesi önizlemesi",
    sequencesAria: "Sekanslar",
    batchAddMore: "Ekle",
    batchClear: "Temizle",
    batchSameFolder: "Kaynakla aynı klasör",
    batchReady: "Hazır",
    batchCreateBtn: (n) => `${n} .prproj Oluştur`,
    batchCreateXmlBtn: (n) => `${n} .xml Oluştur`,
    batchConvertMixedBtn: (n) => `${n} Dosyayı Dönüştür`,
    batchFilesCount: (n) => `${n} dosya`,
    batchWarnCount: (n) => `${n} uyarı`,
    batchOfflineCount: (n) => `${n} offline`,
    batchDoneWithWarnings: (n) => `${n} uyarılı`,
    unitSequence: (n) => `${n} sekans`,
    unitMedia: (n) => `${n} medya`,
    unitBin: (n) => `${n} bin`,
    unitTransition: (n) => `${n} geçiş`,
    unitObject: (n) => `${n} nesne`,
    missingMediaHint: (n) =>
      `${n} medya dosyası bu diskte bulunamadı (gerekirse Ayarlar'dan medya yolu eşleme ekleyin).`,
  },
};

const LANG_KEY = "xml2pr_lang_v1";

export function detectInitialLang(): Lang {
  try {
    const saved = localStorage.getItem(LANG_KEY);
    if (saved === "en" || saved === "tr") return saved;
  } catch {
    // ignore
  }
  return navigator.language.toLowerCase().startsWith("tr") ? "tr" : "en";
}

export function persistLang(lang: Lang): void {
  try {
    localStorage.setItem(LANG_KEY, lang);
  } catch {
    // ignore
  }
}
