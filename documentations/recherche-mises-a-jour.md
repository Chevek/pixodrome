# Mises à jour : système complet, noyau et pilote reconnus par EAC v2

Recherche du 27/12/2026. Chaque point porte son niveau de preuve :

- **[essai]** : exécuté le 27/12/2026 dans des conteneurs Fedora 44 et 45 (podman sans root, systemd actif, petits paquets et dépôts HTTP locaux, faux paquet `kernel-core`). Même résultat sur les deux versions. Le redémarrage était remplacé par `DNF_SYSTEM_UPGRADE_NO_REBOOT=1` et `dnf offline _execute`.
- **[PC]** : lu sans root sur un PC Fedora 45 GNOME, le 27/12/2026.
- **[code]** : lu dans le code source de la version livrée, non exécuté.
- **[déduit]** : conclusion tirée des points précédents.

Versions, identiques sur Fedora 44 et 45 sauf mention : dnf5 5.4.10.0, PackageKit 1.4.1, Plasma Discover 6.8.4, Flatpak 1.18.6 ; GNOME Software 50.4 (F44) et 51.1 (F45).

## Réponses courtes

- **A.** Faisable avec `dnf5 upgrade --offline`, préparé par l'assistant root. Quatre pièges : une préparation PackageKit bloque la nôtre sans erreur, `check-upgrade` peut répondre 100 sans fin, un COPR en panne est ignoré en silence, et l'échec au redémarrage n'est annoncé par personne sur GNOME.
- **B.** L'affirmation est **vraie pour ce que Pixodrome installe aujourd'hui** (noyau verrouillé, module d'une image OCI), **fausse en général** : un noyau d'un dépôt RPM activé est bien proposé et installé par Software et par Discover. KDE est dans le même cas : ce n'est pas un défaut de GNOME Software.
- **Recommandation** : laisser les outils du bureau faire leur travail, et ajouter une vérification quotidienne avec notification pour le seul pilote signé. Ne pas reprendre `maj-hors-ligne` en entier.

## A. Mettre le système à jour avant toute modification

### Quel moyen

| Moyen | Pour | Contre |
|---|---|---|
| `dnf5 upgrade --offline`, puis `dnf5 offline reboot` | Même outil et même contrôle que le reste de Pixodrome ; journal et historique | root, déjà acquis par l'assistant |
| D-Bus `dnf5daemon-server` (`do_transaction`, `offline=true`) | Sans mot de passe pour le groupe `wheel` ; utilisé par GNOME Software | Absent d'office sur KDE [déduit] ; écrit dans le même dossier que la commande |
| PackageKit | Présent sur KDE | GNOME Software de Fedora ne s'en sert plus ; état séparé |
| `dnf5 system-upgrade` | — | Change de version de Fedora : hors sujet |

La mise à jour hors ligne suit la [convention de systemd](https://www.freedesktop.org/software/systemd/man/latest/systemd.offline-updates.html) : un lien `/system-update` désigne l'outil qui doit agir, et les autres doivent s'arrêter sans erreur. **Un seul outil peut donc être armé à la fois.**

### Savoir s'il y a des mises à jour, sans root

`dnf check-upgrade` rend 100 (oui), 0 (non) ou 1 (erreur). Le moteur l'utilise déjà (`crates/application/src/updates.rs`). Limites constatées **[essai]** :

- **Cache périmé** : sans `--refresh`, une version publiée depuis reste invisible, avec le code 0 ou une ancienne liste. Le cache vaut 6 h pour `updates` [PC]. Sans cache à lui, l'utilisateur reçoit celui de root. Il faut donc `--refresh`.
- **Première recherche d'un utilisateur** : sans listes à lui, DNF copie celles de root, quel que soit leur âge et **malgré `--refresh`**. Le code est 0 alors que des mises à jour attendent ; la deuxième recherche les voit. `--setopt=system_cachedir=/nonexistent` évite la copie [essai, Fedora 44 et 45, dnf5 5.4.10.0, 28/12/2026].
- **Réseau absent** : avec `--refresh`, code 1. Sans `--refresh` et avec un cache valide, DNF répond comme si de rien n'était.
- **Dépôt tiers en panne** : avec `skip_if_unavailable=True`, présent dans les fichiers COPR [PC], le dépôt est ignoré et le code reste 0 ; avec `-q`, aucun message. `--setopt='*.skip_if_unavailable=0'` rend alors 1. Les dépôts Fedora sont stricts.
- **`--json` rend 0 même s'il y a des mises à jour** : lire la liste, pas le code.
- **Réponse 100 sans fin** : un paquet dont la mise à jour exige une dépendance bloquée (par exemple un noyau verrouillé) est annoncé par `check-upgrade`, mais sauté par `upgrade`. Exiger « code 0 » enfermerait l'utilisateur. Quand il n'y a rien à faire, `dnf upgrade --offline -y` rend 0 sans créer d'état : c'est ce signal qui doit lever l'exigence.
- **Paquets verrouillés** : invisibles (voir B). `--setopt=disable_excludes='*'` les montre.

Complété le 27/12/2026 **[essai]**, dnf5 5.4.10.0, pour l'exigence de mise à jour :

- **`dnf upgrade --assumeno` répond sans root** : 0 et « Nothing to do » s'il ne reste que des paquets impossibles à installer, 1 et « Operation aborted by the user. » sur la sortie d'erreur s'il y a quelque chose à faire. L'exigence se lève donc sans mot de passe.
- **`dnf` nomme dans son journal chaque dépôt sauté**, même avec `-q` : `Error loading repo "ID"`. `--setopt=logdir=DOSSIER` met ce journal ailleurs. Sa sortie normale n'a que le nom du dépôt, coupé.
- `skip_if_unavailable=True` est le réglage général de Fedora (`20-fedora-defaults.conf`) ; ses fichiers `fedora` et `updates` le remettent à `False`. Un `--setopt=ID.…` sur un dépôt absent rend 2.
- Sans réseau, tous les dépôts sont sautés et le code est 0 : sans lire les dépôts sautés, on croirait le système à jour.

### Préparer, armer, redémarrer

1. Lire `/system-update`. S'il désigne `/var/lib/PackageKit/…`, traiter ce cas d'abord (voir plus bas).
2. `dnf upgrade --offline --refresh -y`, sous le contrôle des transactions. Les paquets sont téléchargés, leur signature vérifiée et la transaction testée.
3. `DNF_SYSTEM_UPGRADE_NO_REBOOT=1 dnf offline reboot -y` : crée le lien et passe l'état à `ready` sans redémarrer **[essai]** ([variable documentée](https://github.com/rpm-software-management/dnf5/blob/5.4.10.0/doc/commands/offline.8.rst)).
4. Demander le redémarrage au bureau, qui laisse enregistrer les documents. La commande seule attend au plus 5 minutes les programmes qui bloquent l'arrêt, puis redémarre ([code](https://github.com/rpm-software-management/dnf5/blob/5.4.10.0/dnf5/commands/offline/offline.cpp)).

Ne rien installer entre 2 et 4 : toute transaction en ligne, et même `rpm -e`, rend la préparation invalide **[essai]**. `dnf offline reboot` refuse alors avec le code 1.

### Savoir ensuite si elle a réussi

`/usr/lib/sysimage/libdnf5/offline/offline-transaction-state.toml` et l'historique se lisent sans root [PC] ; `dnf offline status` exige root. **[essai]** :

| État après le redémarrage | Sens |
|---|---|
| Fichier absent, et `dnf history list --json` montre notre commande avec `Ok` | Réussie |
| `status = "transaction-incomplete"`, historique `Error` | Échec, **parfois partiel** : avec un script de paquet en échec, un paquet sur deux était mis à jour |
| `download-complete` ou `ready`, sans lien `/system-update` | Non exécutée, ou invalidée |

Le fichier absent ne suffit pas : `dnf offline clean` le supprime aussi. Avant de redémarrer, noter l'identifiant de démarrage et le dernier numéro d'historique. Ne pas se fier à `download-complete` : l'état garde cette valeur après une invalidation. `dnf offline log` exige root ; `journalctl --unit=dnf5-offline-transaction.service` donne les mêmes messages à un administrateur [essai]. Une nouvelle préparation remplace celle qui a échoué [essai]. Coupure de courant : non essayée ; d'après le code, l'état reste `transaction-incomplete`.

### Verrous, dépôts tiers et contrôle des transactions (ADR 0007)

- Les verrous et `excludepkgs` s'appliquent à la préparation. Au redémarrage, DNF rejoue la liste enregistrée, sans charger les dépôts.
- **Le greffon `actions` est chargé dans les deux phases** [essai]. À la préparation, `PIXODROME_TRANSACTIONS` est transmise et le contrôle agit. Au redémarrage, les crochets se déclenchent sans la variable : le contrôle de Pixodrome ne fait rien.
- C'est acceptable [déduit] : la liste contrôlée est celle qui s'exécute, le dossier appartient à root, et DNF refuse si la base RPM a changé. Les signatures ne sont pas revérifiées au redémarrage (choix de dnf5, [code](https://github.com/rpm-software-management/dnf5/blob/5.4.10.0/dnf5/commands/offline/offline.cpp)).
- **À décider** : une mise à jour complète peut remplacer un paquet par un autre nom, ce que l'ADR 0007 bloque sans déclaration. Celle qui a été examinée n'en contient pas : elle ne retire qu'un ancien noyau, déjà permis. Mais le cas arrivera.

### Mise à jour déjà préparée par le bureau

| Situation [essai] | Résultat |
|---|---|
| GNOME Software a préparé (même dossier que dnf5), puis `dnf upgrade --offline -y` | La nôtre la remplace, sans conflit |
| GNOME Software a préparé, puis transaction DNF en ligne | Sa préparation est invalidée. Il la refera |
| Discover (PackageKit) a **armé**, puis `dnf upgrade --offline` et `dnf offline reboot` | Code 0, mais le lien reste à PackageKit. Au redémarrage, dnf5 dit « Another offline transaction tool is running » et rend 0 : **la nôtre n'a jamais lieu, sans erreur** |
| Discover a armé, puis transaction DNF en ligne | PackageKit retire son lien quelques secondes après |

Le premier cas a été constaté avec GNOME Software. Pour Discover, Pixodrome propose de redémarrer pour sa mise à jour ; il ne l'annule pas. Dans tous les cas, il relit le lien après l'étape 3.

Vérifié le 28/12/2026 avec le vrai Discover 6.8.4, dans des machines virtuelles Fedora 44 et 45 KDE (essai Q de `essai-machine-virtuelle.md`) :

- « Tout mettre à jour » arme aussitôt, sans mot de passe : `/system-update` désigne `/var/lib/PackageKit/prepared-update` ;
- une installation avec `dnf` retire ce lien en quelques secondes, mais **la fenêtre de Discover, restée ouverte, dit encore que les mises à jour seront installées au redémarrage**. Il faut la rouvrir ;
- Discover peut armer la sienne pendant que la nôtre est préparée et attend l'accord. Notre armement échoue alors, et son lien reste ;
- après le redémarrage, l'historique de DNF contient cette mise à jour, sans ligne de commande.

**Changement de version de Fedora** : `dnf system-upgrade` utilise le même dossier et le même lien que `dnf upgrade --offline`. Seul le fichier d'état les distingue : `target_releasever` diffère de `system_releasever` [essai, conteneurs Fedora 44 et 45, 28/12/2026]. S'il est armé, Pixodrome le laisse et propose de redémarrer. S'il est seulement téléchargé, notre préparation le remplace. `dnf5daemon-client upgrade --offline`, le service de GNOME Software, arme aussitôt [même essai].

### Flatpak

- Installation système : `flatpak update --system --noninteractive` marche sans root ni mot de passe dans une session active ([règles polkit](https://github.com/flatpak/flatpak/blob/1.18.6/system-helper/org.freedesktop.Flatpak.policy.in)). Une nouvelle dépendance demande le groupe `wheel`.
- Installation utilisateur : `flatpak update --user --noninteractive`, **dans la session, jamais en root**.
- Ne pas s'en servir pour bloquer : `remote-ls --updates` annonce de fausses mises à jour pour le dépôt OCI `fedora` (noté dans `maj-hors-ligne`, liste comparable vue ici sans la confirmer), et un seul dépôt cassé fait rendre 1 [PC]. Lancer la mise à jour, montrer le résultat, continuer même en échec.
- `flatpak update` s'arrête à la première erreur : une seule application abîmée empêche la mise à jour des suivantes, à chaque essai. En cas d'échec, Pixodrome les reprend donc une par une [essai, Fedora 44 et 45, Flatpak 1.18.6, 27/12/2026].
- Dépôt injoignable : Flatpak écrit « Treating remote fetch error as non-fatal », puis « Nothing to update. », et **rend 0** [même essai]. Pixodrome lit cette ligne pour nommer les applications concernées. Si son texte change, elles ne seront plus nommées.
- `flatpak list --user` crée `~/.local/share/flatpak` s'il n'existe pas [même essai] : regarder d'abord si ce dossier est là.

### Firmwares

`fwupdmgr get-updates --json --no-metadata-check --no-unreported-check --no-remote-check` répond sans root, sans télécharger ni poser de question [essai, Fedora 44 avec fwupd 2.1.9 et Fedora 45 avec fwupd 2.1.10, appareil de test de `fwupd-tests`, 27/12/2026]. `Releases` donne la version la plus récente en premier. Sans service, il rend 1. **Sans aucune liste téléchargée, il rend 0 et une liste vide** : ne jamais en déduire que tout est à jour. GNOME Software et Discover ont tous deux leur greffon fwupd dans Fedora 44 et 45.

### Échecs et sortie de secours

- Hors ligne ou dépôt Fedora injoignable : état « inconnu », à distinguer de « à jour ».
- Espace insuffisant, conflit de fichiers, clé refusée : vus à la préparation, rien n'est changé.
- Échec au redémarrage : `dnf5-offline-transaction-cleanup.service` retire le lien et redémarre, sans boucle [PC, lecture de l'unité]. Montrer `dnf offline log`, puis proposer `dnf offline clean` et une nouvelle préparation. `clean` fonctionne [essai]. **Mais il supprime `/system-update` même si ce lien est à PackageKit** [essai, Fedora 44 et 45, 27/12/2026] : la mise à jour armée par Discover serait annulée sans un mot. L'assistant remet donc ce lien.
- Noyau qui ne démarre plus : l'ancien reste dans GRUB (3 versions gardées).
- Pas de « Continuer sans mettre à jour » (décision du mainteneur, 27/12/2026) : seulement un nouvel essai.

### Pilote NVIDIA de Terra : compiler une seule fois, avant le redémarrage

Essayé le 27/12/2026 dans des conteneurs Fedora 44 et 45, avec `akmods` 0.6.2-14. **Rien n'est vérifié sur une vraie carte NVIDIA**, ni avec un vrai redémarrage : systemd démarrait vraiment deux fois dans le conteneur, d'abord pour la mise à jour hors ligne, puis normalement. `uname -r` et le noyau par défaut de `grubby` étaient simulés. L'ancien pilote était fait de paquets vides aux noms de Terra, mais son module était vrai et compilé par `akmods`. Tout ce qui est nouveau (noyaux, pilote, sources du module) venait des vrais dépôts.

Sans rien faire, le crochet d'`akmods` ne compile pas pendant une mise à jour hors ligne [code] : `akmods.service` compile au démarrage suivant, avant l'écran de connexion (87 s dans l'essai).

**Résultat : le pilote et le noyau peuvent changer dans la même transaction hors ligne, avec une seule compilation par noyau** [essai] :

| Pilote | Noyau par défaut | Fedora 44 | Fedora 45 |
| --- | --- | --- | --- |
| 620.73.04 vers 620.85.02 | Fedora, 6.19.10 ou 7.2.11 vers 7.3.11 | Réussi | Réussi |
| 620.73.04 vers 620.85.02 | CachyOS, 7.3.10 vers 7.4.0 | Réussi | Réussi |
| 580.196.07 vers 580.196.11 | Fedora, mêmes versions | Réussi | Réussi |
| 580.196.07 vers 580.196.11 | CachyOS LTS, 6.18.69 vers 6.18.70 | Réussi | Réussi |
| 580.196.07 vers 580.196.11 | CachyOS, 7.3.10 vers 7.4.0 | Ne compile pas pour 7.4.0 ; réussi sans ce noyau | De même |

Avec CachyOS, le noyau Fedora change aussi : quatre modules sont compilés, pour les deux anciens noyaux et les deux nouveaux.

Marche à suivre [essai] :

1. Installer en ligne `kernel-devel-VERSION` de chaque nouveau noyau (`kernel-cachyos-devel`…), avec `--setopt=installonly_limit=0`. Sinon, à partir de trois noyaux, DNF retire tout de suite les en-têtes du plus ancien. La recette exige le paquet : des en-têtes sans lui sont refusés (code 11).
2. Si le pilote change, `dnf download` de son `akmod-nvidia…`, puis `rpmkeys --checksig` : `dnf download` accepte une signature inconnue sans rien dire. Le paquet source est dedans, à extraire avec `rpm2cpio` et `cpio`. Rien n'est installé.
3. Pour un noyau pas encore installé, créer le lien `/lib/modules/VERSION/build` vers `/usr/src/kernels/VERSION`, et le retirer après.
4. Compiler avec `akmodsbuild --kernels VERSION`, sous l'utilisateur `akmods`, une fois par noyau : un échec ne perd pas les autres modules. `akmods` lui-même refuse un noyau non installé.
5. `dnf do --offline -y --action=upgrade '*' --action=install kmod-….rpm…` : une seule transaction. `--action=upgrade '*'` fait la même chose que `dnf upgrade`, y compris remplacer un paquet par un autre nom et retirer l'ancien noyau. DNF copie les modules dans sa préparation et prévient seulement qu'ils ne sont pas signés.

**Noyaux à compiler** : si seul le noyau change, les nouveaux. Si le pilote change, tous ceux qui restent après la transaction. Un noyau oublié garde l'ancien module, sans erreur de DNF, et ne va plus avec le pilote.

**`akmods` ensuite** [essai] :

- Il ne recompile rien, ni pendant la mise à jour hors ligne ni au démarrage normal. Les modules installés sont identiques, octet par octet, à ceux compilés avant, et signés avec la clé d'`akmods`.
- Un nouveau pilote lance `akmods` en arrière-plan à la fin de la transaction hors ligne, même là. Si tous les modules sont fournis, il s'arrête aussitôt. Sinon, il commence une compilation que le redémarrage coupe : cela ne gêne pas la mise à jour, mais le module n'est pas fait.

**Échec de compilation** [essai] :

- `akmodsbuild` rend un code non nul et ne produit pas de paquet : 1 si le code ne se compile pas, 2 sans en-têtes, 11 s'il manque un paquet pour compiler. La raison est dans son journal (`--logfile`), aux lignes `error:`.
- `akmods`, lui, rend 0 même en échec, et `akmods.service` finit en `success`. Seul le module compte (`modinfo -k`). Il réessaie à chaque démarrage, donc chaque démarrage attend de nouveau (20 à 40 s dans l'essai).
- Préparer sans le noyau, ou sans le pilote : `--setopt=excludepkgs=NOMS`. **Exclure par nom, pas par version** : le COPR de CachyOS garde ses anciennes versions, et DNF a pris 7.4.0-4 quand seul 7.4.0-5 était exclu. `do` n'a pas d'option `--exclude`, et ce réglage s'ajoute à celui de `dnf.conf`.
- Retirer aussi les en-têtes du noyau retenu.
- Pilote retenu : le nouveau noyau peut quand même venir, avec un module de l'**ancien** pilote, compilé depuis `/usr/src/akmods`. Réussi pour les deux séries.
- Avec les mêmes exclusions, DNF répond ensuite « Nothing to do », mais `check-upgrade` rend toujours 100.
- **Cas réel** : le pilote 580.196.11 ne se compile pas pour le noyau 7.4 de CachyOS (`drm/drm_fb_helper.h` absent, fonctions `reset` retirées). Pixodrome ne propose donc que la version LTS de CachyOS avec cette série (`secure-boot-eac.md`, « La série 580 et le noyau CachyOS »). Le noyau Fedora aura sans doute le même problème en passant à 7.4 [déduit].

**Durée et place**, sur un PC à 32 processeurs logiques occupé par d'autres essais :

| | Série actuelle | Série 580 |
| --- | --- | --- |
| Par noyau, 32 processeurs | 29 à 36 s | 33 à 37 s |
| Par noyau, limité à 4 processeurs | 85 s | 50 s |
| Place dans `/tmp` pendant la compilation | environ 0,8 Go | environ 2,8 Go |
| Paquet du module, par noyau | 10 Mo | 86 Mo |

`akmodsbuild` écrit toujours dans `/tmp`, souvent en mémoire. Les en-têtes d'un noyau Fedora prennent 250 Mo.

**Arrêt en cours** [essai] : tuer `runuser` laisse les compilateurs tourner et leurs fichiers dans `/tmp`. Dans un service temporaire (`systemd-run -p User=akmods`), `systemctl stop` arrête tout, mais laisse les fichiers. `PrivateTmp=yes` devrait les supprimer [déduit] ; un conteneur sans root ne permet pas de l'essayer.

**Dans Pixodrome**, `system/pixodrome-module-build` suit cette marche avant la mise à jour préalable. Essais de `tests/containers/nvidia-update.sh`, avec le vrai assistant lancé par `pkexec` : réussis le 28/12/2026 dans des conteneurs Fedora 44 et 45, avec le pilote courant et la série 580, un noyau Fedora seul, CachyOS et CachyOS LTS. L'ancien pilote et l'ancien module y sont des paquets fabriqués ; le nouveau pilote, les noyaux et les compilations sont vrais. Sans vraie carte NVIDIA. Après deux démarrages de systemd, chaque noyau a le module compilé avant, au bit près, et `akmods` ne recompile rien. Les essais ont aussi montré :

- les en-têtes du noyau que DNF retire partent avec lui, sans question : DNF ne le ferait plus lui-même, car ceux du nouveau noyau sont déjà là ;
- après un arrêt, ou pour un noyau mis en attente, les en-têtes installés pour rien sont retirés ;
- quitter pendant une compilation arrête tous ses compilateurs en quelques secondes ; `PrivateTmp` est sans effet dans un conteneur sans root, mais en machine virtuelle un arrêt vide bien `/tmp`, de 279 Mo à 8 Ko [essai du 28/12/2026, Fedora 45] ;
- DNF garde sa copie des modules dans `/var/lib/dnf/offline/packages` : ceux de Pixodrome sont supprimés avant le redémarrage ;
- `rpmkeys --checksig` accepte un paquet sans signature (« digests OK ») : il faut lire « signatures OK » ;
- un noyau qui reste, sans en-têtes disponibles et sans module, est laissé tel quel ;
- sans nouveau pilote ni nouveau noyau Fedora, le noyau Fedora le plus récent reçoit aussi le module s'il ne l'a pas : c'est le noyau de secours. Un échec est noté dans `/var/lib/pixodrome/driver-not-built` et n'est retenté qu'avec un autre pilote (essayé dans une fausse racine seulement) ;
- quand rien n'est à compiler, la préparation garde les listes déjà lues : plus récentes, elles pourraient amener un noyau sans son module ;
- la place est comptée avant l'accord : 900 Mio dans `/tmp`, ou 3 000 Mio pour la série 580, et la source du pilote téléchargée deux fois (25 Mo, ou 397 Mo pour la série 580).

**Module qui ne se compile pas** : `pixodrome-module-build` met en attente le nouveau noyau, ou le nouveau pilote si un noyau qui a son module aujourd'hui le perdait, puis prépare le reste. Le nouveau noyau est alors essayé avec l'ancien pilote. Cas `current-held` de `nvidia-update.sh`, réussi le 28/12/2026 dans des conteneurs Fedora 44 et 45, avec des en-têtes rendus invalides exprès, donc une compilation qui échoue vraiment, et sans vraie carte :

- noyau en attente : le noyau en cours reçoit le nouveau pilote et son module, et le reste est à jour ; `apply --yes` passe ensuite, même sans mise à jour récente ;
- pilote en attente : le nouveau noyau s'installe avec le module de l'ancien pilote, et le noyau en cours garde le sien ;
- `dnf upgrade --assumeno` propose toujours ce qui attend. L'exigence se lève parce que tout ce qu'il propose est dans la liste gardée, à la même version : un noyau plus récent la rétablit.

Installer `akmods` sans les en-têtes d'un noyau Fedora amène ceux du noyau de débogage (`kernel-debug-devel`) [essai].

**Si le module manque**, Terra ne prévoit aucun secours [code] : `nvidia-boot-update` bloque nouveau et nova-core dans toutes les entrées, `modprobe.d` aussi, et aucun service ne les réactive. Il retire par contre `nomodeset` et ce qui désactive `simpledrm` : un affichage de base, sans accélération, est probable [déduit]. RPM Fusion a un secours : `nvidia-fallback.service` charge nouveau après `akmods` et avant l'écran de connexion, si `/sys/module/nvidia` manque (lu dans `xorg-x11-drv-nvidia` 620.85.02-1, Fedora 45). Pixodrome apporte depuis le sien pour Terra et Universal Blue : `secure-boot-eac.md`, « Module NVIDIA absent au démarrage ».

## B. Que voient GNOME Software et Discover ?

### GNOME Software

**Il n'utilise plus PackageKit sur Fedora.** Le paquet est construit avec `packagekit 0` et `dnf5 1`, sur F44 comme sur F45 ([spec](https://src.fedoraproject.org/rpms/gnome-software/blob/f45/f/gnome-software.spec)), avec un [greffon ajouté par Fedora](https://src.fedoraproject.org/rpms/gnome-software/blob/f45/f/0001-dnf5-plugin.patch), identique dans les deux versions, qui parle à `dnf5daemon-server`.

- **Dépôts** : tous ceux qui sont activés, COPR et RPM Fusion compris. Sa préparation contient des paquets de RPM Fusion et le noyau [PC].
- **Mise à jour** : tout ou rien, hors ligne ; la liste choisie est ignorée [code]. Il autorise le retrait de paquets pour résoudre un conflit (`allow_erasing`), contrairement à `dnf upgrade` [code].
- **Rythme** ([code](https://gitlab.gnome.org/GNOME/gnome-software/-/blob/gnome-51/src/gs-update-monitor.c)) : une vérification par jour, sauf batterie faible. Les paquets sont téléchargés d'office s'il y a une mise à jour critique, ou après 14 jours. Notification au plus quotidienne si elle est critique, tous les 3 jours sinon. L'installation demande toujours l'utilisateur ; les Flatpak s'installent seuls.
- **Échec au redémarrage** : le greffon ne traite pas `transaction-incomplete`. L'utilisateur n'est pas prévenu [déduit du code].

### Discover

Il passe par PackageKit, dont le moteur est maintenant libdnf5 : mêmes dépôts, mêmes verrous.

- **Aucune différence entre F44 et F45** : même version, mêmes réglages et mêmes correctifs de Fedora ([spec](https://src.fedoraproject.org/rpms/plasma-discover/blob/f45/f/plasma-discover.spec)).
- **Hors ligne par défaut** : `/etc/xdg/discoverrc` contient `UseOfflineUpdates=true`. L'utilisateur peut choisir « Immédiatement » dans Configuration du système.
- **DiscoverNotifier** : actualise 5 minutes après l'ouverture de session, puis toutes les 12 h (24 h avant le correctif de Fedora). Notification quotidienne, hebdomadaire, mensuelle ou jamais. Mode automatique désactivé par défaut ; il prépare après une minute d'inactivité ([code](https://invent.kde.org/plasma/discover/-/blob/v6.8.4/notifier/DiscoverNotifier.cpp)).
- **Échec au redémarrage** : une notification permanente propose « Réparer » ([code](https://invent.kde.org/plasma/discover/-/blob/v6.8.4/libdiscover/backends/PackageKitBackend/PackageKitNotifier.cpp)). Elle ne concerne que PackageKit, **pas une mise à jour lancée par Pixodrome**.

### Ce que l'utilisateur voit

| Cas | DNF | GNOME Software (dnf5daemon) | Discover (PackageKit) |
|---|---|---|---|
| Noyau d'un dépôt activé (Fedora, COPR CachyOS) | Proposé | Proposé, noyé dans « Mises à jour du système » | Proposé, noyé dans « Mise à niveau du système » |
| Noyau verrouillé | **Rien** | **Rien** | **Rien** |
| Paquet exclu par `excludepkgs` | Rien | Rien | Rien |
| Paquet qui exige le noyau verrouillé | Annoncé puis sauté, avec explication | Non vérifié | Sauté sans explication |
| Module et pilote d'une image OCI | Rien | Rien | Rien |

Les colonnes viennent de `check-upgrade`, `dnf5daemon-client` et `pkcon` **[essai]** ; les fenêtres elles-mêmes n'ont pas été ouvertes. Les libellés sont traduits du code. La cause est dans [libdnf5](https://github.com/rpm-software-management/dnf5/blob/5.4.10.0/libdnf5/rpm/package_sack.cpp), commune aux trois : un verrou exclut les autres versions, sans que rien ne le dise.

**Conséquence de sécurité** : entre le 27/11 et le 25/12/2026, Fedora 45 a publié six noyaux stables, dont cinq mises à jour de sécurité ([Bodhi](https://bodhi.fedoraproject.org/updates/?packages=kernel&releases=F45)). Avec le verrou, l'utilisateur voit « Le système est à jour » alors qu'il manque ces correctifs. L'image suit vite : 7.3.11 stable le 25/12 à 1 h UTC, image créée le même jour à 15 h 54 UTC (un seul relevé).

### Un dépôt RPM suffirait-il ?

Techniquement oui, dans les deux bureaux. Mais pas un COPR :

- COPR construit depuis les sources et n'accepte que les [licences admises par Fedora](https://docs.copr.fedorainfracloud.org/user_documentation.html) : le pilote NVIDIA complet en est exclu. Et la clé reconnue est celle d'Universal Blue : un module reconstruit ailleurs ne la porterait pas.
- Aucun paquet NVIDIA ni noyau dans les COPR `ublue-os/akmods`, `bazzite` et `staging` ; le noyau OGC est aussi publié en [images OCI](https://github.com/OpenGamingCollective/kernel-packages) et dans les images `akmods:ogc-44` et `ogc-45`.
- Il faudrait héberger soi-même une copie des RPM : droit de redistribuer le pilote à vérifier, clé de signature à protéger, reconstruction quotidienne. Et sans verrou, Fedora livrerait un noyau avant le module correspondant : la carte perdrait son pilote.

À rouvrir seulement si Universal Blue ou OGC publie un vrai dépôt DNF.

## `maj-hors-ligne` : ce qu'il fait, ce qu'il vaut

Projet privé du mainteneur, lu le 27/12/2026, jamais lancé.

**À reprendre (idées, à réécrire en Rust)** : root ne fait que préparer et la session ne lit qu'un état ; script élevé fixe et sans argument ; code 75 et nouvel essai sans réseau ; rien sur une connexion limitée ; notification remplacée plutôt qu'empilée ; avis de sécurité en tête ; lecture directe de `transaction.json`.

**À éviter dans Pixodrome** : dire « à jour » après un échec au redémarrage ; croire prête une transaction périmée ; ignorer `/system-update`, que Discover utilise aussi ; cacher les erreurs des dépôts tiers ; dépendre du contrôle de connexion de NetworkManager.

**Manques pour Pixodrome** : KDE, verrous, images OCI, clés, traductions, Flatpak utilisateur, bilan après redémarrage, paquet RPM. Fedora 44 devrait convenir (même dnf5), non essayé.

## Options pour les mises à jour du pilote signé

| Option | Avis |
|---|---|
| 1. Ne rien ajouter | **Non.** Noyau figé sans correctifs, et le système se dit à jour |
| 2. S'appuyer sur Software et Discover | **Non pour le pilote signé** (invisible). **Oui pour tout le reste**, noyaux CachyOS compris |
| 3. Vérification quotidienne et notification, limitées à ce que ces outils ne voient pas | **Recommandée** |
| 4. Reprendre `maj-hors-ligne` en entier | **Non.** Doublon avec Software et Discover, conflit sur `/system-update` avec KDE, deux fenêtres de plus à traduire et à maintenir |

### Forme proposée pour l'option 3

- Minuterie systemd **de session**, sans root : `pixodrome-nvidia-signed check` répond déjà sans root (0, 10, 11, 12). `ConditionPathExists=/var/lib/pixodrome/nvidia-signed` la rend muette pour les autres.
- Codes 11 et 12 : silence, puis avertissement si aucune vérification n'aboutit pendant une semaine environ.
- Notification seulement si l'image est plus récente. Elle ouvre Pixodrome, qui applique `update` par l'assistant : un seul chemin d'élévation (ADR 0002). Aucune installation sans l'utilisateur.
- Le noyau de l'image se lit sans la télécharger, dans l'étiquette `ostree.linux` (vérifié sur les images `open` et `lts`, 44 et 45). On peut donc nommer la version, et dire si l'écart contient un correctif de sécurité.
- Fait le 27/12/2026 : `check` compare ces versions et n'annonce plus une image reconstruite à l'identique ou plus ancienne (`secure-boot-eac.md`).
- Séparer deux cas : « nouveau noyau prêt » et « Fedora a un noyau plus récent, l'image pas encore ».
- La même vérification servira à un noyau OGC, s'il est retenu.

## Essai de la mise à jour préalable

Vérifié le 27/12/2026 dans des conteneurs Fedora 44 (systemd 259.10) et 45 (systemd 262.2), dnf5 5.4.10.0, avec le vrai assistant lancé par `pkexec`, le vrai contrôle des transactions et de petits paquets (`tests/containers/update.sh`) :

- un refus, une interface tuée ou Ctrl+C à la question du redémarrage ne laissent rien de préparé, et le démarrage suivant n'installe rien ;
- un paquet remplacé par un autre nom est montré ; un refus ne laisse rien, un accord le remplace au démarrage ;
- le retrait du noyau en cours, ici par un paquet qui le rend obsolète, bloque la préparation ;
- pendant la question, un autre `dnf upgrade --offline` ou une installation annule la préparation, et la question revient ;
- le lien de PackageKit (un faux, créé à la main) est reconnu et reste en place, qu'il soit là d'abord ou arrive pendant la question ;
- de petits Flatpak, du système et de l'utilisateur, sont mis à jour ; celui qui est abîmé est nommé et n'arrête ni les autres ni DNF, et un dépôt absent est signalé ;
- la mise à jour du firmware d'un appareil de test est annoncée et pas installée ;
- **systemd exécute vraiment la mise à jour armée au démarrage du conteneur**, puis demande le redémarrage : le conteneur s'arrête, et le suivant démarre avec la nouvelle version.

Ajouté le même jour, sur les deux versions :

- un dépôt de Fedora en panne bloque, avec son nom ; un dépôt tiers en panne est nommé, et la préparation réussit même si son fichier interdit de l'ignorer ;
- `apply --yes` s'arrête avec le code 10, sans lancer l'assistant ;
- un script de paquet qui échoue au démarrage : l'échec et les messages de DNF sont montrés ensuite, sans root, puis un nouvel essai nettoie et réussit ;
- un paquet retiré avec `rpm -e` après la préparation empêche l'installation au démarrage : c'est dit ensuite ;
- un paquet annoncé sans fin n'empêche pas l'application.

L'identifiant de démarrage d'un conteneur est celui de son hôte : l'essai le remplace dans la note de l'assistant.

DNF garde la transaction préparée dans `/usr/lib/sysimage/libdnf5/offline/transaction.json` [essai] : la liste `rpms`, avec les mêmes actions que son historique (`Install`, `Upgrade`, `Replaced`, `Remove`), anciennes versions comprises. L'époque 0 n'y est pas écrite, alors que le greffon la donne.

Une préparation refaite sur une mise à jour déjà armée la remplace, mais le lien reste [essai] : l'assistant l'enlève donc d'abord.

**Taille et espace**, vérifiés le 27/12/2026 dans des conteneurs Fedora 44 et 45, dnf5 5.4.10.0 :

- `dnf upgrade --assumeno` marche sans root et ne télécharge aucun paquet, mais ses totaux sont arrondis (« 1 GiB »). La somme de `downloadsize`, demandée à `dnf repoquery` pour chaque paquet, est exacte : 314 606 316 octets pour 170 paquets (44) et 280 505 224 pour 85 paquets (45), soit la taille des fichiers téléchargés ensuite par `dnf upgrade --offline` ;
- sans `--refresh`, les listes de l'utilisateur peuvent être plus anciennes que celles que root relit, et la taille est fausse ;
- les paquets hors ligne sont téléchargés dans `/var/lib/dnf/offline`, et l'état est dans `/usr/lib/sysimage/libdnf5/offline` ;
- DNF ne compte pas `/boot`, où `kernel-install` copie le noyau et crée l'initramfs. Pixodrome l'estime d'après le plus gros noyau présent, plus un dixième. `kernel-core` retire l'ancien noyau dans `%preun` et ajoute le nouveau dans `%posttrans` [lu dans le paquet, Fedora 45] : la place de l'ancien est donc comptée comme libre ;
- un `/boot` trop petit arrête Pixodrome avant tout téléchargement (`tests/containers/update.sh`).

La connexion limitée (`Metered` de NetworkManager) et la batterie (`OnBattery` d'UPower) ne sont essayées que sur l'ordinateur simulé. Sur un PC AMD, Fedora 45 GNOME, les deux propriétés se lisent sans root.

Non essayé : un vrai redémarrage de machine, de vrais Flatpak de Flathub, un vrai appareil dont le firmware attend une mise à jour, une coupure de courant, une vraie mise à jour complète de Fedora.

## Reste à essayer

1. Le vrai redémarrage en machine virtuelle : F44 et F45, GNOME et KDE, avec succès, échec et coupure.
2. Sur KDE : le changement de version de Fedora par Discover, puis Pixodrome. Un échec de la mise à jour de Discover au redémarrage.
3. Les fenêtres de Software et de Discover avec un noyau verrouillé, et avec un paquet qui l'exige.
4. Une mise à jour hors ligne complète de Fedora, avec un vrai paquet remplacé par un autre nom.
5. Un vrai noyau avec les paquets verrouillés d'Universal Blue, sur une carte NVIDIA.
6. La durée de `check-upgrade --refresh` sur une connexion lente : la limite est de 5 minutes.
7. La compilation d'avance du module NVIDIA : un vrai redémarrage, une vraie carte, trois noyaux déjà installés avec de vrais paquets, et les paquets 32 bits du pilote. Le redémarrage et `PrivateTmp=yes` sont essayés en machine virtuelle depuis le 28/12/2026 (essais T et U).
