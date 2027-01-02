# Mise à jour préalable, module compilé d'avance, redémarrage et reprise

Comment cela marche aujourd'hui, et pourquoi. À lire avant de toucher à ce qui se passe entre le plan et l'application (mises à jour DNF, Flatpak, module NVIDIA de Terra, redémarrage), ou au retour dans la session (résultat, rappel, `apply --resume`). Pour une panne : « Diagnostiquer ».

Ailleurs :

- événements, codes et fonctions à appeler depuis une interface : `docs/evenements-json.md` ;
- décisions : ADR 0002, 0006, 0007 et 0010 ; spec d'origine : [ticket nº 89](https://github.com/Chevek/pixodrome/issues/89) ;
- mesures, options écartées, ce que voient GNOME Software et Discover : `recherche-mises-a-jour.md` ;
- ouverture automatique de Pixodrome après le redémarrage, pas encore écrite : `recherche-relance-apres-redemarrage.md` ;
- pilotes NVIDIA et noyau par défaut : `nvidia.md` et `noyaux.md`.

Preuves : **[conteneur]**, essayé dans des conteneurs Fedora 44 et 45 ; **[VM X]**, essai X de `essai-machine-virtuelle.md`, daté dans `resultats-machine-virtuelle.md` ; **[code]**, lu et pas exécuté. Dates : 27 et 28/12/2026, dnf5 5.4.10.0.

## Le trajet

1. `apply` a quelque chose à faire. Il regarde si une mise à jour est déjà programmée, puis cherche celles qui attendent, sans root.
2. S'il y en a, et si une demande de clé attend encore, il demande d'abord si l'utilisateur a toujours le code MOK. Puis il montre la taille et demande l'accord. Les Flatpak de l'utilisateur sont mis à jour dans sa session.
3. Un seul mot de passe : l'assistant met à jour les Flatpak du système, compile le module NVIDIA si besoin, puis fait préparer la transaction par DNF. **Rien n'est encore programmé.**
4. L'utilisateur voit les retraits et accepte de redémarrer. L'assistant **arme** la mise à jour, puis se termine.
5. Le parcours retient les choix, l'interface le dit, puis demande le redémarrage au bureau, ou à systemd sans GNOME ni KDE ouvert.
6. Au démarrage, systemd fait installer la transaction par DNF, avant l'écran de connexion, puis redémarre une seconde fois, même après un échec.
7. Un nouveau terminal rappelle `pixodrome-cli apply --resume`, qui dit si la mise à jour a réussi, refait l'analyse, puis applique.

Tout ce qui s'arrête avant l'armement laisse un démarrage ordinaire. C'est la règle qui explique l'ordre des étapes.

Exception : si le noyau en cours n'a pas le module du pilote NVIDIA installé, seule la réparation du pilote est permise, et elle passe **avant** les mises à jour, qui pourraient amener un autre noyau sans module (`crates/application/src/flow/preliminaries.rs`). De même si l'utilisateur n'a plus le [code MOK](../docs/evenements-json.md#le-code-mok-avant-les-mises-à-jour) d'une demande qui attend, car seule une application en redonne un.

## Diagnostiquer

Le journal de root est le dernier fichier de `/var/log/pixodrome/`, sa copie dans `~/.local/state/pixodrome/`. Les essais en conteneur sont à lancer sur `44` ou `45`.

| Symptôme | Regarder | Code | Essai |
|---|---|---|---|
| Pas de rappel dans le terminal après le redémarrage | voir juste après | `packaging/pixodrome.sh`, `crates/cli/src/resume.rs` (`write_reminder`), `crates/application/src/saved_choices.rs` (`read`), `crates/application/src/flow/resume.rs` (`reminder_is_due`) | `tests/reminder.sh`, `crates/cli/tests/resume.rs`, `tests/containers/package.sh` |
| « Held back » : un noyau ou un pilote ne vient pas | `/var/lib/pixodrome/held-back` (la cause), `/var/log/pixodrome/nvidia-NOYAU.log` (la compilation, en root) | `system/pixodrome-module-build` (`hold_back`, `publish`), `crates/application/src/update/held.rs` | `tests/module-build.sh`, `tests/containers/nvidia-update.sh 45 current-held` |
| « it would have removed other packages to prepare the NVIDIA driver », ou erreur pendant cette préparation | journal de root | `crates/application/src/update/module.rs` (`headers`), `system/pixodrome-module-build` (`prepare`) | `tests/containers/nvidia-update.sh 45 current-fedora` |
| « DNF ended with the error », « they are not ready » | journal de root, après `preparing` ou `preparing-module` | `crates/application/src/update/module.rs` (`PREPARE_WITH_MODULE`), `system/pixodrome-module-build` (`exclusion`, `arguments`) | `tests/containers/nvidia-update.sh 45 current-held` |
| « system updates are waiting » sans fin | `/usr/libexec/pixodrome/pixodrome-check-updates; echo $?` : 0 rien, 100 oui, 101 seulement des paquets en attente. Il affiche les dépôts sans réponse | `system/pixodrome-check-updates`, `crates/application/src/updates.rs` | `tests/check-updates.sh` |
| « could not find out whether system updates are waiting » | la même commande | les mêmes, `crates/cli/src/search.rs` | `tests/check-updates.sh` |
| « Not enough space » | `/usr/libexec/pixodrome/pixodrome-update-needs` : `place BESOIN LIBRE DISQUE DOSSIER` | `system/pixodrome-update-needs` | `tests/update-needs.sh` |
| « the next restart would not install them » (`not-armed`) | `readlink /system-update` : un autre outil est passé devant | `crates/application/src/update/helper.rs` (`arm`), `update/scheduled.rs` | `tests/containers/update.sh` |
| « failed during the restart » | `sudo journalctl --unit=dnf5-offline-transaction.service`, `dnf history list` | `crates/application/src/update/last.rs` | `tests/containers/update.sh` |
| « were not installed by the restart » | `update.json` et `dnf history list` : une transaction après `last_transaction` ? | `crates/application/src/update/last.rs` | `tests/containers/update.sh` |
| Le redémarrage ne vient pas, ou ouvre le firmware | `busctl get-property org.freedesktop.login1 /org/freedesktop/login1 org.freedesktop.login1.Manager RebootToFirmwareSetup` | `crates/application/src/desktop_restart.rs` | `crates/cli/tests/restart.rs`, essai P en machine virtuelle |

**Pas de rappel** : `packaging/pixodrome.sh` cache les erreurs. Lancer `pixodrome-cli reminder` à la main. S'il affiche la ligne, le terminal est en cause ; sinon, le fichier.

- Terminal : bash ou zsh, pas fish ; shell interactif dont la sortie est un terminal ; `/etc/profile.d/pixodrome.sh` installé ; `resume.json` présent et appartenant à l'utilisateur, avec le même `XDG_STATE_HOME` que pendant `apply`.
- Fichier, `~/.local/state/pixodrome/resume.json` : son `boot_id` doit **différer** de `/proc/sys/kernel/random/boot_id`, donc l'ordinateur a redémarré ; `saved_at` date de moins de 30 jours, sinon le fichier est supprimé à la lecture ; aucun champ inconnu.
- Fichier absent : aucun redémarrage n'a été proposé, celui des paquets changés depuis le démarrage a été refusé, il ne restait rien à faire après l'application, ou tout a été appliqué depuis.

## Où est le code

Les autres questions. Vue d'ensemble : `docs/architecture.md`.

| Question | Code | Tests |
|---|---|---|
| Quand les mises à jour sont-elles exigées ? | `crates/application/src/flow/preliminaries.rs`, `crates/application/src/updates.rs` ; phrases, `crates/cli/src/search.rs` | `crates/application/tests/flow/search.rs`, `crates/cli/tests/update.rs` |
| Un pilote se compile encore, avant ces redémarrages | `crates/application/src/flow/background_build.rs`, `crates/cli/src/background_build.rs` | `crates/application/tests/flow/background_build.rs`, `crates/cli/tests/background_build.rs`, `tests/containers/nvidia-update.sh 44 current-background` |
| Ce qui est demandé avant de les installer, et ce qui suit la préparation | `crates/application/src/flow/preliminaries.rs`, `crates/application/src/flow/updates_first.rs` ; phrases, `crates/cli/src/update.rs` | `crates/application/tests/flow/updates_first.rs`, `crates/cli/tests/update.rs` |
| Taille, place, connexion, batterie | `crates/application/src/update/conditions.rs`, `system/pixodrome-update-needs`, `system/pixodrome-dnf-plan` ; phrases, `crates/cli/src/update_conditions.rs` | `crates/cli/tests/update_conditions.rs` |
| Déroulement en root, commandes DNF | `crates/application/src/update.rs`, `update/helper.rs`, `update/prepared.rs`, `update/answers.rs` | `crates/application/tests/update.rs`, `tests/containers/update.sh` |
| Étape nécessaire au démarrage, à finir avant les mises à jour | `crates/application/src/flow/unfinished.rs`, `crates/cli/src/unfinished_before_updates.rs` | `crates/application/tests/flow/unfinished.rs`, `crates/cli/tests/unfinished_before_updates.rs`, `tests/containers/update.sh` |
| Mise à jour programmée par un autre outil | `crates/application/src/update/scheduled.rs`, `crates/application/src/flow/preliminaries.rs`, `crates/cli/src/scheduled.rs` | `crates/cli/tests/update.rs` |
| Flatpak, firmwares | `crates/application/src/update/flatpaks.rs`, `crates/application/src/firmware.rs` | `crates/cli/tests/flatpaks.rs` |
| Module compilé d'avance | `system/pixodrome-module-build`, `crates/application/src/update/module.rs` | `crates/cli/tests/nvidia_module.rs`, `tests/module-build.sh` |
| Demande de redémarrage | `crates/application/src/flow/restart.rs`, `desktop_restart.rs`, `crates/cli/src/restart.rs` | `crates/application/tests/flow/restart.rs`, `crates/cli/tests/restart.rs` |

## Quand les mises à jour sont exigées

L'exigence est tenue par le parcours, seul chemin de la bibliothèque pour appliquer, et pas par l'assistant. Elle vaut avant toute application où il reste quelque chose à faire ; `plan` n'en parle pas. Il n'y a pas de « continuer quand même » (décision du mainteneur, 27/12/2026). Trois exceptions : la réparation du pilote NVIDIA ; un [code MOK perdu ou incertain](../docs/evenements-json.md#le-code-mok-avant-les-mises-à-jour), que seule une application peut redonner (31/12/2026) ; une [étape nécessaire au démarrage qui n'a pas abouti](../docs/evenements-json.md#une-étape-inachevée-avant-les-mises-à-jour), que le plan doit finir avant tout redémarrage (01/01/2027).

| Ce que trouve `apply` | Suite | Avec `--yes` |
|---|---|---|
| Mise à jour déjà programmée : la nôtre, celle de PackageKit (Discover), un changement de version de Fedora ou un outil inconnu | proposer de redémarrer pour elle ; sans accord, rien | code 10 |
| Mise à jour programmée par GNOME Software, ou un autre outil qui passe par DNF | si des mises à jour sont exigées, la nôtre la remplace. Si l'application continuerait sans (lignes suivantes), comme la ligne précédente | code 10 |
| Rien à installer | l'application continue. Si un paquet comme le noyau, glibc ou systemd a changé depuis le démarrage, proposer d'abord de redémarrer, sans l'exiger | continue, avec l'avertissement |
| Il ne reste que des paquets en attente d'un module NVIDIA | les nommer, puis comme « rien à installer » | continue |
| Des mises à jour, mais les nôtres sont installées depuis moins de 24 heures | avertir et continuer, pour ne pas redémarrer en chaîne | continue |
| Des mises à jour | mise à jour préalable | code 10 |
| Des mises à jour, à installer ou déjà programmées, alors qu'une étape nécessaire au démarrage n'a pas abouti et qu'un redémarrage est attendu | pas de redémarrage. Si le plan relance toutes ces étapes, il passe avant ; avec une mise à jour programmée, dire de l'annuler d'abord. Sinon, nommer celles qui restent | code 10, avec l'avertissement |
| État inconnu | bloquer, donner la cause, proposer un nouvel essai. Moins de 24 heures après une réussite : continuer | code 10, ou continue dans ces 24 heures |

Si DNF n'a finalement rien à préparer, malgré l'annonce, l'application continue. Celle que GNOME Software avait armée est alors déjà retirée, sans autre message [code]. `--yes` n'accepte que l'application : il ne lance donc jamais la mise à jour.

### Si un pilote se compile encore

Après un `sudo dnf upgrade` qui apporte un noyau ou un pilote NVIDIA, `akmods` compile le module en arrière-plan. Redémarrer trop tôt peut laisser sans affichage. Le parcours regarde donc avant chacun des trois redémarrages de ce tableau : mises à jour à installer, mise à jour déjà programmée, paquets changés depuis le démarrage (décision du mainteneur, 01/01/2027). La conduite dans chaque cas : [événements](../docs/evenements-json.md#un-pilote-se-compile-avant-les-mises-à-jour).

- **Seul le module dit le résultat.** Après une compilation en échec, `akmods@NOYAU.service` affiche `Result=success` [conteneur, Fedora 44, 01/01/2027]. Pixodrome note donc, avant l'attente, le plus récent des noyaux installés sans leur module, et regarde après s'il l'a, entier (`pixodrome-driver-module check`).
- **Un échec déjà là à l'ouverture** est lu dans systemd et dans les journaux d'`akmods` (`/var/cache/akmods`), car systemd appelle souvent « réussie » une compilation en échec, et n'en garde alors rien. Seuls comptent les journaux écrits depuis le démarrage, pour cette version du pilote, et si le module de ce noyau manque encore. Un [noyau gardé](nvidia.md), que le plan explique déjà, ne compte pas.
- **Un plan fait après l'échec continue**, sans proposer de redémarrer : il contient peut-être la réparation. Si l'échec survient pendant l'attente, le plan est trop ancien : dire de relancer.
- L'attente se fait par tours de 10 secondes. Après `Ctrl+C`, la compilation continue, et ce qui la surveillait s'arrête en 10 secondes au plus [conteneur, Fedora 44, 01/01/2027].
- La réparation du pilote n'attend rien ici : ses commandes attendent elles-mêmes `akmods`. La fin d'une application et le changement de Secure Boot gardent leur propre règle, plus stricte, et leur limite de 20 minutes (`crates/application/src/background.rs`).
- **À la fin d'une application**, root ne regarde que systemd. Avant de proposer un redémarrage, la session lit donc les mêmes journaux, et ne le propose pas après un échec (décision du mainteneur, 01/01/2027). Deux exceptions : un noyau gardé, et un ordinateur où Pixodrome ne laisse démarrer par défaut qu'[un noyau qui a son module](noyaux.md#jamais-un-noyau-sans-son-module-nvidia), si le menu de démarrage suit ce choix.
- **Avant de changer Secure Boot**, même règle, dans les deux sens, car les réglages du firmware finissent aussi par un redémarrage (demande du mainteneur, 01/01/2027) : rien n'est changé, et Pixodrome dit pourquoi. Elle est revue après ce qui doit être appliqué avant d'activer Secure Boot, car ces étapes peuvent lancer une compilation, puis une dernière fois avant de donner le redémarrage. Le parcours l'applique lui-même (`crates/application/src/flow/secure_boot.rs`).
- **Limite** : sur un ordinateur dont un ancien noyau n'a jamais eu le module, une autre compilation, comme celle de la caméra d'OBS Studio, peut être dite en échec pour ce noyau. Relancer suffit [code].

## Savoir s'il y a des mises à jour, sans root

`pixodrome-check-updates` lance `dnf check-upgrade --refresh`, puis, s'il répond 100, `dnf upgrade --assumeno`. Chaque détail répond à un piège [conteneur] :

- **`check-upgrade` répond 100 sans fin** pour un paquet dont la mise à jour exige quelque chose d'impossible, comme un noyau verrouillé. Seul `upgrade` dit s'il y a vraiment à faire : code 0, ou code 1 avec « Operation aborted by the user. ».
- **Sans `--refresh`, le cache ment** : une version publiée depuis reste invisible.
- **La première recherche d'un utilisateur copie les listes de root**, quel que soit leur âge et malgré `--refresh`. D'où `--setopt=system_cachedir=/nonexistent`. Vu aussi en machine virtuelle [VM Q].
- **Un dépôt en panne est ignoré en silence**, code 0. Sans réseau, tous le sont, et le système paraît à jour. DNF ne donne leur identifiant que dans son journal (`Error loading repo "ID"`), d'où un `logdir` à part. `fedora` et `updates` bloquent (« inconnu »), les autres sont seulement nommés.
- **`--json` rend 0 même s'il y a des mises à jour**, et un `--setopt=ID.…` sur un dépôt absent rend 2.
- **Les paquets verrouillés n'apparaissent jamais** : un pilote signé par Universal Blue en retard ne bloque donc pas (ADR 0010).

La recherche a 5 minutes au plus ; au-delà, l'état est « inconnu ».

## Taille, place, connexion et batterie

`pixodrome-update-needs` calcule tout avant l'accord, sans root et sans télécharger de paquet :

- DNF n'affiche que des totaux arrondis. La somme des `downloadsize` de `dnf repoquery` est exacte : elle égale la taille des fichiers téléchargés ensuite, sur 170 paquets (Fedora 44) et 85 (Fedora 45) [conteneur].
- La place est comptée dans `/var/lib` (téléchargement), `/usr`, `/boot`, et dans `/tmp` si un module est à compiler, ou dans `/var/tmp` si `/tmp` est trop petit. S'il en manque, rien n'est téléchargé.
- **DNF ne regarde pas `/boot`**, où `kernel-install` copie le noyau et crée l'initramfs. Estimation : le plus gros noyau présent, plus un dixième. La place d'un ancien noyau retiré est comptée comme libre, car le nouveau n'arrive qu'à la toute fin (`%posttrans`) [code].
- Taille impossible à calculer : le dire et continuer.
- Connexion limitée (`Metered` de NetworkManager, « oui » ou « sans doute ») : second accord. Batterie (`OnBattery` d'UPower) : conseil de brancher le PC, sans bloquer. Sans réponse : rien.

## Préparer, accepter, armer

L'assistant est lancé avec `--update-system`, sans autre paramètre. Il refuse avant toute commande, entre autres, si une autre action de Pixodrome est en cours, si PackageKit, un outil inconnu ou un changement de version de Fedora est programmé, ou si le contrôle des transactions ne bloque pas.

| État | `/system-update` | `status` de `offline-transaction-state.toml` |
|---|---|---|
| Rien | absent | fichier absent |
| Préparée (`dnf upgrade --offline`) | absent | `download-complete` |
| Armée (`DNF_SYSTEM_UPGRADE_NO_REBOOT=1 dnf offline reboot`) | vers `/usr/lib/sysimage/libdnf5/offline` | `ready` |
| Échec au démarrage | absent | `transaction-incomplete` |

Une fois la mise à jour armée, **n'importe quel redémarrage l'installe**. Pour y renoncer : `sudo dnf offline clean`.

- **L'accord porte sur ce qui a été montré.** Avant d'armer, l'assistant compare `transaction.json` avec la liste affichée, et vérifie que l'historique de DNF n'a pas bougé. Sinon il supprime, prépare de nouveau et repose la question. `download-complete` ne prouve rien : cet état reste après une invalidation [conteneur].
- **Toute transaction en ligne, même `rpm -e`, invalide la préparation** [conteneur]. Tout ce qui s'installe en ligne, comme les en-têtes d'un noyau, doit donc venir avant.
- **`dnf offline reboot` rend 0 même si un autre outil est armé.** L'assistant relit donc le lien et l'état (`IS_ARMED`).
- **Une préparation refaite par-dessus une armée laisse le lien** : l'assistant le retire d'abord, sinon un refus n'annulerait rien.
- **`dnf offline clean` supprime le lien, même celui de PackageKit** : l'assistant le remet (`CLEAN`).
- **Retraits** : jamais `--allowerasing`. Un paquet retiré ou remplacé par un autre nom est montré et confirmé ; les anciens noyaux sont signalés, sans confirmation ; le noyau en cours et celui par défaut bloquent la préparation (ADR 0007).
- **Au démarrage, le contrôle ne fait rien** : DNF rejoue la liste déjà contrôlée, sans relire les dépôts ni les signatures, et refuse si la base RPM a changé [conteneur, code].
- La veille et l'extinction sont bloquées pendant le travail, pas pendant la question.
- `Ctrl+C`, la fermeture du terminal ou une interface tuée annulent avant l'accord. Une commande DNF commencée se termine d'abord ; une compilation s'arrête aussitôt.

## Une seule mise à jour peut être programmée

`/system-update` désigne l'outil qui agira au démarrage. Les autres s'arrêtent alors sans erreur ([convention de systemd](https://www.freedesktop.org/software/systemd/man/latest/systemd.offline-updates.html)).

| Déjà là | Comportement |
|---|---|
| PackageKit, donc Discover | elle passe d'abord. Ni remplacée ni annulée : proposer de redémarrer pour elle. Une montée de version par Discover est vue de même, comme une mise à jour ordinaire, alors que `/system-update` désigne `prepared-upgrade` et non `prepared-update` (vu le 30/12/2026, Fedora 44) |
| Changement de version de Fedora, armé | de même. DNF le garde au même endroit que nos mises à jour ; seul `target_releasever`, différent de `system_releasever`, le distingue |
| Changement de version téléchargé, pas armé | prévenir avant l'accord : notre préparation le remplace |
| GNOME Software (`dnf5daemon-server`), qui arme aussitôt | notre mise à jour préalable la remplace, sans demander de redémarrer pour elle (décision du mainteneur, ticket nº 89). Une application ne l'annule pas : si elle commencerait sans mise à jour préalable, proposer d'abord de redémarrer. `scheduled()` rend alors `Updates` ; ce que DNF a seulement téléchargé ne compte pas [code] |
| La nôtre, déjà acceptée | proposer seulement le redémarrage, sans mot de passe ni nouvelle préparation |

- Une transaction DNF ordinaire fait retirer par PackageKit son propre lien en quelques secondes [conteneur, VM Q]. L'assistant refuse donc une **application** dès qu'une mise à jour est programmée, sauf la réparation du pilote NVIDIA, dont l'interface annonce la perte avant l'accord. Il refuse aussi devant la nôtre : une application l'annulerait autant, et l'interface propose déjà le redémarrage avant de l'appeler.
- **Rien ne distingue une mise à jour de GNOME Software de la nôtre devenue impossible**, après une transaction faite à la main : la même question est posée. Le redémarrage n'installe alors rien, et retire le lien [code].
- Discover peut armer la sienne pendant notre question : la nôtre échoue avec `not-armed`, et la sienne reste [VM Q].
- La fenêtre de Discover restée ouverte annonce encore une mise à jour annulée. Il faut la rouvrir [VM Q].

## Flatpak et firmwares

Des Flatpak en attente n'exigent jamais rien à eux seuls : Flatpak annonce parfois de fausses mises à jour. Un échec est nommé, sans arrêter la suite. Un refus ultérieur ne les défait pas : ne jamais dire alors que rien n'a changé.

- Ceux de l'utilisateur sont mis à jour dans sa session, jamais en root. `flatpak list --user` crée le dossier s'il n'existe pas : regarder avant.
- `flatpak update` s'arrête à la première erreur : après un échec, chacun est repris séparément.
- Dépôt injoignable : Flatpak rend 0. Seule la ligne « Treating remote fetch error as non-fatal » le dit ; si son texte change, ces applications ne seront plus nommées [conteneur, Flatpak 1.18.6].

Les firmwares sont annoncés, avec l'outil du bureau à ouvrir, ou `fwupdmgr update` sans bureau retenu, jamais installés. De même, `sudo dnf upgrade` remplace le nom de Logiciels ou de Discover. `fwupdmgr` rend 0 et une liste vide quand il n'a encore rien téléchargé : ne jamais en déduire que tout est à jour.

## Module NVIDIA compilé d'avance

Seulement avec le pilote de Terra et une carte NVIDIA. Sans cela, `akmods` ne compilerait qu'au démarrage suivant, devant un écran noir. Tout est dans `system/pixodrome-module-build`, dont l'en-tête décrit chaque action et le format de `held-back`.

**Pour quels noyaux ?** Nouveau noyau seul : lui. Nouveau pilote : aussi chaque noyau qui reste, car un module d'une autre version ne marche pas avec le pilote. Sans nouveau pilote ni nouveau noyau Fedora : aussi le noyau Fedora le plus récent, s'il n'a pas son module, car il sert de secours. Cet essai n'est fait qu'une fois par version du pilote (`driver-not-built`), sauf si un [noyau gardé](nvidia.md#le-noyau-gardé-pendant-les-mises-à-jour) attend de lui laisser la place : chaque mise à jour le refait alors, tant qu'aucun noyau plus récent ne vient d'échouer.

**La marche**, dictée par les refus d'`akmods` et de DNF [conteneur] :

1. `dnf do --assumeno` donne ce qui viendrait. Aucune liste n'est relue ensuite, sinon un noyau plus récent arriverait sans module.
2. Les en-têtes s'installent en ligne, **comme paquet** : la recette refuse des en-têtes sans paquet. `installonly_limit=0`, sinon DNF retirerait aussitôt ceux du plus ancien noyau.
3. La source d'un nouveau pilote vient de `dnf download`, qui ne dit rien d'une signature inconnue. `rpmkeys --checksig` accepte aussi un paquet non signé : il faut lire « signatures OK ».
4. `akmodsbuild`, sous l'utilisateur `akmods`, un noyau à la fois. `akmods` lui-même refuse un noyau pas encore installé. Un lien `build` provisoire désigne les en-têtes.
5. La compilation tourne dans un service temporaire, avec `PrivateTmp` : l'arrêter tue tous les compilateurs et vide `/tmp` [VM T]. Si `/tmp` est trop petit, un dossier de `/var/tmp`, supprimé à la fin, en prend la place (`BindPaths`) [conteneur].
6. `dnf do --offline --action=install MODULES --action=upgrade '*'` : une seule transaction. DNF garde sa propre copie des modules, et ceux de Pixodrome sont supprimés.

Au démarrage suivant, `akmods` trouve les modules et ne recompile rien : 477 ms [VM T].

**Si la compilation échoue**, la mise à jour continue. Le script met quelque chose en attente, puis recommence :

| Échec pour | En attente |
|---|---|
| un nouveau noyau | ce noyau. Les noyaux installés restent |
| un noyau qui reste et qui a son module aujourd'hui, avec un nouveau pilote | le nouveau pilote. Le nouveau noyau est réessayé avec l'ancien pilote |
| un noyau qui n'avait déjà pas de module | rien : il reste sans module |

- L'échec se lit au code d'`akmodsbuild`, à l'absence du module, ou à un module [coupé faute de place](nvidia.md#où-compiler-le-module-et-le-vérifier). Dans ce dernier cas, il n'est pas noté dans `driver-not-built`. `akmods` et `akmods.service` réussissent toujours, même en échec.
- Les paquets sont exclus **par nom** : avec une version, DNF prendrait la version précédente, encore présente dans le COPR de CachyOS.
- Rien n'est verrouillé : chaque mise à jour préalable réessaie tout. L'exigence se lève tant que DNF ne propose que les paquets de `held-back`, à ces versions exactes.
- Des en-têtes introuvables pour un noyau qui reste, et qui a son module, mettent aussi le nouveau pilote en attente (`no-headers`).

Place demandée : 900 Mio, ou 3 000 Mio pour la série 580, dans `/tmp` ou sur le disque (`system/pixodrome-build-place`). Mesures : `recherche-mises-a-jour.md`.

## Savoir si la mise à jour a réussi

Une fois la mise à jour armée, l'assistant note dans `update.json` la date, l'identifiant du démarrage et le dernier numéro de l'historique de DNF. Après un redémarrage, les préalables cherchent dans cet historique (`crates/application/src/update/last.rs`) une transaction plus récente avec `--offline` :

| Historique et état | Résultat |
|---|---|
| Transaction `Ok` | installée |
| Transaction en erreur ou sans fin, ou `transaction-incomplete` | échec. Une partie des paquets peut être à jour |
| Aucune | jamais exécutée : annulée, remplacée, ou paquets changés entre-temps |

- **L'absence du fichier d'état ne prouve pas la réussite** : `dnf offline clean` le supprime aussi. D'où l'historique.
- Un échec n'est annoncé par personne d'autre : GNOME Software ne traite pas cet état [code], et l'avertissement de Discover ne concerne que PackageKit.
- Les messages viennent du journal de `dnf5-offline-transaction.service`, lisible sans root par un administrateur. Les scripts de paquets en échec sont montrés d'abord : avec un nouveau noyau, des milliers de lignes les suivent. DNF les annonce dans la langue du système [VM R].
- Un échec est oublié si un `upgrade`, `update` ou `distro-sync` a réussi depuis, ou si tout est à jour. Une mise à jour faite par Discover n'a pas de ligne de commande dans l'historique [VM Q], et GNOME Software y laisse `dnf5daemon-server`, pour une seule application installée comme pour tout le système (lu sur un PC Fedora 45, 28/12/2026). `history info` n'ajoute que la liste des paquets, qui ne dit pas si tout a été mis à jour. Aucun signe n'est donc sûr : l'échec reste affiché tant que d'autres mises à jour attendent, plutôt que d'annoncer à tort que tout va bien.
- Le nettoyage de l'échec se fait à la préparation suivante.

## Demander le redémarrage

Toujours par une `flow::RestartRequest`, que seul le parcours donne, et après un oui, pour que le bureau laisse enregistrer les documents. `systemctl reboot` ferme les applications aussitôt : il ne sert que si la demande n'a atteint personne, jamais pour contourner un refus, ou s'il n'y a pas de bureau à qui demander.

| | GNOME | KDE Plasma |
|---|---|---|
| Demande | `org.gnome.SessionManager.Reboot` | `org.kde.Shutdown.logoutAndReboot` |
| Réponse | après celle de l'utilisateur | immédiate, sans résultat : suivre le nom `org.kde.Shutdown`, qui quitte le bus si l'utilisateur annule |
| Annulation | erreur D-Bus `…Code19` | dans la notification de KDE seulement, pas dans l'application |
| **Sans réponse** | redémarre après 60 secondes | redémarre après 2 minutes, et perd les documents |

- Konsole demande s'il faut fermer la fenêtre où `pixodrome-cli` attend. C'est le prix pour pouvoir dire qu'un redémarrage a été annulé. Le texte affiché avant en prévient.
- GNOME : si Logiciels a préparé des mises à jour, sa fenêtre propose de les installer, case cochée. Si DNF en a armé, le bouton devient « Redémarrer et installer les mises à jour », et annuler les laisse armées.
- **Firmware** : `SetRebootToFirmwareSetup` de logind, puis la demande au bureau. logind garde ce choix. Il est effacé après une annulation, après `Ctrl+C`, et avant tout redémarrage normal demandé par Pixodrome. La fermeture du terminal ne l'efface pas : KDE ferme Konsole pendant un redémarrage voulu. Un redémarrage depuis le menu du bureau peut alors encore ouvrir le firmware.
- **Firmware, à distance** : jamais ([règle](interface-parcours.md#à-distance)). Pour effacer un choix laissé par quelqu'un d'autre, `org.freedesktop.login1.policy` demande un mot de passe (`allow_any` vaut `auth_admin_keep`), que `gdbus` ne demande pas dans un terminal : par SSH, l'effacement a échoué, et Pixodrome n'a pas redémarré (conteneur Fedora 44, 31/12/2026, avec un fichier de logind à la place de la variable du firmware).

Essayé [VM P] : GNOME et KDE, Fedora 44 et 45.

**Dans un autre bureau, ou depuis une console ou SSH sans GNOME ni KDE ouvert** : `systemctl reboot`. Chaque question sur un redémarrage dit avant que toutes les applications seront fermées sans rien demander, et la réponse par défaut reste non. Rien de propre à Xfce ou à un autre bureau. Ne pas s'adresser à un bureau installé mais fermé : l'appel pourrait lancer son service de fermeture. À distance, logind demande un mot de passe pour redémarrer (`allow_any` vaut `auth_admin_keep` dans `org.freedesktop.login1.policy`), et `systemctl` le demande dans le terminal ; devant l'ordinateur, il n'en demande pas (machines virtuelles Fedora 44 et 45, 31/12/2026). Un mauvais mot de passe donne « Call to Reboot failed: Access denied », que Pixodrome montre.

### Bureau ouvert, vu d'une console ou de SSH

Un utilisateur connecté par SSH partage le bus D-Bus de son bureau (`/run/user/UID/bus`) : la même demande l'atteint, et s'affiche sur l'écran de l'ordinateur. Le bus d'un autre utilisateur n'est jamais regardé. `crates/engine/src/open_desktop.rs` demande deux choses, sans rien démarrer :

- **à logind**, une session graphique du même utilisateur, ouverte (`Type` `wayland` ou `x11`, `Class=user`, pas `closing`). Le bus seul ne suffit pas : KDE terminé de force laisse `ksmserver`, KWin et Plasma en marche tant que SSH est connecté. logind seul non plus : avec GDM, sa propriété `Desktop` est vide.
- **au bus**, le programme qui tient `org.gnome.SessionManager` ou `org.kde.ksmserver`, puis `XDG_CURRENT_DESKTOP` dans son environnement : Cinnamon et MATE prennent aussi le premier nom. Les variables de `systemctl --user show-environment` ne prouvent rien : elles gardent `GNOME` après la fermeture de la session.

`org.kde.Shutdown` est lancé par D-Bus dès qu'on l'appelle, même KDE fermé ; `org.gnome.SessionManager` ne l'est pas. Avant d'appeler KDE depuis une autre session, Pixodrome vérifie donc encore `org.kde.ksmserver` : l'utilisateur a pu fermer KDE pendant la question.

Ce que ce bureau montre, et ce qui suit sans réponse (machines virtuelles Fedora 44 et 45, 31/12/2026, [essai AE](essai-machine-virtuelle.md#ae-console-ssh-et-xfce)) :

- **Depuis une console devant l'ordinateur** : la demande s'affiche dans le bureau, sur son autre console. Aucun mot de passe, bien que sa session ait `Active=no` : `pkcheck` répond oui pour `ksmserver`, car l'utilisateur est actif sur la console (`loginctl show-user`, `State=active`). Sans réponse, GNOME redémarre après une minute, KDE après deux.
- **Par SSH, écran verrouillé** : GNOME affiche sa demande par-dessus l'écran verrouillé, et Échap l'annule, même pour rallumer l'écran. KDE ne montre rien avant d'être déverrouillé. Les deux redémarrent quand même sans réponse.
- **`Ctrl+C`** dans la console ou par SSH ne retire pas la demande : le bureau redémarre.
- KDE sans document ouvert ne demande rien, et redémarre en quelques secondes.
- Pas essayé : un autre utilisateur devant l'écran. L'utilisateur du bureau n'est alors plus actif, et polkit peut demander un mot de passe.

Dans la session d'un autre bureau, rien n'est cherché : ses propres applications seraient fermées sans avertissement.

Essayé avec de vraies sessions GNOME et KDE sans écran, SSH et le vrai `pixodrome-cli` : `tests/containers/restart.sh`, Fedora 44 et 45, 31/12/2026.

## Choix retenus, rappel et reprise

`resume.json` garde les modifications ajoutées et refusées, et ce qui restait à faire. Il est écrit avant de proposer un redémarrage : celui d'une mise à jour déjà programmée, ou celui qui suit une application s'il reste quelque chose à faire ou à confirmer. Une nouvelle session, sans redémarrage, ne l'écrit pas.

- **Sans le demander** (décision du mainteneur, 31/12/2026). L'utilisateur ne gagnait rien à refuser, et peut abandonner après. Répondre qu'on n'a pas noté le code MOK, refuser le redémarrage ou fermer la fenêtre ne perd donc rien.
- **Une exception** : si des paquets ont seulement changé depuis le démarrage, ce redémarrage est un conseil. Les choix ne sont retenus que s'il est accepté, car sinon l'application continue.
- De nouveaux choix remplacent les anciens.
- **Ce fichier ne prouve rien.** L'utilisateur peut le modifier : ni commande ni code MOK, des identifiants de forme simple, et l'analyse est refaite. Un fichier illisible ou d'un autre format est ignoré, sans être supprimé.
- **Il reste jusqu'à ce que les choix soient appliqués ou abandonnés**, ou pendant 30 jours. Une reprise interrompue ou en échec le garde donc, et le rappel aussi (décision du mainteneur, 28/12/2026).
- `apply --resume` montre d'abord ce qui a changé, laisse de côté les choix devenus impossibles, en disant pourquoi, puis pose la question habituelle. Il exclut `--yes`. `apply --forget` abandonne.
- Un `apply` avec d'autres options dit que des choix sont retenus, et ne les utilise pas.
- **Le rappel** est affiché par `/etc/profile.d/pixodrome.sh`. bash et zsh lisent ce dossier, même dans un nouvel onglet ; pas fish. `scp`, les commandes par `ssh` et les autres utilisateurs ne voient rien [conteneur].

Le redémarrage attendu par une application est noté à part, dans `/run/pixodrome-restart.json`, que tout démarrage vide (`crates/application/src/restart.rs`).

## Fichiers de DNF et durée de vie des nôtres

Les fichiers de Pixodrome et leur auteur : `docs/architecture.md`, « Fichiers écrits sur l'ordinateur ». Ici, ce qui les fait disparaître :

| Fichier | Fin |
|---|---|
| `/system-update` | retiré au démarrage qui l'exécute, ou par `dnf offline clean` |
| `/usr/lib/sysimage/libdnf5/offline/` : `transaction.json`, `offline-transaction-state.toml` | après une réussite ou un nettoyage. Lisibles sans root |
| `/var/lib/dnf/offline/` : paquets téléchargés | de même |
| `/var/lib/pixodrome/update.json` | au retrait du RPM ; sinon remplacé à l'armement suivant |
| `/var/lib/pixodrome/held-back` | à la mise à jour préalable suivante, si plus rien n'attend |
| `/var/lib/pixodrome/module/` | vidé une fois la mise à jour armée ou annulée. `headers` peut y rester après l'armement : il nomme les en-têtes à retirer si leur noyau ne vient pas |
| `/var/log/pixodrome/nvidia-NOYAU.log` | à la compilation suivante pour ce noyau |

## Limites

- Coupure de courant pendant l'installation : l'état reste `transaction-incomplete`, donc un échec [code].

Ce qui n'est pas essayé, sur une vraie carte NVIDIA ou ailleurs : `reste-a-verifier.md`.
