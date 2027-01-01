# Le convertisseur en JSON

Chaque événement et chaque code de `pixodrome-converter … --json`, et comment lancer, suivre et arrêter des conversions depuis un script ou un autre programme.

- **Une interface écrite en Rust ne lit pas ce JSON** : elle appelle `prepare`, puis `Batch::convert` et `Stop`, de `crates/converter-engine`. Les faits sont les mêmes. Où est quoi : [carte du code](architecture.md#le-convertisseur-un-programme-à-part).
- Les formats produits, et pourquoi : [`recherche-convertisseur.md`](../documentations/recherche-convertisseur.md).

Les codes sont écrits dans `crates/converter/src/json.rs`, d'après `crates/converter-engine/src/report.rs`. `crates/converter/tests/json.rs` fixe le format.

## Lancer, répondre, arrêter

```sh
pixodrome-converter before-editing --json --yes VIDÉO…
pixodrome-converter after-editing --json --yes --for youtube,tv --format av1 VIDÉO…
pixodrome-converter list --json
```

**Sortie standard** : un objet JSON par ligne, au fil de l'eau. Une commande mal écrite donne le code 2 et un texte sur la sortie d'erreur, sans JSON.

- `--folder DOSSIER` demande un autre dossier ; `--lighter`, avant le montage, des fichiers plus légers ; `--for`, après le montage, les [usages](#usages), séparés par des virgules. Sans `--for` ni `--format` : `share-anywhere`. `--format` demande un des [formats](#formats-et-usages-proposés) de `list` : un seul avant le montage, sans `--lighter` ; un ou plusieurs après. `--limit discord=50MB` change la limite d'un service : `MB`, `GB`, `MiB` ou `GiB`. `--read-twice` lit la vidéo deux fois pour un fichier que sa limite abîme : ses pires moments sont plus beaux, mais c'est plus long. `--with card` ou `--with processor`, après le montage, impose qui convertit l'image ; `--with card` est refusé avec `--read-twice`, que seul le processeur sait faire.
- **`--yes` évite la question.** Il n'écrase toujours rien : un nom pris reçoit un numéro. Sans lui, la commande écrit `question` et attend une ligne : `y` ou `yes` accepte, toute autre réponse ou la fin de l'entrée refuse. Rien n'est écrit avant.
- **Arrêter** : envoyer `SIGTERM`, `SIGINT` ou `SIGHUP` à la commande, pas à `ffmpeg`. Le fichier commencé est supprimé, les fichiers finis restent, et `report` vient. Avant le début des conversions, le signal termine la commande sans `report`, et rien n'est écrit. Un signal que la commande était chargée d'ignorer au lancement, comme `SIGHUP` avec `nohup`, le reste.
- Fermer la sortie n'arrête pas une conversion commencée.
- `SIGKILL` ou une coupure de courant laissent un fichier en `.unfinished` : voir `unfinished` [ci-dessous](#ce-qui-est-décidé).

| Code de sortie | `completion` | Sens |
|---|---|---|
| 0 | `whole` | tout ce qui était demandé est là. Aussi quand il n'y avait rien à convertir, car Resolve lit déjà chaque vidéo |
| 3 | `partial` | il y a au moins un nouveau fichier, mais pas tout |
| 1 | `nothing`, ou pas de `report` | aucun nouveau fichier : refusé, décliné, arrêté ou échoué |
| 2 | | commande mal écrite |

## Format

`format`, dans le premier événement, vaut 1. Il augmente quand un programme existant ne comprendrait plus. Un événement, un champ ou un code ajouté ne l'augmente pas : **ignorer un événement inconnu, et ne jamais prendre un `outcome` inconnu pour une réussite**.

- Tailles en octets, durées en secondes entières, parts de 0 à 1.
- `video` est le nom tel qu'il a été donné ; les autres chemins sont entiers. JSON ne sait pas écrire un nom qui n'est pas en UTF-8 : il y est abîmé. Se fier alors à `position`, qui commence à 1 et suit `videos`. Une vidéo donnée deux fois n'y est qu'une fois.
- `detail` est un texte brut, non traduit, de `ffmpeg`, de `ffprobe` ou du système : retirer les caractères de contrôle avant de l'afficher.

## Événements

| `event` | Champs | Sens |
|---|---|---|
| `decided` | `format`, `action`, `lighter`, `read_twice`, `with`, `videos`, `disks`, `warnings`, `unfinished` | ce qui sera fait : [ci-dessous](#ce-qui-est-décidé) |
| `question` | | la réponse est attendue sur l'entrée standard. Absent avec `--yes`, ou s'il n'y a rien à convertir |
| `file-started` | `position`, `video`, `file`, `uses` | la conversion vers ce fichier commence. Son nom peut encore changer, s'il est pris entre-temps |
| `progress` | `position`, `share`, `seconds_left`, `all_share`, `all_seconds_left` | environ deux fois par seconde : le fichier en cours, puis l'ensemble. Un temps inconnu vaut `null`. Si la vidéo est lue deux fois, `share` et `seconds_left` comptent les deux lectures, et deux champs s'ajoutent : `reading`, 1 ou 2, et `reading_share`, la part de cette lecture |
| `file-again` | `position`, `uses`, `size`, `limit` | le fichier fini dépasse la limite d'un service : il est refait, plus petit, une seule fois. `share` repart de 0, `all_share` ne recule pas. Lu deux fois, il reprend à la seconde lecture : la première ressert. Il compte toujours pour un seul fichier, et `file-finished` ne vient qu'à la fin |
| `card-failed` | `position`, `uses`, `reason` | la carte graphique a échoué : le processeur recommence ce fichier. S'il y parvient, il convertit aussi les suivants ; sinon, la vidéo elle-même est abîmée, et la carte sert encore. `reason` est celle d'un [échec](#résultat-dun-fichier). `share` repart de 0, `all_share` ne recule pas. Après `over-limit`, la carte n'a pas échoué : elle n'a pas pu rester sous la limite, et sert encore pour les suivants |
| `file-finished` | `position`, `result` | le [résultat](#résultat-dun-fichier) de ce fichier |

L'ensemble est une estimation : une vidéo y compte pour sa durée et la taille de ses images, et une vidéo en échec y compte comme faite.

Le dernier événement est toujours l'un de ces trois :

| `event` | Champs | Sens |
|---|---|---|
| `report` | `completion`, `videos` | le bilan, même s'il n'y avait rien à convertir. Chaque vidéo a `files`, `already_read` ou `skipped`, comme dans `decided`, mais `files` y est la liste des [résultats](#résultat-dun-fichier) |
| `declined` | | la réponse était non |
| `refused` | `format`, `reason` | rien ne peut commencer, quelle que soit la vidéo : `tool-missing`, `tool-failed` ou `not-enough-space`. Ce dernier vient après `decided` ; les autres sont seuls |

### Ce qui est décidé

| Champ de `decided` | Contenu |
|---|---|
| `action` | `before-editing` ou `after-editing` |
| `lighter` | `true` avec `--lighter`. Toujours `false` après le montage |
| `read_twice` | `true` avec `--read-twice`. Si aucun fichier n'a lui-même `read_twice`, l'option ne change rien : le dire |
| `with` | qui convertit l'image : `automatic`, `processor` ou `card`, selon `--with` |
| `videos` | pour chacune, `video`, puis un seul des trois champs du tableau suivant. Une vidéo sautée n'empêche pas les autres |
| `disks` | les disques qui reçoivent les fichiers : `folder`, le premier dossier employé, `needed`, le total de ce qui y va, et `free` |
| `warnings` | ce qu'il faut dire avant de commencer, pour l'ensemble. Vide s'il n'y a rien. Les avertissements d'un seul fichier sont dans ce fichier |
| `unfinished` | des fichiers provisoires qu'une conversion précédente de ces vidéos semble avoir laissés. Jamais supprimés, car rien ne prouve à qui ils sont : le dire à l'utilisateur. Celui d'une conversion en cours n'y est pas, sauf sur un disque en réseau qui ne sait pas le dire |

| `code`, dans `warnings` | Autres champs | Sens |
|---|---|---|
| `memory-short` | `needed`, `free` | même au plus lent, le fichier qui demande le plus de mémoire en prendrait plus que ce qui est disponible, une fois laissée la part des autres logiciels. La conversion peut être très lente, ou échouer : conseiller de fermer d'autres logiciels. Elle est quand même possible |

| Champ d'une vidéo | Sens |
|---|---|
| `files` | les [fichiers à produire](#fichier-à-produire) |
| `already_read` | `true` : Resolve la lit déjà, il n'y a rien à faire. C'est une réussite, sans nouveau fichier |
| `skipped` | la [raison](#raisons-dun-refus) pour laquelle elle est sautée |

Après le montage, `files` peut venir avec `refused_uses`, dans `decided` et dans `report` : les usages pour lesquels rien ne peut être produit, sans empêcher les autres. Chaque élément a `uses` et `reason`, une [raison](#raisons-dun-refus). Absent si tout est possible ; `files` est vide si rien ne l'est.

Avec `files` ou `already_read`, `decided` donne aussi `left_out`, ce qu'aucun nouveau fichier n'aura, ou ce que Resolve ne lira pas d'une vidéo laissée telle quelle. Vide si tout y est :

| `code` | Autres champs | Sens |
|---|---|---|
| `sound` | `number`, `codec` | ce son n'est lu ni par Resolve ni par ce `ffmpeg`, comme la seconde piste des iPhone récents |
| `subtitles` | | les sous-titres |

### Fichier à produire

Dans `files` de `decided`. Les codecs et les encodeurs ont le nom que `ffprobe` et `ffmpeg` leur donnent ; `number` est la place du son dans la vidéo, à partir de 1.

| Champ | Sens |
|---|---|
| `codec` | celui de l'image de la vidéo |
| `format` | ce qu'elle devient : avant le montage, `dnxhr-hq`, `dnxhr-hqx`, `dnxhr-sq`, le format demandé, ou `copied`, copiée telle quelle ; après, `h264`, `h265-10-bit`, `vp9` ou le format demandé, ou `copied` pour une vidéo déjà sous la limite d'un service |
| `image_reason` | absent si elle est copiée, et après le montage. `codec` : Resolve ne lit pas ce codec. `irregular` : ses images sont irrégulières. `turned` : le fichier dit seulement qu'il faut la tourner. `old-file` : un ancien fichier, comme un `.avi`, dont la copie serait dans le désordre. `chosen` : l'utilisateur a demandé ce format, même si Resolve lit déjà la vidéo |
| `made_regular` | absent si elle est copiée. `true` : ses images étaient irrégulières et deviennent régulières, même si ce n'est pas la raison principale |
| `transparency_lost` | absent si elle est copiée. `true` : ce qui était transparent devient opaque. À dire avant de commencer |
| `sounds` | pour chaque son gardé, `number`, `codec`, et `encoder`, ou `copied`. Avant le montage, un son est converti quand Resolve ne le lirait pas : il serait muet, sans erreur. Avec un format demandé, tout autre son que du PCM l'est |
| `file` | son nom, entier |
| `size` | sa taille, estimée |
| `size_varies` | `true` : `size` n'est qu'un ordre de grandeur, car la taille dépend de ce que montre la vidéo |
| `other_size` | la taille avec l'autre choix : `--lighter`, ou sans lui si `lighter` vaut `true`. `null` s'il ne changerait rien, et après le montage |

Après le montage, aussi :

| Champ | Sens |
|---|---|
| `uses` | les [usages](#usages) de ce fichier, et les formats demandés par `--format`, plusieurs s'ils ont besoin du même. **C'est lui, et non `format`, qui distingue deux fichiers d'une vidéo** |
| `width`, `height` | la nouvelle image, une fois droite. Jamais plus grande que l'ancienne. Absents, comme `images_per_second`, `hdr_lost` et `very_slow`, si elle est copiée |
| `images_per_second` | nombre décimal |
| `encoder` | celui de l'image. Absent, comme `card` et `card_missing`, si elle est copiée |
| `card` | la carte graphique qui la convertit : `maker`, `amd`, `intel` ou `nvidia`, et `address`, sa place dans l'ordinateur. `null` : le processeur. Le pilote vient de l'accepter, mais il peut encore échouer : voir `card-failed` |
| `card_missing` | `true` avec `--with card`, si aucune carte ne sait écrire ce fichier : le processeur le fera. À dire avant de commencer |
| `very_slow` | `true` : un ordinateur ordinaire met bien plus de temps à le produire que la vidéo ne dure. À dire avant de commencer |
| `hdr_lost` | `true` : la vidéo est en HDR, et ce fichier ne l'est plus. À dire avant de commencer |
| `channels`, dans chaque élément de `sounds` | nombre de canaux du son dans ce fichier : 2 en stéréo |
| `sounds_not_taken` | numéros des sons qui pourraient être lus, mais que ce fichier ne prend pas |
| `size_limits` | pour chaque usage qui en a une, `use`, `size`, et `checked`, le jour où la page du service a été lue, ou `null` si la limite vient de `--limit`. Le fichier ne la dépasse jamais : ce serait un échec, `over-limit` |
| `details_kept` | `true`, pour `copy` seulement : le fichier garde ce que la vidéo dit d'elle-même, comme la date et le lieu de tournage. À dire avant de commencer |
| `read_twice` | `true` : la vidéo sera lue deux fois pour ce fichier. Seulement si c'est demandé, et si sa limite abîme l'image |
| `good_up_to_seconds` | `null` si l'image sera bonne. Sinon, la limite la rendra mauvaise : à dire avant de commencer, avec cette durée, jusqu'à laquelle la vidéo resterait bonne |

### Usages

`share-anywhere` (au départ), `youtube`, `tiktok-instagram`, `whatsapp`, `discord`, `tv`, `website`, `copy`. Ce que chacun produit : [`recherche-convertisseur.md`](../documentations/recherche-convertisseur.md#après-le-montage-par-usage).

### Formats et usages proposés

`list --json` donne un seul objet, `event` : `choices`, avec `format` et trois listes dans l'ordre où les montrer : `before_editing`, `uses` et `other_formats`, les formats d'après le montage. Sans `ffmpeg`, c'est `refused`, et le code de sortie est 1. Chaque élément :

| Champ | Sens |
|---|---|
| `code` | ce que `--format` ou `--for` attend. `av1` existe avant et après le montage |
| `name`, `purpose` | son nom, et à quoi il sert ou quels appareils il vise, en anglais |
| `extension` | celle du fichier, sans le point |
| `very_slow` | comme dans un fichier à produire |
| `available` | `false` : ce `ffmpeg` ne sait pas l'écrire. Ne pas le proposer ; `reason` dit pourquoi, et n'existe que dans ce cas |

### Résultat d'un fichier

`format`, et `uses` après le montage, comme dans `decided`, puis `outcome`. Après le montage, un fichier gardé dont l'image est convertie a aussi `by_card`, `true` si la carte graphique l'a fait ; et `card_failed`, la raison, si le processeur l'a fait à la place d'une carte qui a échoué, pour ce fichier ou pour un précédent. Les fichiers d'une vidéo y sont dans le même ordre.

| `outcome` | Autres champs | Sens |
|---|---|---|
| `done` | `file`, `size` | réussi. `file` est son vrai nom, et `size` sa taille mesurée |
| `in-part` | `file`, `size`, `only_seconds` | le fichier est gardé, mais ne contient que le début de la vidéo. L'original est sans doute abîmé, ou mal téléchargé |
| `failed` | `reason` | échoué. Rien ne reste du fichier |
| `stopped` | | arrêté avant ou pendant ce fichier. Rien n'en reste |

| `code` de `reason`, dans `failed` | Autres champs | Sens |
|---|---|---|
| `ffmpeg-failed` | `detail` | `ffmpeg` a échoué |
| `out-of-memory` | | le système a arrêté `ffmpeg`, sans doute faute de mémoire, ou lui en a refusé. Les vidéos suivantes continuent |
| `ffmpeg-blocked` | `seconds` | `ffmpeg` n'a rien fait pendant ce temps, cinq minutes : il a été abandonné, et arrêté si le système le pouvait |
| `file-not-written` | `detail` | le fichier n'a pas pu être créé ou terminé |
| `disk-full` | | le disque s'est rempli en route : le fichier est plus gros qu'estimé, ou autre chose y a été écrit |
| `over-limit` | `size`, `limit` | le fichier dépasse encore la limite du service, même refait |
| `too-large-for-disk` | | le fichier a dépassé 4 Gio en route, sur un disque en FAT32 |

## Raisons d'un refus

Dans `skipped`, pour une vidéo, et dans `reason` de `refused` :

| `code` | Autres champs | Sens |
|---|---|---|
| `tool-missing` | `program` | `ffmpeg` ou `ffprobe` n'est pas installé |
| `tool-failed` | `program`, `detail` | il ne répond pas comme prévu |
| `not-enough-space` | `folder`, `needed`, `free` | la place manque pour l'ensemble des fichiers de ce disque, avec ce que deux lectures y écrivent en attendant |
| `file-missing`, `not-a-file` | | il n'existe pas ; c'est un dossier, ou autre chose qu'un fichier |
| `file-unreadable` | `detail` | il ne peut pas être lu |
| `not-a-video` | `detail`, absent s'il n'y en a pas | ce n'est pas une vidéo, ou elle est abîmée |
| `cannot-read` | `codec`, nommé par `ffprobe`, et `rpm_fusion_can` | ce `ffmpeg` ne lit pas ce codec. `rpm_fusion_can` : `true` si installer celui de RPM Fusion suffirait ; `false` s'il est déjà là, ou ne le lit pas non plus, comme le son APAC des iPhone : ne pas le conseiller |
| `cannot-write` | `encoder`, nommé par `ffmpeg`, et `rpm_fusion_can` | ce `ffmpeg` n'a pas cet encodeur : de même |
| `image-too-small` | `format`, `width`, `height`, `least_width`, `least_height` | l'image, une fois droite, est plus petite que ce que ce format accepte |
| `width-not-accepted` | `format`, `width`, `multiple_of` | ce format demande une largeur multiple de ce nombre |
| `folder-missing`, `folder-not-writable` | `folder` | le dossier d'arrivée n'existe pas, ou est protégé : en proposer un autre |
| `too-long-for-limit` | `limit`, `good_up_to_seconds` | trop longue pour la limite du service, même à la plus basse qualité ; et la durée jusqu'à laquelle elle serait bonne |
| `too-large-for-disk` | `folder`, `size`, `largest` | ce disque est en FAT32, qui n'accepte aucun fichier de plus de 4 Gio |
