# Essais dans des conteneurs

Quel conteneur lancer après un changement, comment ajouter un cas, et que faire d'un échec de la nuit. Chaque script lance de vraies commandes dans des conteneurs podman sans root, sur Fedora 44 et 45. Son en-tête dit ce qu'il essaie et ses options. Ils ont besoin du réseau, et GitHub les lance tous chaque nuit (`.github/workflows/containers.yml`).

Pour une vraie session, un vrai démarrage ou Secure Boot : [`tests/vm/README.md`](../vm/README.md). Ce qu'un conteneur ne prouve pas : [`documentations/reste-a-verifier.md`](../../documentations/reste-a-verifier.md).

## Choisir l'essai

| Ce qui change | Essai |
|---|---|
| Commandes du catalogue, scripts de `system/` qu'elles appellent | `leftovers.sh [44\|45] [CAS]` |
| Contrôle des transactions DNF (ADR 0007) | `dnf-actions.sh` |
| Application d'un plan : assistant root, `pkexec`, journal ; fichier à télécharger et sa licence, Ctrl+C et fermeture du terminal compris | `apply.sh`, deux minutes et demie par version |
| Listes que l'assistant root refuse : noyau, pilote, clés, avec le vrai catalogue | `refusals.sh` |
| Arrêt et interruption d'une application, avec ou sans étape de root ; application par une vraie session SSH, avec et sans bureau installé | `stop.sh` |
| Redémarrage demandé par SSH, à côté de vraies sessions GNOME et KDE sans écran ; mot de passe de systemd | `restart.sh`, trois minutes par version |
| Mise à jour préalable, installée au démarrage du conteneur | `update.sh` |
| Module NVIDIA de Terra compilé avant le redémarrage (`system/pixodrome-module-build`) | `nvidia-update.sh [44\|45] [CAS]`, plusieurs minutes par cas |
| Vraie montée de version : dépôts, paquets gardés, plan d'après | `release-upgrade.sh [44] [CAS]`, une minute et demie à quatre minutes par cas |
| Extensions GNOME, avec GNOME Shell sans écran | `gnome-extensions.sh` |
| Désinstallation d'un logiciel du vrai catalogue : ce qui part, ce qui reste, données de l'utilisateur comprises, les refus ; OBS Studio et ses greffons, dont un qui échoue, puis celui de Fedora, en paquet et en Flatpak ; lanceur d'Epic Games, sa réparation et ses liens, avec une fausse AppImage ; DaVinci Resolve, sa licence, sa réparation, un reste de copie interrompue, sa mise à jour, l'absence de micro dite par le plan, avec le vrai service de son, la copie de ses projets, ses projets et les tables de couleurs ajoutées, avec un faux fichier ; le convertisseur, qui vient avec lui depuis un dépôt local, ou sans dépôt, ou introuvable, et part seul ou avec lui | `uninstall.sh`, trois minutes par version ; `--only-resolve`, DaVinci Resolve et le convertisseur seuls, moins de deux minutes |
| Paquet RPM : installation, mise à jour, retrait | `package.sh` |
| Convertisseur, avec le vrai `ffmpeg` de RPM Fusion : chaque nouveau fichier est relu | `converter.sh`, 1 à 2 minutes par version |
| Convertisseur avec la carte graphique AMD ou Intel de ce PC, chaque image comparée : **à la main seulement**, [mode d'emploi](#convertir-avec-la-vraie-carte-graphique) | `converter-card.sh`, une minute une fois le conteneur prêt |
| Paquet du convertisseur : installé sans Pixodrome depuis un dépôt local, le `ffmpeg` que DNF apporte ou non, ce que la commande dit sans lui, une conversion sans root, retrait | `converter-package.sh`, moins d'une minute |

Sans version, un script essaie les deux. Pour `release-upgrade.sh`, la version est celle de départ : il va de chaque version acceptée à la suivante, si elle l'est aussi, et trouve les versions dans `SUPPORTED_FEDORA`. `leftovers.sh`, `nvidia-update.sh` et `release-upgrade.sh` prennent aussi des noms de cas ; `--list` les montre sans rien lancer.

| Sujet du changement | Cas de `leftovers.sh` |
|---|---|
| Codecs, Mesa | `codecs_new`, `codecs_rpmfusion`, `codecs_mesa`, `mesa_freeworld` |
| Pilote NVIDIA de Terra, remplacement de celui de RPM Fusion, clé locale d'abord | `nvidia_rpmfusion`, `nvidia_rpmfusion_580xx` |
| Pilote signé, sa mise à jour | `signed_terra`, `signed_terra_580xx`, `signed_rpmfusion`, `signed_update` |
| Changement de série NVIDIA | `series_terra`, `series_signed` |
| Noyau par défaut, noyau du pilote, noyau LTS | `default_kernel`, `default_kernel_nvidia`, `driver_default`, `driver_default_580xx`, `driver_kernel`, `lts_580xx` |
| Compilation du pilote avec un `/tmp` trop petit, module coupé | `small_tmp_580xx` |
| Noyau repris dans l'archive de Fedora, noyau gardé | `kept_kernel_580xx`, `no_kernel_580xx` |
| Noyau gardé pendant les mises à jour, par DNF seul ou par Pixodrome | `kept_kernel_dnf_580xx`, `kept_kernel_updates_580xx`, `kept_kernel_new_driver_580xx` |
| Noyau refusé par Secure Boot, signature, entrée EAC | `refused_kernel`, `signed_default`, `local_signing`, `driver_kernel`, `boot_states`, `eac_options` |
| Clé locale, celle d'`akmods` ; noyau CachyOS avec Secure Boot | `akmods_cachyos`, `cachyos_local_key` |
| Ancienne clé personnelle : passage à la clé locale | `former_personal_key`, `former_personal_key_driver` |
| Noyau CachyOS et « Performance », tous deux signés par la clé locale | `cachyos_nvidia`, `cachyos_nvidia_580xx` |
| Autres paquets et réglages | `lact`, `virtual_camera` (module d'OBS Studio compilé, signé par la clé locale, puis retiré ; avec CachyOS : `cachyos_local_key`), `archive_formats`, `kernel_headers`, `intel_drivers`, `cachyos_settings`, `flathub` |
| Logiciel déjà là sous une autre forme : l'OBS Studio de Fedora, en paquet et en Flatpak | `obs_studio` |
| Vérification qui ne peut pas répondre | `no_answer` |

| Module NVIDIA compilé d'avance | Cas de `nvidia-update.sh` |
|---|---|
| Série actuelle, série 580, avec les noyaux de Fedora ; `/tmp` trop petit pour la seconde | `current-fedora`, `580xx-fedora` |
| Les mêmes, avec un noyau CachyOS | `current-cachyos`, `580xx-cachyos-lts` |
| Module qui ne se compile pas, noyau retenu | `current-held` |
| Noyau mis à jour par DNF seul : attendre la compilation en arrière-plan, l'interrompre, puis des compilations en échec ; trois minutes une fois l'ordinateur prêt | `current-background` |

| Montée de version | Cas de `release-upgrade.sh` | Durée |
|---|---|---|
| Carte AMD et outils CachyOS : tout reste | `no_nvidia` | 1 min 30 |
| Aucun dépôt tiers pour la nouvelle version : DNF refuse, `--allowerasing` retire Terra et RPM Fusion, le plan les propose de nouveau ; dépôt qui ne répond pas | `lost_repositories` | 1 min 45 |
| « Performance », noyau Fedora par défaut et noyau CachyOS : le nouveau noyau Fedora attend son module | `performance` | 3 min 30 à 4 min |
| « Protected Games », Secure Boot actif : noyau et pilote de l'ancienne version, puis de la nouvelle une fois les commandes du catalogue relancées | `protected_games` | 2 min 30 à 3 min |
| De « Performance » à « Protected Games » : `akmods` et `kernel-devel-matched`, qui feraient refuser la montée, partent, sauf si un autre module en a besoin ; puis retour, et de nouveau | `driver_change` | 3 à 4 min |

Durées mesurées ici le 30/12/2026, de Fedora 44 à 45, avec les téléchargements déjà gardés.

**Aucun de ces cas ne prouve un démarrage** : ni qu'un noyau démarre, ni qu'un module se charge, ni que l'écran affiche. La carte, le noyau en cours, le firmware et ses clés sont simulés ; ce qu'`akmods` ferait au démarrage est lancé à la main.

**Ne jamais lancer hors d'un conteneur** les commandes de `stop.sh`, `restart.sh`, `update.sh`, `nvidia-update.sh` et `release-upgrade.sh` : elles demandent l'extinction, arment une mise à jour ou changent la version de Fedora.

Chaque script lance lui-même Fedora 44 et 45 côte à côte. Pendant un travail à plusieurs branches, chaque branche ne lance que ses cas ; l'ensemble des cas touchés tourne une seule fois, après la dernière fusion.

## Mémoire, disque, inotify

- Le nombre de conteneurs et de compilateurs suit la mémoire et le disque libres, au départ. Un cas lancé seul a plus de compilateurs. Plusieurs lancements peuvent se croiser. `--jobs N` et `--compilers N` le fixent, pour `leftovers.sh`, `nvidia-update.sh` et `release-upgrade.sh`.
- Aucun essai ne démarre son conteneur s'il reste moins de 8 Go de mémoire disponibles, ou un tiers du total si c'est moins. Le script l'écrit (« waiting: ») et abandonne après 45 minutes. La construction du RPM (`packaging/build-rpm.sh`), que plusieurs lancent d'abord, ne regarde pas la mémoire.
- Les conteneurs avec systemd (`apply`, `stop`, `uninstall`, `update`, `gnome-extensions`, `nvidia-update`) attendent d'eux-mêmes si `fs.inotify.max_user_instances` (128 par défaut, pour tout l'utilisateur) est presque épuisé. Ce réglage appartient au mainteneur. Épuisé, il donne « Failed to connect to system scope bus: Connection refused » : ce n'est alors ni la charge ni le code.
- Un conteneur a le noyau de l'ordinateur qui le lance. Simuler `uname` ne suffit pas : le contrôle des transactions lit `/proc/sys/kernel/osrelease`, et refuse de retirer un noyau ou des en-têtes de cette version. `leftovers.sh` et `nvidia-update.sh` remplacent donc aussi ce fichier (`show_running_kernel`). `update.sh` se sert du vrai noyau exprès.
- `nvidia-update.sh` garde l'ordinateur de départ en image locale jusqu'au lendemain ; `--remake` le refait.
- `leftovers.sh` et `release-upgrade.sh` gardent leurs téléchargements deux semaines au plus dans `~/.cache/pixodrome-tests`. Ce dossier peut être supprimé quand rien ne tourne.
- Des images sont gardées jusqu'au lendemain : `localhost/pixodrome-leftovers-base`, `pixodrome-leftovers-beginning` (cinq heures au plus) et `pixodrome-prepared`. Avec les ordinateurs de `nvidia-update.sh`, elles prennent environ 40 Go après le grand essai ; aucune n'est gardée sous 20 Go libres.
- Sous 3 % de disque libre (constaté le 28/12/2026), ostree refuse d'écrire : `update.sh` échoue alors à son étape Flatpak.
- Chaque conteneur copie `system/` et `modifications.toml` à son démarrage : ne pas les modifier pendant un essai, ou le lancer depuis un autre worktree.

## Raccourcis, sur cet ordinateur seulement

Les essais évitent de refaire ce qui donnerait le même résultat. Aucune étape qu'un cas veut prouver n'est sautée : `akmods`, `rpmbuild` du module, la signature, DNF, les scripts des paquets et ceux de Pixodrome tournent à chaque fois. GitHub refait tout, chaque nuit.

| Raccourci | Refait quand |
|---|---|
| Compilation, par `ccache` | le compilateur, ses options, une source ou un en-tête change ; un échec n'est jamais gardé |
| Liste des modules d'un noyau (`depmod`) | un module, `kmod` ou sa configuration change ; jamais partagée si un module a été compilé ici |
| Paquets et images de démarrage moins compressés, sans recherche de fichiers en double dans les en-têtes de CachyOS | sans objet : même contenu |
| Réponses du registre du pilote signé (`leftovers.sh`, `refusals.sh`) | à chaque conteneur ; un échec n'est jamais gardé |
| Paquets RPM de Pixodrome et du convertisseur, construits une seule fois pour tous les scripts | un fichier du dépôt, ses droits ou l'image qui le construit change ; `sccache` ne garde que la compilation |
| Fedora avec les paquets dont un essai a besoin (`prepare_image` ; pas pour `package.sh` ni `converter-package.sh`, qui essaient leur installation) | chaque jour, ou si ces paquets ou l'image de Fedora changent. L'essai relance la même commande DNF |
| Début d'un cas de `leftovers.sh` : outils, menu de démarrage, premier noyau de Fedora (`beginnings`) | chaque jour, si ses commandes ou les listes des dépôts changent, ou dès qu'un cas échoue |
| Image de base de `leftovers.sh` | chaque jour, ou si sa recette ou l'image de Fedora change |
| Listes des dépôts de `leftovers.sh` | après 3 heures, ou dès qu'un cas échoue |

- Tout refaire, comme GitHub : `PIXODROME_NO_SHORTCUTS=1 tests/containers/leftovers.sh …`. À lancer quand un résultat surprend, ou quand un cas échoue la nuit mais réussit ici.
- `~/.cache/pixodrome-tests/compiled` prend quelques centaines de Mo, 5 Go au plus pour `ccache`. Il se vide comme le reste du dossier.
- Le début gardé d'un cas ne contient rien que ce cas vérifie, et Pixodrome n'y est pas encore. Si le cas ne demande plus exactement les mêmes commandes, dans le même ordre, il échoue en le disant.
- `~/.cache/pixodrome-tests/rpm` garde les paquets deux semaines (1,5 Mo chacun), et 1 Go de compilation au plus.
- Un cas qui compte les compilateurs en cours doit d'abord arrêter `ccache` (exemple dans `leaves_nothing`, `nvidia-update.sh`).
- Les raccourcis sont dans `shortcuts.sh`, `common.sh` (`find_shortcuts`, `prepare_image`), `skopeo-once.sh`, `leftovers/runs.sh`, `leftovers/container.sh` (`find_beginning`) et `packaging/build-rpm.sh`.

**Essayé et écarté** (30/12/2026) : changer le nombre de conteneurs pendant l'essai, plus compliqué et risqué pour la mémoire ; partager les paquets entre les ordinateurs de `nvidia-update.sh`, 30 secondes gagnées au plus par ordinateur et par jour. Avec 16 cas sur 32 processeurs, 8 conteneurs à la fois et 10 compilateurs chacun finissent en 447 secondes, contre 582 pour 6 et 13.

**Mesurer un gain** : comparer la durée réelle, à charge égale. La somme des durées des cas monte quand plus de cas tournent ensemble, même si tout finit plus tôt.

## Un essai de la nuit a échoué

1. Trouver le lancement, puis ses erreurs :

   ```bash
   gh run list --workflow containers.yml --limit 5
   gh run view ID --log-failed | grep -iE 'FAIL|not tried'
   ```

   Chaque tâche porte le nom du script, la version de Fedora et le cas ou la part. `FAIL` nomme la vérification manquée ; les dernières lignes de `leftovers.sh`, de `nvidia-update.sh` et de `release-upgrade.sh` nomment les cas échoués. `NOT TRIED` dans `nvidia-update.sh` et `uninstall.sh` : Terra ne répondait pas au départ, et rien n'a été essayé ; attendre que l'adresse affichée réponde, puis relancer. S'il tombe en panne pendant l'essai, c'est un `FAIL`. `NOT TRIED` dans `release-upgrade.sh` : un dépôt n'a pas répondu, ou un paquet ne s'est pas téléchargé pendant la montée, qui n'est donc pas refusée ; passer à l'étape 3. Aucun `FAIL` et le code 124 : la tâche a dépassé sa limite de 80 minutes. Comparer la durée de ses cas (`ends after`) à celle d'une nuit réussie : un cas bloqué, ou trop de travail pour cette part, à répartir dans `minutes` et `containers.yml`. Dans `performance` et `protected_games`, aussi : Terra ou le registre d'Universal Blue n'a pas répondu pour les commandes du catalogue, ou Universal Blue n'a encore aucun pilote, ou aucun noyau plus récent, pour la nouvelle version. La phrase dit lequel.
2. Relancer ici ce cas seulement, par exemple `tests/containers/leftovers.sh 45 codecs_new`. `base` n'est pas un cas : la préparation de l'image a échoué, et aucun cas de cette version n'a été essayé. Relancer alors un cas court, comme `no_answer`.
3. Il réussit : c'était sans doute un miroir en retard ou injoignable. Le journal montre alors une erreur de téléchargement ou une dépendance introuvable de DNF, avant toute vérification. Relancer la tâche : `gh run rerun ID --failed`. Avec Terra, « checksum doesn't match » vient de miroirs en désaccord pendant une mise à jour du dépôt, parfois plusieurs heures (29/12/2026). Son adresse directe peut marcher alors que DNF échoue encore.
4. Il échoue de nouveau : comparer avec le dernier lancement réussi. Si aucun changement du dépôt ne l'explique, un paquet a changé dehors : regarder sa version avec `dnf repoquery`.

## Ajouter un cas à `leftovers.sh`

1. Écrire une fonction `case_…` dans le fichier de `leftovers/` qui en traite le thème. Les outils communs sont dans `leftovers/container.sh`.
2. L'ajouter à `all_cases` et, s'il dépasse 1 minute, à `minutes`, dans `leftovers.sh`. S'il commence par des paquets qu'il n'essaie pas, l'ajouter aussi à `beginnings`.
3. Lancer `tests/containers-common.sh`, qui contrôle que chaque cas est lancé, ici et sur GitHub.

Après un changement du dépôt local pendant l'essai, `dnf5daemon-server` garde ses anciennes listes, même après `dnf clean all` : l'arrêter, puis supprimer aussi `/var/cache/dnf5daemon-server` (exemple dans `update.sh`). Un dépôt local volontairement cassé fait aussi échouer ce service : l'écarter avant.

Pièges d'un cas sur Secure Boot :

- après tout changement dans `/root/enrolled` ou `/root/requests`, lancer `show-keys` : sinon les scripts voient encore les anciennes clés ;
- une fausse suppression (`MokDel`) ne nomme que la clé voulue. Avec la liste entière, celle de Fedora part aussi, et aucun noyau ne convient ;
- `/sys/firmware/efi/efivars` se lit avec `cat`, pas avec `cp` ;
- le conteneur n'a pas dans `/boot` le noyau en cours. En Setup Mode, sa signature est lue : y copier d'abord son `vmlinuz`.

Une commande qui retire ou remplace un paquet le déclare dans `removes`, d'après ce que `leftovers.sh` affiche.

## Ajouter un cas à `release-upgrade.sh`

Une fonction `case_…` dans le script, son nom dans `all_cases`, et une ligne sans version dans `.github/workflows/containers.yml`. Il prépare l'ordinateur, puis appelle `upgrade`, qui s'arrête en `FAIL` si DNF refuse et en `NOT TRIED` si un dépôt ne répond pas. Avec une carte NVIDIA, `start_nvidia` prépare l'ordinateur, `apply_from_network` distingue de même une panne pendant les commandes du catalogue, et `prepare_performance` et `prepare_protected_games` donnent les deux ordinateurs entiers. La montée remplace les faux outils (`uname`, `mokutil`, `skopeo`) : `upgrade` les remet. Les conteneurs, le plan et les commandes du catalogue sont ceux de `leftovers/container.sh` ; le lancement des cas, partagé aussi, est dans `leftovers/runs.sh`.

## Ajouter un format ou un usage à `converter.sh`

Une ligne dans `conversions`, de `converter-formats.sh` : la vidéo de départ, les codecs attendus (l'image, puis chaque piste son, avec les noms de `ffprobe`), et les options données au convertisseur. Une autre vidéo de départ se fabrique dans `originals`, au même endroit.

```sh
convert phone.mp4 "dnxhd pcm_s16le" before-editing
```

Un usage, après le montage : une ligne dans `uses`, avec la vidéo, les usages demandés ensemble, puis chaque fichier attendu, par la fin de son nom et son contenu. Aucun autre fichier n'est accepté.

```sh
share vertical.mov tiktok-instagram,tv "TikTok and Instagram, TV.mp4: h264 aac 720 1280"
```

Un format choisi à la main : à la place des usages, les options entières, comme `"--format h266"` ou `"--for copy --format av1"`. Avant le montage : `convert … before-editing --format ffv1`.

- `least=0.85` devant la ligne accepte une image moins ressemblante que 0,95 : pour un vieux format, plus petit que l'original.
- Le nombre d'images est compté dans chaque fichier d'après le montage : un encodeur peut perdre les dernières sans erreur.
- `like=AUTRE_VIDÉO` devant la ligne compare l'image à une autre vidéo : pour du HDR perdu, celle qui montre la même image en SDR.
- Chaque ligne de `conversions` doit produire un seul fichier. Il est refusé si un codec n'est pas celui attendu, si sa durée s'écarte de plus de 0,1 s, si son image ressemble à moins de 0,95 à l'original, ou si une piste son est muette.
- **Écart accepté entre la taille annoncée et la taille réelle : 3 %**, arrondi de l'affichage compris. Pour un format dont la taille ne se calcule pas exactement : `gap=30 convert …`.
- Quatre conversions tournent ensemble, dans 3 Go de mémoire (sans limite sur GitHub) : rester sous la 4K, qui en demande 3,5 pour une seule. Des vidéos de 2 secondes suffisent, et gardent l'essai à une minute.
- Ce qu'une ligne ne dit pas a sa fonction, lancée après les conversions : `phone` (10 bits, HDR, image droite et régulière), `again` (une vidéo déjà lue n'est pas convertie), `title` (la transparence d'un ProRes 4444), `full_disk` (un disque de 8 Mo se remplit en route), `long_video` (dix minutes sous la limite de Discord et de WhatsApp, la même lue deux fois, et une vidéo déjà dessous, copiée).
- À la fin, l'essai abîme lui-même un fichier pour prouver qu'il voit un son muet, une autre image et une vidéo coupée.
- `converter.sh --keep DOSSIER` garde les nouveaux fichiers, pour les donner au vrai DaVinci Resolve : [`tools/resolve/README.md`](../../tools/resolve/README.md#contrôler-les-vidéos-converties).

## Convertir avec la vraie carte graphique

GitHub n'a pas de carte graphique : ce script se lance à la main, après un changement de `cards.rs`, de `of_card` ou des encodeurs d'une carte, et pour une nouvelle version de Mesa. L'écran emploie la même carte : ne rien lui demander d'autre pendant ce temps.

```sh
tests/containers/converter-card.sh                 # Mesa de Terra : la carte doit écrire H.264 et H.265
tests/containers/converter-card.sh --mesa fedora   # celui de Fedora : le processeur, sans message d'erreur
journalctl -k --since -10min | grep -iE 'amdgpu|i915|xe '   # rien ne doit s'afficher
```

- Chaque ligne dit qui a converti, et la ressemblance de la pire image, de 0 à 1. `FAIL` : image fausse, mauvaise taille, images perdues, HDR perdu, ou en-tête de fichier qu'un autre lecteur ne comprendrait pas.
- `--mesa none` ne demande rien de précis, seulement des images justes : pour une carte Intel.
- `--in CONTENEUR` emploie un conteneur déjà prêt : si un dépôt ne répond pas.
- **Carte NVIDIA** : aucun conteneur d'ici ne la voit. Sur le PC, avec `pixodrome-converter` et le `ffmpeg` de RPM Fusion installés, lancer `tests/containers/converter-card-inside.sh --card h264,h265` en simple utilisateur. Il n'écrit que dans un dossier de `/var/tmp`, qu'il supprime.

## Paquet RPM local

`packaging/build-rpm.sh [DOSSIER]` construit `pixodrome` et `pixodrome-converter` avec les versions de `Cargo.lock`, dans un conteneur Fedora 44, et les met dans `target/rpm/`. Ils contiennent aussi les changements non validés dans git. Une image avec les outils reste sur la machine (`localhost/pixodrome-rpm-builder:44`). Pour ajouter un fichier à un paquet, ou un paquet : `packaging/pixodrome.spec` ; ceux de `system/` et `system/keys/` entrent seuls dans `pixodrome`. Pour installer par son nom, comme depuis un vrai dépôt : `serve_packages` (`common.sh`).

Un `target/` par copie du dépôt : si deux copies le partagent, cargo peut juger à jour un programme compilé depuis l'autre, et l'essai porte sur le mauvais code (vu le 30/12/2026).
