# Interface KDE

Les règles communes aux trois interfaces sont dans `AGENTS.md`.

## Règles

KDE HIG (Qt 6 + Kirigami) — https://develop.kde.org/hig/

- Simple par défaut, puissant au besoin ; l'action principale est visible au lancement.
- Pas d'assistant pour demander des préférences, pas de page « Avancé » : montrer les détails sur une sous-page ou un volet au nom explicite.
- `Kirigami.FormLayout`, `InlineMessage`, `PlaceholderMessage` ; unités et couleurs de `Kirigami.Units` et `Kirigami.Theme`.
- Toute erreur dit ce qui s'est passé et propose une action ; aucun échec silencieux.
- Respecter thème, polices et raccourcis du système (`KStandardShortcut`).

## Pages officielles

| Besoin | Page officielle |
|---|---|
| Premier lancement | https://develop.kde.org/hig/simple_by_default/ |
| Réglages et détails | https://develop.kde.org/hig/powerful_when_needed/ |
| Mise en page, unités | https://develop.kde.org/hig/layout_and_nav/ |
| Erreurs, notifications | https://develop.kde.org/hig/status_changes/ |
| Rédaction | https://develop.kde.org/hig/text_and_labels/ |
| Accessibilité, inclusion | https://develop.kde.org/hig/accessibility/ |
| API Rust | https://docs.rs/cxx-qt |

## Contraintes du projet

- Plasma 6.8.4 et Kirigami 6.33 sur Fedora 44 et 45 ; Qt 6.11 sur 44, 6.12 sur 45. N'utiliser que l'API Qt 6.11.
- L'écran d'accueil montre directement les modifications détectées et l'action principale, sans assistant. Les choix, le résumé avec les commandes exactes et le bilan en partent ; ils ne forment pas une suite d'étapes imposée.
- Vocabulaire de la HIG : « Run » plutôt que « Execute », « Close » plutôt que « Kill ».

## Expérience

Rien pour l'instant.
