# Recherche : le convertisseur pour DaVinci Resolve

Ce que le convertisseur doit lire et produire, comment il pilote `ffmpeg`, et ce qui reste à vérifier. À lire avant sa spec et avant d'écrire son moteur. Ce que le mainteneur a décidé est dans la [feuille de route](../docs/feuille-de-route.md#5-infrastructure-des-logiciels), étape 5 ; ce que Resolve lit, dans [`recherche-logiciels.md`](recherche-logiciels.md#davinci-resolve).

Mesures du 31/12/2026, en conteneur, Fedora 44, `ffmpeg` 8.1.4 de RPM Fusion, un PC AMD. [P] : source primaire. [T] : rapporté par un tiers. [D] : déduction. **[M] : de mémoire, à vérifier.**

## Formats proposés

Listes validées par le mainteneur le 31/12/2026. `ffmpeg` a produit chacun de ces formats, et Resolve 21.0.4 a lu l'image et le son de chaque codec du premier tableau.

**Avant le montage**, vers ce que Resolve lit

| Format | Pour quoi |
|---|---|
| **DNxHR HQ + PCM, `.mov`** | au départ ; HQX si la vidéo est en 10 bits |
| DNxHR SQ + PCM, `.mov` | plus léger |
| ProRes 422 HQ + PCM, `.mov` | échanger avec un Mac |
| ProRes 4444 + PCM, `.mov` | garder la transparence |
| CineForm + PCM, `.mov` | autre format de montage |
| FFV1 + PCM, `.mkv` | aucune perte, fichiers énormes |
| APV + PCM, `.mov` | format de montage le plus récent |
| AV1 + PCM, `.mkv` | peu de place, montage moins fluide [D] |

Laissés de côté : MPEG-2, MPEG-4 et VP9, lus mais sans avantage.

**Après le montage, par usage** : plusieurs à la fois

| Usage | Format | Limite |
|---|---|---|
| **Partager partout**, au départ | H.264 + AAC, `.mp4` | |
| YouTube | H.264 High + AAC-LC 48 kHz, `.mp4`, index au début du fichier (`faststart`), qualité élevée | [P] [réglages conseillés](https://support.google.com/youtube/answer/1722171) |
| TikTok, Instagram | H.264 + AAC, `.mp4` ; 1080 × 1920 si le montage est vertical | [T] seulement |
| WhatsApp | H.264 + AAC, 720p | [P] [64 Mo](https://faq.whatsapp.com/823886715479103/), page sans date |
| Discord | H.264 + AAC | [T] [20 Mo](https://www.dexerto.com/entertainment/discord-raises-free-upload-limit-to-20mb-after-lowering-it-two-years-ago-3398251/) sans abonnement, depuis le 14/08/2026 |
| Clé USB pour la télé | H.264, ou H.265 si la vidéo est en 4K | |
| Site web | VP9 + Opus, `.webm` | |
| Garder une copie | H.265 10 bits, haute qualité | |

**Après le montage, par appareils**, dans « Autres formats »

| Format | Appareils visés [M] |
|---|---|
| MPEG-2 + MP2, `.mpg` | époque du DVD |
| Xvid + MP3, `.avi` | lecteurs « DivX », années 2000 |
| H.264 *baseline* 720p + AAC, `.mp4` | premiers smartphones, vers 2010 |
| **H.264 + AAC, `.mp4`**, au départ | presque tout |
| H.265 + AAC, `.mp4` | TV 4K et téléphones, depuis 2016 environ |
| H.265 10 bits + AAC, `.mp4` | appareils récents, couleurs plus fines |
| VP9 + Opus, `.webm` | web et Android |
| AV1 10 bits + AAC, `.mp4` | matériel depuis 2020 environ |
| H.266 + AAC, `.mp4` | le plus récent, encore très peu lu |

## Tailles et durées

- 1080p à 30 images par seconde : DNxHR LB 339 Mo par minute, SQ 1 091, HQ 1 651. En 4K, environ quatre fois plus [D].
- **La taille d'un DNxHR se calcule** : chaque image a la même, qui ne dépend que de la définition. HQ et HQX : 28 672 octets pour 255 blocs de 16 × 16 pixels, SQ : 18 944, LB : 5 888, arrondis à 4 096 octets près, 8 192 au moins (`dnxhddata.c` de FFmpeg). Annoncé et obtenu, avec un son PCM en 16 bits : 110 Mo pour 4 s en 1080p, 219 Mo pour 2 s en 4K (9.0.3, Fedora 45, 01/01/2027).
- L'essai de nuit refuse plus de 3 % d'écart entre la taille annoncée et la taille réelle. Obtenu en DNxHR HQ : 2 %, dû à l'arrondi de l'affichage, 25 Mo pour 24,5 (Fedora 44 et 45, 01/01/2027).
- Sur un processeur puissant, 10 s de vidéo 1080p : H.264 4,5 s, H.265 10,7 s, AV1 3,6 s. H.266 : 12,3 s pour 3 s de vidéo.

## Piloter `ffmpeg`

- Le `ffmpeg` de Fedora (`ffmpeg-free`) n'a pas de décodeur H.265 : il faut celui de RPM Fusion, que le catalogue installe.
- **Le pilotage est écrit par nous** (décision du mainteneur, 31/12/2026) : `ffmpeg -nostats -progress pipe:1` donne l'avancement dans un format prévu pour les programmes, `ffprobe -of json` décrit une vidéo.
- **`ffmpeg` ne choisit jamais la carte graphique pour écrire** : sans rien préciser, un `.mp4` passe par `libx264`, donc par le processeur. Nommer seulement l'encodeur de la carte échoue, et laisse un fichier vide. Avec VA-API, il faut l'appareil, puis le transfert de l'image : `-vaapi_device /dev/dri/renderD128 … -vf format=nv12,hwupload -c:v h264_vaapi`. Le numéro de l'appareil change d'un PC à l'autre. Pour lire, `-hwaccel auto` cherche seul.
- **Savoir si un codec est lu** : `ffmpeg -codecs`, une ligne par codec, avec `D` s'il est lu et `E` s'il est écrit. Avec `ffmpeg-free`, le H.265 n'a pas de `D`, mais il a un `E` : seules les cartes graphiques l'écrivent, sans que `ffmpeg` dise si l'une est là (9.0.3, conteneur Fedora 45, 01/01/2027).
- **Installer celui de RPM Fusion** : `dnf install ffmpeg --allowerasing`, une fois son dépôt ajouté, remplace aussi `ffmpeg-free` (vérifié en conteneur, Fedora 44 et 45, avec et sans `ffmpeg-free`, 01/01/2027).
- **Un nom de fichier** se donne avec `file:` devant : sinon `-a.mp4` est pris pour une option et `a:b.mp4` pour une adresse.
- **Un enregistrement interrompu en `.mkv`**, comme ceux d'OBS Studio, n'a pas de durée, et celui d'un navigateur peut annoncer 1 000 images par seconde : `ffprobe -show_entries packet=pts_time` donne le moment de chaque image, sans les décoder (9.0.3, Fedora 45, 01/01/2027).
- **Une vidéo téléchargée à moitié ne fait pas échouer `ffmpeg`** : il convertit ce qu'il peut et rend 0. Seul l'avancement, plus court que la durée annoncée, le montre. Le convertisseur garde alors le fichier, mais prévient (9.0.3, Fedora 45, 01/01/2027).
- **`ffmpeg` bloqué continue d'écrire son avancement** : `out_time_us` ne change plus, mais `speed` baisse à chaque fois. Le convertisseur regarde donc si `out_time_us`, ou la taille ou la date du fichier produit, change encore ; rien pendant cinq minutes compte comme un échec (9.0.3, Fedora 45, 01/01/2027, avec une entrée qui s'arrête).
- **Ctrl+C, la fermeture du terminal et un `ffmpeg` suspendu** laissent les fichiers finis, et rien du fichier en cours (essayés avec le vrai `ffmpeg` 9.0.3 dans un pseudo-terminal, Fedora 45, 01/01/2027).
- **La cause d'un échec** est la première ligne qui ne parle pas de l'original ; les suivantes n'en sont que les conséquences.
- **DNxHR refuse moins de 256 × 120 pixels**, une fois l'image tournée. Le convertisseur le dit avant la question (essayé autour de cette limite avec le vrai `ffmpeg` 9.0.3, Fedora 45, 01/01/2027).
- **Copier une image est environ 25 fois plus rapide que la convertir en DNxHR** : 0,1 s au lieu de 2,5 s pour une minute en 1080p, sur un processeur puissant. L'avancement de plusieurs vidéos en tient compte (9.0.3, Fedora 45, 01/01/2027).
- **Ce que la carte AMD sait écrire dépend de Mesa** : celui de Fedora n'écrit que l'AV1 ; celui de Terra, que le catalogue installe (`amd-codecs`), écrit aussi H.264 et H.265.
- Réglages prévus : NVENC pour NVIDIA, VA-API pour AMD et Intel. Seul AMD a été essayé. La carte n'est proposée qu'après avoir vraiment écrit une seconde de vidéo.

### Garder l'image et le son intacts

Mesuré le 01/01/2027, `ffmpeg` 9.0.3, Fedora 45, sur de courtes vidéos fabriquées ; relu comme un logiciel de montage : la n-ième image à n ÷ images par seconde, sans tenir compte de ce que le fichier dit d'autre.

- **Images irrégulières** : sans option, un `.mov` les garde irrégulières. Sur une minute, l'image et le son s'écartaient jusqu'à 4,8 s. Avec `-fps_mode cfr -r`, et `aresample=async=1:first_pts=0` pour le son : 0,07 s au plus, du début à la fin. Un son ou une image qui commence plus tard garde son retard.
- **Savoir si elles le sont** : en `.mp4` et `.mov`, `r_frame_rate` et `avg_frame_rate` diffèrent. En `.mkv` et `.webm`, ils peuvent être égaux à tort : le convertisseur regarde le moment de chaque image de la première minute.
- **Tourner l'image** : `ffmpeg` le fait seul quand il convertit, pas quand il copie. Vérifié pour 90, 180 et 270 degrés.
- **HDR** : en DNxHR HQX, PQ, HLG et BT.2020 sont gardés, ainsi que les luminances de l'écran d'origine, sans option.
- **Les couleurs d'un téléphone ou d'une vieille vidéo** (BT.601) changent sans rien dire : un DNxHR annonce toujours BT.709, et un rouge `be2f20` devenait `ca3c1c`. `scale=out_color_matrix=bt709` les garde (`bc2d1e`).
- **Copier une image peut la mettre dans le désordre** : un `.mpg` ou un `.avi` ne dit pas quand montrer chaque image. `-fflags +genpts` suffit, sauf pour du MPEG-4 en `.avi`, qui peut contenir deux images en une : il est donc converti.
- **La seconde piste son des iPhone récents** (`apple_apac`) est connue de `ffmpeg`, mais pas décodée.

**Outils écartés**

| Outil | Pourquoi |
|---|---|
| [ffmpeg-sidecar](https://github.com/nathanbabcock/ffmpeg-sidecar) 2.7.1 | ne choisit pas la carte ; lit les messages écrits pour les humains ; 4 741 lignes pour en éviter environ 70 |
| [ff-encode](https://docs.rs/crate/ff-encode/0.14.4) | lie les bibliothèques de FFmpeg : notre paquet serait à refaire à chaque grande version |
| [hwcodec](https://docs.rs/crate/hwcodec/0.1.0) | AV1 et VP9 seulement |
| GStreamer 1.28.10 | ses encodeurs matériels ont le rang 0 : il prend le processeur |
| [HandBrake](https://handbrake.fr/docs/en/latest/technical/video-vcn.html) | demande `amf-amdgpu-pro`, pilote propriétaire, avec une carte AMD |

### Comment le paquet demande `ffmpeg`

`Recommends: ffmpeg`, par son nom : seul le paquet de RPM Fusion le porte ; celui de Fedora, `ffmpeg-free`, fournit `/usr/bin/ffmpeg` mais pas ce nom. Essayé en conteneur, Fedora 44 et 45, le 01/01/2027, avec de vraies installations ou `dnf install --assumeno` :

| Déjà là | `Recommends: ffmpeg` | `Requires:` ou `Recommends: /usr/bin/ffmpeg` |
|---|---|---|
| rien | le paquet seul ; la commande dit quoi installer | `ffmpeg-free` et plus de 300 paquets |
| le dépôt de RPM Fusion | son `ffmpeg` | son `ffmpeg` |
| `ffmpeg-free` et ce dépôt | rien ne change | rien ne change |
| le `ffmpeg` de RPM Fusion | rien ne change | rien ne change |

- **Un `ffmpeg` venu avec le convertisseur repart avec lui.** DNF le note « Weak Dependency », et `dnf install ffmpeg`, qui le trouve déjà là, n'y change rien. Installé avant, ou par `dnf swap`, il est noté « User » et reste. Pour le garder : `dnf mark user ffmpeg` ([`fedora.md`](fedora.md#retirer-un-paquet-sans-en-emporter-dautre)).
- **Installé ou retiré par Pixodrome, il n'emporte pas `ffmpeg`** : les codecs du catalogue passent avant lui, il vient sans ce qu'il recommande, et `packaging/pixodrome.actions` empêche DNF de retirer ce qui ne sert plus. Vrai aussi s'il était venu à la main avec `ffmpeg`. Essayé avec DaVinci Resolve : les deux installés, l'un retiré, puis les deux (`tests/containers/uninstall.sh --only-resolve`, dépôt local, Fedora 44 et 45, 01/01/2027).
- **Une mise à jour du convertisseur ne l'apporte pas** s'il manquait : ajouter le dépôt de RPM Fusion après coup ne suffit pas, il faut `dnf install ffmpeg` (essayé avec un paquet factice).

## À vérifier avant ou pendant la spec

- [ ] Les époques et appareils marqués [M], et les réglages de TikTok et d'Instagram sur une page officielle.
- [ ] Les limites de WhatsApp et de Discord, qui changent souvent : l'utilisateur peut les modifier.
- [ ] Écrire avec une carte NVIDIA (NVENC) et une carte Intel (VA-API).
- [ ] Une vraie vidéo de téléphone, irrégulière et tournée, dans Resolve : image droite, et son synchronisé jusqu'à la fin. Fait seulement avec `ffmpeg`, sur une vidéo fabriquée.
- [ ] Une vidéo HDR : ce que Resolve garde d'un DNxHR HQX.
- [ ] Dans Resolve, ce que le convertisseur suppose sans mesure : le PCM en 24 bits en `.mkv`, et un DNxHR copié d'un `.mkv`, dont la durée des images varie d'une milliseconde. Le VP9 en 10 bits n'a pas été essayé : il est converti.
