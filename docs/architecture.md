# Carte du code

Où se trouve chaque chose, et quels fichiers changer ensemble. À lire avant de toucher au code Rust, au catalogue ou aux scripts. Le rôle détaillé de chaque fichier est dans ses premières lignes, et `tools/code-map.sh` en affiche la première phrase ; `tools/code-map.sh MOT` ne garde que les fichiers dont l'en-tête contient ce mot. Les formats JSON ont leurs propres documents : [plan](plan-json.md), [événements](evenements-json.md), [EAC](eac-json.md).

## Le trajet d'une modification

```
modifications.toml ─┐
                    ├─> crates/engine : analyse, états, plan        lit seulement, sans root
l'ordinateur ───────┘            │
                                 ▼
                     crates/cli : affiche, demande l'accord         session de l'utilisateur
                                 │  identifiants seulement (ADR 0002)
                                 ▼  pkexec
                     pixodrome-helper : refait l'analyse, exécute   root
                                 │  chaque transaction DNF
                                 ▼
                     pixodrome-transaction-check : accepte ou bloque (ADR 0007)
```

- **Le moteur** (`crates/engine`) ne change jamais rien et n'a jamais besoin de root. Il lit l'ordinateur à travers `Machine`. Ses quatre opérations publiques sont en tête de `crates/engine/src/lib.rs`.
- **L'application** (`crates/application`) contient tout ce qui change le système : derrière `Executor` en root, `Restarter` pour le redémarrage. Elle fournit `pixodrome-helper`, `pixodrome-transaction-check` et la bibliothèque que chaque interface appelle. Son module `flow` est le **parcours** : ce que toute interface montre et demande, dans quel ordre, et ce qui est retenu pour l'utilisateur ([ADR 0012](adr/0012-un-parcours-commun-que-chaque-interface-mene.md)). Il est le seul accès de la bibliothèque aux mises à jour, à l'application, à la reprise, à ce qui reste, aux choix retenus et au redémarrage : ce qu'il appelle est privé, et un accès de plus serait un moyen de sauter une étape. Une interface lui demande aussi son plan : `compute_plan`, du moteur, reste public, mais oublierait le noyau par défaut que l'utilisateur a choisi. Ses **préalables** (`flow/preliminaries.rs`) y viennent une étape à la fois : la réparation du pilote, la mise à jour déjà programmée, la recherche, les mises à jour à installer, leurs redémarrages et l'accord final y sont. Changer Secure Boot est une **action séparée** (`flow/secure_boot.rs`), qui passe par les mêmes préalables pour ce qui doit être appliqué avant.
- **La commande** (`crates/cli`) met le plan en phrases ou en JSON. Aucune règle n'y vit : une future interface graphique doit donner le même plan.
- **Une interface écrite en Rust appelle ces bibliothèques**, sans passer par le JSON : celui-ci sert aux autres programmes, et aux rapports de bogue.
- **L'assistant root ne croit pas l'interface.** Il reçoit des identifiants, jamais une commande, et juge la liste avec `crates/engine/src/review.rs`.

## Le convertisseur, un programme à part

`pixodrome-converter` convertit des vidéos pour DaVinci Resolve, avant et après le montage, sans root et sans Pixodrome. Il ne partage aucun code avec le reste du dépôt.

```
des vidéos ─> crates/converter-engine : décrire, décider, produire, rendre compte     aucune phrase
                         ▲                                │
                         │                                ▼
              crates/converter : montre, demande      ffprobe et ffmpeg, du PATH
```

- **Le moteur** (`crates/converter-engine`) donne des faits et des codes ; les interfaces de l'étape 7 l'emploieront tel quel. Ses deux appels sont en tête de `crates/converter-engine/src/lib.rs` : `prepare` n'écrit rien, mais interroge aussi les cartes graphiques, 0,2 s par question et jusqu'à 20 s si un pilote est bloqué : à appeler hors du fil d'une fenêtre. `Batch::convert` attend la fin, que `Stop` demande depuis un autre fil.
- **La commande** (`crates/converter`) a les phrases ou le [JSON](convertisseur-json.md), la question et les signaux. Aucune règle n'y vit : `Request::check` dit à toute interface quels choix ne vont pas ensemble.
- **Le paquet** `pixodrome-converter` est le second de `packaging/pixodrome.spec` : même construction et même version que `pixodrome`, mais aucun des deux ne demande l'autre. Le catalogue l'installe avec DaVinci Resolve : [où](#où-chercher), « Logiciel qui en accompagne un autre ». Il recommande `ffmpeg`, sans l'exiger : [pourquoi](../documentations/recherche-convertisseur.md#comment-le-paquet-demande-ffmpeg).

| Question | Fichier |
|---|---|
| Ce que contient une vidéo ; un fichier refusé parce que ce n'en est pas une ; ce qui demande de lire tout le fichier, seulement si l'image est copiée | `crates/converter-engine/src/describe.rs` ; `look_closer`, au même endroit |
| Images par seconde : sont-elles irrégulières, et lesquelles leur donner | `crates/converter-engine/src/rate.rs` |
| Ce que DaVinci Resolve lit : codecs et conteneurs | `crates/converter-engine/src/resolve.rs` |
| Avant le montage : ce qui est copié, converti ou laissé de côté, pourquoi, et la taille ; codec absent, image trop petite | `crates/converter-engine/src/before_editing.rs` |
| Après le montage : les usages, et tout ce qui dépend de chacun | `crates/converter-engine/src/uses.rs`, une table |
| Après le montage : ce qu'une vidéo devient pour chaque usage, sa taille sans l'agrandir, un seul fichier pour deux usages identiques | `crates/converter-engine/src/after_editing.rs` |
| Après le montage : les formats que l'utilisateur choisit lui-même | `crates/converter-engine/src/other_formats.rs`, une table de même forme que celle des usages |
| Ce qui peut être choisi, et ce que ce `ffmpeg` ne sait pas écrire ; à quoi sert chaque choix, et quels appareils il vise | `crates/converter-engine/src/choices.rs` ; `purpose`, dans `crates/converter/src/choices.rs` |
| La qualité demandée à une image, et la taille estimée qui en vient | `crates/converter-engine/src/quality.rs` |
| Tenir sous la limite d'un service : définition, débit, son, résultat mauvais, vidéo trop longue, fichier à refaire plus petit | `crates/converter-engine/src/size_limit.rs` ; les limites et leur date, `crates/converter-engine/src/uses.rs` |
| Lire la vidéo deux fois : pour quel fichier, arguments de chaque lecture, avancement des deux, place demandée | `crates/converter-engine/src/readings.rs` |
| L'encodeur employé, ce que chacun appelle « bonne qualité », la mémoire qu'il prend et combien de tâches parallèles lui servent | `crates/converter-engine/src/encoder.rs` |
| La carte graphique : lesquelles sont là, la plus puissante, la question à son pilote, à qui elle ne convient pas | `crates/converter-engine/src/cards.rs` ; ses encodeurs, `card` dans `crates/converter-engine/src/formats.rs` ; leurs réglages, `of_card` dans `crates/converter-engine/src/encoder.rs` ; les usages laissés au processeur, `by_card` dans `crates/converter-engine/src/uses.rs` ; échec en route, `Job` dans `crates/converter-engine/src/batch.rs` |
| La mémoire : combien de tâches y tiennent, et l'avertissement si même une seule n'y tient pas | `crates/converter-engine/src/tasks.rs` |
| La mémoire disponible, limite d'un conteneur comprise, et le nombre de processeurs | `crates/converter-engine/src/computer.rs` |
| La mémoire manque en route : seul `ffmpeg` est arrêté ; il s'arrête aussi avec un convertisseur tué | `crates/converter-engine/src/protection.rs` |
| La définition, les couleurs, et le HDR perdu sans délaver l'image | `crates/converter-engine/src/filters.rs` |
| Ce qui sera produit pour une vidéo, et un dossier protégé ; les choix qui ne vont pas ensemble, `Request::check` | `crates/converter-engine/src/decide.rs` |
| Plusieurs vidéos : noms qui ne se répètent pas, ordre, avancement de l'ensemble, bilan, fichiers provisoires laissés par une coupure | `crates/converter-engine/src/batch.rs` |
| Place libre, additionnée par disque ; fichier trop gros pour du FAT32 | `crates/converter-engine/src/disks.rs` |
| Les formats écrits : codecs, conteneur, calcul de la taille quand elle est connue d'avance | `crates/converter-engine/src/formats.rs` |
| Nom du nouveau fichier, numéro, nom et dossier provisoires, jamais d'écrasement | `crates/converter-engine/src/files.rs` |
| `ffmpeg` : où il est, ses codecs | `crates/converter-engine/src/tools.rs` |
| `ffmpeg` : ses arguments | `crates/converter-engine/src/arguments.rs` |
| `ffmpeg` : la cause d'un échec, une vidéo convertie en partie, un fichier refait une fois | `crates/converter-engine/src/produce.rs` |
| `ffmpeg` en cours : son avancement, sa fin, et s'il est bloqué | `crates/converter-engine/src/follow.rs` |
| Arrêter : `ffmpeg` ; Ctrl+C et la fermeture du terminal | `crates/converter-engine/src/stop.rs` ; `crates/converter/src/signals.rs` |
| Refus et échecs, des faits | `crates/converter-engine/src/report.rs` ; leurs phrases, `crates/converter/src/text.rs` ; leurs codes, `crates/converter/src/json.rs` et [convertisseur-json.md](convertisseur-json.md) |
| Ce que la commande montre, dans l'ordre | `View` dans `crates/converter/src/convert.rs` ; pour une personne, `crates/converter/src/sentences.rs` ; pour un programme, `crates/converter/src/json.rs` |
| Après le montage : ce qui est dit avant la question, et les avertissements | `crates/converter/src/after_editing.rs` |
| Options de la commande ; codes de sortie | `crates/converter/src/arguments.rs`, et `crates/converter/src/limits.rs` pour `--limit` ; `Exit` dans `crates/converter/src/main.rs` |

## Où chercher

Le point d'entrée pour chaque question.

| Question | Fichier |
|---|---|
| Fedora refusée | `crates/engine/src/analysis.rs` |
| Bureau du plan : celui de la session, sinon le seul installé ; autre bureau, console et SSH | `crates/engine/src/session_desktop.rs` ; règle, [ADR 0001](adr/0001-moteur-commun-deux-interfaces-natives.md#hors-de-gnome-et-de-kde) ; phrases, `crates/cli/src/other_desktops.rs` ; tests, `crates/cli/tests/other_desktops.rs` ; essai par SSH, `tests/containers/stop.sh` |
| Bureaux installés, que l'assistant root regarde seuls | `analyse_as_root` dans `crates/engine/src/analysis.rs` ; `crates/engine/src/installed_desktops.rs` ; tests, `crates/application/tests/refusals.rs` |
| Fin de vie de Fedora : avertissement, puis refus | `crates/engine/src/end_of_life.rs`, `date.rs` ; phrases : `crates/cli/src/end_of_life.rs` ; tests : `crates/cli/tests/end_of_life.rs` |
| Noyau resté sur l'ancienne version de Fedora, avec « Protected Games » | `crates/engine/src/former_fedora_kernel.rs`, qui interroge `system/pixodrome-nvidia-signed kernel` puis `check-image` ; phrase : `crates/cli/src/former_fedora_kernel.rs` ; tests : `tests/nvidia-signed-check.sh`, `former_fedora_kernel.rs` dans `crates/engine/tests/` et `crates/cli/tests/`, cas `protected_games` de `tests/containers/release-upgrade.sh` |
| Ce que la machine contient (carte, firmware, clés, TPM) | `crates/engine/src/detections/` ; listes de cartes : `gpu_ids.rs`, généré par `tools/generate-gpu-ids.py`, et les puces AMD que ROCm accepte, dans `gpu.rs` |
| Champs du catalogue et règles de validité | en-tête de `modifications.toml`, puis `crates/engine/src/catalogue.rs` |
| « Déjà fait », « à faire », « indéterminé » | `crates/engine/src/states.rs` |
| Pourquoi une modification est retenue ou écartée | `crates/engine/src/resolution.rs`, `suitability.rs` ; codes : `plan.rs` |
| Le noyau CachyOS : un seul choix, sa variante, le pilote qu'il lui faut | `crates/engine/src/cachyos.rs` |
| Ce que tout cela décide pour une carte, un noyau et un état de Secure Boot | [`decisions-materiel.md`](decisions-materiel.md), produit par `tools/decision-map.py` |
| Secure Boot dans le plan | `crates/engine/src/secure_boot.rs`, `precautions.rs`. Leurs « comme si » (Secure Boot actif, autre réponse) appellent la décision avec d'autres faits |
| Changer Secure Boot à la demande de l'utilisateur : si c'est possible, ce qui vient avant, le redémarrage vers le firmware | `crates/application/src/flow/secure_boot.rs`, d'après `crates/engine/src/precautions.rs` ; l'application de ce qui vient avant lui dit comment elle a fini, `send` dans `flow/authorisation.rs` ; question et phrases, `crates/cli/src/change.rs` et `firmware.rs` ; tests, `crates/application/tests/flow/secure_boot.rs` et `crates/cli/tests/secure_boot.rs` ; [pour une interface](evenements-json.md#changer-secure-boot) |
| Setup Mode : quand conseiller de restaurer les clés d'usine | `crates/engine/src/decided/readiness.rs`, `setup_mode.rs` ; phrases, `restore_factory_keys` et `not_ready` dans `crates/cli/src/text.rs` ; redémarrages, `crates/application/src/next_steps.rs`, et ce qu'il faut en dire à la fin, `secure_boot` dans `crates/application/src/flow/end.rs` ; tests, `crates/engine/tests/setup_mode.rs`, `crates/application/tests/flow/end.rs` et `crates/cli/tests/secure_boot.rs` ; `documentations/secure-boot.md` |
| Noyau ou pilote NVIDIA que Secure Boot refuse | `system/pixodrome-signatures`, appelé par `system/pixodrome-default-kernel` et `crates/engine/src/driver_module.rs` ; avertissements : `crates/engine/src/decided/explained.rs` |
| Noyau pour lequel le pilote NVIDIA est compilé, CachyOS compris s'il l'accepte ; archive de Fedora | `system/pixodrome-driver-kernel`, qui interroge `system/pixodrome-signatures` ; `system/pixodrome-fedora-kernel` ; `documentations/nvidia.md` |
| Où le module NVIDIA est compilé, la place demandée, un module coupé faute de place | `system/pixodrome-build-place` ; `whole` dans `system/pixodrome-driver-module` ; `documentations/nvidia.md` |
| Module NVIDIA qu'`akmods` seul a laissé inachevé, faute de place, et sa réparation | `system/pixodrome-unfinished-driver`, `crates/engine/src/unfinished_driver.rs` ; réparation, `finish_waiting` dans `system/pixodrome-driver-kernel` ; phrases, `crates/cli/src/unfinished_driver.rs` ; tests, `tests/unfinished-driver.sh`, `crates/engine/tests/unfinished_driver.rs` et `crates/cli/tests/unfinished_driver.rs` ; `documentations/nvidia.md` |
| Ancien noyau de Fedora annoncé, puis gardé | `system/pixodrome-kept-kernel`, `crates/engine/src/kept_kernel.rs` ; phrases : `crates/cli/src/kept_kernel.rs` ; tailles et mesures : `documentations/nvidia.md` |
| Menu de démarrage qui ignore le noyau par défaut | `crates/engine/src/detections/startup_menu.rs`, `crates/engine/src/default_kernel.rs` ; phrases : `crates/cli/src/default_kernel.rs` ; à l'application, `system/pixodrome-default-kernel` |
| Contrôle EAC | `crates/engine/src/eac.rs`, `eac/signatures.rs` ; phrases : `crates/cli/src/eac.rs` ; mêmes règles dans `system/97-pixodrome-eac.install` |
| Déroulement d'une application, échec, arrêt | l'ordre et les sauts, communs à root et à la session, `crates/application/src/in_order.rs` et `rules.rs` ; côté root, `apply.rs` ; arrêt, `stop.rs` |
| Ce qui s'exécute sans root : la fin d'une étape de root, ou une étape entière | qui exécute quoi, `Step` dans `crates/engine/src/catalogue.rs` et `Plan::needs_root` ; le tri entre root et la session, `run` dans `crates/application/src/session.rs`, que seules l'autorisation et la désinstallation appellent ; l'exécution, `crates/application/src/in_session.rs` ; tests, `crates/cli/tests/without_root.rs` ; [événements](evenements-json.md#étapes-sans-root) |
| Parties qui manquent à ce qui est installé, comme un greffon d'OBS Studio ; ligne que l'utilisateur colle ailleurs ; ce qu'il doit savoir une fois l'application faite ; ce qui empêche un logiciel déjà là de bien marcher | `check_parts`, `afterwards`, `applied_notices` et `notice_once_there` dans `modifications.toml` ; `State::PartsMissing`, `crates/engine/src/states.rs` ; `Analysis::notice_once_there`, `crates/engine/src/analysis.rs`, pour le plan ; `Remaining::Afterwards` et `Remaining::AppliedNotice`, `crates/application/src/flow/end.rs` ; d'où vient un Flatpak, `system/pixodrome-flatpak-from` ; tests, `crates/cli/tests/software_parts.rs` et `tests/obs-studio.sh` |
| Caméra virtuelle d'OBS Studio : elle vient avec lui, ce qui l'empêche, son retour après un changement de noyau ou de clé, sa perte annoncée | `selected_with`, `needs_module` et `obs-virtual-camera` dans `modifications.toml` ; ce que Secure Boot, la clé locale et le noyau par défaut font de son module, `crates/engine/src/software_module.rs`, que `resolution.rs`, `decided.rs` (l'attente de la clé) et `review.rs` (pour root) interrogent ; `Resolution::software_behind` et `Resolution::comes_back` dans `resolution.rs`, d'après `check_lost` ; le pilote qui l'empêche, et ce qui la fait perdre, `software_conflicts.rs` ; son module et ses réglages, `system/pixodrome-camera`, que `system/pixodrome-nvidia-signed` appelle pour la retirer ; sa signature, `system/pixodrome-signatures` ; phrases, `crates/cli/src/text.rs`, et avant d'activer Secure Boot, `write_stopped_software` dans `change.rs` ; tests, `crates/engine/tests/virtual_camera.rs`, `crates/cli/tests/virtual_camera.rs` et `local_key_first.rs`, `tests/camera.sh`, `tests/signatures.sh`, cas `virtual_camera` et `cachyos_local_key` de `tests/containers/leftovers.sh` ; faits, `documentations/recherche-logiciels.md` |
| Logiciel qui en accompagne un autre sans en avoir besoin, comme le convertisseur avec DaVinci Resolve : il vient, est sauté et part avec lui, ou seul | `accompanies` et `pixodrome-converter` dans `modifications.toml` ; ce qu'une entrée peut dire, `Modification::can_accompany`, `crates/engine/src/catalogue.rs` ; venu avec son installation et non avec sa mise à jour, `Resolution::software_behind`, `resolution.rs` ; en attente d'une clé avec lui, `next_pass`, `decided.rs` ; sauté avec lui, `accompanied`, `crates/application/src/flow/left_out.rs` ; parti avec lui, `uninstalled_with`, `crates/engine/src/uninstall.rs`, puis `flow/uninstall.rs` ; pas proposé sans dépôt de Pixodrome, `crates/engine/src/detections/repository.rs` ; tests, `crates/engine/tests/converter.rs`, `crates/cli/tests/accompanying_software.rs`, et `tests/containers/uninstall.sh --only-resolve` |
| Fichier que seul l'utilisateur peut télécharger : la page, le dossier Téléchargements, la question, le refus | le reconnaître, `crates/engine/src/downloaded_file.rs`, qui interroge `system/pixodrome-downloaded-file` et `check_file` du catalogue ; la question, `crates/application/src/flow/downloaded_file.rs` ; ce qui est sauté sans lui, avec ce qui ne vient que pour lui, `flow/left_out.rs` ; son chemin, `GivenFiles` dans `in_session.rs`, jamais vers root ; phrases, `crates/cli/src/downloaded_file.rs` ; tests, `crates/cli/tests/downloaded_file.rs`, `left_out.rs`, `software_update.rs` pour un fichier plus récent que ce qui est là, et `tests/downloaded-file.sh` ; [parcours](../documentations/interface-parcours.md#le-fichier-à-télécharger) |
| Licence contenue dans ce fichier : la place nécessaire, la préparation, l'accord, le ménage | les champs `space_needed`, `prepare_file` et `accepted_license` du catalogue, `License` dans `crates/engine/src/downloaded_file.rs` ; les étapes et la question, `crates/application/src/flow/license.rs` ; le dossier préparé, qui disparaît même si Pixodrome est tué, `crates/application/src/prepared.rs` ; l'accord noté, `Agreement` dans `in_session.rs` ; phrases et pages, `crates/cli/src/license.rs` ; tests, `crates/cli/tests/license.rs`, `crates/application/tests/flow/license.rs`, et Ctrl+C dans un vrai terminal, `tests/containers/apply.sh` ; [parcours](../documentations/interface-parcours.md#la-licence) |
| Assistant root : entrée, refus, verrou | `crates/application/src/helper.rs`, `request.rs`, `executor.rs` |
| L'unité systemd de l'assistant root, hors de la session de l'utilisateur | `crates/application/src/own_unit.rs`, appelé en premier par `serve` dans `helper.rs`, pour les trois actions ; phrase, `write_progress` dans `crates/cli/src/apply.rs` ; essai, `tests/containers/stop.sh` ; `documentations/essai-moteur.md` |
| Retrait de paquet bloqué | `crates/application/src/transaction.rs`, `check.rs`, `control.rs`, `packaging/pixodrome.actions` |
| Logiciel déjà là sous une autre forme, comme l'OBS Studio de Fedora : signalé, remplacé sur demande, désinstallé comme lui | un `[[leftover]]` avec `replaced_on_request_by` dans `modifications.toml` ; `leftover_replaced_by`, `crates/engine/src/resolution.rs`. Celle que rien ne remplace, comme l'OBS Studio d'un seul utilisateur, compte comme installée : `counts_as`, et `counting_other_forms`, `crates/engine/src/states.rs`. Sa désinstallation : `uninstalled_as` si les commandes du logiciel la retirent aussi, `Uninstall::other_forms` et `verify_presence`, `states.rs` ; sinon `removed_with`, la commande que l'utilisateur lance, dite par `another_form`, `crates/engine/src/uninstall.rs` ; tests, `crates/cli/tests/software_from_elsewhere.rs`, `tests/obs-studio.sh`, cas `obs_studio` de `tests/containers/leftovers.sh` |
| Désinstallation d'un logiciel, par `pixodrome-cli uninstall` | ce qui l'empêche, jugé deux fois, `crates/engine/src/uninstall.rs` ; faits, question et demande, `crates/application/src/flow/uninstall.rs` ; côté root, `crates/application/src/uninstall.rs`, puis `apply.rs`, par `Step::Uninstall` ; côté session, `in_session.rs` ; ce que l'utilisateur doit savoir de plus, `uninstall_notices`, au même endroit ; un fichier que ses commandes effacent (`uninstall_erases`) suffit à le dire installé : `Modification::verify_presence`, `states.rs` ; données de l'utilisateur, leur place, leur taille, et le refus de les effacer, `crates/engine/src/user_data.rs`, qui interroge `system/pixodrome-user-data` ; phrases, `crates/cli/src/uninstall.rs` ; ses événements suivis jusqu'à la fin, comme pour une application, `crates/cli/src/follow.rs` ; tests, `crates/cli/tests/uninstall.rs` et `uninstall_data.rs`, `tests/user-data.sh`, `crates/application/tests/refusals.rs`, `tests/containers/uninstall.sh` ; pourquoi, [ADR 0013](adr/0013-seuls-les-logiciels-se-desinstallent.md) |
| Préalables : ce qui vient entre « Appliquer » et la première commande, une étape à la fois | l'ordre et ce que fait chaque réponse, `crates/application/src/flow/preliminaries.rs` ; de qui est la mise à jour déjà programmée, `flow/scheduled_update.rs` ; la recherche des mises à jour, `flow/search.rs`, qui interroge `crates/application/src/updates.rs` ; ce que prennent les mises à jour à installer, leur accord et leur préparation, `flow/updates_first.rs` ; ce qui dure et que l'interface lance elle-même, `flow/task.rs` ; chaque étape montrée, `crates/cli/src/preliminaries.rs`, et ses phrases, `driver_module.rs`, `firmware_updates.rs`, `scheduled.rs`, `search.rs`, `update.rs`, `update_conditions.rs`, `downloaded_file.rs`, `license.rs`, `remote.rs`, `unfinished_before_updates.rs`, `background_build.rs` et `code_before_updates.rs` ; ce qui les suit, `apply_after` dans `crates/cli/src/apply.rs` ; tests, `preliminaries.rs`, `search.rs`, `updates_first.rs` et `authorisation.rs` dans `crates/application/tests/flow/` ; [en ajouter une](#une-étape-des-préalables) |
| Accord final et autorisation d'appliquer : si le clic sur « Appliquer » suffit, sur quelle liste, pourquoi rien ne peut commencer | l'accord, `calls_for_agreement`, `accept` et `authorise` dans `crates/application/src/flow/preliminaries.rs` ; l'autorisation, qui lance l'application, et les raisons d'un refus, `flow/authorisation.rs` ; tests, `crates/application/tests/flow/authorisation.rs`. Préparer l'activation de Secure Boot passe par la même ; [événements](evenements-json.md#laccord-et-lautorisation) |
| Mise à jour préalable | `crates/application/src/update.rs` et `update/` ; donnée par les préalables, `crates/application/src/flow/updates_first.rs` ; écran : `crates/cli/src/update.rs` ; ce qui passe avant elle parce que le démarrage en a besoin, `crates/application/src/flow/unfinished.rs` et `crates/cli/src/unfinished_before_updates.rs` |
| Un pilote se compile en arrière-plan | avant un redémarrage pour des mises à jour, `crates/application/src/flow/background_build.rs`, et ses phrases, `crates/cli/src/background_build.rs` ; à la fin d'une application et avant de changer Secure Boot (`flow/secure_boot.rs`), `crates/application/src/background.rs`, d'après systemd, puis, d'après les journaux d'`akmods`, `may_start_without_driver` dans `flow/background_build.rs` ; `documentations/mises-a-jour.md` |
| Fin : ce qui reste après une application, dans quel ordre, les choix à retenir ou à oublier, les questions, le redémarrage refusé | `crates/application/src/flow/end.rs`, d'après `next_steps.rs` et `saved_choices.rs` ; phrases : `finish` et `write_remaining` dans `crates/cli/src/apply.rs` ; après ce qui prépare l'activation de Secure Boot, la même, par `SecureBootPreparation::end` ; tests : `crates/application/tests/flow/`, `crates/cli/tests/apply.rs` |
| Redémarrage : retenir les choix, dire ce qui va se passer, le demander | `crates/application/src/flow/restart.rs`, seul à appeler `desktop_restart.rs` (GNOME, KDE, systemd) ; qui redémarre, et si les applications sont fermées sans rien demander, `restarting_desktop` ; depuis une console ou SSH, le bureau que l'utilisateur a ouvert sur l'ordinateur, `crates/engine/src/open_desktop.rs`, et pourquoi, [mises-a-jour.md](../documentations/mises-a-jour.md#bureau-ouvert-vu-dune-console-ou-de-ssh) ; phrases : `crates/cli/src/restart.rs` ; tests : `crates/application/tests/flow/`, `crates/cli/tests/restart.rs`, `crates/engine/tests/open_desktop.rs` ; vraies sessions, `tests/containers/restart.sh` |
| Session à distance : ce qui demande d'être devant l'ordinateur, l'écran MOK et les réglages du firmware | la reconnaître, `crates/engine/src/remote_session.rs` ; ce qu'il faut dire avant d'appliquer, ou après le contrôle EAC, `crates/application/src/flow/remote.rs` ; ce qui est refusé, `flow/end.rs`, `flow/before_updates.rs`, `flow/secure_boot.rs` et `flow/restart.rs`, puis `desktop_restart.rs`, qui refuse encore le firmware : dernier filet, car le parcours ne donne plus une telle demande, et aucun test ne l'atteint ; phrases, `crates/cli/src/remote.rs` ; tests, `crates/application/tests/flow/remote.rs` et `crates/cli/tests/remote.rs` ; essai par SSH, `tests/containers/stop.sh` ; règle, [parcours commun](../documentations/interface-parcours.md#à-distance) |
| Plan d'une interface, à partir de choix donnés | `crates/application/src/flow/plan.rs`, qui appelle le moteur et `kernel_choice.rs` ; la mise à jour d'un logiciel, proposée si l'utilisateur en a téléchargé le fichier, `crates/engine/src/offered_update.rs` ; tests : `crates/application/tests/flow/` |
| Choix retenus, reprise, rappel dans le terminal | `crates/application/src/flow/resume.rs` (ce qui a changé, choix impossibles) ; fichier : `crates/application/src/saved_choices.rs` ; écran : `crates/cli/src/resume.rs` ; `packaging/pixodrome.sh` ; tests : `tests/reminder.sh`, `crates/application/tests/flow/`, `crates/cli/tests/resume.rs` |
| Choix du noyau Fedora par défaut, retenu d'un passage à l'autre | `crates/application/src/kernel_choice.rs`, appelé par `flow/plan.rs` et `flow/end.rs` ; `crates/engine/src/default_kernel.rs` |
| Noyau ou pilote laissé de côté par la mise à jour | `system/pixodrome-module-build`, `crates/application/src/update/held.rs` ; écran : `crates/cli/src/held_back.rs` |
| Lanceur d'Epic Games : reconnu sans être lancé, rangé dans le dossier personnel, réparé, retiré | `system/pixodrome-epic-games`, jamais en root ; `epic-games` et `epic-games-flathub` du catalogue ; tests, `tests/epic-games.sh`, avec de fausses AppImage (`tests/fake-appimage`), `crates/engine/tests/epic_games.rs`, et `tests/containers/uninstall.sh` ; [faits](../documentations/recherche-logiciels.md#lanceur-depic-games) |
| DaVinci Resolve : reconnu sans être lancé, déplié dans le dossier personnel, réparé, mis à jour une fois les projets copiés, ou refusé si une bibliothèque ne peut pas l'être, retiré ; tables de couleurs de l'utilisateur gardées avec ses projets ; absence de micro, qui bloque ses exports | `system/pixodrome-davinci-resolve`, jamais en root ; carte graphique choisie à chaque ouverture, `system/pixodrome-davinci-resolve-launcher`, copié à côté de Resolve (tests, `tests/davinci-resolve-launcher.sh`) ; `davinci-resolve` et `davinci-resolve-packages` du catalogue ; lecture d'une AppImage, commune avec le lanceur d'Epic Games, `system/pixodrome-appimage` ; tests, `tests/davinci-resolve.sh`, avec de faux fichiers (`tests/fake-resolve`), `crates/engine/tests/davinci_resolve.rs`, et `tests/containers/uninstall.sh` ; [faits](../documentations/recherche-logiciels.md#davinci-resolve) |
| Clé locale : la reconnaître sans root, publier son certificat | `crates/engine/src/detections/local_key.rs`, `system/pixodrome-local-key` ; tests, `tests/local-key.sh` et `crates/application/tests/local_key.rs` |
| Signature des noyaux CachyOS par la clé locale | `system/96-pixodrome-sign.install`, qui interroge `system/pixodrome-signatures` ; `kernel-cachyos-local-signing` dans `modifications.toml` ; tests, `tests/signing.sh` ; `documentations/noyaux.md` |
| Une clé d'abord, pour un pilote à remplacer, un noyau CachyOS ou un logiciel dont elle signera le module, comme la caméra virtuelle d'OBS Studio : ce qui attend le passage suivant | décidé avec le reste (ligne suivante) ; avertissement, `crates/engine/src/decided/explained.rs` ; bilan, `NextPass` dans `crates/application/src/next_steps.rs` ; tests, `crates/engine/tests/local_key_first.rs` et `crates/cli/tests/local_key_first.rs` |
| Décision sur le noyau, le pilote et la clé : le but et les étapes d'un côté, que le plan suit ; de l'autre, le contrôle d'une liste, que l'assistant root applique avec `review.rs` | `crates/engine/src/decision.rs` (types), `decision/decide.rs` et `decision/check.rs`, qui ne partagent aucune règle ; à lire d'abord, `decision/examples.rs`. Les étapes, maintenant ou au passage suivant, y compris ce qui complète le pilote déjà là et la clé locale qu'il lui faut : `decision/decide/steps.rs` ; ce qui est déjà là et reste, `decision/decide/kept.rs`. Du plan à la décision et retour, avec les raisons et les deux passages, sans ajouter ni étape ni clé : `crates/engine/src/decided.rs`. Règles vérifiées sur tous les ordinateurs, `decision/proof.rs` ; listes de chaque décision et de chaque plan passées au contrôle complet de root, `decision/acceptance.rs`. Faits tirés de l'analyse, `decision/facts.rs` ; choix de l'utilisateur, `decision/wish.rs` ; entrée du catalogue pour chaque étape, son `role` (`role.rs`, `decision/entries.rs`). Les avertissements sur ces sujets, un par cause, tirés des notes de la décision : `decided/explained.rs`. Aucun danger oublié, aucune cause dite deux fois : `decision/told.rs`. Ce fichier et `acceptance.rs` prennent un ordinateur sur 211 ; tous avec `PIXODROME_COMPUTERS=all` |
| Revenir aux jeux protégés, sans la clé locale | `crates/engine/src/local_key_removal.rs` ; textes du plan, `decided/explained.rs` ; `akmods-key-removal` dans `modifications.toml`, `system/pixodrome-local-key-removal` ; tests, `crates/engine/tests/local_key_removal.rs`, `crates/cli/tests/local_key_removal.rs` et `tests/mok.sh` ; `documentations/secure-boot.md` |
| Ancienne clé personnelle, montrée comme un reste : ce qu'elle a signé, l'étape suivante | `crates/engine/src/former_key.rs`, qui interroge `system/pixodrome-signatures cachyos` ; l'étape, `former_personal_key` dans `crates/engine/src/decided/explained.rs` ; la reconnaître, `system/pixodrome-personal-key` ; phrase, `former_personal_key` dans `crates/cli/src/text.rs` ; tests, `crates/engine/tests/former_personal_key.rs` et `crates/cli/tests/former_personal_key.rs` ; `documentations/secure-boot.md` |
| Code de l'écran MOK | `crates/application/src/mok.rs`, `system/pixodrome-mok` ; à la fin, ce qu'il faut en faire, `crates/application/src/flow/code.rs`, et ses phrases, `write_code_advice` dans `crates/cli/src/apply.rs` ; avant des mises à jour, `crates/application/src/flow/before_updates.rs` et `crates/cli/src/code_before_updates.rs` ; tests, `tests/mok.sh`, `crates/application/tests/mok_code.rs`, `crates/application/tests/flow/code.rs` et `before_updates.rs`, `crates/cli/tests/code_before_updates.rs` ; `documentations/secure-boot.md` |
| Journal | `crates/application/src/log.rs`, `log_file.rs` |
| Phrases du plan et du bilan | `crates/cli/src/text.rs`, `apply.rs` ; étapes dans le firmware : `firmware.rs` |

## Fichiers écrits sur l'ordinateur

| Chemin | Contenu | Écrit par |
|---|---|---|
| `/run/pixodrome.lock` | une seule action à la fois | assistant root |
| `/run/pixodrome-restart.json` | un redémarrage est attendu, ou une demande attend l'écran MOK | assistant root |
| `/run/pixodrome-next-kernel` | noyau choisi par Pixodrome, que le prochain démarrage lancera : d'ici là, DNF ne retire aucun ancien noyau | `system/pixodrome-default-kernel` |
| `/run/pixodrome-signing.lock` | une seule signature de noyau à la fois. Réservé à root : un verrou sur `/boot`, que tous peuvent lire, retiendrait la signature | `system/96-pixodrome-sign.install` |
| `/var/log/pixodrome/` | un journal par action, et ceux de la compilation du module NVIDIA | assistant root |
| `/var/lib/pixodrome/update.json` | dernière mise à jour armée | assistant root |
| `/var/lib/pixodrome/held-back` | noyau ou pilote laissé de côté par cette mise à jour | `system/pixodrome-module-build` |
| `/var/lib/pixodrome/module` | dossier de travail où le module NVIDIA est compilé | `system/pixodrome-module-build` |
| `/var/tmp/pixodrome-module.*` | en place de `/tmp`, trop petit, pendant cette compilation | `system/pixodrome-module-build` |
| `/var/lib/pixodrome/driver-not-built` | noyaux pour lesquels ce pilote ne se compile pas | `system/pixodrome-module-build`, `system/pixodrome-driver-kernel` |
| `/var/lib/pixodrome/driver-kernel` | noyau mis par défaut à la place de celui en cours, faute de module | `system/pixodrome-driver-kernel` |
| `/var/lib/pixodrome/waiting-kernel` | noyau qui attend son module NVIDIA, et celui qui démarre par défaut en attendant | `system/pixodrome-default-kernel` |
| `/etc/dnf/repos.override.d/50-pixodrome-archive.repo` | ferme l'archive de Fedora avant qu'elle arrive | `system/pixodrome-fedora-kernel` |
| `/var/lib/pixodrome/nvidia-signed` | le pilote signé par Universal Blue, et son noyau | `system/pixodrome-nvidia-signed` |
| `/var/lib/pixodrome/personal-key.pem` | partie publique de l'ancienne clé personnelle | une version d'avant le 29/12/2026 ; plus rien ne l'écrit |
| `/var/lib/pixodrome/local-key.der` | certificat de la clé locale, enrôlée ou non | `system/pixodrome-local-key` |
| `/var/lib/pixodrome/former-local-key.der` | certificat de l'ancienne, tant qu'elle est enrôlée | `system/pixodrome-local-key` |
| `/var/lib/pixodrome/no-local-key` | vide : `akmods` n'a pas de clé à lui | `system/pixodrome-local-key` |
| `/var/lib/pixodrome/eac-boot-entry` | l'entrée EAC est en place | `system/97-pixodrome-eac.install` |
| `/var/lib/pixodrome/eac-boot-entry-blocked` | pourquoi l'entrée EAC manque | `system/97-pixodrome-eac.install` |
| `/etc/modules-load.d/pixodrome-camera.conf`, `/etc/modprobe.d/pixodrome-camera.conf` | chargement et réglages de la caméra virtuelle d'OBS Studio, avec un noyau CachyOS seulement | `system/pixodrome-camera` |
| `/var/lib/pixodrome/camera` | le noyau par défaut, le dernier noyau et la clé locale que `install` a vus : la caméra virtuelle ne revient d'office que s'ils changent | `system/pixodrome-camera` |
| `~/.local/share/pixodrome/prepared-*` | ce qui est sorti d'un fichier téléchargé pour lire sa licence, le temps d'une application. `prepared-davinci-resolve` : une copie de Resolve pas encore finie, ou qui part ; un reste est retiré à l'application suivante | session de l'utilisateur, `crates/application/src/prepared.rs`, `system/pixodrome-davinci-resolve` |
| `~/.local/share/pixodrome/davinci-resolve` | le logiciel, tel que son éditeur l'a fait (`resolve/`), le programme qui l'ouvre (`launcher`), son icône, la licence acceptée, et ce que la dernière installation a copié ou non des projets, pour le bilan (`copy.txt`) | session de l'utilisateur, `system/pixodrome-davinci-resolve` |
| `~/.local/share/pixodrome/davinci-resolve-projects` | la seule copie des projets, faite avant qu'une autre version puisse les ouvrir : à une mise à jour, ou à une réinstallation. Reste après la désinstallation | le même |
| `~/.local/share/applications/pixodrome-davinci-resolve.desktop` | son entrée de menu | le même |
| `~/.local/share/DaVinciResolve/Added LUTs` | les tables de couleurs que l'utilisateur avait ajoutées, à la désinstallation ; elles ne servent qu'à une réinstallation. À une mise à jour, seulement celle dont la nouvelle version a déjà le nom | le même |
| `~/.local/state/pixodrome/` | choix à reprendre (`resume.json`), noyau Fedora choisi par défaut (`fedora-kernel`), copies des journaux | session de l'utilisateur |

Installés par le paquet `pixodrome` : les scripts de `system/` et les deux programmes root dans `/usr/libexec/pixodrome/`, le catalogue et les clés dans `/usr/share/pixodrome/`. Le paquet `pixodrome-converter` n'installe que sa commande, dans `/usr/bin`, et ses licences.

## Ce qui change ensemble

### Une modification ou un reste

1. L'en-tête de `modifications.toml` explique chaque champ. Modèle d'un Flatpak décoché au départ : `refine` ; d'un logiciel : `steam`, `obs-studio` pour un Flatpak et ses greffons, ou `epic-games` s'il ne touche qu'au dossier personnel et qu'il faut télécharger son fichier, ou `davinci-resolve` si ce fichier contient aussi une licence et qu'il faut des paquets, ou `pixodrome-converter` s'il en accompagne un autre, avec `category = "software"`, que le plan montre à part, et ses champs de désinstallation, obligatoires. Garder une ligne `desktops` si l'application ne sert qu'à GNOME ou à KDE : sans elle, elle est proposée partout, même dans un autre bureau ou sans bureau.
2. Vérifier que le paquet existe sur chaque Fedora : `dnf repoquery … < /dev/null` (sans quoi DNF peut attendre une réponse sans fin), ou `flatpak remote-info flathub ID`.
3. Ajouter un cas à `crates/engine/tests/real_catalogue.rs` si la modification dépend de la machine ou d'une autre.
4. Pour un logiciel : son cas dans `each_software_is_uninstalled_only_once_installed_and_closed` (`crates/engine/tests/real_catalogue.rs`) et dans `each_software_says_where_the_data_of_the_user_are`, juste après, et dans `tests/containers/uninstall.sh`, qui l'installe, le désinstalle, et compare les paquets et les données. Un fichier ou un dossier que les commandes de désinstallation effacent elles-mêmes va dans `uninstall_erases`. Un effet que l'utilisateur ne devinerait pas va dans `uninstall_notices`.
5. Lancer `tests/containers/leftovers.sh` si ses commandes remplacent ou retirent un paquet : il affiche ce qui va dans `removes`. Le cas `flathub` n'essaie que le dépôt ; `obs_studio` installe de vrais Flatpaks, comme `tests/containers/uninstall.sh`.

### Un noyau CachyOS ou une série de cartes NVIDIA

Le catalogue dit comment installer, la décision dit quand. Aucun champ du catalogue ne porte de règle sur le noyau, le pilote ou la clé : seulement `role`, le nom de l'étape. Un ancien champ (`unsigned_kernel`, `replaces`…) est refusé au chargement.

1. **Un exemple d'abord**, dans `crates/engine/src/decision/examples.rs` : ce que cet ordinateur doit recevoir.
2. **Le nom de l'étape** : une valeur de `Variant` ou de `Series` dans `crates/engine/src/decision.rs`, et un `Role` par entrée dans `role.rs`, qui dit aussi quelle clé la signe et ce qu'elle annule. Le compilateur réclame ensuite chaque endroit qui doit en décider, dans `decision/decide/steps.rs` et, écrit à part, dans `decision/check.rs`.
3. **Ce que le compilateur ne voit pas** : les listes écrites à la main. `grep -rnE '\[(Series|Variant)::' crates/engine/src` les montre, preuve comprise : une série absente de `decision/proof/computers.rs` n'est jamais vérifiée.
4. **L'entrée du catalogue**, avec son `role`. Chaque rôle doit avoir une entrée, une seule. Sa clé est plus haut dans le fichier, et ce qui l'exclut (`when`, `when_none`, `conflicts`) reste dans l'entrée.
5. **Les tests** : le modèle de `crates/engine/tests/real_catalogue.rs`, qui redit les règles sans lire celles du moteur (`keys`, `lift`, `undoes`), et `the_real_catalogue_goes_along_with_its_roles` dans `crates/engine/tests/catalogue.rs`. Puis les 24 graines ([Tests](#tests)), et `tests/containers/leftovers.sh`.

Une série demande aussi ses listes de cartes, ses scripts et ses phrases : [Que changer quand NVIDIA crée une nouvelle série ?](../documentations/nvidia.md#que-changer-quand-nvidia-crée-une-nouvelle-série-). Pour un noyau, ce qu'il doit accepter : `documentations/noyaux.md`.

### Une détection

`crates/engine/src/detections/` et l'énumération de `crates/engine/src/detections.rs`, puis sa place dans `crates/cli/src/json.rs` et `text.rs`, et dans `docs/plan-json.md`. Une réponse illisible est « indéterminée », jamais « non ».

### Un avertissement ou un code du plan

1. `Warning` dans `crates/engine/src/plan.rs`, émis par le fichier qui décide, souvent `resolution.rs`.
2. `crates/cli/src/json.rs` et la phrase dans `crates/cli/src/text.rs` : le compilateur les réclame.
3. Son étiquette dans `text.rs` : sans l'ajouter à la liste « Information », il s'affiche comme « Warning », et **le compilateur ne dit rien**.
4. `crates/application/src/next_steps.rs`, puis `Remaining` dans `crates/application/src/flow/end.rs`, s'il doit revenir après l'application. Chaque interface ne compile alors plus tant qu'elle ne le montre pas.
5. `crates/cli/tests/json.rs`, `crates/cli/tests/command.rs` pour le texte affiché, et `docs/plan-json.md`. `format` n'augmente pas pour un nouveau code.

### Une question sur la fin, les choix retenus ou le redémarrage

Elle s'écrit dans le parcours (`crates/application/src/flow/`), jamais dans une interface.

1. **Où** : la fin, `Question` et `Answers` dans `end.rs` ; le code MOK, `CodeAdvice` dans `code.rs` ; ce que devient une reprise, `resume.rs` ; une nouvelle raison de redémarrer, `RestartReason` dans `restart.rs`. Une réponse dangereuse est refusée avec sa raison : `RestartRefusal`, dans `end.rs`.
2. **Un test** dans `crates/application/tests/flow/`, qui appelle le parcours comme le ferait une fenêtre.
3. **Les phrases et la lecture de la réponse** dans chaque interface : `finish` et `write_remaining` dans `crates/cli/src/apply.rs`, `restart.rs`, `resume.rs`. Le compilateur réclame une question ou un élément nouveau ; il ne dit rien pour une raison de redémarrer.
4. [`evenements-json.md`](evenements-json.md#après-le-bilan) et [`interface-parcours.md`](../documentations/interface-parcours.md), avec la réponse par défaut.

### Une étape des préalables

L'interface appelle `Preliminaries::next_step`, montre l'étape, donne la réponse si l'étape en attend une, et recommence jusqu'à `Ready`, `NothingToApply` ou `Stopped`.

1. **Une variante de `PreliminaryStep`** dans `crates/application/src/flow/preliminaries.rs`, avec des faits et des codes. Sa documentation nomme la fonction qui reçoit la réponse, ou l'étape est seulement à montrer.
2. **Sa place** : une variante de `Stage` pour ce qui vient après elle, et `next_step`, qui dit l'ordre. Une étape montrée sans réponse laisse un `Stage` qui mène à `Stopped` : sans réponse, c'est non. Une fonction de réponse ne change le `Stage` que si c'est bien cette étape qui attend.
3. **Ce qui dure** (recherche, attente, calcul, préparation) : l'étape rend un objet que l'interface fait avancer hors de son fil, puis rend aux préalables, qui lisent le résultat dedans. Modèles : `BuildInProgress` et `waited` ; `SearchInProgress` et `searched`. Son résultat est dans une `Task` (`crates/application/src/flow/task.rs`), dont `result_of` refuse celui d'une tentative précédente.
4. **Sans personne pour répondre** (`is_attended`), l'étape est montrée, mais rien n'est attendu, retenu ni redémarré.
5. **Suffit-il encore d'avoir choisi « Appliquer » ?** `calls_for_agreement` le dit de chaque étape, et ne compile plus sans la nouvelle. Oui si elle est seulement à montrer ; non si elle demande quelque chose, ou si elle annonce ce que seul l'accord final accepte. Quand rien ne retient plus l'application, une étape mène à `updates_settled`, jamais directement à `Ready`.
6. **Un redémarrage** se donne une fois tout vérifié : par `PreliminaryStep::Restart` s'il reste à proposer, par `AgreedRestart` si l'utilisateur vient de l'accepter. Une raison de plus pour une mise à jour se range dans `RestartFor`, qui regarde d'abord si un pilote se compile. Sa raison, dans `RestartReason`, porte `#[non_exhaustive]` : aucune interface ne peut alors le demander elle-même.
7. **Un test** dans `crates/application/tests/flow/preliminaries.rs`, puis les phrases dans chaque interface : `follow`, dans `crates/cli/src/preliminaries.rs`, ne compile plus sans elles. Son `match` n'a jamais de `_`.
8. [`evenements-json.md`](evenements-json.md#les-préalables) et [`interface-parcours.md`](../documentations/interface-parcours.md#du-plan-à-la-confirmation).

### Une demande à l'assistant root

Lire d'abord l'[ADR 0002](adr/0002-assistant-root-par-identifiants.md) : des identifiants, ou une action fixe sans paramètre, jamais une commande. Modèles d'une autre action : `crates/application/src/update/helper.rs`, sans paramètre, et `crates/application/src/uninstall.rs`, avec des identifiants.

L'assistant refuse **avant** la première commande, dans cet ordre :

1. `forget_inherited` : rien de la session ne survit dans le processus root.
2. `leave_session` : le processus passe dans sa propre unité systemd. Un échec n'arrête rien, et l'interface le dit (`session-not-left`).
3. `authorise` : l'utilisateur vient de `pkexec`, et une seule action tourne à la fois.
4. `publish_local_key` : le certificat de la clé locale est publié, pour le plan suivant. Un échec n'arrête rien : la liste est jugée avec la clé d'`akmods`, pas avec cette copie. Si la liste est refusée et que cette étape a changé ce que le plan savait, le refus dit aussi de relancer (`run-again`).
5. Une nouvelle analyse de la machine et de ses bureaux installés, et le jugement de la liste (`request.rs`). Une étape qui n'a que des commandes de session est refusée.
6. Pour une désinstallation : aucune mise à jour programmée. Pour une application : aucune mise à jour programmée, de qui que ce soit, sauf pour réparer le module NVIDIA. Pour une mise à jour préalable : aucune de PackageKit, d'un outil inconnu ou pour changer de version de Fedora ; elle remplace les autres.
7. Le contrôle DNF bloque vraiment (`Control::blocks`).
8. Le journal s'ouvre, en dernier : une liste refusée n'en a pas.

L'aiguillage est dans `helper::run` (`crates/application/src/helper.rs`), le côté interface dans `crates/application/src/update/session.rs`. Compléter `docs/evenements-json.md`, « Lancer l'assistant » et « Refus ». Une demande avec un paramètre contredit l'ADR 0002 : la décision revient au mainteneur.

Tests : `crates/application/tests/refusals.rs`, `root_system.rs`, `update.rs`. Droits : `packaging/io.github.chevek.pixodrome.policy`.

### Un événement de l'assistant

`crates/application/src/event.rs`, `crates/application/tests/events.rs` et `docs/evenements-json.md`.

Un nouveau code : sa variante, avant `Other`, puis sa phrase dans `crates/cli/src/`, que le compilateur réclame. Une nouvelle énumération a aussi sa variante `Other`, pour une interface plus ancienne que l'assistant : voir `crates/engine/src/unknown_code.rs`. Tests : `crates/cli/tests/newer_helper.rs`.

### Un script de `system/`

- Son nom est `pixodrome-…` ou finit par `.install`, sinon `shellcheck` l'oublie.
- `PIXODROME_ROOT` y désigne la fausse racine des tests. Son essai est dans `tests/*.sh`, que `tools/check.sh` lance d'office.
- Ses premières lignes disent son rôle, sinon `tools/check.sh` échoue.
- Il entre seul dans le paquet `pixodrome` ; un programme nouveau qu'il appelle demande un `Requires:` dans la première partie de `packaging/pixodrome.spec`. Essai du paquet : `tests/containers/package.sh`. Le catalogue l'appelle par `/usr/libexec/pixodrome/NOM`.

### Un format du convertisseur

- Une entrée dans la table de `crates/converter-engine/src/formats.rs` : son nom, ses codecs, son conteneur, ce qu'il accepte (taille, images par seconde), ce qu'il perd (HDR, transparence), et comment calculer sa taille. Un calcul nouveau s'ajoute à `ImageSize`, au même endroit ; si la taille dépend de ce que montre la vidéo, c'est `Varies`, et les bits par pixel de son encodeur vont dans `crates/converter-engine/src/encoder.rs`.
- La mémoire de son encodeur : une ligne dans `cost`, de `encoder.rs`, sinon il passe pour DNxHR, et comment lui dire son nombre de tâches : `at_once`, au même endroit. À mesurer en 1080p et en 4K, avec une tâche, puis de plus en plus jusqu'à ce que la durée ne baisse plus ([mesures](../documentations/recherche-convertisseur.md#mémoire)) :
  - la mémoire la plus haute et la durée, par `/usr/bin/time -f '%M %e'`, sur au moins 100 images, 180 si l'encodeur regarde loin devant lui. Toujours dans une limite : `systemd-run --user --scope -p MemoryMax=6G -p MemorySwapMax=0` ;
  - la qualité avec une tâche et avec le plus possible, aussi quand un débit maximal freine l'encodeur : elle doit rester la même.
- Une carte graphique intégrée prend sa mémoire dans celle de l'ordinateur : son encodeur se mesure de même, mais `time` ne voit pas cette part ; comparer `MemAvailable` avant et pendant.
- Les cartes graphiques qui l'écrivent : `card`, dans `formats.rs`, puis leurs réglages dans `setting` et `of_card`, de `encoder.rs`, choisis en comparant la carte au processeur par VMAF ([mesures](../documentations/recherche-convertisseur.md#carte-graphique)), et une ligne dans `tests/containers/converter-card-inside.sh`. Le pilote ne dit pas si l'image est juste : la comparer, sur plusieurs tailles et dans le vrai conteneur du fichier. `None` si aucune ne doit l'écrire.
- **Pour que l'utilisateur puisse le choisir** : avant le montage, dans `BEFORE_EDITING`, au même endroit ; après, une ligne dans `crates/converter-engine/src/other_formats.rs`. À quoi il sert, ou les appareils qu'il vise, et seulement ce qu'une source confirme : `purpose`, dans `crates/converter/src/choices.rs`.
- Le nom de ses encodeurs, tel que l'utilisateur le connaît : `codec`, dans `crates/converter/src/text.rs`. Son code, dans [convertisseur-json.md](convertisseur-json.md).
- Une nouvelle version de DaVinci Resolve lit autre chose : `crates/converter-engine/src/resolve.rs`, après la mesure notée dans [`recherche-logiciels.md`](../documentations/recherche-logiciels.md#davinci-resolve).
- Les encodeurs qu'il demande, dans la liste `CODECS` de `crates/converter/tests/harness/mod.rs`, et un test dans `crates/converter/tests/`.
- Une ligne dans `tests/containers/converter-formats.sh`, pour le vrai `ffmpeg`.
- Le format et son usage : [`recherche-convertisseur.md`](../documentations/recherche-convertisseur.md).

### Un usage d'une vidéo

- Une ligne dans la table `USES` de `crates/converter-engine/src/uses.rs` : code, nom anglais (il va dans le nom du fichier et à l'écran), format, qualité, plus grande image, débit, son, limite de taille avec le jour où elle a été lue, et si une carte graphique le convertit au départ. Corriger un usage ne touche que cette table.
- Son code dans l'aide de la commande (`USAGE`, `crates/converter/src/arguments.rs`) et dans [convertisseur-json.md](convertisseur-json.md#usages).
- Une ligne dans `uses`, de `tests/containers/converter-formats.sh`.
- Ses réglages et leur source, avec la date : [`recherche-convertisseur.md`](../documentations/recherche-convertisseur.md#après-le-montage-par-usage).

### Une nouvelle interface

Celle de Pixodrome et celle du convertisseur suivent les mêmes étapes, chacune dans son paquet ([ADR 0001](adr/0001-moteur-commun-deux-interfaces-natives.md)).

- Son crate dans `members` de `Cargo.toml`.
- Son paquet dans `packaging/pixodrome.spec`, sur le modèle de `pixodrome-converter` : `%package` et `%description` ; dans `%build`, son programme et un appel à `licences` ; `%install` ; `%files`. C'est l'interface qui demande le programme qu'elle ouvre, jamais l'inverse.
- Les scripts d'essai cherchent le paquet principal par `pixodrome-[0-9]*.rpm`, pour ne pas prendre les autres. Essai d'un paquet à part : `tests/containers/converter-package.sh` ; `serve_packages`, dans `tests/containers/common.sh`, fait des paquets construits un dépôt du conteneur.
- Ses bibliothèques de compilation dans `BuildRequires`, et partout où le projet est compilé : `packaging/build-rpm.sh`, `.github/workflows/checks.yml`.
- Les phrases et les styles de `crates/cli` sont privés : décider dans la spec où va ce qui est partagé.
- Elle mène le [parcours](evenements-json.md#les-préalables) : chaque `match` sur ses listes fermées, sans `_`, dit ce qui reste à montrer. Ce qui dure s'appelle hors du fil de l'écran ; ce document dit quoi, appel par appel.

### Une version de Fedora, ajoutée ou retirée

Une version est retirée à sa fin de vie officielle (décision du mainteneur, 28/12/2026) : Fedora 44, prévue le 02/06/2027 au [calendrier](https://fedorapeople.org/groups/schedule/f-44/f-44-key-tasks.html), date qui suit la sortie de Fedora 46 et peut bouger. Un Pixodrome déjà installé cesse de lui-même, 30 jours après la date écrite sur l'ordinateur (`crates/engine/src/end_of_life.rs`). Une version est ajoutée quand les essais y ont réussi et que les dépôts sont prêts ; le reste des décisions du 30/12/2026, pas encore codées, est dans la [feuille de route](feuille-de-route.md), étape 6.

- **Code :** `SUPPORTED_FEDORA` dans `crates/engine/src/analysis.rs`. `crates/engine/tests/analysis.rs`, `crates/application/tests/` et `crates/cli/tests/` attendent le refus de la version suivante (`version-too-recent`) et de la précédente, et citent les versions acceptées.
- **Montée de version :** `tests/containers/release-upgrade.sh` lit `SUPPORTED_FEDORA` et essaie de lui-même, ici et chaque nuit, la montée vers une version ajoutée. Le lancer avant de l'accepter vraiment.
- **Essais :** les versions des autres `tests/containers/*.sh`, `tests/containers-common.sh`, `tests/vm/machine.sh`, `tests/vm-machine.sh` et `.github/workflows/`.
- **RPM :** `packaging/build-rpm.sh` construit sur la plus ancienne version acceptée.
- **À vérifier dehors :** chaque paquet et chaque dépôt du catalogue avec `dnf repoquery` (Terra, RPM Fusion, les COPR), les images `akmods-nvidia-*:main-VERSION` d'Universal Blue, la clé de Fedora qui signe le noyau (`fedora_key` dans `system/pixodrome-nvidia-signed`, et `crates/engine/src/detections/mok.rs`).
- **Documents :** `grep -nE '44 (et|ni|and|or) (Fedora )?45|44.{1,2}45' AGENTS.md README*.md docs/*.md tests/*/README.md`. Dans `documentations/`, les constats datés valent pour la version essayée : ne pas les changer.

## Tests

- Moteur : `crates/engine/tests/`, avec l'ordinateur simulé `fake_machine`. Un petit catalogue de test qui parle du noyau, du pilote ou de la clé donne leurs rôles avec `with_roles` (`fake_machine/roles.rs`). Le vrai catalogue y passe sur beaucoup de machines, dans `real_catalogue.rs`.
  - `tools/check.sh` tire toujours les mêmes machines. Après un changement du moteur ou des règles du catalogue, en essayer d'autres, une à deux minutes pour 24 graines :

    ```sh
    PIXODROME_SEEDS=1-24 cargo test --locked --release -p pixodrome-engine --test real_catalogue respects_every_rule
    ```

    À la fin, la liste des cas en échec, comme `7:1934:3` (graine, machine, choix). `PIXODROME_SEEDS=7:1934:3` n'en refait qu'un, en moins d'une seconde une fois compilé ; `PIXODROME_SEEDS=7`, toute la graine. `usual:…` est un cas du tirage de `tools/check.sh`. Chercher qui a tort, le code ou le modèle du test, avant de changer l'un ou l'autre, puis ajouter un test fixe, qui ne dépend d'aucune graine.
  - Chaque nuit, GitHub essaie 40 graines neuves (`.github/workflows/random-machines.yml`). Après un échec, il reprend les mêmes jusqu'à ce qu'elles réussissent (`tools/next-seeds.sh`). Le journal nomme chaque cas : `gh run view NUMERO --log-failed | grep 'This was the case'`. Le rejouer ici, sur le commit de cette nuit-là si `main` a changé depuis : une modification du test ou du catalogue peut donner d'autres machines à la même graine.
- Application et commande : `crates/application/tests/` et `crates/cli/tests/`, avec `fake_computer`, qui simule aussi les commandes. `crates/cli/tests/harness` lance `apply` de bout en bout avec le vrai assistant.
  - Un test de la bibliothèque choisit qui demande (`fake_computer/askers.rs`) : `ask_root`, n'importe quel programme, sans le parcours, pour prouver que **root refuse de lui-même** ; `apply`, une interface, par le parcours, qui accepte tout.
  - Une fausse commande DNF qui n'a rien à installer s'écrit `Execution::succeeds().transaction(&[])`. Sans `transaction`, rien n'a été calculé, et l'application le juge en échec.
  - Les tests de `pixodrome-cli` ne voient pas une phrase perdue. Après un changement qui ne doit rien changer à l'écran, ou pour voir tout ce qu'il y change : `tools/compare-output.sh`, moins d'une minute. Il compare ce que chaque test d'`apply` montre et exécute, avant et après. `--with FICHIER.rs` ajoute aux deux versions des situations qu'aucun test n'a.
- Convertisseur : `crates/converter/tests/`, la commande entière, avec `tests/fake-ffmpeg` à la place de `ffmpeg` et de `ffprobe`. Il décrit la vidéo voulue, note ce qui lui est demandé, et échoue sur commande. Après chaque lancement, `harness` vérifie que les fichiers déjà là sont intacts et qu'aucun fichier provisoire ne reste. Un arrêt ou un blocage s'essaie dans `stopping.rs` : le test attend un fichier que le faux `ffmpeg` écrit, puis agit ; un faux `ffmpeg` qui va se bloquer écrit son numéro dans le fichier `PIXODROME_CONVERTER_BLOCKED`, et lui seul n'est attendu qu'une demi-seconde : un ordinateur lent ne change rien. L'ordinateur est faux lui aussi : `harness` fixe sa mémoire, ses processeurs et la place libre (`PIXODROME_CONVERTER_COMPUTER`, le dossier de ses fichiers système, `PIXODROME_CONVERTER_PROCESSORS` et `PIXODROME_CONVERTER_FREE_SPACE`). Ses cartes graphiques aussi, avec ce que leur pilote accepte : `Bench::card`, dans `card.rs`. Le vrai `ffmpeg` : `tests/containers/converter.sh`, chaque nuit ; une vraie carte graphique : `tests/containers/converter-card.sh`, à la main ; le vrai DaVinci Resolve : `tools/resolve.sh import`, à la main.
- Un script de `system/` : `tests/*.sh`.
- Vraies commandes : `tests/containers/README.md`. Vraie session et vrai démarrage : `tests/vm/`.
- Le vrai DaVinci Resolve, installé par Pixodrome puis ouvert et piloté dans un conteneur : `tools/resolve.sh`, [mode d'emploi](../tools/resolve/README.md). À la main seulement : il faut son fichier, que le dépôt ne peut pas contenir.

## Garder cette carte à jour

`tests/documentation.sh`, lancé par `tools/check.sh`, échoue si un lien ou un chemin cité dans un document n'existe plus, si un commentaire nomme un document disparu, si un fichier source ne dit pas son rôle, si la table des fichiers écrits ne correspond plus au code (`/run` et `/var/lib` seulement), ou si l'en-tête de `modifications.toml` n'explique pas un champ ou une catégorie.

`tests/decision-map.sh` interroge le moteur sur des ordinateurs simulés (`crates/cli/examples/decision-map.rs`), et échoue si un seul plan change sans que `docs/decisions-materiel.md` suive, ou si un nom du code n'y a pas de définition : corriger `tools/decision-map/words.toml`, puis lancer `tools/decision-map.py`. Une nouvelle différence entre ordinateurs, que le moteur se met à voir, s'ajoute à la main dans `AXES` de cet exemple.

Les règles des agents ont leur propre filet :

- `.claude/hooks/judge-command.py` juge chaque commande de Claude Code avant son lancement ; ses cas sont dans `tests/agent-hooks.sh`.
- `.claude/hooks/old-temporary-files.sh` signale, au début d'une session, ce que les précédentes ont laissé en mémoire dans `/tmp`.
- `tools/check.sh` note dans `.git/checked-trees` le contenu qui a réussi ; ce hook ne laisse fusionner que lui, une fois réuni à `main`, et si aucun contrôle GitHub déjà terminé de la PR n'a échoué. Si celui du dernier commit tourne encore, le précédent de la branche compte. `gh pr ready` suit la même règle.
- `tools/private-details.py` cherche ce qui décrit l'ordinateur du mainteneur dans les fichiers, les commits, les tickets et les PR.

`tests/documentation.sh` ne juge pas le sens : « Où chercher » et « Ce qui change ensemble » se corrigent dans la PR qui déplace un rôle.
