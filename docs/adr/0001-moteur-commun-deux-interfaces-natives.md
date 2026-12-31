# Un moteur commun et deux interfaces natives

L'intégration au bureau est prioritaire. Un moteur Rust sans interface sert donc deux programmes : GTK 4 + libadwaita (`gtk4-rs`) pour GNOME, Qt 6 + Kirigami (`cxx-qt`) pour KDE. Une commande unique détecte le bureau et lance le bon ; le paquet n'installe que l'interface utile.

Une troisième interface, la TUI, sert les autres bureaux, la console, SSH et ceux qui préfèrent le terminal (décision du mainteneur, 27/12/2026). Elle a les mêmes possibilités, dans un paquet à part, `pixodrome-tui`. La commande unique l'ouvre quand il n'y a ni GNOME ni KDE. `pixodrome-cli` n'est pas une interface de plus, mais un outil de script et de diagnostic.

Au 31/12/2026, seul `pixodrome-cli` existe. Les trois interfaces et la commande unique `pixodrome` viennent à l'étape 7 de la [feuille de route](../feuille-de-route.md).

## Hors de GNOME et de KDE

Le moteur accepte toute session d'une version acceptée de Fedora (décision du mainteneur, 31/12/2026). Les modifications sans lien avec un bureau sont proposées partout. Les autres dépendent du bureau trouvé :

| Où Pixodrome est lancé | Modifications de bureau proposées | Avertissement |
|---|---|---|
| Session GNOME ou KDE | celles de ce bureau | aucun |
| Autre bureau | aucune | bureau non testé ; nomme GNOME ou KDE s'il est aussi installé |
| Console ou SSH, un seul des deux installé | celles de ce bureau | aucun |
| Console ou SSH, les deux installés | aucune | ouvrir Pixodrome dans le bureau voulu |
| Console ou SSH, aucun des deux (Fedora Server compris) | aucune | aucun bureau trouvé |

- « Installé » a le sens de l'[ADR 0002](0002-assistant-root-par-identifiants.md).
- Les avertissements ne bloquent rien. Les **bureaux testés** restent GNOME et KDE Plasma.
- Dans un autre bureau, GNOME ou KDE installé n'est que nommé : l'utilisateur ne s'en sert pas.

## Considered Options

- **Un seul binaire lié à GTK et à Qt** : imposerait les deux bibliothèques à tous.
- **Une seule interface pour les deux bureaux** : étrangère à l'un des deux.
- **Relm4** : une couche de plus à suivre au-dessus de `gtk4-rs`.
