# Pixodrome

[Version française](./README.md)

Pixodrome prepares Fedora 44 and 45 for gaming, multimedia and content creation: drivers, codecs, kernel, gaming tools, Easy Anti-Cheat v2. It is tested with GNOME and KDE Plasma. Other desktops, the console and SSH are accepted too, but not tested. It analyses the computer, shows what it proposes with the reason and the exact commands, then applies it if you agree.

**Where the project stands (December 2026)**: in development, with no public release. A terminal command, `pixodrome-cli`, already does all of this; it was tested in virtual machines. The interfaces for GNOME, KDE and the terminal are not started.

**See what Pixodrome would do on your computer**, without changing anything and without an administrator password. You need `git` and `cargo`:

```bash
git clone https://github.com/Chevek/pixodrome
cd pixodrome
cargo run --locked -q -p pixodrome-cli -- plan --catalogue modifications.toml
```

- What comes next: [roadmap](./docs/feuille-de-route.md), in French. Problems and ideas: [issues](https://github.com/Chevek/pixodrome/issues).
- To work on the code: [AGENTS.md](./AGENTS.md) and the [map of the code](./docs/architecture.md), in French.
- Licence AGPL-3.0 or later. Pixodrome comes from Fedora-CCG, a script by Chevek and Cardiac: see [CREDITS](./CREDITS).

---

The rest of this page describes **the old script**, made for Fedora 39 to 41. It is not meant for Fedora 44 or 45.

# ﻿Fedora-CCG  
[![lang-en](https://img.shields.io/badge/lang-en-blue.svg)]() A script that modifies Fedora Linux for Content Creation and Gaming.  

[![lang-fr](https://img.shields.io/badge/lang-fr-blue.svg)]() [Version Française](./README.md) : Un script qui modifie Fedora Linux  pour le gaming et la création de contenus.
## Script
[![lang-en](https://img.shields.io/badge/License-AGPL_V3+-blue.svg)]()

To get started with the script:  
1. Update your system using Software (or Discover). A reboot is necessary and is normally part of the update process.
2. Copy and paste the following into a terminal:
```bash
  rm -rf ~/tmp-Fedora-CCG \
  && git clone https://codeberg.org/Chevek/Fedora-CCG ~/tmp-Fedora-CCG \
  && mkdir -p ~/Fedora-CCG \
  && cp -rf ~/tmp-Fedora-CCG/. ~/Fedora-CCG \
  && rm -rf ~/tmp-Fedora-CCG \
  && cd ~/Fedora-CCG \
  && chmod +x ./fedora-CCG.sh \
  && ./fedora-CCG.sh
```
- The script auto-updates every time it is launched. It is designed to be rerun as needed.  
- At the end of the script, it offers to send the script log to a cloud service for easy sharing. :warning: The log contains personal information: your username and a detailled description of your hardware.
## Options
```
Syntax: fedora-CCG.sh [-h|--help|-v|--verbose|--no-gaming-tools]
Options:
-h, --help            Print this help.
-v, --verbose         Verbose mode.
--no-gaming-tools     Do not install those packages: goverlay, mangohud, vkBasalt, libcec, input-remapper, com.vysp3r.ProtonPlus (Proton Plus from flathub)
```
## Features
### Application management
- Optimized the speed of [DNF](https://doc.fedora-fr.org/wiki/DNF,_the_Fedora_package_manager)
- Install [Flathub](https://flathub.org/fr) repository if necessary in order to access many [flatpaks](https://flatpak.org/).
- Install third-party repositories: Google Chrome, PyCharm, NVIDIA drivers and Steam.
- Install [RPM Fusion](https://rpmfusion.org/) repositories to open access to proprietary software
- Install [Flatseal](https://github.com/tchx84/flatseal) to manage flatpak rights and [Warehouse](https://github.com/flattool/warehouse) to manage flatpaks.
### GPU
- Autodetect recent NVIDIA graphics cards (2014+) and install proprietary drivers with [CUDA](https://fr.wikipedia.org/wiki/Compute_Unified_Device_Architecture)
- Install graphics acceleration for multimedia codecs with patents for AMD and Intel cards
- Support for [ROCm](https://www.amd.com/fr/products/software/rocm.html) for AMD graphics cards for high-performance computing and AI
- Support for OpenCL for Intel cards
- Overclocking: [LACT](https://github.com/ilya-zlobintsev/LACT) for AMD & NVIDIA.
### Content Creation
- Install, update and uninstall the free version of [DaVinci Resolve](https://www.blackmagicdesign.com/products/davinciresolve), from the file that you download yourself. It reads neither H.264 and H.265 videos, nor AAC sound.
- Pixodrome Converter, installed with DaVinci Resolve if you want it: it converts your videos to a format that Resolve reads, then your finished video to share it. It will come with the first published package of Pixodrome.
### Gaming
- Install [MangoHUD](https://github.com/flightlessmango/MangoHud) to track FPS in-game. Easily configurable with [Goverlay](https://github.com/benjamimgois/goverlay).
- Install [Proton Plus](https://github.com/Vysp3r/ProtonPlus) to manage the windows games compatibility layer (proton/wine/GE)
- Install [Input Remapper](https://github.com/sezanzeb/input-remapper) to manage its input devices.
- Install [vkBasalt](https://github.com/DadSchoorse/vkBasalt), a postprocessing layer to modify the visual aspect of games.
### Multimedia
- Installation of proprietary or patented multimedia codecs
- Installation of Microsoft fonts (Andale, Arial, Calibri, Cambria, Candara, Comic Sans MS, Consolas, Constantia, Corbel, Courier New, Georgia, Impact, Tahoma, Times New Roman, Trebuchet MS, Verdana, Webdings)
- Installation of fonts (Google Roboto, Mozilla Fira, dejavu, liberation, Google Noto Emoji-sans-serif, Adobe Source, Awesome, Google Droid, Red Hat Display/Text/Mono, Overpass, Overpass Mono)
- Installation of a tool to add fonts [Font Downloader](https://github.com/GustavoPeredo/font-downloader)
- Installation of [XWayland Video Bridge](https://invent.kde.org/system/xwaylandvideobridge) for screen sharing under wayland
### Support hardware
- Management of [Secure Boot](https://en.wikipedia.org/wiki/UEFI#Secure_Boot) for NVIDIA cards with the addition of a key made on the computer if it is active
- Install [GNOME Firmware](https://gitlab.gnome.org/World/gnome-firmware) to manage firmware updates.
- Installation of proprietary firmwares (b43, broadcom-bt, dvb, nouveau)
- Installation of [OpenRGB](https://openrgb.org/) to manage peripheral lights
- Support for the [HDMI CEC](https://fr.wikipedia.org/wiki/Consumer_Electronics_Control) standard
### Desktop improvements
- Installation of tools and extensions for the [GNOME desktop](https://www.gnome.org/):
  - GNOME Tweaks to modify GNOME,
  - GNOME Refine to modify GNOME (including experimental features: variable refresh rate, split desktop scaling),
  - GNOME Extension Application to manage GNOME extensions,
  - App Indicator extension for the systray,
  - GSConnect extension for mobile phone access,
  - GameMode extension to indicate its usage - :warning: currently broken-,
  - Caffeine extension to prevent sleep.
- Install compression tools (7zip, rar, ace, lha)
- Install [fastfetch](https://github.com/fastfetch-cli/fastfetch) to get system information from the command line
- Install an ad and malware blocker for the Firefox browser ([uBlock Origin](https://ublockorigin.com))
- If the [btrfs](https://wikipedia.org/wiki/Btrfs) file system is used -by default on automated Fedora installations-, install [Btrfs Assistant](https://gitlab.com/btrfs-assistant/btrfs-assistant) to help manage it
### Code
- Install fonts for code: Microsoft Cascadia fonts, Adobe Source Pro, Intel One Mono, Red Hat Mono.
### Statistics
- Maintain participation in the [Fedora initiative](https://fedoraproject.org/wiki/Changes/DNF_Better_Counting) [countme](https://dnf.readthedocs.io/en/latest/conf_ref.html#countme-label) to get more accurate anonymous statistics on Fedora usage.
- [Database access](https://data-analysis.fedoraproject.org/csv-reports/countme/) (see the file "totals-countme.db.gz", readable, for example, with `sudo dnf install sqlitebrowser`)
