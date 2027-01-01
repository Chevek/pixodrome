# Pixodrome

[English version](./README-English.md)

Pixodrome prépare Fedora 44 et 45 pour le jeu, le multimédia et la création de contenu : pilotes, codecs, noyau, outils de jeu, Easy Anti-Cheat v2. Il est essayé avec GNOME et KDE Plasma. Les autres bureaux, la console et SSH sont acceptés aussi, sans être testés. Il analyse l'ordinateur, montre ce qu'il propose avec la raison et les commandes exactes, puis l'applique si vous êtes d'accord.

**Où en est le projet (décembre 2026)** : en développement, sans version publique. Une commande de terminal, `pixodrome-cli`, fait déjà tout ce parcours, en anglais ; elle a été essayée en machine virtuelle. Les interfaces pour GNOME, KDE et le terminal ne sont pas commencées.

**Voir ce que Pixodrome ferait chez vous**, sans rien changer et sans mot de passe d'administrateur. Il faut `git` et `cargo` :

```bash
git clone https://github.com/Chevek/pixodrome
cd pixodrome
cargo run --locked -q -p pixodrome-cli -- plan --catalogue modifications.toml
```

- Suite prévue : [feuille de route](./docs/feuille-de-route.md). Problèmes et idées : [tickets](https://github.com/Chevek/pixodrome/issues).
- Pour participer au code : [AGENTS.md](./AGENTS.md) et la [carte du code](./docs/architecture.md).
- Licence AGPL-3.0 ou ultérieure. Pixodrome vient de Fedora-CCG, un script de Chevek et Cardiac : voir [CREDITS](./CREDITS).

---

La suite de cette page décrit **l'ancien script**, conçu pour Fedora 39 à 41. Il n'est pas prévu pour Fedora 44 ni 45.

# Fedora-CCG
[![lang-fr](https://img.shields.io/badge/lang-fr-blue.svg)]() Un script qui modifie Fedora Linux pour la Création de Contenus et le Gaming.

[![lang-en](https://img.shields.io/badge/lang-en-blue.svg)]() [English Version](./README-English.md): Fedora Linux setup for Content Creation and Gaming.

## Script
[![lang-fr](https://img.shields.io/badge/License-AGPL_V3+-blue.svg)]()

Pour démarrer avec le script :

1. Mettre à jour son système avec Logiciels (ou Discover). Un reboot est nécessaire et fait normalement parti du processus de mise à jour.

2. Copier-coller ce qui suit dans un terminal :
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
- Le script s'auto-update à chaque lancement. Il est pévu pour être relancé autant que nécessaire.
- À la fin du script, il est proposé d'envoyer le journal du script sur un service dans le nuage afin de pouvoir le partager facilement. :warning: Le journal contient des informations personnelles : votre nom d'utilisateur et une description assez détaillée de votre matériel.
## Options
```
Syntax: fedora-CCG.sh [-h|--help|-v|--verbose|--no-gaming-tools]
Options:
-h, --help            Print this help.
-v, --verbose         Verbose mode.
--no-gaming-tools     Do not install those packages: goverlay, mangohud, vkBasalt, libcec, input-remapper, com.vysp3r.ProtonPlus (Proton Plus from flathub)
```
## Fonctionnalités
### Gestion des applications
- Optimisation de la vitesse du gestionnaire de paquets [DNF](https://doc.fedora-fr.org/wiki/DNF,_le_gestionnaire_de_paquets_de_Fedora)
- Installation du dépôt [Flathub](https://flathub.org/fr) si nécessaire afin d'accéder à de nombreux [flatpaks](https://flatpak.org/).
- Installation de dépôts tiers : Google Chrome, PyCharm, les pilotes NVIDIA et Steam.
- Installation des dépôts [RPM Fusion](https://rpmfusion.org/) pour ouvrir l'accès à des logiciels propriétaires
- Installation de [Flatseal](https://github.com/tchx84/flatseal) pour gérer les droits des flatpaks et de [Warehouse](https://github.com/flattool/warehouse) pour gérer les flatpaks.
### Cartes graphiques
- Autodétection des cartes graphiques NVIDIA récentes (2014+) et installation des pilotes propriétaires avec [CUDA](https://fr.wikipedia.org/wiki/Compute_Unified_Device_Architecture)
- Installation de l'accélération graphique pour des codecs multimédias avec des brevets pour les cartes AMD et Intel
- Support de [ROCm](https://www.amd.com/fr/products/software/rocm.html) pour les cartes graphiques AMD pour les calculs haute performance et l'IA
- Support d'OpenCL pour les cartes Intel
- Overclocking : [LACT](https://github.com/ilya-zlobintsev/LACT) pour AMD & NVIDIA.
### Création de contenus
- Installation, mise à jour et désinstallation de la version gratuite de [DaVinci Resolve](https://www.blackmagicdesign.com/fr/products/davinciresolve), à partir du fichier que vous téléchargez vous-même. Elle ne lit ni les vidéos H.264 et H.265, ni le son AAC.
- Pixodrome Converter, installé avec DaVinci Resolve si vous le voulez : il convertit vos vidéos dans un format que Resolve lit, puis votre montage pour le partager. Il viendra avec le premier paquet publié de Pixodrome.
### Gaming
- Installation de [MangoHUD](https://github.com/flightlessmango/MangoHud) pour suivre les FPS en jeu. Configurable facilement avec [Goverlay](https://github.com/benjamimgois/goverlay).
- Installation de [Proton Plus](https://github.com/Vysp3r/ProtonPlus) pour gérer la couche de compatibilité des jeux windows (proton/wine/GE)
- Installation de [Input Remapper](https://github.com/sezanzeb/input-remapper) pour gérer ses périphériques d'entrées.
- Installation de [vkBasalt](https://github.com/DadSchoorse/vkBasalt), une couche de postprocessing pour modifier l'aspect visuel des jeux.
### Multimédia
- Installation de codecs multimédias propriétaires ou brevetés
- Installation des polices de Microsoft (Andale, Arial, Calibri, Cambria, Candara, Comic Sans MS, Consolas, Constantia, Corbel, Courier New, Georgia, Impact, Tahoma, Times New Roman, Trebuchet MS, Verdana, Webdings)
- Installation de polices (Google Roboto, Mozilla Fira, dejavu, liberation, Google Noto Emoji-sans-serif, Adobe Source, Awesome, Google Droid, Red Hat Display/Text/Mono, Overpass, Overpass Mono)
- Installation d'un outil pour ajouter des polices de charactères [Font Downloader](https://github.com/GustavoPeredo/font-downloader)
- Installation de [XWayland Video Bridge](https://invent.kde.org/system/xwaylandvideobridge) pour le partage d'écrans sous wayland 
### Support matériel
- Gestion du [Secure Boot](https://fr.wikipedia.org/wiki/UEFI#Lancement_s%C3%A9curis%C3%A9_(Secure_Boot)) pour les cartes NVIDIA avec l'ajout d'une clé propre à l'ordinateur s'il est actif
- Installation de [Micrologiciel (GNOME Firmware)](https://gitlab.gnome.org/World/gnome-firmware) pour gérer les mises à jour de micrologiciels.
- Installation de firmwares propriétaires (b43, broadcom-bt, dvb, nouveau)
- Installation d'[OpenRGB](https://openrgb.org/) pour gérer les lumières des périphériques
- Support du standard [HDMI CEC](https://fr.wikipedia.org/wiki/Consumer_Electronics_Control)
### Améliorations du bureau
- Installation d'outils et d'extensions pour le [bureau GNOME](https://www.gnome.org/) :
  - GNOME Tweaks pour modifier GNOME,
  - GNOME Refine pour modifier GNOME (dont les fonctionnalités expérimentales : taux de rafraichissement variable, mise à l'échelle fractionnée du bureau),
  - GNOME Extension Application pour gérer les extensions de GNOME,
  - Extension App Indicator pour le systray,
  - Extension GSConnect pour l'accès aux téléphones portables,
  - Extension GameMode pour indiquer son usage - :warning: actuellement cassé-,
  - Extension Caffeine pour empécher la mise en veille.
- Installation d'outils de compression (7zip, rar, ace, lha)
- Installation de [fastfetch](https://github.com/fastfetch-cli/fastfetch) pour obtenir des informations système en ligne de commande
- Installation d'un bloqueur de pubs et de malwares pour le navigateur Firefox ([uBlock Origin](https://ublockorigin.com/fr))
- Si le système de fichier [btrfs](https://fr.wikipedia.org/wiki/Btrfs) est utilisé -par défaut sur les installations automatisées de Fedora-, installation de [Btrfs Assistant](https://gitlab.com/btrfs-assistant/btrfs-assistant) pour aider à sa gestion
### Code
- Installation de polices pour le code : Microsoft Cascadia fonts, Adobe Source Pro, Intel One Mono, Red Hat Mono.
### Statistiques
- Maintient la participation à l'[initiative de Fedora](https://fedoraproject.org/wiki/Changes/DNF_Better_Counting) [countme](https://dnf.readthedocs.io/en/latest/conf_ref.html#countme-label) pour obtenir des statistiques anonymes plus précises d'usage de Fedora.
  - [Accès à la base de donnée](https://data-analysis.fedoraproject.org/csv-reports/countme/) (voir le fichier "totals-countme.db.gz", lisible, par exemple, avec `sudo dnf install sqlitebrowser`)
