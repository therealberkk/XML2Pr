<div align="center">

# XML2Pr

**DaVinci Resolve ve FCP 7 XML (`xmeml`) çıktısı veren diğer kurgu araçlarından doğrudan yerel Adobe Premiere Pro (`.prproj`) projesi üretin — Premiere kurulu olmadan, tamamen offline.**

[English](README.md) · **Türkçe**

[![Platform](https://img.shields.io/badge/platform-macOS%20%7C%20Windows-19191b?style=flat-square)](#hızlı-başlangıç)
[![Rust](https://img.shields.io/badge/çekirdek-Rust-19191b?style=flat-square)](#mimari)
[![Tauri](https://img.shields.io/badge/masaüstü-Tauri%202-19191b?style=flat-square)](#mimari)
[![Lisans: MIT](https://img.shields.io/badge/lisans-MIT-19191b?style=flat-square)](LICENSE)

<br />

<img src="docs/app-preview.png" alt="XML2Pr masaüstü uygulaması önizlemesi" width="100%" />

</div>

---

## Neden XML2Pr?

Kurgunuzu **DaVinci Resolve** üzerinde yapıyor (veya Adobe aboneliğinizi sonlandırdıysanız) ancak ara sıra müşteriye ya da ajansa doğrudan açılabilir bir `.prproj` rough cut teslim etmeniz gerekiyorsa, sadece *File → Import XML → Save* yapmak için ücretli Premiere Pro aboneliği tutmak zorunda kalıyorsunuz.

**XML2Pr** bu bağımlılığı ortadan kaldırır:

- **%100 offline ve hızlı** — Rust ile yazıldı; Adobe yazılımı kurulu olmadan milisaniyeler içinde dönüşüm yapar.
- **Temiz ve sade `.prproj` şeması** — Standart Premiere Pro proje grafiği (`Version="46"`) üretir. Premiere Pro geleneksel olarak eski proje dosyalarını açarken otomatik yükseltir; ancak Adobe'nin gelecekte yapabileceği köklü format değişiklikleri garanti edilemez.
- **Kare hassasiyetinde zamanlama** — Premiere'in `254.016.000.000` tick/sn tam sayı matematiğiyle **23.976, 24, 25, 29.97 DF/NDF, 30, 50, 59.94 DF/NDF ve 60 fps** ile **1080p, 4K UHD ve 9:16 Dikey** desteği.
- **Yerleşik Graph Integrity Validator** — `.prproj` olarak sıkıştırmadan önce tüm `ObjectID`/`ObjectRef` ve `ObjectUID`/`ObjectURef` bağlantılarını doğrular; bozuk proje dosyası üretimini engeller.
- **Mac ↔ Windows medya yolu eşleme** — Mac'te kurgulayıp Windows'a gönderirken klasör öneklerini otomatik dönüştürür (örn. `/Volumes/Proje` → `D:\Proje`).
- **Hafif masaüstü uygulaması** — ~11 MB Tauri 2 uygulaması (**Türkçe ve İngilizce** arayüz) + bağımsız `xml2pr` komut satırı aracı.

---

## Kullanım Önizlemesi

<div align="center">
<img src="docs/workflow-demo.gif" alt="XML2Pr kullanım akışı — Resolve XML sürükle, önizle, .prproj oluştur ve Finder'da gör" width="700" />
</div>

---

## Test Edilen Sürümler

Dönüştürücü çıktıları gerçek DaVinci Resolve XML'leriyle doğrudan Adobe Premiere Pro içinde açılarak doğrulanmıştır:

| Yazılım | Test Edilen Sürüm | Platform | Sonuç |
| :--- | :--- | :--- | :--- |
| **DaVinci Resolve** | `21.2.2` *(File → Export → Timeline → FCP 7 XML v5)* | macOS (Apple Silicon) | Doğrulandı |
| **Adobe Premiere Pro** | `Premiere Pro 2027` (`27.0.1`, build `27.0.1.7`, şema `Version="46"`) | macOS (Apple Silicon) | Doğrulandı — uyarısız açıldı |

> [!NOTE]
> **Diğer NLE ve kurgu araçları:** XML2Pr öncelikli olarak **DaVinci Resolve** ile test edilip doğrulanmıştır; ancak çekirdek parser standart **FCP 7 XML (`xmeml` v4 / v5)** şemasını okuduğu için Descript, Gling, TimeBolt, Shotcut, Kdenlive, Vegas Pro veya Premiere Pro'nun kendi XML çıktılarıyla da çalışır. Farklı bir araçta özel bir XML farkına rastlarsanız anonimleştirilmiş örneği [Issues](../../issues) üzerinden paylaşabilirsiniz.
>
> **Eski Premiere Pro sürümleri:** Daha eski Premiere sürümleri yüksek şema numaralı (`Version="46"`) projeleri açmaz. CLI'da `--schema-version` parametresiyle deneme yapılabilir ancak eski sürümler henüz resmi olarak test edilmemiştir. Windows ve farklı sürümlerden test bildirimlerinizi bekliyoruz.

---

## Gerçek Proje Dönüşüm Örnekleri

Aşağıdaki her iki örnek de `fixtures/resolve_xml/` klasöründe bulunur; repoyu klonladıktan sonra birebir çalıştırıp inceleyebilirsiniz:

### 1. Çok Kanallı Rough Cut (`02_resolve_roughcut.xml`)
Doğrudan **DaVinci Resolve 21.2.2**'den dışa aktarılmıştır (`1920×1080 @ 30 fps`):
- **Giriş:** 3 video kanalı (`V1` bağlı kesmeler + Resolve `-1` sınırlı Cross Dissolve, `V2` & `V3` bağımsız B-roll), 3 ses kanalı (`A1` bağlı stereo, `A2` stereo kanalda mono klip, `A3` kesilmiş stereo müzik), 4 medya dosyası.
- **Çıktı:** `14.0 KB` `.prproj` · **238 doğrulanmış Premiere nesnesi** · dönüşüm süresi **~5 ms**.
- **Komut:**
  ```bash
  xml2pr fixtures/resolve_xml/02_resolve_roughcut.xml -o roughcut.prproj
  ```

### 2. Çoklu FPS & Çözünürlük Paketi (`probe_all_specs.xml`)
Tek projede 10 farklı sekans:
- **Kare hızları:** `23.976`, `24`, `25`, `29.97 DF`, `29.97 NDF`, `30`, `50`, `59.94 DF`, `60 fps`
- **Çözünürlükler:** `1920×1080` (HD), `3840×2160` (4K UHD @ 60 fps), `1080×1920` (9:16 Dikey)
- **Kurgu öğeleri:** 3 Bin, bağlı stereo & mono ses kanalları, Cross Dissolve, `-12 dB` ses seviyesi, `%120` Scale / `5°` Rotation / `%75` Opacity, `%50` sabit hız, sekans & klip marker'ları.
- **Çıktı:** `27.3 KB` `.prproj` · **714 doğrulanmış Premiere nesnesi** · 10 sekansın tamamı Premiere Pro 2027'de sorunsuz açıldı.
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

XML2Pr, **rough cut ve temiz offline kurgu teslimi** için tasarlanmıştır. DaVinci Resolve'un FCP 7 XML çıktısı zaten özel efektleri dışa aktarmadığı için, XML2Pr kurgu iskeletini doğru aktarmaya odaklanır ve desteklenmeyen öğeleri açıkça raporlar.

| Özellik | Durum | Notlar |
| :--- | :---: | :--- |
| Çoklu video ve ses kanalları (`V1..Vn`, `A1..An`) | Destekleniyor | Kesmeler, boşluklar, in/out noktaları, devre dışı klipler |
| Kare hızları (23.976 – 60 fps, DF & NDF) | Destekleniyor | Kesin tam sayı tick dönüşümü + Premiere timecode kodları |
| Çözünürlükler (HD, 4K, 9:16 Dikey, özel) | Destekleniyor | Sekans ayarlarından birebir korunur |
| Linked / unlinked ses-görüntü klipleri | Destekleniyor | Premiere timeline bağlantı grupları korunur |
| Stereo & mono ses kanalları | Destekleniyor | Resolve tek-kanal stereo ve stereo üstü mono sesleri destekler |
| Klip ses seviyeleri (dB) | Destekleniyor | Premiere'in +15 dB headroom ölçeğine tam uyarlanır |
| Cross Dissolve geçişleri | Destekleniyor | Resolve'un `-1` geçiş sınırlarını doğru kesme noktasına çözer |
| Temel Motion & Opacity (sabit değerler) | Destekleniyor | Scale, Position, Rotation, Anchor Point, Opacity |
| Sabit hız değişimi ve ters oynatma | Destekleniyor | Örn. %50, %200, Reverse |
| Sekans & klip marker'ları, Bin klasörleri | Destekleniyor | Bin hiyerarşisi ve `DVAMarker` notları korunur |
| Renk düzenleme (LUT / Color node'ları) | Desteklenmiyor | Resolve FCP 7 XML çıktısında yer almaz |
| Fusion, Text+, Başlıklar, Adjustment Clip | Desteklenmiyor | Gerekirse teslim öncesi render alınmalıdır |
| Değişken hız rampaları / Keyframe eğrileri | Desteklenmiyor | Şimdilik yalnızca sabit değerler aktarılır |
| Compound / Nested klipler & 3. parti pluginler | Desteklenmiyor | Dışa aktarmadan önce *Decompose in Place* önerilir |

---

## Hızlı Başlangıç

### 1. DaVinci Resolve'dan XML Dışa Aktarma
Deliver sayfasından render almanıza **gerek yoktur**.
1. DaVinci Resolve'da zaman çizelgenizi açın.
2. **File → Export → Timeline…** (macOS'ta `Shift + Cmd + O`, Windows'ta `Shift + Ctrl + O`) menüsüne gidin.
3. **FCP 7 XML Files (`.xml`)** formatını seçip kaydedin.

### 2. XML2Pr Masaüstü Uygulaması ile Dönüştürme
1. [Releases](../../releases) sayfasından macOS (`.dmg`) veya Windows (`.exe` / `.msi`) sürümünü indirin.
2. `.xml` dosyasını pencereye sürükleyip bırakın — XML2Pr, kanalların ve kesmelerin orantılı mini timeline önizlemesini anında gösterir.
3. *(İsteğe bağlı)* Sağ üstteki ayar ikonundan dili (**English / Türkçe**) değiştirebilir veya **Mac ↔ Windows** medya yolu eşlemesi ekleyebilirsiniz.
4. **`.prproj Oluştur`** butonuna tıklayın ve **Klasörde Göster** ile dosyanızı teslim edin.

### 3. Komut Satırı (`xml2pr`) ile Kullanım
```bash
# Temel dönüşüm (timeline.xml yanına timeline.prproj üretir)
xml2pr timeline.xml

# Özel çıkış yolu
xml2pr timeline.xml -o teslim/rough_cut.prproj

# Mac -> Windows medya yolu eşleme
xml2pr timeline.xml -o teslim/rough_cut.prproj \
  --map-path "/Volumes/MusteriDisk=D:\\MusteriDisk"

# Dosya yazmadan JSON özet inceleme
xml2pr timeline.xml --inspect --json
```

---

## Mimari

```text
Resolve FCP 7 XML (.xml)
        │
        ▼
  fcp7_parser.rs        xmeml v4/v5 ayrıştırma, -1 geçiş çözümü, link & kanal haritası
        │
        ▼
   Canonical IR         Formattan bağımsız zaman çizelgesi modeli (ileride FCPXML / OTIO için)
        │
        ▼
  prproj_writer.rs      254.016.000.000 tick/sn hassasiyetinde Premiere nesne grafiği üretimi
        │
        ▼
   validator.rs         XML bütünlüğü ve tüm ObjectRef / ObjectURef hedeflerinin doğrulanması
        │
        ▼
   GZip → .prproj       Standart Adobe Premiere Pro proje dosyası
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

XML2Pr başlangıçta kendi kurgu iş akışımdaki sorunu çözmek için geliştirildi. Aynı problemle karşılaşan diğer editörlere de faydalı olması için açık kaynak olarak paylaşıyorum. Katkılar, hata bildirimleri ve örnek XML dosyaları memnuniyetle karşılanır.

Özellikle farklı kurgu programlarından gelen FCP 7 XML uç durumları, Windows veya eski Premiere Pro sürümlerindeki test geri bildirimleri, keyframe desteği ve FCPXML / OTIO giriş parser'ları çok faydalı olacaktır. Detaylar için [CONTRIBUTING.md](CONTRIBUTING.md) dosyasına göz atın.

## Lisans

[MIT](LICENSE)
