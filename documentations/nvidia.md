# Pilotes NVIDIA : choix, remplacement, signature, cartes reconnues

Quel pilote pour quelle carte, comment un pilote en remplace un autre, avec quelle clé son module est signé, et comment suivre une nouvelle série. À lire avant de toucher aux modifications `nvidia-*`, à leurs scripts dans `system/`, ou aux listes de cartes graphiques.

Ailleurs :

- pourquoi deux pilotes, et lequel est retenu : [ADR 0006](../docs/adr/0006-deux-choix-pour-nvidia.md) ;
- quel noyau CachyOS avec quelle carte, noyau par défaut, décision sur la série 580 : [`noyaux.md`](noyaux.md) ;
- module compilé avant le redémarrage d'une mise à jour, noyau ou pilote mis en attente : [`mises-a-jour.md`](mises-a-jour.md#module-nvidia-compilé-davance) ; mesures : [`recherche-mises-a-jour.md`](recherche-mises-a-jour.md) ;
- écran MOK, clés, Setup Mode : [`secure-boot.md`](secure-boot.md) ; jeux protégés : [`eac.md`](eac.md) ;
- fichiers écrits sur l'ordinateur : [`docs/architecture.md`](../docs/architecture.md#fichiers-écrits-sur-lordinateur).

**Rien ici n'est vérifié avec une vraie carte NVIDIA** : ni affichage, ni module chargé par une carte. La liste de ce qui manque est dans [`reste-a-verifier.md`](reste-a-verifier.md#vraie-carte-nvidia). « Cas … » : `tests/containers/leftovers.sh`, sur Fedora 44 et 45, avec les vrais paquets et une fausse carte. « Essai I » : machine virtuelle, daté dans [`resultats-machine-virtuelle.md`](resultats-machine-virtuelle.md).

| Question | Code | Tests |
|---|---|---|
| Carte et série | `crates/engine/src/detections/gpu.rs`, `gpu_ids.rs` | `crates/engine/tests/gpu.rs` |
| Pilote retenu, pilote remplacé | `crates/engine/src/resolution.rs`, `nvidia-*` dans `modifications.toml` | `crates/engine/tests/real_catalogue.rs` |
| Dire quel noyau est gardé | `system/pixodrome-kept-kernel` | `tests/kept-kernel.sh`, cas `kept_kernel_580xx` |
| Installer le pilote de Terra, choisir le noyau | `system/pixodrome-driver-kernel` | `tests/driver-kernel.sh`, cas `nvidia_rpmfusion*`, `series_terra`, `driver_kernel`, `kept_kernel_580xx`, `no_kernel_580xx` |
| Le module est-il là, pour quels noyaux ? | `system/pixodrome-driver-module` | `tests/driver-module.sh` |
| Où compiler, place demandée | `system/pixodrome-build-place` | `tests/driver-module.sh`, `tests/driver-kernel.sh`, `tests/module-build.sh`, cas `small_tmp_580xx` |
| Module que `akmods` seul a laissé inachevé, et pourquoi | `system/pixodrome-unfinished-driver`, `crates/engine/src/unfinished_driver.rs` | `tests/unfinished-driver.sh`, `crates/*/tests/unfinished_driver.rs`, cas `small_tmp_580xx` |
| Pilote signé : installer, mettre à jour, verrouiller | `system/pixodrome-nvidia-signed` | `tests/nvidia-signed-*.sh`, `crates/cli/tests/signed_driver.rs`, cas `signed_*`, `series_signed` |
| Titres du menu de démarrage | `system/96-pixodrome-nvidia-titles.install` | `tests/nvidia-titles.sh`, cas `signed_update` |
| Clé qui a signé le module | `system/pixodrome-driver-key` | `tests/driver-key.sh` |
| Module absent au démarrage | `system/pixodrome-nouveau`, `crates/cli/src/driver_module.rs` | `tests/nouveau.sh`, `crates/cli/tests/driver_module.rs` |

## Quel pilote pour quelle carte ?

| Carte | « Performance », de Terra | « Protected Games », d'Universal Blue |
|---|---|---|
| Série actuelle : GTX 16, RTX et plus récentes (`gpu-nvidia-current`) | `nvidia-driver` : `akmod-nvidia`, `nvidia-driver` | `nvidia-signed` : image `akmods-nvidia-open` |
| Série 580 : Maxwell, Pascal, Volta (`gpu-nvidia-580xx`) | `nvidia-driver-580xx` : les mêmes noms suffixés `-580xx` | `nvidia-signed-580xx` : image `akmods-nvidia-lts` |
| Plus ancienne (470 à 71.86) | aucun | aucun |

- « Performance » est compilé et signé sur la machine par `akmods` : sa clé est inconnue d'Epic, donc pas de jeu protégé. « Protected Games » a un module déjà signé par une clé reconnue, et impose le noyau Fedora de son image.
- Les quatre sont dans un même choix (`choice = "nvidia"`) : chacun remplace les trois autres, et celui de RPM Fusion.
- Versions au 28/12/2026, Fedora 44 et 45 : Terra 620.85.02 et 580.196.11, 32 bits à la même version ; Universal Blue 620.85.02 et 580.196.11, pour les noyaux 7.3.11-200.fc44 et 7.3.11-300.fc45.
- Pascal : le guide de RPM Fusion est ambigu. La liste de NVIDIA tranche : GTX 10, GT 1030, MX150… n'y sont que sous « The 580.xx driver ».
- RPM Fusion : son `kmod-nvidia` est vide, et son mainteneur ne souhaite pas fournir de modules signés. Son pilote n'est pas dans le catalogue, seulement un reste à remplacer.

## Comment « Performance » remplace-t-il un autre pilote ?

Quand la clé locale doit signer le nouveau pilote et n'est pas encore acceptée, le remplacement attend le passage suivant, sauf si Secure Boot refuse déjà l'ancien : voir [la clé locale d'abord](secure-boot.md#la-clé-locale-dabord).

En **une seule transaction**, qui retire l'ancien et installe le nouveau. Si elle échoue, l'ancien pilote et ses verrous restent. Le module du nouveau est compilé **avant** elle et entre dedans, si un noyau a déjà le module du pilote en place (`pixodrome-driver-kernel replace`). S'il ne se compile pour aucun noyau, ou ne se télécharge pas, rien n'est remplacé. Peuvent alors rester `akmods`, ses outils (`gcc-c++`…), le dernier noyau de Fedora, entier, et ses en-têtes, car `akmods` exige `kernel-devel-matched` à côté d'un noyau de Fedora, et `fedora-repos-archive`, dont le dépôt est fermé. Sans module en place, il n'y a rien à perdre : il est compilé après.

**Ne pas redémarrer avant la fin des commandes** : dans ce dernier cas, aucun module NVIDIA n'est sur le disque jusqu'à la fin d'`akmods`. La compilation peut durer cinq minutes.

Vérifié en conteneur :

| Vers le pilote de Terra | Fedora 44 et 45 | Cas |
|---|---|---|
| depuis RPM Fusion, série actuelle | 620.85.02 vers 620.85.02, 32 bits compris, 24/12/2026 | `nvidia_rpmfusion` |
| depuis RPM Fusion, série 580 | vers 580.196.11, 32 bits compris, 25/12/2026 | `nvidia_rpmfusion_580xx` |
| depuis Terra ou Universal Blue, l'autre série | remplacé, 28/12/2026 | `series_terra` |
| depuis Universal Blue, même série | remplacé, verrous levés, 24 et 25/12/2026 | `signed_update` ; la série 580 n'a plus de cas |

`dnf check` ne signale rien, aucun paquet de l'ancien pilote ne reste, le module a la version du nouveau. Un paquet qui exige l'ancien pilote fait refuser la transaction, sans rien changer. Simulé seulement : depuis la série 470 ou l'autre série de RPM Fusion.

### Pièges de DNF et de Terra

- **À version égale**, `dnf install --allowerasing` garde l'`akmod-nvidia` de RPM Fusion avec le pilote de Terra. `dnf do --action=remove … --action=install --from-repo=terra-nvidia …` change les deux.
- `dnf do` retire aussi ce dont plus rien n'a besoin, ici plus de 180 paquets, sauf avec `--setopt=clean_requirements_on_remove=False`.
- `nvidia-driver-580xx` ne déclare pas de conflit avec `xorg-x11-drv-nvidia-580xx` : DNF installerait les deux. Celui de `nvidia-modprobe` avec `nvidia-modprobe-580xx` porte sur un fichier, et n'apparaît qu'à l'exécution, pas avec `--assumeno`.
- Le dépôt NVIDIA de Terra (priorité 80) passe avant RPM Fusion (99) pour les paquets de même nom. Après un échec, si aucun pilote de Terra n'est en place, les commandes le limitent donc à `nvidia-driver-selinux`, sinon la mise à jour suivante mélangerait les deux pilotes.
- **Paquets 32 bits en retard** : le 24/12/2026, Terra avait `nvidia-driver-580xx-libs` en deux versions sur Fedora 44, et DNF refuse les deux ensemble. Rattrapé le lendemain. Cela peut revenir : les commandes échouent alors avant la transaction, et l'essai dit `NOT TRIED`.
- **`akmods` rend 0 même après un échec** : seul le module compte. `modinfo -F version nvidia` répond dès le début avec l'ancien module, puis avec le nouveau avant la fin de l'installation de son paquet : attendre la bonne version **et** la fin d'`akmods`.

### Pièges entre les deux séries

Elles ont les mêmes fichiers, sans conflit déclaré. Constaté le 28/12/2026 (cas `series_terra` et `series_signed`) :

- La série 580 de Terra a des noms suffixés ; celle d'Universal Blue a les noms de la série actuelle. Seule la version les distingue.
- `nvidia-driver-common`, propre à la série actuelle, rend obsolètes `libnvidia-cfg`, `libnvidia-gpucomp` et `libnvidia-ml` de l'image 580 : ils sont déclarés dans `removes`. Vers la série 580, il faut retirer `nvidia-driver-common`, sinon DNF ne trouve pas de solution.
- Aucun paquet n'exige une version de `nvidia-modprobe` : celui de l'image 580 restait avec le pilote actuel. `dnf do --action=install` ne met pas à jour un paquet déjà installé ; le retirer par son nom complet dans la même transaction donne une simple mise à jour.
- **Options du noyau et services** : les paquets de l'ancien pilote partent après l'arrivée des nouveaux. Leur script de retrait enlève `rd.driver.blacklist=nouveau` du menu de démarrage et désactive les services (`nvidia-powerd`, et ceux de la veille pour la série 580) que le nouveau venait d'ajouter. Les commandes les remettent après la transaction.
- Un paquet ajouté par l'utilisateur et absent de `removes`, comme `nvidia-libXNVCtrl-devel` ou `libnvidia-fmdrv`, bloque la transaction : l'ancien pilote reste [lu dans le code, pas essayé].
- `pixodrome-nvidia-signed in-the-way open|lts` nomme ce que DNF ne remplace pas de lui-même.

## Pour quel noyau le pilote est-il compilé ?

Pour le noyau en cours, si ses en-têtes sont là. Sinon, ou si la compilation échoue, `pixodrome-driver-kernel` essaie les autres noyaux qui ont les leurs, le plus récent d'abord (le LTS de CachyOS d'abord avec la série 580). Le premier qui réussit devient celui par défaut, car lui seul affiche.

- Jamais pour un noyau que Secure Boot refuse, ou dont la signature est illisible ([`noyaux.md`](noyaux.md#jamais-un-noyau-ni-un-pilote-que-secure-boot-refuse)).
- Avec Secure Boot actif, **un noyau CachyOS ne compte que s'il démarre et accepterait un module compilé ici** : la clé locale est enrôlée et l'a signé (`pixodrome-signatures kernel`, puis `built`). Une clé seulement demandée, ou présente seulement dans « db », ne suffit pas : la raison est écrite, et un noyau Fedora est pris. C'est vrai aussi du noyau en cours. Sans réponse, il est écarté, sauf si c'est celui en cours.
- **Seulement un noyau Fedora** parmi ces autres si `98-pixodrome-fedora-default.install` est en place. Sans ces deux règles, `grubby` remettait par défaut un noyau CachyOS que Secure Boot refuse, car `akmods` se contente des en-têtes de CachyOS (constaté le 25/12/2026 ; cas `driver_kernel`).
- Un noyau sans son image de démarrage (`initramfs`) ne compte pas.
- Si aucun ne convient, Pixodrome cherche un noyau Fedora ailleurs : voir [plus bas](#aucun-noyau-récent-ne-convient--le-noyau-gardé).
- Ensuite, un nouveau noyau ne démarre par défaut qu'avec son module : « Performance » pose cette règle ([`noyaux.md`](noyaux.md#jamais-un-noyau-sans-son-module-nvidia)). Appliqué par une version de Pixodrome d'avant elle, il redevient « à faire ».
- `/var/lib/pixodrome/driver-not-built` note les échecs, `/var/lib/pixodrome/driver-kernel` le noyau choisi, pour que le pilote compte ensuite comme fait.
- « Performance » n'est « déjà faite » que si le noyau en cours a le module à la version du pilote, ou, sans ses en-têtes ou après un échec pour lui, si le noyau qui va démarrer l'a.
- `akmods` ne compile de lui-même que pour le noyau en cours et celui par défaut. Son crochet lance `akmods@NOYAU.service` à l'installation d'un noyau, sauf pendant une mise à jour hors ligne (lu dans son code, version 0.6.2-14, le 27/12/2026). Un noyau resté verrouillé longtemps peut ne plus avoir son `kernel-devel` publié : rien n'est alors compilé pour lui.

### Aucun noyau récent ne convient : le noyau gardé

Le cas attendu : la série 580 et le noyau 7.4, vers la mi-janvier 2027. `pixodrome-driver-kernel` essaie alors, dans l'ordre, et s'arrête au premier succès :

1. le noyau en cours, puis les noyaux installés ;
2. le dernier de Fedora, s'il n'est pas là ;
3. l'archive officielle de Fedora, `updates-archive` : la dernière version de chaque branche précédente (pour 7.4 : 7.3, puis 7.2), deux essais au plus.

Pour 2 et 3 :

- Seuls les en-têtes (`kernel-devel`) viennent avant la compilation. Si elle échoue, ils repartent. Sinon, le noyau et le module viennent dans une seule transaction, avec le pilote s'il en remplace un autre.
- **L'archive n'est ouverte que pour ces commandes**, par des options de DNF, et ne donne que les paquets de ce noyau, à cette version (`includepkgs`). La vérification des signatures y est imposée. `fedora-repos-archive`, qui l'ajoute, l'active pour tout le système : `/etc/dnf/repos.override.d/50-pixodrome-archive.repo`, écrit avant, la ferme, même si l'installation est coupée (`dnf config-manager` refuse un dépôt encore inconnu ; vérifié le 29/12/2026, Fedora 44 et 45). `dnf config-manager setopt updates-archive.enabled=1` la rouvre. Si ce dépôt était déjà connu, ouvert ou fermé, le réglage reste. Le paquet reste installé, même après un échec.
- **Ces anciens noyaux sont signés comme les autres.** Vérifié le 28/12/2026 en conteneur, Fedora 44 (6.19.14, 7.2.15) et 45 (7.2.13, 7.3.8) : DNF accepte la signature des paquets, et `sbverify` celle du noyau, par « Fedora Secure Boot CA 20200709 », contenue dans `shim` 16.1-7 et valable jusqu'en 2037. Leur numéro de révocation (`kernel.fedora,1`) n'était pas dans la liste de `shim`.
- L'archive avait ce jour-là 50 versions pour Fedora 44 (6.19.13 à 7.3.10) et 10 pour Fedora 45 (7.2.13 à 7.3.10). Combien de temps elle les garde n'est pas connu.
- **Koji, l'atelier de fabrication de Fedora, ne convient pas** : le noyau y est signé pour Secure Boot, mais pas son paquet principal, que DNF refuse (« The package is not signed », 28/12/2026).
- `installonly_limit=0` pour cette transaction : sinon DNF retirerait le plus ancien noyau pour faire de la place.
- **`/boot` presque plein** : RPM refuse un noyau s'il manque environ 76 Mo, mais DNF réussit si seul l'`initramfs`, écrit à la fin, ne tient pas (constaté le 29/12/2026, Fedora 45) : le noyau reste, sans image, et Fedora ne le met pas par défaut. Pixodrome compare donc avant la place libre à celle du plus gros `initramfs` présent, plus 35 Mio (`pixodrome-fedora-kernel room`), aussi pour le noyau qu'`akmods` amène au retour de « Protected Games » : sans cette place, rien ne vient et le pilote signé reste (vérifié le 30/12/2026 en conteneur, Fedora 44, `/boot` plein simulé, cas `signed_update`). Un noyau compilé mais mal installé arrête tout, sans en télécharger un second ; le message dit comment le retirer. Une fois la place faite, appliquer de nouveau crée son image.
- Fedora met par défaut le noyau qui arrive, même plus ancien (constaté le 28/12/2026, Fedora 44 et 45). `pixodrome-default-kernel set` reçoit donc aussi le noyau en cours, pour noter que c'est lui qui attend.
- Archive injoignable, ou aucun noyau qui convient : les commandes échouent et disent pourquoi. Un pilote qui marchait reste, avec son noyau par défaut. Sans pilote à perdre, celui de Terra est déjà installé, sans module : nouveau affiche.
- Rien de tout cela pour « Protected Games », dont le noyau vient de son image.

**Savoir quel noyau est gardé, et pourquoi**, sans root : `pixodrome-kept-kernel` écrit « GARDÉ DERNIER PILOTE », ou rien. Il lit :

- `/var/lib/pixodrome/waiting-kernel` : « ATTEND GARDÉ », aussi pour une attente ordinaire ;
- les compilations ratées de cette version du pilote : `/var/lib/pixodrome/driver-not-built`, une ligne « NOYAU PILOTE » chacune, et `/var/cache/akmods/nvidia*/PILOTE-…-for-NOYAU.failed.log`, qu'`akmods` laisse quand DNF seul a apporté le noyau. Tous peuvent les lire (vérifié le 28/12/2026, `akmods` 0.6.2-14).

Un noyau est gardé si le dernier noyau de Fedora connu ici, installé ou seulement essayé, est plus récent que lui, a échoué, et n'a toujours pas le module, même refusé par Secure Boot. Un échec faute de place ne compte pas : c'est un [module inachevé](#le-module-inachevé--akmods-seul-et-un-tmp-trop-petit). Il faut aussi que Secure Boot accepte le noyau gardé et son module (`pixodrome-signatures`), ou que la clé attende l'écran MOK. Un plus récent encore, pas essayé, fait taire le message : on ne sait pas. Limite : un noyau mis par défaut à la main n'est pas vu, car seul root peut lire ce choix.

Un nouveau noyau dont le module se compile reprend la place : [`noyaux.md`](noyaux.md#jamais-un-noyau-sans-son-module-nvidia).

Vérifié le 28/12/2026 en conteneur, avec les vrais noyaux, l'archive, le pilote 580.196.11 de Terra, `akmods` et `grubby` ; carte et `uname -r` simulés, aucun démarrage. Les en-têtes des autres noyaux étaient cassés exprès :

- sans pilote au départ (cas `kept_kernel_580xx`) : 7.2.15 gardé sur Fedora 45 au premier essai, 7.1.13 sur Fedora 44 au second, celui de 7.2.15 ayant échoué. Le dernier noyau, réinstallé, ne prend pas la place, puis la reprend une fois son module compilé ;
- à la place d'un pilote qui marche (cas `no_kernel_580xx`), Fedora 44 et 45 : rien ne change quand aucun noyau ne convient, ni quand l'archive ne répond pas ; ensuite, 7.2.15, le pilote et son module viennent en une transaction, l'archive ouverte par l'utilisateur restant ouverte.

#### Taille du noyau repris

Le plan annonce des maximums (`OLDER_KERNEL_ROOM`, `crates/engine/src/kept_kernel.rs`) : 500 Mio à télécharger, 2 Gio libres dans `/`, 400 Mio dans `/boot`. Mesuré le 28/12/2026 en conteneur, Fedora 44 et 45, pilote 580 :

| Ce qui compte | Mesure |
|---|---|
| Un noyau de l'archive, en-têtes compris | au plus 272 Mo à télécharger et 543 Mo installés (7.2.5, Fedora 44) ; 229 et 512 Mo pour 7.3.10 |
| En-têtes seuls, pour les deux essais ratés possibles avant lui | au plus 61 Mo à télécharger et 262 Mo installés chacun, retirés après l'échec |
| Liste des paquets de l'archive | 86 Mio sur Fedora 44, 25 Mio sur Fedora 45 |
| Dossier de compilation, dans `/var/lib/pixodrome` | jusqu'à 762 Mio, vidé à la fin |
| Pic dans `/` | 1,1 Gio relevé sur Fedora 44 (noyau, module, dossier de compilation, fichiers temporaires de `dracut`), sans les paquets téléchargés ni les listes. Environ 600 Mio restent |
| `/boot`, sans l'`initramfs` | 33 Mo |
| `initramfs` | 77 à 82 Mo pour le conteneur ; 241 à 244 Mo avec tous les pilotes et leurs firmwares (`dracut --no-hostonly`) ; 327 à 331 Mo avec, en plus, les modules NVIDIA 580 |

- Le maximum de `/boot` est donc 364 Mo. Un `initramfs` ordinaire ne contient que les pilotes de l'ordinateur, et prend bien moins : environ 75 Mio par noyau en machine virtuelle (29/12/2026), non mesuré sur un vrai PC.
- Ces noyaux démarrent avec Secure Boot actif : 7.1.13 et 7.2.15, Fedora 44, en machine virtuelle (essai X, 29/12/2026). Le second accepte le module signé par la clé locale ; sur le premier, le module était coupé, faute de place dans `/tmp` (corrigé depuis).
- La compilation du module prend en plus jusqu'à 2,9 Gio, dans `/tmp` ou sur le disque : [section suivante](#où-compiler-le-module-et-le-vérifier). Le plan ne le compte pas.
- **À refaire** si un noyau de l'archive dépasse ces tailles : `dnf repoquery` avec `%{downloadsize}` et `%{installsize}`.

### Où compiler le module, et le vérifier

`akmods` et `akmodsbuild` écrivent toujours dans `/tmp` (`mktemp -d -p /tmp`, sans regarder `TMPDIR` ; lu dans la version 0.6.2-14), qui est souvent en mémoire et fait la moitié de celle-ci. Avec 6 Go de mémoire, il est trop petit pour la série 580.

- **Où, et combien il faut** : `system/pixodrome-build-place` est seul à le dire, pour la première installation, une réparation et la mise à jour préalable. 900 Mio, ou 3 000 Mio pour la série 580, dans `/tmp` s'il a cette place, sinon dans `/var/tmp`, sur le disque. Le disque prend alors la place de `/tmp` pour ces seules commandes, et pour l'`akmods` que le paquet du pilote lance en arrière-plan : les autres programmes gardent leur `/tmp`.
- **Ni l'un ni l'autre n'a la place** : le pilote n'est ni installé ni compilé, et le message dit combien il faut et combien il reste. Ce n'est pas compté comme un noyau pour lequel le pilote ne se compile pas : la tentative suivante réessaie.
- **`/tmp` plein passait pour une réussite.** RPM ignore l'échec de `strip`, qui devait alléger `nvidia.ko` ; `sign-file`, l'outil du noyau qui le signe, en écrit ensuite une copie coupée, sans rien signaler. RPM ne vérifie ensuite la signature que d'un des cinq modules, tiré au hasard : quatre fois sur cinq, il ne voit rien. La copie est compressée et mise en paquet, `akmods` dit « Successful », puis croit ce module à jour et ne le refait plus. Reproduit le 29/12/2026 en conteneur, Fedora 44 et 45, avec un `/tmp` de 2 850 à 2 860 Mio. Un peu plus petit, la compilation échoue vraiment.
- **Contrôle** (`pixodrome-driver-module whole`) : un module finit par la table de ses sections, et son début dit où elle est. Si le fichier s'arrête avant, il est coupé. Les cinq modules du pilote sont regardés, sans root et sans les décompresser en entier. `modinfo` ne suffit pas : il n'est interrogé que sur `nvidia.ko`, et la signature ou `rpm -V` portent sur le fichier déjà coupé.
- **Avant l'installation**, la mise à jour préalable contrôle le paquet. `akmods`, lui, installe ce qu'il vient de compiler : le contrôle vient donc juste après, et un module coupé est un échec.
- **Un module coupé ne compte pas comme présent** : « Performance » redevient « à faire », et l'appliquer le refait (`akmods --force --rebuild`).

Vérifié le 29/12/2026 en conteneur, Fedora 44 et 45, pilote 580.196.11 (cas `small_tmp_580xx` ; cas `580xx-fedora` de `nvidia-update.sh`, avec le vrai systemd).

#### Le module inachevé : `akmods` seul, et un `/tmp` trop petit

`akmods` seul, au démarrage ou après une mise à jour par DNF, écrit toujours dans `/tmp`. Le module est alors coupé, ou n'est pas compilé : c'est un [module inachevé](../GLOSSARY.md). L'ancien noyau, qui a le sien, continue de démarrer. Vu le 30/12/2026 en machine virtuelle, Fedora 44, 6 Go de mémoire.

`pixodrome-unfinished-driver` le dit sans root, pour le noyau en cours d'abord, puis pour celui qui attend (`/var/lib/pixodrome/waiting-kernel`), CachyOS compris :

| Constat | Sûr ? |
|---|---|
| Le module est coupé | oui : le fichier le montre |
| Il manquait de la place dans `/tmp` | oui, si le journal d'`akmods` pour ce noyau et ce pilote contient « No space left on device » dans ce qu'a écrit `rpmbuild` |
| `/tmp` est trop petit, pas seulement plein ce jour-là | oui, si en plus sa taille totale est sous ce que la série demande. Sa place libre d'aujourd'hui ne prouve rien |
| Série 580, `/tmp` de moins de 2 200 Mio au total : NVIDIA ne peut même pas être décompressé | oui, si ce journal contient « Verifying archive integrity... OK », puis « Extraction failed. ». Le message sur la place n'y est jamais. C'est toujours ce cas avec 4 Go de mémoire : la décompression prend 2 295 Mio (mesuré le 30/12/2026 avec 580.196.11, conteneur Fedora 44) |
| Module coupé, journal muet | la cause reste inconnue, et le plan ne la nomme pas. `sign-file` ne dit rien quand il manque de place |
| Compilation ratée, journal sans l'un de ces messages | rien n'est dit de la place : c'est peut-être un [noyau gardé](#aucun-noyau-récent-ne-convient--le-noyau-gardé) |
| Compilation ratée faute de place, mais Pixodrome a aussi échoué pour ce noyau avec assez de place | rien : la place n'est pas la raison |

- Le journal est `/var/cache/akmods/nvidia*/PILOTE-…-for-NOYAU.log` si `akmods` croit avoir réussi, `….failed.log` sinon. Tous peuvent les lire, et ils survivent au redémarrage. `akmods` efface le premier avant chaque essai, jamais le second. Le message est en anglais, car RPM met `LANG=C.UTF-8` pendant la compilation ; avec `LC_ALL` ou `LC_MESSAGES` réglé pour tout le système, il pourrait être traduit : la cause serait alors inconnue [déduit].
- Ce que DNF écrit en installant le module, et les scripts de `rpmbuild` dans `/var/tmp`, ne comptent pas : ils ne parlent pas de `/tmp`. Quand Pixodrome a fait compiler sur le disque, il l'ajoute à la fin de ce journal, qui ne connaît que `/tmp`.
- Rien n'est dit tant qu'`akmods` travaille, ni si le noyau qui attend manque aussi d'en-têtes ou d'image de démarrage, ou si Secure Boot le refuserait, lui ou son module.

**La réparation** : « Performance » redevient « à faire », même si le noyau en cours a son module. `pixodrome-driver-kernel` s'occupe du noyau en cours, puis compile pour celui qui attend, sur le disque s'il le faut ; il redevient ensuite le noyau par défaut. Si le disque manque de place aussi, le plan le dit avant, et l'application échoue avec la même raison. Si, avec assez de place, il ne se compile pas, l'échec est noté : l'ancien noyau devient un noyau gardé, et le plan ne parle plus de place.

**L'éviter** : aucune solution simple. Une mise à jour faite par Pixodrome compile sur le disque, mais il n'en fait que s'il a autre chose à appliquer. Le plan dit donc de relancer Pixodrome si cela revient. Ce réglage suffirait à faire compiler `akmods` sur le disque ; Pixodrome ne le pose pas (décision du mainteneur, 29/12/2026) :

```ini
# /etc/systemd/system/akmods@.service.d/50-disk.conf, et la même chose dans akmods.service.d/
[Service]
BindPaths=/var/tmp:/tmp
```

Essayé le 29/12/2026 en conteneur, Fedora 45, pilote 580.196.07 et `/tmp` de 2 850 Mio, sur `akmods@.service` lancé sans `systemd-inhibit` : sans lui, module coupé et service « réussi » ; avec lui, module entier et `/tmp` intact. Il ne change rien à l'`akmods` que lance l'installation du paquet du pilote par DNF seul.

Questions en lecture seule, sans root :

```bash
/usr/libexec/pixodrome/pixodrome-driver-module origin         # signed, built, ou rien
/usr/libexec/pixodrome/pixodrome-driver-module check; echo $? # le noyau en cours a-t-il son module ?
/usr/libexec/pixodrome/pixodrome-driver-module kernels        # tous ceux qui l'ont
/usr/libexec/pixodrome/pixodrome-nvidia-signed check; echo $? # pilote signé ; codes dans son en-tête
modinfo -k NOYAU -F signer nvidia                             # qui l'a signé
```

### Le noyau gardé pendant les mises à jour

- **Une fois démarré, DNF le garde de lui-même**, avec ses en-têtes : c'est le noyau en cours. Pixodrome ne pose aucun verrou.
- **Avant le redémarrage, il est le plus ancien et n'est pas en cours : DNF le retirerait en premier.** Constaté le 28/12/2026 sur Fedora 45 avec trois noyaux récents et le noyau gardé : un seul `dnf upgrade` retire deux noyaux, dont lui, avec ses en-têtes et son module. Plus aucun noyau n'a le pilote. Une ligne de `pixodrome-driver-default.actions` l'évite, même sans Pixodrome : tant que `/run/pixodrome-next-kernel` existe, donc jusqu'au redémarrage, DNF ne retire aucun ancien noyau (`installonly_limit=0`). La mise à jour suivante en retire alors plusieurs. La même ligne agit par `dnf5daemon-server`, qu'utilise GNOME Logiciels (essai à la main avec de petits paquets, Fedora 44 et 45).
- Le contrôle des transactions de Pixodrome refuse en plus de retirer le noyau par défaut (ADR 0007).
- **Chaque mise à jour préalable réessaie** : le nouveau noyau s'il y en a un, sinon le dernier installé. S'il a son module, il redevient le noyau par défaut, et l'ancien suit la règle ordinaire de DNF.
- **Reste un cas non protégé** : démarrer à la main sur un autre noyau, puis mettre à jour avec DNF seul. « Performance » redevient alors « à faire », et l'appliquer reprend un noyau de l'archive.

Vérifié le 29/12/2026 en conteneur, Fedora 44 et 45, avec les vrais noyaux 7.2.15 et 7.3.3 à 7.3.10 : quatre mises à jour de suite par DNF seul, dont deux avant le redémarrage (cas `kept_kernel_dnf_580xx`), puis par Pixodrome (cas `kept_kernel_updates_580xx`). Noyau en cours simulé, aucun démarrage ; les scripts de l'assistant sont lancés sans lui, et la transaction aussitôt, pas au démarrage.

## Comment le pilote signé est-il installé et mis à jour ?

Universal Blue publie dans une image OCI le module, le pilote complet et le noyau Fedora correspondant. Constaté sur les images `main-45` du 24/12/2026, puis relu dans leurs étiquettes le 28/12/2026 :

- tous les modules sont signés « ublue kernel », avec le certificat `KSIGN_20240711` ;
- la signature de l'image se vérifie avec `cosign.pub`. **C'est indispensable : le RPM du module n'est pas signé** ;
- `nvidia-driver-selinux` manque dans l'image `open` : il vient de Terra.

Module, pilote et noyau doivent correspondre. `pixodrome-nvidia-signed install` les installe en une transaction, qui retire aussi l'ancien pilote, et **les verrouille** avec `dnf versionlock`. DNF seul ne met donc plus à jour ce noyau : `check` annonce une mise à jour, `update` la fait. `leave` lève les verrous pour l'arrivée d'un autre pilote, et les remet s'il échoue. Le fichier d'état survit à un changement de pilote fait à la main : `check` exige donc que le module du noyau noté soit toujours signé « ublue kernel ».

Ce qui a compilé le module de « Performance », `akmods` et `kernel-devel-matched`, part juste après : avec le noyau verrouillé, DNF refuserait la [montée de version](recherche-montee-de-version.md#kernel-devel-matched-bloquait-la-montée-après--performance-). Les deux partent même si l'utilisateur les a installés lui-même, ce que l'avertissement du pilote (`notice`) dit avant son accord ; ils restent si un autre module en a besoin. S'ils reviennent sans servir à rien, par exemple après un passage à « Performance » qui a échoué, le pilote signé est annoncé « mise à jour disponible », et la faire les retire.

### Quand une mise à jour est-elle annoncée ?

`check` compare les étiquettes de l'image, sans la télécharger : le noyau dans `ostree.linux`, le module (`nvidia_akmod_evr`, par exemple `3:620.85.02-3.fc45`) dans `io.github.ublue-os.akmods.fingerprint-inputs`. L'empreinte de l'image ne suffit pas : Universal Blue en reconstruit souvent une à l'identique, et 800 Mo étaient téléchargés pour rien.

- Noyau plus récent, ou même noyau et pilote plus récent : mise à jour disponible (code 10). Un noyau plus ancien n'en est jamais une.
- Installé par un Pixodrome plus ancien, sans les scripts ou les règles d'aujourd'hui, ou avec un `akmods` devenu inutile : mise à jour disponible aussi.
- Réseau absent : 11. Étiquette absente ou illisible, `skopeo` absent : 12. Le pilote en place reste. `check` et `update` rendent ces codes ; `install` réussit si le pilote est déjà là, et dit qu'il n'a pas pu chercher de mise à jour.
- Avant la première installation, `older-kernel` compare le noyau de l'image au plus récent parmi celui en cours et les noyaux Fedora installés, et le plan prévient. `skopeo` vient donc avec le paquet de Pixodrome.
- `skopeo inspect` rend 2 si l'étiquette n'existe pas, et 1 pour tout le reste : seul son message distingue un réseau absent (`dial tcp`, `context deadline exceeded`…) d'un accès refusé (`403 Forbidden`). Vu avec la version 1.25.1 ; Fedora 44 livre 1.22.4. Il liste toutes les étiquettes de l'image en 6 à 11 s, et répond en 1 s avec `--no-tags`.

### Et après une montée de version de Fedora ?

Le noyau et le pilote verrouillés restent ceux de l'ancienne version, et DNF n'en dit rien ([essai](recherche-montee-de-version.md#pilote-signé-duniversal-blue-noyau-verrouillé)). Le plan prévient tant que c'est le cas (`kernel-of-former-fedora`), d'après la version de Fedora dans le nom du noyau verrouillé : `pixodrome-nvidia-signed kernel` le donne sans root ni réseau.

`check` ne suffit pas pour le savoir : il répond 0 si l'image de la nouvelle version a un noyau plus ancien, et 12 si cette image n'existe pas. Son code 10 ne prouve pas non plus que le noyau sera remplacé, car il vient aussi d'un script de Pixodrome plus ancien, ce qui est probable juste après une montée. `check-image` ne regarde que l'image : le plan ne promet le remplacement que s'il répond 10, et ne dit « rien de plus récent » que s'il répond 0. Sinon, il dit qu'il n'a pas pu chercher.

### Que fait-il au menu de démarrage ?

- **Titres** : ceux des noyaux sans ce module commencent par `[no NVIDIA driver]`, au début car GRUB coupe les titres longs. L'entrée EAC garde le sien. Sans carte, sans ce pilote, ou si aucun noyau n'a son module, les titres sont ceux de Fedora.
- **Noyau par défaut** : un nouveau noyau sans ce module ne prend pas la place de celui qui l'a. C'est la règle de tous les pilotes de Pixodrome : [`noyaux.md`](noyaux.md#jamais-un-noyau-sans-son-module-nvidia).

Un crochet de `kernel-install` et une règle du greffon `actions` (`pixodrome-nvidia-titles.actions`) tiennent les titres à jour. `leave` les retire et rend les titres d'origine. La règle du noyau par défaut reste, pour le pilote suivant.

**Preuves.** Installation, depuis Terra et RPM Fusion, les deux séries : 24 et 25/12/2026, vraies images et vraie signature, `mokutil` et `grubby` simulés (cas `signed_terra`, `signed_terra_580xx`, `signed_rpmfusion` ; RPM Fusion série 580 n'a plus de cas). Mise à jour et titres : 28/12/2026, cas `signed_update`, d'une image factice plus ancienne à la vraie, y compris un `dnf remove kmod-nvidia` à la main ; un verrou posé par l'utilisateur sur un autre paquet reste, `nvidia-gpu-firmware` n'est pas verrouillé, et le retard d'Universal Blue ne bloque pas la mise à jour préalable. Module accepté par le noyau avec Secure Boot actif : essais I et N, 26 et 27/12/2026. Pas vu : les titres à l'écran de GRUB.

`dnf versionlock delete` (DNF 5.4.10) n'accepte que des noms exacts. Avec un motif comme `'nvidia-*'` ou un nom avec version, il ne supprime rien, ne dit rien et réussit.

NV Guardian (GPL-3.0, KDE, Fedora 45) fait un travail proche. Aucun code n'en a été repris.

## Avec quelle clé le module est-il signé ?

| Pilote | Clé, Secure Boot actif | Modification |
|---|---|---|
| « Performance » | clé locale : celle d'`akmods`, dans la liste de `shim` | `secure-boot-mok` |
| « Protected Games » | clé d'Universal Blue en MOK | `universal-blue-key` |

`secure-boot-mok` crée la clé d'`akmods` avec `pixodrome-akmods-key`, qui évite de garder une clé que `mokutil` refuserait d'enrôler ([détail](secure-boot.md#la-clé-locale)).

### Garder la clé MOK en passant à « Performance »

Avec Secure Boot actif, une clé MOK inconnue et le pilote de RPM Fusion, le plan retient la clé MOK. Les deux pilotes signent avec la même clé, `/etc/pki/akmods/certs/public_key.der` (conteneur, 24/12/2026). Le plan la retient encore quand le pilote de Terra est déjà appliqué. La clé inconnue peut être une autre que celle d'`akmods` : la commande demande alors d'enrôler celle-ci. Quand le plan sait que c'est elle ([clé locale](secure-boot.md#la-clé-locale)), il la retient aussi sans pilote en place, et ne demande rien. Tant qu'il ne le sait pas, le pilote de RPM Fusion reste : [la clé locale d'abord](secure-boot.md#la-clé-locale-dabord). Essayé avec un faux `mokutil` seulement.

### Passer à « Protected Games » avec une clé MOK inconnue

Ce pilote entraîne `akmods-key-removal`, après lui et après le noyau de Fedora par défaut (ADR 0006 ; ordre commun à toutes les cartes : [`secure-boot.md`](secure-boot.md#revenir-aux-jeux-protégés)). Sa commande :

- vérifie que le pilote signé est en place ; sinon, la clé d'`akmods` sert encore ;
- vérifie que le noyau de Fedora est celui par défaut. Avec `GRUB_DEFAULT` différent de `saved`, `kernel-fedora-default` échoue et la clé reste : le message dit quoi faire ;
- ne vise que la clé d'`akmods` enrôlée, celle d'aujourd'hui ou l'ancienne dont `pixodrome-local-key` garde le certificat, et échoue si `mokutil --test-key` ne la dit pas « already enrolled » ;
- demande l'enrôlement avant la suppression, si le premier manque.

`pixodrome-nvidia-signed check-mok` fait ces vérifications avant toute demande et tout téléchargement. Il lit les clés avec `mokutil --export`, et ne bloque rien s'il ne peut pas les lire. Une clé inconnue arrête tout si celle d'`akmods` n'est pas enrôlée. Il en va de même si une seconde clé inconnue est enrôlée à côté d'elle : Pixodrome ne peut pas la supprimer, et EAC refuserait encore. Il compare pour cela chaque clé exportée au certificat de celle d'`akmods` et à celui de l'ancienne, en DER. Quand ces certificats sont connus, le plan écarte déjà ce pilote (`other-unknown-key`), et l'assistant root refuse la demande de cette clé avant de commencer, sauf si le pilote signé est déjà en place.

Limites :

- si une ancienne clé personnelle est en place, `public_key.der` la désigne : elle n'est pas visée. Une ancienne clé d'`akmods` enrôlée part si son certificat est dans `former-local-key.der` ; sinon, elle est à supprimer à la main ;
- si seule la suppression est confirmée, ou aucune des deux, le plan avertit que la clé d'Universal Blue manque et propose de la redemander ;
- les autres modules compilés sur la machine ne se chargent plus avec Secure Boot.

Essayé en conteneur le 24/12/2026, faux `mokutil`, puis en machine virtuelle avec le vrai (essai N). Les deux redémarrages : [`secure-boot.md`](secure-boot.md#quand-lentrée-eac-demande-t-elle-deux-passages-).

### Le pilote a été compilé avec une autre clé

`akmods` signe avec la clé du jour, et ne signe pas de nouveau un module déjà compilé quand la clé change. Vérifié le 25/12/2026 en conteneur, noyaux 7.3.11-200 (Fedora 44) et 7.3.11-300 (45), pilote de Terra 620.85.02 et une clé de `sbctl` :

- `akmods --kernels NOYAU` ne fait rien, et le module garde l'ancienne clé ;
- `akmods --force --rebuild --kernels NOYAU` le compile et le signe avec la nouvelle, en 40 secondes environ ;
- `modinfo -F sig_key` donne le numéro de série du certificat, sans root.

`pixodrome-driver-key check` compare ce numéro avec ceux de `mokutil --db` et `--list-enrolled`, pour chaque noyau installé. `rebuild` recompile ce qui est refusé. Le plan prévient seulement : l'utilisateur lance `rebuild` une fois le reste appliqué. Non essayé avec la série 580, ni le chargement du module ensuite.

`check-local` et `rebuild-local` font de même avec la clé locale seule, avant de [quitter une ancienne clé personnelle](secure-boot.md#une-ancienne-clé-personnelle--quitter-cette-clé). `rebuild-local` refuse tant que cette clé n'est pas enrôlée : le pilote en place serait perdu.

### Secure Boot refuse le pilote en place

Le plan donne un seul avertissement, `nvidia-key-missing`, avec les solutions ([`docs/plan-json.md`](../docs/plan-json.md#pilote-nvidia-refusé)). `pixodrome-signatures module` le décide pour le noyau en cours, sans root : la clé d'`akmods` est réservée à root, et sa [copie](secure-boot.md#la-clé-locale) dit seulement si la clé d'aujourd'hui est enrôlée, pas si elle a signé ce module. Sans réponse, il vient si aucune clé acceptée qui a pu signer ce pilote n'est connue, et si `pixodrome-driver-key check` n'en trouve pas.

- Code 10, la clé attend l'écran MOK : pas d'avertissement.
- L'ancienne clé d'`akmods` est enrôlée et a signé ce pilote : pas d'avertissement, même si celle d'aujourd'hui reste à enrôler.
- Faire accepter la clé de cet ordinateur ne suffit que si elle a signé le module. Signé par une ancienne clé, par une clé inconnue ou pas du tout, il faut aussi le recompiler (`pixodrome-driver-key rebuild`). Le plan ne compare pas le module à la copie de la clé : le texte donne donc toujours les deux.
- Pilote de RPM Fusion : la clé est proposée aussi (`--add secure-boot-mok`), car `akmods` le signe de la même façon.
- Un pilote que ce plan remplace : l'avertissement nomme le nouveau, et la clé que le plan demande pour lui. Il ne propose pas de recompiler l'ancien.
- Un pilote que [la clé locale d'abord](secure-boot.md#la-clé-locale-dabord) garde jusqu'au passage suivant, parce que sa clé est connue pour manquer sans que le noyau en cours ait répondu : seul `local-key-first` le dit, avec `refused_driver`. En Setup Mode, seul `not-ready-for-secure-boot` le dit.
- Un pilote appliqué depuis le démarrage, ou un module absent : pas de question. D'autres messages le disent déjà.
- Le noyau en cours est un CachyOS signé par une ancienne clé personnelle, qui refuse un pilote pourtant bien signé : seul `refused-kernels` le dit.

Vérifié le 28/12/2026 en conteneur (cas `driver_kernel`), vrai module d'`akmods`, `mokutil` et firmware simulés. Le texte : `crates/cli/tests/secure_boot.rs`. Rien n'est vu sur un vrai démarrage.

## Que se passe-t-il si le module manque au démarrage ?

Les paquets de Terra bloquent nouveau et nova-core, dans `modprobe.d` et sur la ligne de démarrage. Cela empêche seulement leur chargement automatique : `modprobe nouveau`, par son nom, reste possible.

Les quatre pilotes installent donc `pixodrome-nouveau.service`, avant leur transaction, pour qu'il serve même si la compilation échoue. À chaque démarrage sans `/sys/module/nvidia`, après `akmods` et avant l'écran de connexion :

- le module est là : il essaie de le charger ; sinon, ou si cela échoue, il charge nouveau ;
- sans carte NVIDIA, il ne fait rien ; sans pilote installé, il se retire lui-même. Il ne part donc qu'au démarrage qui suit le retrait du pilote.

Ses scripts sont copiés dans `/etc/pixodrome` : il marche encore sans Pixodrome. SELinux n'a pas de règle pour un programme de `/etc` : le service lance donc `/usr/bin/bash` avec le script en argument (règles lues avec `sesearch`, Fedora 44 et 45, 27/12/2026). Un pilote installé sans ce service, ou avec d'anciennes copies, redevient « à faire » pour Terra et « mise à jour disponible » pour le pilote signé.

Si nouveau échoue aussi, un affichage de base sans accélération est probable [déduit] : `nvidia-boot-update`, de Terra, retire `nomodeset` et ce qui désactive `simpledrm`. RPM Fusion a un secours semblable, `nvidia-fallback.service` (lu dans `xorg-x11-drv-nvidia` 620.85.02-1, Fedora 45). Rien de cela n'est essayé sur une vraie carte.

Pendant ce temps, Pixodrome n'applique que la réparation du pilote, avant toute mise à jour ([`docs/plan-json.md`](../docs/plan-json.md#module-nvidia-manquant)). Pour démarrer sur un autre noyau : [`noyaux.md`](noyaux.md#comment-choisir-un-autre-noyau-au-démarrage-).

Vérifié le 27/12/2026 en conteneur (cas `default_kernel_nvidia`), pilote de Terra, série actuelle : le service est activé, `systemd-analyze verify` l'accepte, `modprobe -n nouveau` le chargerait, et le noyau qui a le module est nommé. nouveau est dans `kernel-modules`, pas dans `kernel-core`. Pas vu : un vrai démarrage.

## Comment mettre à jour les listes de cartes graphiques ?

`crates/engine/src/detections/gpu_ids.rs` contient les identifiants PCI des cartes NVIDIA **et** Intel. Il est écrit en entier par `tools/generate-gpu-ids.py` : **les trois sources sont nécessaires, même pour ne changer que NVIDIA**. Reprendre alors les deux versions d'Intel du tableau. Ne pas modifier le fichier à la main.

| Liste | Source | Version |
|---|---|---|
| NVIDIA : série actuelle, 580, plus anciennes (470 à 71.86) | [Appendix A du README du pilote](https://download.nvidia.com/XFree86/Linux-x86_64/620.85.02/README/supportedchips.html) | 620.85.02, celle de Terra |
| Intel : pilote vidéo | [Code du pilote](https://github.com/intel/media-driver/archive/refs/tags/intel-media-26.3.5.tar.gz), appels `RegisterDevice` | 26.3.5, celle de Fedora 44 et 45 |
| Intel : OpenCL | [Code du moteur OpenCL](https://github.com/intel/compute-runtime/blob/26.40.40196.17/shared/source/dll/devices/devices_base.inl), table `DEVICE` | 26.40.40196.17, celle de Fedora 44 |

Listes tirées le 24/12/2026 ; ces versions sont toujours celles des dépôts le 28/12/2026.

**Une carte n'est pas reconnue ?** `lspci -nn -d 10de:` donne son identifiant (`10de:XXXX`). Le chercher dans l'Appendix A de la version livrée par Terra : s'il n'y est pas, ce pilote ne la gère pas encore, et il n'y a rien à changer ici.

**Quand ?** À chaque nouvelle version livrée par Terra ou Fedora. Remplacer les numéros, dans un dossier vide ; `rustfmt` est nécessaire :

```bash
curl -fLO https://download.nvidia.com/XFree86/Linux-x86_64/620.85.02/README/supportedchips.html
curl -fL https://github.com/intel/media-driver/archive/refs/tags/intel-media-26.3.5.tar.gz | tar xz
curl -fL https://github.com/intel/compute-runtime/archive/refs/tags/26.40.40196.17.tar.gz | tar xz
CHEMIN_DU_DÉPÔT/tools/generate-gpu-ids.py supportedchips.html media-driver-intel-media-26.3.5 compute-runtime-26.40.40196.17
```

Puis relire `git diff`, lancer `cargo test --locked -p pixodrome-engine --test gpu`, et mettre à jour ce tableau.

- **Carte absente d'une liste** : pour Intel, la réponse est non, ce pilote ne la prend pas en charge. Pour NVIDIA, elle est indéterminée : la carte peut être plus récente que la liste.
- **OpenCL** : depuis Tiger Lake seulement ; les cartes plus anciennes demandent un paquet « legacy1 », absent de Fedora. Le pilote vidéo commence à Broadwell : d'où `gpu-intel-opencl` et `gpu-intel-recent`. Fedora 45 livre 26.44.40734.11, avec deux cartes de plus (`6751`, `B0A1`) : la plus ancienne des deux versions est retenue, valable partout. La bibliothèque `libigdrcl.so` des deux paquets contient toutes les cartes de sa liste (24/12/2026).
- La [documentation d'Intel](https://github.com/intel/media-driver/blob/intel-media-26.3.5/README.md#supported-platforms) nomme les plateformes, pas leurs identifiants : ils viennent du code de la même version. Le code livré par Fedora 45, sans les parties non libres, a les mêmes.
- Certaines lignes de NVIDIA précisent le fabricant du PC (`1FF0 1028 1612`). Seul le premier nombre compte : aucune puce n'est dans deux séries, et le script s'arrête si cela change.

## Que changer quand NVIDIA crée une nouvelle série ?

Seulement si des cartes passent dans une série de pilotes figée. Pour une carte récente non reconnue, la section précédente suffit.

Le générateur s'arrête sur « the series have changed ». Des cartes de la série actuelle viennent de passer dans une série figée, comme la 580.

**D'abord, vérifier que les deux sources livrent son pilote**, sur Fedora 44 et 45. Sinon, ces cartes n'auraient plus de pilote proposé : en parler au mainteneur avant de changer les listes.

```bash
dnf repoquery --releasever=45 --repofrompath=t,'https://repos.fyralabs.com/terra$releasever-nvidia' --repo=t 'akmod-nvidia*' 'nvidia-driver*'
skopeo inspect --no-tags docker://ghcr.io/ublue-os/akmods-nvidia-lts:main-45   # ou l'image de la nouvelle série
```

Regarder aussi si l'image `lts` a changé de série, et pour quels noyaux CachyOS le pilote se compile : c'est ce qui a limité la série 580 au noyau LTS.

Puis changer ensemble :

| Où | Quoi |
|---|---|
| `tools/generate-gpu-ids.py` | la série attendue dans `nvidia_series`, et la constante écrite |
| `crates/engine/src/detections.rs`, `detections/gpu.rs` | la détection `gpu-nvidia-…`, l'ordre des listes |
| `crates/engine/src/decision.rs`, `role.rs` | une valeur de `Series`, un rôle par pilote : le compilateur réclame le reste, et [la carte du code](../docs/architecture.md#un-noyau-cachyos-ou-une-série-de-cartes-nvidia) dit ce qu'il ne voit pas |
| `crates/engine/src/driver_module.rs`, `eac.rs`, `secure_boot.rs`, `suitability.rs` | les endroits qui nomment `GpuNvidia580xx`, dont le cas de deux cartes de séries différentes |
| `crates/cli/src/text.rs`, `wrap.rs` | le nom de la série, les phrases sur deux cartes, l'option à ne pas couper |
| `modifications.toml` | un pilote de Terra, un pilote signé, `cuda-…`, leur `role`, leurs `removes` et ceux des autres ; `when` et `when_none` de `lact` et des noyaux CachyOS |
| `system/pixodrome-driver-module`, `pixodrome-driver-kernel`, `pixodrome-module-build`, `pixodrome-nvidia-signed` | le suffixe des paquets, l'ordre des noyaux, la place demandée, l'image et ce qu'elle remplace |
| `docs/plan-json.md`, ce document, `noyaux.md` | les noms et les tableaux |
| `tests/containers/leftovers/nvidia.sh`, `nvidia-update.sh`, `crates/engine/tests/real_catalogue.rs` | un cas par remplacement ; les ajouter à `all_cases` |

`grep -rn 580 crates system tools modifications.toml tests` montre s'il en reste.

## Diagnostiquer

| Symptôme | Regarder | Cause possible |
|---|---|---|
| Écran en basse définition, `nouveau` chargé | `pixodrome-driver-module check`, puis `kernels` | Le noyau en cours n'a pas le module : appliquer la réparation que le plan propose, ou démarrer sur un noyau nommé |
| Module présent, mais pas chargé, Secure Boot actif | `pixodrome-signatures module`, pour le noyau en cours ; `pixodrome-driver-key check`, pour tous ; `mokutil --list-enrolled` | Signé par une clé que le firmware n'accepte pas, ou demande MOK jamais confirmée. Le plan le dit (`nvidia-key-missing`) |
| « Performance » reste « à faire » | `/var/cache/akmods/nvidia/*.failed.log`, `/var/lib/pixodrome/driver-not-built` | Compilation en échec pour ce noyau |
| Un ancien noyau continue de démarrer après une mise à jour | `pixodrome-unfinished-driver`, puis `pixodrome-kept-kernel` | Module inachevé, faute de place : appliquer la réparation. Ou noyau gardé, car le pilote ne se compile pas |
| « Not enough space to build the NVIDIA driver », « is cut short » | `pixodrome-build-place find installed` ; `df -h /tmp /var/tmp` | Plus de place pour compiler : libérer le disque, puis appliquer de nouveau |
| Le pilote signé ne se met pas à jour | `pixodrome-nvidia-signed check; echo $?` | 11 ou 12 : comparaison impossible. 0 : Universal Blue n'a rien de plus récent |
| DNF ne met plus à jour le noyau | `/etc/dnf/versionlock.toml` | Voulu avec le pilote signé |
| « Held back » pendant une mise à jour | [`mises-a-jour.md`](mises-a-jour.md#diagnostiquer) | |

Ces scripts sont dans `/usr/libexec/pixodrome/`. Aucune de ces commandes ne change le système.

## Sources

- https://download.nvidia.com/XFree86/Linux-x86_64/620.85.02/README/supportedchips.html
- https://docs.terrapkg.com/usage/installing
- https://rpmfusion.org/Howto/NVIDIA
- https://github.com/ublue-os/akmods
- https://github.com/intel/media-driver/blob/intel-media-26.3.5/README.md et https://github.com/intel/compute-runtime/blob/26.40.40196.17/README.md
