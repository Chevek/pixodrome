# Noyaux : lequel est installé, lequel démarre, lequel est refusé

Quel noyau Pixodrome propose, comment il devient celui par défaut et le reste, et que faire quand Secure Boot en refuse un. À lire avant de toucher aux modifications `kernel-*`, à `system/pixodrome-default-kernel` ou à un crochet de `kernel-install`, ou quand le mauvais noyau démarre.

Ailleurs :

- entrée EAC : [`eac.md`](eac.md) ; clé locale et Setup Mode : [`secure-boot.md`](secure-boot.md) ;
- pilote NVIDIA, réparation, série 580 côté pilote : [`nvidia.md`](nvidia.md) ; module compilé avant un redémarrage : [`mises-a-jour.md`](mises-a-jour.md#module-nvidia-compilé-davance) ;
- `akmods` du COPR de CachyOS, preuves : [`recherche-akmods-cachyos.md`](recherche-akmods-cachyos.md) ;
- noyau OGC et noyau EAC de CachyOS : [`recherche-noyaux-signes.md`](recherche-noyaux-signes.md) et [ADR 0009](../docs/adr/0009-noyaux-reconnus-ogc-oui-cachyos-eac-non.md) ; réglages propres à un noyau : [`recherche-configuration-par-noyau.md`](recherche-configuration-par-noyau.md) ;
- CachyOS sur demande avec Secure Boot : [ADR 0008](../docs/adr/0008-cachyos-sur-demande-avec-secure-boot.md) ; ce qui n'est pas essayé : [`reste-a-verifier.md`](reste-a-verifier.md).

« Essai J » : essai en machine virtuelle, daté dans [`resultats-machine-virtuelle.md`](resultats-machine-virtuelle.md). « Cas … » : `tests/containers/leftovers.sh`, sur Fedora 44 et 45.

| Question | Code | Tests |
|---|---|---|
| Quel noyau proposer | `kernel-cachyos-*` dans `modifications.toml`, `crates/engine/src/cachyos.rs` | `crates/engine/tests/cachyos.rs`, `crates/engine/tests/real_catalogue.rs` |
| Noyau par défaut | `system/pixodrome-default-kernel`, `system/98-pixodrome-driver-default.install`, `system/98-pixodrome-fedora-default.install` | `tests/driver-default.sh`, `tests/fedora-default.sh`, `tests/signed-default.sh`, cas `signed_default`, `driver_default`, `driver_default_580xx`, `default_kernel`, `default_kernel_nvidia`, `lts_580xx` |
| Noyau repris dans l'archive de Fedora | `system/pixodrome-fedora-kernel`, `system/pixodrome-driver-kernel` | `tests/fedora-kernel.sh`, `tests/driver-kernel.sh`, cas `kept_kernel_580xx`, `no_kernel_580xx` |
| Quels noyaux ont le module NVIDIA | `system/pixodrome-driver-module` | `tests/driver-module.sh` |
| Secure Boot accepte-t-il un noyau, ou son module NVIDIA ? | `system/pixodrome-signatures` | `tests/signatures.sh`, cas `signed_default`, `driver_kernel`, `cachyos_nvidia` |
| Signature de CachyOS | `system/96-pixodrome-sign.install`, `kernel-cachyos-local-signing` | `tests/signing.sh`, cas `local_signing`, `boot_states` |
| Noyau refusé | `crates/engine/src/decided/explained.rs` | `crates/engine/tests/real_catalogue.rs`, cas `refused_kernel` |

## Quel noyau CachyOS, pour quel ordinateur ?

L'utilisateur voit un seul choix, « CachyOS Kernel », jamais coché au départ, avec ou sans Secure Boot : aucun gain en jeu n'est démontré ([ADR 0008](../docs/adr/0008-cachyos-sur-demande-avec-secure-boot.md)). La variante suit le processeur et la carte. Demander ou refuser n'importe laquelle vaut pour celle de l'ordinateur (`crates/engine/src/cachyos.rs`).

- **Déjà installé** : ce noyau reste retenu, avec ses réglages et sa place par défaut, sans être demandé. S'il ne convient plus à la carte, il reste aussi, mais la variante qui convient ne vient que sur demande.
- **Carte NVIDIA absente des listes** : ni pilote ni noyau d'office. **Carte trop ancienne** : comme sans carte NVIDIA.
- **« Protected Games » en place** : ce pilote ne va qu'avec le noyau Fedora. Le plan le garde, laisse CachyOS de côté, et propose d'ajouter « Performance » avec lui (`kernel-needs-driver`). Si un noyau CachyOS installé reste quand même dans le plan, par exemple parce qu'une clé inconnue écarte ce pilote, ce qui a besoin de ce noyau, comme KSM, peut venir.
- **Sans Secure Boot** : le texte montré avant le choix dit que ce noyau ne démarrera plus si Secure Boot est activé sans repasser par Pixodrome.

| Modification | Paquet, COPR `bieszczaders/…` | Processeur | Carte | Secure Boot |
|---|---|---|---|---|
| `kernel-cachyos-lto` | `kernel-cachyos-lto` | x86-64-v3 | aucune NVIDIA | signé par la clé locale, sur demande |
| `kernel-cachyos-gcc` | `kernel-cachyos` | x86-64-v3 | NVIDIA, série actuelle | signé par la clé locale, sur demande |
| `kernel-cachyos-lts` | `kernel-cachyos-lts`, COPR `kernel-cachyos` | x86-64-v2 seulement, ou v2 et plus avec la série 580 | toutes | signé par la clé locale, sur demande |

Un processeur sous x86-64-v2 garde le noyau Fedora. Le niveau vient de `flags` dans `/proc/cpuinfo`, où LZCNT se nomme `abm` et SSE3 `pni` ([définition des niveaux](https://gitlab.com/x86-psABIs/x86-64-ABI)).

**LTO ou GCC ?** Les deux recettes ne diffèrent que par l'option LTO. Phoronix (Linux 6.19) : peu de changement sur la plupart de 163 tests, environ 6 % sur une vingtaine. Aucune mesure trouvée en jeu. LTO pour AMD et Intel ; GCC pour NVIDIA, dont le module devrait sinon être compilé avec Clang.

**Ne pas exclure l'`akmods` du COPR LTO** (`excludepkgs`), et ne pas remettre celui de Fedora : lui seul compile avec Clang les modules de ce noyau. Celui de Fedora échoue pour tous, et rend quand même 0. Le COPR `kernel-cachyos` ne fournit que des noyaux (`dnf repoquery` du 28/12/2026, Fedora 44 et 45).

Aucun réglage SELinux n'est nécessaire pour charger leurs modules : `domain_kernel_load_modules` est actif d'origine (lu le 28/12/2026 dans `selinux-policy-targeted` 44.12 et 45.35, sans l'installer). Les modifications le réglaient avant cette date, pour rien.

### Série 580 : seulement le noyau LTS

Décision du mainteneur, 28/12/2026 ([ticket nº 107](https://github.com/Chevek/pixodrome/issues/107)) : une carte limitée au pilote 580 ne se voit proposer que `kernel-cachyos-lts`, même à côté d'une carte récente. Si le noyau CachyOS courant est déjà là, le LTS vient sur demande, et Pixodrome **laisse l'autre installé**.

Raison : le pilote 580.196.11 ne se compile pas pour le noyau courant, 7.4.0. Le COPR compile le LTS pour x86-64-v2, avec `sched_ext` (configuration du paquet 6.18.70 lue le 28/12/2026).

Quand le noyau courant est déjà installé :

- si le LTS est demandé ou déjà là, le plan dit que l'autre reste (`superseded-kernel`), et aucune commande ne le retire. L'utilisateur peut le faire une fois démarré sur le LTS : `sudo dnf remove kernel-cachyos-core kernel-cachyos-devel` ;
- `pixodrome-default-kernel cachyos` met le LTS avant les autres noyaux CachyOS tant que le pilote 580 est là, même si un autre a encore son module (`pixodrome-driver-module order`) ;
- si l'ordinateur tourne justement sur le noyau sans module, seule la réparation du pilote est permise. Elle met par défaut un autre noyau, voir [`nvidia.md`](nvidia.md#pour-quel-noyau-le-pilote-est-il-compilé-). Après le redémarrage sur ce noyau, le LTS peut être demandé.

Vérifié le 28/12/2026 en conteneur (cas `lts_580xx`), avec les vrais noyaux, `grubby`, `akmods` et le pilote de Terra : réparation sur 7.4.0-5, qui rend le noyau Fedora 7.3.11 par défaut ; passage au LTS 6.18.70, compilé et mis par défaut sans aucun retrait, gardé après une réinstallation de l'autre ; retrait de l'autre par la commande montrée. `uname -r` et la carte étaient simulés. Refait le 29/12/2026, Fedora 44 et 45, avec le LTS demandé par l'utilisateur.

### CachyOS avec NVIDIA et Secure Boot actif

Possible avec « Performance » et la clé locale, qui signe les deux. Sur demande seulement, et jamais avec « Protected Games ».

**La clé locale convient parce qu'elle est une clé MOK.** Le noyau CachyOS du COPR refuse un module signé par une clé de « db », ce que Fedora accepte grâce à un correctif maison ([ticket 101](https://github.com/CachyOS/copr-linux-cachyos/issues/101)). Une [PR](https://github.com/CachyOS/copr-linux-cachyos/pull/139) fusionnée le 30/12/2026 l'ajoute à tous leurs noyaux, mais aucun noyau publié ne l'a encore au 31/12/2026 ([ce qu'elle changera](recherche-akmods-cachyos.md#à-surveiller--la-clé-de--db-)). Une [ancienne clé personnelle](secure-boot.md#une-ancienne-clé-personnelle--quitter-cette-clé), qui n'est que dans « db », fait donc démarrer ce noyau sans son pilote : à côté d'une carte NVIDIA, connue ou possible, sa signature ne compte pas (`is_signed_by_former_key`, `crates/engine/src/former_key.rs`), pour le plan comme pour l'assistant root.

| Départ, sans la clé | Premier passage | Second passage, clé confirmée |
|---|---|---|
| aucun pilote | la clé et « Performance », pour le noyau Fedora | CachyOS, le module pour lui, puis la place par défaut |
| « Performance » en place | la clé | de même |
| « Protected Games » en place, CachyOS seul demandé | rien pour CachyOS : le plan dit qu'il lui faut « Performance », et propose d'ajouter les deux | |
| « Protected Games » en place, les deux demandés | la clé | « Performance », puis CachyOS |

Écran MOK manqué : le noyau Fedora démarre, et la clé est redemandée. Clé déjà enrôlée : un seul passage. Demander CachyOS et « Protected Games » ensemble est refusé.

**La même clé dans « db » et dans MOK convient aussi** : CachyOS 7.4.0-5 démarre et accepte le module, alors qu'il le refuse avec la clé seulement dans « db » (« Key was rejected by service »). Vérifié le 28/12/2026 en machine virtuelle, Fedora 45 GNOME, Secure Boot actif, pilote 620.85.02 de Terra, fausse carte, un seul essai par cas.

**Le pilote en place est-il refusé partout ?** Sous un noyau CachyOS, un pilote signé par une clé de « db » est refusé, alors que le noyau Fedora l'accepte. Le remplacer en même temps que la clé est demandée ferait perdre un pilote qui marche ailleurs. Le passage unique ([règle](secure-boot.md#la-clé-locale-dabord)) demande donc que le noyau en cours le refuse **et** qu'aucun autre noyau installé ne l'accepte (`pixodrome-signatures driver`). Le plan ne lit pas le noyau par défaut sans root : il ne suppose pas lequel démarrera. Dans le doute, le pilote reste, et il faut deux passages.

**Carte sans réponse** : aucun noyau CachyOS ne vient, car c'est la carte qui décide de la variante et du pilote.

Vérifié le 29/12/2026 en conteneur, Fedora 44 et 45, série actuelle (GCC) et série 580 (LTS), cas `cachyos_nvidia` et `cachyos_nvidia_580xx` : vrais paquets, vrai module d'`akmods`, vraies signatures, vrai `grubby`, faux `mokutil` et firmware simulé. La même clé, seulement dans « db » : le noyau démarre, refuse le module, et le pilote retourne au noyau Fedora. En machine virtuelle, fausse carte, 29/12/2026 (essai X) : LTO et GCC 7.4.0-5 sur Fedora 45, LTS 6.18.70 sur Fedora 44 démarrent avec Secure Boot et acceptent le module, mais le refusent sans signature ou signé par une autre clé. Aucune vraie carte.

## Comment le noyau CachyOS est-il signé ?

`96-pixodrome-sign.install` signe chaque noyau dont la version contient `cachy` (`cachyos1`, ou `cachylts1` pour le LTS), sauf `cachyos-eac`, à son installation, que Secure Boot soit actif ou non. Le noyau Fedora garde sa seule signature d'origine ([ADR 0005](../docs/adr/0005-entree-eac-avec-le-noyau-fedora.md)).

**Avec quelle clé ?** La clé locale, si elle est vraiment enrôlée ([ADR 0011](../docs/adr/0011-une-seule-cle-locale-enrolee-en-mok.md)). Sinon aucune : le crochet dit pourquoi, et DNF continue. Une signature déjà là reste : un noyau signé par une ancienne clé personnelle démarre toujours, et reçoit en plus celle de la clé locale, qui survit au retour aux clés d'usine.

**Comment `/boot` reste-t-il sain ?** Le crochet écrit `/boot/.pixodrome-signing`, le vérifie avec `sbverify`, l'écrit sur le disque, puis remplace le noyau d'un seul coup. Pièges, vus en conteneur le 28/12/2026 (`sbsigntools` 0.9.5) :

- `/boot` plein, `sbsign` laisse un fichier coupé et rend quand même 0 ; `sbverify` plante sur ce fichier. Seule la vérification le voit ;
- `sbsign` signe aussi un noyau d'origine coupé, et `sbverify` l'accepte ensuite. Le crochet part donc de `/lib/modules/VERSION/vmlinuz`, sauf si la copie de `/boot`, plus longue, a déjà une signature à garder ;
- un crochet de `kernel-install` qui échoue empêche les suivants (systemd 259 et 262), dont celui qui choisit le noyau par défaut (98). À l'installation d'un noyau, celui-ci (96) et celui de l'entrée EAC (97) ne rendent donc jamais d'erreur. Vu le 30/12/2026 en machine virtuelle, Fedora 44 : `/boot` plein, le crochet EAC échouait, et le noyau CachyOS non signé restait par défaut ;
- si l'ordinateur s'arrête pendant la signature, `.pixodrome-signing` reste : l'installation ou le retrait suivant l'efface.

Un noyau resté sans signature ne devient pas celui par défaut si Secure Boot est actif, quelle que soit la carte et même sans aucun choix ([règle](#jamais-un-noyau-ni-un-pilote-que-secure-boot-refuse)). La place à prévoir est celle d'un noyau de plus.

`kernel-cachyos-local-signing` signe les noyaux déjà là et prépare les suivants. Elle vient d'office quand un noyau CachyOS est dans `/boot` et que la clé locale est enrôlée. Sans noyau, les commandes de `kernel-cachyos-*` posent le crochet avant DNF : le noyau arrive signé. Elle est incompatible avec `akmods-key-removal`, qui [retire cette clé](secure-boot.md#revenir-aux-jeux-protégés) : le noyau reste alors installé, mais Secure Boot le refuse. Sans root, sa vérification lit la copie du certificat, pour **chaque** noyau CachyOS de `/boot` : un seul non signé, ou signé par une autre clé, et la signature est à faire. Tous signés, mais par le crochet d'une autre version de Pixodrome : une mise à jour est disponible, et ils démarrent.

Vérifié le 29/12/2026 en conteneur, Fedora 44 et 45 (cas `local_signing`), vrais noyaux LTO, vraie clé d'`akmods`, vraies signatures, vrai `grubby`, firmware simulé : signature à l'installation par DNF seul, `/boot` vraiment plein, arrêt pendant l'écriture, clé recréée par `akmods`, suppression demandée, partie secrète absente ou abîmée. Chaque fois, DNF réussit et le noyau est celui du paquet ou un noyau signé entier. La partie secrète n'est ni ailleurs sur le disque, ni dans les messages. En machine virtuelle, Fedora 45, 29/12/2026 (essais W et Z) : mise à jour par DNF seul, `/boot` plein et clé recréée, avec un démarrage à chaque étape.

Le moteur juge tous les noyaux CachyOS ensemble, ceux hors du catalogue compris (`kernel_verdict`, `crates/engine/src/secure_boot.rs`) :

- la clé locale les signe, ou va le faire : ils conviennent ;
- **une autre clé MOK** les signe, le plus souvent l'ancienne clé d'`akmods`, encore enrôlée après qu'il en a créé une autre (`pixodrome-signatures cachyos mok`, 29/12/2026) : ils démarrent, gardent leur place, et rien n'est annoncé. Mais plus rien ne signe la version suivante, qui ne deviendra pas le noyau par défaut : rien de nouveau ne s'appuie donc sur eux, et la clé d'aujourd'hui vient dès que l'utilisateur la demande ;
- aucune clé acceptée ne les signe : ils sont refusés, et ne démarrent pas ;
- une **ancienne clé personnelle** est dans le firmware : `pixodrome-signatures cachyos` dit, sans root, si les clés du firmware les acceptent tous. Oui, sans carte NVIDIA : rien n'est annoncé. Oui, avec une carte NVIDIA de la série actuelle ou 580, ou absente des listes : ils démarrent, mais refusent le pilote. Le plan les annonce avec cette cause, et retient le noyau Fedora par défaut ;
- pas de réponse : ils sont peut-être signés. Avec une de ces cartes, ils ne conviennent dans aucun cas : le plan les annonce sans dire laquelle des deux causes est la bonne, et retient le noyau Fedora par défaut. Sans elles, il n'affirme rien. Avant d'activer Secure Boot, ce doute suffit pour demander d'abord le noyau Fedora par défaut.

Le noyau EAC de CachyOS (`7.3.9-1-cachyos-eac`), qu'un utilisateur peut ajouter lui-même, garde sa seule signature : EAC refuserait une signature de plus. Il n'est donc ni signé, ni contrôlé, ni choisi par défaut. Pixodrome ne le propose pas ([ADR 0009](../docs/adr/0009-noyaux-reconnus-ogc-oui-cachyos-eac-non.md)).

Vérifié le 29/12/2026 en conteneur (cas `boot_states`), plan lancé par un utilisateur ordinaire, avec de vrais noyaux, de vraies signatures et les crochets lancés par DNF : noyau non signé, signé par une autre clé, réinstallé, crochet d'une autre version, noyau LTS. Avec l'ancienne clé personnelle, le même jour : cas `former_personal_key`, et `former_personal_key_driver` pour NVIDIA.

### Ce noyau se protège-t-il autant que celui de Fedora ?

Non. Avec Secure Boot actif, le noyau de Fedora se verrouille seul (*lockdown*, niveau *integrity*) : même un programme lancé en administrateur ne peut pas modifier le noyau pendant qu'il tourne. Celui de CachyOS n'a pas cette option (`CONFIG_LOCK_DOWN_IN_EFI_SECURE_BOOT`) et ne se verrouille pas. L'avertissement de `kernel-cachyos-lto` et de `kernel-cachyos-lts` le dit, sans ce terme.

Lu le 29/12/2026 dans la configuration des paquets, Fedora 44 et 45 : option présente dans `kernel-core` 7.3.11, absente de `kernel-cachyos-lto-core` 7.4.0-5 et de `kernel-cachyos-lts-core` 6.18.70. Pour le voir sur un ordinateur : `cat /sys/kernel/security/lockdown`, dont le niveau actif est entre crochets. Relevé le 29/12/2026 en machine virtuelle, Secure Boot actif : `none` avec CachyOS LTO, GCC et LTS, `integrity` avec le noyau de Fedora.

## Comment un noyau devient-il celui par défaut ?

**Fedora met par défaut le dernier noyau installé, quelle que soit son origine** (`UPDATEDEFAULT=yes` dans `/etc/sysconfig/kernel`). À chaque installation, `20-grub.install` puis `95-set-boot-entry.install` écrivent `saved_entry` dans `grubenv`. Constaté le 25/12/2026 en conteneur, `grubby` 8.40-88.fc44 et 8.40-91.fc45, en alternant quatre noyaux Fedora et CachyOS : le dernier, à chaque fois. Donc :

- une mise à jour de CachyOS le remet par défaut, même sans réglage de Pixodrome ;
- retirer `cachy-default.actions` ne suffit pas pour revenir à Fedora ;
- `UPDATEDEFAULT=no` non plus : le défaut reste sur l'ancien noyau. Quand DNF le retire, `saved_entry` ne désigne plus rien et `grubby` prend la première entrée, celle de CachyOS.

Pixodrome a donc deux choix, qui s'annulent l'un l'autre, et une règle qui vient avec le pilote NVIDIA, quel que soit le choix. Tout passe par `pixodrome-default-kernel` :

| Choix ou règle | Ce qui le garde après une mise à jour | Fichiers dans `/etc` |
|---|---|---|
| `kernel-cachyos-default` | le greffon `actions` de DNF, à l'arrivée ou au retrait de `kernel*`, et à l'arrivée de `kmod-nvidia*` | `dnf/libdnf5-plugins/actions.d/cachy-default.actions` |
| `kernel-fedora-default` | un crochet de `kernel-install`, après ceux de Fedora, à chaque ajout ou retrait ; et le greffon à l'arrivée de `kmod-nvidia*` | `kernel/install.d/98-pixodrome-fedora-default.install`, `dnf/libdnf5-plugins/actions.d/pixodrome-fedora-default.actions` |
| « Performance », « Protected Games », un noyau CachyOS ou sa signature (`driver`) | un crochet de `kernel-install`, à chaque ajout ou retrait ; et le greffon à l'arrivée de `kmod-nvidia*` | `kernel/install.d/98-pixodrome-driver-default.install`, `dnf/libdnf5-plugins/actions.d/pixodrome-driver-default.actions` |

Les scripts sont copiés dans `/etc/kernel/install.d` pour servir encore sans Pixodrome. Retirer Pixodrome emporterait `libdnf5-plugin-actions`, dont lui seul a besoin : les quatre pilotes et les deux choix le marquent donc comme installé par l'utilisateur. Une copie différente de celle du paquet rend la modification « à faire » : une machine déjà préparée reçoit ainsi la nouvelle règle.

Vérifié le 25/12/2026 (cas `default_kernel`) : le noyau Fedora reste par défaut après une mise à jour de CachyOS et suit celles de Fedora ; retiré, un autre noyau Fedora prend sa place ; l'entrée EAC n'est jamais choisie ; sans noyau Fedora utilisable, la modification échoue sans rien changer. Avec de vrais démarrages : essais J et R.

### Pièges

- **Deux entrées pour un noyau.** `grubby --set-default=/boot/vmlinuz-…` prend la première entrée de ce noyau dans son propre ordre (`sort -Vr` sur les noms de fichiers). Celle d'EAC passe avant les habituelles si l'identifiant de la machine commence par un chiffre, soit 10 fois sur 16, et devenait l'entrée par défaut (constaté le 27/12/2026, Fedora 44 et 45). Le script choisit donc l'entrée habituelle par son numéro (`--set-default-index`). Ne jamais appeler `grubby --set-default` ailleurs.
- **`/boot/boot/vmlinuz-…`** : réponse de `grubby --default-kernel` sans partition séparée pour `/boot`. Ne comparer que le nom du fichier.
- **`GRUB_DEFAULT`** : si `/etc/default/grub` n'a pas `GRUB_DEFAULT=saved`, GRUB ne lit pas le choix de `grubby`, et un autre noyau démarre. `kernel-fedora-default` et `kernel-cachyos-default` le vérifient et échouent sans rien changer (`tests/fedora-default.sh`). Le plan le dit avant toute installation, sans root (`default-kernel-ignored`, dans [`plan-json.md`](../docs/plan-json.md#avertissements)), aussi pour un pilote NVIDIA, et le bilan le répète. La dernière valeur du fichier compte ; sans fichier ou sans valeur, GRUB prend sa première entrée. Après une mise à jour, rien n'échoue. `pixodrome-default-kernel set`, appelé quand un pilote NVIDIA arrive, ne le vérifie pas : son échec arrêterait l'installation du pilote signé avant la demande de sa clé.
- **Retrait à la main du noyau CachyOS par défaut** : la règle `kernel*:out` choisit de nouveau. Le greffon `actions` lance une même commande une seule fois par transaction, même si `:in` et `:out` la demandent, et un échec n'y est que noté sans `raise_error=1` (lu dans la source de DNF 5.4.10.0, le 28/12/2026). `out` couvre aussi l'ancienne version d'un paquet mis à jour.

### Jamais un noyau sans son module NVIDIA

Avec une carte NVIDIA et un pilote installé, un noyau ne devient celui par défaut que s'il a le module de ce pilote : signé par Universal Blue pour le pilote signé, de la même version que le pilote pour ceux de Terra et de RPM Fusion. `system/pixodrome-driver-module check [NOYAU]` est seul à le dire, sans root. Un noyau sans son image de démarrage (`/boot/initramfs-NOYAU.img`) ne compte jamais, même sans carte NVIDIA. Les deux choix suivent ces règles :

- **à la demande**, le module qui manque au noyau le plus récent est compilé aussitôt. S'il ne se compile pas, un noyau plus ancien du même choix convient ; sinon la modification échoue ;
- **après une mise à jour faite hors de Pixodrome**, le nouveau noyau attend son module. `akmods` le compile en arrière-plan, puis l'arrivée de `kmod-nvidia*` déclenche le changement ;
- **après une mise à jour hors ligne**, le crochet d'`akmods` ne compile rien, et `akmods.service` ne compile au démarrage que pour le noyau en cours : le nouveau n'aurait jamais son module. Pixodrome active donc `akmods@NOYAU.service`, qui le compile au démarrage suivant, puis le désactive. Le nouveau noyau ne sert qu'au redémarrage d'après ;
- **plus aucun noyau du choix n'a le module**, comme après une mise à jour du pilote : avec CachyOS, un noyau Fedora qui l'a prend la place ; sinon, voir « nouveau pilote » ci-dessous.

**Sans aucun choix**, un pilote installé par Pixodrome suffit (décision du 28/12/2026, [ticket nº 136](https://github.com/Chevek/pixodrome/issues/136)). `pixodrome-default-kernel driver` part de ce que Fedora vient de faire :

- le noyau par défaut compte : rien ne change, même si l'utilisateur en a choisi un ancien à la main ;
- sinon, le plus récent de la même origine qui compte prend sa place, ou à défaut celui d'une autre origine. `/var/lib/pixodrome/waiting-kernel` note celui qui attend, et il revient dès que son module arrive ;
- aucun noyau n'a le module : voir ci-dessous ;
- avec un choix, la même commande suit ce choix : l'ordre des crochets ne compte pas ;
- sans carte, sans pilote, ou avec celui de RPM Fusion : Fedora décide seule, sauf si Secure Boot refuse le noyau qu'elle vient de mettre par défaut. Un noyau accepté prend alors sa place. Les commandes de `kernel-cachyos-*` posent cette règle **avant** le noyau (29/12/2026) : une étape suivante peut échouer ou être refusée sans qu'un noyau CachyOS non signé démarre par défaut. Sans CachyOS ni pilote de Pixodrome, rien n'est posé.

**Nouveau pilote et nouveau noyau dans la même mise à jour**, faite par DNF, GNOME Logiciels ou Discover : plus aucun module n'a la bonne version, et rien ne dit que le pilote se compile pour le nouveau noyau. Avec ou sans choix :

- le noyau qui avait le module de l'ancienne version garde la place : d'abord le noyau gardé (`waiting-kernel`), puis le plus récent de la même origine, puis d'une autre (seulement Fedora si l'utilisateur l'a choisi) ;
- au démarrage suivant, `akmods` compile le pilote pour lui **et** pour le nouveau, qui prend la place dès qu'il a son module. Un ordinateur ordinaire a donc le nouveau noyau un redémarrage plus tard ;
- un noyau pour lequel cette version du pilote ne se compile pas (`pixodrome-driver-module failures`) n'est plus préféré : au noyau suivant, le plus récent est essayé, et l'ordinateur ne reste pas sur un vieux noyau pour rien ;
- sans `akmods`, ou si aucun noyau n'a jamais eu le module : le plus récent démarre, et `akmods` compile à ce démarrage.

Vérifié le 29/12/2026 en conteneur, Fedora 44 et 45 (cas `kept_kernel_new_driver_580xx`) : pilote 580.196.07 puis 580.196.11 de Terra, avec un nouveau noyau dans la même transaction de DNF. 7.2.15, gardé, le reste et retrouve son module ; sur un ordinateur ordinaire, 7.3.7 prend la place de 7.3.6 une fois son module compilé. L'ancien pilote est fait de paquets vides, sauf son module ; `akmods` est lancé à la main, sans vrai démarrage. La suite d'échecs et l'absence d'`akmods` : fausse racine seulement (`tests/driver-default.sh`).

Vérifié le 28/12/2026 en conteneur, Fedora 44 et 45, séries actuelle et 580 (cas `driver_default`, `driver_default_580xx`), avec les vrais noyaux, `grubby`, `akmods` et le pilote de Terra : attente puis changement, aussi sans Pixodrome ; noyau CachyOS 7.4.0, qui n'a jamais la place avec la série 580 ; pilote retiré. Carte et `uname -r` simulés, aucun démarrage. RPM Fusion : fausse racine seulement (`tests/driver-default.sh`).

La mise à jour préalable de Pixodrome évite cette attente : elle compile le module avant de redémarrer.

Vérifié le 27/12/2026 en conteneur (cas `default_kernel_nvidia`), avec les vrais noyaux, `grubby`, `akmods` et le pilote de Terra de la série actuelle : pilote sans son module puis réparé, compilation à la demande, attente, changement à l'arrivée de `kmod-nvidia`. `akmods@NOYAU.service` n'y est qu'activé, et sa commande lancée à la main. La série 580 et l'échec de compilation : fausse racine seulement.

### Jamais un noyau ni un pilote que Secure Boot refuse

Secure Boot actif, un noyau ne compte que si sa signature est acceptée, et, avec un pilote NVIDIA, si celle du module l'est aussi. C'est vrai pour les deux choix et pour la règle du pilote ([ticket nº 137](https://github.com/Chevek/pixodrome/issues/137)). `system/pixodrome-signatures` répond, sans root :

```bash
/usr/libexec/pixodrome/pixodrome-signatures kernel VERSION; echo $?
/usr/libexec/pixodrome/pixodrome-signatures module [VERSION]; echo $?   # sans version : le noyau en cours
/usr/libexec/pixodrome/pixodrome-signatures built VERSION; echo $?   # un module compilé maintenant, avec la clé d'akmods
/usr/libexec/pixodrome/pixodrome-signatures driver; echo $?   # un noyau installé au moins démarre-t-il avec son module ?
/usr/libexec/pixodrome/pixodrome-signatures fedora; echo $?   # un noyau Fedora pas encore installé
/usr/libexec/pixodrome/pixodrome-signatures enrolled CERTIFICAT.der; echo $?   # clé MOK, même si Secure Boot est inactif
/usr/libexec/pixodrome/pixodrome-signatures signed FICHIER CERTIFICAT.der; echo $?   # ce fichier a-t-il cette signature ?
```

| Code | Sens |
|---|---|
| 0 | accepté, ou Secure Boot inactif, ou pas de module |
| 1 | refusé : pas de signature, fichier incomplet, ou clé inconnue de cet ordinateur |
| 10 | `module`, `built` et `driver` : la clé attend l'écran MOK |
| 126 | sans réponse : variable du firmware, fichier ou signature illisible |

- **Noyau** : accepté si le certificat d'une de ses signatures, ou celui qui l'a émis, est dans « db » ou dans `MokListRT`. Une ancienne clé personnelle de « db » compte donc.
- **Module** : la clé est comparée par son numéro de série (`modinfo -F sig_key`). Un noyau CachyOS n'accepte que les clés MOK ([pourquoi](#cachyos-avec-nvidia-et-secure-boot-actif)).
- Une clé qui attend d'être supprimée à l'écran MOK (`MokDel`) ne compte plus.
- **Aucun noyau ne remplit tout** : dans l'ordre, un noyau dont le module attend seulement l'écran MOK, puis le plus récent que Secure Boot accepte, où nouveau affiche. Un noyau refusé ne passe jamais avant.
- **Sans réponse** : le noyau par défaut ne bouge pas, et la raison est écrite. Seul compte ce qu'il faut lire : un noyau moins bon et illisible n'empêche pas de choisir le meilleur.
- `pixodrome-default-kernel set`, appelé quand un pilote arrive, échoue pour un noyau refusé ou illisible. Si Fedora venait déjà de mettre par défaut ce noyau refusé, celui en cours reprend la place. `pixodrome-driver-kernel` ne compile rien pour un tel noyau.
- **Noyau repris dans l'archive de Fedora** : même règle. Rien n'est téléchargé si l'ordinateur n'a pas la clé de Fedora, ou si ses clés sont illisibles.

Limites : la signature est reconnue par son certificat, sans refaire le calcul. Un noyau modifié après sa signature, une clé révoquée (`dbx`) ou une version bloquée par SBAT ne sont pas vus.

Vérifié le 28/12/2026 en lecture seule sur un PC, Fedora 45 : noyaux de Fedora, et celui de l'image d'Universal Blue, qui a deux signatures (Fedora et Universal Blue) et compte avec l'une ou l'autre. En conteneur, Fedora 44 et 45, vrais noyaux, vraies signatures, vrai `grubby` et variables simulées (cas `signed_default`, `driver_kernel`) : CachyOS non signé, signé par une clé de « db », variable vide, module d'`akmods` demandé, enrôlé puis oublié. Aucun démarrage.

## Diagnostiquer : le noyau CachyOS n'est plus celui par défaut

```bash
uname -r                                         # le noyau en cours
pixodrome-cli plan                               # état de kernel-cachyos-default, avertissements
ls /etc/kernel/install.d /etc/dnf/libdnf5-plugins/actions.d
/usr/libexec/pixodrome/pixodrome-driver-module kernels   # avec NVIDIA : les noyaux qui ont le module
/usr/libexec/pixodrome/pixodrome-signatures kernel VERSION  # Secure Boot l'accepte-t-il ? et « module VERSION »
/usr/libexec/pixodrome/pixodrome-driver-module origin    # signed : pilote d'Universal Blue ; built : compilé ici
grep GRUB_DEFAULT /etc/default/grub
sudo grubby --default-kernel; sudo grub2-editenv - list  # le choix enregistré, en root seulement
```

Aucune de ces commandes ne modifie le système. Le plan ne peut pas lire le noyau par défaut sans root : `kernel-cachyos-default` peut être « déjà faite » alors qu'un autre noyau démarre.

| Constat | Cause | Suite |
|---|---|---|
| `98-pixodrome-fedora-default.install` est là, `cachy-default.actions` non | `kernel-fedora-default` a été appliqué : d'office si Secure Boot refuse un noyau, ou avant de l'activer | Normal tant que CachyOS n'est pas signé. Ensuite, `kernel-cachyos-default` revient dans le plan, sauf si l'utilisateur a choisi Fedora (`~/.local/state/pixodrome/fedora-kernel`). Voir [« Secure Boot refuse un noyau »](#secure-boot-refuse-un-noyau--que-faire-) |
| Ni l'un ni l'autre | Aucun choix : le dernier noyau installé démarre par défaut, une fois que Secure Boot l'accepte et qu'il a son module si `98-pixodrome-driver-default.install` est là | Normal si CachyOS n'a pas été demandé. Sinon, appliquer `kernel-cachyos-default` |
| `cachy-default.actions` est là, mais `dnf --version` ne montre pas le greffon `actions`, ou le montre en version `0.0.0` | Greffon absent, ou coupé dans `/etc/dnf` | Voir [`fedora.md`](fedora.md#comment-bloquer-ou-rejouer-une-transaction-) |
| `kernels` ne nomme aucun noyau CachyOS | Le module NVIDIA manque : en attente d'`akmods`, ou compilation en échec | `/var/cache/akmods/nvidia/` (journaux `*.failed.log`), `/var/lib/pixodrome/driver-not-built`. Puis [`nvidia.md`](nvidia.md#pour-quel-noyau-le-pilote-est-il-compilé-) |
| `/var/lib/pixodrome/waiting-kernel` existe | Le premier noyau nommé attend son module, le second démarre en attendant | Comme pour `kernels` |
| `/var/lib/pixodrome/driver-kernel` existe | La réparation du pilote a choisi un autre noyau | De même |
| Le noyau par défaut est plus ancien que le dernier de Fedora | Un [noyau gardé](nvidia.md#aucun-noyau-récent-ne-convient--le-noyau-gardé) : le pilote de Terra ne se compile pas pour le dernier | Normal, et le plan le dit : il laisse sa place dès qu'un plus récent a son module |
| `origin` répond `signed` | Le pilote « Protected Games » impose le noyau de son image | Normal : CachyOS et ce pilote sont incompatibles |
| Série 580, le noyau par défaut est le LTS | Voulu | Voir plus haut |
| `GRUB_DEFAULT` n'est pas `saved` | GRUB ignore le choix de `grubby` | La commande que donne le plan : elle ajoute `GRUB_DEFAULT=saved` à la fin du fichier, puis refait le menu. Vérifié le 28/12/2026 en conteneur, `grub2-tools` 2.12-67.fc44 et 2.12-84.fc45, disques simulés : `grub.cfg` passe de `set default="0"` à `set default="${saved_entry}"`. Pas de vrai démarrage |
| `saved_entry` vide, ou d'un noyau disparu | Le noyau par défaut a été retiré à la main, avec une règle posée par un ancien Pixodrome | Appliquer de nouveau `kernel-cachyos-default` |

### Où vont les messages des crochets ?

Toutes les phrases commencent par « pixodrome: ». Une mise à jour ne s'arrête jamais à cause d'elles.

| Qui écrit | Mise à jour dans un terminal | Mise à jour hors ligne |
|---|---|---|
| Crochets de `kernel-install` (96, 97, 98) | sous « Scriptlet output: », et dans `/var/log/dnf5.log`, lisible par tous, sur les lignes `[scriptlet]` | `/var/log/dnf5.log` |
| Règles du greffon `actions` (`pixodrome-default-kernel … add`, titres de GRUB) | le terminal seulement | `sudo journalctl --unit=dnf5-offline-transaction.service` |

Lu dans les sources de DNF 5.4.10.0 le 28/12/2026, pas provoqué. Avec GNOME Logiciels ou Discover, le second serait dans le journal de `dnf5daemon-server` (déduit). Pendant une application de Pixodrome, tout est dans son journal : `/var/log/pixodrome/`, et la copie de l'utilisateur dans `~/.local/state/pixodrome/`.

| Message | Sens |
|---|---|
| `the kernel X is signed with the local key`, ou `personal key` | Secure Boot accepte X |
| `the kernel X is not signed with the local key: …` | La raison suit. `this key is not enrolled as a MOK key` : la clé attend l'écran MOK, ou `akmods` en a créé une autre. `the signed file is not whole` : libérer dans `/boot` la place indiquée, puis `sudo /usr/libexec/pixodrome/96-pixodrome-sign.install refresh` |
| `the kernel X waits for the NVIDIA driver: Y is the default kernel` | X prend la place à l'arrivée de son module |
| `Secure Boot refuses the kernel X, …: Y is the default kernel` | X n'a pas de signature, ou d'une clé que cet ordinateur n'a pas |
| `Secure Boot refuses the NVIDIA driver of the kernel X, …` | La clé du module n'est pas enrôlée : voir [`nvidia.md`](nvidia.md#diagnostiquer) |
| `… stays as it is: nothing tells whether Secure Boot accepts the kernel X: …` | Une variable du firmware, le noyau ou sa signature est illisible. La suite dit quoi |
| `the default kernel stays as it is: no CachyOS kernel is installed with its startup image (initramfs)` | Les noyaux ont été retirés, ou leur `initramfs` manque : réinstaller leur paquet `-core` |
| `… stays as it is: grubby failed`, ou `grubby did not change it` | `grubby` : essayer `sudo grubby --info=ALL` |
| `… stays as it is: the kernel X has no usual startup entry` | Il ne reste que l'entrée EAC pour ce noyau : réinstaller son paquet `-core` |
| `… stays as it is: the startup menu always starts the same entry…` | À la demande, pour les deux choix. Après une mise à jour, choix de Fedora seulement |
| `akmods will not build the NVIDIA driver at startup for the kernel X` | `akmods@X.service` n'a pas pu être activé |

## Secure Boot refuse un noyau : que faire ?

L'utilisateur a installé CachyOS sans Secure Boot, puis l'a activé dans le firmware, sans Pixodrome. Vu en machine virtuelle le 25/12/2026, Fedora 44 (7.3.11-200) et 45 (7.3.11-300), noyau CachyOS LTO 7.4.0-3 par défaut, puis par les essais J et Z :

1. L'écran affiche « bad shim signature », « you need to load the kernel first », puis « Press any key to continue... ». Viennent ensuite « Failed to boot both default and fallback entries. » et la même invitation.
2. Sans rien toucher, le menu de démarrage apparaît après une vingtaine de secondes. Une touche l'affiche plus vite.
3. Toutes les lignes commencent par « Fedora Linux ». Seule la version, entre parenthèses, distingue les noyaux : celle de CachyOS contient `cachy`. Choisir une ligne sans ce mot : Fedora démarre, Secure Boot actif. Après `kernel-fedora-default`, il démarre seul, même si CachyOS est réinstallé ensuite.

Le plan voit qu'un noyau CachyOS est installé et que la clé locale ne le signe pas. Ou qu'une ancienne clé personnelle l'a signé, mais qu'il refuse le pilote NVIDIA. Ou que c'est l'un ou l'autre, avec une carte NVIDIA et une signature sans réponse. Il retient alors d'office `kernel-fedora-default`, que l'utilisateur peut refuser, et montre les autres issues sans les retenir (ADR 0008) :

| Machine | Issues, dans l'ordre |
|---|---|
| AMD, Intel | rester sur le noyau Fedora ; CachyOS signé avec la clé locale, au passage qui suit l'écran MOK ; désactiver Secure Boot |
| NVIDIA avec « Performance » | « Protected Games » ; CachyOS et « Performance » signés avec la clé locale ; désactiver Secure Boot |
| NVIDIA avec « Protected Games » | rester sur le noyau Fedora ; désactiver Secure Boot |
| NVIDIA avec « Performance » déjà signé par la clé personnelle | « Protected Games » ; rester sur le noyau Fedora ; désactiver Secure Boot |

- En Setup Mode, le plan est le même que si Secure Boot était actif : un noyau que la clé locale n'a pas signé laisse sa place par défaut à celui de Fedora, et le plan dit de ne pas restaurer les clés d'usine avant ([règle](secure-boot.md#le-setup-mode)).
- Une fois CachyOS signé par la clé locale, `kernel-cachyos-default` revient dans le plan et retire le crochet de Fedora. Il revient aussi si Secure Boot est désactivé, mais jamais avant le redémarrage qu'attend `kernel-fedora-default`.
- **Si l'utilisateur a lui-même choisi le noyau Fedora** (`--add kernel-fedora-default`), CachyOS ne revient que s'il le demande (décision du mainteneur, 29/12/2026). Une mise à jour de CachyOS par DNF seul n'y change rien non plus : le crochet de Fedora reste.
- **Un noyau CachyOS demandé, mais sa signature refusée** : la demande échoue aussitôt (`prerequisite-refused`), même si rien ne dit s'il est déjà signé (31/12/2026). Avec `kernel-fedora-default` demandé aussi, il reste installé à côté de Fedora, et l'avertissement `refused-kernels` ou `kernels-unknown` le dit.
- **Le noyau CachyOS n'est pas désinstallé.** `dnf remove kernel-cachyos-lto` ne retire que le paquet vide de ce nom. La commande montrée est `sudo dnf remove 'kernel-cachyos*-core' 'kernel-cachyos*-devel'`.
- Un noyau resté sans ce paquet, ou une variante hors du catalogue (`-rt`, `-server`, `-lts-lto`, présentes dans les COPR le 28/12/2026), est le reste `other-cachyos-kernel` : il compte comme les autres noyaux refusés, et est signé avec eux.
- `dracut` s'est arrêté une fois à l'installation de CachyOS, sur une image de Fedora pas à jour : `zstd` et `libzstd` de versions différentes. `dnf upgrade`, puis la réinstallation du noyau, ont suffi.
- Installer `akmods` peut aussi mettre CachyOS à jour : il exige des en-têtes (`kernel-devel-matched`), que CachyOS fournit aussi.

Vérifié le 25/12/2026 en conteneur (cas `refused_kernel`), avec de vrais noyaux et un firmware simulé : retour retenu d'office, noyau Fedora gardé après les mises à jour des deux, échec sans rien changer faute de noyau Fedora puis réparation, noyau toujours vu une fois `kernel-cachyos-lto` retiré seul, retrait, puis CachyOS signé de nouveau par défaut. Les variantes hors du catalogue : faux `rpm` seulement (`tests/catalogue-checks.sh`). En machine virtuelle, jusqu'au démarrage du noyau CachyOS signé après la réparation : essai J, étape 7, Fedora 44 et 45, 26 et 27/12/2026.

## Comment choisir un autre noyau au démarrage ?

Fedora cache le menu. `sudo grub2-editenv - set menu_show_once=1` le montre une fois, pendant 60 secondes (lu dans `/etc/grub.d/12_menu_auto_hide`, Fedora 45). C'est utile quand le noyau en cours n'a pas son module NVIDIA : le plan nomme ceux qui l'ont.

## Combien de noyaux DNF garde-t-il ?

Trois par **nom de paquet** (`installonly_limit`). Il reste donc toujours les trois derniers noyaux Fedora et les trois derniers noyaux CachyOS : aucun ne chasse l'autre. Vérifié le 25/12/2026 en conteneur, à la main, Fedora 44 et 45 (DNF 5.4.10), avec de faux paquets `kernel` et `kernel-cachyos-lto` et cinq mises à jour de chacun, en alternance.

Le pilote signé verrouille son noyau : voir [`nvidia.md`](nvidia.md#comment-le-pilote-signé-est-il-installé-et-mis-à-jour-).

**Comment garder un noyau précis ?** Essayé le 28/12/2026 en conteneur, Fedora 45, avec 7.2.13 puis trois ou quatre noyaux plus récents (base RPM seulement, `tsflags=justdb`) :

| Moyen | Résultat |
|---|---|
| Aucun | retiré au troisième noyau plus récent |
| Il est le noyau en cours (`uname` simulé) | **gardé**, avec `kernel-devel` et `kernel-modules-core` (`protect_running_kernel`) |
| Son nom et sa version dans `/etc/dnf/protected.d` | retiré : seul un nom de paquet compte |
| `dnf versionlock add` | gardé, mais plus aucun autre noyau ne s'installe |
| `installonly_limit=0` | gardé, comme tous les autres : `/boot` finit par être plein |

Pixodrome se sert du dernier, jusqu'au redémarrage seulement : [le noyau gardé pendant les mises à jour](nvidia.md#le-noyau-gardé-pendant-les-mises-à-jour).

## Sources

- https://github.com/CachyOS/copr-linux-cachyos et son ticket 101
- https://www.phoronix.com/review/linux-kernel-llvm-clang-lto (refuse la lecture automatique)
- `grubby` 8.40, `/usr/lib/kernel/install.d/` de Fedora 44 et 45
