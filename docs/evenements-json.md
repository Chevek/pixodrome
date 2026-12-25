# Les événements de l'application en JSON

L'assistant root, `/usr/libexec/pixodrome/pixodrome-helper`, écrit un objet JSON par ligne sur sa sortie standard, au fil de l'application. La source est `crates/application/src/event.rs`, et `crates/application/tests/events.rs` fixe le format.

Une interface en Rust n'a pas à les lire elle-même : `pixodrome_application::session::apply` lance l'assistant, donne chaque événement, puis dit comment l'application s'est terminée.

## Appel

`pkexec /usr/libexec/pixodrome/pixodrome-helper ID…` : les identifiants à appliquer, dans l'ordre du plan, modifications puis restes (`Plan::ids_to_run`). Rien d'autre : l'utilisateur vient de `pkexec`, son bureau du gestionnaire de connexion, et les commandes du catalogue installé.

L'assistant refait les détections et refuse toute la liste si elle ne convient pas à la machine (ADR 0002). Il accepte tout plan calculé sur la même machine : un refus vient d'une interface boguée, ou d'une machine qui a changé depuis l'analyse. Montrer la raison et proposer une nouvelle analyse.

L'entrée standard doit rester ouverte jusqu'à la fin : la fermer vaudra une demande d'arrêt. Aujourd'hui, l'assistant ne la lit pas encore.

Codes de sortie de `pkexec` sans aucun événement : 126, l'utilisateur a fermé la demande de mot de passe ; 127, il n'est pas autorisé, ou l'assistant n'a pas pu démarrer. Dans les deux cas, rien n'a été exécuté.

## Format

`format`, dans le premier événement, vaut 1. Il augmente quand un programme existant ne comprendrait plus les événements ; un événement, un code ou un champ ajouté ne l'augmente pas. Ignorer un événement inconnu, et prévoir un affichage pour un code inconnu.

| `event` | Champs | Sens |
|---|---|---|
| `refused` | `format`, `reasons` | toute la liste est refusée, aucune commande n'a été lancée. Rien ne suit |
| `started` | `format`, `steps` (identifiants) | la liste est acceptée |
| `step-started` | `id`, `position` (à partir de 1), `total` | les commandes de cette modification, ou de ce reste, commencent |
| `output` | `id`, `line` | une ligne de leur sortie, erreurs comprises. Texte brut : retirer les caractères de contrôle avant de l'afficher |
| `step-finished` | `id`, `outcome` | elles sont finies, et la vérification est faite |
| `report` | `steps` : `id` et `outcome` de chacune, dans l'ordre | le bilan, toujours en dernier |

Une modification qui n'a pas commencé n'a ni `step-started` ni `step-finished` : seul le bilan la cite.

**Sans `report` ni `refused`, l'application a été interrompue** : son résultat est inconnu, et une nouvelle analyse est nécessaire.

## Codes

Chaque code est dans `code`, avec ses paramètres à côté.

| Où | Codes |
|---|---|
| `outcome` | `applied` : commandes réussies, et vérification qui le confirme s'il y en a une ; `unconfirmed` (`reason`) : commandes réussies, mais la vérification n'a pas répondu ; `session-pending` : commandes root réussies, restent celles de la session puis la vérification ; `failed` (`reason`) ; `not-started` : l'application s'est arrêtée avant |
| `reason` de `failed` | `command-failed` (`exit_code`, `null` si un signal les a tuées) ; `command-not-run` : impossibles à lancer ; `still-to-do` : commandes réussies, mais la vérification répond « à faire » ou « mise à jour disponible », ou le reste est toujours là |
| `reason` de `unconfirmed` | les codes de `state.reason` du plan : voir `plan-json.md`. `tool` n'y est pas filtré |
| `reasons` de `refused` | `no-session-user` : lancé par root, ou sans `pkexec` ; `invalid-catalogue` : le catalogue installé est illisible ou invalide ; `unsupported-machine` : ni Fedora 44 ni 45, ou système impossible à identifier ; `unsupported-desktop` : aucune session GNOME ou KDE ouverte pour l'utilisateur par le gestionnaire de connexion ; `empty-list` ; puis les raisons propres à la liste, ci-dessous |
| `reasons` de `refused`, liste | `unknown` (`id`) : le catalogue n'a pas cette modification, ni de reste avec ses propres commandes sous ce nom ; `duplicate` (`id`) ; `other-desktop` (`id`, `desktops`), `not-detected`, `none-detected`, `ruled-out`, `undetermined` (`id`, `detections`) : ne convient pas à la machine, avec le sens de `plan-json.md` ; `ruled-out` et `undetermined` valent aussi pour les conditions d'un reste ; `awaiting-setup-mode` (`id`) : ses commandes exigent le Setup Mode ; `incompatible` (`ids`, deux) ; `missing-prerequisite` (`id`, `candidates`) : il lui faut une de ces modifications, ni appliquée ni dans la liste ; `wrong-order` (`id`, `after`) : doit venir après une de celles-ci ; `leftover-absent` (`id`) : ce reste n'est pas sur la machine ; `leftover-undetermined` (`id`, `reason`) : sa vérification n'a pas répondu. `unknown` et `duplicate` cachent les autres raisons |

## Données personnelles

`line` est la sortie brute des commandes : elle peut contenir le nom de l'utilisateur ou des détails du matériel.
