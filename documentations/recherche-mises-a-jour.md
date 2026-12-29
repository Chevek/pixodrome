# Recherche : mises à jour vues par le bureau, options écartées, mesures

Les preuves derrière l'ADR 0010 et la mise à jour préalable. À lire pour la vérification quotidienne (étape 6 de la feuille de route), pour rouvrir une option écartée, ou pour retrouver une mesure de la compilation du module NVIDIA. **Comment la mise à jour préalable marche, avec les pièges de DNF, est dans `mises-a-jour.md`**, pas ici.

Recherche du 27/12/2026, avec son niveau de preuve :

- **[essai]** : exécuté dans des conteneurs Fedora 44 et 45, même résultat sur les deux.
- **[PC]** : lu sans root sur un PC AMD, Fedora 45 GNOME.
- **[code]** : lu dans le code source de la version livrée, non exécuté.
- **[déduit]** : conclusion tirée des points précédents.

Versions : dnf5 5.4.10.0, PackageKit 1.4.1, Plasma Discover 6.8.4, Flatpak 1.18.6, GNOME Software 50.4 (Fedora 44) et 51.1 (Fedora 45). Toujours celles des dépôts le 28/12/2026.

## Que voient GNOME Software et Discover ?

| Cas | DNF | GNOME Software (dnf5daemon) | Discover (PackageKit) |
|---|---|---|---|
| Noyau d'un dépôt activé (Fedora, COPR CachyOS) | Proposé | Proposé, noyé dans « Mises à jour du système » | Proposé, noyé dans « Mise à niveau du système » |
| Noyau verrouillé | **Rien** | **Rien** | **Rien** |
| Paquet exclu par `excludepkgs` | Rien | Rien | Rien |
| Paquet qui exige le noyau verrouillé | Annoncé puis sauté, avec explication | Non vérifié | Sauté sans explication |
| Module et pilote d'une image OCI | Rien | Rien | Rien |

Les colonnes viennent de `check-upgrade`, `dnf5daemon-client` et `pkcon` [essai]. Les fenêtres elles-mêmes n'ont pas été ouvertes, et leurs libellés sont traduits du code. La cause est commune aux trois, dans [libdnf5](https://github.com/rpm-software-management/dnf5/blob/5.4.10.0/libdnf5/rpm/package_sack.cpp) : un verrou exclut les autres versions, sans que rien ne le dise. `--setopt=disable_excludes='*'` les montre.

**Conséquence de sécurité** : entre le 27/11 et le 25/12/2026, Fedora 45 a publié six noyaux stables, dont cinq mises à jour de sécurité ([Bodhi](https://bodhi.fedoraproject.org/updates/?packages=kernel&releases=F45)). Avec le verrou du pilote signé, l'utilisateur voit « Le système est à jour » alors qu'il manque ces correctifs. L'image d'Universal Blue suit vite : noyau 7.3.11 stable le 25/12 à 1 h UTC, image créée le même jour à 15 h 54 UTC (un seul relevé).

### GNOME Software

**Il n'utilise plus PackageKit sur Fedora** : `packagekit 0`, `dnf5 1` ([spec](https://src.fedoraproject.org/rpms/gnome-software/blob/f45/f/gnome-software.spec)), avec un [greffon de Fedora](https://src.fedoraproject.org/rpms/gnome-software/blob/f45/f/0001-dnf5-plugin.patch) qui parle à `dnf5daemon-server`.

- **Dépôts** : tous ceux qui sont activés, COPR et RPM Fusion compris [PC].
- **Mise à jour** : tout ou rien, hors ligne. Il autorise le retrait de paquets pour résoudre un conflit (`allow_erasing`), contrairement à `dnf upgrade` [code].
- **Rythme** ([code](https://gitlab.gnome.org/GNOME/gnome-software/-/blob/gnome-51/src/gs-update-monitor.c)) : une vérification par jour, sauf batterie faible. Téléchargement d'office s'il y a une mise à jour critique, ou après 14 jours. Notification au plus quotidienne si elle est critique, tous les 3 jours sinon. L'installation demande toujours l'utilisateur ; les Flatpak s'installent seuls.

### Discover

Il passe par PackageKit, dont le moteur est libdnf5 : mêmes dépôts, mêmes verrous. Aucune différence entre Fedora 44 et 45 ([spec](https://src.fedoraproject.org/rpms/plasma-discover/blob/f45/f/plasma-discover.spec)).

- **Hors ligne par défaut** : `/etc/xdg/discoverrc` contient `UseOfflineUpdates=true`. L'utilisateur peut choisir « Immédiatement ».
- **DiscoverNotifier** ([code](https://invent.kde.org/plasma/discover/-/blob/v6.8.4/notifier/DiscoverNotifier.cpp)) : actualise 5 minutes après l'ouverture de session, puis toutes les 12 h. Notification quotidienne, hebdomadaire, mensuelle ou jamais. Mode automatique désactivé par défaut ; il prépare après une minute d'inactivité.
- **Échec au redémarrage** : une notification permanente propose « Réparer » ([code](https://invent.kde.org/plasma/discover/-/blob/v6.8.4/libdiscover/backends/PackageKitBackend/PackageKitNotifier.cpp)), seulement pour PackageKit.

## La vérification quotidienne, à écrire

Décidée par l'ADR 0010 : limitée à ce que ces outils ne voient pas. Forme proposée, pas encore validée :

- Minuterie systemd **de session**, sans root : `pixodrome-nvidia-signed check` répond déjà ainsi (codes dans l'en-tête du script). `ConditionPathExists=/var/lib/pixodrome/nvidia-signed` la rend muette pour les autres.
- Codes 11 (pas de réseau) et 12 (incomparable) : silence, puis avertissement si aucune vérification n'aboutit pendant une semaine environ.
- La notification ouvre Pixodrome, qui applique `update` par l'assistant : un seul chemin d'élévation (ADR 0002).
- Séparer deux cas : « nouveau noyau prêt » et « Fedora a un noyau plus récent, l'image pas encore ». Dire si l'écart contient un correctif de sécurité.
- La même vérification servira au noyau OGC.

## Options écartées

**Préparer la mise à jour autrement qu'avec `dnf upgrade --offline`**

| Moyen | Pourquoi non |
|---|---|
| D-Bus `dnf5daemon-server` | Absent d'office sur KDE [déduit]. Écrit au même endroit que la commande |
| PackageKit | GNOME Software de Fedora ne s'en sert plus ; état séparé |
| `dnf5 system-upgrade` | Change de version de Fedora |

**Publier le pilote signé dans un dépôt RPM.** Les deux bureaux le verraient, mais :

- un COPR n'accepte que les [licences admises par Fedora](https://docs.copr.fedorainfracloud.org/user_documentation.html), ce qui exclut le pilote NVIDIA, et un module reconstruit ne porterait pas la clé reconnue, celle d'Universal Blue ;
- aucun paquet NVIDIA ni noyau dans les COPR `ublue-os/akmods`, `bazzite` et `staging` ; le noyau OGC est aussi publié en [images OCI](https://github.com/OpenGamingCollective/kernel-packages) ;
- héberger soi-même une copie demande le droit de redistribuer, une clé à protéger et une reconstruction quotidienne. Et sans verrou, Fedora livrerait un noyau avant son module.

À rouvrir seulement si Universal Blue ou OGC publie un vrai dépôt DNF.

**Reprendre `maj-hors-ligne`**, projet privé du mainteneur, lu et jamais lancé : doublon avec Software et Discover, conflit sur `/system-update` avec KDE, deux fenêtres de plus à traduire. Idées à garder pour la vérification quotidienne : nouvel essai sans réseau, rien sur une connexion limitée, notification remplacée plutôt qu'empilée, avis de sécurité en tête. À éviter : dépendre du contrôle de connexion de NetworkManager, cacher les erreurs des dépôts tiers.

## Compiler le module NVIDIA avant le redémarrage : mesures

Prototype du ticket nº 91, le 27/12/2026, en conteneur, avec `akmods` 0.6.2-14. Sans vraie carte NVIDIA. Le noyau en cours et le noyau par défaut étaient simulés, l'ancien pilote fait de paquets vides avec un vrai module ; noyaux, pilotes et sources neufs venaient des vrais dépôts.

| Pilote | Noyau par défaut | Fedora 44 et 45 |
|---|---|---|
| 620.73.04 vers 620.85.02 | Fedora, 6.19.10 (44) ou 7.2.11 (45) vers 7.3.11 | Réussi |
| 620.73.04 vers 620.85.02 | CachyOS, 7.3.10 vers 7.4.0 | Réussi |
| 580.196.07 vers 580.196.11 | Fedora, mêmes versions | Réussi |
| 580.196.07 vers 580.196.11 | CachyOS LTS, 6.18.69 vers 6.18.70 | Réussi |
| 580.196.07 vers 580.196.11 | CachyOS, 7.3.10 vers 7.4.0 | **Ne compile pas pour 7.4.0** ; réussi sans ce noyau |

Le dernier cas est réel : `drm/drm_fb_helper.h` absent, fonctions `reset` retirées. Avec cette série, seul CachyOS LTS est donc proposé. Le noyau Fedora aura sans doute le même problème en passant à 7.4 [déduit].

Les modules installés sont identiques, octet par octet, à ceux compilés avant, et `akmods` ne recompile rien. Repris avec le vrai assistant le 28/12/2026 (`tests/containers/nvidia-update.sh`), puis avec un vrai redémarrage en machine virtuelle (essais T et U de `essai-machine-virtuelle.md`).

Durée et place, sur un PC à 32 processeurs logiques occupé par d'autres essais. `system/pixodrome-build-place` et `system/pixodrome-module-build` comptent la place d'après ces chiffres, avec une marge :

| | Série actuelle | Série 580 |
|---|---|---|
| Par noyau, 32 processeurs | 29 à 36 s | 33 à 37 s |
| Par noyau, limité à 4 processeurs | 85 s | 50 s |
| Place dans `/tmp` pendant la compilation | environ 0,8 Go | environ 2,8 Go |
| Paquet du module, par noyau | 10 Mo | 86 Mo |
| Source du pilote, téléchargée deux fois | 25 Mo | 397 Mo |

Les en-têtes d'un noyau Fedora prennent 250 Mo. Sans compilation d'avance, `akmods.service` compilait au démarrage, avant l'écran de connexion : 87 s. En échec, il réessaie à chaque démarrage : 20 à 40 s de plus.

Codes d'`akmodsbuild` : 1, le code ne se compile pas ; 2, pas d'en-têtes ; 11, il manque un paquet pour compiler. Installer `akmods` sans les en-têtes d'un noyau Fedora amène ceux du noyau de débogage (`kernel-debug-devel`), ou, avec le COPR de CachyOS et sans `kernel-devel-matched` de Fedora, ceux de `kernel-cachyos-server`.

## Reste à essayer

- Les fenêtres de Software et de Discover avec un noyau verrouillé, et avec un paquet qui l'exige.
- Un vrai noyau avec les paquets verrouillés d'Universal Blue, sur une carte NVIDIA.

Ce qui n'est pas essayé dans la mise à jour préalable elle-même, dont la coupure de courant : `reste-a-verifier.md`.
