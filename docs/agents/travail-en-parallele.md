# Travail à plusieurs sous-agents

Pour l'agent qui coordonne. Il donne à chaque sous-agent son ticket, la branche d'intégration, et un lien vers « Consignes de chaque sous-agent ».

## Coordination

- Une branche d'intégration `spec-N`, et une branche `spec-N-ticket-M` par ticket, chacune dans son worktree.
- Seul le coordinateur pousse, ouvre une PR, change les tickets et tient `docs/feuille-de-route.md` à jour.
- Avant chaque `git push`, lire ce que GitHub a dit du précédent : `gh pr checks N`. Six échecs de suite, pour la même cause, n'ont été lus qu'après la fusion (31/12/2026).
- Avant de lancer des travaux lourds ensemble, compter leur mémoire : 6 Go par machine virtuelle, 6 Go pour `tools/check.sh`, 1,5 Go par conteneur. Éteindre une machine dès que son essai est fini. Quelqu'un se sert de l'ordinateur.
- À la fin de chaque ticket, lire sa note et son rapport, et décider aussitôt de chaque faiblesse qu'ils citent : la corriger, la confier à un ticket précis, ou écrire pourquoi elle est acceptée. Une faiblesse notée au milieu d'une spec n'a été corrigée qu'après la relecture finale (02/01/2027).
- Notes partagées hors du dépôt, dans `~/.cache/pixodrome-notes/spec-N/`, un fichier court par ticket. Après la fusion, porter dans la documentation ce qui n'est que là, puis supprimer le dossier.

## Quand lancer les essais longs

Conteneurs et machines virtuelles, toujours sur cet ordinateur. Attendre les conteneurs prenait 47 % du temps d'un ticket (mesuré le 29/12/2026 sur 23 tickets).

| Moment | Qui | Quoi |
|---|---|---|
| Ticket | son sous-agent | tests rapides, puis le seul cas concerné, une fois, sur Fedora 44 (sur 45 si le changement ne concerne qu'elle). Aucun conteneur si le comportement ne change pas |
| Lot de 4 à 6 tickets, et avant la PR | le coordinateur, en arrière-plan | relecture et corrections d'abord ; ensuite tous les cas touchés, sur 44 et 45 |
| Fin de la spec | le coordinateur | les parcours en machine virtuelle, après les dernières corrections |

- Le ticket suivant démarre pendant les essais du précédent ; un échec revient à l'agent qui a écrit le code. Pour le démarrage, les clés et Secure Boot, attendre que les essais aient réussi.
- Un lot en arrière-plan écrit ses journaux dans un dossier : y surveiller `^FAIL` et `^NOT TRIED` avec Monitor dès le départ, pour corriger pendant que le reste tourne. Il finit par un code d'erreur si un essai a échoué. Un échec arrivé à la 3ᵉ minute n'a été lu qu'à la 45ᵉ (30/12/2026).
- Un dépôt extérieur en panne (Terra) : noter le cas et le relancer avec le lot.

## Consignes de chaque sous-agent

### Git

- Vérifier que le worktree part de la pointe de `spec-N` ; sinon, tant qu'il est neuf, `git reset --hard spec-N`.
- Petits commits en anglais.
- Avant de conclure : fusionner la pointe de `spec-N` dans sa branche, puis relancer `tools/check.sh`.
- Plusieurs tickets touchent les mêmes fichiers : mettre un comportement nouveau dans un module nouveau, et garder petits les changements des fichiers partagés.

### Travail

- Personne ne répond pendant le travail : décider d'après la spec et les ADR, et noter la décision dans le rapport.
- Corriger dans la même branche la documentation que le ticket rend fausse.
- Un texte de l'interface a changé : chercher l'ancien dans tout le dépôt, car un essai de `tests/containers/` peut l'attendre.
- Essais de moins de 10 minutes : au premier plan, ensemble dans une même commande. Un agent a attendu deux heures un essai en arrière-plan déjà fini.
- Essais longs : la ligne « Ticket » de « Quand lancer les essais longs », sur le code final ; `tests/containers/README.md` aide à choisir le cas. Après une fusion de `spec-N`, nommer dans le rapport ce qui n'a pas été relancé.

### Sécurité

- Suivre « Sécurité de cet ordinateur » et « Ce que les autres voient » d'`AGENTS.md`.
- Arrêter et supprimer seulement ce qu'on a créé : processus par leur numéro, conteneurs, images, machines.
- Un script d'essai qui vise `/boot`, `/etc`, `/usr` ou une clé s'écrit dans un fichier, puis se lance dans un conteneur ou une fausse racine. Collé dans le shell, un heredoc mal fermé a envoyé ses lignes vers `/boot` de cet ordinateur (refusées).
- Fichiers temporaires dans un sous-dossier `ticket-M`, car le dossier temporaire est partagé.

### Rapport

Un défaut ou une faiblesse trouvés et non corrigés y figurent, même s'ils sont déjà dans la note du ticket, avec de quoi le reproduire : le coordinateur suit « Défaut trouvé en chemin » (`AGENTS.md`).

20 lignes au plus : branche, commit, chaque critère d'acceptation atteint ou non, essais vraiment lancés et leurs résultats, décisions prises, pièges pour les tickets suivants.
