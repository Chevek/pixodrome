# `akmods` de CachyOS : pourquoi Pixodrome le garde avec le noyau LTO

**Question :** le COPR `bieszczaders/kernel-cachyos-lto` remplace l'`akmods` de Fedora par le sien. Faut-il l'en empêcher ?

**Réponse au 30/12/2026 : non.** Ce noyau est compilé avec Clang, et seul l'`akmods` du COPR compile un module pour lui. Avec celui de Fedora, 3 modules sur 3 échouent, et `akmods` rend quand même 0. Depuis la 0.6.2-23, c'est la seule différence entre les deux : les défauts de la -22 sont corrigés.

À lire avant de toucher à `kernel-cachyos-lto`, à `excludepkgs`, à ce que Pixodrome fait d'une clé de « db », ou quand CachyOS publie de nouveaux noyaux. Le module NVIDIA de Terra et `akmods` pendant une mise à jour : [`recherche-mises-a-jour.md`](recherche-mises-a-jour.md).

| Décidé | Dans le code |
|---|---|
| Garder l'`akmods` du COPR et l'annoncer à l'utilisateur (28/12/2026, [ticket nº 108](https://github.com/Chevek/pixodrome/issues/108)) | `notice` de `kernel-cachyos-lto`, dans `modifications.toml` |
| Ne plus contourner la création de la clé (30/12/2026) | `system/pixodrome-akmods-key` appelle `kmodgenca` tel quel |
| Attendre les noyaux corrigés avant d'accepter une clé de « db » (30/12/2026) | Rien à changer, voir « À surveiller » |

« Essayé » : exécuté, en conteneurs podman sans root, Fedora 44 et 45, résultats identiques sur les deux sauf mention. « Lu » : vu dans une source. « Déduit » : ni l'un ni l'autre.

## Ce qui a changé le 29/12/2026

La [PR nº 138](https://github.com/CachyOS/copr-linux-cachyos/pull/138) de CachyOS prend les sources d'`akmods` chez Fedora, au commit `3979c17` de Rawhide, celui de la 0.6.2-14 de Fedora. Elle remplace `1Naim/akmods`, une copie plus ancienne. Un travail automatique suit désormais Rawhide. Le COPR a construit la 0.6.2-23 le même jour, pour toutes ses versions de Fedora.

Les deux RPM comparés le 30/12/2026, Fedora 44 et 45 : mêmes fichiers, mêmes dépendances, mêmes scripts d'installation. Seuls diffèrent la détection de Clang et les pages de manuel.

| Ce que le COPR a en plus | Effet |
|---|---|
| `akmods` : si `CONFIG_CC_IS_CLANG=y` dans `/lib/modules/K/build/.config`, exporte `CC=clang CXX=clang++ LD=ld.lld LLVM=1 LLVM_IAS=1` ; sinon les efface | Compile avec Clang pour un noyau Clang, avec GCC pour les autres |
| `akmods-ostree-post` : même détection | Même chose pour Silverblue (non essayé) |

| Défaut de la -22 | Avec la -23 |
|---|---|
| `kmodgenca -a` échouait (code 7) sans pays dans la langue, et laissait une clé privée seule ([nº 136](https://github.com/CachyOS/copr-linux-cachyos/issues/136)) | Corrigé, essayé : clé créée, `C=US`, avec `LC_ALL=C.UTF-8`, `LANG=C.UTF-8`, `LANG=fr_FR.UTF-8` sans son paquet de langue, sans langue, et à côté d'une clé privée seule |
| Une compilation partait pendant une mise à jour hors ligne ([nº 137](https://github.com/CachyOS/copr-linux-cachyos/issues/137)) | Corrigé, lu : le crochet teste aussi `system-update-pre.target`, comme celui de Fedora |
| `/var/cache/akmods` ne se vidait pas, verrou possible avec rpm 6, noyau par défaut mal trouvé avec systemd-boot | Corrigés, lus : mêmes scripts que Fedora |

Le service `akmods-keygen@`, qui lance la même commande au démarrage, avait le même défaut de langue. Il n'a pas été relancé avec la -23.

**23 > 14 ne veut pas dire « plus récent »** : le numéro élevé est choisi pour passer devant Fedora (commit CachyOS `3119522`). **Refaire la comparaison** après une nouvelle version : télécharger les deux RPM avec `dnf download`, les extraire, et comparer leurs fichiers et `rpm -qp --requires --scripts`.

## À surveiller : la clé de « db »

Un noyau CachyOS refuse un module signé par une clé qui n'est que dans « db » ([nº 101](https://github.com/CachyOS/copr-linux-cachyos/issues/101)). La [PR nº 139](https://github.com/CachyOS/copr-linux-cachyos/pull/139) leur ajoute le correctif que Fedora a déjà. Elle est **fusionnée** depuis le 30/12/2026 à 18 h 38 UTC, dans les recettes de tous leurs noyaux. Au 31/12/2026, **aucun noyau publié ne l'a** : le COPR n'en a construit aucun depuis.

| Noyau du catalogue | Dernière version publiée | Construite le |
|---|---|---|
| `kernel-cachyos-lto` | 7.4.0-5.cachyos1.lto | 26/12/2026 |
| `kernel-cachyos` (GCC) | 7.4.0-5.cachyos1 | 26/12/2026 |
| `kernel-cachyos-lts` | 6.18.70-1.cachylts1 | 24/12/2026 |

Il n'existe qu'une construction d'essai du noyau GCC, dans `kernel-cachyos-dev`. CachyOS dit qu'elle démarre en machine virtuelle ; Pixodrome ne l'a pas essayée.

**Piège :** cette construction porte le numéro du noyau déjà publié, 7.4.0-5.cachyos1. Un numéro de version ne dit donc pas à lui seul si un noyau a le correctif. Regarder la date de construction, dans les pages « Builds » de [`kernel-cachyos-lto`](https://copr.fedorainfracloud.org/coprs/bieszczaders/kernel-cachyos-lto/builds/) et de [`kernel-cachyos`](https://copr.fedorainfracloud.org/coprs/bieszczaders/kernel-cachyos/builds/) : après la fusion. Puis vérifier que la recette du paquet source contient le correctif `03d4694fa651`.

Une fois les noyaux LTO, GCC et LTS publiés avec lui, essayer d'abord en machine virtuelle un module signé par une clé de « db » seule (essai Z de [`essai-machine-virtuelle.md`](essai-machine-virtuelle.md)). S'il se charge, revoir :

- l'exception `*cachy*` de `check_key`, dans `system/pixodrome-signatures` ;
- la condition sur la carte NVIDIA de `is_signed_by_former_key`, dans `crates/engine/src/former_key.rs` ;
- le nouveau certificat (`renew`) de `system/pixodrome-akmods-key`.

La clé locale reste une clé MOK dans tous les cas : en mettre une dans « db » demande le Setup Mode ([ADR 0011](../docs/adr/0011-une-seule-cle-locale-enrolee-en-mok.md)). Le correctif servira surtout à qui a déjà mis sa propre clé dans « db ».

## Les solutions écartées

- **Exclure celui du COPR** (`excludepkgs`) : plus aucun module akmod ne se compilerait pour le noyau LTO, sans message.
- **Garder celui de Fedora et lui donner les variables de Clang** : il faudrait le faire par noyau, car les exporter pour tout le service casse les noyaux GCC (essayé). Aucun mécanisme n'a été essayé.
- **Correction de fond**, hors de Pixodrome : que Fedora reprenne la détection de Clang. Aucune demande de ce genre trouvée chez Fedora le 28/12/2026.

Une machine qui n'a que le noyau LTO et aucun paquet `akmod-*` ne perdrait rien sans l'`akmods` du COPR (déduit) : le noyau lui-même n'en a pas besoin (lu dans son spec).

## Essai : qui compile quoi

Noyau `kernel-cachyos-lto` 7.4.0-5.cachyos1.lto (Clang 22.1.8 sur F44, 23.1.8 sur F45), GCC 16.2.1.
Noyau GCC de contrôle : 7.3.11 de Fedora. Commande : `akmods --force --kernels K --akmod NOM` le 28/12/2026 ; sans `--akmod` pour la -23, le 30/12/2026.

| `akmods` | Noyau | v4l2loopback 0.15.4 | xone 0.6.2 | nvidia 620.85.02 (Terra) |
|---|---|---|---|---|
| Fedora -14 | LTO | échec | échec | échec |
| COPR -22 | LTO | réussi | réussi | réussi |
| COPR -23 | LTO | réussi | – | – |
| Fedora -14 | GCC | – | réussi | – |
| COPR -22 | GCC | – | réussi | – |
| COPR -23 | GCC | réussi | – | – |
| Fedora -14 avec les 5 variables exportées | LTO | – | réussi | – |
| Fedora -14 avec les 5 variables exportées | GCC | – | échec | – |

Le patch de Clang n'a pas changé entre la -22 et la -23 (lu dans la PR nº 138).

- `akmods` rend 0 dans **tous** les cas du 28/12/2026, échecs compris. Seuls le module absent et le journal `*.failed.log` montrent l'échec.
- Erreurs de v4l2loopback et xone : `gcc: error: unrecognized command-line option '-mretpoline-external-thunk'`, `'-fsplit-lto-unit'`,
  `'-mstack-alignment=8'`, etc., avec `warning: the compiler differs from the one used to build the kernel`.
- nvidia échoue autrement : ses sources passent la compilation avec des messages au format de Clang, puis le `ld` de GNU s'arrête sur
  `nvidia/nv-platform.o: file not recognized: file format not recognized`. Déduit : le module choisit Clang de lui-même, mais pas `ld.lld`,
  et `ld` ne lit pas les objets LTO de Clang.
- Modules du COPR (-22) : section `.comment` = Clang de la même version que le noyau ; `vermagic` = `7.4.0-5.cachyos1.lto.fcNN.x86_64 SMP preempt mod_unload`,
  égal à celui d'un module du noyau ; `.gnu.linkonce.this_module` de 0x540 octets, comme lui ; signés en sha256 par la clé d'akmods.
- `xone_gip` compilé par Fedora avec les variables et par le COPR (-22) : `.text`, `.init.text`, `.modinfo` et `this_module` identiques. Les variables
  sont donc la seule chose qui manque à Fedora pour ce module.
- Aucun de ces modules n'a été chargé : un conteneur ne le permet pas.

Conditions : noyaux installés sans leurs scriptlets, `depmod` lancé à la main, conteneur sans systemd.

## D'où vient celui du COPR, et sécurité

- Spec dans `sources/akmods` du dépôt [CachyOS/copr-linux-cachyos](https://github.com/CachyOS/copr-linux-cachyos). But, commit `09dbc9f` (12/01/2025) : « adds support for compiling kernel modules with clang via detection through the kernel config ».
- La page du COPR avertit que l'activer « may disrupt AKMODs functionality on kernels compiled with GCC ». Un module se compile pourtant bien pour le noyau de Fedora (essayé, voir plus haut).
- Le patch `dkms-clang.patch` du noyau LTO ne choisit pas Clang : il retire seulement des avertissements bloquants.
- Rien de suspect trouvé : la seule différence avec le paquet de Fedora est le patch Clang, lu en entier.
- Mêmes droits que celui de Fedora : `akmods` tourne en root, la compilation sous l'utilisateur `akmods`.
- Les sources sont téléchargées pendant la construction, sans empreinte dans le spec, mais à un commit fixe du dépôt de Fedora.
- Dépôt : `gpgcheck=1`, `repo_gpgcheck=0`, comme tout COPR.

## Revenir au paquet de Fedora

Essayé avec la -22. Avec `excludepkgs=akmods` sur le COPR :
- `dnf upgrade` ne propose plus celui du COPR ;
- `dnf downgrade -y akmods` remet la 0.6.2-14, et `rpm -V` ne signale rien ;
- `dnf distro-sync` sans nom et `dnf distro-sync --from-repo=fedora,updates akmods` le proposent aussi (`--assumeno`) ;
- **piège** : `dnf distro-sync akmods` répond « Nothing to do », et `dnf install --allow-downgrade --from-repo=…` dit qu'il est déjà installé.

## Un cas voisin : `dwarves`

`bieszczaders/kernel-cachyos-addons` contient aussi `dwarves` et `libdwarves`, 1.31-1 contre 1.32-1 dans Fedora 44 et 45 (dépôts lus le 28/12/2026). Ils ne remplaceraient ceux de Fedora que s'ils devenaient plus récents. Ils ne sont pas exclus : quatre modifications activent ce dépôt, et chacune devrait le faire.
