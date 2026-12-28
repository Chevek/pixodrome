# Interface KDE

Les règles de l'interface Qt 6 et Kirigami. À lire avant d'écrire, de changer ou de relire un de ses écrans ou de ses textes.

- Le contenu de chaque écran, dans l'ordre, et les règles communes aux trois interfaces : [interface-parcours.md](interface-parcours.md), à lire d'abord.
- Quand la faire, et ce qui est décidé : étape 7 de la [feuille de route](../docs/feuille-de-route.md).

Au 28/12/2026, aucune ligne de cette interface n'est écrite.

## Règles

Tirées des [KDE HIG](https://develop.kde.org/hig/), relues le 28/12/2026.

**Écrans et choix**

- Simple par défaut, puissant au besoin ; l'action principale est visible au lancement.
- Pas d'assistant pour demander des préférences, pas de page « Avancé » : montrer les détails sur une sous-page ou un volet au nom explicite.
- Case à cocher (`CheckBox`) pour ce qui n'agit qu'avec « Appliquer », donc pour chaque modification. `Switch` seulement pour un effet immédiat.
- `Kirigami.FormLayout`, `InlineMessage`, `PlaceholderMessage` ; unités et couleurs de `Kirigami.Units` et `Kirigami.Theme`.
- Respecter thème, polices et raccourcis du système (`KStandardShortcut`).

**Messages**

- Toute erreur dit ce qui s'est passé et propose une action ; aucun échec silencieux.
- Message important : `InlineMessage`. Message sans importance : `showPassiveNotification`.
- Notification du système seulement si la fenêtre n'est pas au premier plan, par exemple à la fin d'une longue application.

**Textes**

- En anglais, *title case* ou *sentence case* selon l'élément : la page « Rédaction » en donne la liste.
- Vocabulaire de la HIG : « Run » plutôt que « Execute », « Close » plutôt que « Kill ».

## Pages officielles

| Besoin | Page officielle |
|---|---|
| Premier lancement | https://develop.kde.org/hig/simple_by_default/ |
| Réglages et détails | https://develop.kde.org/hig/powerful_when_needed/ |
| Mise en page, unités | https://develop.kde.org/hig/layout_and_nav/ |
| Cases, boutons, saisie | https://develop.kde.org/hig/getting_input/ |
| Listes et contenus | https://develop.kde.org/hig/displaying_content/ |
| Erreurs, notifications | https://develop.kde.org/hig/status_changes/ |
| Rédaction | https://develop.kde.org/hig/text_and_labels/ |
| Accessibilité, inclusion | https://develop.kde.org/hig/accessibility/ |
| API Rust | https://docs.rs/cxx-qt |

## Contraintes du projet

- Plasma 6.8.4 et Kirigami 6.33 sur Fedora 44 et 45 ; Qt 6.11 sur 44, 6.12 sur 45 (`dnf repoquery`, 28/12/2026). N'utiliser que l'API Qt 6.11, jusqu'à l'abandon de Fedora 44.
- L'écran d'accueil montre directement les modifications détectées et l'action principale, sans assistant. Les choix, le résumé avec les commandes exactes et le bilan en partent ; ils ne forment pas une suite d'étapes imposée.
- La mise à jour préalable, les questions sur Secure Boot et l'usage, et la reprise sont venues après cette décision : leur place reste à décider.
