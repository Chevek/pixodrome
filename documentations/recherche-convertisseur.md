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

**Après le montage, par usage** : plusieurs à la fois. Réglages et preuves : [plus bas](#après-le-montage-par-usage).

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

## Après le montage, par usage

Pages consultées le 01/01/2027. [P-ext] : page officielle, lue seulement par l'extrait d'un moteur de recherche. La table du programme est `crates/converter-engine/src/uses.rs`.

| Usage | Ce qui est produit | Ce que disent les sources |
|---|---|---|
| **Partager partout**, au départ | H.264 et AAC, `.mp4`, 1080p et 60 images par seconde au plus, 20 Mb/s au plus | 1080p en 8 bits est lu par toutes les télés, tous les téléphones et tous les navigateurs étudiés [P] |
| YouTube | H.264 et AAC à 384 kb/s, taille d'origine, haute qualité, 2 images B, une image entière toutes les demi-secondes | [P] [réglages](https://support.google.com/youtube/answer/1722171?hl=en) ; 256 Go ou 12 h [P] [limites](https://support.google.com/youtube/answer/71673?hl=en) |
| TikTok et Instagram | comme « partager partout » | TikTok : H.264 en `.mp4` conseillé, 23 à 60 images par seconde [P] [programmes](https://developers.tiktok.com/doc/content-posting-api-media-requirements) (16/12/2026). Instagram : H.264 et AAC à 48 kHz, 1920 de large, 25 Mb/s et 60 images par seconde au plus, 9:16 conseillé [P] [programmes](https://developers.facebook.com/documentation/instagram-platform/instagram-graph-api/reference/ig-user/media.md) |
| WhatsApp | H.264 *Main* sans image B et AAC, `.mp4`, 720p au plus | 64 Mo, ou 100 Mo et 720p avec une connexion rapide [P] [vidéos longues](https://faq.whatsapp.com/823886715479103/?locale=en_US), sans date |
| Discord | comme « partager partout » | 20 Mio sans abonnement [P] [référence](https://docs.discord.com/developers/reference), 50 Mo avec Nitro Basic, 1 Go avec Nitro [P] [Nitro](https://discord.com/nitro) |
| Clé USB pour la télé | jusqu'en 1080p, comme « partager partout » ; au-delà, H.265 10 bits et AAC, 4K et 50 Mb/s au plus | H.264 et H.265 en `.mp4` avec AAC, H.265 10 bits sur les modèles 4K : [Samsung 2015](https://developer.samsung.com/smarttv/develop/specifications/media-specifications/2015-tv-video-specifications.html), [LG webOS 2.0](https://webostv.developer.lge.com/develop/specifications/video-audio-20), [Sony 2025](https://helpguide.sony.net/tv/musltn1/v1/en-003/contents/TP1001675652.html) [P] |
| Site web | VP9 et Opus, `.webm`, 1080p et 10 Mb/s au plus | lu par tous les navigateurs [P] [MDN](https://developer.mozilla.org/en-US/docs/Web/Media/Guides/Formats/Video_codecs), sur iPhone depuis iOS 17.4 [P] [WebKit](https://webkit.org/blog/15063/webkit-features-in-safari-17-4/) |
| Garder une copie | H.265 10 bits, haute qualité, et AAC à 320 kb/s, `.mp4`, taille et rythme d'origine, tous les sons | choix du mainteneur |

Choisi par déduction [D] :

- **WhatsApp sans images B** : sa page [pour les entreprises](https://developers.facebook.com/documentation/business-messaging/whatsapp/business-phone-numbers/media) [P] dit que les téléphones Android ne lisent pas H.264 *High* avec images B. Elle parle d'un envoi par un programme ; ce choix est lu dans les deux cas. À essayer sur un téléphone, car l'image est un peu moins bonne à taille égale.
- **WhatsApp se contredit** : 64 Mo « sur toutes les plateformes », puis 100 Mo. Garder 64.
- **Discord** : ni AAC ni H.264 ne sont exigés ; H.265 et AV1 dépendent de l'appareil de celui qui regarde. 20 Mio depuis août 2026. Beaucoup de pages disent encore 500 Mo pour Nitro, qui est à 1 Go depuis octobre 2026.
- **AAC à 192 kb/s pour Instagram**, qui n'écrit que 128 pour un envoi par un programme : son application accepte les vidéos des téléphones, dont le son en a souvent plus. « Partager partout », TikTok, Instagram et Discord n'ont ainsi besoin que d'un fichier. Aucune page de TikTok ne nomme AAC.
- **Le rythme d'un montage à 24 ou 25 images par seconde ne change pas**, même si l'aide d'Instagram en demande 30.
- **H.265 dès que l'image dépasse 1080p** pour la télé, et pas seulement en 4K : une télé qui affiche plus que du 1080p lit le H.265.
- **En stéréo, un seul son**, sauf pour une copie : la plupart des lecteurs et des services ne jouent que le premier.
- **Étiquette `hvc1`** pour le H.265, qu'attendent les appareils Apple [M].

Durées, non vérifiées par le convertisseur : TikTok 30 minutes et 10 Go sur son site [P-ext], ou 60 minutes et 30 Go [[P]](https://www.tiktok.com/creator-academy/article/power-of-tiktok-studio-web?lang=en) ; Instagram 20 minutes, 3 conseillées [[P]](https://help.instagram.com/225190788256708). Instagram demande aussi 720 pixels au moins [[P]](https://help.instagram.com/1038071743007909/).

### Perdre le HDR sans délaver l'image

H.264 et VP9 sont écrits en 8 bits : la vidéo perd le HDR, et l'image doit être convertie. La même image, en SDR et en HDR (PQ puis HLG), le blanc du papier à 203 cd/m² comme le veut la recommandation UIT-R BT.2408, a été convertie, puis comparée à celle en SDR (`ffmpeg` 9.0.3, Fedora 45, et 8.1.4, conteneur Fedora 44, mêmes nombres, 01/01/2027) :

| Conversion | Lumière moyenne | Couleur moyenne | Ressemblance |
|---|---|---|---|
| image d'origine, en SDR | 114,6 | 76,4 | 1 |
| aucune : les nombres sont copiés | 102 (PQ), 113 (HLG) | 18, 31 : image grise | 0,88, 0,92 |
| `scale=out_primaries=…:out_transfer=…` | 124, 126 | 62, 51 | 0,95 |
| `zscale` et `tonemap=hable`, souvent conseillé | 79 : image sombre | 45 | 0,92 |
| **`zscale` et `tonemap=mobius:param=0.6:peak=4.93`**, retenu | 111 | 67 | 0,97 |

- Jusqu'au blanc du papier, la lumière ne change presque pas ; de là à 1 000 cd/m², elle se resserre peu à peu.
- **Le décodeur DNxHR annonce BT.709 pour chaque image, même en HDR** ; seul le conteneur dit vrai. Les couleurs lues par `ffprobe` sont donc redonnées à `ffmpeg` avec `setparams`.
- Un fichier en H.265 10 bits garde PQ, HLG, BT.2020 et les luminances de l'écran d'origine.
- Une vidéo en BT.601, en RVB, en niveaux complets (0 à 255) ou aux couleurs d'un écran P3 garde ses couleurs : un rouge `be2f20` reste à 4 niveaux près (9.0.3, 01/01/2027).

## Tailles et durées

- 1080p à 30 images par seconde : DNxHR LB 339 Mo par minute, SQ 1 091, HQ 1 651. En 4K, environ quatre fois plus [D].
- **La taille d'un DNxHR se calcule** : chaque image a la même, qui ne dépend que de la définition. HQ et HQX : 28 672 octets pour 255 blocs de 16 × 16 pixels, SQ : 18 944, LB : 5 888, arrondis à 4 096 octets près, 8 192 au moins (`dnxhddata.c` de FFmpeg). Annoncé et obtenu, avec un son PCM en 16 bits : 110 Mo pour 4 s en 1080p, 219 Mo pour 2 s en 4K (9.0.3, Fedora 45, 01/01/2027).
- L'essai de nuit refuse plus de 3 % d'écart entre la taille annoncée et la taille réelle. Obtenu en DNxHR HQ : 2 %, dû à l'arrondi de l'affichage, 25 Mo pour 24,5 (Fedora 44 et 45, 01/01/2027).
- **Un fichier à qualité fixe (H.264, H.265, VP9) a une taille imprévisible** : elle dépend de ce que montre la vidéo. L'estimation est un nombre de bits par pixel, mesuré sur dix séquences filmées de [Xiph](https://media.xiph.org/video/derf/), calmes et agitées, et quatre fabriquées, en 720p, 1080p et 4K (9.0.3, Fedora 45, 01/01/2027) :

  | Encodeur et qualité | Bits par pixel, séquences filmées en 1080p | Estimation |
  |---|---|---|
  | `libx264 -crf 20` | 0,09 à 0,59 | 0,20 |
  | `libx264 -crf 18`, réglé pour YouTube | 0,20 à 0,79 | 0,33 |
  | `libx265 -crf 21` | 0,06 à 0,43 | 0,18 |
  | `libx265 -crf 18`, 10 bits | 0,11 à 0,63 | 0,30 |
  | `libvpx-vp9 -crf 31` | 0,05 à 0,53 | 0,14 |
  | `libvpx-vp9 -crf 24` | 0,10 à 0,95 | 0,35 |

  Avec le convertisseur, le fichier fait de 0,3 à 2,4 fois la taille annoncée pour une vidéo filmée, environ 1 % pour une image fixe, et jusqu'à 10 fois pour du bruit pur.
- **Un débit maximal** (`-maxrate`) borne ces fichiers, sauf celui de « garder une copie ». x264 et x265 le respectent ; VP9 le dépasse du double sur du bruit, mais pas sur une vidéo filmée.
- **Un disque qui se remplit en route** : `ffmpeg` dit « No space left on device » et rend 228. Le convertisseur dit que le disque est plein, et supprime le fichier commencé (essayé chaque nuit).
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

### Mémoire

`ffmpeg` garde des images entières pour chaque fil d'exécution (*thread*), et en lance autant que le processeur en a. Mémoire la plus haute et durée, pour 60 images en 4K, 32 fils, 9.0.3, Fedora 45, 01/01/2027 :

| Conversion | Sans limite | Limites retenues |
|---|---|---|
| lire du DNxHR | 0,9 Go, 0,5 s | 4 fils : 0,4 Go, 0,8 s |
| vers DNxHR HQ | plus de 6 Go, arrêtée | lire 4, écrire 4 : 1,8 Go, 2,6 s. 8 pour écrire : 2,1 s, mais 1 Go de plus |
| vers H.264 | 4,6 Go, 2,2 s | lire 4, écrire 16 au plus : 2,7 Go, 4,8 s |
| vers H.265 10 bits | 4,4 Go, 5,7 s | lire 4, `frame-threads=3` : 3,3 Go, 7,7 s |
| vers VP9, réduit en 1080p | 1,6 Go, 1,9 s | lire 4 : 1,0 Go |

Avec ces limites, 180 images en 4K HDR demandent 3,5 Go au plus, en H.264 comme en H.265 : un ordinateur de 8 Go y arrive. En 1080p, DNxHR passe de 2,3 à 0,5 Go. **Un encodeur ajouté se mesure aussi** (`/usr/bin/time -f '%M %e'`), dans une limite de mémoire (`systemd-run --user --scope -p MemoryMax=6G`) : sans elle, deux essais en 4K ont rempli 32 Go et fermé la session.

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

- [ ] Les époques et appareils marqués [M].
- [ ] Les limites de WhatsApp et de Discord ne sont pas encore respectées : la commande le dit. Elles changent souvent ; l'utilisateur pourra les modifier.
- [ ] Un fichier pour WhatsApp, envoyé depuis un téléphone Android ; un H.265 sur un iPhone ; une clé USB sur une vraie télé, en HDR aussi.
- [ ] Écrire avec une carte NVIDIA (NVENC) et une carte Intel (VA-API).
- [ ] Une vraie vidéo de téléphone, irrégulière et tournée, dans Resolve : image droite, et son synchronisé jusqu'à la fin. Fait seulement avec `ffmpeg`, sur une vidéo fabriquée.
- [ ] Une vidéo HDR : ce que Resolve garde d'un DNxHR HQX.
- [ ] Dans Resolve, ce que le convertisseur suppose sans mesure : le PCM en 24 bits en `.mkv`, et un DNxHR copié d'un `.mkv`, dont la durée des images varie d'une milliseconde. Le VP9 en 10 bits n'a pas été essayé : il est converti.
