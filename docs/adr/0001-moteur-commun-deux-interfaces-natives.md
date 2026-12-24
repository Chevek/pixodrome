# Un moteur commun et deux interfaces natives

L'intégration au bureau est prioritaire. Un moteur Rust sans interface sert donc deux programmes : GTK 4 + libadwaita (`gtk4-rs`) pour GNOME, Qt 6 + Kirigami (`cxx-qt`) pour KDE. Une commande unique détecte le bureau et lance le bon ; le paquet n'installe que l'interface utile.

## Considered Options

- **Un seul binaire lié à GTK et à Qt** : imposerait les deux bibliothèques à tous.
- **Une seule interface pour les deux bureaux** : étrangère à l'un des deux.
- **Relm4** : une couche de plus à suivre au-dessus de `gtk4-rs`.
