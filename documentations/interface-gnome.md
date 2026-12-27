# Interface GNOME

Les règles communes aux trois interfaces sont dans `AGENTS.md`.

## Règles

GNOME HIG (GTK 4 + libadwaita 1.9) — https://developer.gnome.org/hig/

- Une chose à la fois, divulgation progressive ; automatiser ce qui peut l'être.
- Listes encadrées avec lignes prédéfinies (`AdwSwitchRow`, `AdwActionRow`, `AdwExpanderRow`), un contrôle par ligne.
- Un seul bouton « suggéré » ou « destructif » par vue, libellé par un verbe précis.
- Toast pour l'erreur bénigne ; dialogue seulement en réponse à une action.
- Utilisable dès 1024×600 ; styles et couleurs Adwaita, personnalisation minimale.

## Pages officielles

| Besoin | Page officielle |
|---|---|
| Principes | https://developer.gnome.org/hig/principles.html |
| Listes et lignes | https://developer.gnome.org/hig/patterns/containers/boxed-lists.html |
| Boutons | https://developer.gnome.org/hig/patterns/controls/buttons.html |
| Dialogues | https://developer.gnome.org/hig/patterns/feedback/dialogs.html |
| Progression | https://developer.gnome.org/hig/patterns/feedback/progress-bars.html |
| Rédaction, majuscules | https://developer.gnome.org/hig/guidelines/writing-style.html |
| Tailles d'écran | https://developer.gnome.org/hig/guidelines/adaptive.html |
| Accessibilité | https://developer.gnome.org/hig/guidelines/accessibility.html |
| Nom et icône | https://developer.gnome.org/hig/guidelines/app-naming.html |
| API libadwaita | https://gnome.pages.gitlab.gnome.org/libadwaita/doc/ |
| API Rust | https://docs.rs/libadwaita et https://docs.rs/gtk4 |

## Contraintes du projet

- Fedora 44 fournit libadwaita 1.9.4 et GTK 4.22 ; Fedora 45, 1.10.0 et 4.24. N'utiliser que l'API 1.9.
- La HIG demande des mots familiers plutôt que ceux du système : titre par l'usage, terme Linux et équivalent Windows en sous-titre.

## Parcours validé

1. **Analyse** : matériel, bureau, Btrfs, Secure Boot.
2. **Automatique** : chaque modification et sa raison.
3. **Vos choix** : modifications optionnelles, classées par usage, avec leur équivalent Windows.
4. **Résumé** : commandes exactes consultables, puis « Appliquer ».
5. **Progression**, puis bilan avec les échecs et le redémarrage éventuel.

## Expérience

Rien pour l'instant.
