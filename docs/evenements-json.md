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
| `step-started` | `id`, `position` (à partir de 1), `total` | les commandes de cette modification, ou de ce reste, commencent |
| `output` | `id`, `line` | une ligne de leur sortie, erreurs comprises. Texte brut : retirer les caractères de contrôle avant de l'afficher |
| `transaction` | `id`, `removed`, `installed`, `updated`, `unexpected` | DNF a calculé ce qu'il ferait et n'a encore rien fait. À montrer dans cet ordre, chaque liste avec un mot et un symbole. Rien n'est envoyé s'il n'y a rien à faire |
| `step-finished` | `id`, `outcome` | elles sont finies, et la vérification est faite |
| `report` | `steps` : `id` et `outcome` de chacune, dans l'ordre | le bilan, toujours en dernier |

Dans `transaction`, chaque paquet a `name`, `arch` et `version`, avec en plus :

- `removed` : `cause`, qui vaut `removed`, `replaced` (un paquet d'un autre nom prend sa place) ou `old-kernel` (ancien noyau que DNF retire d'habitude, ou module compilé pour lui) ;
- `updated` : `change`, qui vaut `upgrade`, `downgrade` ou `reinstall`, et `from`, l'ancienne version, parfois `null`.

`unexpected` donne les noms des paquets dont le retrait n'est pas déclaré : si la liste n'est pas vide, la transaction est bloquée et rien de ce qu'elle montre n'est fait. Sinon, DNF continue, mais peut encore échouer. Une transaction peut venir d'un programme laissé en arrière-plan par une étape précédente, comme `akmods` : `id` est l'étape en cours.

Une modification qui n'a pas commencé n'a ni `step-started` ni `step-finished` : seul le bilan la cite.

**Sans `report` ni `refused`, l'application a été interrompue** : son résultat est inconnu, et une nouvelle analyse est nécessaire.

## Codes

Chaque code est dans `code`, avec ses paramètres à côté.

| Où | Codes |
|---|---|
| `outcome` | `applied` : commandes réussies, et vérification qui le confirme s'il y en a une ; `unconfirmed` (`reason`) : commandes réussies, mais la vérification n'a pas répondu ; `session-pending` : commandes root réussies, restent celles de la session puis la vérification ; `failed` (`reason`) ; `not-started` : l'application s'est arrêtée avant |
| `reason` de `failed` | `command-failed` (`exit_code`, `null` si un signal les a tuées) ; `command-not-run` : impossibles à lancer ; `still-to-do` : commandes réussies, mais la vérification répond « à faire » ou « mise à jour disponible », ou le reste est toujours là ; `unexpected-removal` (`packages`) : DNF aurait retiré ces paquets, que la modification ne déclare pas. Transaction bloquée, mais les précédentes de la même modification ont pu être faites ; `transactions-not-controlled` : le contrôle des transactions ne fonctionne plus, commandes non lancées ; `uncontrolled-transaction` : DNF a modifié des paquets pendant les commandes, sans passer par le contrôle. Un `dnf` lancé en même temps par l'utilisateur donne le même résultat |
| `reason` de `unconfirmed` | les codes de `state.reason` du plan : voir `plan-json.md`. `tool` n'y est pas filtré |
| `reasons` de `refused` | `no-session-user` : lancé par root, ou sans `pkexec` ; `invalid-catalogue` : le catalogue installé est illisible ou invalide ; `empty-list` ; `transactions-not-controlled` : le contrôle des transactions ne bloque pas un retrait imprévu (greffon `libdnf5-plugin-actions` absent, désactivé ou sans réponse) ; `unknown` (`id`) : le catalogue n'a pas cette modification, ni de reste avec ses propres commandes sous ce nom |

## Données personnelles

`line` est la sortie brute des commandes : elle peut contenir le nom de l'utilisateur ou des détails du matériel.
