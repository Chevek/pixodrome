# Un moteur commun et deux interfaces natives

L'intégration au bureau est prioritaire. Un moteur Rust sans interface sert donc deux programmes : GTK 4 + libadwaita (`gtk4-rs`) pour GNOME, Qt 6 + Kirigami (`cxx-qt`) pour KDE. Une commande unique détecte le bureau et lance le bon ; le paquet n'installe que l'interface utile.

Une troisième interface, la TUI, sert les autres bureaux, la console, SSH et ceux qui préfèrent le terminal (décision du mainteneur, 27/12/2026). Elle a les mêmes possibilités, dans un paquet à part, `pixodrome-tui`. La commande unique l'ouvre quand il n'y a ni GNOME ni KDE. Les bureaux testés restent GNOME et KDE : ailleurs, la TUI le dit et n'affiche que les modifications sans lien avec un bureau. `pixodrome-cli` n'est pas une interface de plus, mais un outil de script et de diagnostic.

Au 28/12/2026, seul `pixodrome-cli` existe. Les trois interfaces et la commande unique `pixodrome` viennent à l'étape 7 de la [feuille de route](../feuille-de-route.md), le moteur sans GNOME ni KDE à l'étape 4.

## Considered Options

- **Un seul binaire lié à GTK et à Qt** : imposerait les deux bibliothèques à tous.
- **Une seule interface pour les deux bureaux** : étrangère à l'un des deux.
- **Relm4** : une couche de plus à suivre au-dessus de `gtk4-rs`.
