# Un parcours commun, que chaque interface mène

Quatre programmes montreront le même parcours : `pixodrome-cli`, la TUI, GNOME et KDE. L'ordre des questions, ce qui bloque la suite et la réponse par défaut sont donc écrits une seule fois, dans la bibliothèque que chaque interface appelle, et non dans `pixodrome-cli` (décision du mainteneur, 31/12/2026). Les tranches de ce travail sont dans la [feuille de route](../feuille-de-route.md#parcours-commun-aux-interfaces).

**L'interface mène.** Elle demande la suite au parcours, la montre à sa façon, puis donne la réponse. Le parcours n'attend jamais l'utilisateur, donc une fenêtre ne se fige pas et peut être fermée à tout moment. Une étape peut contenir plusieurs questions : GNOME et KDE en font un seul écran, la TUI et `pixodrome-cli` les posent une par une. Le parcours refuse seulement une réponse dangereuse, comme redémarrer avant d'avoir noté le code MOK.

**L'ordre n'est imposé qu'à partir de « Appliquer ».** Ensuite, chaque étape peut bloquer la suivante. Avant, l'interface interroge le parcours dans l'ordre qu'elle veut, car l'écran d'accueil de KDE n'a pas d'étapes imposées.

**Root ne vérifie pas que le système est à jour.** Le parcours le fait, dans la session. Cette règle évite des pannes ; elle ne protège pas d'une interface malveillante, que les contrôles de l'[ADR 0002](0002-assistant-root-par-identifiants.md) arrêtent déjà.

Le parcours donne des faits et des codes, jamais des phrases. Il écrit lui-même les fichiers de l'utilisateur qui en découlent, pour qu'aucune interface ne l'oublie.

## Considered Options

- **Le parcours mène et appelle l'interface**, comme la mise à jour préalable, qui garde cette forme à l'intérieur : plus proche du code d'avant, mais une fenêtre devrait le faire tourner à part, et la fermer pendant une question serait délicat.
- **Imposer l'ordre dès l'ouverture** : contraire à l'accueil de KDE.
- **Partager seulement le bilan et le redémarrage** : chaque interface récrirait « rien avant les mises à jour ».
- **Confier cette règle à root** : la recherche peut durer plusieurs minutes et demande le réseau, et ses exceptions dépendent de l'accord de l'utilisateur.

## Consequences

- **Le parcours est le seul chemin de la bibliothèque pour appliquer et pour redémarrer** (décision du mainteneur, 01/01/2027 ; fait le 02/01/2027). L'application demande une autorisation, et le redémarrage une demande, que seul le parcours fabrique, une fois tout vérifié : une interface qui saute une étape ne compile pas. La recherche des mises à jour, ce qui est déjà programmé et la mise à jour préalable n'ont pas d'autre accès non plus.
- Cela protège d'un oubli, pas d'un programme qui lancerait root sans le parcours : il pourrait appliquer avant les mises à jour. L'assistant juge alors seul la liste, et refuse ce qui serait dangereux ([ADR 0002](0002-assistant-root-par-identifiants.md)).
- Une nouvelle question s'ajoute dans le parcours, et chaque interface doit alors savoir la montrer.
