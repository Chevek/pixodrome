# `akmods` de CachyOS : pourquoi Pixodrome le garde avec le noyau LTO

**Question :** le COPR `bieszczaders/kernel-cachyos-lto` remplace l'`akmods` de Fedora par le sien. Faut-il l'en empêcher ?

**Réponse au 28/12/2026 : non.** Ce noyau est compilé avec Clang, et seul l'`akmods` du COPR compile un module pour lui. Avec celui de Fedora, 3 modules sur 3 échouent, et `akmods` rend quand même 0. Le défaut du COPR qui touchait Pixodrome, la création de la clé MOK, est contourné.

À lire avant de toucher à `kernel-cachyos-lto`, à `system/pixodrome-akmods-key`, à `excludepkgs`, ou quand CachyOS répond à nos tickets. Le module NVIDIA de Terra et `akmods` pendant une mise à jour : [`recherche-mises-a-jour.md`](recherche-mises-a-jour.md).

| Décidé (28/12/2026, [ticket nº 108](https://github.com/Chevek/pixodrome/issues/108)) | Dans le code |
|---|---|
| Garder l'`akmods` du COPR et l'annoncer à l'utilisateur | `notice` de `kernel-cachyos-lto`, dans `modifications.toml` |
| Créer la clé avec un pays fixe, quelle que soit la langue | `system/pixodrome-akmods-key`, appelé par `secure-boot-mok` et `system/pixodrome-module-build` |
| Accepter la compilation lancée pendant une mise à jour hors ligne | Rien à changer, voir plus bas |

**À surveiller** : la [PR](https://github.com/1Naim/akmods/pull/1) du 28/12/2026 qui demande à `1Naim/akmods`, d'où CachyOS tire son paquet, de rattraper Fedora. CachyOS y a renvoyé ces deux tickets, fermés le même jour. Il faudra ensuite une nouvelle étiquette, puis un paquet reconstruit :

- [nº 136](https://github.com/CachyOS/copr-linux-cachyos/issues/136), la clé. Une fois corrigé, voir si `system/pixodrome-akmods-key` sert encore : le cas `akmods_cachyos` de `tests/containers/leftovers.sh` essaie les deux paquets.
- [nº 137](https://github.com/CachyOS/copr-linux-cachyos/issues/137), la mise à jour hors ligne.

Tout vient de relevés et d'essais du 28/12/2026, Fedora 44 et 45, en conteneurs podman sans root ; résultats identiques sur les deux versions, sauf mention. « Essayé » : exécuté ce jour-là. « Lu » : vu dans une source. « Déduit » : ni l'un ni l'autre.

## Les solutions écartées

- **Exclure celui du COPR** (`excludepkgs`), première piste du ticket : la clé et les mises à jour hors ligne seraient corrigées, mais aucun module akmod ne se compilerait plus pour le noyau LTO, sans message.
- **Garder celui de Fedora et lui donner les variables de Clang** : il faudrait le faire par noyau, car les exporter pour tout le service casse les noyaux GCC (essayé). Aucun mécanisme n'a été essayé.
- **Correction de fond**, hors de Pixodrome : CachyOS repart du paquet actuel de Fedora (demandé dans les nº 136 et 137), ou Fedora reprend la détection de Clang. Aucune demande de ce genre trouvée chez Fedora.

Une machine qui n'a que le noyau LTO et aucun paquet `akmod-*` ne perdrait rien sans l'`akmods` du COPR (déduit) : le noyau lui-même n'en a pas besoin (lu dans son spec).

## Essai : qui compile quoi

Noyau `kernel-cachyos-lto` 7.4.0-5.cachyos1.lto (Clang 22.1.8 sur F44, 23.1.8 sur F45), GCC 16.2.1.
Noyau GCC de contrôle : 7.3.11 de Fedora. Commande : `akmods --force --kernels K --akmod NOM`.

| `akmods` | Noyau | v4l2loopback 0.15.4 | xone 0.6.2 | nvidia 620.85.02 (Terra) |
|---|---|---|---|---|
| Fedora -14 | LTO | échec | échec | échec |
| COPR -22 | LTO | réussi | réussi | réussi |
| Fedora -14 | GCC | – | réussi | – |
| COPR -22 | GCC | – | réussi | – |
| Fedora -14 avec les 5 variables exportées | LTO | – | réussi | – |
| Fedora -14 avec les 5 variables exportées | GCC | – | échec | – |

- `akmods` rend 0 dans **tous** ces cas, échecs compris. Seuls le module absent et le journal `*.failed.log` montrent l'échec.
- Erreurs de v4l2loopback et xone : `gcc: error: unrecognized command-line option '-mretpoline-external-thunk'`, `'-fsplit-lto-unit'`,
  `'-mstack-alignment=8'`, etc., avec `warning: the compiler differs from the one used to build the kernel`.
- nvidia échoue autrement : ses sources passent la compilation avec des messages au format de Clang, puis le `ld` de GNU s'arrête sur
  `nvidia/nv-platform.o: file not recognized: file format not recognized`. Déduit : le module choisit Clang de lui-même, mais pas `ld.lld`,
  et `ld` ne lit pas les objets LTO de Clang.
- Modules du COPR : section `.comment` = Clang de la même version que le noyau ; `vermagic` = `7.4.0-5.cachyos1.lto.fcNN.x86_64 SMP preempt mod_unload`,
  égal à celui d'un module du noyau ; `.gnu.linkonce.this_module` de 0x540 octets, comme lui ; signés en sha256 par la clé d'akmods.
- `xone_gip` compilé par Fedora avec les variables et par le COPR : `.text`, `.init.text`, `.modinfo` et `this_module` identiques. Les variables
  sont donc la seule chose qui manque à Fedora pour ce module.
- Aucun module n'a été chargé : un conteneur ne le permet pas. Le chargement et Secure Boot restent à essayer en machine virtuelle.

Conditions : noyaux installés sans leurs scriptlets, `depmod` lancé à la main, conteneur sans systemd.

## La clé MOK (`kmodgenca -a`)

`kmodgenca` écrit dans la clé le pays donné par `locale`. Sans pays, celui de Fedora met `US` ; celui du COPR échoue, et laisse une clé privée seule.

| Langue | Fedora | COPR |
|---|---|---|
| `LC_ALL=C.UTF-8` | réussi, `C=US` | échec, code 7 |
| aucune | non essayé | échec, code 7 |
| `LC_ALL=en_US.UTF-8`, `glibc-langpack-en` installé | non essayé | réussi, `C=US` |
| `LANG=C.UTF-8 LC_ADDRESS=en_US.UTF-8`, même paquet | non essayé | réussi ; échec sans le paquet |
| `LANG=fr_FR.UTF-8`, `glibc-langpack-fr` | non essayé | réussi, `C=FR` |

`LC_ALL` l'emporte sur `LC_ADDRESS` : il faut le retirer ou le changer. Une clé déjà créée est gardée dans les deux sens du remplacement (essayé).

**Ce que fait Pixodrome.** `kmodgenca` est un script bash dans les deux cas : `system/pixodrome-akmods-key` remplace la commande `locale` par une fonction exportée qui répond `US`. Vérifié le 28/12/2026 en conteneur, Fedora 44 et 45, avec `LC_ALL=C.UTF-8`, aussi après une création échouée qui a laissé une clé privée seule. La clé signe ensuite un module (v4l2loopback) pour le noyau LTO et un pour celui de Fedora, avec l'`akmods` du COPR (cas `akmods_cachyos`).

**Hors de Pixodrome.** Au démarrage, le service `akmods-keygen@` lance la même commande avec la langue du système. Avec l'`akmods` du COPR, essayé le 28/12/2026 avec un vrai systemd en conteneur (44 et 45) : clé créée avec `en_US.UTF-8` et `fr_FR.UTF-8`, `glibc-all-langpacks` installé ; aucune clé avec `C.UTF-8`. Ce dernier cas, rare, n'est pas corrigé : Pixodrome crée la clé lui-même quand il en a besoin.

## Pendant une mise à jour hors ligne

Le crochet du COPR ne voit pas la mise à jour et lance une compilation. Sa logique a été essayée avec un faux `systemctl` (`system-update-pre.target` actif, `system-update.target`
inactif). Fedora s'arrête, le COPR lance `restart akmods@K.service --no-block`. Que cet état soit bien celui d'une vraie mise à jour hors
ligne est lu, non essayé : `dnf5-offline-transaction.service` est `After=system-update-pre.target` et `Before=system-update.target`, et
l'auteur de la [PR 26](https://src.fedoraproject.org/rpms/akmods/pull-request/26) de Fedora l'a constaté en machine virtuelle.

Accepté, car l'effet est faible (déduit) :

- le module NVIDIA de Terra entre dans la même transaction que son noyau : `akmods` le trouve et n'a rien à compiler ;
- la compilation d'un autre module akmod peut être coupée par le redémarrage qui suit. Il est alors compilé au démarrage suivant, comme avec `akmods` de Fedora ;
- le noyau LTO n'est pas proposé avec une carte NVIDIA que Pixodrome prend en charge.

## Les deux paquets comparés

| | Fedora | COPR |
|---|---|---|
| Version, encore la dernière le 28/12/2026 | 0.6.2-14 (F44 : `updates`, F45 : `fedora`) | 0.6.2-22 |
| Construit le | 29/07/2026 | 08/12/2026 |
| Base des scripts | dist-git `3979c17`, 29/07/2026 | dist-git `b68a5b8`, 01/10/2025, plus un patch |

**22 > 14 ne veut pas dire « plus récent »** : le numéro élevé est choisi pour passer devant Fedora (commit CachyOS `3119522`). Même liste de fichiers, mêmes droits, mêmes unités systemd. Seuls diffèrent `akmods`, `akmods-ostree-post`, `kmodgenca`, `95-akmodsposttrans.install` et les pages de manuel.

### Ce que le COPR a en plus

| Changement | Effet |
|---|---|
| `akmods` : si `CONFIG_CC_IS_CLANG=y` dans `/lib/modules/K/build/.config`, exporte `CC=clang CXX=clang++ LD=ld.lld LLVM=1 LLVM_IAS=1` ; sinon les efface | Compile avec Clang pour un noyau Clang, avec GCC pour les autres |
| `akmods-ostree-post` : même détection | Même chose pour Silverblue (non essayé) |

### Ce que Fedora a en plus

| Commit Fedora | Changement | Sans lui (COPR) |
|---|---|---|
| `ebb52e0`, 08/01/2026, rhbz#2416536 | `kmodgenca` met `US` si le pays est vide | `kmodgenca -a` échoue (code 7) avec `C.UTF-8` ou sans langue. Il laisse un fichier `.priv` seul, sans certificat (essayé) |
| `6b27509`, 06/11/2025, PR 26 | Le crochet du noyau teste aussi `system-update-pre.target` | **`akmods@K` est lancé pendant une mise à jour hors ligne**, depuis Fedora 43 |
| `83b5a85`, 04/02/2026, rhbz#2397307 | `rpm -q --nosignature`, entrée `/dev/null` | Risque de « can't create transaction lock » avec rpm 6 (F44 et F45 ont rpm 6). Pas vu pendant ces essais |
| `ec65894`, 08/01/2026 | Nettoyage du cache avec `-mindepth 2` | Le `find` du COPR (`-mindepth 3`) ne trouve jamais les fichiers : `/var/cache/akmods` ne se vide pas |
| `80ff254`, `6615937`, 07/2026, rhbz#2501572 | `bootctl` avant `grubby`, plus de contrôle de `/boot/vmlinuz-*` | Noyau par défaut mal trouvé avec systemd-boot. Avec GRUB : pas d'effet attendu (déduit) |
| `3979c17`, 29/07/2026 | `Requires: (jq if sdubby)` | Dépendance absente, systemd-boot seulement |
| `c95fc6d`, 29/01/2026 | Aide de `--quiet` et `--verbose` | Aide incomplète |

**Refaire la comparaison** après une nouvelle version : télécharger les deux RPM avec `dnf download`, les extraire et comparer ces quatre scripts.

### D'où vient celui du COPR

- Spec dans `sources/akmods` du dépôt [CachyOS/copr-linux-cachyos](https://github.com/CachyOS/copr-linux-cachyos), construit depuis `master`. But, commit `09dbc9f` (12/01/2025) : « adds support for compiling kernel modules with clang via detection through the kernel config ».
- L'archive vient du dépôt personnel d'un développeur de CachyOS (`github.com/1Naim/akmods`). Vérifié : son contenu est identique, fichier par fichier, au commit `b68a5b8` de Fedora. Ce n'est donc pas un fork, mais un amont plus ancien avec un seul patch.
- La page du COPR avertit que l'activer « may disrupt AKMODs functionality on kernels compiled with GCC ». Avec la -22, un module se compile bien pour le noyau de Fedora (essayé avec `xone`).
- Le patch `dkms-clang.patch` du noyau LTO ne choisit pas Clang : il retire seulement des avertissements bloquants.

### Sécurité

- Rien de suspect trouvé : la seule différence avec du code publié par Fedora est le patch Clang, lu en entier.
- Mêmes droits que celui de Fedora : `akmods` tourne en root, la compilation sous l'utilisateur `akmods`.
- L'archive est téléchargée pendant la construction, sans empreinte dans le spec. Une étiquette git peut être déplacée : la vérification ci-dessus ne vaut que pour la -22.
- Dépôt : `gpgcheck=1`, `repo_gpgcheck=0`, comme tout COPR.

## Revenir au paquet de Fedora

Avec `excludepkgs=akmods` sur le COPR :
- `dnf upgrade` ne propose plus celui du COPR ;
- `dnf downgrade -y akmods` remet la 0.6.2-14, et `rpm -V` ne signale rien (essayé) ;
- `dnf distro-sync` sans nom et `dnf distro-sync --from-repo=fedora,updates akmods` le proposent aussi (`--assumeno`) ;
- **piège** : `dnf distro-sync akmods` répond « Nothing to do », et `dnf install --allow-downgrade --from-repo=…` dit qu'il est déjà installé.

## Un cas voisin : `dwarves`

`bieszczaders/kernel-cachyos-addons` contient aussi `dwarves` et `libdwarves`, 1.31-1 contre 1.32-1 dans Fedora 44 et 45 (dépôts lus le 28/12/2026). Ils ne remplaceraient ceux de Fedora que s'ils devenaient plus récents. Ils ne sont pas exclus : quatre modifications activent ce dépôt, et chacune devrait le faire.
