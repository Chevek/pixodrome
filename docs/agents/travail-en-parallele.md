# Travail à plusieurs sous-agents

Pour l'agent qui coordonne. Il donne à chaque sous-agent son ticket, la branche d'intégration, et un lien vers « Consignes de chaque sous-agent ».

## Coordination

- Une branche d'intégration `spec-N`, et une branche `spec-N-ticket-M` par ticket, chacune dans son worktree.
- Seul le coordinateur pousse, ouvre une PR, change les tickets et tient `docs/feuille-de-route.md` à jour.
- Avant de lancer des travaux lourds ensemble, compter leur mémoire : 6 Go par machine virtuelle, 2 Go par conteneur. Quelqu'un se sert de l'ordinateur.
- Après la dernière fusion, lancer une fois tous les essais touchés.
- Notes partagées hors du dépôt, dans `~/.cache/pixodrome-notes/spec-N/`, un fichier court par ticket.

## Consignes de chaque sous-agent

### Git

- Vérifier que le worktree part de la pointe de `spec-N` ; sinon, tant qu'il est neuf, `git reset --hard spec-N`.
- Petits commits en anglais.
- Avant de conclure : fusionner la pointe de `spec-N` dans sa branche, puis relancer `tools/check.sh`.
- Plusieurs tickets touchent les mêmes fichiers : mettre un comportement nouveau dans un module nouveau, et garder petits les changements des fichiers partagés.

### Travail

- Personne ne répond pendant le travail : décider d'après la spec et les ADR, et noter la décision dans le rapport.
- Corriger dans la même branche la documentation que le ticket rend fausse.
- Lancer seulement les essais longs que le changement concerne, une fois, sur le code final (`tests/containers/README.md`). Après une fusion de `spec-N`, nommer dans le rapport ce qui n'a pas été relancé.

### Sécurité

- Cet ordinateur reste inchangé : tout s'essaie avec l'ordinateur simulé, une fausse racine, un conteneur sans root ou une machine virtuelle. Ni `sudo`, ni vraie transaction DNF, ni demande de redémarrage.
- Le dépôt est public : écrire « un PC AMD, Fedora 45 GNOME », sans autre détail de l'ordinateur ou de son utilisateur.
- Arrêter et supprimer seulement ce qu'on a créé : processus par leur numéro, conteneurs, images, machines.
- Avant une machine virtuelle ou un conteneur qui compile, lire `MemAvailable` : sous 8 Go, attendre ou arrêter une de ses machines.
- Fichiers temporaires dans un sous-dossier `ticket-M`, car le dossier temporaire est partagé.

### Rapport

20 lignes au plus : branche, commit, chaque critère d'acceptation atteint ou non, essais vraiment lancés et leurs résultats, décisions prises, pièges pour les tickets suivants.
