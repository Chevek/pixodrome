# Fedora, dépôts et pilotes

État au 24/12/2026. « Constaté » : observé sur Fedora 45, ou par simulation DNF. « Documenté » : tiré de la source officielle. « Vérifié » : réellement exécuté, sur le PC ou dans le conteneur indiqué.

## Constaté (DNF 5.4.10)

- `dnf check-upgrade` rend 100 si des mises à jour existent, 0 sinon et 1 en cas d'erreur (pages de manuel `dnf5-check-upgrade` et `dnf5`).
- `dnf groupupdate` et `dnf config-manager --enable` n'existent plus.
- **Mesa de Terra** : `dnf install` garde celui de Fedora ; il faut `--from-repo=terra-mesa --allowerasing`, qui retire aussi les paquets `-freeworld`.
- **NVIDIA de Terra** : `akmod-nvidia` et `nvidia-driver`, ou `akmod-nvidia-580xx` et `nvidia-driver-580xx`. La transaction se résout sans RPM Fusion.
- **FFmpeg de RPM Fusion** : `ffmpeg`, `ffmpeg-libs`, `libavdevice`, `x264-libs`, `x265-libs` et `vvenc-libs` suffisent.
- Déjà dans Fedora : `libva-nvidia-driver`, `libva-intel-media-driver`, `gstreamer1-plugin-libav`.
- `p7zip` est remplacé par `7zip` ; `mozilla-fira*` ne correspond à aucun paquet.

## Documenté

- **NVIDIA** : attendre la compilation du module (jusqu'à 5 min) avant de redémarrer ; `modinfo -F version nvidia` doit répondre.
- **Séries NVIDIA** : `580xx` pour Maxwell, Pascal et Volta. La liste officielle des puces tranche pour Pascal, sur lequel le guide RPM Fusion est ambigu : ses cartes (GTX 10, GT 1030, MX150…) n'y figurent que sous « The 580.xx driver ».
- **OpenCL pour Intel** : depuis Tiger Lake seulement, selon Intel (version 26.40, celle de Fedora 44) ; les plus anciennes demandent un paquet « legacy1 », absent de Fedora. Le pilote vidéo commence à Broadwell : d'où deux détections, `gpu-intel-opencl` et `gpu-intel-recent`.
- **LACT** : COPR `ilyaz/LACT`, puis activer `lactd`.

## Vérifications sans root

Constaté le 24 décembre 2026 sur Fedora 45 (GNOME, AMD).

- `dnf`, même pour lire, écrit un journal dans `~/.local/state` : préférer `rpm` dans une vérification. Exception : `dnf -q repo list --enabled`, seul à donner l'état réel des dépôts, répond en moins d'une seconde, sans réseau.
- `rpm -q --qf '%{vendor}'` distingue le Mesa de Terra (`Terra`) de celui de Fedora (`Fedora Project`).
- Illisibles sans root : `/boot/loader/entries`, `/etc/pki/akmods/certs` (d'après le paquet `akmods`), les clés de `sbctl` (mode 0400, d'après sa source 0.18). `/boot`, `mokutil --db` et `mokutil --sb-state` sont lisibles. Pour les entrées et le certificat de `sbctl`, Pixodrome laisse un témoin et une copie publics : voir `secure-boot-eac.md`.
- `modinfo -k NOYAU -F signer MODULE` répond sans root (essayé avec `amdgpu`).
- `skopeo inspect` rend 2 si l'étiquette n'existe pas, et 1 pour tout le reste : seul son message distingue un réseau absent (`dial tcp`, `context deadline exceeded`…) d'un accès refusé (`403 Forbidden`). Version 1.25.1.
- `skopeo inspect` liste toutes les étiquettes de l'image, 6 à 11 s ; avec `--no-tags`, 1 s.

## Restes d'une ancienne installation

Vérifié le 24 décembre 2026 sur un PC Fedora 45 (GNOME, AMD) :

- `dnf swap kernel-cachyos-headers kernel-headers` : les paquets de compilation et ROCm restent en place.
- `dnf copr enable ilyaz/LACT`, `dnf swap lact-libadwaita lact`, puis `systemctl enable lactd` et `systemctl restart lactd` : LACT passe de 0.5.7 à 0.10.2, le service est actif et convertit l'ancienne configuration.
- Ensuite, `dnf check` ne signale aucun problème.

Vérifié le 24 décembre 2026 en conteneur, sur Fedora 44 et sur Fedora 45, avec les commandes du catalogue (`tests/containers/leftovers.sh`) :

- **LACT** : `lact` remplace `lact-libadwaita` 0.6.0, sans autre retrait, et `lactd` est activé.
- **Mesa « freeworld »** : les quatre paquets `mesa-va-drivers-freeworld` et `mesa-vulkan-drivers-freeworld` (64 et 32 bits) sont retirés, sans autre retrait. `mesa-dri-drivers` et `mesa-vulkan-drivers` viennent ensuite de Terra, en 64 et 32 bits.
- **`kernel-cachyos-headers`** : `kernel-headers` de Fedora le remplace, sans autre retrait. Aucun dépôt ne fournit plus ce paquet (COPR `bieszczaders` compris) : le script en fabrique un vide, avec le même nom, la même version (`6.12.9-cb1.0.fc41`) et `Provides: kernel-headers`. Le vrai a été remplacé sur le PC, voir plus haut. Le même paquet, fait pour la version de Fedora en place, n'est pas un reste.
- **Pilotes vidéo Intel** : `intel-media-driver` et `libva-intel-driver` (64 et 32 bits) sont retirés l'un après l'autre, sans autre retrait. Avec une carte Intel Haswell simulée, le plan les laisse en place.
- **Refus** : si un autre paquet exige l'un de ces trois restes, les commandes échouent, et la liste des paquets, avec leurs versions et dates d'installation, ne change pas.
- Dans tous les cas, `dnf check` ne signale rien, et une nouvelle analyse donne le reste absent et, s'il y en a une, la modification déjà faite.

Non vérifié par ces conteneurs, qui n'ont ni systemd actif ni carte graphique : le redémarrage de `lactd`, l'accélération vidéo, Steam.

Constaté au même endroit, sur Fedora 45 : `dnf install mesa-va-drivers-freeworld` après le Mesa de Terra remet celui de Fedora. Les deux ne cohabitent donc pas.

### Pilote NVIDIA de RPM Fusion vers celui de Terra

Vérifié les 24 et 25 décembre 2026 en conteneur, avec les commandes de « Performance » et le même script (cas `nvidia_rpmfusion` et `nvidia_rpmfusion_580xx`). **Non vérifié sur une vraie carte** : ni affichage, ni chargement du module, ni redémarrage, ni Secure Boot.

| Série | Fedora 44 | Fedora 45 |
|---|---|---|
| Actuelle | Remplacé, 32 bits compris (620.85.02 vers 620.85.02) | Remplacé, 32 bits compris (620.85.02 vers 620.85.02) |
| 580 | Remplacé, 32 bits compris (vers 580.196.11, le 25/12/2026 ; en échec la veille, voir plus bas) | Remplacé, 32 bits compris (580.196.07 vers 580.196.11) |

- Une seule transaction retire les paquets `xorg-x11-drv-nvidia*` et installe le pilote de Terra ; le dernier module compilé reste en place jusqu'au nouveau. Aucun autre retrait, sauf `nvidia-modprobe` pour la série 580, que `nvidia-modprobe-580xx` remplace. `dnf check` ne signale rien.
- Le module est vraiment compilé, pour le noyau du conteneur : il a la version du pilote de Terra et la signature de la même clé d'`akmods` qu'avant.
- **Paquets 32 bits en retard** : le 24/12/2026, sur Fedora 44, Terra avait `nvidia-driver-580xx-libs` en 580.196.07 pour x86_64 et en 580.178.04 pour i686. DNF refuse les deux ensemble, même sur une machine neuve : les commandes échouaient avant la transaction, et le pilote de RPM Fusion restait. Terra l'a rattrapé le lendemain (580.196.11 pour les deux), et le remplacement a réussi. Un tel retard peut revenir : le script le dirait (`NOT TRIED`, code 1).

Constaté dans ces conteneurs (DNF 5.4.10) :

- À version égale, `dnf install --allowerasing` garde l'`akmod-nvidia` de RPM Fusion avec le pilote de Terra. `dnf do --action=remove … --action=install --from-repo=terra-nvidia …` change les deux.
- `dnf do` retire aussi ce dont plus rien n'a besoin, ici plus de 180 paquets, sauf avec `--setopt=clean_requirements_on_remove=False`.
- `nvidia-driver-580xx` ne déclare pas de conflit avec `xorg-x11-drv-nvidia-580xx` : DNF installerait les deux. Celui de `nvidia-modprobe` avec `nvidia-modprobe-580xx` porte sur un fichier et n'apparaît qu'à l'exécution, pas avec `--assumeno`.
- `modinfo -F version nvidia` répond dès le début avec l'ancien module : il faut attendre la version du nouveau pilote. Le nouveau module répond aussi avant la fin de l'installation de son paquet : `dnf check` a trouvé une fois les deux versions, d'où l'attente de la fin d'`akmods`.
- Le dépôt NVIDIA de Terra (priorité 80) passe avant RPM Fusion (99) pour les paquets de même nom. Après un échec, les commandes le limitent donc à `nvidia-driver-selinux`.

Simulé seulement, sur Fedora 45 : le passage de la série actuelle ou 470 de RPM Fusion à la série 580 de Terra, et de la série 470 à l'actuelle, retire aussi l'`akmod` et les réglages de l'ancienne série.

### Tout pilote NVIDIA vers le pilote signé (« Protected Games »)

Vérifié le 24 décembre 2026 en conteneur, avec les commandes du catalogue et le même script (cas `signed_*`), les vraies images d'Universal Blue et leur signature. `mokutil`, `grubby` et les variables du firmware sont simulés. **Non vérifié sur une vraie carte** : ni affichage, ni chargement du module, ni redémarrage, ni Secure Boot.

| Pilote remplacé, compilé par `akmods` | Fedora 44 | Fedora 45 |
|---|---|---|
| RPM Fusion, série actuelle | Remplacé | Remplacé |
| RPM Fusion, série 580 | Remplacé | Remplacé |
| Terra, série actuelle | Remplacé | Remplacé |
| Terra, série 580 | Remplacé | Remplacé |

- Une seule transaction retire l'ancien pilote, son `akmod` et ses modules, et installe pilote (32 bits compris), module signé et noyau. Aucun autre retrait ; `dnf check` ne signale rien. Pour la série 580, les paquets au nom suffixé, dont `nvidia-settings-580xx`, sont remplacés par ceux de l'image, sans suffixe.
- Si un autre paquet exige l'ancien pilote, DNF refuse la transaction : rien n'est retiré, l'ancien module reste, rien n'est verrouillé et aucune suppression de clé n'est demandée. La suppression de la clé d'`akmods` refuse alors aussi.
- Si la clé inconnue n'est pas celle d'`akmods`, tout s'arrête avant le téléchargement, et aucune clé n'est demandée.
- Les cas de Terra partent du noyau de la sortie de Fedora, plus ancien que celui de l'image. Si les paquets 32 bits de Terra sont en retard, l'ancien pilote est installé sans eux et le script le dit : c'était le cas de la série 580 sur Fedora 44 le 24/12/2026, plus depuis le 25/12/2026.

### Mettre à jour le pilote signé, puis revenir à « Performance »

Vérifié le 24 décembre 2026 en conteneur, sur Fedora 44 et 45, pour les deux séries (cas `signed_update*`). La première version est une image factice, faite de petits paquets aux vrais noms ; la seconde est la vraie image. **Non vérifié sur une vraie carte.**

- `update` remplace le noyau, le pilote et le module malgré les verrous, puis verrouille les nouvelles versions. Un verrou posé par l'utilisateur sur un autre paquet reste, et `nvidia-gpu-firmware` n'est pas verrouillé.
- Les commandes de « Performance » lèvent les verrous du pilote signé et installent celui de Terra dans une seule transaction. Si elle échoue, le pilote signé et ses verrous sont intacts. Les deux séries sont essayées avec les paquets 32 bits, depuis le 25/12/2026 pour la série 580 sur Fedora 44, quand Terra a rattrapé son retard.
- Entre la transaction et la fin d'`akmods`, aucun module NVIDIA n'est sur le disque : ne pas redémarrer avant la fin des commandes.

Constaté dans ces conteneurs :

- `dnf versionlock delete` (DNF 5.4.10) n'accepte que des noms exacts. Avec un motif comme `'nvidia-*'` ou un nom complet avec version, il ne supprime rien, ne dit rien et réussit.
- `akmods` ne compile de lui-même que pour le noyau en cours et celui par défaut (lu dans son code). Avec un noyau en cours sans `kernel-devel`, et sans noyau par défaut connu, il n'a rien compilé. Ce peut être le cas d'un noyau resté verrouillé longtemps : les commandes demandent alors le module du plus récent, qui devient celui par défaut.

- Un appel à `akmods` rend 0 même si la compilation a échoué : seul le module compte. Le crochet d'`akmods` lance `akmods@NOYAU.service` à l'installation d'un noyau, sauf pendant une mise à jour hors ligne (lu dans son code le 27/12/2026, version 0.6.2-14).
- « Performance » n'est « déjà faite » que si le noyau en cours a le module à la version du pilote, ou, sans ses en-têtes ou après un échec de compilation pour lui, si le noyau qui va démarrer l'a. Sinon ses commandes le compilent de nouveau.

### D'une série NVIDIA à l'autre

Vérifié le 28 décembre 2026 en conteneur, sur Fedora 44 et 45 (cas `series_terra` et `series_signed`) : la fausse carte change quatre fois par cas, et les commandes du catalogue remplacent le pilote à chaque fois. Sans Secure Boot. **Non vérifié sur une vraie carte.**

| Pilote en place | Vers | Résultat |
|---|---|---|
| Terra, série 580 | signé ou Terra, série actuelle | Remplacé |
| signé, série 580 | signé ou Terra, série actuelle | Remplacé |
| signé ou Terra, série actuelle | signé ou Terra, série 580 | Remplacé |

- Une seule transaction retire l'ancien pilote et installe le nouveau ; `dnf check` ne signale rien, et aucun paquet de l'ancienne série ne reste. Si elle échoue, l'ancien pilote reste entier : essayé à chaque changement, avec un paquet qui l'exige.
- Si le noyau en cours n'a pas le module de l'ancien pilote, le plan ne garde que la réparation, et propose le pilote de la nouvelle carte.
- Le module d'un pilote de Terra est compilé **avant** la transaction, et entre dedans, si un noyau a le module du pilote en place : la série 580 pilote encore des cartes récentes, et l'ancien pilote peut donc servir. S'il ne se compile pour aucun noyau, ou s'il ne peut pas être téléchargé, rien n'est remplacé (`pixodrome-driver-kernel replace`). Peuvent rester `akmods`, ce que la compilation demande (`gcc-c++`, par exemple), les en-têtes d'un noyau et, à défaut d'en-têtes de Fedora, un noyau de Fedora. Sans module en place, il n'y a rien à perdre : il est compilé après. Essayé dans les deux mêmes cas : avec des en-têtes abîmés exprès, l'ancien pilote et son module restent ; réparés, le module du nouveau est dans la même transaction que lui.

Les deux séries ont les mêmes fichiers, sans conflit déclaré, et DNF ne remplace pas tout de lui-même. Constaté :

- La série 580 de Terra a des noms suffixés (`-580xx`) ; celle d'Universal Blue a les noms de la série actuelle. Seule la version les distingue.
- `nvidia-driver-common`, propre à la série actuelle, rend obsolètes `libnvidia-cfg`, `libnvidia-gpucomp` et `libnvidia-ml` de l'image 580. Vers la série actuelle, DNF les retire donc : ils sont déclarés. Vers la série 580, il faut retirer `nvidia-driver-common`, sinon DNF ne trouve pas de solution.
- `pixodrome-nvidia-signed in-the-way open|lts` nomme les paquets à retirer.
- Aucun paquet n'exige une version de `nvidia-modprobe` : celui de l'image 580 restait avec le pilote actuel de Terra. `dnf do --action=install` ne met pas à jour un paquet déjà installé ; le retirer par son nom complet dans la même transaction donne une simple mise à jour.
- **Options du noyau et services** : les paquets de l'ancien pilote partent après l'arrivée des nouveaux. Quand leurs noms diffèrent, leur script de retrait enlève `rd.driver.blacklist=nouveau` du menu de démarrage et désactive les services (`nvidia-powerd`, et ceux de la veille pour la série 580), que le nouveau pilote venait d'ajouter. Cela touchait aussi le passage de Terra 580 au pilote signé 580. Les commandes les remettent après la transaction.

### Retirer un paquet sans en emporter d'autre

Constaté le même jour, dans les mêmes conteneurs (DNF 5.4.10) :

- `dnf remove` ne refuse pas un retrait qui en entraîne d'autres : il retire aussi les paquets qui exigent celui qu'on nomme, puis ceux dont plus rien n'a besoin (`clean_requirements_on_remove=1` par défaut). `--no-autoremove` n'évite que les seconds, et aucune option n'a été trouvée pour refuser les premiers.
- `rpm -e` échoue si un paquet installé exige celui qu'on nomme, sans rien changer, et ne retire jamais rien d'autre. D'où son emploi pour les retraits du catalogue. Il lui faut `--allmatches` quand le paquet est là en 64 et 32 bits.
- Conséquences de `rpm -e` : le retrait n'est pas dans `dnf history`, et les bibliothèques devenues inutiles restent, jusqu'à un `dnf autoremove`.
- `dnf swap` échoue de lui-même si un paquet exige celui qu'on remplace, mais retire aussi ce dont plus rien n'a besoin, sauf avec `--setopt=clean_requirements_on_remove=0`.

Le script demande podman, sans root, et le réseau, avec quelques minutes, plus longtemps pour NVIDIA (centaines de Mo de paquets et compilation du module). Il accepte une version et un cas, par exemple `tests/containers/leftovers.sh 45 lact`. Plusieurs cas tournent en même temps, selon les processeurs, la mémoire et le disque libres (`tests/containers/common.sh`) ; aucun ne démarre s'il reste moins de 8 Go de mémoire disponible, ou moins d'un tiers du total sur un petit ordinateur. `akmodsbuild` lance autant de compilateurs que `/proc/cpuinfo` montre de processeurs, et n'écoute ni `RPM_BUILD_NCPUS` ni les macros de RPM (constaté le 28/12/2026, Fedora 45) : les conteneurs voient donc une liste raccourcie. L'image de Fedora n'a pas le groupe `core`, que les commandes de Terra mettent à jour : le script en fait une image de base, refaite à chaque lancement et supprimée à la fin, comme celle de Fedora s'il l'a téléchargée.

Les paquets téléchargés et les images d'Universal Blue (cas `signed_*`, environ 800 Mo chacune) sont gardés deux semaines au plus dans `~/.cache/pixodrome-tests`, ou dans le dossier `PIXODROME_TEST_CACHE`. Chaque cas travaille sur sa copie, sans place en plus sur Btrfs, et y remet ses nouveaux paquets. Le dossier peut être supprimé quand aucun essai ne tourne. Les listes des dépôts sont relues à chaque lancement : les versions essayées sont donc celles du jour.

Simulé seulement, avec `dnf --assumeno`, le même jour :

- `dnf remove kernel-cachyos-headers` retirerait 188 paquets (8 Gio), dont ceux de compilation et de ROCm : ce paquet fournit `kernel-headers`, requis par `glibc-devel`.
- `dnf install lact` échoue si `lact-libadwaita` est présent.
- `dnf remove intel-media-driver` et `dnf remove libva-intel-driver` ne retirent que le paquet nommé. `intel-media-driver` cohabite avec `libva-intel-media-driver` : le premier est dans `dri-nonfree`, le second dans `dri`.

## Flathub et les dépôts tiers de Fedora

Constaté le 25 décembre 2026 en conteneur, sur Fedora 44 (`fedora-third-party` 0.10) et 45 (0.11), avec DNF 5.4.10 et Flatpak 1.18.6 :

- `fedora-third-party enable` active Flathub, Google Chrome, les dépôts RPM Fusion NVIDIA et Steam et, sur Fedora 44 seulement, PyCharm.
- `fedora-third-party disable` laisse Flathub présent mais désactivé, avec un filtre. `flatpak remotes` ne le montre alors pas sans `--show-disabled`. `flatpak remote-add --if-not-exists` retire le filtre, mais n'active pas le dépôt : il faut aussi `flatpak remote-modify --enable`.
- `dnf config-manager setopt` échoue (code 1) si un seul des dépôts nommés est absent.

Vérifié le même jour en conteneur, sur Fedora 44 et 45, avec les commandes du catalogue (`tests/containers/leftovers.sh`, cas `flathub`) : Flathub est ajouté s'il est absent ou désactivé ; les dépôts RPM Fusion NVIDIA et Steam sont coupés s'ils sont actifs, et la modification redevient « à faire » si l'un d'eux est réactivé ; Google Chrome et PyCharm gardent leur état.

## Noyaux gardés par DNF

Vérifié le 25 décembre 2026 en conteneur, à la main, sur Fedora 44 et 45 (DNF 5.4.10), avec de faux paquets `kernel` et `kernel-cachyos-lto` et cinq mises à jour de suite de chacun, en alternance : la limite de 3 versions (`installonly_limit`) compte par nom de paquet. Il reste donc toujours les trois derniers noyaux Fedora et les trois derniers noyaux CachyOS : aucun ne chasse l'autre. Non essayé avec de vrais noyaux.

## GOverlay sur GNOME

Constaté par le mainteneur dans les essais en machine virtuelle du 25 décembre 2026 (ticket #46), avec GOverlay 1.7.5 (Fedora 44) et 1.8.0 (Fedora 45) :

- installer `plasma-breeze-qt6` et `qt6ct` ne change rien à l'écran ;
- avec `--style breeze`, deux flèches invisibles réapparaissent sur Fedora 44, mais les onglets y deviennent presque illisibles.

Le catalogue n'installe donc plus de thème Qt pour GOverlay. Les paquets déjà installés restent en place.

## Bloquer ou rejouer une transaction DNF

Vérifié le 25 décembre 2026 en conteneur, même résultat sur Fedora 44 et 45 (DNF et greffon 5.4.10.0-1 ; RPM 6.0.2 et 6.1.0) : `tests/containers/dnf-actions.sh [44|45]`. DNF, RPM et le greffon sont les vrais ; les paquets, noyaux compris, sont de petits paquets fabriqués par le script. Non essayé : de vrais noyaux, une vraie machine. La protection du noyau en cours n'est essayée que par un test du programme de contrôle.

Le greffon `libdnf5-plugin-actions` porte le contrôle de l'ADR 0007 :

- **Lire** : une action `goal_resolved` en `mode=json` demande `trans_packages` et reçoit tous les paquets avec leur action : `I` installé, `U` mis à jour, `D` rétrogradé, `R` réinstallé, `E` retiré, `O` ancien paquet remplacé, `C` raison changée.
- **Garder les dépendances inutiles** : une action `pre_base_setup` qui écrit `conf.clean_requirements_on_remove=0` l'emporte sur la configuration du système, pas sur `--setopt`. Rien n'est écrit dans `/etc/dnf`.
- **Bloquer** : avec `raise_error=1`, l'opération `error` arrête DNF (code 1) avant tout téléchargement, et rien ne change.
- **Mise à jour ou remplacement** : `O` désigne les deux. C'est l'ancienne version si un paquet du même nom arrive, sinon un paquet rendu obsolète par un autre.
- **Ancien noyau** : DNF le retire avec `E`, comme un retrait demandé. Il se reconnaît au même nom qui arrive en `I`, avec au moins `installonly_limit` versions restantes. Le contrôle n'y compte jamais le plus récent des noyaux installés, ni celui en cours. Un module compilé pour lui (`kernel-uname-r = VERSION`) part avec lui, aussi en `E`.
- **Scripts** : la commande du greffon hérite des variables d'environnement de `dnf`. Une variable posée par Pixodrome suffit donc à reconnaître ses appels, scripts et scriptlets RPM compris ; ailleurs, l'action ne fait rien. `env -i` et un service systemd la perdent. Le scriptlet d'`akmod-nvidia` (Terra) lance `akmods` en arrière-plan : lui en hérite.

Le programme de contrôle, `pixodrome-transaction-check`, reçoit la transaction, la note et refuse les retraits non déclarés. L'assistant vérifie avant chaque modification qu'il bloque vraiment, puis compare l'historique de DNF avec ces notes. Vérifié le 25 décembre 2026 en conteneur sur Fedora 44 et 45, avec le RPM et le vrai assistant (`tests/containers/apply.sh`) : retrait imprévu bloqué sans rien changer, y compris dans un script qui cache l'erreur ; retraits déclarés acceptés ; `dnf` hors de Pixodrome non bloqué ; rien n'est appliqué si le greffon est désactivé, si DNF ignore le refus ou si le fichier `.actions` manque.

Retraits déclarés (`removes` du catalogue), relevés le même jour sur Fedora 44 et 45, identiques sur les deux :

- `multimedia-codecs` : `ffmpeg-free` et sept `lib*-free`. `cachyos-settings` : `zram-generator-defaults` et `systemd-oomd-defaults`. `secure-boot-key` : `sbctl`, que ses commandes installent elles-mêmes. Ces deux dernières ont leur cas (`cachyos_settings` et `secure_boot_key`) ; pour la clé, le vrai `sbctl` de Terra crée les clés, mais l'enrôlement et le firmware sont simulés.
- `tests/containers/leftovers.sh` ne passe pas par le vrai assistant, qui refuserait ces machines factices : sa fonction `as_pixodrome` donne les mêmes commandes au même programme de contrôle, puis compare elle aussi l'historique de DNF. Le vrai assistant est essayé par `apply.sh`, avec un petit catalogue.
- Pilotes NVIDIA : paquets de RPM Fusion, modules compilés, paquets de Terra au nom suffixé par la série, et, pour la série 580 de Terra, ceux de l'image d'Universal Blue. L'autre sens ne retire que `akmod-nvidia` et les modules, car les noms sont les mêmes.
- Les autres modifications essayées ne retirent rien, avec les paquets de Fedora Workstation et de Fedora KDE seulement inscrits dans la base RPM (`--justdb`), à la main, sans script dans le dépôt. Certaines commandes échouaient ensuite dans ce conteneur, faute des fichiers : `steam`, `kde-connect`, noyau CachyOS et sa signature.
- `rpm -e` ne passe pas par DNF : le contrôle ne le voit pas. Il ne retire jamais que les paquets nommés.
- Quelques paquets rendus obsolètes par ceux du catalogue (`scxctl`, `bore-sysctl`, `uksmd`, très anciens Mesa) sont bloqués exprès : le catalogue ne les déclare pas, et l'utilisateur doit décider lui-même de leur retrait. S'ils sont là, la modification échoue sans rien changer et le bilan les nomme (déduit des métadonnées, non exécuté).

Pièges :

- Programme de contrôle absent, non exécutable, en échec, tué ou incohérent : la transaction est bloquée. S'il ne finissait jamais, DNF attendrait sans limite : le nôtre s'arrête après 30 s, ce qui bloque.
- Tout passe, sans erreur, si le greffon ou les greffons sont désactivés, si le fichier `.actions` manque, si `raise_error=1` manque, si la ligne contient une variable `${…}` inconnue, ou avec `--no-plugins`, `--disable-plugin`, `--setopt=pluginconfpath=` et `LIBDNF_PLUGINS_CONFIG_DIR`.
- `dnf --version` liste aussi un greffon désactivé, en version `0.0.0`.
- Si le fichier `actions.so` manque, ou si un seul fichier `.actions` est mal écrit, plus aucun `dnf` ne fonctionne.
- Pour savoir si le contrôle bloque vraiment : `dnf remove --assumeno` d'un paquet non prévu, sans réseau. Son code est 1 dans tous les cas : c'est le message du contrôle, affiché par DNF, qui fait foi.
- Un `dnf` lancé avec ces options ne laisse aucune note, mais reste dans `dnf history` : `dnf history info --json ID` donne les mêmes paquets et actions que le greffon. `user_id` est l'identifiant de connexion (`/proc/self/loginuid`), ou 0 pour un service.
- L'action est appelée même s'il n'y a rien à faire ou si la transaction est impossible : l'avoir lue ne prouve pas qu'elle a eu lieu.

Constaté le même jour sur Fedora 45 :

- `--store=DOSSIER` (`install`, `remove`, `do`) télécharge les paquets et écrit la transaction dans `transaction.json` (paquet, action, dépôt), sans rien installer. S'il n'y a rien à faire, le dossier n'est pas créé.
- `dnf replay` l'exécute, mais avertit : « skipped OpenPGP checks for 1 package ». D'où le choix du greffon (ADR 0007).

## Clé d'un dépôt refusée pendant que Logiciels travaille

Constaté le 25/12/2026, essai A, Fedora 45 (DNF 5.4.10) : `cachyos-settings` a échoué avec « Failed to import public key […] can't create keyring lock on /usr/lib/sysimage/rpm/.keyring.lock (Resource temporarily unavailable) ».

- RPM n'attend pas ce verrou, contrairement à celui des transactions : DNF échoue avant de rien changer.
- D'après le journal, `dnf5daemon-server`, qu'utilise Logiciels, ouvrait une session 1 ms avant. Il relit les paquets et les clés après chaque changement, donc aussi après chaque étape de Pixodrome.
- L'assistant relance donc les commandes d'une étape qui échoue avec ce message, au plus trois fois, après 2, 5 et 10 secondes. Testé sur machine simulée seulement.

## Activer une extension GNOME

Constaté le 25 décembre 2026 en conteneur, à la main, avec l'extension Caffeine installée pendant que GNOME Shell tourne sans écran : Fedora 44 (GNOME Shell 50.6) et Fedora 45 (51.2), même résultat. Non essayé dans une vraie session.

| Étape | Résultat |
|---|---|
| Juste après l'installation | GNOME Shell ne connaît pas l'extension |
| Méthode D-Bus `EnableExtension`, celle de `gnome-extensions enable` | Répond `false`, et le réglage ne change pas |
| Ajout direct au réglage `enabled-extensions` de `org.gnome.shell` | Accepté, sans effet dans cette session |
| Session suivante | Extension active |

- GNOME Shell ne cherche les extensions du système qu'à son démarrage (lu dans `extensionSystem.js`, branches `gnome-50` et `gnome-51`).
- `gnome-extensions enable` n'écrit lui-même le réglage que si GNOME Shell ne répond pas. Elle échouerait donc juste après l'installation, d'où `system/pixodrome-gnome-extension`.
- L'ajout doit garder la liste de l'utilisateur, et retirer l'extension de `disabled-extensions` si elle y est, comme le fait GNOME Shell.

Vérifié le 25 décembre 2026 en conteneur, sur Fedora 44 (GNOME Shell 50.6) et Fedora 45 (51.2), par `tests/containers/gnome-extensions.sh` : application complète avec le RPM et `pkexec`, GNOME Shell sans écran, puis nouvelle session. Non essayé dans une vraie session.

- `/usr/libexec/pixodrome/pixodrome-gnome-extension UUID`, sans root, garde les autres extensions et leur ordre. GSConnect, AppIndicator et Caffeine sont actives à la session suivante, avec l'extension que l'utilisateur avait déjà.
- `gsettings get` écrit une liste vide `@as []`, et met entre guillemets doubles un texte qui contient une apostrophe. `gsettings set` accepte `[]`.
- Sans bus de session, `gsettings set` avertit, n'écrit rien et **réussit** : seule la vérification qui suit le montre.
- `disable-user-extensions` à `true` rend toutes les extensions inactives sans changer les listes. Pixodrome complète la liste, laisse ce réglage et le dit (décision du mainteneur, 25/12/2026). Une fois remis à `false`, l'extension est active à la session suivante.

## Paquets installés depuis RPM Fusion

Constaté le 24 décembre 2026 sur de vrais paquets, en conteneur, sur Fedora 44 (rpm 6.0.2) et Fedora 45 (rpm 6.1.0) :

- *free* et *nonfree* ont le même vendeur, `RPM Fusion`, mais chacun sa clé de signature, la même sur les deux versions de Fedora : `e06f8ecdd651ff2e` pour *free*, `6a2af96194843c65` pour *nonfree*. `rpm -qa --qf '%{vendor}|%{name}|%{RSAHEADER:pgpsig}\n'` les distingue sans root, en moins d'une seconde.
- La signature reste dans la base RPM, même pour un paquet installé depuis un fichier, sans que `dnf` connaisse le dépôt. Le `from_repo` de `dnf` vaut alors `@commandline` : il ne suffit pas.
- *free-tainted* (`libdvdcss`) a la clé de *free* : un tel paquet laisse aussi le dépôt entier.
- `rpm -qa` réussit sans rien dire si sa base est absente : une liste vide n'est pas une réponse.
- `dnf config-manager setopt` écrit dans `/etc/dnf/repos.override.d/99-config_manager.repo`, lisible sans root ; `unsetopt` n'y retire que l'option nommée, et réussit même si elle n'y est pas.

Vérifié le même jour en conteneur, sur Fedora 44 et sur Fedora 45, avec les commandes du catalogue (`tests/containers/leftovers.sh`, cas `codecs_new`, `codecs_rpmfusion` et `codecs_mesa`) :

- **Machine neuve** : *free* est limité à FFmpeg, et un second passage n'y change rien, même avec des paquets de *nonfree*.
- **Autre paquet de *free*** (`compat-ffmpeg4`), installé depuis un fichier, avant ou après la pose du filtre : le filtre cachait sa mise à jour, `multimedia-codecs` redevient « à faire », et ses commandes laissent ou rendent le dépôt entier. La mise à jour est alors visible, et `dnf upgrade --assumeno` la propose ; elle n'a pas été installée.
- **Codecs refusés alors que le filtre est déjà posé** : le plan ne dit plus que le dépôt reste entier, mais qu'un filtre peut encore bloquer les mises à jour (cas `codecs_new`).
- **Mesa « freeworld »** : le dépôt reste entier. Une fois Mesa remplacé par celui de Terra, `multimedia-codecs` reste « déjà faite ».

Simulé seulement, avec `dnf --assumeno` : avec le dépôt entier, le groupe `multimedia` ajoute des paquets de *free*, comme `gstreamer1-plugins-bad-freeworld`, `gstreamer1-plugins-ugly` et `libheif-freeworld`.

## Terra ne remplace pas RPM Fusion *free*

Mesuré le 24 décembre 2026 avec `dnf repoquery` : paquets de RPM Fusion *free* présents sous le même nom dans Terra, sans `-devel`, `-debug` ni `-doc`.

| Dépôts de Terra | Fedora 44 | Fedora 45 |
|---|---|---|
| Principal, *extras*, *mesa*, *nvidia* | 4 sur 280 (1 %) | 4 sur 269 (1 %) |
| Avec *multimedia*, qualifié d'instable | 17 sur 280 (6 %) | 12 sur 269 (4 %) |

## Listes des cartes graphiques

`crates/engine/src/detections/gpu_ids.rs` contient les identifiants PCI, tirés le 24/12/2026 de :

| Liste | Source | Version |
|---|---|---|
| NVIDIA : série actuelle, 580, plus anciennes (470 à 71.86) | [Appendix A du README du pilote](https://download.nvidia.com/XFree86/Linux-x86_64/620.85.02/README/supportedchips.html) | 620.85.02, celle de Terra |
| Intel : pilote vidéo | [Code du pilote](https://github.com/intel/media-driver/archive/refs/tags/intel-media-26.3.5.tar.gz), appels `RegisterDevice` | 26.3.5, celle des mises à jour de Fedora 44 et 45 |
| Intel : OpenCL | [Code du moteur OpenCL](https://github.com/intel/compute-runtime/blob/26.40.40196.17/shared/source/dll/devices/devices_base.inl), table `DEVICE` | 26.40.40196.17, celle des mises à jour de Fedora 44 |

- La [documentation d'Intel](https://github.com/intel/media-driver/blob/intel-media-26.3.5/README.md#supported-platforms) nomme les plateformes, de Broadwell à Crescent Island, mais pas leurs identifiants : ils viennent du code de la même version. Le code livré par Fedora 45, sans les parties non libres, a les mêmes.
- OpenCL : Fedora 45 livre la version 26.44.40734.11, dont la liste a deux cartes de plus (`6751`, `B0A1`). La plus ancienne des deux versions est retenue, valable partout. Constaté le 24/12/2026 : la bibliothèque `libigdrcl.so` des deux paquets contient toutes les cartes de sa liste.
- Une carte Intel absente d'une liste n'est pas prise en charge par ce pilote : la réponse est non. Une carte NVIDIA absente peut être plus récente que la liste : la réponse est indéterminée.
- Certaines lignes de NVIDIA précisent le fabricant du PC (`1FF0 1028 1612`). Seul le premier nombre compte : aucune puce n'est dans deux séries, et le script s'arrête si cela change.

Pour les régénérer, à chaque nouvelle version livrée par Terra ou Fedora (remplacer les trois numéros), dans un dossier vide :

```bash
curl -fLO https://download.nvidia.com/XFree86/Linux-x86_64/620.85.02/README/supportedchips.html
curl -fL https://github.com/intel/media-driver/archive/refs/tags/intel-media-26.3.5.tar.gz | tar xz
curl -fL https://github.com/intel/compute-runtime/archive/refs/tags/26.40.40196.17.tar.gz | tar xz
CHEMIN_DU_DÉPÔT/tools/generate-gpu-ids.py supportedchips.html media-driver-intel-media-26.3.5 compute-runtime-26.40.40196.17
```

Puis mettre à jour le tableau ci-dessus. Si les séries de NVIDIA changent, le script s'arrête : le catalogue doit alors changer aussi.

## Polices Microsoft

Vérifié le 25 décembre 2026 en conteneur, sur Fedora 44 (RPM 6.0.2) et 45 (RPM 6.1.0), en lançant à la main les commandes du catalogue :

- `ms-core-fonts` 2.2-2, `ms-core-tahoma-fonts` 1.0-2 et cinq paquets `cleartype-*-fonts` 1.0-2, de Terra, donnent les polices de l'ancien paquet, sauf Cambria. `ms-core-fonts` seul n'a ni Tahoma ni les polices ClearType.
- **Cambria :** `cleartype-cambria-fonts` n'a que le gras et les italiques, et `fc-match Cambria` répond « Bold » : un texte normal s'affiche en gras. L'ancien paquet a le même défaut, car son script n'extrait pas `CAMBRIA.TTC`. `google-crosextra-caladea-fonts`, de Fedora, la remplace dans les quatre styles grâce aux alias de fontconfig, mais seulement si la Cambria incomplète est absente.
- **Cache :** `ms-core-fonts` lance `fc-cache` au milieu de la transaction. Les polices installées dans la même seconde restent alors inconnues de fontconfig, bien que les paquets soient là. `fc-cache -f` à la fin le corrige.
- **Segoe UI :** la licence de Segoe UI Variable, téléchargeable chez Microsoft, la réserve aux programmes pour les plateformes de Microsoft. Selawik 1.01, de Microsoft et libre (OFL 1.1), a la même largeur pour 125 des 126 caractères d'une phrase d'essai. Elle n'a pas d'italique et aucun paquet ; fontconfig ne la connaît pas comme remplaçante, d'où l'alias écrit par Pixodrome. Il vaut aussi pour les sites qui demandent Segoe UI.
- **Aptos :** Microsoft propose la version 4.40 au téléchargement, 28 fichiers. Sa licence permet de l'installer sur ses appareils, pas de la redistribuer. Aptos Display, pour les titres, déclare aussi la famille « Aptos » avec la même graisse, et `fc-match Aptos` la choisit. Une règle fontconfig, lue pendant `fc-cache`, la limite à sa propre famille : normal, gras et italique sont alors les bons, aussi dans un PDF de LibreOffice 26.8 (Fedora 45). Les polices par défaut du système ne changent pas.
- **Wingdings :** `wine-wingdings-fonts-system` n'a que 48 symboles environ. Avec elle, LibreOffice 26.8 n'utilise plus OpenSymbol, et 8 des 22 symboles essayés disparaissent, dont ☺, ☎, ✘ et ⇨ (Fedora 45).

L'ancien paquet de SourceForge, `msttcore-fonts-installer-2.6-1`, date de 2013 et ne contient aucune empreinte : RPM 6 le refuse, « does not verify: no digest ». Déjà installé, il compte toujours comme « déjà faite » (simulé par une inscription dans la base RPM).

## À tester

- Activation des extensions GNOME par `pixodrome-gnome-extension`, dans une vraie session.
- Contrôle des transactions avec de vrais noyaux, sur une vraie machine.
- `dnf config-manager setopt` pour `max_parallel_downloads` et `countme`, dont dépend `check` : documenté dans `/etc/dnf/dnf.conf` (page de manuel de DNF 5.4.10), jamais exécuté.

## Sources

- https://github.com/rpm-software-management/dnf5/blob/5.4.10.0/doc/libdnf5_plugins/actions.8.rst
- https://docs.terrapkg.com/usage/installing
- https://rpmfusion.org/Howto/Multimedia et https://rpmfusion.org/Howto/NVIDIA
- https://download.nvidia.com/XFree86/Linux-x86_64/620.85.02/README/supportedchips.html
- https://github.com/intel/media-driver/blob/intel-media-26.3.5/README.md
- https://github.com/intel/compute-runtime/blob/26.40.40196.17/README.md
- https://copr.fedorainfracloud.org/coprs/ilyaz/LACT/
