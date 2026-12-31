# Recherche : installer, mettre à jour et désinstaller des logiciels

Comment chaque logiciel que Fedora ne gère pas seule s'installe, se met à jour et se désinstalle. À lire avant d'écrire ou de changer un **logiciel** du catalogue. Ce que le mainteneur a décidé est dans la [feuille de route](../docs/feuille-de-route.md#5-infrastructure-des-logiciels), étape 5.

Recherche du 31/12/2026. **Rien n'a été installé ni lancé**, sauf ce qui porte la mention d'un conteneur : aucune autre commande d'ici n'est vérifiée. [P] : source primaire. [T] : rapporté par un tiers. [D] : déduction.

## Données de Steam, d'OpenRGB et de Fastfetch

Ce que `user_data` déclare dans `modifications.toml`. Aucune désinstallation ne les touche : elles n'appartiennent à aucun paquet.

| Logiciel | Où | Source |
|---|---|---|
| Steam | `~/.local/share/Steam`, sauf si `XDG_DATA_HOME` est défini, cas non pris en compte ; `~/.steam`, avec un lien vers ce dossier | [P] `/usr/bin/steam` du paquet de Terra, lu dans un conteneur Fedora 44, 31/12/2026 |
| Steam | autres dossiers de jeux, sur d'autres disques : listés dans `libraryfolders.vdf`, en deux copies, dans `steamapps/` et `config/` de ce dossier | [T] [ticket nº 8353](https://github.com/ValveSoftware/steam-for-linux/issues/8353) ; pas vu sur un vrai Steam |
| OpenRGB | `~/.config/OpenRGB` : réglages, profils, journaux ; `/etc/openrgb` pour son service, vide tant qu'il n'a pas tourné | lancé dans un conteneur Fedora 44, 31/12/2026 |
| Fastfetch | `~/.config/fastfetch`, ou `~/fastfetch` si `~/.config` n'existe pas ; `~/.local/share/fastfetch` ; cache dans `~/.cache/fastfetch`, non déclaré | `--list-config-paths`, `--list-data-paths` et `--gen-config`, même conteneur |

## Lanceur d'Epic Games

**Fichier**

- [P] Page officielle : https://launcher.epicgames.com/ . Préversion. Fedora 43 et plus : une AppImage, x86-64, 176 Mo. Ni RPM, ni Flatpak, ni dépôt. Dernière version : 0.139.0, 18/12/2026 ([notes de version](https://launcher.epicgames.com/release-notes)).
- [P] Aucune somme de contrôle sur la page, et la signature AppImage intégrée est vide. Epic publie une signature minisign de chaque version pour son outil de mise à jour, mais sa clé publique complète n'a pas été trouvée.
- [P] Reconnaître une AppImage de type 2 sans la lancer : `41 49 02` à l'octet 8 ([spécification](https://github.com/AppImage/AppImageSpec/blob/master/draft.md)), confirmé sur ce fichier. Son `.desktop` et son icône sont dans un squashfs (zstd), dont la position change avec la version : la calculer. Extraction non essayée ; présence de `squashfs-tools` sur une Fedora neuve inconnue.
- [P] libfuse est intégrée : `fuse-libs` est inutile. Il faut `fusermount3`, du paquet `fuse3`, que GNOME apporte par xdg-desktop-portal. [D] KDE aussi, très probablement.

**Mise à jour**

- [P] Le lanceur se met à jour lui-même. [T] Il réécrit son propre fichier, au chemin de la variable `APPIMAGE` ([analyse non officielle](https://github.com/Zyhloh/Unofficial-EGL-Documentation/blob/HEAD/Launcher/SelfUpdate.md)). [D] Le fichier doit donc rester modifiable par l'utilisateur.

**Menu et liens**

- [T] Il ne crée ni son entrée de menu, ni l'association des liens `com.epicgames.launcher://`. Son `.desktop` interne la déclare : garder `%u`, `MimeType=x-scheme-handler/com.epicgames.launcher;` et `StartupWMClass=EpicGamesLauncher` ([analyse](https://github.com/Zyhloh/Unofficial-EGL-Documentation/blob/HEAD/Launcher/Linux.md)).

**Données et désinstallation**

| Quoi | Où [T] |
|---|---|
| Jeux | `~/Games` par défaut |
| Réglages, journaux, connexion, Proton et préfixes des jeux | `~/.local/share/com.epicgames.eglv2` |
| Cache | `~/.cache/com.epicgames.eglv2` |
| Autres | trousseau de clés, démarrage automatique éventuel |

- [T] Un préfixe peut contenir des sauvegardes absentes du nuage.
- [P] Depuis la 0.117, les réglages du lanceur savent supprimer ses données. Aucune procédure propre à l'AppImage n'a été trouvée.

**Paquet de Flathub**, `com.epicgames.launcher` : [P] non vérifié, tenu par un développeur de Heroic. Il part du `.deb` d'Epic, avec une somme fixée, coupe la mise à jour interne et remplace le Proton d'Epic par UMU-Proton ([dépôt](https://github.com/flathub/com.epicgames.launcher)). La 0.139.0 y est arrivée deux jours après Epic.

## DaVinci Resolve

**Fichier**

- [P] Version 21.2.2, 15/12/2026. Formulaire obligatoire (`requiresRegistration`, [index officiel](https://www.blackmagicdesign.com/api/support/us/downloads.json)). Aucune somme de contrôle vue.
- [P] La dernière version se lit sans formulaire : https://www.blackmagicdesign.com/api/support/latest-stable-version/davinci-resolve/linux
- [T] Un `.zip`, qui contient un `.run`, lui-même une AppImage.
- [P] [Configuration demandée](https://www.blackmagicdesign.com/support/content/readme/11690d9607014e7584a3818a6d69d955) : Rocky Linux 8.6, 32 Go de mémoire, carte graphique dédiée de 4 Go, OpenCL 1.2 ou CUDA 12.8, pilote NVIDIA 580.119.02 ou plus récent. Fedora n'est pas citée.

**Installation sur Fedora** : [T] [guide essayé sur Fedora 44 GNOME avec AMD](https://github.com/sebaszap123-dev/davinci-resolve-fedora-amd), Resolve 21.0.3, 29/07/2026.

- En root, dans `/opt/resolve` : `SKIP_PACKAGE_CHECK=1 ./DaVinci_Resolve_…_Linux.run -i -y -a`. Le contrôle des paquets échoue parce qu'il cherche `zlib`, que Fedora remplace par `zlib-ng`.
- Paquets : `libxcrypt-compat libcurl mesa-libGLU fuse-libs apr apr-util xcb-util-wm xcb-util-image xcb-util-keysyms xcb-util-renderutil libxkbcommon-x11`, et `rocm-opencl` avec une carte AMD.
- **Conflit de bibliothèques** : écarter `libglib-2.0`, `libgio-2.0` et `libgmodule-2.0` de `/opt/resolve/libs`, et `libgobject` si le plantage continue. Autre moyen connu, avec les versions 18 : `LD_PRELOAD` de celles de Fedora, écrit dans le `.desktop`.
- L'installeur pose aussi des règles udev et des entrées de menu, et, au moins jusqu'à la version 18, crée `/var/BlackmagicDesign/DaVinci Resolve`.

**Mise à jour**

- [P] Le logiciel sait chercher une nouvelle version ([manuel 21.1](https://documents.blackmagicdesign.com/UserManuals/DaVinci_Resolve_21.1_Reference_Manual.pdf), p. 10 et 106). Son comportement sous Linux n'est pas décrit.
- [T] L'installeur récrit `/opt/resolve/libs` : **la réparation est à refaire à chaque mise à jour**.
- [P] Un projet ouvert en 21.2.2 ne s'ouvre plus en 20.3.2.

**Désinstallation**

- [P] Relancer l'installeur et choisir la désinstallation. [T] Ou `/opt/resolve/installer -u`, en root.
- **Risque de perte** : [T] un ancien message place la base de projets dans `/opt/resolve`. Ne jamais effacer ce dossier, ni `/var/BlackmagicDesign`, sans avoir regardé. `~/.local/share/DaVinciResolve` contient aussi des données de l'utilisateur [P].

**Licence** : seule une copie de 2021 a été lue. Elle interdit de redistribuer le logiciel ; aucune clause vue sur l'installation automatisée.

## OBS Studio

**Quelle version**

- [P] Le projet publie deux versions pour Linux : le Flatpak de Flathub et un PPA pour Ubuntu ([téléchargement](https://obsproject.com/download)). Il recommande le Flatpak hors d'Ubuntu ([wiki](https://github.com/obsproject/obs-studio/wiki/Install-Instructions)). Les paquets de Fedora sont « non officiels » : l'aide revient à leur mainteneur ([wiki](https://github.com/obsproject/obs-studio/wiki/Unofficial-Linux-Builds)).
- [P] `com.obsproject.Studio` 33.1.0, 29/12/2026, éditeur vérifié. Environ 600 Mo installés, sans le runtime ; 226,5 Mo à télécharger. Avec son runtime, sur un système qui n'avait aucun Flatpak : 2,7 Go sur le disque (vérifié en conteneur, Fedora 44, 31/12/2026).
- **Piège** [P] : le registre de Fedora a aussi un Flatpak `com.obsproject.Studio`, même branche `stable`, en 32.2.2. Nommer le dépôt `flathub`, et regarder l'origine d'un OBS déjà là.

**Greffons**

- [P] Point d'extension `com.obsproject.Studio.Plugin` : `no-autodownload`, `autodelete`, `versions=stable;test`. Aucun n'arrive seul ; un greffon installé est mis à jour avec OBS et retiré avec lui, même s'il est épinglé (ci-dessous). [D] La branche reste `stable` d'une version à l'autre : Flatpak ne signale pas un greffon devenu incompatible.
- [P] 46 greffons sur Flathub ([liste](https://flathub.org/api/v2/addon/com.obsproject.Studio)). OBS 33 change leur chargement ; les anciens emplacements marchent au moins jusqu'à la 34 ([article](https://obsproject.com/kb/legacy-plugin-locations)).
- [P] Construits depuis octobre 2026 : BackgroundRemoval, MoveTransition, PipeWireAudioCapture, SceneSwitcher, CompositeBlur, SourceRecord et d'autres. OBSVkCapture : 28/05/2026.
- Installations sur Flathub le dernier mois, relevées le 31/12/2026 : GStreamerVaapi 6 541, OBSVkCapture 6 438, BackgroundRemoval 4 520, DroidCam 4 132, Gstreamer 3 808, PipeWireAudioCapture 3 455, WaylandHotkeys 1 253, MoveTransition 842. DroidCam ne sert qu'avec son application sur un téléphone.
- HtmlSource n'est pas retenu : 488 installations, et la « source navigateur » d'OBS affiche déjà une page ou un fichier HTML.
- À écarter : InputOverlay ([ne se charge pas](https://github.com/flathub/com.obsproject.Studio.Plugin.InputOverlay/issues/10)), Ocr et WebSocket, de 2024 ; NVFBC et NDI, en fin de vie.
- [P] Déjà dans OBS : encodage VAAPI, NVENC, QSV et x264, navigateur, WebSocket, capture d'écran par PipeWire.

**Installer les greffons** (vérifié en conteneur, 31/12/2026)

- Un nom inconnu dans une liste fait échouer toute la commande `flatpak install`, avant tout changement : les installer un par un.
- La casse compte : `GStreamerVaapi`, mais `Gstreamer`.
- Déjà là : « is already installed », code 0. Là, mais venu d'un autre dépôt : code 1, rien ne change.
- `flatpak info --system --show-origin ID` donne le dépôt. Son code 1 veut dire absent **ou** illisible : `system/pixodrome-flatpak-from` regarde aussi le dossier de l'installation.
- Le nom du programme ouvert est `obs`, vu par `pgrep -x obs` depuis l'hôte, même lancé par un autre utilisateur. `flatpak ps`, lancé par root, ne le voit pas.
- **GStreamerVaapi 0.4.2 a fait planter OBS 33.1.0 au démarrage** (« free(): invalid pointer »), à chaque fois, sur un PC AMD, Fedora 44 en conteneur, avec un écran virtuel. Il suffit à lui seul ; sans lui, OBS s'ouvre avec les sept autres ; avec lui, OBS s'ouvre aussi s'il ne voit pas la carte graphique. À confirmer dans une vraie session. OBS a déjà son propre encodage VAAPI.
- Les sept autres n'empêchent pas OBS de s'ouvrir. WaylandHotkeys ne s'est pas chargé, l'écran virtuel étant en X11.

**Capture directe d'un jeu** (`obs-vkcapture`, [README](https://github.com/nowrep/obs-vkcapture)) : le greffon ne suffit pas, le jeu doit charger une bibliothèque.

- Steam en paquet, celui du catalogue : `obs-studio-plugin-vkcapture-hook-libs` de Fedora, 1.5.6 en Fedora 45. `obs-studio-plugin-vkcapture`, lui, exige l'OBS de Fedora (`dnf repoquery`, 31/12/2026).
- **Piège** : en x86_64, cette bibliothèque recommande `obs-studio-plugin-vkcapture`, donc DNF installe aussi l'OBS de Fedora. `--setopt=install_weak_deps=False` l'évite, et `dnf upgrade` ne le propose pas ensuite (vérifié en conteneur, Fedora 44 et 45, 31/12/2026, sans nouvelle version de la bibliothèque à ce moment-là). La version i686, pour les jeux 32 bits, ne recommande rien.
- Sa couche Vulkan ne s'active qu'avec `OBS_VKCAPTURE=1` (lu dans son fichier, 31/12/2026).
- Steam en Flatpak : `org.freedesktop.Platform.VulkanLayer.OBSVkCapture`, à la branche de son runtime. [D] Elle reste après la désinstallation d'OBS.
- Chaque jeu a besoin d'une option de lancement dans Steam : `env OBS_VKCAPTURE=1 %command%`, recommandée, pour Vulkan, ou `obs-gamecapture %command%`, pour OpenGL aussi. [D] Une fois OBS désinstallé, la première ne fait plus rien ; la seconde empêcherait le jeu de démarrer, car sa commande n'existe plus. NVIDIA : pilote 515.43.04 ou plus récent, et `nvidia-drm.modeset=1`. La réaction d'EAC dans un jeu protégé est inconnue.
- Sans rien de cela, la capture d'écran ou de fenêtre par PipeWire marche déjà.

**Caméra virtuelle**

- [P] `v4l2loopback` seulement. La version par PipeWire est un brouillon ouvert depuis 2021 ([PR 5377](https://github.com/obsproject/obs-studio/pull/5377)).
- [P] Au démarrage, OBS cherche le module sur l'hôte ; absent, il ne propose pas de caméra virtuelle. À l'activation, s'il n'est pas chargé, il lance `pkexec modprobe v4l2loopback exclusive_caps=1 card_label='OBS Virtual Camera'` hors du bac à sable ([code](https://github.com/obsproject/obs-studio/blob/33.1.0/plugins/linux-v4l2/v4l2-output.c)). Les permissions du Flatpak suffisent. [D] Chargé au démarrage de l'ordinateur, il ne demande pas de mot de passe : c'est ce que fait le catalogue.
- [P] Le module n'est ni dans Linux, ni dans les paquets de Fedora.

| Noyau | Où est le module | Signé par |
|---|---|---|
| Fedora | `akmod-v4l2loopback` 0.15.4 de Terra (Fedora 44 et 45, 31/12/2026), ou de RPM Fusion, compilé sur place | rien, ou la clé locale, qu'EAC v2 refuse, si elle existait avant la compilation |
| Fedora | image `akmods:main-44` ou `main-45` d'Universal Blue, tout prêt | clé d'Universal Blue |
| OGC | image `akmods:ogc-44`, `ogc-45` ou `ogc-lts-45`, tout prêt | clé d'Universal Blue |
| CachyOS | déjà dans ses paquets `*-modules`, sans aucun réglage : 0.15.4 pour 7.4.0-5, GCC et LTO, 0.15.3 pour LTS 6.18.70, bien qu'ils annoncent 0.14.0 (conteneur, 31/12/2026) | clé de compilation du noyau |

- **Terra est retenu, pas RPM Fusion**, que l'[ADR 0004](../docs/adr/0004-terra-plutot-que-rpm-fusion.md) limite à FFmpeg. Avec « Protected Games », ni l'un ni l'autre : ce module garde `akmods`, et DNF refuse alors la montée de version ([essai](recherche-montee-de-version.md)).
- [P] Images du 29/12/2026, lues sans rien installer : module 0.15.4 pour 7.3.11-200.fc44, 7.3.11-300.fc45, 7.3.9-ogc2.1.fc45 et 6.18.68-ogc1.1.fc45. Chaque module exige la version exacte de son noyau.
- [P] Le paquet `v4l2loopback` de RPM Fusion pose `/usr/lib/modules-load.d/v4l2loopback.conf` et `/usr/lib/modprobe.d/98-v4l2loopback.conf`. Terra les met dans deux paquets, ci-dessous. Avec CachyOS, celui des options tire l'akmod pour rien, car ce noyau annonce une version 0.14.0 (conteneur, 31/12/2026) : écrire seulement ces deux réglages.
- [T] Des utilisateurs signalent « Unknown symbol » avec l'akmod ([Fedora 44](https://discussion.fedoraproject.org/t/v4l2loopback-error/197933), [Fedora 45](https://discussion.fedoraproject.org/t/attempts-to-get-v4l2loopback/208509)), sans cause confirmée.

**Le module de Terra** (`system/pixodrome-camera`, version 0.15.4-1 ; vérifié en conteneur, Fedora 44 et 45, 31/12/2026, sauf mention ; module jamais chargé)

- `akmod-v4l2loopback` amène `v4l2loopback`, dont les options sont exactement celles d'OBS, mais **pas `v4l2loopback-akmod-modules`, sans lequel rien ne le charge au démarrage** : le nommer.
- **Sans `help2man`, de Fedora, il ne se compile pas**, et DNF comme `akmods` rendent quand même 0. Juger sur `modinfo -k NOYAU v4l2loopback`, une fois finie la compilation que le paquet lance en arrière-plan. Environ 10 s.
- `akmods` a besoin de `kernel-devel-matched`, qui a besoin du noyau de sa version : avec un noyau plus ancien que celui des dépôts, **DNF apporterait le dernier noyau**. Nommer `kernel-devel-NOYAU` et `kernel-devel-matched-NOYAU` l'évite (compilé ainsi pour 6.19.10-300.fc44, alors que 7.3.11 était dans les dépôts).
- Une compilation en échec ne fait pas échouer `akmods@NOYAU.service` : `akmods` finit toujours par 0, sauf sans les en-têtes du noyau (lu dans 0.6.2-14, 31/12/2026). Pixodrome propose donc quand même le redémarrage.
- Après un échec, `akmods` seul ne réessaie plus ; `akmods --kernels NOYAU` réessaie, et réussit une fois la cause levée (Fedora 44).
- Retirer `v4l2loopback*`, `akmod-v4l2loopback` et `kmod-v4l2loopback*` ensemble, avec `clean_requirements_on_remove=False` : retirer l'akmod seul laisse le module et ses réglages. Restent les compilateurs, `help2man` et les en-têtes du noyau.
- `akmods` part aussi s'il est venu avec la caméra, ce que DNF retient (raison « Dependency »), et si `rpm -e --test` ne trouve rien qui en ait besoin. **Piège** : `dnf install akmods` ne change pas cette raison s'il est déjà là ; seul `dnf mark user` le fait (Fedora 44).
- `akmods.service` crée une paire de clés au premier démarrage, que rien n'enrôle : le module peut donc être signé par une clé que Secure Boot refuse. Une clé enrôlée ensuite ne le signe pas : `akmods --force --rebuild --kernels NOYAU --akmod v4l2loopback`.
- Pas encore vu : le module chargé après un vrai redémarrage, la caméra dans une autre application, et OBS sans mot de passe.

**Webcams et cartes d'acquisition** : [D] un appareil USB standard (UVC) ne demande rien. [P] Les cartes Blackmagic et certaines Elgato demandent un pilote à part.

**Données et désinstallation**

- `flatpak uninstall com.obsproject.Studio` retire OBS et **tous** ses greffons : ceux que l'utilisateur a ajoutés, d'un autre dépôt, ou épinglés. Les runtimes et les autres Flatpaks restent. Il affiche « Failed to uninstall … not installed » pour des greffons déjà retirés, avec le code 0. Si OBS n'est pas là : code 1. Réinstaller OBS ne ramène aucun greffon (vérifié en conteneur, 31/12/2026).
- [P] `flatpak uninstall` garde `~/.var/app/com.obsproject.Studio` (scènes, réglages) ; `--delete-data` l'efface : ne pas l'employer. Les enregistrements vont dans le dossier personnel par défaut.
- [D] Les réglages d'un OBS en paquet, dans `~/.config/obs-studio`, ne sont pas repris par le Flatpak.

## Ce que font les outils d'AppImage

| | Fichier | Sans information de mise à jour | Retrait |
|---|---|---|---|
| [Gear Lever](https://github.com/mijorus/gearlever), développement suspendu d'après son README | `~/AppImages` | source réglée à la main | fichier à la corbeille, menu et icône supprimés |
| [AppImageLauncher](https://github.com/TheAssassin/AppImageLauncher) | `~/Applications` | aucune mise à jour | fichier et menu supprimés |
| [AM](https://github.com/ivan-hc/AM) | `/opt/NOM`, ou un dossier choisi | un script par logiciel, qui compare les versions | script `remove` créé à l'installation |

Aucun n'efface les données du logiciel dans le dossier personnel [D].

## À vérifier par un essai

- [ ] Epic : le fichier garde-t-il son nom et sa place quand le lanceur se met à jour ? L'entrée de menu marche-t-elle encore ?
- [ ] Epic : la connexion par le navigateur revient-elle au lanceur, sous GNOME et KDE ?
- [ ] Epic : `fuse3` est-il là sur une Fedora KDE neuve ?
- [ ] Resolve 21.2.2 sur Fedora 45 : installation, réparation, mise à jour par-dessus. Aucun essai publié n'a été trouvé.
- [ ] Resolve : où sont vraiment les projets, et que laisse `-u`, règles udev comprises ?
- [ ] OBS : la caméra virtuelle avec chaque module, vue par un navigateur et par Discord, sous GNOME et KDE.
- [ ] OBS : GStreamerVaapi le fait-il planter dans une vraie session, avec une carte AMD, Intel ou NVIDIA ? WaylandHotkeys se charge-t-il sous Wayland ?
- [ ] OBS : la capture directe d'un jeu lancé par Steam.
- [ ] Module d'Universal Blue sans verrou du noyau : que fait DNF de ce paquet quand il retire l'ancien noyau ?
- [ ] EAC v2 accepte-t-il un démarrage avec `v4l2loopback` signé par Universal Blue ?
