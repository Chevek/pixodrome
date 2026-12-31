# Pixodrome ne met à jour que ce que le bureau ne voit pas

Un noyau verrouillé et un pilote tiré d'une image sont invisibles pour DNF, GNOME Software et Discover : le système se dit à jour alors qu'il lui manque des correctifs de sécurité. Pixodrome les surveille donc lui-même : une vérification quotidienne dans la session, sans root, active seulement si un tel noyau ou pilote est installé, puis une notification qui ouvre Pixodrome. L'installation passe par l'assistant, après accord de l'utilisateur (décision du mainteneur, 27/12/2026).

Au 28/12/2026, cette vérification n'est pas encore écrite : étape 6 de la [feuille de route](../feuille-de-route.md).

**Étendue le 30/12/2026 (décision du mainteneur)** : la vérification quotidienne tourne chez tous les utilisateurs, et prévient aussi de la fin de vie de leur version de Fedora et de ce qu'une montée de version demande. Elle ne lance ni ne bloque aucune montée.

**Étendue le 31/12/2026 (décision du mainteneur)** aux logiciels : Pixodrome met à jour ceux dont personne d'autre ne s'occupe, et répare un réglage que leur propre mise à jour casse. L'annonce se fait à l'ouverture, puis par cette vérification quotidienne ([ADR 0013](0013-seuls-les-logiciels-se-desinstallent.md)).

GNOME Software et Discover gardent tout le reste, noyaux CachyOS compris : ils les proposent correctement, car ils viennent d'un dépôt activé.

## Considered Options

- **S'en remettre à Software et à Discover** : la cause est le verrou de libdnf5, commune aux deux ; aucun ne peut l'annoncer.
- **Reprendre `maj-hors-ligne` en entier** (outil décrit dans `documentations/recherche-mises-a-jour.md`) : doublon avec les outils du bureau, et conflit avec Discover, car une seule mise à jour hors ligne peut être programmée à la fois. Ses idées sont reprises, pas son code.
- **Un COPR** : ses règles de licence excluent le pilote NVIDIA, et un module reconstruit n'aurait pas la clé reconnue.
