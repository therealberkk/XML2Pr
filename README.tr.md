<div align="center">

# XML2Pr

**DaVinci Resolve, Final Cut Pro ve diğer kurgu araçlarından çıkan FCP 7 XML (`.xml` / `xmeml`), OpenTimelineIO (`.otio`), FCPXML (`.fcpxml`) zaman çizelgelerini ve `.srt` altyazılarını doğrudan yerel Adobe Premiere Pro (`.prproj`) projesine dönüştürün — Premiere kurulu olmadan, tamamen offline.**

[English](README.md) · **Türkçe**

[![Platform](https://img.shields.io/badge/platform-macOS%20%7C%20Windows-19191b?style=flat-square)](#hızlı-başlangıç)
[![Rust](https://img.shields.io/badge/çekirdek-Rust-19191b?style=flat-square)](#mimari)
[![Tauri](https://img.shields.io/badge/masaüstü-Tauri%202-19191b?style=flat-square)](#mimari)
[![Lisans: AGPL v3](https://img.shields.io/badge/lisans-AGPL--3.0-19191b?style=flat-square)](LICENSE)

<br />

<img src="docs/app-preview-v3.png" alt="XML2Pr masaüstü uygulaması önizlemesi" width="100%" />

</div>

---

## Neden XML2Pr?

Kurgunuzu **DaVinci Resolve** veya **Final Cut Pro** üzerinde yapıyor (ya da Adobe aboneliğinizi sonlandırdıysanız) ancak ara sıra müşteriye ya da ajansa doğrudan açılabilir bir `.prproj` projesi teslim etmeniz gerekiyorsa, sadece *File → Import XML → Save* yapmak için ücretli Premiere Pro aboneliği tutmak zorunda kalıyorsunuz.

**XML2Pr** bu bağımlılığı ortadan kaldırır:

- **%100 offline ve hızlı** — Rust ile yazıldı; Adobe yazılımı kurulu olmadan milisaniyeler içinde dönüşüm yapar.
- **Evrensel giriş formatları (`.xml`, `.otio`, `.fcpxml`) + `.srt` altyazı** — FCP 7 XML, OpenTimelineIO ve Final Cut Pro X XML formatlarını otomatik algılar. Resolve `.otio` veya `.fcpxml` ile **Compound Clip**'ler bile doğrudan yerel Premiere **Nested Sequence** olarak aktarılır *(Resolve'un FCP 7 XML'inde Compound Clip'ler Media Offline olur)*. Aynı klasördeki eş isimli `.srt` dosyası otomatik olarak yerel Premiere **Captions (Altyazı)** kanalına gömülür.
- **Kapsamlı kurgu sadakati** — **Position, Scale, Rotation, Anchor Point & Opacity keyframe'leri** (**Bezier Easy Ease** eğrileri dahil), **Crop**, **Blend Mode** (`Screen`, `Multiply`, `Overlay`, `Add`…), **Horizontal/Vertical Flip**, **Audio Volume keyframe'leri & Pan**, **`Cmd+D` Constant Power ses geçişleri**, **Speed Ramp (Time Remapping)**, **Freeze Frame**, **Adjustment Layer**, **Klip Renk Etiketleri** ve **Nested / Compound Clip** desteği.
- **Toplu dönüştürme (Batch) & eksik medya kontrolü** — masaüstü uygulamasına birden fazla `.xml`, `.otio` ve `.fcpxml` dosyasını aynı anda sürükleyip bırakın veya CLI'a doğrudan klasör / çoklu dosya verin; diskte bulunmayan offline dosyaları teslim öncesi uyarır.
- **Temiz ve sade `.prproj` şeması** — Standart Premiere Pro proje grafiği (`Version="46"`) üretir. Premiere Pro geleneksel olarak eski proje dosyalarını açarken otomatik yükseltir; ancak Adobe'nin gelecekte yapabileceği köklü format değişiklikleri garanti edilemez.
- **Kare hassasiyetinde zamanlama** — Premiere'in `254.016.000.000` tick/sn tam sayı matematiğiyle **23.976, 24, 25, 29.97 DF/NDF, 30, 50, 59.94 DF/NDF ve 60 fps** ile **1080p, 4K UHD ve 9:16 Dikey** desteği.
- **Yerleşik Graph Integrity Validator** — `.prproj` olarak sıkıştırmadan önce tüm `ObjectID`/`ObjectRef` ve `ObjectUID`/`ObjectURef` bağlantılarını doğrular; bozuk proje dosyası üretimini engeller.
- **Mac ↔ Windows medya yolu eşleme** — Mac'te kurgulayıp Windows'a gönderirken klasör öneklerini otomatik dönüştürür (örn. `/Volumes/Proje` → `D:\Proje`).
- **Hafif masaüstü uygulaması** — ~11 MB Tauri 2 uygulaması (**Türkçe ve İngilizce** arayüz) + bağımsız `xml2pr` komut satırı aracı.

---

## Kullanım Önizlemesi

<div align="center">
<img src="docs/xml2pr-batch-demo-v3.gif" alt="XML2Pr toplu dönüştürme akışı — XML, OTIO ve FCPXML dosyalarını aynı anda sürükle, .prproj oluştur ve Finder'da gör" width="700" />
</div>

---

## Test Edilen Sürümler

Dönüştürücü çıktıları gerçek DaVinci Resolve XML, OTIO ve `.srt` dosyalarıyla doğrudan Adobe Premiere Pro içinde açılarak doğrulanmıştır:

| Yazılım | Test Edilen Sürüm | Platform | Sonuç |
| :--- | :--- | :--- | :--- |
| **DaVinci Resolve** | `21.2.2` *(File → Export → Timeline → FCP 7 XML v5 & OpenTimelineIO `.otio`)* | macOS (Apple Silicon) | Doğrulandı |
| **Adobe Premiere Pro** | `Premiere Pro 2027` (`27.0.1`, build `27.0.1.7`, şema `Version="46"`) | macOS (Apple Silicon) | Doğrulandı — uyarısız açıldı |

> [!NOTE]
> **Diğer NLE ve kurgu araçları:** XML2Pr öncelikli olarak **DaVinci Resolve** ile test edilip doğrulanmıştır; ancak motor standart **FCP 7 XML (`xmeml` v4 / v5)**, **OpenTimelineIO (`.otio`)** ve **Final Cut Pro X XML (`.fcpxml` v1.8–v1.11)** şemalarını okuduğu için Final Cut Pro, CapCut, Descript, Gling, TimeBolt, Shotcut, Kdenlive, Vegas Pro veya Premiere Pro'nun kendi çıktılarıyla da çalışır. Farklı bir araçta özel bir durumla karşılaşırsanız anonimleştirilmiş örneği [Issues](../../issues) üzerinden paylaşabilirsiniz.
>
> **Eski Premiere Pro sürümleri:** Daha eski Premiere sürümleri yüksek şema numaralı (`Version="46"`) projeleri açmaz. CLI'da `--schema-version` parametresiyle deneme yapılabilir ancak eski sürümler henüz resmi olarak test edilmemiştir. Windows ve farklı sürümlerden test bildirimlerinizi bekliyoruz.

---

## Gerçek Proje Dönüşüm Örnekleri

Aşağıdaki her iki örnek de `fixtures/resolve_xml/` klasöründe bulunur; repoyu klonladıktan sonra birebir çalıştırıp inceleyebilirsiniz:

### 1. Çok Kanallı Rough Cut (`02_resolve_roughcut.xml`)
Doğrudan **DaVinci Resolve 21.2.2**'den dışa aktarılmıştır (`1920×1080 @ 30 fps`):
- **Giriş:** 3 video kanalı (`V1` bağlı kesmeler + Resolve `-1` sınırlı Cross Dissolve, `V2` & `V3` bağımsız B-roll), 3 ses kanalı (`A1` bağlı stereo, `A2` stereo kanalda mono klip, `A3` kesilmiş stereo müzik), 4 medya dosyası.
- **Çıktı:** `14.4 KB` `.prproj` · **238 doğrulanmış Premiere nesnesi** · dönüşüm süresi **~5 ms**.
- **Komut:**
  ```bash
  xml2pr fixtures/resolve_xml/02_resolve_roughcut.xml -o roughcut.prproj
  ```

### 2. Çoklu FPS & Çözünürlük Paketi (`probe_all_specs.xml`)
Tek projede 10 farklı sekans:
- **Kare hızları:** `23.976`, `24`, `25`, `29.97 DF`, `29.97 NDF`, `30`, `50`, `59.94 DF`, `60 fps`
- **Çözünürlükler:** `1920×1080` (HD), `3840×2160` (4K UHD @ 60 fps), `1080×1920` (9:16 Dikey)
- **Kurgu öğeleri:** 3 Bin, bağlı stereo & mono ses kanalları, Cross Dissolve, `-12 dB` ses seviyesi, `%120` Scale / `5°` Rotation / `%75` Opacity, `%50` sabit hız, sekans & klip marker'ları.
- **Çıktı:** `27.4 KB` `.prproj` · **714 doğrulanmış Premiere nesnesi** · 10 sekansın tamamı Premiere Pro 2027'de sorunsuz açıldı.
- **Komut:**
  ```bash
  xml2pr fixtures/resolve_xml/probe_all_specs.xml -o all_specs.prproj
  ```

---

## Timeline Karşılaştırması (DaVinci Resolve → Premiere Pro)

| Kaynak Timeline — DaVinci Resolve `21.2.2` | Dönüştürülmüş `.prproj` — Adobe Premiere Pro `27.0.1` |
| :---: | :---: |
| <img src="docs/resolve-timeline.png" alt="DaVinci Resolve 21.2.2 kaynak rough cut zaman çizelgesi" width="100%" /> | <img src="docs/premiere-timeline.png" alt="Adobe Premiere Pro 27.0.1 içinde açılan dönüştürülmüş .prproj zaman çizelgesi" width="100%" /> |

---

## Ne Geçer, Ne Geçmez? (Dürüst Uyumluluk Tablosu)

XML2Pr, **kurgu zaman çizelgeleri ve temiz offline proje teslimi** için tasarlanmıştır. Desteklenmeyen özel efektler (Fairlight Reverb/EQ, renk LUT'ları, Fusion vb.) güvenli biçimde atlanır ve uyarı olarak raporlanır.

| Özellik | Durum | Notlar |
| :--- | :---: | :--- |
| Çoklu video ve ses kanalları (`V1..Vn`, `A1..An`) | Destekleniyor | Kesmeler, boşluklar, in/out noktaları, devre dışı klipler, kanal kilidi/mute |
| Kare hızları (23.976 – 60 fps, DF & NDF) | Destekleniyor | Kesin tam sayı tick dönüşümü + Premiere timecode kodları |
| Çözünürlükler (HD, 4K, 9:16 Dikey, özel) | Destekleniyor | Sekans ayarlarından birebir korunur |
| Linked / unlinked ses-görüntü klipleri | Destekleniyor | Premiere timeline bağlantı grupları korunur |
| Stereo & mono ses kanalları | Destekleniyor | Resolve tek-kanal stereo ve stereo üstü mono sesleri destekler |
| Klip ses seviyeleri (dB), **Volume keyframe'leri** ve **Pan** | Destekleniyor | Premiere'in +15 dB headroom ve stereo balans ölçeğine tam uyarlanır |
| **Ses Geçişleri (`Cmd+D` Constant Power)** | Destekleniyor | Resolve ses geçişlerini Premiere Constant Power'a çevirir |
| Video Cross Dissolve geçişleri | Destekleniyor | Resolve'un `-1` geçiş sınırlarını doğru kesme noktasına çözer |
| **Position, Scale, Rotation, Anchor Point & Opacity keyframe'leri** | Destekleniyor | Sabit ve animasyonlu keyframe'ler + **Bezier Easy Ease** eğrileri |
| **Crop, Blend Mode ve Horizontal/Vertical Flip** | Destekleniyor | `AE.ADBE AECrop`, Screen/Multiply/Overlay/Add…, yatay/dikey aynalama |
| **Speed Ramp (Time Remapping)**, sabit hız, ters oynatma ve **Freeze Frame** | Destekleniyor | Resolve Retime eğrileri ve Freeze Frame yerel Premiere Time Remapping'e aktarılır |
| **Nested / Compound Clip'ler** | Destekleniyor | `.otio` (`Stack.1`), `.fcpxml` (`<ref-clip>`) ve FCP 7 XML `<sequence>` üzerinden gerçek Premiere Nested Sequence* |
| **Adjustment Clip → Premiere Adjustment Layer** | Destekleniyor | Sentetik Premiere Adjustment Layer doğru zaman aralığına yerleştirilir |
| **Altyazı (`.srt`) → Yerel Premiere Captions Kanalı** | Destekleniyor | Tam Türkçe UTF-8 desteği; eş isimli `.srt` otomatik veya CLI `--srt` ile eklenir |
| **Klip Renk Etiketleri**, Sekans & Klip Marker'ları, Bin'ler | Destekleniyor | Renk etiketleri, Bin hiyerarşisi ve `DVAMarker` notları korunur |
| **OpenTimelineIO (`.otio`)** ve **Final Cut Pro X (`.fcpxml`)** | Destekleniyor | `.xml` ile birlikte otomatik algılanır |
| **Toplu dönüştürme (Batch) & Eksik Medya Kontrolü** | Destekleniyor | Çoklu sürükle-bırak kuyruğu + dönüşüm öncesi offline medya uyarısı |
| Renk düzenleme (LUT / Color node'ları) | Desteklenmiyor | Resolve XML / OTIO çıktısında yer almaz |
| Fusion, Text+, stilize başlıklar | Desteklenmiyor | Gerekirse teslim öncesi render alınmalıdır |
| Fairlight / Ses efektleri (Reverb, EQ, Compressor, VST/AU) | Desteklenmiyor | Resolve XML / OTIO'ya yazılmaz — gerekirse ses stem (`.wav`) alınmalıdır |

*\*Resolve Compound Clip notu:* DaVinci Resolve'un FCP 7 `.xml` çıktısı Compound Clip içeriğini boş bırakır (`<pathurl>` boş gelir). Timeline'ınızda Compound Clip varsa Resolve'dan **OpenTimelineIO (`.otio`)** olarak dışa aktarın — XML2Pr bunları düzenlenebilir Premiere Pro Nested Sequence'a dönüştürür.

---

## Hızlı Başlangıç

### 1. DaVinci Resolve (veya Final Cut Pro) Dışa Aktarma
Deliver sayfasından render almanıza **gerek yoktur**.
1. DaVinci Resolve'da zaman çizelgenizi açın.
2. **File → Export → Timeline…** (macOS'ta `Shift + Cmd + O`, Windows'ta `Shift + Ctrl + O`) menüsüne gidin.
3. **OpenTimelineIO (`.otio`)** *(Compound Clip varsa önerilir)*, **FCP 7 XML (`.xml`)** veya **FCPXML (`.fcpxml`)** formatını seçip kaydedin.
4. *(İsteğe bağlı — Altyazı)* **File → Export → Subtitle… (`.srt`)** ile aynı klasöre aynı isimle kaydederseniz XML2Pr altyazıları otomatik olarak yerel Premiere Captions kanalına gömer.

### 2. XML2Pr Masaüstü Uygulaması ile Dönüştürme
1. [Releases](../../releases) sayfasından macOS (`.dmg`) veya Windows (`.exe` / `.msi`) sürümünü indirin.
2. Mini timeline önizlemesi için **tek** bir `.xml` / `.otio` / `.fcpxml` dosyası — veya toplu dönüştürme için **birden fazla dosyayı aynı anda** pencereye sürükleyip bırakın.
3. *(İsteğe bağlı)* Sağ üstteki ayar ikonundan dili (**English / Türkçe**) değiştirebilir veya **Mac ↔ Windows** medya yolu eşlemesi ekleyebilirsiniz.
4. **`.prproj Oluştur`** (veya **N .prproj Oluştur**) butonuna tıklayın ve **Klasörde Göster** ile dosyalarınızı teslim edin.

### 3. Komut Satırı (`xml2pr`) ile Kullanım
```bash
# Tek dosya dönüşümü (.xml, .otio veya .fcpxml — kaynağın yanına .prproj üretir)
xml2pr timeline.xml
xml2pr timeline.otio
xml2pr timeline.fcpxml

# .srt altyazıyı yerel Premiere Captions kanalı olarak gömme
# (aynı klasörde aynı isimli timeline.srt varsa otomatik algılanır!)
xml2pr timeline.otio --srt altyazi.srt -o teslim/kurgu.prproj

# Birden fazla dosyayı veya tüm klasörü toplu dönüştürme
xml2pr roughcut.xml nested_ramp.otio cut.fcpxml -o teslim/
xml2pr ./export_klasoru -o ./premiere_projeleri

# Mac -> Windows medya yolu eşleme
xml2pr timeline.otio -o teslim/rough_cut.prproj \
  --map-path "/Volumes/MusteriDisk=D:\\MusteriDisk"

# Dosya yazmadan JSON özet ve eksik medya kontrolü
xml2pr timeline.otio --inspect --json
```

---

## Mimari

```text
FCP 7 XML (.xml)       ──▶  fcp7_parser.rs   ┐
OpenTimelineIO (.otio) ──▶  otio_parser.rs   ├──▶  Canonical IR  ──▶  prproj_writer.rs  ──▶  validator.rs  ──▶  GZip → .prproj
FCPXML (.fcpxml)       ──▶  fcpxml_parser.rs │          ▲
SubRip (.srt)          ──▶  srt_parser.rs    ┘──────────┘
```

- **`fcp7_parser.rs`** — `xmeml` v4/v5 ayrıştırma, `-1` geçiş çözümü, keyframe'ler (+ Bezier ease), Crop, Blend Mode, Flip, nested `<sequence>` klipleri, Freeze Frame, Adjustment Clip ve `timeremap` hız rampaları.
- **`otio_parser.rs`** — Resolve `Stack.1` Compound Clip'leri, `TimeEffect.1` hız rampaları, `FreezeFrame.1`, Transform/Opacity/Crop/Volume keyframe'leri (+ Bezier ease), Adjustment Clip, ses geçişleri, link grupları ve marker'lar.
- **`fcpxml_parser.rs`** — Final Cut Pro X `.fcpxml` v1.8–v1.11 kaynakları, spine, bağlı kanallar, `<ref-clip>` compound clip'ler, transform/crop/blend/volume ayarları ve `<timeMap>`.
- **`srt_parser.rs`** — UTF-8 `.srt` altyazı dosyalarını yerel Premiere `CaptionDataClipTrack` öğelerine dönüştürür.
- **`prproj_writer.rs`** — Nested sekansları bağımlılık sırasıyla yazar ve `254.016.000.000` tick/sn hassasiyetinde Premiere nesne grafiği üretir.
- **`validator.rs`** — GZip sıkıştırmasından önce XML bütünlüğünü ve tüm `ObjectRef` / `ObjectURef` hedeflerini doğrular.

### Klasör Yapısı
```text
├── crates/
│   ├── prproj-core/    # Arayüzsüz Rust motoru (FCP7, OTIO, FCPXML & SRT parser, IR, .prproj yazıcı, doğrulayıcı)
│   └── cli/            # Bağımsız `xml2pr` komut satırı aracı (tekli, toplu & --srt)
├── app/                # Tauri 2 + TypeScript masaüstü uygulaması (EN / TR, tekli önizleme, toplu kuyruk & offline kontrol)
├── docs/               # README önizleme görselleri & toplu dönüştürme GIF'i
├── fixtures/           # Temizlenmiş FCP 7 XML test örnekleri
└── .github/workflows/  # CI & otomatik macOS / Windows release derlemeleri
```

---

## Kaynak Koddan Derleme

### Gereksinimler
- [Rust](https://rustup.rs/) (stable)
- [Node.js](https://nodejs.org/) 20+ (sadece Tauri masaüstü uygulaması için)

### Testler ve CLI Derleme
```bash
cargo test --workspace
cargo build --release -p xml2pr
# Çıktı: target/release/xml2pr
```

### Masaüstü Uygulamasını Derleme (macOS / Windows)
```bash
cd app
npm install
npx tauri build
```

---

## Katkıda Bulunma

XML2Pr başlangıçta kendi kurgu iş akışımdaki sorunu çözmek için geliştirildi. Aynı problemle karşılaşan diğer editörlere de faydalı olması için açık kaynak olarak paylaşıyorum. Katkılar, hata bildirimleri ve örnek XML / OTIO / FCPXML dosyaları memnuniyetle karşılanır.

Özellikle farklı kurgu programlarından gelen uç durumlar, Windows veya eski Premiere Pro sürümlerindeki test geri bildirimleri ve altyazı/başlık stil seçenekleri çok faydalı olacaktır. Detaylar için [CONTRIBUTING.md](CONTRIBUTING.md) dosyasına göz atın.

## Lisans

[GNU AGPL v3.0](LICENSE)
