# Le plan en JSON

`pixodrome-cli plan --json` écrit le plan complet sur la sortie standard, à partir du même plan que le texte. Les codes et leurs paramètres remplacent les phrases : chaque interface les traduit. La source est `crates/cli/src/json.rs`, et `crates/cli/tests/json.rs` fixe le format.

## Résultat

`format` vaut 1. Il augmente quand un programme existant ne comprendrait plus le JSON ; un champ ou un code ajouté ne l'augmente pas, donc prévoir un affichage pour un code inconnu.

| `result` | Code de sortie | Contenu |
|---|---|---|
| `plan` | 0 | le plan |
| `unsupported-machine` | 3 | `errors` |
| `impossible-choices` | 4, ou 2 si l'identifiant est inconnu ou la modification indispensable | `errors` |
| `invalid-catalogue` | 5 | `errors` |

Une ligne de commande mal écrite reste en texte sur la sortie d'erreur, avec le code 2 et sans JSON.

## Plan

- `fedora`, `desktop` (`gnome` ou `kde`).
- `brand` : famille d'ordinateurs dont les menus du firmware sont documentés, pour montrer le chemin exact vers le Setup Mode : `asus-desktop`, `asus-laptop`, `msi-desktop`, `gigabyte-desktop`, `thinkpad` ou `framework-laptop`. `null` si la marque est inconnue, illisible, ou si ses menus ne sont pas documentés : montrer alors la consigne générale, comme pour un code inconnu. Les chemins sont dans `documentations/secure-boot-eac.md`.
- `detections` : chaque détection, sous son nom du catalogue, vaut `yes`, `no` ou `undetermined`. En Setup Mode, `secure-boot` vaut `no` et `setup-mode` vaut `yes` ; `requires_if_secure_boot` s'applique alors aussi.
- `warnings` : à montrer avant le plan.
- `retained` : modifications retenues, **dans l'ordre d'application**.
- `excluded` : modifications écartées, dans l'ordre du catalogue. Une modification `on_demand` dont rien n'a besoin n'apparaît pas.
- `leftovers` : restes trouvés sur la machine, ou dont la présence est indéterminée, dans l'ordre du catalogue. Un reste absent n'y figure pas ; la liste est vide sur une machine neuve.

Une modification reprend les champs du catalogue (`id`, `mode`, `title`, `windows`, `notice`, `guided`, `requires`, `summary` : une phrase en anglais qui dit ce que font toutes ses commandes, `commands` en root, `removes` : les paquets que ces commandes peuvent retirer, une `*` finale remplaçant la fin du nom, `user_commands` dans la session, `takes_effect` : `restart` ou `new-session` si l'effet attend un redémarrage ou la prochaine session, `null` sinon…), avec en plus :

- `reason` : pourquoi elle est retenue ou écartée ; pour une modification écartée, la raison principale ;
- `other_reasons`, écartée seulement : toutes les autres raisons, avec les mêmes codes. Liste souvent vide. À montrer aussi : corriger la première ne suffirait pas ;
- une modification **mise de côté** est dans `excluded`, avec la raison `awaiting-setup-mode` (`key`) et `other_reasons` vide. Elle serait retenue si le firmware était en Setup Mode. Ni échec, ni refus : à montrer à part. Une autre peut être écartée au profit d'une modification mise de côté (`other-choice`, `incompatible`). Celle qui est déjà faite n'est pas mise de côté : elle reste dans `retained`, parfois sans son prérequis ;
- `state` : son état. `null` si elle ne convient pas à la machine et n'exclut aucune modification qui lui convient : elle n'est alors pas vérifiée ;
- `to_run` : si ses commandes seraient exécutées. Une modification déjà faite garde ses commandes, mais `to_run` vaut `false`.

Un reste reprend `id`, `title` et `explanation` du catalogue, sans dire d'où il vient, avec en plus :

- `outcome` : ce qu'il devient. Avec une modification dans `by`, `replaced` ne vaut que si elle est retenue et à exécuter. `replaced-if-present` et `uncertain` ne disent pas que le reste demeure : à montrer comme tels ;
- `summary` : une phrase en anglais qui dit ce que font ses propres commandes, ou `null` s'il n'en a pas ;
- `commands` : ses propres commandes, à exécuter en root, ou `null` s'il n'en a pas ;
- `removes` : les paquets que ces commandes peuvent retirer, ou `null` ;
- `to_run` : si ces commandes seraient exécutées, après celles des modifications retenues. L'utilisateur les refuse par l'`id` du reste, comme une modification. Celles qui retirent un reste échouent d'elles-mêmes, sans rien changer, si un autre paquet en a besoin ;
- `reason` : pourquoi. Pour un reste indéterminé, `code` vaut `undetermined` : ses propres commandes ne sont jamais exécutées, mais celles d'une modification retenue le remplacent s'il est là. `reason.reason` dit pourquoi sa vérification n'a pas répondu, avec les codes de `state.reason`.

## Codes

Chaque code est dans `code`, avec ses paramètres à côté.

| Où | Codes |
|---|---|
| `warnings` | `restart-expected` (`modifications`, `unfinished`, `mok_screen`) : des applications précédentes attendent un redémarrage, qui n'a pas eu lieu. `modifications` : celles qui l'attendent. `unfinished` : celles dont ce démarrage a besoin et qui n'ont pas abouti ; déconseiller de redémarrer si la liste n'est pas vide. `mok_screen` : ce qui attend l'écran MOK, comme dans le bilan (`evenements-json.md`), ou `null` ; le code n'est pas connu. Ne pas proposer le redémarrage d'après ce seul code : `NextSteps` vérifie aussi les pilotes en cours de compilation ; `setup-mode-needed` (`key`, `dependents`) : Secure Boot est actif, et cette clé ne peut être enrôlée qu'en Setup Mode. Elle est mise de côté avec `dependents`, dans l'ordre d'application. Expliquer l'étape, avec le chemin de `brand` s'il existe, juste avant de proposer de redémarrer dans les réglages du firmware ; `risky-setup-mode-avoided` (`key`, `dependents`) : ordinateur Dell ou Alienware, dont certains modèles ne démarrent plus une fois leurs clés Secure Boot effacées. La clé est écartée avec `dependents`, sauf si l'utilisateur l'ajoute elle-même. Expliquer le risque, et ne pas inviter à passer en Setup Mode ; `risky-setup-mode` (`key`) : même risque, mais l'utilisateur a ajouté cette clé. Vient juste avant `setup-mode-needed`, et est à rappeler avec les étapes vers le Setup Mode ; `turn-secure-boot-back-on` (`key`) : le firmware est en Setup Mode, donc Secure Boot est inactif, à réactiver après l'application. `key` est la clé personnelle, retenue ou déjà faite ; `null` si ce plan n'en a pas : il faut alors d'abord restaurer les clés d'usine. À rappeler aussi dans le bilan ; `nvidia-too-old` ; `nvidia-two-series` : deux cartes de séries différentes, un seul pilote possible ; `nvidia-free-driver` ; `nvidia-key-missing` (`driver`, `keys`) : ce pilote est appliqué, mais Secure Boot est actif et aucune de ces clés, dont une seule suffit, n'est enrôlée. La carte ne peut pas s'en servir. Jamais si une réponse manque ; `applied-incompatible` (`applied`, `with`) ; `applied-kept` (`id`) : appliquée, impossible à retenir, et laissée en place ; `leftover-incompatible` (`leftover`, `with`) : ce reste est là, et incompatible avec des modifications retenues à la demande de l'utilisateur ; `unsupported-replacement` (`leftover`, `by`) : ce reste est là, ou peut-être, et les commandes de cette modification retenue ne sont pas faites pour le remplacer. Elles peuvent échouer ou laisser les deux ; `applied-incompatible-leftover` (`applied`, `leftovers`) : appliquée, écartée car incompatible avec ces restes, et laissée en place ; `applied-refused` (`id`) |
| `reason`, retenue | `essential` ; `useful-to-everyone` ; `selected-by-default` ; `already-applied` ; `preferred-with` (`detections`) ; `first-of-group` ; `chosen` ; `required-by` (`choice`) ; `needed-by` (`modifications`) : ces modifications retenues en ont besoin, elle ne vient pas d'elle-même ; `made-for-desktop` (`desktop`) ; `detected` (`detections`) |
| `reason` et `other_reasons`, écartée | `other-desktop` (`desktops`) ; `not-detected`, `none-detected`, `ruled-out`, `undetermined` (`detections`). `ruled-out` a parfois `lifted_by` : si l'utilisateur ajoute quand même la modification, celle que nomme `lifted_by` vient avec elle et met fin à ces détections. À proposer comme un choix, jamais d'office ; `awaiting-setup-mode` (`key`) : mise de côté, voir plus haut ; `risky-setup-mode` (`key`) : elle est cette clé ou en dépend, et le Setup Mode est risqué sur cet ordinateur, voir `risky-setup-mode-avoided`. Toujours seule raison ; ajouter `key` la lève, pas ajouter la modification qui en dépend ; `not-selected` ; `not-required` ; `refused` ; `other-choice` (`retained`) ; `no-substitute` (`preselected`) ; `other-applied` (`applied`) : une autre du groupe est en place, seul l'utilisateur peut la remplacer ; `leftover-in-place` (`leftover`) : ce reste tient la place du groupe, ou peut-être si sa présence est indéterminée, et seul l'utilisateur peut le remplacer ; `unsupported-replacement` (`leftover`) : de même, mais cette modification ne sait pas encore le remplacer, donc ne pas la proposer ; `incompatible` (`with`) ; `leftover-incompatible` (`leftovers`) : incompatible avec ces restes, trouvés ou indéterminés, sauf si l'utilisateur l'ajoute ; `missing-prerequisites` (`missing`) ; `no-alternative-prerequisite` (`candidates`) |
| `state` | `to-do` ; `done` ; `update-available` ; `undetermined` (`reason`) |
| `state.reason` | `not-checked` ; `needs-root` ; `missing-tool` (`tool`) ; `timed-out` ; `network-unavailable`, `update-unknown` : appliquée, mais sans savoir si une mise à jour existe ; `check-not-run` : la vérification n'a pas pu s'exécuter |
| `outcome` d'un reste | `replaced` (`by`) : les commandes de cette modification le remplacent, ou les siennes si `by` vaut `null`. Ses incompatibilités ne comptent plus s'il est remplacé par une modification que l'utilisateur a ajoutée ; `removed` : ses propres commandes le retirent ; `replaced-if-present` (`by`) : présence indéterminée, et les commandes de cette modification le remplacent s'il est là ; `uncertain` (`by`) : cette modification de son groupe serait appliquée, mais ses commandes ne sont pas faites pour le remplacer ; `left-in-place` |
| `reason` d'un reste | `replacement-to-run`, pour `replaced` avec `by` ; `unsupported-replacement`, pour `uncertain` quand le reste est trouvé ; `own-commands-to-run` (`absent`), pour ses propres commandes : `absent` donne les détections dont l'absence les permet, liste parfois vide ; `only-reported` : trouvé, et seulement signalé ; `only-on-request` (`candidates`) : trouvé, et remplacé seulement si l'utilisateur ajoute une de ces modifications. Une fois l'une d'elles ajoutée, `replaced` la nomme dans `by` si ses commandes le remplacent ; `replacement-excluded` (`by`, `reason`) : la modification qui le remplacerait n'est pas retenue, et `reason` est sa raison principale, avec les codes d'une modification écartée ; `replacement-done` (`by`) : cette modification est déjà faite, ses commandes ne sont pas à exécuter ; `repository-kept-whole` (`repository`) : trouvé, et Pixodrome ne limite pas ce dépôt, car un filtre bloquerait ses mises à jour ; `repository-perhaps-filtered` (`repository`, `by`) : trouvé, mais un filtre de Pixodrome est peut-être déjà posé sur ce dépôt. Seule cette modification le retire, et elle n'est pas retenue ; `refused` : l'utilisateur a refusé ses propres commandes ; `ruled-out`, `undetermined-detections` (`detections`) : la machine peut s'en servir, car ces détections répondent oui, ou n'ont pas de réponse ; `undetermined` (`reason`) |
| `errors`, machine | `not-fedora`, `unsupported-version` (`found`, `supported`) ; `fedora-atomic` ; `unsupported-desktop` (`found`) ; `no-desktop` ; `unreadable` (`path`) |
| `errors`, choix | `unknown`, `essential-refused`, `added-and-refused` (`id`) ; `unknown` vaut aussi pour refuser un reste sans commandes propres, ou pour ajouter un reste ; `prerequisite-refused` (`choice`, `prerequisite`) ; `incompatible` (`choices`, et `conflict` : les modifications en conflit, dans le même ordre) |
| `errors`, catalogue | `unreadable` (`cause` : `not-found`, `permission-denied`, `other`) ; `syntax` (`line`, `column`) ; et, avec `modification` (`null` pour le fichier entier ou un reste) et, pour un reste seulement, `leftover` : `unknown-format` (`found`), `unknown-field`, `missing-field`, `invalid-value` (`field`), `duplicate-id`, `unknown-reference`, `prerequisite-below`, `essential-needs-refusable` (`field`, `id`), `one-sided-conflict` (`id`), `not-an-alternative` (`id`) : `prefers` nomme une modification absente de `requires_any` et de `requires_if_secure_boot`, `cannot-lift` (`id`) : `ruled_out_unless` nomme une modification qui ne peut pas lever l'exclusion, `missing-default`, `misplaced-default`, `default-when-without-choice`, `check-pending-without-restart` : `check_pending` sans `takes_effect = "restart"`, `needed-to-start-without-restart` : `needed_to_start` sans `takes_effect = "restart"`, `check-extensions-off-without-user-commands` : `check_extensions_off` sans `user_commands`, `several-outcomes` (`fields`) : un reste a plusieurs champs qui décident de son issue, un seul est permis ; `invalid-package-name` (`name`) : `removes` contient autre chose qu'un nom de paquet, ou que ses premières lettres, trois au moins, suivies de `*` ; `outside-group` (`field`, `id`) : cette modification n'est pas du groupe `choice` du reste |

## Données personnelles

Le JSON ne contient ni nom d'utilisateur, ni nom de machine, ni numéro de série. Ce qui vient d'un texte libre est donc filtré :

- le chemin du catalogue et les messages d'erreur n'y sont jamais ;
- `leftovers` ne cite que des restes décrits dans le catalogue, jamais une liste des paquets installés ;
- `tool` vaut `null` si la vérification du catalogue ne nomme pas cet outil ;
- `found` ne cite que des bureaux connus ; pour `not-fedora` et `unsupported-version`, il vaut `null` si la valeur n'a pas la forme d'un identifiant ;
- `id` de `unknown` vaut `null` si la valeur n'a pas la forme d'un identifiant, un chemin par exemple.

Le contenu du catalogue est repris tel quel. Un catalogue personnel, donné par `--catalogue`, ne doit donc rien contenir de privé.
