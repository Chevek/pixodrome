# Terra à la place de RPM Fusion, sauf pour FFmpeg

Terra fournit les pilotes NVIDIA, un Mesa aux codecs complets, Steam et unrar. FFmpeg reste pris dans RPM Fusion *free*, filtré par `includepkgs` : Terra n'a pas de FFmpeg pour Fedora 45, et qualifie son dépôt multimédia d'instable.

## Consequences

- Abandonnés, faute d'équivalent : `libdvdcss`, ACE, LHA, `libva-intel-driver` (anciens Intel), firmwares b43, Broadcom Bluetooth, nouveau et p54.
- `fedora-third-party enable` active deux dépôts RPM Fusion (NVIDIA, Steam) : ils sont désactivés aussitôt.
- Le filtre n'est posé que si aucun autre paquet installé ne vient de RPM Fusion *free* : il bloquerait ses mises à jour, et Terra n'a presque aucun de ces paquets. Un paquet qui sera remplacé, comme Mesa « freeworld », compte aussi. Le dépôt reste alors entier, même une fois ces paquets partis, et le plan le dit.
- À revoir si Terra publie FFmpeg pour toutes les versions visées.
