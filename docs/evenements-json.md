# Les événements de l'application en JSON

L'assistant root, `/usr/libexec/pixodrome/pixodrome-helper`, écrit un objet JSON par ligne sur sa sortie standard, au fil de l'application. La source est `crates/application/src/event.rs`, et `crates/application/tests/events.rs` fixe le format.

Une interface en Rust n'a pas à les lire elle-même : `pixodrome_application::session::apply` lance l'assistant, donne chaque événement, puis dit comment l'application s'est terminée.

## Appel

`pkexec /usr/libexec/pixodrome/pixodrome-helper ID…` : les identifiants à appliquer, dans l'ordre du plan, modifications puis restes (`Plan::ids_to_run`). Rien d'autre : l'utilisateur vient de `pkexec`, et les commandes du catalogue installé.

L'entrée standard doit rester ouverte jusqu'à la fin : la fermer vaudra une demande d'arrêt. Aujourd'hui, l'assistant ne la lit pas encore.

Codes de sortie de `pkexec` sans aucun événement : 126, l'utilisateur a fermé la demande de mot de passe ; 127, il n'est pas autorisé, ou l'assistant n'a pas pu démarrer. Dans les deux cas, rien n'a été exécuté.

## Format

`format`, dans le premier événement, vaut 1. Il augmente quand un programme existant ne comprendrait plus les événements ; un événement, un code ou un champ ajouté ne l'augmente pas. Ignorer un événement inconnu, et prévoir un affichage pour un code inconnu.

| `event` | Champs | Sens |
|---|---|---|
| `refused` | `format`, `reasons` | toute la liste est refusée, aucune commande n'a été lancée. Rien ne suit |
| `started` | `format`, `steps` (identifiants) | la liste est acceptée |
| `step-started` | `id`, `position` (à partir de 1), `total` | le tour de cette modification, ou de ce reste, commence : ses commandes, ou d'abord sa vérification si seul root peut la faire |
| `output` | `id`, `line` | une ligne de leur sortie, erreurs comprises. Texte brut : retirer les caractères de contrôle avant de l'afficher |
| `step-finished` | `id`, `outcome` | elles sont finies ou sautées, et la vérification est faite |
| `waiting-for-build` | | tout est fini, mais un pilote se compile encore en arrière-plan : le bilan attend sa fin, 20 minutes au plus. Dire de ne pas redémarrer |
| `report` | `steps` : `id` et `outcome` de chacune, dans l'ordre ; `driver_build`, absent si tout va bien : `unfinished`, la compilation n'a pas fini à temps ; `failed`, elle a échoué, ou une plus ancienne. Dans les deux cas, ne pas proposer de redémarrer | le bilan, toujours en dernier |

Une modification qui n'a pas commencé n'a ni `step-started` ni `step-finished` : seul le bilan la cite.

**Sans `report` ni `refused`, l'application a été interrompue** : son résultat est inconnu, et une nouvelle analyse est nécessaire.

## Codes

Chaque code est dans `code`, avec ses paramètres à côté.

| Où | Codes |
|---|---|
| `outcome` | `applied` : commandes réussies, et vérification qui le confirme s'il y en a une ; `already-done` : seul root pouvait le savoir, et ses commandes n'ont pas été lancées ; `awaiting-restart` : commandes réussies et demande enregistrée, mais rien n'est appliqué avant le redémarrage, où l'utilisateur confirme à l'écran MOK. Ni un échec, ni « appliquée » ; `unconfirmed` (`reason`) : commandes réussies, mais la vérification n'a pas répondu ; `session-pending` : commandes root réussies, restent celles de la session puis la vérification ; `failed` (`reason`) ; `not-started` : l'application s'est arrêtée avant |
| `reason` de `failed` | `command-failed` (`exit_code`, `null` si un signal les a tuées) ; `command-not-run` : impossibles à lancer ; `still-to-do` : commandes réussies, mais la vérification répond « à faire » ou « mise à jour disponible », ou le reste est toujours là |
| `reason` de `unconfirmed` | les codes de `state.reason` du plan : voir `plan-json.md`. `tool` n'y est pas filtré |
| `reasons` de `refused` | `no-session-user` : lancé par root, ou sans `pkexec` ; `invalid-catalogue` : le catalogue installé est illisible ou invalide ; `empty-list` ; `unknown` (`id`) : le catalogue n'a pas cette modification, ni de reste avec ses propres commandes sous ce nom |

## Après le bilan

`applied` ne dit pas si l'effet est immédiat : c'est `takes_effect`, dans le plan. `pixodrome_application::NextSteps` croise le plan et le bilan, et dit ce qui attend un redémarrage ou une nouvelle session, ce qui reste à faire dans le firmware, et quels redémarrages proposer. La liste est vide si un redémarrage serait risqué : pilote non compilé, ou modification à effet au redémarrage qui n'a pas abouti. Toujours demander avant de redémarrer (`session::Restarter`).

## Données personnelles

`line` est la sortie brute des commandes : elle peut contenir le nom de l'utilisateur ou des détails du matériel.
