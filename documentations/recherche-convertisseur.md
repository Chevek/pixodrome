# Recherche : le convertisseur pour DaVinci Resolve

Ce que le convertisseur lit et produit, comment il pilote `ffmpeg`, les mesures derrière ses réglages, et ce qui reste à vérifier. À lire avant de changer un format, un usage ou un réglage. Ce que le mainteneur a décidé est dans la [feuille de route](../docs/feuille-de-route.md#5-infrastructure-des-logiciels), étape 5 ; ce que Resolve lit, dans [`recherche-logiciels.md`](recherche-logiciels.md#davinci-resolve).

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
| CineForm + PCM, `.mov` | autre format de montage ; **largeur multiple de 16** : une vidéo de téléphone en 1080 × 1920 est refusée |
| FFV1 + PCM, `.mkv` | aucune perte, fichiers énormes |
| APV + PCM, `.mov` | format de montage le plus récent |
| AV1 + PCM, `.mkv` | peu de place, montage moins fluide [D] |

Laissés de côté : MPEG-2, MPEG-4 et VP9, lus mais sans avantage.

**Après le montage, par usage** : plusieurs à la fois. Réglages et preuves : [plus bas](#après-le-montage-par-usage).

**Après le montage, par appareils**, dans « Autres formats »

Pages consultées le 01/01/2027. « Lit » veut dire : le fabricant l'écrit. Samsung, LG et Sony préviennent tous qu'un fichier conforme peut échouer. La commande ne montre que ce qui est confirmé ici (`pixodrome-converter list`). La table du programme est `crates/converter-engine/src/other_formats.rs`.

| Format | Appareils visés | Ce que disent les sources |
|---|---|---|
| **H.264 + AAC, `.mp4`**, au départ, 1080p au plus | presque tout | toutes les pages lues [P] ; en 4K, LG ne garantit que 30 images par seconde |
| H.264 *baseline* 720p + AAC, `.mp4` | téléphones et petits appareils à partir de 2010 environ [D] | l'[iPhone 4](https://support.apple.com/en-us/112562) lit le 720p à 30 images par seconde, *Main* 3.1, AAC à 160 kb/s ; l'[iPhone 3GS](https://support.apple.com/en-us/112307), seulement 640 × 480 ; [Android](https://developer.android.com/media/platform/supported-formats), *baseline* dans toutes ses versions [P]. Un décodeur *Main* lit le *baseline* de `libx264` [D] |
| H.265 + AAC, `.mp4` | télés 4K depuis 2015 environ, iPhone depuis iOS 11, Android depuis 5.0 ; Windows demande une extension | [LG, janvier 2014](https://www.lg.com/global/newsroom/news/media-entertainment-solution/lg-to-unveil-spectacular-ultra-hd-tv-lineup-at-ces/), [Samsung 2015](https://developer.samsung.com/smarttv/develop/specifications/media-specifications/2015-tv-video-specifications.html), [Apple](https://support.apple.com/en-us/116944), Android, [Microsoft](https://support.microsoft.com/en-us/windows/codecs-in-media-player-d5c2cdcd-83a2-4805-abb0-c6888138e456) [P]. Absent des listes de la PS4 et de la PS5 [P] |
| H.265 10 bits + AAC, `.mp4` | télés 4K et iPhone récents ; pas garanti sur Android | Samsung, LG, Sony [P] ; iPhone depuis le 8, qui lit le HDR10 [D] ; Android ne l'oblige que pour les télés ([règles](https://source.android.com/docs/compatibility/17/android-17-cdd)) [P] |
| VP9 + Opus, `.webm` | navigateurs, Android, iPhone depuis iOS 17.4 ; **pas une télé** | WebKit, MDN, Android [P]. En `.webm`, Samsung et Sony n'indiquent que le son Vorbis, et LG n'indique pas ce conteneur [P] : l'image peut venir sans le son [D] |
| AV1 10 bits + AAC, `.mp4` | télés 4K Samsung et LG, et cartes graphiques, depuis 2020 environ ; iPhone depuis le 15 Pro | [Samsung 2020](https://developer.samsung.com/smarttv/develop/specifications/media-specifications/2020-tv-video-specifications.html), [LG webOS 5.0](https://webostv.developer.lge.com/develop/specifications/video-audio-50), [NVIDIA](https://www.nvidia.com/en-us/geforce/news/rtx-30-series-av1-decoding/), [Intel](https://www.intel.com/content/www/us/en/docs/onevpl/developer-reference-media-intel-hardware/1-1/details.html), [iPhone 15 Pro](https://support.apple.com/en-us/111829) [P] ; AMD RX 6000 [T]. Absent d'une gamme Sony de 2025 [P]. **Le 10 bits n'est écrit nulle part pour les télés ni les téléphones** |
| H.266 + AAC, `.mp4` | presque aucun appareil : pour essayer | quelques puces : [Intel Core Ultra 200V](https://cdrdv2-public.intel.com/829568/829568-004.pdf), [MediaTek](https://www.mediatek.com/products/smartphones/mediatek-dimensity-9600-pro) ; Android 17, [si le fabricant fournit le décodeur](https://source.android.com/docs/core/media/vvc) [P]. Absent de Samsung 2026, LG webOS 26, Sony et iPhone 18 Pro [P] |
| MPEG-2 + MP2, `.mpg`, 720 × 576 au plus | lecteurs DVD avec prise USB, la plupart des télés ; **ne fait pas un DVD** [D] | Samsung, LG, [Sony 2025](https://helpguide.sony.net/tv/musltn1/v1/en-003/contents/TP1001675652.html), [Philips DVP3260](https://www.documents.philips.com/assets/20231128/d3086f06d25c4e15b47cb0c800dad84e.pdf) [P] ; [notice d'un lecteur LG](https://www.manualslib.com/manual/687990/Lg-Dp691d.html?page=7) [T], qui ne cite pas le son MP2 : il n'est pas promis |
| Xvid + MP3, `.avi`, 720 × 576 au plus | lecteurs « DivX » des années 2000, télés Samsung et LG | [DivX](https://www.divx.com/25years/), premiers appareils vers 2004, et son [profil](http://download.divx.com/guides/DivX10UserGuide.pdf) ; Samsung et LG, sans GMC ni *quarter-pixel* [P]. Une gamme Sony de 2025 n'accepte pas ces `.avi` [P] |

Non étudiés, donc jamais nommés : Hisense, TCL, Panasonic, Xbox et Blu-ray.

Choisi par déduction [D] :

- **MPEG-2 et Xvid** : 30 images par seconde au plus, en MPEG-2 seulement les rythmes du cinéma et de la télévision, qu'exige ce format. Couleurs codées comme avant la HD (BT.601), car un vieil appareil ne lit pas ce que le fichier en dit. Débit visé, 6 et 3 Mb/s en 720 × 576 : un lecteur DVD en accepte 9,8.
- **Un écran de DVD ne tourne pas** : une vidéo de téléphone y est réduite en 324 × 576.
- **Le FFV1 garde les pixels de l'original**, sauf ceux que Resolve ne lit pas ([mesures](recherche-logiciels.md#davinci-resolve)).
- **Plusieurs fichiers de même contenu n'en font qu'un**, usages et formats mêlés : H.264 et « partager partout », par exemple.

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

### Tenir sous une limite

Discord et WhatsApp refusent un fichier trop gros. La limite et la durée donnent ce qui reste à chaque seconde d'image ; les réglages sont dans `crates/converter-engine/src/size_limit.rs`. Mesures : `ffmpeg` 9.0.3, Fedora 45, 01/01/2027.

Ressemblance à l'original, de 0 à 100 ([VMAF](https://github.com/Netflix/vmaf), modèle `vmaf_v0.6.1`), de 8 secondes en 1080p, une fois l'image agrandie à sa taille d'origine. Entre parenthèses, la définition que le convertisseur choisit ; après la barre, le résultat de la meilleure des six essayées (1080, 720, 540, 480, 360 et 240) :

| Vidéo | 180 kb/s | 300 | 500 | 800 | 1 300 | 2 200 |
|---|---|---|---|---|---|---|
| mire presque fixe | 75 (360) / 97 | 81 (480) / 97 | 85 (540) / 98 | 90 (720) / 98 | 90 (720) / 98 | 98 (1080) / 98 |
| dessin animé, calme | 64 (360) / 66 | 77 (480) / 77 | 85 (540) / 85 | 90 (720) / 90 | 92 (720) / 93 | 95 (1080) / 95 |
| mire qui bouge | 63 (360) / 63 | 71 (480) / 71 | 78 (540) / 80 | 83 (720) / 83 | 85 (720) / 86 | 91 (1080) / 91 |
| film, mains et machine | 43 (360) / 43 | 56 (540) / 60 | 66 (720) / 74 | 81 (720) / 84 | 88 (1080) / 91 | 97 (1080) / 97 |
| film, plan lent | 39 (360) / 39 | 52 (540) / 52 | 63 (720) / 65 | 74 (720) / 75 | 82 (1080) / 83 | 90 (1080) / 90 |
| dessin fin, glisse lentement, grain | 14 (360) / 14 | 24 (480) / 31 | 44 (540) / 44 | 47 (720) / 52 | 55 (720) / 62 | 79 (1080) / 79 |
| dessin animé, action | 20 (360) / 20 | 29 (480) / 31 | 41 (540) / 41 | 49 (720) / 52 | 62 (720) / 63 | 68 (1080) / 74 |
| dessin fin, zoom | 1 (360) / 1 | 2 (480) / 3 | 8 (540) / 14 | 12 (720) / 24 | 31 (720) / 32 | 12 (1080) / 40 |
| dessin fin, secoué, grain | 1 (360) / 4 | 2 (480) / 10 | 8 (540) / 17 | 12 (720) / 25 | 27 (720) / 34 | 28 (1080) / 48 |

Film : extraits de [Tears of Steel](https://mango.blender.org/) ; dessin animé : de [Big Buck Bunny](https://peach.blender.org/), à 60 images par seconde. Les autres sont fabriquées avec `ffmpeg`. Les deux dernières, des dessins très fins qui bougent sans cesse, ne ressemblent à aucun montage.

- **Un pixel a besoin d'environ 0,75 bit par seconde**, quel que soit le nombre d'images : en dessous, une image plus petite est meilleure, même agrandie. 1080p demande donc 1,6 Mb/s, 720p 0,7, 540p 0,4. Entre 0,7 et 0,8, la perte moyenne face au meilleur choix est la plus faible : 4 points. Une image presque fixe y perd le plus.
- **« Mauvais » : moins de 750 kb/s pour l'image**, quelle que soit sa forme, ou 1,1 bit par pixel pour une petite image (`GOOD`). C'est ce que le mainteneur a vu : [tableau](#ce-que-le-mainteneur-a-vu). Un seul film, en 2,4:1 : à revoir si une autre vidéo dit le contraire.
- Une vidéo en 1080p reste donc bonne jusqu'à 3 minutes environ pour Discord, et 9 pour WhatsApp.
- **Refusé** sous 0,4 bit par pixel en 240p, 41 kb/s : à sa plus basse qualité, x264 en écrit encore 25 à 38 pour une image agitée, et 63 pour la pire du tableau.
- **Le son** prend un huitième du total, entre 64 et 192 kb/s. Le conteneur ajoute 18 octets par image et 14 par morceau de son, soit 10 kb/s à 30 images par seconde.
- **x264 obéit au débit maximal** : aucun fichier n'a dépassé la limite, même du bruit pur ou des carrés au hasard. Refaire un fichier n'a donc été essayé qu'avec un faux `ffmpeg`.
- **Une vidéo calme reste petite** : la qualité demandée est celle de « partager partout », et la limite n'est qu'un plafond.
- **Une vidéo H.264 déjà sous la limite est copiée**, si la limite abîmerait son image. Dans un autre codec, elle garde sa définition tant que la limite laisse deux fois son débit.

Le convertisseur lui-même, sur 40 secondes sans son, avec une limite réduite en proportion, comme si la vidéo durait ce temps pour Discord :

| Vidéo | 1 min | 3 min | 5 min | 10 min |
|---|---|---|---|---|
| mire presque fixe | 98 | 90 | 85 | 75 |
| mire qui bouge | 92 | 82 | 77 | 66 |
| film, 40 s d'affilée | 95 | 86 | 78 | 63 |
| film, plan lent | 90 | 73 | 61 | 44 |
| dessin animé, 40 s d'affilée | 91 | 75 | 66 | 50 |
| dessin animé, action | 70 | 48 | 38 | 25 |

Chaque fichier faisait de 79 à 96 % de la limite, sauf la mire presque fixe, plus petite. Tous sont avertis à 5 et à 10 minutes.

#### Ce que le mainteneur a vu

Le 01/01/2027, des extraits de Tears of Steel en 1920 × 800, convertis par le programme. VMAF sur une image sur six, moyenne puis 5 % d'images les plus abîmées :

| Service, durée | Débit de l'image | VMAF | Avis |
|---|---|---|---|
| WhatsApp, 3 min | 2 167 kb/s | 98, 89 | bon |
| WhatsApp, 6 min | 1 204 kb/s | 92, 65 | bon |
| Discord, 3 min | 744 kb/s | 87, 53 | hésite |
| WhatsApp, 10 min | 715 kb/s | 80, 41 | mauvais |
| Discord, 6 min | 358 kb/s | 76, 42 | mauvais |
| Discord, 10 min | 185 kb/s | 55, 23 | mauvais |
| Discord, 10 min, lu deux fois | 190 kb/s | 54, 35 | bien plus beau qu'en une lecture |

- **Les pires moments comptent plus que la moyenne** : deux lectures ne la changent pas, et la différence se voit.
- **WhatsApp, 10 min, en deux lectures** donnerait 81 et 67 au lieu de 80 et 41 (`ffmpeg` seul, réglages proches, pas encore regardé).
- **Carte ou processeur, pour YouTube** : aucune différence vue, même quand tout bouge (carte AMD).

### Lire la vidéo deux fois

`--read-twice`, au choix de l'utilisateur (décision du mainteneur, 01/01/2027). La première lecture (`-pass 1`) repère les moments difficiles, la seconde (`-pass 2`) leur donne plus de place. Seulement pour un fichier que sa limite abîme. Réglages : `crates/converter-engine/src/readings.rs`.

Ressemblance VMAF moyenne, puis celle des 5 % d'images les plus abîmées, sur 60 secondes (`ffmpeg` 9.0.3, Fedora 45, 01/01/2027). Le film est en 2,4:1, donc moins haut que la définition indiquée :

| Vidéo | Débit, définition | Une lecture | Deux lectures |
|---|---|---|---|
| film, action | 300 kb/s, 480p | 60, 29 | 60, **48** |
| film, action | 450 kb/s, 540p | 71, 41 | 72, **62** |
| film, action | 800 kb/s, 720p | 80, 58 | 82, **74** |
| film, dialogue | 450 kb/s, 540p | 76, 66 | 78, **73** |
| dessin animé | 300 kb/s, 480p | 54, 12 | 52, **32** |
| dessin animé | 450 kb/s, 540p | 64, 22 | 64, **45** |
| dessin animé | 800 kb/s, 720p | 75, 32 | 77, **65** |
| 40 s calmes, puis 20 s agitées | 450 kb/s, 540p | 80, 67 | 82, **73** |
| mire presque fixe | 450 kb/s, 540p | 85, 85 | 86, 86 |

- **La moyenne ne change guère ; les pires moments gagnent de 6 à 33 points**, sauf dans une vidéo sans moment difficile, comme la mire. Le seuil « mauvais » ne dépend pas de `--read-twice` : lu deux fois, un fichier annoncé mauvais peut être meilleur que prévu.
- **Durée** : la première lecture prend de 0,6 à 1 fois le temps de la seconde, car elle décode les mêmes images ; l'avancement la compte pour 0,8. Pour une minute de DNxHR en 1920 × 800, réduite en 480p : 4,3 s au lieu de 2,7.
- **Ce que la première lecture écrit** prend 2,5 à 8 Mo par minute, soit jusqu'à 0,0051 octet par pixel de chaque image (0,006 compté) : trop pour `/tmp`, qui est en mémoire. C'est donc dans un dossier provisoire à côté du nouveau fichier, compté dans la place demandée et toujours supprimé.
- **Le nombre de fils ne change pas le résultat** : avec 1, 4, 8 ou 16, la moyenne varie de 0,5 point au plus, et la taille de 0,5 %. La plus grande différence est celle des pires moments du dessin animé, de 45 à 49.
- **`-qmin 16`** : sans lui, une vidéo calme remplirait la limite pour rien (487 kb/s au lieu de 155, même image).
- **La taille obtenue** dépasse le débit demandé de 2,2 % au plus sur une minute. `size_limit.rs` garde 1 % et deux secondes de débit, soit 4 % à cette durée. Dix minutes pour Discord : 19,5 Mo (conteneur Fedora 44).
- **Refaire un fichier trop gros** : la première lecture ressert, même pour une image plus petite. `x264` l'accepte ; sur une minute de dessin animé, réduite de 540p à 416p puis à 300p, la moyenne gagne 0,6 à 1 point et les pires moments perdent 0,6 à 2,6 points par rapport à une première lecture refaite. Le convertisseur lui-même n'a refait un fichier qu'avec un faux `ffmpeg`.
- **Un autre nombre de fils à la seconde lecture** ne gêne pas : 16 puis 3 donnent la même taille et la même moyenne que 16 puis 16.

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
- **Avant le montage, la taille d'un format choisi n'est qu'un ordre de grandeur**, sauf DNxHR, et la commande le dit. Bits par pixel en 1080p, avec les réglages du convertisseur : cinq séquences filmées de [Xiph](https://media.xiph.org/video/derf/) (`crowd_run`, `park_joy`, `rush_hour`, `sunflower`, `tractor`, 24 images chacune, 9.0.3, Fedora 45, 01/01/2027).

  | Format | Mesuré, du plus calme au plus agité | Estimation |
  |---|---|---|
  | ProRes 422 HQ | 3,7 à 3,8 | 3,7 |
  | ProRes 4444 | 5,6, sans transparence | 6,5 |
  | CineForm | 5,0 à 10,5 | 6 |
  | FFV1, original en 8 bits | 3,6 à 6,7 | 5,4, soit 45 % des pixels sans compression |
  | APV `-qp 22` | 2,6 à 6,6 | 3,5 |
  | AV1 `-preset 8 -crf 18` | 0,1 à 1,2 | 0,24 |

- **Après le montage, les encodeurs ajoutés** ont été réglés pour ressembler autant à l'original que `libx264 -crf 20` (VMAF 97,1 sur huit extraits de « Tears of Steel », 9.0.3, Fedora 45, 01/01/2027) : AV1 `-preset 8 -crf 26`, 0,15 bit par pixel ; H.266 `-preset faster -qp 25`, 0,13. MPEG-2 et Xvid visent un débit, donc leur taille est mieux connue.
- **H.266 est le seul « très lent »** : avec 4 cœurs d'un processeur puissant de 2024, 3 s de vidéo 1080p demandent 10,4 s, contre 1,7 s en H.264. Un processeur modeste demande plusieurs fois plus [D].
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
- **Avec H.266, `ffmpeg` perd des images sans rien dire** : `libvvenc` rend parfois ses dernières images trop tard, et `ffmpeg` finit avec le code 0 et un fichier sans fin, ou sans aucune image (9.0.3, Fedora 45, 01/01/2027, deux extraits de 48 images sur huit). `-vvenc-params maxparallelframes=0` l'évite, pour environ 25 % de temps en plus. L'essai de nuit compte les images de chaque fichier.
- **La transparence d'un `.webm`** n'est pas dans ses pixels, mais dans l'étiquette `alpha_mode`, et le décodeur habituel de `ffmpeg` l'ignore : il faut `-c:v libvpx-vp9` avant `-i` (9.0.3, Fedora 45, 01/01/2027).

### Carte graphique

NVENC pour NVIDIA, VA-API pour AMD et Intel. Seul AMD a été essayé : ce qui suit vient d'un PC AMD à deux puces, une carte et celle du processeur, avec `ffmpeg` 9.0.3 dans des conteneurs Fedora 45, et les Mesa 26.3.3 de Terra et de Fedora, le 01/01/2027.

**Le pilote est interrogé avant chaque conversion** (décision du mainteneur, 01/01/2027)

- `ffmpeg` ouvre l'encodeur de la carte pour une seule image unie, à la taille, au nombre de bits et avec les réglages du fichier à produire. S'il refuse, le processeur convertit, et la commande le dit avant la question. Une réponse prend 0,13 à 0,18 s, et environ 0,065 s de plus en AV1, où l'image est écrite en mémoire et sa taille relue : voir le second bug ci-dessous. Rien n'est gardé entre deux lancements : le pilote a pu changer.
- **Les pilotes savent dire ce qu'ils prennent en charge.** VA-API : `vaQueryConfigProfiles`, `vaQueryConfigEntrypoints` et `vaGetConfigAttributes` [[P]](https://intel.github.io/libva/group__api__core.html). NVENC : `NvEncGetEncodeGUIDs` et `NvEncGetEncodeCaps` [[P]](https://docs.nvidia.com/video-technologies/video-codec-sdk/13.0/nvenc-video-encoder-api-prog-guide/index.html). `ffmpeg` pose ces questions quand il ouvre l'encodeur (`libavcodec/vaapi_encode.c` ; `nvenc_check_capabilities` dans `nvenc.c`) : l'ouvrir suffit, sans parler nous-mêmes à chaque pilote.
- La réponse contient la plus grande image (`VAConfigAttribMaxPictureWidth` et `Height`, `NV_ENC_CAPS_WIDTH_MAX`) : d'où la question à la vraie taille. Trop grande : « Hardware does not support encoding at size… ». H.264 en 10 bits : « No usable encoding profile found ».
- **Une seconde de vidéo, relue et comparée**, était prévue jusqu'au 01/01/2027. Écartée : le pilote sait répondre, et comparer l'image ne servait qu'à repérer un bug. Aucune page lue ne promet pourtant que l'image sera juste, et les deux bugs ci-dessous, que le pilote ne dit pas, ont été trouvés en comparant. Ils sont contournés, sans comparer d'image ; `tests/containers/converter-card.sh`, à la main, compare chaque image.

**Deux bugs que rien ne signale**, avec la carte AMD

| Bug | Ce qu'on voit | Ce que fait le convertisseur |
|---|---|---|
| `ffmpeg` écrit l'en-tête du fichier avant que le pilote n'écrive le sien dans les images, et ils diffèrent (`init_qp_minus26`, `diff_cu_qp_delta_depth`). Avec l'étiquette `hvc1`, seul celui du fichier reste | un H.265 illisible, ressemblance de 0,0001 au lieu de 0,998, et `ffmpeg` rend 0. En H.264, seulement avec un lecteur qui ne lit que l'en-tête du fichier : 0,81 | `-bsf:v extract_extradata`, pour toutes les cartes VA-API : le fichier prend l'en-tête du pilote |
| En AV1, une carte AMD de la génération VCN 4 (RX 7000) n'écrit que des blocs entiers de 64 × 16 pixels | des bandes noires : 1920 × 1080 devient 1920 × 1082, et 720 × 1280 devient 768 × 1280, alors que le fichier annonce la bonne taille. Juste pour 1280 × 720, 2560 × 1440 et 3840 × 2160 ; la règle explique les 21 tailles essayées | la question au pilote écrit son image en AV1 sans conteneur (`-f obu`), dans une mémoire sans nom, et `ffprobe` en lit la taille. Si ce n'est pas celle demandée, le processeur convertit. Aucune marque ni génération n'est nommée : une carte sans ce défaut sert à toutes les tailles |

Connus ailleurs, et non une mauvaise utilisation de notre part (mesures du 01/01/2027, une seule carte AMD) :

- **En-tête du H.265** : signalé avec Mesa sur plusieurs cartes et processeurs AMD, avec le même remède ([ffswak](https://github.com/coppit/ffswak/pull/10), [denpa](https://github.com/danything/denpa/issues/3377)) [T]. Ici, `hevc_vulkan` n'a pas ce défaut : ressemblance de 0,983, comme VA-API avec `extract_extradata`, et 0,003 sans lui.
- **Bandes noires de l'AV1** : « This is a limitation in AMD hardware », dit un collaborateur d'AMD le 24/01/2025, et le 01/03/2025 : « RX 9xxx alignment requirements for AV1 are 8x2 », donc le 1080p y est juste ([AMF nº 423](https://github.com/GPUOpen-LibrariesAndSDKs/AMF/issues/423)) [P], non essayé.
  - Aucun mode d'alignement d'AMD ne l'évite sur VCN 4. `64X16_1080P_CODED_1082` porte ce nombre dans son nom, et `NO_RESTRICTIONS` accepte toutes les tailles, mais ajoute du noir ([API](https://github.com/GPUOpen-LibrariesAndSDKs/AMF/blob/master/amf/doc/AMF_Video_Encode_AV1_API.md)) [P].
  - Les 1080 premières lignes sont justes (ressemblance de 0,982), les deux autres noires. `av1_vulkan` en écrit 1088.
  - **Recadrer dans le fichier ne suffit pas** : l'AV1 n'a pas de recadrage à lui. Celui du `.mp4` (`clap`) existe, mais AMD dit que peu de lecteurs s'en servent, et Edge 158 l'ignore ([JStream nº 2058](https://github.com/jeffmhopkins/JStream/issues/2058)) [T].

**Quelle carte** : celle qui a sa propre mémoire avant celle d'un processeur ; entre elles, NVIDIA, AMD, puis Intel [D], puis la plus grande mémoire. Si son pilote refuse, la suivante. Une carte est reconnue par sa place (`0000:03:00.0`), car `renderD128` et `renderD129` peuvent s'échanger. Pour NVIDIA, `CUDA_DEVICE_ORDER=FASTEST_FIRST` : `ffmpeg` prend alors la plus rapide qui connaît le format.

| Mesa | Carte | Puce du processeur |
|---|---|---|
| de Terra | H.264, H.265 en 8 et 10 bits, AV1 | H.264, H.265 en 8 et 10 bits |
| de Fedora | AV1 | rien |

**Réglages** (`setting` et `of_card`, dans `crates/converter-engine/src/encoder.rs`)

- `-rc_mode VBR -b:v MAX -maxrate MAX -qmin N` : vise le débit maximal, mais jamais une meilleure qualité que `N`. Une vidéo calme reste donc petite, et la limite d'une télé ou d'un service tient. La qualité constante (`CQP`) ignore `-maxrate`, et `QVBR` ou `CBR` donnent une moins bonne image à taille égale. Sans maximum, pour une copie : `CQP`.
- `-compression_level 5`, avec AMD seulement : c'est un code propre à Mesa, ici « qualité ». Les valeurs qui ajoutent une analyse ou une quantification variable (13, 21, 29) font moins bien.
- Le débit tient en pratique : dix minutes sous 20 Mo et sous 64 Mo, et une minute de bruit sous 5 Mo.

Ressemblance à l'original (VMAF, de 0 à 100, puis bits par pixel), en 1080p, avec le débit maximal de chaque usage. Extraits d'une seconde et demie : quatre ordinaires (`rush_hour`, `sunflower`, `tractor`, « Big Buck Bunny »), en moyenne, et `crowd_run`, où tout bouge.

| Format | Processeur | Carte | `crowd_run` : processeur, carte |
|---|---|---|---|
| H.264 | 97,9 ; 0,149 (`-crf 20`) | 97,5 ; 0,184 (`-qmin 20`) | 94,4 ; 82,7 |
| H.264 pour YouTube | 98,6 ; 0,229 (`-crf 18`) | 98,1 ; 0,274 (`-qmin 18`) | 97,5 ; 89,6 |
| H.265 | 97,4 ; 0,111 (`-crf 21`) | 97,7 ; 0,120 (`-qmin 24`) | 82,5 ; 76,6 |
| H.265 10 bits, copie | 98,5 ; 0,194 (`-crf 18`) | 98,5 ; 0,229 (`-global_quality 22`) | 99,1 ; 99,9 |
| AV1 | 97,5 ; 0,098 (`-crf 26`) | 97,7 ; 0,106 (`-qmin 69`) | 74,1 ; 75,8 |

- **Aussi belle, pour 10 à 25 % de place en plus.** Quand le débit maximal la freine, la carte est nettement moins bonne en H.264 et en H.265 : d'où le processeur pour Discord, WhatsApp et une copie.
- **Durée** : une minute de DNxHR en 1080p, à 30 images par seconde. L'intérêt est surtout pour le H.265, pour un processeur ordinaire, et pour garder l'ordinateur libre.

  | | Carte | Processeur à 32 fils | Travail demandé au processeur, avec la carte et sans elle |
  |---|---|---|---|
  | H.264 | 8,7 s ; 8,8 s avec 4 fils | 8,5 s ; 19,6 s avec 4 fils | 18 s ; 93 s |
  | H.265 | 3,9 s | 16,7 s | 18 s ; 215 s |
  | H.265 10 bits | 3,9 s | 20,6 s | 25 s ; 277 s |
- La taille annoncée compte ce supplément : bits par pixel du processeur, augmentés de ce que la carte ajoute sur ces extraits.
- **HDR** : en H.265 10 bits et en AV1, PQ, BT.2020 et les luminances de l'écran d'origine sont gardés.
- **Mémoire de l'ordinateur** : 0,16 Go en 1080p et 0,3 Go en 4K, pour les deux puces et tous les formats, lecture comprise. Estimation : 35 Mo, puis 24 octets par pixel.
- **Si la carte échoue en route**, le processeur recommence le fichier, et convertit les suivants s'il y parvient. S'il échoue aussi, la vidéo est abîmée, et la carte sert encore. Si le disque est plein, il ne recommence pas : il échouerait aussi.
- Les réglages pour NVIDIA (`-preset p5 -rc vbr -cq N`) et pour Intel ne sont pas mesurés : [`reste-a-verifier.md`](reste-a-verifier.md).

### Mémoire

`ffmpeg` garde des images entières pour chaque tâche parallèle, et en lance autant que le processeur en a : sans limite, deux essais en 4K ont rempli 32 Go et fermé la session.

**Ce que fait le convertisseur** (décision du mainteneur, 01/01/2027)

- Avant chaque `ffmpeg`, il lit la mémoire disponible et prend le plus de tâches qui y tiennent, pour lire et pour écrire, en les divisant par deux jusqu'à une. Il en laisse aux autres logiciels : un huitième de la mémoire de l'ordinateur, entre 0,5 et 2 Go.
- La mémoire disponible est celle de `/proc/meminfo`, ou ce qui reste dans le plus petit des groupes (*cgroups*) qui le contiennent : un conteneur ou une session peut avoir moins que l'ordinateur.
- Même avec une seule tâche, il en faudrait plus : il le dit avant la question, et l'utilisateur peut continuer.

**Estimation** : 80 Mo, ce que la lecture prend, ce que l'encodeur prend, et 10 % de marge. Pour chaque pixel d'une image, en octets ; `t` est le nombre de tâches. Les nombres sont dans `crates/converter-engine/src/encoder.rs`, d'après ces mesures (32 processeurs, 9.0.3, Fedora 45, 01/01/2027, vidéo fabriquée de 60 à 200 images) :

| | Estimation | 1080p, selon `t` | 4K, selon `t` | Le plus de tâches |
|---|---|---|---|---|
| lire H.264, H.265, DNxHR, ProRes, VP9 | 24 + 5 `t` | 1 : 0,1 Go ; 8 : 0,2 Go | 1 : 0,2 à 0,3 Go ; 8 : 0,2 à 0,5 Go | 8 |
| lire AV1 | 42 + 2,5 `t` | 8 : 0,2 Go | 8 : 0,6 Go | 8 |
| DNxHR HQ | 44 + 31 `t` ; HQX : 38 `t` | 1 : 0,2 Go ; 4 : 0,4 Go, 1,3 s | 1 : 0,5 Go, 9,4 s ; 4 : 1,5 Go, 3,7 s | 4 : avec 8, 2,5 Go et 3,9 s |
| ProRes 422 HQ | 20 + 5 `t` | 32 : 0,5 Go, 1,6 s | 4 : 0,5 Go, 13 s ; 16 : 1,0 Go, 4,1 s | 32 |
| ProRes 4444 | 40 + 27 `t` | 4 : 0,4 Go ; 16 : 1,1 Go | 2 : 0,9 Go, 25 s ; 16 : 3,9 Go, 4,1 s | 16 |
| CineForm | 47 + 22 `t` | 4 : 0,4 Go, 1,3 s | 1 : 0,5 Go, 7,8 s ; 4 : 1,1 Go, 3,5 s | 4 |
| FFV1 ; APV | 60 ; 25 | 0,2 Go ; 0,1 Go | 0,6 Go ; 0,4 Go | 8 ; 16 |
| H.264 | 175 + 11,5 `t` | 1 : 0,5 Go, 19 s ; 16 : 0,8 Go, 2,2 s | 2 : 1,7 Go, 32 s ; 16 : 2,8 Go, 8,1 s ; 48 : 5,2 Go, 6,3 s | 16 |
| H.265 | 235 Mo, puis 160 + 16 `t` | 1 : 0,7 Go, 9,4 s ; 6 : 0,9 Go, 3,5 s | 1 : 1,8 Go, 25 s ; 6 : 2,3 Go, 11 s | 6 |
| H.265 10 bits | 280 Mo, puis 255 + 20 `t` | 1 : 1,0 Go ; 6 : 1,2 Go | 1 : 2,7 Go, 23 s ; 6 : 3,4 Go | 6 |
| AV1 | 60 Mo, puis 140 + 95 `t` | 1 : 0,6 Go, 8 s ; 4 : 1,2 Go, 2,1 s | 1 : 1,9 Go, 20 s ; 4 : 4,0 Go, 5,1 s ; 6 : 6,1 Go, 5,5 s | 4 |
| H.266 | 130 Mo, puis 430 + 2 `t` | 1 : 1,0 Go, 12 s ; 32 : 1,1 Go, 3,9 s | 4 : 3,4 Go, 36 s ; 32 : 3,5 Go, 15 s ; 3,8 Go avec 180 images | 32 |
| VP9 | 40 Mo, puis 125 + 3 `t` | 1 : 0,4 Go, 33 s ; 16 : 0,5 Go, 4,0 s | 2 : 1,2 Go, 48 s ; 16 : 1,3 Go, 10 s | 16 |
| MPEG-2 ; Xvid | 36 + `t` | 0,2 Go | jamais aussi grand | 4 |

- Perdre le HDR ajoute 45 octets par pixel de la nouvelle image.
- **En 8K** (limite de 6 Go) : DNxHR, une tâche, 1,8 Go, et quatre, 5,6 Go ; ProRes 422 HQ, huit, 2,4 Go ; ProRes 4444, quatre, 4,8 Go ; CineForm, deux, 3,0 Go ; FFV1 2,2 Go ; APV 1,2 Go ; VP9 4,4 Go ; AV1, une tâche, 5,0 Go sur 50 images ; H.264, deux tâches, 6,1 Go ; H.265, une, 6,0 Go. L'estimation est au-dessus de toutes, jusqu'au double pour l'AV1. H.265 en 10 bits et H.266 demandent plus de 6 Go, même avec le moins de tâches : environ 10 et 16 Go [D].
- **Le convertisseur entier en 4K**, de l'estimation à la réalité : 3,9 Go et 3,2 Go pour YouTube ; 4,4 et 4,1 pour la télé ; 5,5 et 4,8 en AV1 ; 2,1 et 2,0 pour YouTube avec une seule tâche ; 1,1 et 0,7 en DNxHR HQX, de même.

**Même qualité quel que soit le nombre de tâches** (VMAF sur `crowd_run` et `sunflower`, 90 images en 1080p, 01/01/2027) : DNxHR, ProRes, CineForm, FFV1, APV et Xvid donnent le même fichier, au bit près ; AV1 aussi, d'une à six tâches ; H.265, H.266 et VP9 à 0,2 point près. **H.264 est le seul à y perdre**, quand son débit maximal le freine, car x264 décide alors trop tard : sur 48 secondes en 720p limitées à 1 Mbit/s, 74,3 avec une tâche, 73,3 avec 16, 70,4 avec 48, et pour les pires images 50, 48 et 41. Il s'arrête donc à 16, pour 20 % de temps en plus en 4K.

**Si la mémoire manque quand même**

- systemd ferme tout le groupe d'un programme que le noyau tue (`OOMPolicy=stop`) : le terminal partait avec `ffmpeg` (reproduit le 01/01/2027, Fedora 45). Chaque `ffmpeg` reçoit donc son propre groupe, demandé au gestionnaire de la session par `busctl --user … StartTransientUnit`, une fois lancé : sans gestionnaire, la demande échoue et la conversion continue. Sans `setpriv`, du paquet `util-linux`, elle n'est pas faite : voir plus bas. `systemd-run --scope` ferait pareil, mais `ffmpeg` ne partirait pas sans lui.
- Ce groupe ne peut pas prendre plus que la mémoire qui était disponible (`MemoryMax`) : au-delà, il échoue seul, sans ralentir le reste.
- `oom_score_adj` vaut 1000 : si l'ordinateur entier ou un conteneur manque de mémoire, le noyau choisit `ffmpeg` en premier.
- Dans son groupe, `ffmpeg` survivrait à un convertisseur tué : `setpriv --pdeathsig KILL` l'arrête avec lui. Le fil (*thread*) qui appelle `Batch::convert` doit donc vivre jusqu'à la fin.
- Un `ffmpeg` tué par un signal `KILL` que le convertisseur n'a pas envoyé compte comme un manque de mémoire : ni le noyau ni `systemd-oomd` ne le disent au programme.
- **Essayé** le 01/01/2027, sans root. Avec le vrai `ffmpeg` 9.0.3, dans un terminal de Fedora 45 : mémoire épuisée, Ctrl+C, fermeture du terminal, convertisseur tué, `ffmpeg` suspendu, vidéo lue deux fois. Dans des conteneurs Fedora 45, avec un faux `ffmpeg` qui remplit la mémoire : sans systemd, limité à 600 Mo, et par SSH avec systemd, limité à 1 Go. Quand la mémoire manque, seul `ffmpeg` est arrêté, et la vidéo suivante est convertie ; aucun `ffmpeg` ne reste après le convertisseur.

### Garder l'image et le son intacts

Mesuré le 01/01/2027, `ffmpeg` 9.0.3, Fedora 45, sur de courtes vidéos fabriquées ; relu comme un logiciel de montage : la n-ième image à n ÷ images par seconde, sans tenir compte de ce que le fichier dit d'autre.

- **Images irrégulières** : sans option, un `.mov` les garde irrégulières. Sur une minute, l'image et le son s'écartaient jusqu'à 4,8 s. Avec `-fps_mode cfr -r`, et `aresample=async=1:first_pts=0` pour le son : 0,07 s au plus, du début à la fin. Un son ou une image qui commence plus tard garde son retard.
- **Savoir si elles le sont** : en `.mp4` et `.mov`, `r_frame_rate` et `avg_frame_rate` diffèrent. En `.mkv` et `.webm`, ils peuvent être égaux à tort : le convertisseur regarde le moment de chaque image de la première minute. Si l'image serait copiée, il continue jusqu'à la fin, car une copie garderait une irrégularité tardive : 2,8 s pour un `.mkv` de 14 Go et 2 h 14 sur un disque NVMe, hors du cache. Le fichier entier est lu, sans être décodé : à 150 Mo/s, comme un disque dur, ce serait une minute et demie [D].
- **Tourner l'image** : `ffmpeg` le fait seul quand il convertit, pas quand il copie. Vérifié pour 90, 180 et 270 degrés.
- **HDR** : en DNxHR HQX, PQ, HLG et BT.2020 sont gardés, ainsi que les luminances de l'écran d'origine, sans option.
- **Les couleurs d'un téléphone ou d'une vieille vidéo** (BT.601) changent sans rien dire : un DNxHR annonce toujours BT.709, et un rouge `be2f20` devenait `ca3c1c`. `scale=out_color_matrix=bt709` les garde (`bc2d1e`).
- **Copier une image peut la mettre dans le désordre** : un `.mpg` ou un `.avi` ne dit pas quand montrer chaque image. `-fflags +genpts` suffit, sauf pour du MPEG-4 en `.avi`, qui peut contenir deux images en une : il est donc converti.
- **Ce que la vidéo dit d'elle-même** (décision du mainteneur, 01/01/2027) : tout ce que `ffmpeg` sait recopier est gardé avant le montage et pour « garder une copie », chapitres compris. Pour les autres usages, `-map_metadata -1` et `-map_chapters -1` retirent tout, car `ffmpeg` recopie sans rien demander le titre, le code temporel et la position d'un téléphone, qui partaient ainsi dans le fichier pour YouTube. La langue du son part aussi. « Garder une copie » le dit avant de convertir, pour qu'elle ne soit pas partagée sans le savoir.
- **Les noms d'un iPhone** (`com.apple.quicktime.*` : lieu, marque, modèle, date avec son fuseau) sont perdus sans rien dire, sauf avec `-movflags use_metadata_tags`, en `.mov` et en `.mp4`. Resolve 21.0.4 lit la date et le code temporel d'un tel `.mov` (01/01/2027).
  - Seulement si la vidéo a ces noms : avec cette option, `ffmpeg` n'écrit plus un titre ou un lieu à sa place habituelle, où les autres logiciels le cherchent.
  - Elle écrit aussi la date une seconde fois, et `ffprobe` donne alors les deux, séparées par « ; ». Rendue telle quelle à `ffmpeg`, cette valeur fait disparaître la date, sans erreur : le convertisseur garde la première.
- **Ce qu'une caméra cache dans l'image** : les messages SEI d'un H.264 peuvent contenir la date et le lieu, comme en AVCHD. Une image convertie ne les a plus ; une image copiée les garde, même avec `-map_metadata -1`. C'est le cas d'une vidéo déjà sous la limite de Discord ou de WhatsApp.
  - `-bsf:v filter_units=remove_types=6` les retire tous, y compris ceux qui disent où un lecteur peut commencer. Une vidéo sans image IDR après la première, comme en AVCHD, en a besoin : sans eux, elle se lit du début, mais `ffmpeg` ne rend plus aucune image après un saut. Essayé le 01/01/2027, `ffmpeg` 9.0.3, avec quatre H.264 fabriqués : IDR, « open GOP », « intra refresh », entrelacé.
  - Le convertisseur cherche donc une image clé qui n'est pas IDR (`filter_units=pass_types=1-4,noise=drop=not(key)`, sans décoder ; 0,1 s pour 39 Mo). S'il y en a une, il convertit l'image au lieu de la copier.
- **La date de tournage** (`creation_time`) est la seule que `ffmpeg` ne recopie pas sans qu'on la demande. Sans elle, Resolve montre dans « Date Created » la date du fichier, donc celle de la conversion.
- **Resolve 21.0.4 gratuit ne lit que la date et le code temporel** (conteneur Fedora 45, 01/01/2027, `GetClipProperty` et `GetMetadata`) : ni titre, auteur, commentaire, description, mots-clés, marque, modèle, lieu, bobine, scène, nom ou langue d'une piste son, même écrits comme le fait un iPhone (`-movflags use_metadata_tags`).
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

## Reste à vérifier

- [ ] Un vrai appareil pour chaque « autre format », surtout le son MP2 d'un `.mpg` sur un lecteur DVD, et l'AV1 10 bits sur une télé.
- [ ] Les limites de WhatsApp et de Discord, qui changent souvent : lues le 01/01/2027, date que la commande affiche (`size_limit`, `crates/converter-engine/src/uses.rs`).
- [ ] Le seuil d'un résultat « mauvais », sur une autre vidéo que [le film regardé](#ce-que-le-mainteneur-a-vu).
- [ ] Un fichier pour WhatsApp, envoyé depuis un téléphone Android ; un H.265 sur un iPhone ; une clé USB sur une vraie télé, en HDR aussi.
- [ ] Écrire avec une carte NVIDIA (NVENC) et une carte Intel (VA-API) : [quoi lancer](reste-a-verifier.md#vraie-carte-nvidia).
- [ ] Une vraie vidéo de téléphone, irrégulière et tournée, dans Resolve : image droite, et son synchronisé jusqu'à la fin. Fait seulement avec `ffmpeg`, sur une vidéo fabriquée.
- [ ] Une vidéo HDR : Resolve montre la même image qu'un DNxHR HQX en HLG, mais personne n'a regardé ses couleurs dans un projet en HDR.
- [ ] Dans Resolve, le VP9 en 10 bits n'a pas été essayé : il est converti.
