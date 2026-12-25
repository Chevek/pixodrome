# Les événements de l'application en JSON

L'assistant root, `/usr/libexec/pixodrome/pixodrome-helper`, écrit un objet JSON par ligne sur sa sortie standard, au fil de l'application. La source est `crates/application/src/event.rs`, et `crates/application/tests/events.rs` fixe le format.

Une interface en Rust n'a pas à les lire elle-même : `pixodrome_application::session::apply` lance l'assistant, donne chaque événement, puis dit comment l'application s'est terminée.

## Appel

`pkexec /usr/libexec/pixodrome/pixodrome-helper ID…` : les identifiants à appliquer, dans l'ordre du plan, modifications puis restes (`Plan::ids_to_run`). Rien d'autre : l'utilisateur vient de `pkexec`, et les commandes du catalogue installé.

L'entrée standard ne sert qu'à demander l'arrêt : la fermer suffit, et la fin de l'interface, même tuée, a donc le même effet. La garder ouverte jusqu'au bilan ; lancé avec `< /dev/null`, l'assistant n'applique rien. La modification en cours se termine, les suivantes ne démarrent pas. En Rust, `Pkexec::stop` s'en charge.

L'assistant quitte la session du terminal : ni Ctrl+C ni la fermeture du terminal ne l'atteignent, ni ses commandes. L'interface doit donc transmettre Ctrl+C elle-même.

Codes de sortie de `pkexec` sans aucun événement : 126, l'utilisateur a fermé la demande de mot de passe ; 127, il n'est pas autorisé, ou l'assistant n'a pas pu démarrer. Dans les deux cas, rien n'a été exécuté.

## Format

`format`, dans le premier événement, vaut 1. Il augmente quand un programme existant ne comprendrait plus les événements ; un événement, un code ou un champ ajouté ne l'augmente pas. Ignorer un événement inconnu, et prévoir un affichage pour un code inconnu.

| `event` | Champs | Sens |
|---|---|---|
| `refused` | `format`, `reasons` | toute la liste est refusée, aucune commande n'a été lancée. Rien ne suit |
| `started` | `format`, `steps` (identifiants) | la liste est acceptée |
| `sleep-not-blocked` | `detail` : message du système, non traduit | la veille et l'extinction n'ont pas pu être bloquées. L'application continue : demander à l'utilisateur d'y veiller jusqu'au bilan |
| `step-started` | `id`, `position` (à partir de 1), `total` | les commandes de cette modification, ou de ce reste, commencent |
| `output` | `id`, `line` | une ligne de leur sortie, erreurs comprises. Texte brut : retirer les caractères de contrôle avant de l'afficher |
| `step-finished` | `id`, `outcome` | elles sont finies, et la vérification est faite |
| `stop-requested` | aucun | l'arrêt est demandé. La modification commencée et pas encore finie se termine, et aucune autre ne démarre. Au plus une fois, entre `started` et `report` |
| `report` | `steps` : `id` et `outcome` de chacune, dans l'ordre | le bilan, toujours en dernier |

Une modification qui n'a pas commencé n'a ni `step-started` ni `step-finished` : seul le bilan la cite.

**Sans `report` ni `refused`, l'application a été interrompue** : son résultat est inconnu, et une nouvelle analyse est nécessaire.

## Codes

Chaque code est dans `code`, avec ses paramètres à côté.

| Où | Codes |
|---|---|
| `outcome` | `applied` : commandes réussies, et vérification qui le confirme s'il y en a une ; `unconfirmed` (`reason`) : commandes réussies, mais la vérification n'a pas répondu ; `session-pending` : commandes root réussies, restent celles de la session puis la vérification ; `failed` (`reason`) ; `not-started` : l'application s'est arrêtée avant, sur demande ou après un échec |
| `reason` de `failed` | `command-failed` (`exit_code`, `null` si un signal les a tuées) ; `command-not-run` : impossibles à lancer ; `still-to-do` : commandes réussies, mais la vérification répond « à faire » ou « mise à jour disponible », ou le reste est toujours là |
| `reason` de `unconfirmed` | les codes de `state.reason` du plan : voir `plan-json.md`. `tool` n'y est pas filtré |
| `reasons` de `refused` | `no-session-user` : lancé par root, ou sans `pkexec` ; `already-running` : une autre application est en cours sur cette machine ; `lock-unavailable` : impossible de le savoir ; `invalid-catalogue` : le catalogue installé est illisible ou invalide ; `empty-list` ; `unknown` (`id`) : le catalogue n'a pas cette modification, ni de reste avec ses propres commandes sous ce nom |

## Données personnelles

`line` est la sortie brute des commandes : elle peut contenir le nom de l'utilisateur ou des détails du matériel.
