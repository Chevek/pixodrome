# Tickets : GitHub

Pour toute skill ou tâche qui lit, crée ou ferme un ticket. Les tickets et les specs sont dans GitHub Issues, `Chevek/pixodrome`, rédigés en français, avec la commande `gh` lancée dans le dépôt. Étiquettes : `docs/agents/triage-labels.md`.

## Commandes

- **Créer** : `gh issue create --title "…" --body-file FICHIER --label …`.
- **Lire** : `gh issue view N --json number,title,body,labels,comments`. Sans terminal, `gh issue view N --comments` n'affiche que les commentaires, pas le texte du ticket.
- **Lister** : `gh issue list --state open --json number,title,labels`, avec `--label` au besoin.
- **Commenter, étiqueter** : `gh issue comment N --body "…"`, `gh issue edit N --add-label "…"` ou `--remove-label "…"`.
- **Fermer** : `gh issue comment N --body "…"` pour expliquer, puis `gh issue close N`. Sur un ticket déjà fermé, `gh issue close --comment` perd le commentaire sans le dire.
- **Sous-ticket** : `gh issue create --parent PARENT …`, ou `gh issue edit PARENT --add-sub-issue ENFANT`.
- **Blocage** : `gh issue create --blocked-by N,N …`, ou `gh issue edit ENFANT --add-blocked-by N`. Un ticket est libre quand `gh api repos/{owner}/{repo}/issues/N --jq .issue_dependencies_summary.blocked_by` rend 0.

Un même numéro peut être un ticket ou une PR : essayer `gh pr view N`, puis `gh issue view N`.

## Une spec et ses tickets

- Une spec est un ticket nommé « Spec : … », avec l'étiquette `ready-for-agent`. Modèle terminé : le [nº 89](https://github.com/Chevek/pixodrome/issues/89), avec ses parties (problème, solution, récits, décisions, tests, hors périmètre) et ses sous-tickets.
- Avant de l'écrire, lire `docs/feuille-de-route.md`. Après, en retirer ce que la spec reprend.
- Chaque sous-ticket a ses critères d'acceptation, son étiquette et ses blocages.
- Travail à plusieurs agents sur une spec : `docs/agents/travail-en-parallele.md`.

## Ce que les skills demandent

- « Publier dans le gestionnaire de tickets » : créer un ticket GitHub.
- « Lire le ticket » : la commande **Lire** ci-dessus.
- **PRs as a request surface: no.** (`/triage` lit cette ligne : une PR venue de l'extérieur n'est pas traitée comme une demande.)

## Opérations de `/wayfinder`

La carte est un ticket, et ses étapes sont ses sous-tickets. Les étiquettes `wayfinder:…` n'existent pas encore dans le dépôt : les créer au premier usage avec `gh label create`.

- **Carte** : ticket `wayfinder:map`, qui contient Notes, Decisions-so-far et Fog.
- **Étape** : sous-ticket de la carte, étiqueté `wayfinder:research`, `wayfinder:prototype`, `wayfinder:grilling` ou `wayfinder:task`.
- **Prochaine étape** : le premier sous-ticket ouvert, dans l'ordre de la carte, sans blocage ouvert ni personne assignée.
- **La prendre** : `gh issue edit N --add-assignee @me`, avant tout autre changement.
- **La résoudre** : commenter la réponse, fermer le ticket, puis ajouter son résumé et son lien à « Decisions-so-far ».
