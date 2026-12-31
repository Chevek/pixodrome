# Recherche : passer d'une version de Fedora à la suivante

**Question :** comment Fedora gère-t-elle ses versions maintenues, et que devient ce que Pixodrome a posé quand l'utilisateur passe à la version suivante ?

**Réponse au 30/12/2026 :** Fedora 44 et 45 sont maintenues. Aujourd'hui, avec tous les dépôts prêts, la montée de 44 à 45 aboutit avec Terra, RPM Fusion, les COPR, le pilote NVIDIA de Terra et le pilote signé, en conteneur. Par GNOME Software et par Discover, elle aboutit aussi en machine virtuelle, jusqu'au bureau de Fedora 45. Trois faits comptent :

- le **pilote signé** garde son noyau et son pilote de Fedora 44, sans que DNF annonce les noyaux de Fedora 45 ;
- avec le **pilote de Terra**, le nouveau noyau n'a pas encore son module à la fin de la montée : la règle de Pixodrome garde l'ancien par défaut en attendant ;
- si un **dépôt tiers n'est pas prêt**, DNF bloque, alors que GNOME Software et Discover sont autorisés à retirer des paquets, dont `terra-release`. Discover les montre avant l'accord ; GNOME Software ne les montre pas.

À lire avant de décider ce que Pixodrome fait avant, pendant ou après une montée de version, ou à la fin de vie d'une version. Ce document ne décide rien. Pour ajouter ou retirer une version du code : [`docs/architecture.md`](../docs/architecture.md).

Niveaux de preuve :

- **[essai]** : montée réellement exécutée dans un conteneur Fedora 44, le 30/12/2026. **Un conteneur ne prouve rien sur le démarrage.**
- **[VM]** : vu dans une vraie session, en machine virtuelle, avec de vrais redémarrages, le 30/12/2026 (essais AC et AD de [`essai-machine-virtuelle.md`](essai-machine-virtuelle.md)). Sans vraie carte NVIDIA.
- **[simulé]** : résolution par DNF dans ces conteneurs (`--assumeno`), rien d'installé.
- **[relevé]** : lu sur le serveur ou dans le paquet, le 30/12/2026.
- **[code]** : lu dans le code source, non exécuté.
- **[rapporté]** : raconté par un utilisateur, non reproduit.
- **[déduit]** : conclusion tirée des points précédents, non constatée.

## Combien de temps une version est-elle maintenue ?

La [règle](https://docs.fedoraproject.org/en-US/releases/lifecycle/) : « *Release N* is supported until four weeks after the release of *Release N+2*. » Une version sort environ tous les six mois et vit environ 13 mois. Deux versions sont donc maintenues à la fois, trois pendant quatre semaines.

| Version | Sortie | Fin de vie | État dans [Bodhi](https://bodhi.fedoraproject.org/releases/) |
|---|---|---|---|
| 43 | | 02/12/2026 ([liste](https://docs.fedoraproject.org/en-US/releases/eol/)) | finie |
| 44 | 28/04/2026 | 02/06/2027 | `current` |
| 45 | 03/11/2026 | 08/12/2027 | `current` |
| 46 | visée le 20/04/2027 | 24/05/2028 | `pending` |

Pour Fedora 46, le [calendrier](https://fedorapeople.org/groups/schedule/f-46/f-46-key-tasks.html) prévoit la branche le 09/02/2027, la bêta le 16/03 et la version finale le 20/04, ou le 27/04.

**Ces dates bougent.** La fin de vie suit la sortie de N+2, qui glisse par semaines. La page de [Fedora 44](https://fedorapeople.org/groups/schedule/f-44/f-44-key-tasks.html) le dit de sa fin de vie : « This is a changeable date ».

### Où un programme peut-il lire la date ?

| Source | Pour Fedora 44 | Limite |
|---|---|---|
| `SUPPORT_END` de `/etc/os-release` | **19/05/2027** | Sans réseau, mais écrite à la main dans [`fedora-release`](https://src.fedoraproject.org/rpms/fedora-release) : 14 jours de retard sur Bodhi |
| [Bodhi](https://bodhi.fedoraproject.org/releases/), champs `state` et `eol` | 02/06/2027 | Réseau |
| `fedora-appstream-metadata`, champ `date_eol` | 02/06/2027 | Paquet lu par Discover ; absent d'un PC Fedora 45 GNOME |
| [pkgdb](https://admin.fedoraproject.org/pkgdb/api/collections/), lu par GNOME Software | `Active` | État seulement, pas de date |

L'écart vient d'un système à jour, `fedora-release-common` 44-19 [relevé]. Cette date est parfois corrigée tard : celle de Fedora 42 l'a été le 19/05/2026, pour une fin le 27/05.

## Que deviennent les dépôts après la fin de vie ?

- **Fedora** : plus aucune mise à jour, mais DNF ne se plaint pas. Les miroirs renvoient vers les archives pour 40, 41 et 42 ; 43, finie depuis quatre semaines, est encore sur les miroirs ordinaires [relevé].
- **COPR** : la version est désactivée quelques semaines après, sans délai écrit. Ses paquets restent 180 jours, puis sont supprimés, sauf si le responsable prolonge ([règle](https://docs.copr.fedorainfracloud.org/copr_outdated_chroots_removal_policy.html)).
- **Terra** : plus aucun soutien, et suppression possible sans prévenir ([règle](https://docs.terrapkg.com/usage/lifecycle/)).
- **Universal Blue** : arrête **avant** la fin de vie. L'image du pilote pour Fedora 43 date du 02/10/2026, jour où sa construction a été [retirée](https://github.com/ublue-os/akmods/pull/600), deux mois avant la fin de 43 [relevé]. Le pilote signé et son noyau n'y ont donc plus rien reçu.

## Comment la montée se fait-elle ?

La [méthode officielle](https://docs.fedoraproject.org/en-US/quick-docs/upgrading-fedora-offline/) :

1. Sauvegarder, puis `sudo dnf upgrade --refresh` et redémarrer. Cette étape apporte aussi les clés de signature de la version suivante.
2. `sudo dnf system-upgrade download --releasever=45`
3. `sudo dnf offline reboot`. Pour annuler avant : `sudo dnf offline clean`.

Passer à N+1 ou N+2 est prévu, pas au-delà. `--allowerasing` est proposé quand des dépendances manquent, ce qui « often happens with packages installed from third-party repositories ». Après, la page propose des nettoyages facultatifs : fichiers `.rpmnew`, paquets retirés de Fedora, doublons, anciennes clés.

### GNOME Software et Discover

| | DNF | GNOME Software | Discover 6.8.4 |
|---|---|---|---|
| Version proposée | Celle qu'on écrit | N+1 et N+2, si `Active` dans pkgdb | La suivante seulement, une fois les paquets à jour et l'ordinateur redémarré ; les Flatpak peuvent attendre |
| Moteur | dnf5 | `dnf5daemon-server` | PackageKit |
| Peut retirer des paquets | Seulement avec `--allowerasing` | **Oui, sans le dire** : ni au mot de passe, ni une fois la montée prête, ni au redémarrage | **Oui**, après une liste à confirmer : « Les paquets suivants seront supprimés par la mise à jour » |
| Mot de passe | `sudo` | Demandé avant le téléchargement, sans parler de montée | Aucun |
| Dépendances insolubles | Erreur | Erreur | Erreur |
| État laissé | `/usr/lib/sysimage/libdnf5/offline`, `verb="system-upgrade download"` | Même dossier, `cmd_line="dnf5daemon-server"`, sans `verb` | `/var/lib/PackageKit/prepared-upgrade`, qui contient `releasever=45` ; rien dans celui de DNF |
| `/system-update` | Créé par `dnf offline reboot` | Créé dès que la montée est prête | De même, avant le clic sur « Redémarrer » |

La colonne DNF est un [essai]. Les deux autres sont vues en machine virtuelle [VM], avec GNOME Software 50.4 et Discover 6.8.4 sur Fedora 44, sauf la version N+2 et les dépendances insolubles, seulement lues dans le [code] ([greffon de Fedora](https://src.fedoraproject.org/rpms/gnome-software/blob/f45/f/0001-dnf5-plugin.patch), [Discover](https://invent.kde.org/plasma/discover), [PackageKit](https://github.com/PackageKit/PackageKit)). Le code de GNOME Software lu était celui de la 51.1.

- **Une montée prête s'installe au prochain redémarrage, quel qu'il soit** : `/system-update` existe déjà, même si l'utilisateur n'a pas cliqué sur « Redémarrer » [déduit]. Discover dit seulement : « Ces mises à jour seront installées après un redémarrage du système. »
- Dans l'état de DNF et de GNOME Software, `target_releasever` diffère de `system_releasever` : le test de `crates/application/src/update/scheduled.rs` convient aux deux. Avec GNOME Software, Pixodrome dit « the change to another version of Fedora is already scheduled for the next restart » et n'applique rien [VM].
- Celui de Discover est vu comme une mise à jour ordinaire : « an update is already scheduled for the next restart, by Discover or another tool that uses PackageKit ». Rien n'est appliqué non plus [VM]. La version visée est pourtant lisible : `/system-update` désigne `prepared-upgrade`, et non `prepared-update`, et ce fichier contient `releasever=45`.
- **La date de proposition n'est pas celle de la sortie.** Fedora 45 est sortie le 03/11/2026. Discover ne l'a proposée qu'à partir du 12/11, faute d'une mise à jour de `fedora-appstream-metadata` ([bug 2568647](https://bugzilla.redhat.com/show_bug.cgi?id=2568647)).
- Discover prévient quand la version installée a dépassé sa fin de vie [code].

## Les dépôts tiers sont-ils prêts le jour de la sortie ?

| Dépôt | Pour Fedora 45, sortie le 03/11/2026 | Pour Fedora 46, le 30/12/2026 |
|---|---|---|
| Terra, `-nvidia`, `-mesa` | Branche dès le 23/07/2026 ([PR](https://github.com/terrapkg/packages/pull/14322)) | Absent (404) ; Rawhide seulement |
| RPM Fusion free | Dossier le 12/08, dépôt final le 03/11 au soir | `releases/46` absent |
| COPR (noyau CachyOS, LACT) | Premiers paquets les 11 et 12/08 | Absent (404) ; Rawhide seulement |
| Universal Blue | Ajout [fusionné](https://github.com/ublue-os/akmods/pull/594) le 17/09 | Image `main-46` absente |

Tous avaient donc un dépôt le jour de la sortie de 45. Cela ne dit pas que chaque paquet était prêt :

- « Had to wait for rpmfusion to sync up » ([rapporté](https://discussion.fedoraproject.org/t/fedora-45-call-ins-how-did-your-upgrade-go/207146)) ;
- FFmpeg de RPM Fusion encore décalé sur Fedora 45 le 18/11 ([rapporté](https://discussion.fedoraproject.org/t/cant-update-fedora-45/208607)) ;
- la montée par Discover a échoué jusqu'au retrait de dépôts tiers ([rapporté](https://discussion.fedoraproject.org/t/error-when-trying-to-upgrade-fedora-kde-44-to-45/208324)).

Terra ne garantit rien pour une version pas encore sortie ([règle](https://docs.terrapkg.com/usage/lifecycle/)).

## Que deviennent les dépôts et les paquets remplacés ?

**Essai A** : Terra, Mesa de Terra, FFmpeg de RPM Fusion, LACT et les outils CachyOS (`scx-scheds`, `ananicy-cpp`). La montée réussit, sans aucun paquet retiré [essai] :

- les réglages de `dnf config-manager` (`excludepkgs`, `includepkgs`, `enabled`) sont inchangés, et les dépôts actifs visent tous Fedora 45 ;
- Mesa vient toujours de Terra, et FFmpeg de RPM Fusion ; les `check` du catalogue essayés réussissent ;
- les clés de Fedora 45 et de Terra 45 étaient déjà sur le disque. `-y` les accepte ; sans lui, DNF pose la question. Celle de RPM Fusion ne change pas ;
- les fichiers `.repo` de Fedora, Terra et RPM Fusion quittent `/etc/yum.repos.d`. Ceux des COPR y restent. Un `check` qui lirait les premiers à cet endroit échouerait [déduit].

**Quand un dépôt manque**, simulé en le désactivant :

| Dépôt absent | DNF | Avec `--allowerasing`, comme GNOME Software et Discover |
|---|---|---|
| Tous les dépôts tiers | Bloqué | Passe, et **retire 7 paquets** : `terra-release`, `rpmfusion-free-release`, FFmpeg (3), `ananicy-cpp` et ses règles. Mesa redevient celui de Fedora |
| RPM Fusion | Bloqué | Passe, et retire FFmpeg et `rpmfusion-free-release` |
| Mesa de Terra | Passe : Mesa redevient celui de Fedora | Pareil |
| Terra NVIDIA | Passe : le pilote de Fedora 44 reste | Pareil |
| Noyau CachyOS | Passe : le noyau de Fedora 44 reste | Pareil |
| Vers 46, aujourd'hui | Bloqué | Passe, et retire `terra-release`, `ananicy-cpp` et ses règles |

`terra-release` et `rpmfusion-free-release` exigent la version de Fedora correspondante : c'est ce qui bloque. Leur retrait enlève aussi le dépôt, donc les mises à jour suivantes. Discover montre la liste des retraits avant l'accord ; GNOME Software ne la montre pas [VM], vu avec les retraits d'un autre cas ([plus bas](#kernel-devel-matched-bloquait-la-montée-après--performance-)), pas avec un dépôt absent.

**`cachyos-settings`** entrait en conflit avec `systemd-oomd-defaults` jusqu'à la version 1.4.5-2 ([ticket](https://github.com/CachyOS/copr-linux-cachyos/issues/125)). Une montée de 44 à 45 a échoué avec 1.4.5-1, puis réussi une fois le paquet retiré ([rapporté](https://discussion.fedoraproject.org/t/rpm-failure-10-oomd-and-fedora-44-to-45/211501)). Non essayé ici.

**À partir de Fedora 46**, DNF ne change plus un paquet de fournisseur de lui-même ([changement accepté](https://fedoraproject.org/wiki/Changes/DisableVendorChangeByDefault)). Avec cette règle, l'absence de Mesa de Terra bloque la montée au lieu de revenir à Fedora [simulé]. La montée de 45 à 46 se calcule encore avec l'ancien réglage ; la règle compterait ensuite [déduit].

## Le premier démarrage a-t-il un noyau et un pilote ?

### Pilote NVIDIA de Terra, noyaux Fedora et CachyOS

**Essai B** : pilote 620.85.02, noyaux Fedora 7.3.11 et CachyOS 7.4.0, règle de `system/pixodrome-default-kernel` en place. La montée réussit. Juste après [essai] :

| Noyau | Module NVIDIA | |
|---|---|---|
| Fedora 7.3.11 de Fedora 44 | présent | **par défaut** |
| Fedora 7.3.11 de Fedora 45 | **absent** | noté en attente |
| CachyOS 7.4.0 de Fedora 44 | présent | |
| CachyOS 7.4.0 de Fedora 45 | **absent** | |

- `akmods` ne compile rien pendant une mise à jour hors ligne [code] : l'absence est normale. Pixodrome active la compilation des deux noyaux pour le démarrage suivant [essai].
- Commandes de ces services lancées à la main : les modules se compilent en 31 s et 28 s, et le noyau de Fedora 45 devient celui par défaut [essai]. **Deux redémarrages** séparent donc la montée de l'usage du nouveau noyau [déduit].
- Le premier démarrage a un noyau de Fedora 44 avec son module, sous un système Fedora 45. Le pilote doit rester de la même version que ce module. Ici, 44 et 45 avaient la même ; sinon, c'est le cas « nouveau pilote et nouveau noyau » de [`noyaux.md`](noyaux.md#jamais-un-noyau-sans-son-module-nvidia) [déduit].
- **Le choix du noyau a changé** : CachyOS était par défaut avant, Fedora l'est après. L'essai n'avait aucun choix de noyau. Avec « démarrer sur Fedora par défaut », ce choix est gardé, mais seule la compilation du nouveau noyau Fedora est prévue [essai] : celui de CachyOS aurait son module quand on le démarre à la main, par `akmods.service` [déduit]. « Démarrer sur CachyOS par défaut » garde aussi le sien [code] ; ce cas n'est pas essayé.
- **Sans la règle de Pixodrome**, le noyau de Fedora 45 démarrerait sans module, et `akmods.service` le compilerait avant l'écran de connexion [déduit].
- **Noyau gardé** : il passe par la même attente que ci-dessus, donc il resterait par défaut tant que le nouveau n'a pas son module [déduit]. Aucun essai avec un noyau ancien ni avec la série 580.

### Pilote signé d'Universal Blue, noyau verrouillé

**Essai C** : pilote signé, série `open`, noyau 7.3.11 de Fedora 44. La montée réussit [essai] :

- le noyau, le module signé et le pilote **restent ceux de Fedora 44**, et ce noyau reste par défaut. Aucun noyau de Fedora 45 n'est installé ;
- ensuite, `dnf check-upgrade` n'annonce **aucun noyau** : les verrous cachent ceux de Fedora 45. DNF ne dit donc pas à l'utilisateur qu'il reste sur l'ancien. Le plan de Pixodrome le dit ([`nvidia.md`](nvidia.md#et-après-une-montée-de-version-de-fedora-)) ;
- relancer `system/pixodrome-nvidia-signed install open` sous Fedora 45 suffit : noyau et pilote de Fedora 45, module signé, verrous et noyau par défaut à jour. L'ancien noyau reste installé, mais sans module ;
- Pixodrome annonce cette mise à jour : installé par les commandes du catalogue, le pilote est « fait » avant la montée et « mise à jour disponible » après [essai]. Relancer les commandes du catalogue suffit donc, et l'entrée d'Easy Anti-Cheat prend le nouveau noyau [essai]. Cela suppose que l'image de Fedora 45 a un noyau plus récent ;
- pour Fedora 46, l'image n'existe pas encore : la comparaison serait impossible, et l'ancien noyau resterait [déduit].

### `kernel-devel-matched` bloquait la montée après « Performance »

**Essai D**, le 30/12/2026, de Fedora 44 à 45, noyau 7.3.11, `akmods` 0.6.2-14 : « Performance », puis « Protected Games », par les commandes du catalogue. Au départ, ni `akmods` ni en-têtes.

- « Performance » amène `akmods`, qui exige `kernel-devel-matched` dès que `kernel-core` est là. « Protected Games » ne retirait que le pilote : les deux restaient [essai].
- **DNF refuse alors la montée** [essai]. L'`akmods` de Fedora 45 veut le `kernel-devel-matched` de 45, qui exige le noyau de 45, que le verrou interdit.
- `kernel-devel-matched` ne peut pas partir seul : `rpm -e --test` refuse, car `akmods` en a besoin [essai]. Les deux ensemble n'emportent rien d'autre [essai].
- Avec `--allowerasing`, comme GNOME Software et Discover, la montée passe mais **retire le noyau verrouillé et le pilote, sans installer d'autre noyau** [simulé]. Le conteneur trompe : DNF n'y voit aucun noyau en cours, qu'il protège d'habitude [déduit]. **Sur un ordinateur démarré, seuls `akmods` et `kernel-devel-matched` partent** : le noyau verrouillé et le pilote restent, même si un autre noyau de Fedora 44 est démarré [simulé, en machine virtuelle].

**Ce que fait Pixodrome depuis** : « Protected Games » retire `kernel-devel-matched` et `akmods`, juste après l'arrivée du pilote signé. La montée réussit ensuite, sans rien retirer [essai].

- **Ordinateur déjà passé à « Protected Games »** : le pilote est annoncé « mise à jour disponible », et relancer ses commandes retire les deux paquets [essai].
- **Le même ordinateur, Pixodrome rouvert plus de 30 jours après la fin de vie** : Pixodrome refuse alors toute modification, donc aussi ce retrait, et DNF refuse la montée. Retirer les deux paquets à la main, faire la montée, puis relancer Pixodrome pour mettre à jour « Protected Games » :

  ```bash
  sudo dnf remove --no-autoremove akmods kernel-devel-matched
  ```

  Vérifié le 30/12/2026 en conteneur, de Fedora 44 à 45, avec les deux paquets laissés comme par un ancien Pixodrome : la montée, refusée avant, réussit sans rien retirer, le pilote signé reste en place, puis ses commandes mettent le noyau et le pilote de Fedora 45. La date de fin de vie n'était pas simulée. Si DNF annonce d'autres paquets que ces deux-là, un autre module en a besoin : répondre non, et voir plus bas.
- **Retour à « Performance »** : `akmods` revient, et le module se compile [essai]. La clé locale n'a pas changé : ses fichiers n'appartiennent pas au paquet.
- **La caméra virtuelle d'OBS** (`akmod-v4l2loopback`), depuis le 31/12/2026 : « Protected Games » la retire d'abord, d'où qu'elle vienne, et le plan le dit. Ce qui suit vaut donc pour un autre module, ou pour elle si elle est installée après ce pilote.
- **Un autre module a besoin d'`akmods`** (VirtualBox) : les deux paquets restent, et DNF refuse toujours la montée [essai]. **GNOME Software et Discover ne refusent pas** : ils retirent ce module, `akmods` et `kernel-devel-matched`, et gardent le noyau verrouillé et le pilote [VM], vu avec `akmod-v4l2loopback` de RPM Fusion. Discover les nomme avant l'accord, GNOME Software non. L'ordinateur redémarre sur le noyau verrouillé, Pixodrome prévient qu'il est resté sur Fedora 44, et sa mise à jour amène ceux de Fedora 45. L'utilisateur perd donc l'autre module, sans le savoir avec GNOME Software. Avec DNF, solution : retirer ce module, appliquer la mise à jour que Pixodrome annonce alors, faire la montée, mettre à jour « Protected Games », puis réinstaller le module. Les deux premières étapes et la montée sont essayées, pas la réinstallation.
- Verrouiller aussi `kernel-devel-matched` ferait passer la montée [simulé]. Écarté : le mainteneur a choisi le retrait, et ce verrou devrait suivre chaque mise à jour du noyau.

## Vu en machine virtuelle, avec un vrai redémarrage

Le 30/12/2026, de Fedora 44 à 45, sur des bureaux complets (environ 2 000 à 2 500 paquets), Secure Boot actif [VM] :

- **GNOME Software**, avec les modifications d'office et l'entrée EAC : aucun paquet retiré ; une quinzaine sont remplacés par d'autres noms, comme `gnome-keyring` par `oo7-daemon`. Le noyau de Fedora 45 démarre, l'entrée EAC est refaite pour lui, et les 15 conditions sont remplies.
- **Discover**, avec le noyau CachyOS signé par la clé locale : un seul paquet retiré, `python3-simpleaudio`, que Fedora 45 n'a plus et que Pixodrome n'installe pas. Le noyau CachyOS de Fedora 45 est signé pendant la montée et démarre seul, dès le premier redémarrage.
- **Dans les deux cas**, dépôts et réglages gardés, et `pixodrome-cli apply` répond « Nothing to apply ». Entre le clic et l'écran de connexion : cinq minutes environ.
- **« Protected Games »** : le noyau et le pilote de Fedora 44 démarrent. Après leur mise à jour par Pixodrome, ceux de Fedora 45 démarrent, Secure Boot accepte le module, qui s'arrête faute de vraie carte, et l'avertissement disparaît.

## Ce qui n'est pas établi

- **Toute vraie carte NVIDIA** : l'affichage et le chargement du module après une montée.
- « Performance » après un vrai redémarrage : la compilation des modules et le changement de noyau, vus en conteneur seulement.
- GNOME Software et Discover quand un dépôt tiers manque : imités avec `--allowerasing`.
- La série 580, un noyau gardé ancien, `cachyos-settings` 1.4.5-1.
- Une montée le jour de la sortie, avec des versions différentes du pilote entre 44 et 45, ou un saut de 44 à 46.
- Le délai exact avant que COPR désactive une version finie.
- Si l'arrêt d'Universal Blue deux mois avant la fin de vie est une règle : un seul cas relevé.

## Refaire les essais

`tests/containers/release-upgrade.sh` refait chaque nuit l'essai A, celui où tous les dépôts tiers manquent, et les essais B, C et D (cas `performance`, `protected_games` et `driver_change`). Vérifié le 30/12/2026, de Fedora 44 à 45 : rien n'est retiré dans le premier, et les mêmes 7 paquets dans le second ; Pixodrome propose alors de nouveau Terra, les codecs et Mesa, et les remet. Fedora remplace de lui-même cinq petites bibliothèques par d'autres paquets.

Les essais B et C y passent par les commandes du catalogue et le vrai `grubby`, et vont jusqu'au remplacement du noyau verrouillé. Vérifié le 30/12/2026, de Fedora 44 à 45, noyaux 7.3.11 et pilote 620.85.02 : aucun paquet retiré, réglages des dépôts gardés. Terra et Universal Blue injoignables y sont aussi simulés, et ne passent pas pour un échec. Le plan prévient que le noyau verrouillé est resté sur Fedora 44, même quand Universal Blue ne répond pas, puis ne le dit plus une fois ce noyau remplacé ; il n'en dit rien avec « Performance ». Si Terra a une autre version du pilote pour la nouvelle Fedora, l'essai attend que la compilation soit prévue pour l'ancien noyau aussi : ce cas ne s'est pas présenté.

Terra a `skip_if_unavailable` : s'il ne répond pas, DNF l'ignore, puis refuse la montée comme si Terra n'avait pas la version. Pour distinguer les deux, demander d'abord les listes : `dnf makecache --releasever=45 --refresh '--setopt=*.skip_if_unavailable=False'`.

Les commandes, à la main :

Conteneur `registry.fedoraproject.org/fedora:44` sans root, mis à jour, avec les dépôts et réglages de `modifications.toml`. Commandes vérifiées le 30/12/2026, dnf5 5.4.10, de Fedora 44 vers 45 :

```bash
dnf system-upgrade download --releasever=45 --assumeno   # simuler
dnf system-upgrade download --releasever=45 -y
DNF_SYSTEM_UPGRADE_NO_REBOOT=1 dnf offline reboot -y     # préparer sans redémarrer
DNF_SYSTEM_UPGRADE_NO_REBOOT=1 dnf5 offline _execute     # exécuter la transaction
```

Pour simuler un dépôt absent : `--setopt=terra.enabled=0`. Ces commandes ne se lancent que dans un conteneur ou une machine virtuelle.
