# Essai du moteur sur un vrai PC

Un seul essai sur un vrai PC à ce jour, le 24/12/2026 : un PC AMD, Fedora 45 GNOME, sans root.

```bash
cargo run --locked -q -p pixodrome-cli -- plan --catalogue modifications.toml
```

Aucune commande `commands` du catalogue n'a été exécutée.

## Détections

Le mainteneur a confirmé les 14 détections affichées ce jour-là. `gpu-intel-opencl`, ajoutée ensuite, répond non : il n'y a pas de carte Intel. `setup-mode`, ajoutée le 25/12/2026, se lit aussi sans root.

## États

43 états, comparés à d'autres sources que les vérifications : fichiers installés, `flatpak list`, `fc-list`, services actifs, extensions actives, propriétaire des paquets. Le mainteneur les a confirmés le 24/12/2026.

| État annoncé | Nombre | Réalité |
|---|---|---|
| Déjà faite | 29 | D'accord, avec les réserves ci-dessous |
| À faire | 13 | D'accord. `system-up-to-date`, sans vérification, a été retirée depuis : l'avertissement avant la confirmation dit mieux la même chose ; à `extra-fonts` et `coding-fonts` ne manquent qu'Overpass et Red Hat Mono |
| Indéterminée | 1 | `eac-boot-entry` : root nécessaire. À faire en réalité : le mainteneur a constaté en root que le fichier de l'entrée n'existe pas |

Un état était faux avant correction : **LACT**, annoncé « à faire » alors qu'il est installé et actif. L'ancien script installe `lact-libadwaita`, qui fournit `lact` mais entre en conflit avec le paquet du même nom : la commande du catalogue échouerait sans doute (déduit des métadonnées du paquet, non exécuté). Depuis le ticket 13, ce paquet ne compte plus comme « déjà faite » : c'est un reste, que LACT remplace. L'échec de l'ancienne commande est confirmé en conteneur (Fedora 45, 24/12/2026).

Autres vérifications corrigées, justes sur ce PC mais trop laxistes ailleurs :

- `countme=false` et `max_parallel_downloads=1` passaient pour « déjà faite » ;
- une extension GNOME installée mais inactive, ROCm sans les groupes `render` et `video`, FFmpeg sans les modules GStreamer, un pilote Vulkan d'une autre source que Terra : de même ;
- le pilote signé de l'autre série (`open` ou `lts`) passait pour le bon après un changement de carte.

Réserves, non corrigées : « déjà faite » ne contrôle pas les réglages des dépôts. Sur ce PC, `max_parallel_downloads` vaut 10 au lieu de 20, ce qui est accepté comme un choix de l'utilisateur. De même, `terra` ne contrôle pas `excludepkgs`. RPM Fusion n'y a pas le filtre `includepkgs` : c'est voulu depuis le ticket 15, car d'autres paquets viennent de ce dépôt. `multimedia-codecs` ne redevient « à faire » que si ce filtre bloque leurs mises à jour.

Second lancement le même jour, après la revue finale : mêmes détections, mêmes modifications retenues, dans le même ordre. Aucun des 43 états n'a changé. Trois s'y ajoutent, car une modification qui ne convient pas à la machine est désormais vérifiée si elle en exclut une qui convient, ici l'entrée EAC : `nvidia-driver` et `nvidia-driver-580xx` à faire, `secure-boot-mok` indéterminée (root nécessaire).

## Restes

Lancement du 24/12/2026 sur le même PC, sans root. Cinq des six restes seulement signalés sont annoncés, ce que confirment `rpm -qa`, `flatpak list` et le contenu de `/etc/dconf/db/local.d` : extensions GNOME activées pour tous, Font Downloader, `unace`, `lha` et firmwares. DaVinci Helper n'apparaît pas : ni son paquet ni son COPR ne sont là.

Troisième lancement le même jour, avec les restes remplacés par une modification : Mesa « freeworld », présent en 64 et 32 bits, est annoncé comme remplacé par `amd-codecs`. `lact-libadwaita` n'apparaît pas : `lact` l'a déjà remplacé. Les deux remplacements sont essayés en conteneur, avec une carte AMD simulée : voir `fedora.md`.

Quatrième lancement le même jour, avec les restes qui ont leurs propres commandes : `gpu-intel` répond non, et `intel-media-driver` et `libva-intel-driver`, présents en 64 bits d'après `rpm -qa`, sont annoncés comme retirés. `libva-intel-media-driver`, de Fedora, n'est pas cité. `kernel-cachyos-headers` n'apparaît pas : il a déjà été remplacé. Aucune de ces commandes n'a été exécutée sur le PC ; leurs essais en conteneur sont dans `fedora.md`.

Cinquième lancement le même jour, avec le reste `rpmfusion-free-packages` : annoncé, dépôt entier, et `multimedia-codecs` reste déjà faite.

Le paquet `dvb-firmware` de Fedora n'est pas un reste : celui du dépôt *tainted* de RPM Fusion s'appelle `dvb-firmware-nonfree` (`dnf repoquery` sur Fedora 44 et 45, le même jour).

Sixième lancement le même jour, avec des vérifications qui distinguent « absent » de « sans réponse » : les neuf mêmes restes sont annoncés. DaVinci Helper et `lact-libadwaita` restent absents.

Une vérification ne doit pas dire « absent » quand elle n'a pas pu répondre. Sans sa base, `rpm -q` échoue comme pour un paquet absent et `rpm -qa` réussit sans rien dire ; `flatpak info` échoue de même si le dépôt Flatpak est illisible. Chaque vérification demande donc d'abord `rpm -q rpm`, toujours installé. Vérifié le 24/12/2026 dans des conteneurs Fedora 44 et 45 (`tests/containers/leftovers.sh`, cas `no_answer`) : base RPM déplacée, puis commande `rpm` absente, les onze restes qui en dépendent sont indéterminés, aucune commande propre n'est prévue, et LACT et Mesa sont annoncés comme remplacés s'ils sont là. L'erreur de `flatpak list` n'est constatée que sur le PC, avec un dépôt factice illisible.

### Pilote NVIDIA de RPM Fusion

Noms contrôlés le 24/12/2026 avec `dnf repoquery` pour Fedora 44 et 45. Les paquets `xorg-x11-drv-nvidia`, `-580xx`, `-470xx` et `-390xx` n'existent que dans RPM Fusion *nonfree* : ni dans Fedora, ni dans le dépôt NVIDIA de Terra, ni dans les quatre images d'Universal Blue (`open` et `lts`, `main-44` et `main-45`). En revanche :

- `akmod-nvidia` et `akmod-nvidia-580xx` portent le même nom chez Terra ;
- `xorg-x11-drv-nvidia-cuda`, de RPM Fusion, fournit `nvidia-driver`, le nom du pilote de Terra : une recherche par `--whatprovides` les confondrait.

Vérifié le même jour dans des conteneurs Fedora 44 et 45, avec la vraie base RPM : la vérification `nvidia-rpmfusion` répond oui avec les paquets de RPM Fusion des quatre séries, non avec ceux de Terra des deux séries et non sans pilote. Les paquets étaient seulement inscrits dans la base (`rpm --justdb`), à la main, sans script dans le dépôt, et le plan n'a pas été lancé avec eux. Non vérifié sur une vraie carte. Depuis, le plan a été lancé dans ces conteneurs avec les vrais paquets, séries actuelle et 580, avant et après leur remplacement : voir `fedora.md`.

## Rien n'a été modifié

Relevé juste avant et juste après deux lancements (texte et JSON) : identique.

- Paquets RPM (version et date d'installation), applications et dépôts Flatpak.
- `/etc` : contenu de 2 560 fichiers ; droits, propriétaire, taille et dates des 4 241 entrées visibles, dont `/etc/yum.repos.d`.
- Non lisible sans root, donc non comparé : le contenu de 52 fichiers de `/etc` (mots de passe, clés, connexions réseau, CUPS…), dont les dates et la taille n'ont pas changé, et 24 dossiers (`sudoers.d`, `polkit-1/rules.d`, `firewalld`, `grub.d`, `audit`…).

## Reste à vérifier

- **Restes** : DaVinci Helper présent : simulé seulement.
- **Fedora 44** : essayé en machine virtuelle avec KDE et GNOME, voir `essai-machine-virtuelle.md`. Reste un vrai PC, et la lecture de clés MOK ajoutées, sans root.
- **NVIDIA** : séries, pilotes installés, dont celui de RPM Fusion, `pixodrome-nvidia-signed check` avec un pilote en place, ordinateur portable à deux cartes, deux cartes NVIDIA de séries différentes.
- **Intel** : `gpu-intel`, `gpu-intel-recent`, `gpu-intel-opencl`, IOMMU inactive.
- **KDE** : essayé en machine virtuelle, sur Fedora 44 et 45. Reste l'installation de `kde-connect`, que ces essais n'ont pas eu à faire.
- **Secure Boot actif** : essayé en machine virtuelle, pas avec un vrai firmware.
- **Simulés seulement** : clé MOK inconnue (dont le choix de « Protected Games » avec elle), processeur x86-64-v2, système sans Btrfs.

## Paquet RPM local

Vérifié le 25/12/2026 dans des conteneurs Fedora 44 et 45 (`tests/containers/package.sh`), avec le même fichier RPM, construit sur Fedora 44 avec Rust 1.100.1 :

- il s'installe avec `libdnf5-plugin-actions` 5.4.10 sur Fedora 44, et `pixodrome-cli plan` lit le catalogue installé ;
- ses fichiers appartiennent à root et ne sont modifiables que par root ;
- son retrait ne laisse aucun de ses fichiers.

Mise à jour vérifiée le 27/12/2026 de la même façon, avec `dnf upgrade`. L'ancien paquet est construit pour l'essai à partir des mêmes sources, avec un autre catalogue et un script de plus ; son numéro de version est le même, seule sa date de construction est plus ancienne :

- il ne reste que les fichiers du nouveau paquet, sans ancien script ni copie `.rpmsave` ou `.rpmnew` ;
- `pixodrome.actions`, qui contrôle les transactions DNF, est remplacé même s'il a été modifié à la main ;
- les journaux de `/var/log/pixodrome` sont gardés, et le plan fonctionne encore.

Rappel des choix retenus, vérifié le 27/12/2026 de la même façon, avec les fichiers de configuration de bash fournis par Fedora et un `resume.json` écrit par l'essai :

- un terminal interactif l'affiche une seule fois, shell de connexion ou non, et par `ssh` aussi ;
- rien chez un autre utilisateur, ni pour `scp`, ni pour une commande lancée par `ssh`, ni pour un script.

`tests/containers/apply.sh` vérifie le même jour, sur les deux versions, que ce fichier est écrit avant le redémarrage, pour l'utilisateur seul et sans le code MOK. Simulée seulement : la reprise. Non essayé : le rappel après un vrai redémarrage, dans Ptyxis et Konsole.

Le bureau était simulé par `XDG_CURRENT_DESKTOP`. L'installation est aussi essayée dans de vraies sessions en machine virtuelle. Non essayé : une mise à jour pendant une application, ou depuis un dépôt. Le paquet n'est pas signé : DNF avertit qu'il n'a pas vérifié sa signature.

## Application d'un plan

Vérifié le 25/12/2026 dans des conteneurs Fedora 44 et 45 (`tests/containers/apply.sh`), avec le RPM installé, le vrai assistant, le vrai `pkexec` de polkit 127 et un petit catalogue sans danger mis à la place de l'installé :

- `apply` ne lance rien sans réponse, ni sans authentification, même avec `--yes` ;
- les commandes s'exécutent en root, sans rien de l'environnement de l'utilisateur sauf son nom, et DNF installe un paquet ;
- les vérifications ont les droits de l'utilisateur, sauf celles qui demandent root ;
- dans un terminal, `pkexec` demande lui-même le mot de passe : une fois par application, et de nouveau à la suivante ;
- un échec fait sauter ce qui en dépend et rien d'autre, le bilan reprend les derniers messages de la commande, et le code de sortie le dit ;
- relancé, `apply` ne reprend que ce qui reste à faire, et ce que seul root peut vérifier ;
- lancé par root, ou avec autre chose qu'un identifiant, l'assistant refuse sans rien exécuter ;
- il refuse aussi, avant toute commande, une liste en double, dans le mauvais ordre, sans un prérequis, ou qui ne convient pas à la machine ;
- le bureau vient de la session : si elle est ouverte sur KDE, une modification pour GNOME est refusée, même quand l'interface annonce GNOME ;
- le journal de `/var/log/pixodrome/` a les commandes, leur sortie, les durées et le bilan ; root seul peut le lire, et sa copie n'est lisible que par l'utilisateur ;
- l'assistant tué en pleine commande laisse les deux, jusqu'à la dernière ligne ;
- dix journaux restent après plus de douze applications ;
- si `/var/log/pixodrome` est un lien symbolique, la liste est refusée ;
- le retrait du RPM supprime les journaux, pas les copies de l'utilisateur.

Ajouté le même jour, sur les deux versions :

- la recherche des mises à jour système répond pour un utilisateur ordinaire (`dnf -q -y check-upgrade` ; la recherche actuelle est essayée par `tests/containers/update.sh`) ;
- une demande que seul le redémarrage applique est annoncée comme telle, et un processus `akmods` factice resté en arrière-plan finit avant le bilan ;
- le redémarrage n'est demandé à `systemctl`, remplacé par un faux, qu'après une réponse ;
- l'umask, les limites, la minuterie, les signaux ignorés ou bloqués et les processeurs imposés par l'utilisateur n'atteignent pas les commandes root (cas `inherited`). Sans cela, l'assistant recevait tout, et un `SIGCHLD` ignoré suffisait à le faire refuser la liste. Un conteneur sans root interdit de rétablir une limite « hard », la priorité, l'ordonnancement ou le score OOM : essayé à la main, sans script dans le dépôt, en machine virtuelle Fedora 44 et 45 (Cloud, SELinux actif) avec le vrai `pkexec`, tout est rétabli ;
- un redémarrage refusé est rappelé par `plan`, sans root, puis proposé de nouveau par `apply` même s'il n'y a rien à appliquer. Il est noté même si l'assistant est tué avant le bilan, et plus rien n'est rappelé après le redémarrage du conteneur. Non essayé : un vrai redémarrage ;
- le code MOK, avec un faux `mokutil` : voir « Le code tiré par Pixodrome » dans `secure-boot-eac.md`.

L'attente de la compilation est aussi essayée le même jour avec un vrai systemd en conteneur (44 et 45) et un faux service `akmods@` : elle voit la tâche dès sa mise en file, attend sa fin et reconnaît un échec (à la main, sans script dans le dépôt). `akmods` 0.6.2 lance ce service sans attendre à chaque nouveau noyau. Non essayé : une vraie compilation, un vrai redémarrage.

`pkexec` efface `XDG_CURRENT_DESKTOP`. L'assistant le lit dans l'environnement du premier processus de la session graphique, l'enfant du processus « leader » de `logind`, lancé par le gestionnaire de connexion. La propriété `Desktop` de `logind` ne suffit pas : elle est vide avec GDM 51.2 (constaté sur Fedora 45 le 25/12/2026, où cet environnement contient bien `GNOME`). Plasma Login Manager 6.8.4 procède de la même façon, lu dans son code et non essayé. Un shell de connexion peut y passer : un fichier de démarrage de l'utilisateur qui changerait cette variable serait cru.

Dans le conteneur, `runuser` joue le gestionnaire de connexion. Une session ouverte dans une console, sans gestionnaire de connexion, est refusée : `unsupported-desktop`.

`setpriv` vient du paquet `util-linux`, absent des images de base : le RPM l'exige.

Un disque plein pour les journaux est simulé seulement.

Un second catalogue y essaie le contrôle des transactions DNF : voir `fedora.md`.

Non essayé : la fenêtre de mot de passe de GNOME et de KDE, SELinux (il pourrait aussi gêner la lecture du bureau), une vraie session, et la plupart des commandes du vrai catalogue par `apply`. Seules y passent celles de `gsconnect`, `appindicator` et `caffeine` (`tests/containers/gnome-extensions.sh`, voir `fedora.md`). `tests/containers/leftovers.sh` en exécute d'autres pour de vrai, mais imite l'assistant : mêmes commandes, même entrée et même contrôle de DNF, sans `pkexec`, ni validation de la liste, ni bilan.

### Arrêt en cours d'application

Vérifié le 25/12/2026 dans des conteneurs Fedora 44 (systemd 259.10) et 45 (systemd 262.2), où systemd, logind et polkit fonctionnent vraiment (`tests/containers/stop.sh`). Pendant qu'une modification installe un paquet avec DNF :

- Ctrl+C, terminal fermé, interface tuée par SIGKILL ou session de bureau terminée : la modification se finit, la suivante ne démarre pas ;
- une seconde application est refusée ;
- logind refuse la veille à root et l'extinction à l'utilisateur ; `systemctl poweroff --check-inhibitors=yes` la refuse aussi à root. Le blocage disparaît avec l'assistant, même tué ;
- si le blocage est refusé (`systemd-inhibit` remplacé par un échec), l'application avertit et continue. Sans logind du tout, la liste est refusée avant toute commande, car le bureau reste inconnu.

Ce que ces essais ont appris :

- fermer un terminal n'envoie pas toujours de signal à la commande : sous `su` ou `runuser`, elle continue. `pixodrome-cli` surveille donc aussi la fermeture du terminal ;
- Ctrl+C pendant la question de `pkexec` laisse le terminal sans affichage de la frappe : `pixodrome-cli` le rétablit ;
- lancé depuis une application du bureau, `pkexec` place l'assistant dans une session à part : la fin de la session de bureau ne le tue pas. Lancé depuis une session de connexion (console, SSH), il y reste, et `loginctl terminate-user` le tue avec DNF (constaté sur Fedora 45 seulement).

`handle-lid-switch` est bloqué avec la veille, car logind ignore par défaut le blocage de la veille quand on ferme l'écran (`man logind.conf`, non essayé).

Non essayé : une vraie mise en veille ou extinction, la fermeture d'un écran, et ce que GNOME et KDE affichent alors.
