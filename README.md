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
    Find fonts online, install them in one click and make them the default in your editors, terminal and Windows.
    <br />
    <a href="#usage"><strong>Explore the docs »</strong></a>
    <br />
    <br />
    <a href="https://github.com/akiciemir/fontly/releases/latest">Download</a>
    &middot;
    <a href="https://github.com/akiciemir/fontly/issues/new?labels=bug">Report Bug</a>
    &middot;
    <a href="https://github.com/akiciemir/fontly/issues/new?labels=enhancement">Request Feature</a>
    <br />
    English | <a href="README.tr.md">Türkçe</a>
  </p>
</div>

<details>
  <summary>Table of Contents</summary>
  <ol>
    <li><a href="#about-the-project">About The Project</a><ul><li><a href="#built-with">Built With</a></li></ul></li>
    <li><a href="#getting-started">Getting Started</a><ul><li><a href="#prerequisites">Prerequisites</a></li><li><a href="#installation">Installation</a></li></ul></li>
    <li><a href="#usage">Usage</a></li>
    <li><a href="#roadmap">Roadmap</a></li>
    <li><a href="#contributing">Contributing</a></li>
    <li><a href="#license">License</a></li>
    <li><a href="#contact">Contact</a></li>
    <li><a href="#acknowledgments">Acknowledgments</a></li>
  </ol>
</details>

<a id="about-the-project"></a>

## About The Project

Type "JetBrains Mono", look at the preview, press Install, then pick Set as default > VS Code. No browser, no zip files, no right-click > Install, no hand-editing `settings.json`.

### Features

- Search the [Fontsource](https://fontsource.org) catalog and [Nerd Fonts](https://www.nerdfonts.com), filter by category (sans, serif, mono, display, handwriting, Nerd Fonts) and preview any text at any size.
- One-click install for the current user, without administrator rights. Google Fonts are installed from the full files in the [google/fonts](https://github.com/google/fonts) repository, not from web subsets.
- Installed fonts (system and user) in one list, labelled System, User or Fontly.
- Every weight and style side by side; a weight slider for variable fonts; a character map; a "Turkish ✓" badge when ç ğ ı İ ö ş ü are all there.
- Compare up to 4 fonts with the same text and size.
- Remove per-user fonts. Windows system fonts are never touched.
- Set as default in VS Code (editor and terminal), Windows Terminal, JetBrains IDEs and, optionally, the Windows UI font.
- Every default can be undone from the Defaults page. Undo puts back only the font value; comments, order and every other setting in the file stay as they are.
- Single instance. Open it from the Start Menu, Windows Search or a launcher such as [zest](https://github.com/akiciemir/zest).

<p align="right">(<a href="#readme-top">back to top</a>)</p>

<a id="built-with"></a>

### Built With

* [![Rust][Rust-badge]][Rust-url]
* [![egui][egui-badge]][egui-url]

<p align="right">(<a href="#readme-top">back to top</a>)</p>

<a id="getting-started"></a>

## Getting Started

<a id="prerequisites"></a>

### Prerequisites

- Windows 11 (per-user font install works on Windows 10 1809 and later).
- An internet connection for the catalog and downloads. Without one, Fontly uses the last saved catalog.
- Rust stable, only when building from source.

<a id="installation"></a>

### Installation

Download the latest release and add a Start Menu shortcut:

```powershell
irm https://raw.githubusercontent.com/akiciemir/fontly/main/install.ps1 | iex
```

Or build from a clone:

```powershell
.\install.ps1 -FromSource
```

The script stops a running copy first, copies `fontly.exe` to `%LOCALAPPDATA%\fontly` and adds a Start Menu shortcut. Options: `-InstallDir <path>`, `-Token <github token>` (or `GH_TOKEN`) for a private repository.

#### Uninstall

```powershell
.\uninstall.ps1
```

Removes the Start Menu shortcut and `fontly.exe`. Fonts you installed and defaults you set stay as they are; undo defaults on the Defaults page and remove fonts on the Installed page first if you want them gone. Settings stay in `%USERPROFILE%\.config\aea\.fontly`; add `-DeleteData` to delete them too.

#### Build and run

```powershell
cargo build --release
.\target\release\fontly.exe
```

Build without the Windows UI font feature:

```powershell
cargo build --release --no-default-features
```

<p align="right">(<a href="#readme-top">back to top</a>)</p>

<a id="usage"></a>

## Usage

### Discover

The online catalog. Search by name, pick a category and type your own preview text; the default is the Turkish pangram "Pijamalı hasta yağız şoföre çabucak güvendi." Click a name to open the detail panel with every weight, the character map and the buttons: Install, Set as default, Add to compare. Fonts whose files are not in google/fonts show a Source link instead of Install.

Downloads show in the bar at the bottom and can be cancelled. A half-finished download is never installed.

### Installed

Every font Windows knows about. Per-user fonts can be removed; Fontly asks first when it did not install the font itself, and warns when the font is a default somewhere. A file that is in use is removed after the next restart.

### Defaults

| App | Setting Fontly changes |
| --- | --- |
| VS Code (and Insiders) | `editor.fontFamily` (the font goes to the front of the list); its terminal has its own entry for `terminal.integrated.fontFamily` |
| Windows Terminal | `profiles.defaults.font.face` |
| JetBrains IDEs | `FONT_FAMILY` in `options\editor-font.xml`, one entry per IDE folder. Close the IDE first: it writes this file on exit. |

Only apps found on this PC are listed. If a font is not installed yet, Fontly installs it first.

Before each change a full copy of the settings file goes to `%USERPROFILE%\.config\aea\.fontly\backups\` (the last 10 per app). Undo does not use these copies; it puts back only the old font value. If you changed the value yourself after Fontly, Undo asks before overwriting it.

### Windows UI font

> [!WARNING]
> This setting is not supported by Microsoft. Text may overflow in some apps. You need to sign out and back in. You can always undo it.

The v0.1.0 release build leaves this feature out until it has been tried on a virtual machine; it is only in builds made from source with the default features (`cargo build --release`, or `install.ps1 -FromSource`).

Set as default > Windows UI font… asks for administrator permission, copies the font into `C:\Windows\Fonts` when needed and points Segoe UI and Segoe UI Variable to it through the `FontSubstitutes` registry key. Emoji and symbol fonts are left alone. The old values are saved first, and `fontly-restore-system-font.reg` is written to your Desktop and to the backups folder: double-click it to undo the change even if Fontly no longer opens. Restore on the Defaults page does the same and can also remove the copied font.

### Data files

| Path | Contents |
| --- | --- |
| `%USERPROFILE%\.config\aea\.fontly\settings.json` | Preview text, size, last tab |
| `%USERPROFILE%\.config\aea\.fontly\installed-by-fontly.json` | Fonts Fontly installed |
| `%USERPROFILE%\.config\aea\.fontly\defaults.json` | Each app's font before Fontly and the value Fontly last wrote; files Fontly copied into `C:\Windows\Fonts` |
| `%USERPROFILE%\.config\aea\.fontly\cache\` | Catalog (refreshed every 24 hours), installed-font index, preview files |
| `%USERPROFILE%\.config\aea\.fontly\backups\` | Settings-file copies, the Windows UI font backup and its `.reg` file |

<p align="right">(<a href="#readme-top">back to top</a>)</p>

<a id="roadmap"></a>

## Roadmap

- [x] Catalog, previews and per-user install
- [x] Defaults for VS Code, Windows Terminal and JetBrains IDEs with undo
- [x] Windows UI font with a stand-alone `.reg` undo
- [ ] More apps (Office, Notepad++, Obsidian)
- [ ] First public release

See the [open issues](https://github.com/akiciemir/fontly/issues) for a full list of proposed features (and known issues).

<p align="right">(<a href="#readme-top">back to top</a>)</p>

<a id="contributing"></a>

## Contributing

Contributions are welcome. Read [CONTRIBUTING.md](CONTRIBUTING.md) first, then:

1. Fork the Project
2. Create your Feature Branch (`git checkout -b feature/AmazingFeature`)
3. Commit your Changes (`git commit -m 'feat: add AmazingFeature'`)
4. Push to the Branch (`git push origin feature/AmazingFeature`)
5. Open a Pull Request

### Top contributors:

<a href="https://github.com/akiciemir/fontly/graphs/contributors">
  <img src="https://contrib.rocks/image?repo=akiciemir/fontly" alt="contrib.rocks image" />
</a>

<p align="right">(<a href="#readme-top">back to top</a>)</p>

<a id="license"></a>

## License

Distributed under the GPL-3.0 License. See [`LICENSE.md`](LICENSE.md) for more information. Fonts you install keep their own licenses, shown next to each font.

<p align="right">(<a href="#readme-top">back to top</a>)</p>

<a id="contact"></a>

## Contact

Emir Akıcı - [akici.is-a.dev](https://akici.is-a.dev) - [@akiciemir](https://github.com/akiciemir)

Project Link: [https://github.com/akiciemir/fontly](https://github.com/akiciemir/fontly)

<p align="right">(<a href="#readme-top">back to top</a>)</p>

<a id="acknowledgments"></a>

## Acknowledgments

* [egui](https://github.com/emilk/egui)
* [ab_glyph](https://github.com/alexheretic/ab-glyph)
* [ttf-parser](https://github.com/harfbuzz/ttf-parser)
* [ureq](https://github.com/algesten/ureq)
* [Fontsource](https://fontsource.org)
* [Google Fonts](https://github.com/google/fonts)
* [Nerd Fonts](https://github.com/ryanoasis/nerd-fonts)
* [Best-README-Template](https://github.com/othneildrew/Best-README-Template)
* [Img Shields](https://shields.io)

<p align="right">(<a href="#readme-top">back to top</a>)</p>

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
