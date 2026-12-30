<div align="center">

# XML2Pr

**Timeline dosyalarını yerel Premiere Pro projelerine dönüştürün.**

DaVinci Resolve XML, OpenTimelineIO ve FCPXML için ücretsiz, açık kaynak masaüstü uygulaması ve CLI. Tamamen offline. Adobe kurulumu gerektirmez.

[English](README.md) · **Türkçe**

[İndir](#indir) · [Hızlı Başlangıç](#hızlı-başlangıç) · [Özellikler](#temel-özellikler) · [Uyumluluk](#uyumluluk) · [CLI](#cli) · [Derleme](#kaynak-koddan-derleme) · [Katkıda Bulunma](#katkıda-bulunma)

[![Sürüm](https://img.shields.io/github/v/release/therealberkk/XML2Pr?style=flat-square&color=19191b&label=s%C3%BCr%C3%BCm)](https://github.com/therealberkk/XML2Pr/releases/latest)
[![Platform](https://img.shields.io/badge/platform-macOS%20%7C%20Windows-19191b?style=flat-square)](#indir)
[![Çekirdek](https://img.shields.io/badge/%C3%A7ekirdek-Rust-19191b?style=flat-square)](#teknik-mimari)
[![Lisans](https://img.shields.io/badge/lisans-AGPL--3.0-19191b?style=flat-square)](LICENSE)

<br />

[![macOS için İndir](https://img.shields.io/badge/macOS_i%C3%A7in_%C4%B0ndir-Apple_Silicon_%26_Intel-ededed?style=for-the-badge&labelColor=19191b&logo=apple&logoColor=ffffff)](https://github.com/therealberkk/XML2Pr/releases/latest)
&nbsp;
[![Windows için İndir](https://img.shields.io/badge/Windows_i%C3%A7in_%C4%B0ndir-x64_Kurulum-ededed?style=for-the-badge&labelColor=19191b&logo=data%3Aimage%2Fsvg%2Bxml%3Bbase64%2CPHN2ZyB4bWxucz0iaHR0cDovL3d3dy53My5vcmcvMjAwMC9zdmciIHZpZXdCb3g9IjAgMCAxNiAxNiIgZmlsbD0iI2ZmZmZmZiI%2BPHBhdGggZD0iTTAgMGg3LjV2Ny41SDB6bTguNSAwSDE2djcuNUg4LjV6TTAgOC41aDcuNVYxNkgwem04LjUgMEgxNlYxNkg4LjV6Ii8%2BPC9zdmc%2B)](https://github.com/therealberkk/XML2Pr/releases/latest)
&nbsp;
[![CLI İkili Dosyaları](https://img.shields.io/badge/CLI_%C4%B0kili_Dosyalar%C4%B1-macOS_%26_Windows-232326?style=for-the-badge&labelColor=19191b&logo=data%3Aimage%2Fsvg%2Bxml%3Bbase64%2CPHN2ZyB4bWxucz0iaHR0cDovL3d3dy53My5vcmcvMjAwMC9zdmciIHZpZXdCb3g9IjAgMCAxNiAxNiIgZmlsbD0ibm9uZSIgc3Ryb2tlPSIjZmZmZmZmIiBzdHJva2Utd2lkdGg9IjIiIHN0cm9rZS1saW5lY2FwPSJyb3VuZCIgc3Ryb2tlLWxpbmVqb2luPSJyb3VuZCI%2BPHBhdGggZD0iTTIgNGw0IDQtNCA0TTggMTJoNiIvPjwvc3ZnPg%3D%3D)](#indir)

<br />

<img src="docs/app-preview-v3.png" alt="Sürükle bırak alanı ve orantılı mini timeline önizlemesi ile XML2Pr masaüstü uygulaması" width="100%" />

</div>

---

## Kullanım Önizlemesi

<div align="center">
<img src="docs/xml2pr-batch-demo-v3.gif" alt=".xml, .otio ve .fcpxml dosyalarını aynı anda .prproj projesine çeviren ve Finder'da gösteren XML2Pr toplu dönüştürme akışı" width="700" />
</div>

### Timeline Karşılaştırması (DaVinci Resolve → Premiere Pro)

| DaVinci Resolve `21.2.2` Kaynak Timeline | Adobe Premiere Pro `27.0.1` Dönüştürülmüş `.prproj` |
| :---: | :---: |
| <img src="docs/resolve-timeline.png" alt="DaVinci Resolve 21.2.2 kaynak rough cut timeline" width="100%" /> | <img src="docs/premiere-timeline.png" alt="Adobe Premiere Pro 27.0.1 içinde açılan dönüştürülmüş .prproj timeline" width="100%" /> |

---

## Genel Bakış

XML2Pr, kurgu değişim dosyalarından (`.xml`, `.otio`, `.fcpxml`) ve eşleştirilmiş SubRip altyazılarından (`.srt`) doğrudan GZip sıkıştırmalı yerel Adobe Premiere Pro proje dosyaları (`.prproj`) üretir. Adobe yazılımı, internet bağlantısı veya bulut yüklemesi gerektirmeden tamamen bilgisayarınızda çalışır.

DaVinci Resolve'da kurgu yapıp müşteriye düzenlenebilir `.prproj` teslim eden freelance editörler, macOS ve Windows iş istasyonları arasında farklı disk yollarıyla proje paylaşan ekipler ve timeline dönüşümünü CLI üzerinden otomatikleştiren geliştiriciler için tasarlanmıştır. Üretilen her dosya, sıkıştırılmadan önce dahili XML nesne grafiği bütünlük kontrolünden (`ObjectID`/`ObjectRef` ve `ObjectUID`/`ObjectURef`) geçer.

---

## Temel Özellikler

- **Çoklu timeline girişi:** FCP 7 XML (`.xml` v4/v5), OpenTimelineIO (`Resolve_OTIO` üst verili `.otio`) ve Final Cut Pro X XML (`.fcpxml`) formatlarını otomatik algılar.
- **Kesmelerin ötesinde kurgu aktarımı:** Çoklu video/ses kanalları, bağlı klipler, Cross Dissolve ve Constant Power geçişleri, video/ses keyframe'leri, Easy Ease eğrileri, crop, blend mode, flip, speed ramp, freeze frame, adjustment layer, nested compound clip, marker, bin ve klip etiketlerini aktarır.
- **Kesin Premiere zaman tabanı:** Premiere Pro'nun `254.016.000.000` tick/saniye tam sayı aritmetiğiyle 23.976, 24, 25, 29.97 DF/NDF, 30, 50, 59.94 DF/NDF ve 60 fps ile 48 kHz ses hizalamasını hesaplar.
- **Masaüstü uygulaması ve CLI:** Orantılı mini timeline önizlemesi ve sürükle-bırak toplu dönüştürme kuyruğu sunan hafif yerel Tauri 2 uygulaması (İngilizce/Türkçe) ile bağımsız `xml2pr` CLI ikili dosyası.
- **Platformlar arası yol eşleme ve eksik medya kontrolü:** Klasör öneklerini otomatik dönüştürür (örn. `/Volumes/Musteri` → `D:\Musteri`) ve teslim öncesi diskte bulunmayan yerel dosyaları raporlar.

### `.srt` Dosyasından Yerel Premiere Pro Captions Kanalı

Herhangi bir timeline dosyasıyla birlikte bir SubRip altyazı dosyası eşleştirerek tam UTF-8 destekli, düzenlenebilir yerel Premiere Pro captions kanalı (`CaptionDataClipTrack`) oluşturabilirsiniz:

```text
timeline.otio
timeline.srt
→ düzenlenebilir Premiere Pro captions kanalı içeren timeline.prproj
```

- Aynı klasördeki eş isimli `<dosya>.srt` dosyası masaüstü uygulamasında ve CLI'da otomatik algılanır; CLI'da `--srt` ile de açıkça belirtilebilir.
- `.srt` dosyaları bir timeline girişiyle (`.xml`, `.otio` veya `.fcpxml`) eşleştirilerek kullanılır; tek başına timeline girişi değildir.
- Altyazılar Premiere Pro'nun varsayılan caption stilini kullanır; özel font, renk veya konum stilleri taşınmaz.

> [!TIP]
> **DaVinci Resolve'da Compound Clip kullanıyorsanız:** FCP 7 XML yerine **OpenTimelineIO (`.otio`)** formatında dışa aktarın. DaVinci Resolve'un FCP 7 XML exporter'ı Compound Clip içeriğini boş bırakarak `<pathurl>` alanını siler ve klipler Premiere Pro'da Media Offline açılır. Resolve'un `.otio` çıktısı ise Compound Clip kanal yapısını (`Stack.1`) korur; XML2Pr bunları düzenlenebilir Premiere Pro Nested Sequence'a dönüştürür.

---

## İndir

Masaüstü kurulum dosyaları adlarında sürüm numarası taşıdığı için aşağıdaki bağlantılar en güncel GitHub Releases sayfasına yönlendirir. Bağımsız CLI ikili dosyaları sabit dosya adı kullanır ve doğrudan indirilir.

| Platform | Masaüstü Kurulum | Bağımsız CLI (Doğrudan İndir) |
| :--- | :--- | :--- |
| macOS (Apple Silicon) | [`aarch64.dmg` İndir (Son Sürüm)](https://github.com/therealberkk/XML2Pr/releases/latest) | [xml2pr-cli-macos-arm64](https://github.com/therealberkk/XML2Pr/releases/latest/download/xml2pr-cli-macos-arm64) |
| macOS (Intel) | [`x64.dmg` İndir (Son Sürüm)](https://github.com/therealberkk/XML2Pr/releases/latest) | [xml2pr-cli-macos-x64](https://github.com/therealberkk/XML2Pr/releases/latest/download/xml2pr-cli-macos-x64) |
| Windows (x64) | [`x64-setup.exe` / `.msi` İndir (Son Sürüm)](https://github.com/therealberkk/XML2Pr/releases/latest) | [xml2pr-cli-windows-x64.exe](https://github.com/therealberkk/XML2Pr/releases/latest/download/xml2pr-cli-windows-x64.exe) |

> [!NOTE]
> Sürüm dosyaları şu an kod imzalı değildir. macOS'ta ilk açılışta uygulamaya sağ tıklayıp **Aç** deyin (veya *Sistem Ayarları -> Gizlilik ve Güvenlik* altından izin verin). Windows'ta SmartScreen uyarısı çıkarsa **Ek bilgi -> Yine de çalıştır** seçeneğini kullanın.

---

## Hızlı Başlangıç

1. **DaVinci Resolve'dan dışa aktarın** (Deliver sayfasından render almanız gerekmez): timeline açıkken **File -> Export -> Timeline...** (macOS `Shift + Cmd + O`, Windows `Shift + Ctrl + O`) menüsünden **OpenTimelineIO (`.otio`)** (Compound Clip varsa önerilir) veya **FCP 7 XML Files (`.xml`)** olarak kaydedin.
2. **İsteğe bağlı altyazı:** **File -> Export -> Subtitle... (`.srt`)** ile aynı klasöre aynı dosya adıyla kaydedin.
3. **XML2Pr ile dönüştürün:** bir veya birden fazla `.xml`, `.otio` ya da `.fcpxml` dosyasını pencereye bırakın, mini timeline önizlemesini veya kuyruğu kontrol edip **`.prproj` Oluştur** butonuna basın.

Masaüstü uygulamasında sağ üstteki **Ayarlar** ikonundan dili (**English** / **Türkçe**) değiştirebilir ve kalıcı **Medya yolu eşleme** kuralları (`Kaynak klasör` -> `Hedef klasör`) tanımlayabilirsiniz.

---

## CLI

```bash
# Tek dosya dönüştürme (giriş dosyasının yanına <giriş>.prproj yazar)
xml2pr timeline.otio

# Özel çıkış yolu ve eşleştirilmiş .srt altyazı
xml2pr timeline.otio --srt altyazi.srt -o teslim/rough_cut.prproj

# Birden fazla dosyayı veya tüm klasörü çıkış klasörüne toplu dönüştürme
xml2pr roughcut.xml nested_ramp.otio cut.fcpxml -o teslim/
xml2pr ./resolve_exportlari -o ./premiere_projeleri

# macOS yollarını Windows sürücü harflerine eşleme (tekrarlanabilir)
xml2pr timeline.otio -o teslim/rough_cut.prproj \
  --map-path "/Volumes/MusteriDisk=D:\MusteriDisk"

# Dosya yazmadan timeline özetini ve eksik medya yollarını JSON olarak inceleme
xml2pr timeline.otio --inspect --json
```

<details>
<summary>Tüm CLI Seçenekleri</summary>

| Bayrak | Açıklama |
| :--- | :--- |
| `<INPUTS>...` | Bir veya daha fazla `.xml`, `.otio`, `.fcpxml` dosyası ya da bu dosyaları içeren klasörler |
| `-o, --output <OUTPUT>` | Tek girişte `.prproj` çıkış dosyası, toplu modda çıkış klasörü |
| `--srt <FILE>` | Premiere Captions kanalı olarak gömülecek isteğe bağlı `.srt` altyazı dosyası |
| `--map-path <FROM=TO>` | Medya yolları için önek değiştirme kuralı (birden fazla kez kullanılabilir) |
| `--schema-version <N>` | İç `<Project Version="...">` şema numarası (varsayılan: `46`) |
| `--inspect` | Çıkış dosyası yazmadan timeline bilgilerini ayrıştırıp raporlar |
| `-f, --force` | Mevcut `.prproj` dosyalarını reddetmek yerine üzerine yazar |
| `--json` | Dönüşüm veya inceleme raporunu JSON formatında yazdırır |
| `-V, --version` | CLI sürümünü yazdırır |

</details>

---

## Uyumluluk

Geliştirme durumu ve doğrulama durumu ayrı sütunlarda belirtilmiştir. Dahili XML grafik doğrulaması dosya yapısının bütünlüğünü kontrol eder; Premiere Pro içindeki görsel veya zamansal doğruluğu tek başına kanıtlamaz. Yalnızca Adobe Premiere Pro içinde bizzat test edilmiş özellikler **Doğrulandı** olarak işaretlenmiştir.

- **Destek:** `Destekleniyor` · `Kısmi` · `Formata bağlı` · `Desteklenmiyor`
- **Doğrulama:** `Doğrulandı` (Premiere Pro `27.0.1` içinde manuel test edildi) · `Yalnızca otomatik test` (`prproj-core` testleriyle kapsanır, Premiere Pro'da manuel test edilmedi) · `Geliştirildi` (kaynak kodda mevcut, özel otomatik veya manuel doğrulama yok) · `Yok`

| Özellik | Destek | Doğrulama | Notlar |
| :--- | :--- | :--- | :--- |
| Çoklu video ve ses kanalları (`V1..Vn`, `A1..An`) | Destekleniyor | Doğrulandı | Kesmeler, boşluklar ve in/out noktaları doğrulandı; devre dışı klipler ve kanal kilidi/mute geliştirildi |
| Kare hızları (23.976, 24, 25, 29.97 DF/NDF, 30, 50, 59.94 DF, 60 fps) | Destekleniyor | Doğrulandı | 10 sekanslı paketle doğrulandı (`59.94 NDF` yalnızca otomatik test) |
| Çözünürlükler (1080p, 4K UHD, 9:16 Dikey, özel) | Destekleniyor | Doğrulandı | Sekans format özelliklerinden korunur |
| Bağlı (linked) video ve ses klipleri | Destekleniyor | Doğrulandı | `.xml` ve Resolve `.otio` için `<Link>` grupları doğrulandı (`.fcpxml` yalnızca otomatik test) |
| Stereo ve mono ses kanalları | Destekleniyor | Doğrulandı | Tek kanal stereo, split-stereo bağlantıları ve stereo kanalda mono klipler |
| Klip ses seviyeleri (dB) ve volume keyframe'leri | Destekleniyor | Doğrulandı | Premiere'in +15 dB headroom ölçeğine (`0 dB = 0.177828`) uyarlanır |
| Ses geçişleri (`Cmd+D` Constant Power) | Destekleniyor | Doğrulandı | `Constant Power` doğrulandı; `Constant Gain` ve `Exponential Fade` geliştirildi |
| Video Cross Dissolve geçişleri | Destekleniyor | Doğrulandı | FCP 7 XML `-1` geçiş sınırlarını çözer; dissolve dışı geçişler uyarı ile düşer |
| Position, Scale, Rotation, Anchor Point, Opacity | Destekleniyor | Doğrulandı | `.xml` ve `.otio`'da sabit ve keyframe'li; `.fcpxml`'de yalnızca sabit (yalnızca otomatik test) |
| Bezier / Easy Ease keyframe eğrileri | Kısmi | Doğrulandı | Resolve `<inbez>`/`<outbez>` ve OTIO `InBez`/`OutBez` noktalarını tekdüze `%33.3` Easy Ease olarak eşler; özel teğet kolları yaklaşık aktarılır |
| Crop (`Left`, `Top`, `Right`, `Bottom`) | Destekleniyor | Doğrulandı | `.xml`, `.otio` ve `.fcpxml` üzerinden `AE.ADBE AECrop` efektine eşlenir |
| Speed Ramp (değişken Time Remapping) | Kısmi | Doğrulandı | Doğrusal hız segmentleri `<TimeRemapping>` ile aktarılır; kavisli rampa kolları korunmaz |
| Freeze Frame (Frame Hold) | Destekleniyor | Doğrulandı | `<TimeRemapping>` sabit kare eğrisiyle aktarılır (+1.000.000 kareye kadar uzatılabilir) |
| Sabit hız değişimi ve ters oynatma (reverse) | Destekleniyor | Doğrulandı | `<PlaybackSpeed>` ve `<Reverse>` uygular |
| Nested / Compound Clip | Formata bağlı | Doğrulandı (`.otio`) | Resolve `.otio` (`Stack.1`) Nested Sequence olarak doğrulandı; FCP 7 XML `<sequence>` ve `.fcpxml` `<ref-clip>` yalnızca otomatik test; Resolve FCP 7 XML içeriği boşaltır |
| Altyazı (`.srt`) → Captions kanalı | Kısmi | Doğrulandı | UTF-8 destekli yerel `CaptionDataClipTrack` doğrulandı; yalnızca Premiere varsayılan stili kullanılır |
| Sekans/klip marker'ları ve Bin klasörleri | Destekleniyor | Doğrulandı | `DVAMarker` notları ve `.xml` bin hiyerarşisi korunur |
| Blend Mode (`Screen`, `Multiply`, `Overlay` vb.) | Destekleniyor | Yalnızca otomatik test | `AE.ADBE Opacity` Blend Mode enum değerlerine eşlenir |
| Horizontal ve Vertical Flip | Destekleniyor | Yalnızca otomatik test | `AE.ADBE Horizontal Flip` ve `AE.ADBE Vertical Flip` olarak aktarılır |
| Adjustment Clip | Destekleniyor | Yalnızca otomatik test | Sentetik Premiere `Adjustment Layer` öğesine dönüştürülür (`.xml` ve `.otio`) |
| Klip etiket renkleri | Destekleniyor | Yalnızca otomatik test | Premiere `BE.Prefs.LabelColors` eşlemelerine aktarılır |
| Audio Pan | Kısmi | Yalnızca otomatik test | Tüm kliplerde ortak pan varsa kanal dengesine (`Balance`) uyarıyla uygulanır; karışık pan içeren kanallar uyarıyla merkezde (`0.00`) bırakılır |
| Final Cut Pro X XML (`.fcpxml`) | Kısmi | Yalnızca otomatik test | Sabit transform, crop, blend, volume, bağlı kanallar, video geçişleri, `<ref-clip>`, `<timeMap>`; keyframe animasyonları ve ses geçişleri henüz ayrıştırılmaz |
| Renk düzenleme (LUT, Resolve Color node'ları) | Desteklenmiyor | Yok | Resolve XML veya OTIO tarafından dışa aktarılmaz |
| Fusion kompozisyonları, Text+, stilize başlıklar | Desteklenmiyor | Yok | Gerekirse teslim öncesi render alınmalıdır |
| Ses efektleri (Reverb, EQ, Compressor, VST/AU) | Desteklenmiyor | Yok | Resolve XML veya OTIO tarafından dışa aktarılmaz; gerekirse ses stem (`.wav`) alınmalıdır |
| Optical Flow ve 3. parti video plugin'leri | Desteklenmiyor | Yok | Dönüşüm uyarısıyla atlanır |

---

## Bilinen Kısıtlamalar

- **Resolve FCP 7 XML Compound Clip kısıtı:** DaVinci Resolve'un kendi XML dışa aktarım kısıtıdır. Timeline'da Compound Clip varsa Resolve'dan `.otio` alın.
- **Özel ses, renk ve Fusion efektleri taşınmaz:** Fairlight plugin'leri (Reverb, EQ, Dynamics), VST/AU durumları, Color sayfası düzenlemeleri ve Fusion grafikleri Resolve XML veya OTIO çıktılarında yer almaz.
- **FCPXML kapsamı:** `fcpxml_parser.rs` şu an sabit transform/crop/blend/volume değerlerini, bağlı kanalları, video geçişlerini, `<ref-clip>` compound clip'leri ve `<timeMap>` öğelerini ayrıştırır. FCPXML keyframe animasyonları ve ses geçişleri henüz desteklenmemektedir; gerçek Final Cut Pro çıktılarıyla manuel test yapılmamıştır.
- **Yaklaşık eğriler ve kanal bazlı pan:** Yumuşatılmış keyframe'ler özel teğet hızları yerine tekdüze `%33.3` Easy Ease kullanır, kavisli speed ramp kolları taşınmaz ve klip pan değerleri ilgili ses kanalının dengesine uygulanır.
- **Eski ve gelecekteki Premiere Pro sürümleri:** Üretilen `.prproj` dosyaları varsayılan olarak `Version="46"` (Premiere Pro 2027) şemasını hedefler. Daha eski sürümler yüksek şema numaralı dosyaları açmaz (CLI'da deneme amaçlı `--schema-version` bulunur ancak eski sürümler test edilmemiştir). Gelecekteki Adobe format değişiklikleriyle uyumluluk garanti edilemez.
- **Windows doğrulaması ve kod imzalama:** Windows paketleri CI ortamında derlenir ancak Windows üzerinde kurulu Premiere Pro ile manuel test edilmemiştir. Yayın dosyaları kod imzalı değildir.

---

## Test Edilen Yazılım Sürümleri

| Yazılım | Sürüm | Platform | Doğrulama Kapsamı |
| :--- | :--- | :--- | :--- |
| DaVinci Resolve | `21.2.2` | macOS (Apple Silicon) | FCP 7 XML v5 ve OpenTimelineIO (`.otio`) çıktıları |
| Adobe Premiere Pro | `2027` (`27.0.1`, build `27.0.1.7`, şema `Version="46"`) | macOS (Apple Silicon) | Üretilen `.prproj` dosyaları uyarısız açıldı; rough cut, 10 sekanslı çoklu FPS paketi, video/ses keyframe'leri, Easy Ease, crop, speed ramp, freeze frame, `.otio` nested clip, Constant Power crossfade ve Türkçe UTF-8 `.srt` altyazıları manuel doğrulandı |
| Windows Masaüstü & CLI | CI derlemesi (`windows-latest`, x64) | Windows x64 | GitHub Actions üzerinde derlenip paketlendi; Windows Premiere Pro üzerinde henüz manuel doğrulanmadı |

> [!NOTE]
> Standart FCP 7 XML (`xmeml` v4/v5), OTIO veya FCPXML üreten diğer araçların (Final Cut Pro, Descript, Gling, TimeBolt, Shotcut, Kdenlive, Vegas Pro vb.) çıktıları da çalışabilir. Farklı bir araçta uyumsuzluk görürseniz anonimleştirilmiş örnek dosyayla issue açabilirsiniz.

<details>
<summary>Gerçek Proje Dönüşüm Örnekleri (Dahili Test Dosyaları)</summary>

Aşağıdaki temizlenmiş iki test dosyası `fixtures/resolve_xml/` klasöründe bulunur ve otomatik testlerle doğrulanır:

1. **Çok Kanallı Rough Cut (`02_resolve_roughcut.xml`)** (DaVinci Resolve `21.2.2`, `1920x1080` @ `30 fps`):
   - 3 video kanalı (`V1` bağlı kesmeler + Resolve `-1` Cross Dissolve, `V2`/`V3` B-roll), 3 ses kanalı (`A1` bağlı stereo, `A2` stereo kanalda mono dış ses, `A3` kesilmiş stereo müzik), 4 medya dosyası.
   - Çıktı: `14.2 KB` `.prproj`, `238` doğrulanmış Premiere nesnesi.
   - Komut: `xml2pr fixtures/resolve_xml/02_resolve_roughcut.xml -o roughcut.prproj`

2. **Çoklu FPS ve Çözünürlük Paketi (`probe_all_specs.xml`)** (tek projede 10 sekans):
   - Kare hızları: `23.976`, `24`, `25`, `29.97 DF`, `29.97 NDF`, `30`, `50`, `59.94 DF` ve `60 fps`.
   - Çözünürlükler: `1920x1080`, `3840x2160` (60 fps), `1080x1920` (9:16 dikey); ayrıca 3 bin, Cross Dissolve, `-12 dB` ses seviyesi, `%120` scale, `5°` rotation, `%75` opacity, `%50` hız ve marker'lar.
   - Çıktı: `27.0 KB` `.prproj`, `714` doğrulanmış Premiere nesnesi (10 sekansın tamamı Premiere Pro `27.0.1`'de açılıp doğrulandı).
   - Komut: `xml2pr fixtures/resolve_xml/probe_all_specs.xml -o all_specs.prproj`

</details>

---

## Teknik Mimari

XML2Pr; tüm ayrıştırma, ortak timeline modeli, `.prproj` serileştirme ve yapısal grafik doğrulama adımlarını arayüzsüz bir Rust çekirdeğinde (`prproj-core`) izole eder.

<details>
<summary>Çekirdek İş Hattı ve Klasör Yapısı</summary>

```text
FCP 7 XML (.xml)       --> fcp7_parser.rs   \
OpenTimelineIO (.otio) --> otio_parser.rs    +--> Ortak IR (ir.rs) --> prproj_writer.rs --> validator.rs --> GZip (.prproj)
FCPXML (.fcpxml)       --> fcpxml_parser.rs /         ^
SubRip (.srt)          --> srt_parser.rs   /----------+
```

1. **Ayrıştırıcılar (`fcp7_parser.rs`, `otio_parser.rs`, `fcpxml_parser.rs`, `srt_parser.rs`):** Giriş formatını otomatik algılar, dosya URL'lerini çözer, `PathMapping` kurallarını uygular, geçiş örtüşmelerini hesaplar ve formattan bağımsız `ProjectIr` üretir.
2. **Zaman Tabanı (`time.rs`):** Kare indekslerini ve kesirli zamanları Premiere'in `254.016.000.000` tick/saniye tam sayı aritmetiğine ve `VideoTimeDisplayFormat` kodlarına çevirir.
3. **Yazıcı (`prproj_writer.rs`):** Nested sekansları bağımlılık sırasıyla (alt sekanslar önce) sıralar, ilişkisel Premiere XML düğümlerini (`Media`, `MasterClip`, `Sequence`, kanallar, efekt zincirleri, `TimeRemapping`, `CaptionDataClipTrack`) üretir ve `assets/base_project.xml` şablonuna yerleştirir.
4. **Doğrulayıcı (`validator.rs`):** GZip sıkıştırmasından önce XML yapısını, benzersiz `ObjectID`/`ObjectUID` anahtarlarını ve tüm `ObjectRef`/`ObjectURef` hedeflerinin geçerliliğini doğrular.

```text
├── crates/
│   ├── prproj-core/    # Arayüzsüz Rust çekirdeği (ayrıştırıcılar, IR, .prproj yazıcı, doğrulayıcı)
│   └── cli/            # Bağımsız `xml2pr` CLI ikili dosyası
├── app/                # Tauri 2 + TypeScript masaüstü uygulaması (EN / TR arayüz)
├── docs/               # README ekran görüntüleri ve demo GIF
├── fixtures/           # Temizlenmiş FCP 7 XML test örnekleri
└── .github/workflows/  # CI ve çok platformlu release iş akışları
```

</details>

---

## Kaynak Koddan Derleme

[Rust](https://rustup.rs/) (stable) gerektirir. Masaüstü uygulamasını derlemek için ayrıca [Node.js](https://nodejs.org/) 20+ (CI'da 22) ve platforma özgü [Tauri 2 gereksinimleri](https://v2.tauri.app/start/prerequisites/) gerekir.

```bash
cargo test --workspace
cargo build --release -p xml2pr
```

<details>
<summary>Linter Kontrolleri ve Masaüstü Paketleme</summary>

```bash
# Katı Clippy kontrolü (CI ile birebir)
cargo clippy --workspace --all-targets -- -D warnings

# Tauri 2 masaüstü uygulamasını derle ve paketle
cd app
npm install
npm run build
npx tauri build
```

</details>

---

## Katkıda Bulunma

XML2Pr başlangıçta kendi kurgu iş akışımdaki sorunu çözmek için geliştirildi. Aynı problemle karşılaşan diğer editörlere de faydalı olması için açık kaynak olarak paylaşıyorum. Katkılar, hata bildirimleri ve anonimleştirilmiş örnek timeline dosyaları (`.xml`, `.otio`, `.fcpxml`, `.srt`) memnuniyetle karşılanır.

Windows Premiere Pro kurulumlarından uyumluluk raporları, eski Premiere Pro sürümleri, gerçek Final Cut Pro `.fcpxml` çıktıları ve Resolve dışı FCP 7 XML araçlarından örnekler özellikle faydalıdır. Ayrıntılar için [CONTRIBUTING.md](CONTRIBUTING.md) ve [CHANGELOG.md](CHANGELOG.md) dosyalarına bakın.

---

## Lisans

XML2Pr, [GNU Affero General Public License v3.0](LICENSE) ile lisanslanmıştır.

XML2Pr ile ürettiğiniz `.prproj` proje dosyaları size aittir ve AGPL lisansı kapsamına girmez.
