# Fedora : DNF, dépôts, codecs, Flathub, extensions, polices

Ce que les outils et les dépôts de Fedora font vraiment, avec les pièges rencontrés. À lire avant d'ajouter ou de changer une modification du catalogue qui installe, retire ou active quelque chose, ou un reste.

Ailleurs :

- pilotes NVIDIA et listes de cartes graphiques, Intel comprises : [`nvidia.md`](nvidia.md) ;
- noyaux, `grubby`, noyaux gardés par DNF : [`noyaux.md`](noyaux.md) ; clés : [`secure-boot.md`](secure-boot.md) ;
- mises à jour hors ligne : [`mises-a-jour.md`](mises-a-jour.md) ;
- écrire une entrée du catalogue, étape par étape : [`docs/architecture.md`](../docs/architecture.md#une-modification-ou-un-reste) ; lancer un essai en conteneur : [`tests/containers/README.md`](../tests/containers/README.md) ;
- ce qui n'est pas essayé : [`reste-a-verifier.md`](reste-a-verifier.md).

« Constaté » : observé sur une vraie Fedora 45, en conteneur, ou par simulation de DNF. « Vérifié » : les commandes du catalogue ont été exécutées, là où c'est dit. « Cas … » : `tests/containers/leftovers.sh`, sur Fedora 44 et 45. Sans autre mention : DNF 5.4.10, décembre 2026.

## Quel dépôt livre quoi ?

- **Terra** : priorité 80 pour son dépôt NVIDIA, contre 99 pour RPM Fusion. Pourquoi lui : [ADR 0004](../docs/adr/0004-terra-plutot-que-rpm-fusion.md).
- **Mesa de Terra** : `dnf install` garde celui de Fedora ; il faut `--from-repo=terra-mesa --allowerasing`, qui retire aussi les paquets `-freeworld`. Si les quatre paquets de Fedora sont déjà là, en 64 et 32 bits (Steam les demande), cette commande ne fait rien et réussit : il faut ensuite `dnf upgrade --from-repo=terra-mesa`, car Terra a une « epoch » plus haute (constaté le 30/12/2026, Fedora 44 et 45). Les deux ne cohabitent pas : `dnf install mesa-va-drivers-freeworld` remet celui de Fedora.
- **`unrar` de Terra** (7.3.3, dépôt `terra-extras`) : celui de Fedora (0.3.3) n'est qu'un lien vers `unrar-free`, qui ouvre les archives RAR simples, compactes ou en plusieurs parties, mais pas celles avec mot de passe. `terra-extras` a la priorité 150 : DNF préfère le paquet de Fedora (99), et ignore même les versions plus récentes de Terra, que GNOME Software propose pourtant (vu en machine virtuelle, Fedora 44). Pixodrome met donc ce dépôt, limité à `unrar`, à 99. Si le paquet de Fedora est déjà là, `dnf install --from-repo` ne fait rien et réussit : il faut ensuite `dnf upgrade --from-repo` ; `unrar-free` reste, sans gêner. Vérifié le 30/12/2026 en conteneur, Fedora 44 et 45 (cas `archive_formats` ; ouverture des archives essayée à la main).
- **FFmpeg de RPM Fusion** : `ffmpeg`, `ffmpeg-libs`, `libavdevice`, `x264-libs`, `x265-libs` et `vvenc-libs` suffisent.
- **Déjà dans Fedora** : `libva-nvidia-driver`, `libva-intel-media-driver`, `gstreamer1-plugin-libav`.
- **LACT** : COPR `ilyaz/LACT`, puis activer `lactd`.
- `p7zip` est remplacé par `7zip` ; `mozilla-fira*` ne correspond à aucun paquet.

**Terra ne remplace pas RPM Fusion *free*.** Paquets de *free* présents sous le même nom dans Terra, sans `-devel`, `-debug` ni `-doc` (`dnf repoquery`, 24/12/2026) :

| Dépôts de Terra | Fedora 44 | Fedora 45 |
|---|---|---|
| Principal, *extras*, *mesa*, *nvidia* | 4 sur 280 (1 %) | 4 sur 269 (1 %) |
| Avec *multimedia*, qualifié d'instable | 17 sur 280 (6 %) | 12 sur 269 (4 %) |

## Comment vérifier un état sans root ?

- **Préférer `rpm` à `dnf`** : `dnf`, même pour lire, écrit un journal dans `~/.local/state`. Exception : `dnf -q repo list --enabled`, seul à donner l'état réel des dépôts, répond en moins d'une seconde, sans réseau.
- `rpm -q --qf '%{vendor}'` distingue le Mesa de Terra (`Terra`) de celui de Fedora (`Fedora Project`).
- `rpm -qa` réussit sans rien dire si sa base est absente : une liste vide n'est pas une réponse.
- `dnf check-upgrade` rend 100 si des mises à jour existent, 0 sinon et 1 en cas d'erreur.
- `modinfo -k NOYAU -F signer MODULE` répond sans root.
- Lisibles : `/boot`, `mokutil --db`, `mokutil --sb-state`. Btrfs se lit dans `/proc/self/mounts`.
- **Illisibles** : `/boot/loader/entries`, `/etc/pki/akmods/certs`, les clés de `sbctl`. Pixodrome laisse donc des témoins publics dans `/var/lib/pixodrome` : voir la [liste des fichiers](../docs/architecture.md#fichiers-écrits-sur-lordinateur).

## Quelles commandes DNF surprennent ?

- `dnf groupupdate` et `dnf config-manager --enable` n'existent plus.
- `dnf config-manager setopt` échoue (code 1) si un seul des dépôts nommés est absent. Il écrit les options d'un dépôt dans `/etc/dnf/repos.override.d/99-config_manager.repo`, lisible sans root ; `unsetopt` n'y retire que l'option nommée, et réussit même si elle n'y est pas. Les options générales, comme `max_parallel_downloads` et `countme`, vont dans `/etc/dnf/dnf.conf` (essayé en machine virtuelle, 27/12/2026).
- `dnf repoquery` n'a pas l'option `--showduplicates` : il montre déjà toutes les versions. `dnf list --showduplicates` existe (dnf5, Fedora 45, 28/12/2026).
- Sur Fedora 45, les fichiers `.repo` de Fedora sont dans `/usr/share/dnf5/repos.d`, plus dans `/etc/yum.repos.d` (28/12/2026).
- `dnf versionlock delete` n'accepte que des noms exacts : voir [`nvidia.md`](nvidia.md#comment-le-pilote-signé-est-il-installé-et-mis-à-jour-).

### Retirer un paquet sans en emporter d'autre

Constaté le 24/12/2026, conteneurs Fedora 44 et 45 :

- **`dnf remove` ne refuse pas** un retrait qui en entraîne d'autres : il retire aussi les paquets qui exigent celui qu'on nomme, puis ceux dont plus rien n'a besoin. `--no-autoremove` n'évite que les seconds, et aucune option n'a été trouvée pour refuser les premiers. Exemple : `dnf remove kernel-cachyos-headers` retirerait 188 paquets, car il fournit `kernel-headers`, requis par `glibc-devel`.
- **`rpm -e` échoue** si un paquet installé exige celui qu'on nomme, sans rien changer, et ne retire jamais rien d'autre. D'où son emploi dans le catalogue. Il lui faut `--allmatches` quand le paquet est là en 64 et 32 bits.
- Conséquences de `rpm -e` : le retrait n'est pas dans `dnf history`, le contrôle des transactions ne le voit pas, et les bibliothèques devenues inutiles restent, jusqu'à un `dnf autoremove`.
- `dnf swap` échoue de lui-même si un paquet exige celui qu'on remplace, mais retire aussi ce dont plus rien n'a besoin, sauf avec `--setopt=clean_requirements_on_remove=0`.
- **Garder un paquet venu comme dépendance** : `dnf mark user PAQUET`. `dnf install PAQUET` ne suffit pas s'il est déjà là : il part quand même avec celui qui l'avait demandé (essayé le 28/12/2026 en conteneur, Fedora 44 et 45, avec `libdnf5-plugin-actions`).

## Comment les restes sont-ils remplacés ?

Vérifié avec les commandes du catalogue le 24/12/2026, sans autre retrait que ceux nommés, `dnf check` sans remarque :

| Reste | Remplacement | Cas | Pièges |
|---|---|---|---|
| `lact-libadwaita` | `lact`, et `lactd` activé | `lact` ; en machine virtuelle, essai F, 27/12/2026 : service actif, aussi après un redémarrage | `dnf install lact` échoue tant qu'il est là. Sur un PC Fedora 45, 0.5.7 vers 0.10.2 a converti l'ancienne configuration |
| Mesa « freeworld », quatre paquets | Mesa de Terra, 64 et 32 bits | `mesa_freeworld` | |
| `kernel-cachyos-headers` | `kernel-headers` de Fedora, par `dnf swap` | `kernel_headers`, avec un faux paquet : aucun dépôt ne le fournit plus. Le vrai a été remplacé sur un PC Fedora 45 | Le même paquet, fait pour la version de Fedora en place, n'est pas un reste |
| `intel-media-driver`, `libva-intel-driver` | retirés l'un après l'autre | `intel_drivers` | Le premier cohabite avec `libva-intel-media-driver` : l'un est dans `dri-nonfree`, l'autre dans `dri`. Avec une carte Haswell, le plan les laisse |

Si un autre paquet exige l'un d'eux, les commandes échouent et rien ne change. Pilote NVIDIA de RPM Fusion : [`nvidia.md`](nvidia.md#comment--performance--remplace-t-il-un-autre-pilote-).

## Comment savoir si un paquet vient de RPM Fusion ?

Constaté le 24/12/2026 sur de vrais paquets, en conteneur, Fedora 44 (rpm 6.0.2) et 45 (6.1.0). C'est la base de `multimedia-codecs` et du reste `rpmfusion-free-packages` :

- *free* et *nonfree* ont le même vendeur, `RPM Fusion`, mais chacun sa clé, la même sur les deux Fedora : `e06f8ecdd651ff2e` pour *free*, `6a2af96194843c65` pour *nonfree*. `rpm -qa --qf '%{vendor}|%{name}|%{RSAHEADER:pgpsig}\n'` les distingue sans root.
- La signature reste dans la base RPM, même pour un paquet installé depuis un fichier. Le `from_repo` de `dnf` vaut alors `@commandline` : il ne suffit pas.
- *free-tainted* (`libdvdcss`) a la clé de *free*.

**Quand le dépôt *free* est-il limité à FFmpeg ?** Tant qu'aucun autre paquet n'en vient : le filtre cacherait ses mises à jour. Vérifié le même jour (cas `codecs_new`, `codecs_rpmfusion`, `codecs_mesa`) :

- machine neuve : *free* limité à FFmpeg, et un second passage n'y change rien, même avec des paquets de *nonfree* ;
- autre paquet de *free*, avant ou après la pose du filtre : `multimedia-codecs` redevient « à faire », et ses commandes rendent le dépôt entier. La mise à jour cachée est alors proposée ;
- codecs refusés alors que le filtre est posé : le plan dit qu'il peut bloquer des mises à jour ;
- Mesa « freeworld » : le dépôt reste entier, et `multimedia-codecs` reste « déjà faite » une fois Mesa remplacé.

Simulé : avec le dépôt entier, le groupe `multimedia` ajoute des paquets de *free*, comme `gstreamer1-plugins-bad-freeworld`, `gstreamer1-plugins-ugly` et `libheif-freeworld`.

## Que font Flathub et les dépôts tiers de Fedora ?

Constaté le 25/12/2026 en conteneur, `fedora-third-party` 0.10 (Fedora 44) et 0.11 (45), Flatpak 1.18.6 :

- `fedora-third-party enable` active Flathub, Google Chrome, les dépôts RPM Fusion NVIDIA et Steam et, sur Fedora 44 seulement, PyCharm.
- `fedora-third-party disable` laisse Flathub présent mais désactivé, avec un filtre. `flatpak remotes` ne le montre alors pas sans `--show-disabled`. `flatpak remote-add --if-not-exists` retire le filtre, mais n'active pas le dépôt : il faut aussi `flatpak remote-modify --enable`.

Vérifié (cas `flathub`) : Flathub est ajouté s'il est absent ou désactivé ; les dépôts RPM Fusion NVIDIA et Steam sont coupés, et la modification redevient « à faire » si l'un d'eux est réactivé ; Google Chrome et PyCharm gardent leur état.

## Comment bloquer ou rejouer une transaction ?

Pixodrome refuse tout retrait non déclaré ([ADR 0007](../docs/adr/0007-transactions-controlees-sans-confirmation.md)). Le greffon `actions` de libdnf5 donne chaque transaction à `pixodrome-transaction-check` (`crates/application/src/check.rs`, règle dans `packaging/pixodrome.actions`), qui la note et accepte ou refuse. L'assistant vérifie avant chaque modification que ce contrôle bloque vraiment, puis compare l'historique de DNF avec ces notes.

Vérifié le 25/12/2026, greffon 5.4.10.0-1, RPM 6.0.2 et 6.1.0 : `tests/containers/dnf-actions.sh` avec de petits paquets fabriqués, et `tests/containers/apply.sh` avec le RPM et le vrai assistant : retrait imprévu bloqué sans rien changer, y compris dans un script qui cache l'erreur ; retraits déclarés acceptés ; `dnf` hors de Pixodrome non bloqué ; rien n'est appliqué si le contrôle ne peut pas marcher. Avec de vrais noyaux : `leftovers.sh` et les machines virtuelles.

Ce que fait le greffon :

- **Lire** : une action `goal_resolved` en `mode=json` demande `trans_packages` et reçoit tous les paquets avec leur action : `I` installé, `U` mis à jour, `D` rétrogradé, `R` réinstallé, `E` retiré, `O` ancien paquet remplacé, `C` raison changée.
- **Bloquer** : avec `raise_error=1`, l'opération `error` arrête DNF (code 1) avant tout téléchargement.
- **Garder les dépendances inutiles** : une action `pre_base_setup` qui écrit `conf.clean_requirements_on_remove=0` l'emporte sur la configuration du système, pas sur `--setopt`. Rien n'est écrit dans `/etc/dnf`.
- **`O` désigne deux choses** : l'ancienne version si un paquet du même nom arrive, sinon un paquet rendu obsolète par un autre.
- **Ancien noyau** : DNF le retire avec `E`, comme un retrait demandé. Il se reconnaît au même nom qui arrive en `I`, avec au moins `installonly_limit` versions restantes. Le contrôle n'y compte jamais le plus récent des noyaux installés, ni celui en cours, ni celui par défaut (`grubby --default-kernel`). Un module compilé pour lui (`kernel-uname-r = VERSION`) part avec lui, aussi en `E`.
- **En-têtes sans leur noyau** : leur retrait est accepté sans être déclaré, sauf ceux du noyau en cours ou par défaut. Voir [« Pour quel noyau le pilote est-il compilé ? »](nvidia.md#pour-quel-noyau-le-pilote-est-il-compilé-).
- **Scripts** : la commande du greffon hérite des variables d'environnement de `dnf`. Une variable posée par Pixodrome suffit donc à reconnaître ses appels, scriptlets RPM compris. `env -i` et un service systemd la perdent. Le scriptlet d'`akmod-nvidia` lance `akmods` en arrière-plan : lui en hérite.

Pièges :

- **Tout passe, sans erreur**, si le greffon ou les greffons sont désactivés, si le fichier `.actions` ou `raise_error=1` manque, si la ligne contient une variable `${…}` inconnue, ou avec `--no-plugins`, `--disable-plugin`, `--setopt=pluginconfpath=` et `LIBDNF_PLUGINS_CONFIG_DIR`.
- **Tout passe aussi** si un fichier `.actions` lu avant le nôtre, dans l'ordre alphabétique, contient la même commande sans `raise_error=1` : le greffon saute la nôtre comme un doublon (constaté sur Fedora 44, 25/12/2026). La vérification faite avant chaque modification le détecte.
- `dnf --version` liste aussi un greffon désactivé, en version `0.0.0`.
- Si le fichier `actions.so` manque, ou si un seul fichier `.actions` est mal écrit, **plus aucun `dnf` ne fonctionne**.
- Programme de contrôle absent, non exécutable, en échec, tué ou incohérent : la transaction est bloquée. S'il ne finissait jamais, DNF attendrait sans limite : le nôtre s'arrête après 30 s.
- Pour savoir si le contrôle bloque vraiment : `dnf remove --assumeno` d'un paquet non prévu, sans réseau. Son code est 1 dans tous les cas : c'est le message du contrôle qui fait foi.
- Un `dnf` lancé avec ces options ne laisse aucune note, mais reste dans `dnf history` : `dnf history info --json ID` donne les mêmes paquets et actions. `user_id` est l'identifiant de connexion (`/proc/self/loginuid`), ou 0 pour un service.
- L'action est appelée même s'il n'y a rien à faire ou si la transaction est impossible : l'avoir lue ne prouve pas qu'elle a eu lieu.

**Déclarer un retrait** (`removes`) : d'après ce que `leftovers.sh` affiche, jamais de mémoire. Sa fonction `as_pixodrome` donne les commandes au même programme de contrôle. Quelques paquets rendus obsolètes par ceux du catalogue (`scxctl`, `bore-sysctl`, `uksmd`, très anciens Mesa) ne sont **pas** déclarés, exprès : l'utilisateur doit décider. La modification échoue alors sans rien changer, et le bilan les nomme (déduit des métadonnées).

**Rejouer.** `--store=DOSSIER` (`install`, `remove`, `do`) télécharge les paquets et écrit la transaction dans `transaction.json`, sans rien installer. S'il n'y a rien à faire, le dossier n'est pas créé. `dnf replay` l'exécute, mais avertit : « skipped OpenPGP checks for 1 package ». D'où le choix du greffon.

## Pourquoi la clé d'un dépôt est-elle parfois refusée ?

« Failed to import public key […] can't create keyring lock on /usr/lib/sysimage/rpm/.keyring.lock (Resource temporarily unavailable) » : vu le 25/12/2026, essai A, Fedora 45.

- RPM n'attend pas ce verrou, contrairement à celui des transactions : DNF échoue avant de rien changer.
- `dnf5daemon-server`, qu'utilise GNOME Logiciels, ouvrait une session 1 ms avant. Il relit les paquets et les clés après chaque changement, donc aussi après chaque étape de Pixodrome.
- L'assistant relance donc une étape qui échoue avec ce message, au plus trois fois, après 2, 5 et 10 secondes. Testé sur machine simulée seulement.

## Comment activer une extension GNOME ?

GNOME Shell ne cherche les extensions du système qu'à son démarrage (`extensionSystem.js`, branches `gnome-50` et `gnome-51`). Constaté le 25/12/2026, Fedora 44 (GNOME Shell 50.6) et 45 (51.2), extension installée pendant la session :

| Étape | Résultat |
|---|---|
| Juste après l'installation | GNOME Shell ne connaît pas l'extension |
| Méthode D-Bus `EnableExtension`, celle de `gnome-extensions enable` | Répond `false`, et le réglage ne change pas |
| Ajout direct au réglage `enabled-extensions` de `org.gnome.shell` | Accepté, sans effet dans cette session |
| Session suivante | Extension active |

D'où `system/pixodrome-gnome-extension UUID`, sans root, qui écrit le réglage lui-même. Il garde les autres extensions et leur ordre, et retire celle-ci de `disabled-extensions`.

- `gsettings get` écrit une liste vide `@as []`, et met entre guillemets doubles un texte qui contient une apostrophe. `gsettings set` accepte `[]`.
- Sans bus de session, `gsettings set` avertit, n'écrit rien et **réussit** : seule la vérification qui suit le montre.
- `disable-user-extensions` à `true` rend toutes les extensions inactives sans changer les listes. Pixodrome complète la liste, laisse ce réglage et le dit (décision du mainteneur, 25/12/2026). Remis à `false`, l'extension est active à la session suivante.

Vérifié avec le RPM et `pkexec` : `tests/containers/gnome-extensions.sh`, GNOME Shell sans écran, 25/12/2026 ; puis dans de vraies sessions en machine virtuelle, essais A et C, 27/12/2026. GSConnect, AppIndicator et Caffeine sont actives à la session suivante.

## Polices Microsoft : quel paquet donne quoi ?

Vérifié le 25/12/2026 en conteneur, Fedora 44 et 45, en lançant à la main les commandes du catalogue :

- **De Terra** : `ms-core-fonts` 2.2-2, `ms-core-tahoma-fonts` 1.0-2 et cinq paquets `cleartype-*-fonts` 1.0-2 donnent les polices de l'ancien paquet, sauf Cambria. `ms-core-fonts` seul n'a ni Tahoma ni les polices ClearType.
- **Cambria** : `cleartype-cambria-fonts` n'a que le gras et les italiques, donc un texte normal s'affiche en gras. L'ancien paquet a le même défaut : son script n'extrait pas `CAMBRIA.TTC`. `google-crosextra-caladea-fonts`, de Fedora, la remplace dans les quatre styles grâce aux alias de fontconfig, mais seulement si la Cambria incomplète est absente.
- **Cache** : `ms-core-fonts` lance `fc-cache` au milieu de la transaction. Les polices installées dans la même seconde restent alors inconnues de fontconfig. `fc-cache -f` à la fin le corrige.
- **Segoe UI** : la licence de Segoe UI Variable la réserve aux programmes pour les plateformes de Microsoft. Selawik 1.01, de Microsoft et libre (OFL 1.1), a la même largeur pour 125 des 126 caractères d'une phrase d'essai. Elle n'a ni italique ni paquet ; fontconfig ne la connaît pas comme remplaçante, d'où l'alias écrit par Pixodrome. Il vaut aussi pour les sites qui demandent Segoe UI.
- **Aptos** : Microsoft propose la version 4.40 au téléchargement, 28 fichiers. Sa licence permet de l'installer sur ses appareils, pas de la redistribuer. Aptos Display déclare aussi la famille « Aptos » avec la même graisse, et `fc-match Aptos` la choisit. Une règle fontconfig, lue pendant `fc-cache`, la limite à sa propre famille : normal, gras et italique sont alors les bons, aussi dans un PDF de LibreOffice 26.8.
- **Wingdings** : `wine-wingdings-fonts-system` n'a que 48 symboles environ. Avec elle, LibreOffice 26.8 n'utilise plus OpenSymbol, et 8 des 22 symboles essayés disparaissent, dont ☺, ☎, ✘ et ⇨. Elle n'est donc pas installée.
- **L'ancien paquet de SourceForge**, `msttcore-fonts-installer-2.6-1`, date de 2013 et ne contient aucune empreinte : RPM 6 le refuse, « does not verify: no digest ». Déjà installé, il compte comme « déjà faite » (simulé).

## GOverlay sur GNOME : pourquoi pas de thème Qt ?

Constaté par le mainteneur en machine virtuelle le 25/12/2026 (ticket #46), GOverlay 1.7.5 (Fedora 44) et 1.8.0 (45) : installer `plasma-breeze-qt6` et `qt6ct` ne change rien à l'écran. Avec `--style breeze`, deux flèches invisibles réapparaissent sur Fedora 44, mais les onglets y deviennent presque illisibles. Le catalogue n'installe donc pas de thème Qt pour lui.

## Sources

- https://github.com/rpm-software-management/dnf5/blob/5.4.10.0/doc/libdnf5_plugins/actions.8.rst
- https://docs.terrapkg.com/usage/installing
- https://rpmfusion.org/Howto/Multimedia
- https://copr.fedorainfracloud.org/coprs/ilyaz/LACT/
