# Terra à la place de RPM Fusion, sauf pour FFmpeg

Terra fournit les pilotes NVIDIA, un Mesa aux codecs complets, Steam et unrar (celui-ci dans son dépôt `terra-extras`, limité à ce paquet). FFmpeg reste pris dans RPM Fusion *free*, filtré par `includepkgs` : Terra n'a pas de FFmpeg pour Fedora 45, et qualifie son dépôt multimédia d'instable.

## Consequences

- Abandonnés, faute d'équivalent : `libdvdcss`, ACE, LHA, `libva-intel-driver` (anciens Intel), firmwares b43, Broadcom Bluetooth, nouveau et p54.
- Fedora propose deux dépôts RPM Fusion (NVIDIA, Steam), actifs si l'utilisateur a accepté ses dépôts tiers : ils sont désactivés. Pixodrome ajoute Flathub lui-même, sans `fedora-third-party enable`, qui les activerait avec Google Chrome et PyCharm.
- Le filtre n'est posé que si aucun autre paquet installé ne vient de RPM Fusion *free* : il bloquerait ses mises à jour, et Terra n'a presque aucun de ces paquets. Un paquet qui sera remplacé, comme Mesa « freeworld », compte aussi. Le dépôt reste alors entier, même une fois ces paquets partis, et le plan le dit.
- À revoir si Terra publie FFmpeg pour toutes les versions visées. Au 28/12/2026, il ne l'a que pour Fedora 44 (`dnf repoquery`).
