# Recherche : installer, mettre à jour et désinstaller des logiciels

Comment chaque logiciel que Fedora ne gère pas seule s'installe, se met à jour et se désinstalle. À lire avant d'écrire ou de changer un **logiciel** du catalogue. Ce que le mainteneur a décidé est dans la [feuille de route](../docs/feuille-de-route.md#5-infrastructure-des-logiciels), étape 5.

Recherche du 31/12/2026. **Rien n'a été installé ni lancé**, sauf ce qui porte la mention d'un conteneur, d'une machine virtuelle ou « Constaté » : aucune autre commande d'ici n'est vérifiée. [P] : source primaire. [T] : rapporté par un tiers. [D] : déduction.

## Données de Steam, d'OpenRGB et de Fastfetch

Ce que `user_data` déclare dans `modifications.toml`. Aucune désinstallation ne les touche : elles n'appartiennent à aucun paquet.

| Logiciel | Où | Source |
|---|---|---|
| Steam | `~/.local/share/Steam`, sauf si `XDG_DATA_HOME` est défini, cas non pris en compte ; `~/.steam`, avec un lien vers ce dossier | [P] `/usr/bin/steam` du paquet de Terra, lu dans un conteneur Fedora 44, 31/12/2026 |
| Steam | autres dossiers de jeux, sur d'autres disques : listés dans `libraryfolders.vdf`, en deux copies, dans `steamapps/` et `config/` de ce dossier | [T] [ticket nº 8353](https://github.com/ValveSoftware/steam-for-linux/issues/8353) ; pas vu sur un vrai Steam |
| OpenRGB | `~/.config/OpenRGB` : réglages, profils, journaux ; `/etc/openrgb` pour son service, vide tant qu'il n'a pas tourné | lancé dans un conteneur Fedora 44, 31/12/2026 |
| Fastfetch | `~/.config/fastfetch`, ou `~/fastfetch` si `~/.config` n'existe pas ; `~/.local/share/fastfetch` ; cache dans `~/.cache/fastfetch`, non déclaré | `--list-config-paths`, `--list-data-paths` et `--gen-config`, même conteneur |

## Lanceur d'Epic Games

Dans le catalogue : `epic-games`, et le reste `epic-games-flathub`. Le script est `system/pixodrome-epic-games`. Le vrai lanceur a été installé par Pixodrome en machine virtuelle, jusqu'à son écran de connexion ([essai AF](essai-machine-virtuelle.md#af-logiciels), 31/12/2026) ; les autres essais emploient de fausses AppImage. « Lu » : fichier officiel 0.139.0 lu sans être lancé, dans des conteneurs Fedora 44 et 45, 31/12/2026. « Constaté » : comportement du vrai lanceur 0.139.0, sans Pixodrome, Fedora 45 KDE, 31/12/2026.

**Fichier**

- [P] Page officielle : https://launcher.epicgames.com/ . Préversion. Fedora 43 et plus : une AppImage, x86-64, 176 Mo, `EpicGamesLauncher-x86_64.AppImage`, sans version dans le nom. Ni RPM, ni Flatpak, ni dépôt. Dernière version : 0.139.0, 18/12/2026 ([notes de version](https://launcher.epicgames.com/release-notes)).
- [P] Aucune somme de contrôle sur la page, et la signature AppImage intégrée est vide. Epic publie une signature minisign de chaque version pour son outil de mise à jour, mais sa clé publique complète n'a pas été trouvée : **rien ne prouve l'origine du fichier**, et l'interface le dit.

**Reconnaître sans lancer** (lu)

- AppImage de type 2 : `7f 45 4c 46` à l'octet 0 et `41 49 02` à l'octet 8 ([spécification](https://github.com/AppImage/AppImageSpec/blob/master/draft.md)).
- Ses fichiers sont dans un squashfs (zstd), juste après le programme. Sa position change avec la version : `e_shoff` (8 octets à 40) + `e_shentsize` (2 à 58) × `e_shnum` (2 à 60), petit-boutistes. On y trouve `hsqs`, et la taille utile sur 8 octets à +40.
- **Complet si la taille du fichier atteint position + taille utile.** Il reste ensuite jusqu'à 4095 octets de remplissage, dont la perte ne gêne pas ; `unsquashfs` accepte et refuse les mêmes fichiers. Un trou au milieu échappe à ce contrôle. Seule une extraction complète le verrait : 574 Mo écrits, donc écartée.
- `unsquashfs -o POSITION -cat FICHIER '*.desktop'` donne le `.desktop` de la racine, un lien que cette commande suit dans l'image, sans jamais en sortir. `.DirIcon` est un lien cassé. L'icône est dans `usr/share/icons/hicolor/256x256/apps/EpicGamesLauncher.png`.
- Ce lanceur se reconnaît à `StartupWMClass=EpicGamesLauncher` et `MimeType=x-scheme-handler/com.epicgames.launcher;`, sans version. Une fausse AppImage peut les copier.
- `squashfs-tools` n'est pas toujours là : le paquet de Pixodrome l'exige. Versions 4.6.1 (Fedora 44) et 4.7.4 (Fedora 45).

**Le lancer**

- [P] libfuse est intégrée : `fuse-libs` est inutile. Il faut `fusermount3`, du paquet `fuse3`, exigé par `xdg-desktop-portal` (`rpm -q --whatrequires fuse3`, Fedora 45, 31/12/2026), donc là sous GNOME et KDE. Constaté : l'AppImage démarre.
- [P] Tant qu'elle est ouverte, un processus dont l'exécutable est l'AppImage elle-même sert ses fichiers ([code du runtime](https://github.com/AppImage/type2-runtime/blob/main/src/runtime/runtime.c)). Pixodrome sait ainsi que le lanceur est ouvert, même s'il vient de se remplacer. La variable `APPIMAGE` ne convient pas : un navigateur ouvert par le lanceur peut en hériter [D].

**Mise à jour**

- [P] Le lanceur se met à jour lui-même. [T] Il réécrit son propre fichier, au chemin de la variable `APPIMAGE` ([analyse non officielle](https://github.com/Zyhloh/Unofficial-EGL-Documentation/blob/HEAD/Launcher/SelfUpdate.md)). Le fichier et son dossier restent donc modifiables par l'utilisateur.
- **Pas encore vu** : son nom et sa place après une vraie mise à jour. Sans compte, il n'en cherche pas (« Waiting for authentication before starting update checks », dans son journal) : ouvert puis fermé sans connexion, son fichier garde son nom, sa place, ses droits et son contenu (machine virtuelle, Fedora 44 GNOME et 45 KDE, 31/12/2026).

**Menu et liens**

- [T] Il ne crée ni son entrée de menu, ni l'association des liens `com.epicgames.launcher://` ([analyse](https://github.com/Zyhloh/Unofficial-EGL-Documentation/blob/HEAD/Launcher/Linux.md)). Pixodrome écrit sa propre entrée, avec `%u`, `MimeType` et `StartupWMClass`, et ne recopie pas celle de l'AppImage, qui pourrait nommer un autre programme.
- L'association vient de cette seule entrée : `mimeapps.list`, le choix de l'utilisateur, n'est pas modifié. Essayé dans un conteneur Fedora 44, 31/12/2026 : `gio open com.epicgames.launcher://…` lance l'AppImage, et `xdg-mime query default` donne cette entrée, puis plus rien après la désinstallation. En machine virtuelle, Fedora 44 GNOME et 45 KDE, 31/12/2026 : un lien cliqué dans Firefox ouvre le lanceur, ou arrive à celui qui est déjà ouvert.
- Sa fenêtre est rattachée à cette entrée par `StartupWMClass`, sous GNOME et KDE (mêmes machines). Fenêtre fermée, il reste ouvert sous KDE, avec une icône dans la barre, et la désinstallation est refusée ; sous GNOME, sans icônes de barre, il se ferme.
- `TryExec` cache l'entrée si le fichier n'est plus là ([spécification](https://specifications.freedesktop.org/desktop-entry/latest/)).
- Constaté : **la connexion par le navigateur revient au lanceur sans association de liens**, par un port local. L'association sert aux liens de jeux.
- Constaté : les raccourcis de jeux contiennent le chemin de l'AppImage. D'après son journal, le lanceur contrôle au démarrage qu'ils visent son propre chemin.

**Données et désinstallation**

| Quoi | Où [T] |
|---|---|
| Jeux | `~/Games` par défaut, que d'autres lanceurs peuvent aussi employer |
| Dossier de chaque jeu | `dir`, dans `~/.local/share/com.epicgames.eglv2/installations.jsonl` : une ligne JSON par changement ([format](https://github.com/Zyhloh/Unofficial-EGL-Documentation/blob/HEAD/Launcher/LocalData.md)) |
| Réglages, journaux, connexion, Proton et préfixes des jeux | `~/.local/share/com.epicgames.eglv2`, sauf si `XDG_DATA_HOME` est défini, cas non pris en compte |
| Cache, non déclaré | `~/.cache/com.epicgames.eglv2` |
| Autres, laissés | trousseau de clés, démarrage automatique éventuel |

- [T] Un préfixe peut contenir des sauvegardes absentes du nuage.
- [P] Depuis la 0.117, les réglages du lanceur savent supprimer ses données. Aucune procédure propre à l'AppImage n'a été trouvée.
- Constaté : le service d'Easy Anti-Cheat est dans le système, et n'appartient à aucun paquet. Un autre jeu peut s'en servir : il reste, et le bilan le dit. [T] Son unité s'appelle `easyanticheat_eos` ([code d'un autre projet](https://github.com/Crafer32/EasyAntiCheat-nosystemd/blob/HEAD/devuan/shim/systemctl)) ; nom à confirmer.

**Paquet de Flathub**, `com.epicgames.launcher` : [P] non vérifié, tenu par un développeur de Heroic. Il part du `.deb` d'Epic, avec une somme fixée, coupe la mise à jour interne et remplace le Proton d'Epic par UMU-Proton ([dépôt](https://github.com/flathub/com.epicgames.launcher)). La 0.139.0 y est arrivée deux jours après Epic. Pixodrome le signale et le laisse.

## DaVinci Resolve

**Ce qui a été essayé** : la version gratuite 21.0.4, avec `tools/resolve.sh` ([mode d'emploi](../tools/resolve/README.md)), sur un PC AMD, en conteneur, Fedora 44 et 45, le 31/12/2026. La 21.2.2 ne l'a été que pour l'installation, l'ouverture, le montage et l'export. « Mesuré » renvoie à ces essais. L'écran y est virtuel : ni lecture en direct, ni NVIDIA, ni Intel. Une session complète et SELinux : en machine virtuelle, sans carte ([essai AG](essai-machine-virtuelle.md#ag-davinci-resolve)), puis sur un vrai PC (ci-dessous).

**Fichier**

- [P] Version 21.2.2, 15/12/2026 ; [dernière version](https://www.blackmagicdesign.com/api/support/latest-stable-version/davinci-resolve/linux), lisible sans formulaire. Le site demande un formulaire pour télécharger (`requiresRegistration`, [index officiel](https://www.blackmagicdesign.com/api/support/us/downloads.json)). Aucune somme de contrôle vue.
- Un `.zip`, qui contient un `.run`, lui-même une AppImage. La glib livrée est la 2.68.4 dans la 21.0.4, la 2.82.4 dans la 21.2.2.
- [P] [Configuration demandée](https://www.blackmagicdesign.com/support/content/readme/11690d9607014e7584a3818a6d69d955) : Rocky Linux 8.6, 32 Go de mémoire, carte graphique dédiée de 4 Go, OpenCL 1.2 ou CUDA 12.8, pilote NVIDIA 580.119.02 ou plus récent. Fedora n'est pas citée.

**Installation sans root** (mesuré)

- `./DaVinci_Resolve_…_Linux.run --appimage-extract` déplie tout dans le dossier en cours, en une dizaine de secondes : 6,9 Go pour la 21.0.4, 8,5 Go pour la 21.2.2. `bin/resolve` s'ouvre ensuite tel quel, sans aucune réparation. Il écrit beaucoup de lignes : les envoyer dans un fichier.
- **Sans même lancer le fichier** : une fois le `.run` sorti du `.zip` (4 Go, 10 s, presque aucune compression), `unsquashfs -o DÉBUT -d DOSSIER` donne les mêmes 6,9 Go en une seconde sur un disque rapide, et `-cat` lit aussitôt `License.html`, 64 lignes de texte. `DÉBUT` est donné par `system/pixodrome-appimage`. Essayé avec la 21.0.4 et la 21.2.2, Fedora 45, 31/12/2026. Dépliées, elles prennent 1,81 et 2,03 fois la taille de leur `.run` : 13,5 Go en tout pour la 21.2.2, avec le `.run`. Pixodrome demande 3,25 fois le `.run`, car la taille exacte n'est lisible qu'une fois celui-ci sorti.
- **Reconnaître le fichier sans le lancer** (mesuré, 21.0.4 et 21.2.2) : le titre de la page `ReadMe.html`, dans son dossier `docs`, est « DaVinci Resolve » et la version, et `bin/resolve` contient son numéro suivi de `_lite`. [D] Studio a « DaVinci Resolve Studio » pour titre, et pas `_lite`. Ne pas chercher le mot « Studio » : les textes de la version gratuite le contiennent. Un `.zip` coupé fait échouer `unzip -Z1`.
- Le dossier `LUT` du logiciel contient celles de l'éditeur. L'utilisateur y ajoute les siennes : ce sont les fichiers absents de `filelist.txt`, que l'archive contient (mesuré).
- L'entrée de menu livrée est un modèle, sans `StartupWMClass` : la fenêtre s'appelle `resolve`. La seule icône est `graphics/DV_Resolve.png`, en 128 × 128. Rien d'autre n'est à écrire : ni droits spéciaux, ni type de fichier (mesuré).
- Paquets nécessaires : ceux de `davinci-resolve-packages`, dans `modifications.toml`. **Un bureau cache un paquet oublié** : `libglvnd-glx` (`libGL.so.1`), `libglvnd-egl` et `libX11-xcb` manquaient à cette liste, et rien ne le montrait avant l'essai sur un Fedora sans bureau (31/12/2026, Fedora 45). La 21.2.2 contient en plus un navigateur, dans `ChromiumEmbeddedFramework`, qui demande `cairo`, `pango`, `libXcomposite`, `libXdamage` et `libglvnd-gles`. `libxcrypt-compat` manque même sur un Fedora ordinaire, et `rocm-opencl` est nécessaire avec une carte AMD. Ouvert, Resolve ne charge rien d'autre de Fedora que `pipewire-alsa`, que chaque bureau contient (21.0.4, Fedora 44 et 45). `bin/resolve` demande aussi `libOpenCL.so.1` (`objdump -p`), même avec une carte NVIDIA : `ocl-icd` ou `OpenCL-ICD-Loader` le donnent et s'excluent, donc Pixodrome demande la bibliothèque, pas un paquet.
- Déplier saute la licence, que l'installeur officiel fait accepter. Elle est dans `License.html`, dans le dossier `docs` du logiciel déplié : elle interdit de modifier et de copier le logiciel. Son texte change d'une version à l'autre, et le numéro de cette clause aussi (7 dans la 21.0.4, 8 dans la 21.2.2) : n'en citer aucun.
- **Comment l'installeur officiel la fait accepter** (essayé avec la 21.0.4, conteneur Fedora 45, 31/12/2026) : pages « Introduction », « Read Me », « License Agreement », puis « Ready to install ». La licence défile dans un cadre ; dessous, une case décochée, « I agree to the terms and conditions of the license ». « Next » est désactivé tant qu'elle n'est pas cochée, sans obliger à défiler jusqu'à la fin. En mode texte (`installer -i`) : le texte entier d'un bloc, puis « Do you agree to the terms and conditions of this license? (y/n): » ; Entrée, `n` ou une autre réponse arrêtent tout sans rien installer.
- **Pourquoi pas l'installeur en root** (scripts de la 21.0.4 lus, pas lancés) : il donne `/opt/resolve` à l'utilisateur (`chown -R`), donc plus rien n'y serait sûr à lancer en root ; il ouvre à tous les périphériques `hidraw*` (règle udev, mode 0777) et `/var/BlackmagicDesign`. Il refuse aussi Fedora, faute d'un paquet nommé `zlib`, sauf avec `SKIP_PACKAGE_CHECK=1`. Ses règles udev servent aux pupitres de l'éditeur : sans root, [D] ceux-ci ne marcheront pas.

**Installé par Pixodrome** (vérifié le 31/12/2026 avec `tools/resolve.sh`, vraie 21.0.4, conteneurs Fedora 44 et 45, PC AMD)

- `pixodrome-cli` l'installe, licence comprise, avec les seuls paquets du catalogue : aucune bibliothèque ne manque. Ouvert par son entrée de menu, il importe, monte et exporte, avec image et son.
- La 21.2.2 a réussi les mêmes essais, sur Fedora 45.
- En machine virtuelle le même jour, Fedora 45 GNOME et Fedora 44 KDE, les deux versions : aucun refus de SELinux de l'installation à la désinstallation. Sans carte qui calcule, Resolve montre son accueil, puis « Unsupported GPU Processing Mode », et ne crée aucun projet. Fermé, il a mis plus de 5 secondes à s'arrêter (21.0.4) : jusque-là, Pixodrome le dit encore ouvert.
- Resolve ouvre le micro dès son démarrage : GNOME montre son voyant orange (21.2.2, Fedora 45).
- Resolve ouvert, la désinstallation est refusée. Fermé, il part, et la bibliothèque de projets ne change pas d'un octet. Réinstallé, il montre le projet, l'ouvre et l'exporte.
- Sa liste `filelist.txt` ne nomme pas tous ses fichiers (`.DirIcon`, `CentOSUpdate/`), mais toutes ses tables de couleurs : après un export, aucune n'est prise pour un ajout de l'utilisateur.

**Sur un vrai PC** (vérifié les 31/12/2026 et 01/01/2027, 21.0.4, PC AMD, Fedora 45 KDE, [nº 243](https://github.com/Chevek/pixodrome/issues/243))

- Installé par `pixodrome-cli apply` et ouvert par le menu. Lecture fluide d'un projet fait à la souris, sans aucun trou dans le son enregistré. Coupe et export par un script : 1,2 s, image et son bons.
- Aucun refus de SELinux pour Resolve. Désinstallé sans mot de passe, il laisse les projets, et leurs bases sont intactes.
- **Piège des scripts** : dans un projet neuf, `SetSetting("timelineFrameRate", "25")` laisse `timelinePlaybackFrameRate` à 24, que Resolve refuse de changer ensuite. À la lecture, le son a alors des trous après 3 secondes. Un projet fait à la souris n'a pas ce défaut.

**La réparation de glib ne sert plus** (mesuré)

- Les guides font retirer la glib livrée, ou imposer celle de Fedora par `LD_PRELOAD`. La cause : une 18.6.6 demande `librsvg-2.so.2` à Fedora, qui charge Pango et gdk-pixbuf, trop récents pour la glib 2.68.4 : 13 symboles introuvables (`ldd -r`, Fedora 45).
- Les 21.0.4 et 21.2.2 ne demandent plus `librsvg` : aucun symbole introuvable. Huit essais de la 21.0.4 (Fedora 44 et 45, réglages de GNOME et de KDE, avec et sans `LD_PRELOAD`) donnent le même résultat.
- Rien d'officiel n'annonce ce changement, et ArchWiki, l'AUR, nixpkgs et Gentoo gardent leur contournement (lus le 31/12/2026).
- À contrôler à chaque version : `tools/resolve.sh libraries`.

**Sans micro, l'export ne finit jamais** (mesuré, 21.0.4 et 21.2.2, Fedora 44 et 45)

- Sans aucune **entrée** son, le moteur audio attend sans fin, et rien ne l'explique à l'écran. Une sortie son ne suffit pas. Un micro factice ajouté pendant le blocage le débloque en une ou deux secondes.
- [T] Signalé en partie chez [CachyOS](https://discuss.cachyos.org/t/davinci-resolve-studio-21-0-no-audio-no-meters-as-normal-user-works-only-as-root-pipewire-nvidia/30781) et [EndeavourOS](https://forum.endeavouros.com/t/no-sound-in-davinci-not-aac/79121).
- **Sur un vrai PC aussi** (21.0.4, Fedora 45 KDE, 01/01/2027), micros cachés par un réglage de WirePlumber : bloqué à 0 % pendant 5 minutes, alors que les sorties son étaient là. Micros rendus, l'export finit seul en 15 s.
- **Un export débloqué est à refaire** : Resolve l'annonce terminé, sans erreur, mais son fichier commence par 1,08 s de silence, puis le son a 57 ms de retard. Vu une fois. WirePlumber avait été relancé pendant l'export, pour rendre les micros : la cause n'est pas départagée.
- Un PC qui n'a jamais eu de micro n'a pas été essayé.
- **Pixodrome prévient** dans le plan et après le bilan, seulement s'il en est sûr, et ne crée jamais de faux micro (`pixodrome-davinci-resolve no-sound-input`, avec les droits de l'utilisateur). Une entrée est un nœud `Audio/Source`, `Audio/Source/Virtual` ou `Audio/Duplex` de `pw-dump` ; le retour d'une sortie son n'en est pas un.
- Il ne dit rien à distance, ni si PipeWire ou WirePlumber est arrêté : interroger PipeWire le démarrerait, par son socket. Rien non plus sans aucune sortie : juste après le démarrage de WirePlumber, aucun appareil n'est encore listé. Vérifié avec le vrai service de son le 01/01/2027, dans des conteneurs Fedora 44 et 45 (PipeWire 1.6.12, WirePlumber 0.5.19).
- Limite : un micro coupé (muet) reste une entrée. Son effet sur un export n'a pas été essayé.

**Formats de la version gratuite** (mesuré, 21.0.4, carte AMD : image comparée à l'original, volume du son)

| | Lu | Pas lu |
|---|---|---|
| Image | DNxHR LB, SQ, HQ, HQX et 444 (`.mov` ; HQ aussi en `.mxf`), ProRes 422 HQ et 4444, CineForm, FFV1 (sauf ci-dessous), AV1 en 8 et 10 bits, APV, VP8, VP9, MPEG-2, MPEG-4, MJPEG, PNG | H.264, H.265, H.266 ; DNxHR en `.mkv` |
| Son | PCM 16, 24 et 32 bits, ALAC, MP3, FLAC en `.mkv` | AAC, AC-3, E-AC-3, Opus, Vorbis |

- **Un son que Resolve ne lit pas est muet, sans aucune erreur.** Pour l'AAC et l'AC-3, il affiche même leur nom.
- **La 21.2.2 gratuite ne lit toujours ni H.264, ni H.265, ni AAC** (conteneur Fedora 45, un PC AMD, 01/01/2027, à la souris) : une vidéo H.264 ou H.265 avec du son AAC, en `.mp4`, n'entre pas dans le montage, et un DNxHR avec du son AAC y entre muet (−91 dB). Le même DNxHR avec du PCM est lu et exporté. La [liste officielle de la 21.1](https://documents.blackmagicdesign.com/SupportNotes/DaVinci_Resolve_21_Supported_Codec_List.pdf) (septembre 2026, page « Rocky Linux ») dit pareil : H.264 et H.265 pour Studio seulement, AAC pour personne.
- **Les fichiers du convertisseur sont lus**, image et son : DNxHR HQ et PCM en `.mov`, avec une ou deux pistes son, à 30 images par seconde, faits à partir de H.264 et de H.265 avec du son AAC (`tools/resolve.sh import`, 21.0.4, conteneurs Fedora 44 et 45, un PC AMD, 01/01/2027). Le même jour, sur Fedora 45 : chaque format d'« avant le montage », DNxHR HQX en HDR (HLG), PCM 24 bits en `.mkv`, et DNxHR copié d'un `.mkv`.
- **La transparence d'un ProRes 4444 est gardée** : seul dans un montage, ce qui est transparent devient noir.
- **Un FFV1 n'est pas toujours lu** : « Media Offline » avec de la transparence (`yuva…`, `gbrap12le`) ou en `yuv420p16le`. Lus : `yuv420p`, `yuv422p` et `yuv444p` jusqu'à 12 bits selon les cas essayés, gris, RVB de 8 à 16 bits, `bgra` et `gbrap16le`. Le convertisseur évite les premiers, et convertit une telle vidéo (21.0.4, conteneur Fedora 45, 01/01/2027).
- En `.mp4`, il n'exporte qu'en « YUV 422 10-bit » (APV) : aucun MP4 courant sans le [convertisseur](recherche-convertisseur.md), que le catalogue installe avec Resolve s'il y a un dépôt de Pixodrome.
- [P] La [liste officielle de la 21.1](https://documents.blackmagicdesign.com/SupportNotes/DaVinci_Resolve_21_Supported_Codec_List.pdf) réserve H.264 et H.265 à Studio, et l'AV1 aux cartes NVIDIA. L'AV1 est pourtant lu ici avec une carte AMD.

**Deux puces graphiques** (mesuré, 21.0.4, conteneur Fedora 45, un PC AMD à deux puces, 31/12/2026)

- **L'affichage et le calcul vont ensemble.** Sans aucun réglage, ou avec le calcul seul imposé, Resolve ne s'ouvre pas (« Failed to create OpenCL context »). Avec l'affichage seul imposé (`DRI_PRIME`), il calcule sur la petite puce. Il faut poser les deux réglages, ou aucun. Si l'affichage est dessiné par le processeur (rendu logiciel), il reste à « Loading color page ».
- L'entrée de menu lance donc `system/pixodrome-davinci-resolve-launcher`, qui choisit à chaque ouverture. Installé par Pixodrome, il fait dessiner et calculer la plus puissante, et l'export réussit.
- Dans une vraie session, avec la plus puissante par défaut (Fedora 45 KDE, 31/12/2026) : elle dessine et calcule. Le lanceur cache la petite au calcul : le journal de Resolve ne nomme qu'une carte (« Detected 1 GPUs »).
- **AMD** : `DRI_PRIME=pci-0000_03_00_0`, l'adresse de la carte ([Mesa](https://docs.mesa3d.org/envvars.html)), et `ROCR_VISIBLE_DEVICES=GPU-…`, son identifiant ([AMD](https://rocm.docs.amd.com/en/docs-7.2.1/conceptual/gpu-isolation.html), [code](https://github.com/ROCm/ROCR-Runtime/blob/rocm-7.2.1/runtime/hsa-runtime/core/inc/amd_filter_device.h)). `DRI_PRIME=1` veut dire « pas celle par défaut » : ce peut être la petite.
  - Beaucoup de cartes n'ont pas d'identifiant (`unique_id` vaut 0) : ni les puces intégrées, ni les RX 400 à 5000, 6600, 6700 et 7600. Le programme donne alors le rang, compté à cette ouverture dans les fichiers que ROCm lit lui-même ([code](https://github.com/ROCm/ROCR-Runtime/blob/rocm-7.2.1/libhsakmt/src/topology.c)) : les nœuds de `/sys/class/kfd/kfd/topology/nodes` dont le fichier `/dev/dri/renderD*` s'ouvre. L'ordre peut donc changer sans le tromper.
  - La plus puissante : le plus d'unités de calcul × fréquence. La mémoire ne classe pas les puces : Resolve voit 15 Go à la petite.
- **Intel et AMD** : l'OpenCL d'Intel est caché par `OCL_ICD_VENDORS` et `OCL_ICD_FILENAMES`. `clinfo` ne voit alors que celui d'AMD, avec `ocl-icd` comme avec `OpenCL-ICD-Loader` (Fedora 45, 31/12/2026, sans puce Intel).
- **NVIDIA et une puce AMD ou Intel** (pas essayé, seulement de faux ordinateurs) : les [trois variables de NVIDIA](https://download.nvidia.com/XFree86/Linux-x86_64/580.119.02/README/primerenderoffload.html) pour l'affichage, celles que pose aussi [le bureau](https://gitlab.freedesktop.org/hadess/switcheroo-control/-/blob/3.0/src/switcheroo-control.c), et `ROCR_VISIBLE_DEVICES` vide pour qu'aucune puce AMD ne calcule. CUDA ne voit que les cartes NVIDIA : avec une seule, il n'y a rien à désigner. Avec plusieurs, [`CUDA_VISIBLE_DEVICES`](https://docs.nvidia.com/cuda/cuda-programming-guide/05-appendices/environment-variables.html) accepterait leur identifiant, que donne `nvidia-smi`.
- **Rien ne change** avec une seule puce, deux cartes NVIDIA, une carte dédiée AMD et une NVIDIA, ou si l'utilisateur a déjà choisi par une de ces variables. Une carte AMD qu'il désigne par `DRI_PRIME=pci-…` calcule aussi. `HIP_VISIBLE_DEVICES`, `HSA_OVERRIDE_GFX_VERSION` et, sans NVIDIA, `CUDA_VISIBLE_DEVICES` ne comptent pas : elles ne changent rien à l'OpenCL d'AMD (mesuré).
- Ne pas mettre `PrefersNonDefaultGPU` dans l'entrée de menu : [D] le bureau poserait `DRI_PRIME` avant le programme, qui le prendrait pour un choix de l'utilisateur.

**Quelles cartes peuvent calculer ?** Resolve n'est proposé qu'avec l'une d'elles.

- **NVIDIA** : avec un des quatre pilotes du catalogue. Tant que ce pilote attend sa clé, Resolve et ses paquets attendent aussi, sauf si une autre carte calcule.
- **AMD** : si ROCm accepte la puce. Le pilote `amdgpu` donne sa version dans `/sys/class/kfd/kfd/topology/nodes/*/properties`, ligne `gfx_target_version`, lisible sans root. La liste des versions acceptées est dans [`device.cpp`](https://github.com/ROCm/clr/blob/rocm-7.2.2/rocclr/device/device.cpp), la même dans Fedora 44 et 45 : depuis les R9 285 et 380 (80001) jusqu'aux RX 9000 (120001). Kaveri et Hawaii (R9 290) sont refusées ; les puces plus anciennes n'ont aucune ligne. Détection : `gpu-amd-rocm`.
  - Limites : sans pilote chargé (`nomodeset`), ou avec une puce plus récente que la liste, la réponse est « indéterminé », et ROCm ne vient pas. **Quand Fedora change de version de ROCm, relire ce fichier et la liste `ROCM` de `crates/engine/src/detections/gpu.rs`.**
  - Acceptée par ROCm ne veut pas dire que Resolve marche bien avec : seule une carte récente a été essayée.
- **Intel seule** : proposé avec un avertissement, car personne ne l'a essayé ici.

**Langues et polices** (mesuré, 21.0.4)

- Resolve contient sa police, Open Sans : un titre est identique avec et sans le paquet de Fedora. Il est correct en anglais, allemand, espagnol, français, polonais, portugais, russe et turc.
- **En chinois, japonais et coréen, un titre n'est que des carrés vides** : Resolve ne change pas de police seul. Avec « Noto Sans CJK SC », « JP » ou « KR » choisie dans le titre, il est correct. Paquet : `default-fonts-cjk-sans`, déjà dans Fedora. Le bilan le dit donc à qui lit une de ces langues (`applied_notices`), avec le nom exact de la police, « TC » à Taïwan et « HK » à Hong Kong compris ; ces deux-là n'ont pas été essayées dans Resolve.
- Interface : anglais, allemand, chinois simplifié, coréen, espagnol, français, italien, japonais, portugais, russe, thaï, vietnamien. **Ni polonais ni turc.**

**Mise à jour**

- Resolve annonce lui-même une nouvelle version à son ouverture. « Download » ouvre dans le navigateur le lien direct du `.zip`, sans formulaire (mesuré).
- Installer par-dessus l'ancienne version garde ses anciennes bibliothèques (mesuré avec l'installeur, sans root) : déplier dans un nouveau dossier, puis y reprendre les `LUT` ajoutées, avec leurs sous-dossiers. Sans elles, un projet affiche « Missing LUT » et de fausses couleurs. `.license` n'existe pas dans la version gratuite.
- La 21.2.2, mise à la place de la 21.0.4, retrouve les projets et les réglages (mesuré) : ils sont dans le dossier personnel.
- **Mise à jour par Pixodrome, de la 21.0.4 à la 21.2.2** (vérifié le 31/12/2026 avec `tools/resolve.sh update`, conteneur Fedora 44, PC AMD) : refusée tant que Resolve est ouvert ; la licence, qui a changé, est redemandée. Les projets sont copiés, octet pour octet, dans `~/.local/share/pixodrome/davinci-resolve-projects`. Le projet fait avant s'ouvre et s'exporte, avec la langue et la table de couleurs de l'utilisateur.
- **Aucune mise à jour sans une copie de tous les projets** (décision du mainteneur, 31/12/2026) : refusée si une bibliothèque de `.dblist` est introuvable, dans un dossier vide (là où un disque débranché se monte) ou sur un serveur. Le refus la nomme comme Resolve, et dit de rebrancher le disque, ou de la retirer de la liste dans le gestionnaire de projets. Celle que Resolve crée à sa première ouverture peut manquer. Une réparation n'est pas concernée. Une réinstallation non plus, car personne ne pourrait alors corriger la liste : elle copie ce qu'elle peut, garde la copie précédente du reste, et le bilan nomme ce qui manque.
- Les tables de couleurs reprises sont exactement celles de la version en place : une table supprimée ne revient pas.
- Une application propose cette mise à jour sans `--add`, sauf avec `--yes`. S'il manque aussi l'entrée de menu ou l'icône, la réparation vient d'abord, sans fichier, et la mise à jour au passage suivant.
- Un navigateur nomme un second téléchargement `…_Linux(1).zip` ou `…_Linux (1).zip` : reconnu aussi.
- Après une mise à jour, Resolve montre de nouveau son accueil, puis « Start », avec les réglages existants (mesuré).
- La version se lit dans le titre de la page `ReadMe.html`, dans le dossier `docs`, du fichier comme de la copie en place. Celle d'un `.zip` se lit dans le nom du `.run` qu'il contient, puis se contrôle une fois ce `.run` sorti.
- [P] Un projet ouvert en 21.2.2 ne s'ouvre plus en 20.3.2. Il s'est rouvert en 21.0.4 (mesuré) : dire « peut ne plus s'ouvrir ».
- [P] Depuis la 21.1, la version gratuite n'accepte plus les scripts Python ([notes](https://www.blackmagicdesign.com/support/content/readme/59dd4eef1f4941c29fb8dc48b33f5c87)). Nos essais par script demandent donc la 21.0.4.

**Données et désinstallation**

- Les projets sont dans `~/.local/share/DaVinciResolve/Resolve Project Library`. Ce dossier seul suffit à les rouvrir. L'utilisateur peut en ajouter ailleurs : une ligne `Nom:/dossier:*:::DISK` par bibliothèque dans `~/.local/share/DaVinciResolve/configs/.dblist` (mesuré ; [D] pour un autre dossier).
- Resolve crée aussi, dans le dossier Vidéos de l'utilisateur, `Resolve Project Backups`, `.gallery` et `CacheClip` ; dans son dossier Documents, `BlackmagicDesign` ; et parfois `~/DaVinci Resolve Media`. Vidéos et Documents suivent `~/.config/user-dirs.dirs` (mesuré).
- Dans son propre dossier, il écrit `logs/` et crée des dossiers vides : ce dossier doit rester inscriptible. Ses fichiers sont ouverts à tous (666 et 777) : le dossier qui le contient est donc en 700 (mesuré).
- **Savoir s'il est ouvert** : par le premier argument de `/proc/PID/cmdline`. La 21.2.2 cache `exe` même à son utilisateur, et son processus change de nom (mesuré).
- [T] Une ancienne version, installée en root, a pu mettre la base de projets dans `/opt/resolve`. Ne jamais effacer ce dossier, ni `/var/BlackmagicDesign`, sans avoir regardé.
- **Retirer une installation officielle de `/opt/resolve`** : `sudo /opt/resolve/installer -u` demande une confirmation, puis réussit (vérifié en conteneur, Fedora 45, 31/12/2026, avec l'installeur et les scripts de la 21.2.2). Il ne retire que ses propres fichiers : une table de couleurs ajoutée et une ancienne base de projets restent, donc le dossier `/opt/resolve` aussi. Pixodrome cherche donc `bin/resolve`, pas ce dossier. Il laisse cette installation en place, la compte comme installée, et donne cette commande.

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

**Installer les greffons** (vérifié en conteneur, 31/12/2026 : Fedora 45, et Fedora 44 pour ce qui demande d'ouvrir OBS)

- Un nom inconnu dans une liste fait échouer toute la commande `flatpak install`, avant tout changement : les installer un par un.
- La casse compte : `GStreamerVaapi`, mais `Gstreamer`.
- Déjà là : « is already installed », code 0. Là, mais venu d'un autre dépôt : code 1, rien ne change.
- `flatpak info --system --show-origin ID` donne le dépôt. Son code 1 veut dire absent **ou** illisible : `system/pixodrome-flatpak-from` regarde aussi le dossier de l'installation.
- Le nom du programme ouvert est `obs`, vu par `pgrep -x obs` depuis l'hôte, même lancé par un autre utilisateur. `flatpak ps`, lancé par root, ne le voit pas.
- **GStreamerVaapi 0.4.2 fait planter OBS au démarrage s'il voit une carte graphique, mais pas le dossier `/dev/dri/by-path`** (« free(): invalid pointer »). C'est le cas dans un conteneur `--privileged`, pas sur un Fedora ordinaire : le greffon reste dans la liste.
  - Prouvé, sur un PC AMD, Fedora 44 en conteneur, 31/12/2026 : la fonction `get_device_name` du greffon libère une liste jamais remplie (pile lue avec `gdb`). Sans ce dossier, OBS 33.1.0 plante toujours, sous X11 comme sous Wayland ; avec celui de l'ordinateur, `-v /dev/dri:/dev/dri:ro`, il s'ouvre toujours, et le greffon enregistre. À monter dans tout essai en conteneur qui ouvre OBS.
  - Prouvé, sur des Fedora 44 KDE et 45 GNOME neuves, en machine virtuelle, 31/12/2026 : le dossier existe, le greffon se charge et OBS s'ouvre. Mais ces machines n'ont aucun encodeur VAAPI : la fonction en cause n'y est pas appelée.
  - [D] Un vrai ordinateur n'est pas touché, quelle que soit la marque de sa carte : la règle `60-drm.rules` de systemd crée ce dossier, et ce code ne regarde pas la marque. OBS lancé dans Distrobox ou Toolbox pourrait l'être. À confirmer dans une vraie session, avec une vraie carte.
  - Non signalé en amont, d'après une recherche du 31/12/2026. OBS a déjà son propre encodage VAAPI ; le greffon ajoute des réglages, aucun codec.
- **Les huit greffons se chargent** dans une vraie session, d'après le journal d'OBS 33.1.0 : Fedora 45 GNOME et 44 KDE, Wayland, en machine virtuelle sans carte graphique, 31/12/2026. En X11, WaylandHotkeys ne se charge pas (conteneur).

**Raccourcis hors de la fenêtre d'OBS** (machine virtuelle, Fedora 45 GNOME et 44 KDE, Wayland, 31/12/2026) : ils marchent, par WaylandHotkeys. Au premier démarrage, le bureau montre la liste des raccourcis d'OBS : l'utilisateur leur donne une touche là, puis dans les réglages du bureau, pas dans ceux d'OBS. La fenêtre revient quand OBS a de nouveaux raccourcis, une scène par exemple ; GNOME y remontre toute la liste, KDE les nouveaux seulement.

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

**Le module de Terra, pour le noyau de Fedora** (`system/pixodrome-camera`, version 0.15.4-1 ; vérifié en conteneur, Fedora 44 et 45, 31/12/2026, sauf mention)

- `akmod-v4l2loopback` amène `v4l2loopback`, dont les options sont exactement celles d'OBS, mais **pas `v4l2loopback-akmod-modules`, sans lequel rien ne le charge au démarrage** : le nommer.
- **Sans `help2man`, de Fedora, il ne se compile pas**, et DNF comme `akmods` rendent quand même 0. Juger sur `modinfo -k NOYAU v4l2loopback`, une fois finie la compilation que le paquet lance en arrière-plan. Environ 10 s.
- `akmods` a besoin de `kernel-devel-matched`, qui a besoin du noyau de sa version : avec un noyau plus ancien que celui des dépôts, **DNF apporterait le dernier noyau**. Nommer `kernel-devel-NOYAU` et `kernel-devel-matched-NOYAU` l'évite (compilé ainsi pour 6.19.10-300.fc44, alors que 7.3.11 était dans les dépôts).
- Une compilation en échec ne fait pas échouer `akmods@NOYAU.service` : `akmods` finit toujours par 0, sauf sans les en-têtes du noyau (lu dans 0.6.2-14, 31/12/2026). Pixodrome propose donc quand même le redémarrage.
- Après un échec, `akmods` seul ne réessaie plus ; `akmods --kernels NOYAU` réessaie, et réussit une fois la cause levée (Fedora 44).
- **Une caméra déjà là**, de RPM Fusion ou réglée à la main, compte comme installée. Tout réglage de chargement est reconnu : `v4l2loopback` dans un `modules-load.d` de `/etc`, `/run` ou `/usr/lib`. Pixodrome n'y touche que si l'utilisateur la demande, et ne remplace pas son akmod.
- **Quand elle revient d'office** : seulement si un noyau ou la clé locale a changé depuis le dernier `pixodrome-camera install`, qui le note dans `/var/lib/pixodrome/camera`. Une compilation qui échoue est dite (« that could not be built ») et réessayée sur demande, pas à chaque plan. Le même fichier dit quel noyau démarre par défaut, que seul root peut lire : `missing` regarde donc le même que `install`, même si l'utilisateur a choisi un ancien noyau.
- Retirer `v4l2loopback*`, `akmod-v4l2loopback` et `kmod-v4l2loopback*` ensemble, avec `clean_requirements_on_remove=False` : retirer l'akmod seul laisse le module et ses réglages. Restent les compilateurs, `help2man` et les en-têtes du noyau.
- `akmods` part aussi s'il est venu avec la caméra, ce que DNF retient (raison « Dependency »), et si `rpm -e --test` ne trouve rien qui en ait besoin. **Piège** : `dnf install akmods` ne change pas cette raison s'il est déjà là ; seul `dnf mark user` le fait (Fedora 44). Il en va de même de `kernel-devel-matched` : nommé par Pixodrome, il aurait la raison « User », donc `dnf mark dependency` la corrige aussitôt, et celui que l'utilisateur a demandé reste. `help2man` reste toujours. Tout part en une transaction : interrompue, il ne manque rien, ou tout est parti.
- **La clé locale** : la caméra ne la demande jamais, et s'en sert si Secure Boot l'accepte déjà. « Jamais créée pour la caméra » veut dire « jamais demandée ni enrôlée » : `akmods.service`, de Fedora, crée une paire de clés au premier démarrage, que rien n'enrôle. Le module peut donc être signé par une clé que Secure Boot refuse.
- **Un module compilé avant la clé garde son ancienne signature, ou n'en a pas** : `akmods` ne le refait pas de lui-même. `akmods --force --rebuild --kernels NOYAU --akmod v4l2loopback` le recompile et le signe. `pixodrome-camera missing` nomme cette signature dès que la clé est enrôlée, même avec Secure Boot inactif : le passage suivant la refait d'office. Essayé en conteneur, puis en machine virtuelle avec Secure Boot : le module sans signature est refusé (« Loading of unsigned module is rejected »), et accepté après ce passage (Fedora 44 KDE, 31/12/2026).
- Demandée dans le même plan que la clé locale (premier pilote « Performance » par exemple), la caméra attend le passage suivant. Si la clé locale part, le plan dit que la caméra ne servira plus avec Secure Boot. Rien ne la retire.
- **En machine virtuelle**, Secure Boot absent, Fedora 45 GNOME et 44 KDE, 31/12/2026 : si le noyau en cours est celui par défaut, la caméra est là dès l'application, sans redémarrer, puis à chaque démarrage. OBS la démarre sans mot de passe. Chromium 159 la voit et montre son image.
- **Avec Secure Boot et la clé locale**, Fedora 45 GNOME et 44 KDE, 31/12/2026 : même résultat, module signé par cette clé. Le noyau 7.3.11, arrivé par une mise à jour hors ligne, a aussi son module signé dès le premier démarrage (Fedora 44 KDE). Clé retirée : le module est refusé (« Key was rejected by service »), `systemd-modules-load.service` est noté en échec, l'ordinateur démarre et OBS s'ouvre.
- **Nouveau noyau**, de 7.3.10 à 7.3.11, Secure Boot absent : par `dnf upgrade`, le module est compilé aussitôt ; par une mise à jour hors ligne, au premier démarrage, en 10 s, et la caméra est là quand la session s'ouvre.
- **Retirée pendant qu'une application s'en sert**, elle y reste jusqu'au redémarrage. Sinon elle part aussitôt, par `rmmod` : une fois son paquet parti, `modprobe -r` ne trouve plus le module (défaut corrigé le 31/12/2026).
- **Firefox 162 ne la voit pas** (« NotFoundError »), ni sans doute les autres applications qui passent par PipeWire. Constaté sur les deux mêmes machines. Avec `exclusive_caps=1`, elle ne se présente comme une caméra que lorsqu'OBS l'emploie ; WirePlumber 0.5.19 ne la regarde qu'une fois, à l'ouverture de la session, et ne crée alors aucune source. Le même défaut est [décrit ailleurs](https://github.com/jameskingtech/discord-obs-virtual-camera-fix) pour Discord [T].
  - Marche : démarrer la caméra dans OBS, puis `systemctl --user restart wireplumber`. Firefox la voit ensuite jusqu'à la fin de la session, même si OBS l'arrête et la redémarre. Créer la source avec `pw-cli create-node`, caméra démarrée, marche aussi : Firefox la propose.
  - Ne marche pas : un événement udev `change` ; une source créée avant que la caméra soit démarrée, que Firefox voit sans pouvoir l'ouvrir ; `exclusive_caps=0`, avec lequel ni Firefox ni Chromium ne l'ont ouverte (un seul essai, la caméra d'OBS n'y était peut-être pas démarrée). `keep_format` empêcherait OBS de la trouver (lu dans son code et dans celui du module).
  - Connu en amont, avec le même remède : [Mozilla](https://bugzilla.mozilla.org/show_bug.cgi?id=2007675), doublon du [nº 1946916](https://bugzilla.mozilla.org/show_bug.cgi?id=1946916), et [Red Hat](https://bugzilla.redhat.com/show_bug.cgi?id=2412269), fermé sans correction avec la version de Fedora concernée (lus le 31/12/2026).
  - Pixodrome montre cette commande à la fin de l'installation (`afterwards`), avec ce qu'elle fait. Il ne la lance pas lui-même : la caméra doit déjà être démarrée dans OBS, et le son peut se couper un instant [D].

**Avec un noyau CachyOS par défaut** (décision de la spec nº 214 ; réglages et désinstallation essayés en conteneur, Fedora 44, variante LTO, cas `cachyos_local_key`, puis en machine virtuelle avec Secure Boot, Fedora 45 GNOME et 44 KDE, noyau LTO 7.4.0-5, 31/12/2026)

- Rien n'est compilé ni installé : `system/pixodrome-camera` écrit seulement `/etc/modules-load.d/pixodrome-camera.conf` et `/etc/modprobe.d/pixodrome-camera.conf`, avec les mêmes réglages que Terra.
- Ce noyau accepte le module qui vient avec lui, signé par sa clé de compilation (« Build time autogenerated kernel key »), que ni le firmware ni `shim` n'ont : chargé au démarrage, image vue dans Chromium.
- Si les paquets de Terra sont là, `akmods` compile aussi un module pour ce noyau, au premier démarrage. C'est celui du noyau qui sert (`modinfo -n`). La désinstallation retire l'autre.
- Ces deux fichiers partent quand le module de Terra arrive. L'inverse n'est pas vrai : les paquets de Terra restent si le noyau de Fedora est revenu puis reparti, et leurs réglages servent aux deux noyaux.
- Un changement de noyau par défaut, dans un sens ou dans l'autre, peut donc laisser la caméra sans module ou sans réglages : l'état est `parts-missing`, et le passage suivant la rend, sans que l'utilisateur la redemande.
- **Limite** : un noyau CachyOS hors du catalogue, que l'utilisateur a installé, signé lui-même et mis par défaut. Avec Secure Boot actif et sans clé locale, le plan refuse la caméra, alors que le module de ce noyau marcherait : le moteur ne connaît que le choix du noyau par défaut fait par Pixodrome (`starts_cachyos`, `crates/engine/src/software_module.rs`).

**Webcams et cartes d'acquisition** : [D] un appareil USB standard (UVC) ne demande rien. [P] Les cartes Blackmagic et certaines Elgato demandent un pilote à part.

**Données et désinstallation**

- `flatpak uninstall com.obsproject.Studio` retire OBS et **tous** ses greffons : ceux que l'utilisateur a ajoutés, d'un autre dépôt, ou épinglés. Les runtimes et les autres Flatpaks restent. Il affiche « Failed to uninstall … not installed » pour des greffons déjà retirés, avec le code 0. Si OBS n'est pas là : code 1. Réinstaller OBS ne ramène aucun greffon (vérifié en conteneur, Fedora 44 et 45, 31/12/2026 ; greffon épinglé : Fedora 45).
- [P] `flatpak uninstall` garde `~/.var/app/com.obsproject.Studio` (scènes, réglages) ; `--delete-data` l'efface : ne pas l'employer. Les enregistrements vont dans le dossier personnel par défaut.
- [D] Les réglages d'un OBS en paquet, dans `~/.config/obs-studio`, ne sont pas repris par le Flatpak. Ceux du Flatpak de Fedora le sont, car il a le même identifiant, donc le même dossier : scènes, sources et profil d'OBS 32.2.2 retrouvés par la 33.1.0 de Flathub (machine virtuelle, Fedora 44 GNOME et 45 KDE, 31/12/2026).
- Désinstallé puis réinstallé par Pixodrome, OBS retrouve ses scènes et ses sources (machine virtuelle, Fedora 45 GNOME et 44 KDE, 31/12/2026).

**Remplacer l'OBS de Fedora** (vérifié en conteneur, Fedora 44, 31/12/2026, sans ouvrir OBS)

- Flatpak refuse d'installer celui de Flathub par-dessus celui de Fedora : `flatpak install --reinstall flathub com.obsproject.Studio` le remplace en une fois. Dépôt injoignable : l'ancien reste, avec ses greffons. **Ne jamais désinstaller d'abord.**
- `--reinstall` peut échouer en rendant 0 (« Update is older than current version », vu avec DroidCam) : relire l'origine.
- Un greffon de Fedora reste après ce remplacement, et empêche celui de Flathub de venir. Le retirer, puis installer l'autre, marche.
- OBS ouvert (`pgrep -x obs`) : les commandes refusent avant tout changement, et disent de le quitter. Vu avec le vrai OBS de Fedora, en machine virtuelle, Fedora 44 GNOME et 45 KDE, 31/12/2026.
- **Celui d'un seul utilisateur** (`flatpak install --user`) : root ne le voit pas. Il est dans `~/.local/share/flatpak`. **Limite** : déplacé par `XDG_DATA_HOME` ou `FLATPAK_USER_DIR`, il n'est pas reconnu, car l'assistant root ne reçoit aucune variable de la session et doit répondre comme l'interface. Pixodrome le signale, le compte comme installé et n'y touche pas : en installer un second pour tous donnerait deux OBS avec les mêmes réglages.
- En paquet : `obs-studio`, `obs-studio-libs`, `obs-studio-devel` et leurs neuf greffons partent ensemble. Sept viennent de Fedora ; `obs-studio-plugin-x264` vient de RPM Fusion *free*, et `obs-studio-plugin-distroav` de *nonfree*. Terra n'en a aucun (`dnf repoquery --whatrequires`, Fedora 44 et 45, 31/12/2026). La bibliothèque de capture reste. `rpm -e --test` dit avant tout changement si un autre paquet en a besoin.

**Désinstaller l'OBS de Fedora** (décision du 31/12/2026, `docs/feuille-de-route.md`)

- `pixodrome-cli uninstall obs-studio` le retire comme celui de Flathub, en paquet ou en Flatpak, avec ses greffons, la caméra virtuelle et la bibliothèque de capture. S'ils sont là tous les deux, ils partent ensemble.
- Rien ne part si l'origine du Flatpak est illisible, ou si un autre paquet a besoin des siens.
- Les réglages restent : dans `~/.config/obs-studio` pour le paquet, dans `~/.var/app/com.obsproject.Studio` pour le Flatpak.

## Ce que font les outils d'AppImage

| | Fichier | Sans information de mise à jour | Retrait |
|---|---|---|---|
| [Gear Lever](https://github.com/mijorus/gearlever), développement suspendu d'après son README | `~/AppImages` | source réglée à la main | fichier à la corbeille, menu et icône supprimés |
| [AppImageLauncher](https://github.com/TheAssassin/AppImageLauncher) | `~/Applications` | aucune mise à jour | fichier et menu supprimés |
| [AM](https://github.com/ivan-hc/AM) | `/opt/NOM`, ou un dossier choisi | un script par logiciel, qui compare les versions | script `remove` créé à l'installation |

Aucun n'efface les données du logiciel dans le dossier personnel [D].

## À vérifier par un essai

Seulement pour des fonctions futures. Ce qui manque à celles qui existent est dans [`reste-a-verifier.md`](reste-a-verifier.md).

- [ ] Convertisseur : ce qui manque est dans [`recherche-convertisseur.md`](recherche-convertisseur.md#à-vérifier-avant-ou-pendant-la-spec).
- [ ] OBS : la caméra virtuelle avec le module d'Universal Blue, puis avec celui d'un noyau CachyOS.
- [ ] Module d'Universal Blue sans verrou du noyau : que fait DNF de ce paquet quand il retire l'ancien noyau ?
- [ ] EAC v2 accepte-t-il un démarrage avec `v4l2loopback` signé par Universal Blue ?
