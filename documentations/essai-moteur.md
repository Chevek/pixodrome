# Vérifications et assistant root : ce que les essais ont appris

Les pièges déjà rencontrés, qu'aucune documentation officielle ne dit. À lire avant d'écrire une vérification (`check`) du catalogue, ou de toucher au lancement, à l'arrêt ou aux droits de l'assistant root.

Ailleurs : les champs du catalogue sont expliqués en tête de `modifications.toml`, le comportement de l'assistant dans [`docs/evenements-json.md`](../docs/evenements-json.md), ce qui n'est pas encore essayé dans [`reste-a-verifier.md`](reste-a-verifier.md).

## Écrire une vérification

**Ne jamais répondre « absent » quand on n'a pas pu lire.** Sans sa base, `rpm -q` échoue comme pour un paquet absent, et `rpm -qa` réussit sans rien dire. `flatpak info` échoue de même si le dépôt Flatpak est illisible. Chaque reste cherché avec RPM commence donc par `rpm -q rpm || exit 126`, car ce paquet est toujours installé, ou rend 126 si `rpm -qa` ne liste rien. Vérifié le 24/12/2026 en conteneur, Fedora 44 et 45 (`tests/containers/leftovers.sh`, cas `no_answer`). L'erreur de Flatpak n'est constatée que sur un PC, avec un dépôt factice illisible.

**Écrire la vérification d'une entrée qui a un `role` pour deux lecteurs.** Le plan la lance avec les droits de l'utilisateur, l'assistant root avec les siens, juste avant d'accepter la liste. Elle ne doit donc rien écrire hors d'un dossier temporaire, ni dépendre de la session ou du dossier personnel. Lancée en root, elle ne peut pas être faussée par un programme de l'utilisateur.

**Ne pas se contenter d'un indice.** Ces cas passaient à tort pour « déjà fait » :

- `countme=false` et `max_parallel_downloads=1`, car seul le nom du réglage était cherché ;
- une extension GNOME installée mais inactive ;
- ROCm sans les groupes `render` et `video` ; FFmpeg sans les modules GStreamer ;
- un pilote Vulkan d'une autre source que Terra ;
- l'`unrar` de Fedora, du même nom que celui de Terra, mais qui n'apporte qu'`unrar-free` ;
- le pilote signé de l'autre série, après un changement de carte ;
- `lact-libadwaita`, qui fournit `lact` mais empêche d'installer le paquet de ce nom. C'est maintenant un reste, que LACT remplace.

**Chercher un paquet par son nom, pas par ce qu'il fournit.** `xorg-x11-drv-nvidia-cuda`, de RPM Fusion, fournit `nvidia-driver`, le nom du pilote de Terra : `--whatprovides` les confond. Et `akmod-nvidia` porte le même nom chez les deux. Seuls `xorg-x11-drv-nvidia` et ses variantes `-580xx`, `-470xx` et `-390xx` désignent RPM Fusion à coup sûr (`dnf repoquery`, Fedora 44 et 45, 24/12/2026).

**Ce que « déjà fait » ne contrôle pas, exprès** : un réglage que l'utilisateur a pu choisir. `max_parallel_downloads` est accepté à partir de 4, `terra` ne contrôle pas `excludepkgs`, `archive-formats` ne contrôle pas la priorité de `terra-extras`, et `multimedia-codecs` ne redevient « à faire » que si le filtre `includepkgs` bloque les mises à jour de ses paquets.

## Trouver les bureaux installés

L'assistant ne cherche pas le bureau de la session, que `pkexec` efface : il regarde lesquels sont installés, dans `/usr/share/wayland-sessions` (`crates/engine/src/installed_desktops.rs`, [ADR 0002](../docs/adr/0002-assistant-root-par-identifiants.md)).

- `plasma.desktop` vient de `plasma-workspace`, que KDE sous X11 exige aussi. `gnome.desktop` vient de `gnome-session-wayland-session`, que GDM exige (`dnf repoquery`, Fedora 44 et 45, 31/12/2026).
- `gnome-classic.desktop` ne compte pas : seul `gnome.desktop` dit que GNOME est installé.
- Dans un conteneur sans bureau, créer ce fichier, même vide, suffit à essayer une modification GNOME ou KDE.

## Ne rien hériter de l'utilisateur

`pkexec` transmet à l'assistant l'umask, les limites, la minuterie, les signaux ignorés ou bloqués et les processeurs imposés. Un `SIGCHLD` ignoré suffisait à lui faire refuser la liste. `crates/application/src/inherited.rs` rétablit tout, et `tests/containers/apply.sh` l'essaie. Un conteneur sans root interdit de rétablir une limite « hard », la priorité, l'ordonnancement ou le score OOM : essayé à la main le 25/12/2026 en machine virtuelle Fedora 44 et 45, SELinux actif, avec le vrai `pkexec`, tout est rétabli.

## Arrêt et perte du terminal

Pendant une application, `Ctrl+C`, le terminal fermé, l'interface tuée, la fin de la session de bureau ou la fermeture forcée d'une session SSH ont le même effet : la modification en cours se finit, la suivante ne démarre pas (`tests/containers/stop.sh`, Fedora 44 et 45, 25/12/2026 ; session SSH, Fedora 44, 31/12/2026). Quatre pièges :

- Fermer un terminal n'envoie pas toujours de signal : sous `su` ou `runuser`, la commande continue. `pixodrome-cli` surveille donc aussi la fermeture du terminal.
- `Ctrl+C` pendant la question de `pkexec` laisse le terminal sans affichage de la frappe : `pixodrome-cli` le rétablit.
- Ce même `Ctrl+C` arrive aussi à `pixodrome-cli`, parfois juste après la fin de `pkexec`. Comme plus rien n'était à arrêter, il le tuait avant « Nothing was changed. » : 42 fois sur 12 000 en conteneur, avec un faux `pkexec`, et aucune sur 6 000 depuis la correction (30/12/2026, `Pkexec::follow`). `runuser` écrit alors « Interrupt » : la commande est morte, pas bloquée.
- `pkexec` laisse l'assistant dans la session de la console ou de SSH qui le lance : `loginctl terminate-user` le tuait **avec DNF**, et le paquet n'était pas installé (Fedora 44, 31/12/2026 ; constaté aussi sur Fedora 45). Depuis une application du bureau, il le place dans une session à part.

L'assistant se place donc d'abord dans sa propre unité, `pixodrome-helper-PID.scope` dans `system.slice` (`crates/application/src/own_unit.rs`). Essayé en conteneur sur Fedora 44 (systemd 259.10, dnf5 5.4.10) le 31/12/2026, avec le vrai assistant lancé depuis une vraie session SSH, et `loginctl terminate-user` pendant une transaction DNF : elle se termine, le paquet est entier (`rpm -V`), la modification suivante ne démarre pas. De même sur Fedora 44 et 45 en machine virtuelle, le même jour, avec SELinux actif et sans refus : depuis une vraie console, SSH, et un terminal de GNOME ou de KDE ([essai AE](essai-machine-virtuelle.md#ae-console-ssh-et-xfce)).

- systemd répond avant d'avoir déplacé le processus : attendre que `/proc/PID/cgroup` nomme l'unité.
- Sans cette unité, l'application avertit et continue (`session-not-left`).
- Un programme qu'une modification laisse en arrière-plan, comme `akmods`, garde l'unité ouverte après la fin de l'assistant. D'où un nom par processus.

L'assistant bloque la veille, l'extinction et `handle-lid-switch`. Ce dernier est nécessaire, car logind ignore par défaut le blocage de la veille quand on ferme l'écran (`man logind.conf`, non essayé). Si le blocage est refusé, l'application avertit et continue.

## Attendre `akmods`

`akmods` 0.6.2 lance `akmods@NOYAU.service` à chaque nouveau noyau, sans attendre. L'assistant attend donc la fin de ces tâches avant le bilan. Essayé à la main le 25/12/2026 avec un vrai systemd en conteneur et un faux service : il voit la tâche dès sa mise en file, et reconnaît un échec.
