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
- `brand` : famille d'ordinateurs dont les menus du firmware sont documentés, pour montrer le chemin exact vers le Setup Mode, ou vers le réglage qui réactive Secure Boot : `asus-desktop`, `asus-laptop`, `msi-desktop`, `gigabyte-desktop`, `thinkpad` ou `framework-laptop`. `null` si la marque est inconnue, illisible, ou si ses menus ne sont pas documentés : montrer alors la consigne générale, comme pour un code inconnu. Les chemins sont dans `documentations/secure-boot-eac.md`.
- `detections` : chaque détection, sous son nom du catalogue, vaut `yes`, `no` ou `undetermined`. En Setup Mode, `secure-boot` vaut `no` et `setup-mode` vaut `yes`. `personal-key` : la clé personnelle est dans la base « db » du firmware. Avec l'une de ces deux réponses, Secure Boot est à réactiver, et `requires_if_secure_boot` s'applique donc comme s'il était actif.
- `secure_boot` : ce que Secure Boot permet et empêche sur cette machine, **à montrer en premier**, avant `warnings`. `null` sans UEFI. Voir plus bas.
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
| `secure_boot`, `on` et `off` | voir « Secure Boot » |
| `warnings` | `refused-kernels` (`kernels`, `fedora_default`, `ways`, `remove_command`) : Secure Boot est actif et refuse ces noyaux installés, que ce plan ne signe pas. Voir « Noyau refusé » ; `unsigned-kernels` (`kernels`) : le plan installe ces noyaux sans que rien ne les signe, et Secure Boot est inactif. Activé plus tard, il les empêcherait de démarrer. Dire quoi faire alors : passer par « changer » dans Pixodrome, qui remet d'abord le noyau Fedora par défaut, ou, si c'est trop tard, choisir le noyau Fedora au démarrage ou désactiver Secure Boot. **À répéter dans le bilan**, `NextSteps` le donne (`unsigned_kernels`) ; `restart-expected` (`modifications`, `unfinished`, `mok_screen`) : des applications précédentes attendent un redémarrage, qui n'a pas eu lieu. `modifications` : celles qui l'attendent. `unfinished` : celles dont ce démarrage a besoin et qui n'ont pas abouti, sauf celles qu'une modification de `modifications` annule ; déconseiller de redémarrer si la liste n'est pas vide. `mok_screen` : ce qui attend l'écran MOK, comme dans le bilan (`evenements-json.md`), ou `null` ; le code n'est pas connu. Ne pas proposer le redémarrage d'après ce seul code : `NextSteps` vérifie aussi les pilotes en cours de compilation ; `setup-mode-needed` (`key`, `dependents`) : Secure Boot est actif, et cette clé ne peut être enrôlée qu'en Setup Mode. Elle est mise de côté avec `dependents`, dans l'ordre d'application. Expliquer l'étape, avec le chemin de `brand` s'il existe, juste avant de proposer de redémarrer dans les réglages du firmware, et dire de choisir « CachyOS » au retour (`usage-to-choose`) ; `risky-setup-mode-avoided` (`key`, `dependents`) : ordinateur Dell ou Alienware, dont certains modèles ne démarrent plus une fois leurs clés Secure Boot effacées. La clé est écartée avec `dependents`, sauf si l'utilisateur l'ajoute elle-même. Expliquer le risque, et ne pas inviter à passer en Setup Mode ; `risky-setup-mode` (`key`) : même risque, mais l'utilisateur a ajouté cette clé. Vient juste avant `setup-mode-needed`, et est à rappeler avec les étapes vers le Setup Mode ; `usage-to-choose` (`usages`), une information : le firmware est en Setup Mode sans clé personnelle, et l'utilisateur n'a pas dit ce qu'il veut faire. Voir « Usage en Setup Mode » ; `eac-entry-later` (`id`, `after`, `add`), une information, en Setup Mode seulement : l'entrée EAC `id` ne peut pas encore venir, à cause d'une clé MOK inconnue. `after`, dans ce plan ou une application précédente, demande de supprimer celle d'`akmods`. Dire de redémarrer, de confirmer à l'écran MOK, puis de relancer Pixodrome, qui pourra ajouter l'entrée s'il ne reste aucune clé inconnue ; les clés d'usine et Secure Boot viennent après. À rappeler dans le bilan : `NextSteps` le donne dans `firmware`. `add` : ce qu'il faut ajouter aux choix pour refaire les demandes avec un nouveau code, si celui-ci est perdu ; `turn-secure-boot-back-on` (`key`) : le firmware est en Setup Mode, donc Secure Boot est inactif, à réactiver dans ses réglages. `key` vaut `null` si ce plan n'a pas de clé personnelle : il faut alors d'abord restaurer les clés d'usine. Sinon, c'est la clé personnelle, déjà enrôlée ; celle que ce plan enrôle donne `check-secure-boot-after-restart`. À rappeler aussi dans le bilan ; `check-secure-boot-after-restart` (`key`), une information : ce plan enrôle cette clé, ou une application vient de le faire et le redémarrage est encore attendu. Il n'y a rien à faire dans le firmware pour l'instant : proposer le seul redémarrage normal, et dire de relancer Pixodrome ensuite pour vérifier ; `secure-boot-still-off` (`key`), une information : la clé est enrôlée et l'ordinateur a redémarré, mais Secure Boot est inactif. Une fois le plan appliqué, et sans `not-ready-for-secure-boot`, montrer comment réactiver Secure Boot, avec le chemin de `brand` s'il existe, dire de ne pas restaurer les clés d'usine, ce qui effacerait la clé, et proposer de redémarrer dans les réglages du firmware ; `not-ready-for-secure-boot` (`modifications`, `at_next_start`, `remove_command`) : Secure Boot refuserait de démarrer `modifications`, et ce plan n'y change rien. Vient juste avant ce qui concerne Secure Boot, qui doit attendre. `at_next_start` vaut `true` si Secure Boot est actif, ou peut se réactiver seul au prochain démarrage : ne proposer aucun redémarrage normal. Sinon, dire seulement de ne pas réactiver Secure Boot. Chaque élément a un `id`, celui d'une modification ou d'un reste, et une `reason` : `to-do`, une signature que le plan laisse de côté, à appliquer ; `incompatible`, un noyau refusé, à retirer avec `remove_command`, qui vaut `null` s'il n'y en a pas ; `other-key`, un pilote compilé ici avec une autre clé, à recompiler avec `sudo /usr/libexec/pixodrome/pixodrome-driver-key rebuild` une fois le plan appliqué. Trois autres viennent seulement avec `turn-secure-boot-back-on` ou `secure-boot-still-off`, qui mènent aux réglages du firmware : `missing-key`, un pilote installé dont la clé n'est ni enrôlée ni dans ce plan, à appliquer aussi ; `unknown-signer`, un pilote d'une autre source, dont la clé n'est pas connue : `id` est alors celui d'un reste, à remplacer par un pilote de Pixodrome ; `undetermined`, présence ou signature sans réponse ; `eac-entry-blocked` (`id`, `options`) : la dernière fois que l'**entrée EAC** devait être faite, ces options de démarrage l'ont empêchée, et une entrée existante a été retirée. `options` : leur texte exact, par exemple `iommu=off`, jamais le reste de la ligne de démarrage. `id` : la modification qui fait l'entrée, retenue quand même. Le constat peut dater : l'appliquer de nouveau le refait, et elle échoue si l'option est toujours là. **Ne pas conseiller de retirer l'option** : dire ce que cela permettrait et le risque, comme `blocking_option` dans `crates/cli/src/eac.rs`, avec la commande `sudo grubby --update-kernel=ALL --remove-args=NOM`, où `NOM` est le texte avant `=`. Absent si la modification n'est pas retenue ; `nvidia-too-old` ; `nvidia-two-series` : deux cartes de séries différentes, un seul pilote possible ; `nvidia-free-driver` ; `nvidia-key-missing` (`driver`, `keys`) : ce pilote est appliqué, mais Secure Boot est actif et aucune de ces clés, dont une seule suffit, n'est enrôlée. La carte ne peut pas s'en servir. Jamais si une réponse manque ; `applied-incompatible` (`applied`, `with`) ; `applied-kept` (`id`) : appliquée, impossible à retenir, et laissée en place ; `leftover-incompatible` (`leftover`, `with`) : ce reste est là, et incompatible avec des modifications retenues à la demande de l'utilisateur ; `unsupported-replacement` (`leftover`, `by`) : ce reste est là, ou peut-être, et les commandes de cette modification retenue ne sont pas faites pour le remplacer. Elles peuvent échouer ou laisser les deux ; `applied-incompatible-leftover` (`applied`, `leftovers`) : appliquée, écartée car incompatible avec ces restes, et laissée en place ; `applied-refused` (`id`) |
| `reason`, retenue | `essential` ; `useful-to-everyone` ; `selected-by-default` ; `already-applied` ; `preferred-with` (`detections`) ; `first-of-group` ; `refused-kernels` (`kernels`) : retour au noyau Fedora par défaut, retenu d'office parce que Secure Boot refuse ces noyaux ; l'utilisateur peut le refuser ; `chosen` ; `required-by` (`choice`) ; `needed-by` (`modifications`) : ces modifications retenues en ont besoin, elle ne vient pas d'elle-même ; `made-for-desktop` (`desktop`) ; `detected` (`detections`) |
| `reason` et `other_reasons`, écartée | `other-desktop` (`desktops`) ; `not-detected`, `none-detected`, `ruled-out`, `undetermined` (`detections`). `ruled-out` a parfois `lifted_by` : si l'utilisateur ajoute quand même la modification, celle que nomme `lifted_by` vient avec elle et met fin à ces détections. À proposer comme un choix, jamais d'office ; `awaiting-setup-mode` (`key`) : mise de côté, voir plus haut ; `risky-setup-mode` (`key`) : elle est cette clé ou en dépend, et le Setup Mode est risqué sur cet ordinateur, voir `risky-setup-mode-avoided`. Toujours seule raison ; ajouter `key` la lève, pas ajouter la modification qui en dépend ; `key-on-request` (`key`) : elle a besoin de cette clé personnelle, qui n'est pas enrôlée, et Secure Boot est actif ou le firmware est en Setup Mode. Rien ne la retient d'office (ADR 0008) : la proposer comme un choix, sans la conseiller. Une fois ajoutée, elle suit le chemin du Setup Mode, ou est retenue avec la clé s'il est déjà là ; `undoes-before-restart` (`undone`) : ses commandes annuleraient ces modifications, qui viennent d'être appliquées et attendent un redémarrage. Jusque-là, elle n'est retenue que si l'utilisateur l'ajoute. Après ce redémarrage, le plan est de nouveau l'habituel ; `not-selected` ; `not-required` ; `refused` ; `other-choice` (`retained`) ; `no-substitute` (`preselected`) ; `other-applied` (`applied`) : une autre du groupe est en place, seul l'utilisateur peut la remplacer ; `leftover-in-place` (`leftover`) : ce reste tient la place du groupe, ou peut-être si sa présence est indéterminée, et seul l'utilisateur peut le remplacer ; `unsupported-replacement` (`leftover`) : de même, mais cette modification ne sait pas encore le remplacer, donc ne pas la proposer ; `incompatible` (`with`) ; `leftover-incompatible` (`leftovers`) : incompatible avec ces restes, trouvés ou indéterminés, sauf si l'utilisateur l'ajoute ; `missing-prerequisites` (`missing`) ; `no-alternative-prerequisite` (`candidates`) |
| `state` | `to-do` ; `done` ; `update-available` ; `undetermined` (`reason`) |
| `state.reason` | `not-checked` ; `needs-root` ; `missing-tool` (`tool`) ; `timed-out` ; `network-unavailable`, `update-unknown` : appliquée, mais sans savoir si une mise à jour existe ; `check-not-run` : la vérification n'a pas pu s'exécuter |
| `outcome` d'un reste | `replaced` (`by`) : les commandes de cette modification le remplacent, ou les siennes si `by` vaut `null`. Ses incompatibilités ne comptent plus s'il est remplacé par une modification que l'utilisateur a ajoutée ; `removed` : ses propres commandes le retirent ; `replaced-if-present` (`by`) : présence indéterminée, et les commandes de cette modification le remplacent s'il est là ; `uncertain` (`by`) : cette modification de son groupe serait appliquée, mais ses commandes ne sont pas faites pour le remplacer ; `left-in-place` |
| `reason` d'un reste | `replacement-to-run`, pour `replaced` avec `by` ; `unsupported-replacement`, pour `uncertain` quand le reste est trouvé ; `own-commands-to-run` (`absent`), pour ses propres commandes : `absent` donne les détections dont l'absence les permet, liste parfois vide ; `only-reported` : trouvé, et seulement signalé ; `only-on-request` (`candidates`) : trouvé, et remplacé seulement si l'utilisateur ajoute une de ces modifications. Une fois l'une d'elles ajoutée, `replaced` la nomme dans `by` si ses commandes le remplacent ; `replacement-excluded` (`by`, `reason`) : la modification qui le remplacerait n'est pas retenue, et `reason` est sa raison principale, avec les codes d'une modification écartée ; `replacement-done` (`by`) : cette modification est déjà faite, ses commandes ne sont pas à exécuter ; `repository-kept-whole` (`repository`) : trouvé, et Pixodrome ne limite pas ce dépôt, car un filtre bloquerait ses mises à jour ; `repository-perhaps-filtered` (`repository`, `by`) : trouvé, mais un filtre de Pixodrome est peut-être déjà posé sur ce dépôt. Seule cette modification le retire, et elle n'est pas retenue ; `refused` : l'utilisateur a refusé ses propres commandes ; `ruled-out`, `undetermined-detections` (`detections`) : la machine peut s'en servir, car ces détections répondent oui, ou n'ont pas de réponse ; `undetermined` (`reason`) |
| `errors`, machine | `not-fedora`, `unsupported-version` (`found`, `supported`) ; `fedora-atomic` ; `unsupported-desktop` (`found`) ; `no-desktop` ; `unreadable` (`path`) |
| `errors`, choix | `unknown`, `essential-refused`, `added-and-refused` (`id`) ; `unknown` vaut aussi pour refuser un reste sans commandes propres, ou pour ajouter un reste ; `prerequisite-refused` (`choice`, `prerequisite`) ; `incompatible` (`choices`, et `conflict` : les modifications en conflit, dans le même ordre) |
| `errors`, catalogue | `unreadable` (`cause` : `not-found`, `permission-denied`, `other`) ; `syntax` (`line`, `column`) ; et, avec `modification` (`null` pour le fichier entier ou un reste) et, pour un reste seulement, `leftover` : `unknown-format` (`found`), `unknown-field`, `missing-field`, `invalid-value` (`field`), `duplicate-id`, `unknown-reference`, `prerequisite-below`, `essential-needs-refusable` (`field`, `id`), `one-sided-conflict` (`id`), `undone-without-conflict` (`id`) : `undoes` nomme une modification absente de `conflicts`, `not-an-alternative` (`id`) : `prefers` nomme une modification absente de `requires_any` et de `requires_if_secure_boot`, `cannot-lift` (`id`) : `ruled_out_unless` nomme une modification qui ne peut pas lever l'exclusion, `missing-default`, `misplaced-default`, `default-when-without-choice`, `check-pending-without-restart` : `check_pending` sans `takes_effect = "restart"`, `needed-to-start-without-restart` : `needed_to_start` sans `takes_effect = "restart"`, `check-extensions-off-without-user-commands` : `check_extensions_off` sans `user_commands`, `several-outcomes` (`fields`) : un reste a plusieurs champs qui décident de son issue, un seul est permis ; `invalid-package-name` (`name`) : `removes` contient autre chose qu'un nom de paquet, ou que ses premières lettres, trois au moins, suivies de `*` ; `outside-group` (`field`, `id`) : cette modification n'est pas du groupe `choice` du reste |

## Secure Boot

`secure_boot` contient :

- `state` : `on`, `off`, `setup-mode` (inactif, le firmware attend des clés), `undetermined` ou `unsupported`. `undetermined` : le dire et ne rien supposer, montrer `on` et `off` au conditionnel. `unsupported` : ce firmware ne connaît pas Secure Boot. Le dire, ne montrer que `off`, car `on` est vide, et ne pas poser la question « garder ou changer » ;
- `on` et `off` : ce que vaut chaque état ici, dans l'ordre d'affichage. Montrer d'abord l'état actuel, puis ce que l'autre changerait. Ce qui est dit du noyau et du pilote tient compte des choix de l'utilisateur : c'est ce que fait ce plan pour l'état actuel, et ce qu'il ferait dans l'autre. En Setup Mode sans clé personnelle dans le plan, `on` vaut pour un firmware qui a retrouvé ses clés d'usine. Rien n'en est dit si Pixodrome ne peut pas l'établir, ou si le noyau CachyOS est possible mais écarté.

| Code | Sens |
|---|---|
| `startup-checked` | l'ordinateur contrôle ce qui démarre |
| `startup-not-checked` | il ne le contrôle pas, ce qui retire une protection |
| `eac-v2-possible` (`missing`, `unknown_key`) | les jeux à EAC v2, comme Fortnite, peuvent démarrer sous Linux. `missing` : détections absentes qu'ils exigent aussi, liste souvent vide. `unknown_key` : une clé MOK inconnue les en empêche |
| `eac-v2-impossible` | ils ne démarrent pas sous Linux |
| `windows-games-possible` | certains jeux sous Windows l'exigent, comme Battlefield 6 |
| `cachyos-on-request` | noyau Fedora ; CachyOS en plus, seulement sur demande, avec une étape dans le firmware |
| `cachyos-signed` | la clé personnelle signe CachyOS |
| `cachyos-impossible` | noyau Fedora ; pas de CachyOS avec cette carte NVIDIA. Dans `off` aussi, avec la clé personnelle ou en Setup Mode |
| `cachyos-without-firmware-step` | CachyOS s'installe sans étape dans le firmware |
| `protected-games`, `performance-driver` | le pilote NVIDIA que Pixodrome choisit. Avant d'activer Secure Boot, `protected-games` remplace l'autre |
| `driver-kept` (`id`) | le plan n'a pas de pilote NVIDIA, et laisse celui-ci, modification ou reste, présent ou peut-être présent |
| `no-driver` | le plan n'a pas de pilote NVIDIA, et aucun n'est connu sur la machine |
| `refused-kernels-installed` (`kernels`) | noyaux refusés : ils sont installés, et ne démarreraient pas. À ne pas confondre avec l'avertissement `refused-kernels`, donné seulement si Secure Boot est actif |

Autour de ces codes, l'interface dit de choisir avant d'appliquer, sans recommander un état, et que Pixodrome ne le change jamais lui-même. Sur CachyOS : ni chiffre, ni gain promis.

La question « garder ou changer » et ce qui précède l'activation ne sont pas dans ce JSON. Une interface les obtient du moteur : `precautions` donne un petit plan à appliquer d'abord, ou l'obstacle qui interdit de proposer le redémarrage vers le firmware. Si `restart_first` vaut `true`, un redémarrage normal vient d'abord : ne pas proposer le firmware. Quand `restart-expected` est là, ne poser la question que si Secure Boot est inactif et `unfinished` non vide : elle sert alors à reprendre la préparation.

## Noyau refusé

`refused-kernels` dit que Secure Boot a été activé après l'installation d'un noyau que rien ne signe. Le plan ne peut pas lire le noyau par défaut sans root : ne rien affirmer sur le prochain démarrage. À expliquer : le message vu au démarrage et le choix du noyau Fedora dans le menu (`documentations/secure-boot-eac.md`, « Secure Boot activé après CachyOS »), que le noyau refusé n'est pas désinstallé, et comment le retirer : `remove_command` est la commande à montrer, que Pixodrome n'exécute pas. `kernels` nomme des modifications, ou le reste `other-cachyos-kernel` : un noyau CachyOS hors du catalogue, ou dont le paquet principal a été retiré.

`fedora_default` : ce que devient `kernel-fedora-default`.

| Valeur | Sens |
|---|---|
| `to-run` | ce plan remet le noyau Fedora par défaut. Sans noyau Fedora utilisable, la modification échoue sans rien changer, et son message dit quoi faire |
| `done` | c'est déjà fait |
| `left-out` | refusé ou impossible : il faudra peut-être choisir dans le menu à chaque démarrage |

`ways` : ce que l'utilisateur peut faire ensuite, **dans l'ordre d'affichage**. Aucune de ces issues n'est retenue d'office. `add` : ce qu'il faut ajouter aux choix. Une issue impossible, ou déjà choisie, n'est pas dans la liste.

| Code | Sens |
|---|---|
| `stay-on-fedora` | rien d'autre à faire |
| `protected-games` (`add`) | remplacer le pilote NVIDIA par « Protected Games », en premier s'il est là. Dire que rien n'est remplacé sans demande |
| `sign-kernels` (`add`, `risky`) | signer le noyau CachyOS avec la clé personnelle, par le Setup Mode ; il redevient alors le noyau par défaut. `risky` : effacer les clés de cet ordinateur est risqué, `add` contient donc aussi la clé |
| `sign-driver` (`add`, `setup_mode`) | garder « Performance » et le signer. Par le Setup Mode si `setup_mode` vaut `true`, sinon par une clé MOK. Le noyau CachyOS reste refusé |
| `turn-secure-boot-off` | désactiver de nouveau Secure Boot, pour retrouver l'état précédent |

## Usage en Setup Mode

`usage-to-choose` vient en Setup Mode, tant qu'aucune clé personnelle n'est enrôlée et que les choix ne suivent aucun usage. Le plan ne retient alors ni cette clé, ni ce qui en dépend (`key-on-request`), ni un nouveau pilote NVIDIA (`not-selected` pour « Protected Games »). Un pilote déjà appliqué reste.

`usages` : ce que l'utilisateur peut faire, **dans l'ordre d'affichage**, sans en recommander un. `add` : tout ce qu'il faut ajouter aux choix ; la réponse n'est rien d'autre. Un usage impossible n'est pas dans la liste, qui n'est jamais vide.

| Code | Sens |
|---|---|
| `protected-games` (`add`, `entry`) | jouer aux jeux à EAC v2 : l'entrée EAC, avec « Protected Games » si la carte est NVIDIA, et `kernel-fedora-default` si un noyau CachyOS non signé est installé. Aucune clé personnelle : restaurer ensuite les clés d'usine, puis activer Secure Boot (`turn-secure-boot-back-on` avec `key` à `null`). `entry` vaut `false` si l'entrée EAC ne vient qu'au passage suivant, voir plus bas |
| `cachyos` (`add`, `kernel`) | créer la clé personnelle, qui signe le noyau CachyOS. `kernel` vaut `false` avec une carte NVIDIA : ce noyau ne vient pas, et la clé signe seulement « Performance ». Le dire |

`entry` vaut `false` avec une carte NVIDIA et une clé MOK inconnue, souvent celle d'`akmods` : les jeux la refusent. `add` nomme alors « Protected Games », sans l'entrée EAC, et `akmods-key-removal` vient avec ce pilote. Dire **avant** la réponse qu'il faut deux passages, et que si la clé inconnue n'est pas celle d'`akmods`, le pilote n'est pas téléchargé et l'actuel reste. Une fois l'usage choisi, `eac-entry-later` prend le relais. L'usage n'est pas proposé si l'entrée ne viendrait jamais : TPM 2.0 ou IOMMU absents, entrée, pilote ou retrait de la clé refusés. Sans carte NVIDIA, rien ne supprime la clé inconnue : il n'est pas proposé non plus.

## Données personnelles

Le JSON ne contient ni nom d'utilisateur, ni nom de machine, ni numéro de série. Ce qui vient d'un texte libre est donc filtré :

- le chemin du catalogue et les messages d'erreur n'y sont jamais ;
- `leftovers` ne cite que des restes décrits dans le catalogue, jamais une liste des paquets installés ;
- `tool` vaut `null` si la vérification du catalogue ne nomme pas cet outil ;
- `found` ne cite que des bureaux connus ; pour `not-fedora` et `unsupported-version`, il vaut `null` si la valeur n'a pas la forme d'un identifiant ;
- `id` de `unknown` vaut `null` si la valeur n'a pas la forme d'un identifiant, un chemin par exemple.

Le contenu du catalogue est repris tel quel. Un catalogue personnel, donné par `--catalogue`, ne doit donc rien contenir de privé.
