# Fedora, dépôts et pilotes

État au 24/12/2026. « Constaté » : observé sur Fedora 45, ou par simulation DNF. « Documenté » : tiré de la source officielle. Aucune installation n'a encore été exécutée par le projet.

## Constaté (DNF 5.4.10)

- `dnf groupupdate` et `dnf config-manager --enable` n'existent plus.
- **Mesa de Terra** : `dnf install` garde celui de Fedora ; il faut `--from-repo=terra-mesa --allowerasing`, qui retire aussi les paquets `-freeworld`.
- **NVIDIA de Terra** : `akmod-nvidia` et `nvidia-driver`, ou `akmod-nvidia-580xx` et `nvidia-driver-580xx`. La transaction se résout sans RPM Fusion.
- **FFmpeg de RPM Fusion** : `ffmpeg`, `ffmpeg-libs`, `libavdevice`, `x264-libs`, `x265-libs` et `vvenc-libs` suffisent.
- Déjà dans Fedora : `libva-nvidia-driver`, `libva-intel-media-driver`, `gstreamer1-plugin-libav`.
- `p7zip` est remplacé par `7zip` ; `mozilla-fira*` ne correspond à aucun paquet.

## Documenté

- **NVIDIA** : attendre la compilation du module (jusqu'à 5 min) avant de redémarrer ; `modinfo -F version nvidia` doit répondre.
- **Séries NVIDIA** : `580xx` pour Maxwell et Pascal. Le guide RPM Fusion est ambigu sur Pascal : trancher avec la liste officielle des puces, par identifiant PCI.
- **LACT** : COPR `ilyaz/LACT`, puis activer `lactd`.

## Vérifications sans root

Constaté le 24 décembre 2026 sur Fedora 45 (GNOME, AMD).

- `dnf`, même pour lire, écrit un journal dans `~/.local/state` : préférer `rpm` dans une vérification.
- `rpm -q --qf '%{vendor}'` distingue le Mesa de Terra (`Terra`) de celui de Fedora (`Fedora Project`).
- Illisibles sans root : `/boot/loader/entries`, `/etc/pki/akmods/certs` (d'après le paquet `akmods`), les clés de `sbctl` (mode 0400, d'après sa source 0.18). `/boot`, `mokutil --db` et `mokutil --sb-state` sont lisibles.
- `skopeo inspect` liste toutes les étiquettes de l'image, 6 à 11 s ; avec `--no-tags`, 1 s.

## À tester

- Machine qui utilise déjà RPM Fusion : le filtre `includepkgs` bloque les mises à jour de ses autres paquets.
- Installateur des polices Microsoft.
- Activation d'une extension GNOME juste après son installation : échec signalé par l'ancien script.
- Fichier modifié par `dnf config-manager setopt` pour `max_parallel_downloads` et `countme`, dont dépend `check`.
- `mokutil --import` sans terminal.

## Sources

- https://docs.terrapkg.com/usage/installing
- https://rpmfusion.org/Howto/Multimedia et https://rpmfusion.org/Howto/NVIDIA
- https://download.nvidia.com/XFree86/Linux-x86_64/620.85.02/README/supportedchips.html
- https://copr.fedorainfracloud.org/coprs/ilyaz/LACT/
