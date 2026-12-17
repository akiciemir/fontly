<a id="readme-top"></a>

[![Contributors][contributors-shield]][contributors-url]
[![Forks][forks-shield]][forks-url]
[![Stargazers][stars-shield]][stars-url]
[![Issues][issues-shield]][issues-url]
[![License][license-shield]][license-url]

<br />
<div align="center">
  <a href="https://github.com/akiciemir/fontly">
    <img src="assets/logo.svg" alt="Logo" width="80" height="80">
  </a>

  <h3 align="center">Fontly</h3>

  <p align="center">
    İnternetten font bulun, tek tıkla kurun ve editörlerinizde, terminalinizde ve Windows'ta varsayılan yapın.
    <br />
    <a href="#usage"><strong>Belgelere göz at »</strong></a>
    <br />
    <br />
    <a href="https://github.com/akiciemir/fontly/releases/latest">İndir</a>
    &middot;
    <a href="https://github.com/akiciemir/fontly/issues/new?labels=bug">Hata Bildir</a>
    &middot;
    <a href="https://github.com/akiciemir/fontly/issues/new?labels=enhancement">Özellik İste</a>
    <br />
    <a href="README.md">English</a> | Türkçe
  </p>
</div>

<details>
  <summary>İçindekiler</summary>
  <ol>
    <li><a href="#about-the-project">Proje Hakkında</a><ul><li><a href="#built-with">Built With</a></li></ul></li>
    <li><a href="#getting-started">Başlarken</a><ul><li><a href="#prerequisites">Gereksinimler</a></li><li><a href="#installation">Kurulum</a></li></ul></li>
    <li><a href="#usage">Kullanım</a></li>
    <li><a href="#roadmap">Yol Haritası</a></li>
    <li><a href="#contributing">Katkıda Bulunma</a></li>
    <li><a href="#license">Lisans</a></li>
    <li><a href="#contact">İletişim</a></li>
    <li><a href="#acknowledgments">Teşekkürler</a></li>
  </ol>
</details>

<a id="about-the-project"></a>

## Proje Hakkında

"JetBrains Mono" yazın, önizlemeye bakın, Install'a basın, ardından Set as default > VS Code'u seçin. Tarayıcı, zip dosyası, sağ tık > Yükle ya da `settings.json` dosyasını elle düzenlemek gerekmez.

### Özellikler

- [Fontsource](https://fontsource.org) kataloğunda ve [Nerd Fonts](https://www.nerdfonts.com) içinde arama, kategoriye göre süzme (sans, serif, mono, display, handwriting, Nerd Fonts) ve istediğiniz metni istediğiniz boyutta önizleme.
- Yönetici izni gerektirmeden, yalnızca geçerli kullanıcı için tek tıkla kurulum. Google Fonts, web alt kümelerinden değil [google/fonts](https://github.com/google/fonts) reposundaki tam dosyalardan kurulur.
- Kurulu fontlar (sistem ve kullanıcı) tek listede, System, User ya da Fontly etiketiyle.
- Tüm ağırlıklar ve stiller yan yana; değişken fontlar için ağırlık kaydırıcısı; karakter haritası; ç ğ ı İ ö ş ü harflerinin tümü varsa "Turkish ✓" rozeti.
- En fazla 4 fontu aynı metin ve boyutla karşılaştırma.
- Kullanıcı başına kurulu fontları kaldırma. Windows'un sistem fontlarına hiç dokunulmaz.
- VS Code'da (editör ve terminal), Windows Terminal'de, JetBrains IDE'lerinde ve isteğe bağlı olarak Windows arayüz fontunda varsayılan yapma.
- Her varsayılan değişikliği Defaults sayfasından geri alınabilir. Geri alma yalnızca font değerini eski haline getirir; dosyadaki yorumlar, sıra ve diğer tüm ayarlar olduğu gibi kalır.
- Tek örnek çalışır. Başlat Menüsü'nden, Windows Arama'dan ya da [zest](https://github.com/akiciemir/zest) gibi bir başlatıcıdan açılır.

<p align="right">(<a href="#readme-top">başa dön</a>)</p>

<a id="built-with"></a>

### Built With

* [![Rust][Rust-badge]][Rust-url]
* [![egui][egui-badge]][egui-url]

<p align="right">(<a href="#readme-top">başa dön</a>)</p>

<a id="getting-started"></a>

## Başlarken

<a id="prerequisites"></a>

### Gereksinimler

- Windows 11 (kullanıcı başına font kurulumu Windows 10 1809 ve sonrasında çalışır).
- Katalog ve indirmeler için internet bağlantısı. Bağlantı yoksa Fontly en son kaydedilen kataloğu kullanır.
- Rust stable, yalnızca kaynaktan derlerken.

<a id="installation"></a>

### Kurulum

En son sürümü indirip Başlat Menüsü kısayolu ekleyin:

```powershell
irm https://raw.githubusercontent.com/akiciemir/fontly/main/install.ps1 | iex
```

Ya da klonladığınız kaynaktan derleyin:

```powershell
.\install.ps1 -FromSource
```

Script önce çalışan kopyayı durdurur, `fontly.exe` dosyasını `%LOCALAPPDATA%\fontly` klasörüne kopyalar ve Başlat Menüsü kısayolu ekler. Seçenekler: `-InstallDir <yol>`, özel bir repo için `-Token <github token>` (ya da `GH_TOKEN`).

#### Kaldırma

```powershell
.\uninstall.ps1
```

Başlat Menüsü kısayolunu ve `fontly.exe` dosyasını kaldırır. Kurduğunuz fontlar ve yaptığınız varsayılan değişiklikleri olduğu gibi kalır; bunların da gitmesini istiyorsanız önce Defaults sayfasından geri alın, Installed sayfasından fontları kaldırın. Ayarlar `%USERPROFILE%\.config\aea\.fontly` içinde kalır; onları da silmek için `-DeleteData` ekleyin.

#### Derleme ve çalıştırma

```powershell
cargo build --release
.\target\release\fontly.exe
```

Windows arayüz fontu özelliği olmadan derleme:

```powershell
cargo build --release --no-default-features
```

<p align="right">(<a href="#readme-top">başa dön</a>)</p>

<a id="usage"></a>

## Kullanım

### Discover

Çevrimiçi katalog. Ada göre arayın, kategori seçin ve kendi önizleme metninizi yazın; varsayılan metin "Pijamalı hasta yağız şoföre çabucak güvendi." pangramıdır. Ayrıntı panelini açmak için bir ada tıklayın: tüm ağırlıklar, karakter haritası ve Install, Set as default, Add to compare düğmeleri oradadır. Dosyaları google/fonts içinde olmayan fontlarda Install yerine Source bağlantısı görünür.

İndirmeler alttaki çubukta görünür ve iptal edilebilir. Yarım kalmış bir indirme asla kurulmaz.

### Installed

Windows'un bildiği tüm fontlar. Kullanıcı başına kurulu fontlar kaldırılabilir; fontu Fontly kurmadıysa önce sorulur, font bir yerde varsayılansa uyarı gösterilir. Kullanımdaki bir dosya bir sonraki yeniden başlatmada silinir.

### Defaults

| Uygulama | Fontly'nin değiştirdiği ayar |
| --- | --- |
| VS Code (ve Insiders) | `editor.fontFamily` (font listenin başına eklenir); terminali `terminal.integrated.fontFamily` için ayrı bir satırdır |
| Windows Terminal | `profiles.defaults.font.face` |
| JetBrains IDE'leri | `options\editor-font.xml` içindeki `FONT_FAMILY`, her IDE klasörü için ayrı satır. Önce IDE'yi kapatın: kapanırken bu dosyanın üzerine yazar. |

Yalnızca bu bilgisayarda bulunan uygulamalar listelenir. Font henüz kurulu değilse Fontly önce onu kurar.

Her değişiklikten önce ayar dosyasının tam bir kopyası `%USERPROFILE%\.config\aea\.fontly\backups\` klasörüne alınır (uygulama başına son 10 kopya). Geri alma bu kopyaları kullanmaz; yalnızca eski font değerini geri koyar. Değeri Fontly'den sonra siz değiştirdiyseniz, geri alma üzerine yazmadan önce sorar.

### Windows arayüz fontu

> [!WARNING]
> Bu Microsoft'un desteklemediği bir ayardır. Bazı uygulamalarda metin taşabilir. Oturumu kapatıp açmanız gerekir. Her zaman geri alabilirsiniz.

v0.1.0 sürüm exe'sinde bu özellik, sanal makinede denenene kadar yoktur; yalnızca varsayılan özelliklerle kaynaktan yapılan derlemelerde bulunur (`cargo build --release` ya da `install.ps1 -FromSource`).

Set as default > Windows UI font… yönetici izni ister, gerekirse fontu `C:\Windows\Fonts` klasörüne kopyalar ve `FontSubstitutes` kayıt defteri anahtarıyla Segoe UI ile Segoe UI Variable'ı bu fonta yönlendirir. Emoji ve sembol fontlarına dokunulmaz. Eski değerler önce kaydedilir; ayrıca Masaüstü'ne ve yedek klasörüne `fontly-restore-system-font.reg` yazılır: Fontly açılmasa bile çift tıklayarak değişikliği geri alabilirsiniz. Defaults sayfasındaki Restore aynı işi yapar ve kopyalanan fontu da kaldırabilir.

### Veri dosyaları

| Yol | İçerik |
| --- | --- |
| `%USERPROFILE%\.config\aea\.fontly\settings.json` | Önizleme metni, boyut, son sekme |
| `%USERPROFILE%\.config\aea\.fontly\installed-by-fontly.json` | Fontly'nin kurduğu fontlar |
| `%USERPROFILE%\.config\aea\.fontly\defaults.json` | Her uygulamanın Fontly'den önceki fontu ve Fontly'nin en son yazdığı değer; Fontly'nin `C:\Windows\Fonts` klasörüne kopyaladığı dosyalar |
| `%USERPROFILE%\.config\aea\.fontly\cache\` | Katalog (24 saatte bir yenilenir), kurulu font dizini, önizleme dosyaları |
| `%USERPROFILE%\.config\aea\.fontly\backups\` | Ayar dosyası kopyaları, Windows arayüz fontu yedeği ve `.reg` dosyası |

<p align="right">(<a href="#readme-top">başa dön</a>)</p>

<a id="roadmap"></a>

## Yol Haritası

- [x] Katalog, önizleme ve kullanıcı başına kurulum
- [x] VS Code, Windows Terminal ve JetBrains IDE'leri için geri alınabilir varsayılanlar
- [x] Fontly'siz geri alınabilen `.reg` dosyasıyla Windows arayüz fontu
- [ ] Daha fazla uygulama (Office, Notepad++, Obsidian)
- [ ] İlk herkese açık sürüm

Önerilen özelliklerin (ve bilinen sorunların) tam listesi için [açık issue'lara](https://github.com/akiciemir/fontly/issues) bakın.

<p align="right">(<a href="#readme-top">başa dön</a>)</p>

<a id="contributing"></a>

## Katkıda Bulunma

Katkılar memnuniyetle karşılanır. Önce [CONTRIBUTING.md](CONTRIBUTING.md) dosyasını okuyun, sonra:

1. Projeyi fork'layın
2. Özellik dalınızı oluşturun (`git checkout -b feature/AmazingFeature`)
3. Değişikliklerinizi commit'leyin (`git commit -m 'feat: add AmazingFeature'`)
4. Dalı push'layın (`git push origin feature/AmazingFeature`)
5. Bir Pull Request açın

### En çok katkıda bulunanlar:

<a href="https://github.com/akiciemir/fontly/graphs/contributors">
  <img src="https://contrib.rocks/image?repo=akiciemir/fontly" alt="contrib.rocks image" />
</a>

<p align="right">(<a href="#readme-top">başa dön</a>)</p>

<a id="license"></a>

## Lisans

GPL-3.0 lisansıyla dağıtılır. Ayrıntılar için [`LICENSE.md`](LICENSE.md) dosyasına bakın. Kurduğunuz fontlar kendi lisanslarını korur; her fontun lisansı yanında gösterilir.

<p align="right">(<a href="#readme-top">başa dön</a>)</p>

<a id="contact"></a>

## İletişim

Emir Akıcı - [akici.is-a.dev](https://akici.is-a.dev) - [@akiciemir](https://github.com/akiciemir)

Proje bağlantısı: [https://github.com/akiciemir/fontly](https://github.com/akiciemir/fontly)

<p align="right">(<a href="#readme-top">başa dön</a>)</p>

<a id="acknowledgments"></a>

## Teşekkürler

* [egui](https://github.com/emilk/egui)
* [ab_glyph](https://github.com/alexheretic/ab-glyph)
* [ttf-parser](https://github.com/harfbuzz/ttf-parser)
* [ureq](https://github.com/algesten/ureq)
* [Fontsource](https://fontsource.org)
* [Google Fonts](https://github.com/google/fonts)
* [Nerd Fonts](https://github.com/ryanoasis/nerd-fonts)
* [Best-README-Template](https://github.com/othneildrew/Best-README-Template)
* [Img Shields](https://shields.io)

<p align="right">(<a href="#readme-top">başa dön</a>)</p>

[contributors-shield]: https://img.shields.io/github/contributors/akiciemir/fontly.svg?style=for-the-badge
[contributors-url]: https://github.com/akiciemir/fontly/graphs/contributors
[forks-shield]: https://img.shields.io/github/forks/akiciemir/fontly.svg?style=for-the-badge
[forks-url]: https://github.com/akiciemir/fontly/network/members
[stars-shield]: https://img.shields.io/github/stars/akiciemir/fontly.svg?style=for-the-badge
[stars-url]: https://github.com/akiciemir/fontly/stargazers
[issues-shield]: https://img.shields.io/github/issues/akiciemir/fontly.svg?style=for-the-badge
[issues-url]: https://github.com/akiciemir/fontly/issues
[license-shield]: https://img.shields.io/github/license/akiciemir/fontly.svg?style=for-the-badge
[license-url]: https://github.com/akiciemir/fontly/blob/main/LICENSE.md
[Rust-badge]: https://img.shields.io/badge/Rust-000000?style=for-the-badge&logo=rust&logoColor=white
[Rust-url]: https://www.rust-lang.org/
[egui-badge]: https://img.shields.io/badge/egui-1E1E1E?style=for-the-badge&logo=rust&logoColor=white
[egui-url]: https://github.com/emilk/egui
