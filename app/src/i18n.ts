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
  convertingBtn: string;
  newFileBtn: string;
  revealBtn: string;
  openDialogTitle: string;
  saveDialogTitle: string;
  invalidDropError: string;
  timelineAria: string;
  sequencesAria: string;
  unitSequence: (n: number) => string;
  unitMedia: (n: number) => string;
  unitBin: (n: number) => string;
  unitTransition: (n: number) => string;
  unitObject: (n: number) => string;
}

export const COPY: Record<Lang, Copy> = {
  en: {
    dropHeading: "Drop XML",
    dropSub: "or click to choose",
    dropAria: "Drop or choose a DaVinci Resolve XML file",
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
    convertingBtn: "Creating…",
    newFileBtn: "New file",
    revealBtn: "Show in Folder",
    openDialogTitle: "Choose DaVinci Resolve XML",
    saveDialogTitle: "Save .prproj",
    invalidDropError: "Drop a DaVinci Resolve FCP 7 XML (.xml) file.",
    timelineAria: "Timeline preview",
    sequencesAria: "Sequences",
    unitSequence: (n) => (n === 1 ? "1 sequence" : `${n} sequences`),
    unitMedia: (n) => `${n} media`,
    unitBin: (n) => (n === 1 ? "1 bin" : `${n} bins`),
    unitTransition: (n) => (n === 1 ? "1 transition" : `${n} transitions`),
    unitObject: (n) => `${n} objects`,
  },
  tr: {
    dropHeading: "XML bırak",
    dropSub: "veya seçmek için tıkla",
    dropAria: "DaVinci Resolve XML dosyası seç veya sürükle",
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
    convertingBtn: "Oluşturuluyor…",
    newFileBtn: "Yeni dosya",
    revealBtn: "Klasörde Göster",
    openDialogTitle: "DaVinci Resolve XML Seç",
    saveDialogTitle: ".prproj Kaydet",
    invalidDropError: "DaVinci Resolve FCP 7 XML (.xml) dosyası bırakın.",
    timelineAria: "Zaman çizelgesi önizlemesi",
    sequencesAria: "Sekanslar",
    unitSequence: (n) => `${n} sekans`,
    unitMedia: (n) => `${n} medya`,
    unitBin: (n) => `${n} bin`,
    unitTransition: (n) => `${n} geçiş`,
    unitObject: (n) => `${n} nesne`,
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
