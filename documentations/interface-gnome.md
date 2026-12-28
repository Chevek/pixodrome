# Interface GNOME

Les règles de l'interface GTK 4 et libadwaita. À lire avant d'écrire, de changer ou de relire un de ses écrans ou de ses textes.

- Le contenu de chaque écran, dans l'ordre, et les règles communes aux trois interfaces : [interface-parcours.md](interface-parcours.md), à lire d'abord.
- Quand la faire, et ce qui est décidé : étape 7 de la [feuille de route](../docs/feuille-de-route.md).

Au 28/12/2026, aucune ligne de cette interface n'est écrite.

## Règles

Tirées des [GNOME HIG](https://developer.gnome.org/hig/), relues le 28/12/2026.

**Écrans et choix**

- Une chose à la fois, divulgation progressive ; automatiser ce qui peut l'être.
- Listes encadrées avec lignes prédéfinies (`AdwSwitchRow`, `AdwActionRow`, `AdwExpanderRow`), un contrôle par ligne, deux au plus.
- Un seul bouton « suggéré » ou « destructif » par vue, libellé par un verbe précis.
- Utilisable dès 1024×600 ; styles et couleurs Adwaita, personnalisation minimale.

**Messages**

- Un état qui dure, comme un redémarrage attendu : bannière (`AdwBanner`). Un événement, comme une erreur bénigne : toast. Un dialogue seulement en réponse à une action.
- Appliquer ne peut pas être annulé : un dialogue de confirmation est donc requis. « Annuler » vient en premier, Échap l'active, et Entrée n'est liée à aucun bouton.
- Progression : barre dans la vue, sans fenêtre à part, avec un texte comme « 3 sur 12 ».

**Textes**

- Majuscules à chaque mot (*header capitalization*) pour les titres, boutons et interrupteurs en anglais ; majuscule initiale seule pour les phrases.
- La HIG demande des mots familiers plutôt que ceux du système : titre par l'usage, terme Linux et équivalent Windows en sous-titre.

## Pages officielles

| Besoin | Page officielle |
|---|---|
| Principes | https://developer.gnome.org/hig/principles.html |
| Listes et lignes | https://developer.gnome.org/hig/patterns/containers/boxed-lists.html |
| Boutons | https://developer.gnome.org/hig/patterns/controls/buttons.html |
| Interrupteurs | https://developer.gnome.org/hig/patterns/controls/switches.html |
| Dialogues | https://developer.gnome.org/hig/patterns/feedback/dialogs.html |
| Bannières | https://developer.gnome.org/hig/patterns/feedback/banners.html |
| Toasts | https://developer.gnome.org/hig/patterns/feedback/toasts.html |
| Progression | https://developer.gnome.org/hig/patterns/feedback/progress-bars.html |
| Rédaction, majuscules | https://developer.gnome.org/hig/guidelines/writing-style.html |
| Tailles d'écran | https://developer.gnome.org/hig/guidelines/adaptive.html |
| Clavier | https://developer.gnome.org/hig/guidelines/keyboard.html |
| Accessibilité | https://developer.gnome.org/hig/guidelines/accessibility.html |
| Nom et icône | https://developer.gnome.org/hig/guidelines/app-naming.html |
| API libadwaita | https://gnome.pages.gitlab.gnome.org/libadwaita/doc/ |
| API Rust | https://docs.rs/libadwaita et https://docs.rs/gtk4 |

## Contraintes du projet

- Fedora 44 fournit libadwaita 1.9.4 et GTK 4.22 ; Fedora 45, 1.10.0 et 4.24 (`dnf repoquery`, 28/12/2026). N'utiliser que l'API 1.9, jusqu'à l'abandon de Fedora 44.

## Parcours validé

Des étapes qui se suivent. Leur contenu exact est dans [interface-parcours.md](interface-parcours.md).

1. **Analyse** : matériel, bureau, Btrfs, Secure Boot.
2. **Automatique** : chaque modification et sa raison.
3. **Vos choix** : modifications optionnelles, classées par usage, avec leur équivalent Windows.
4. **Résumé** : commandes exactes consultables, puis « Appliquer ».
5. **Progression**, puis bilan avec les échecs et le redémarrage éventuel.

Ce parcours date d'avant la mise à jour préalable, les questions sur Secure Boot et l'usage, et la reprise : leur place reste à décider.
