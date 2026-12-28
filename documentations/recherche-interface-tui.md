# Recherche : règles pour l'interface en mode terminal (TUI)

Recherche du 27/12/2026, sur sources primaires. « Lu » : dans le texte ou le code cité. « Essayé ici » : sur Fedora 45, sans rien changer au système. Le reste n'est pas essayé.

## 1. Existe-t-il l'équivalent des HIG de GNOME et de KDE ?

**Non.** Aucun organisme ni projet de référence ne publie de guide d'interface reconnu pour les TUI plein écran. Il existe des normes sur des points précis, des conventions établies et des avis d'auteur. Pixodrome écrit donc ses propres règles, dans `interface-tui.md`, en s'appuyant sur les deux premiers.

| Texte | Statut | Ce qu'il vaut pour nous |
|---|---|---|
| [clig.dev](https://github.com/cli-guidelines/cli-guidelines/blob/main/content/_index.md) | Guide de référence des CLI | S'exclut lui-même : « This guide doesn't cover full-screen terminal programs ». Vaut pour `pixodrome-cli` ; ses principes sur Ctrl+C et les confirmations restent utiles |
| [IBM CUA, Basic Interface Design Guide](https://archive.org/details/common-user-access-basic-interface-design-ibm-corp) (SC26-4583, décembre 1989) | Norme d'entreprise, historique | Le plus proche d'une HIG du mode texte : couvre les terminaux « nonprogrammable ». F1 aide, F3 quitter, F12 annuler. Pensé pour les systèmes IBM, sans Unicode ni lecteur d'écran |
| [WCAG2ICT](https://www.w3.org/TR/wcag2ict-22/) (W3C, 11/12/2025) | Note du W3C, informative, sans exigence | Seul texte d'un organisme reconnu qui parle des applications en mode texte (annexe B). Ne donne pas de technique |
| [EN 301 549 v3.2.1](https://www.etsi.org/deliver/etsi_en/301500_301599/301549/03.02.01_60/en_301549v030201p.pdf) (2021) | Norme européenne | Dit ne pas traiter l'accessibilité des lignes de commande (11.0, note 4) |
| [ISO 9241-14](https://www.iso.org/standard/16886.html) (menus) et [9241-171](https://www.iso.org/standard/86308.html) (accessibilité logicielle) | Normes générales, payantes | Pas de guide propre aux TUI, d'après des extraits de recherche. Ni le texte ni la page ISO n'ont pu être lus |
| [POSIX](https://pubs.opengroup.org/onlinepubs/9799919799/basedefs/V1_chap11.html), [terminfo](https://invisible-island.net/ncurses/man/terminfo.5.html), [ECMA-48](https://ecma-international.org/publications-and-standards/standards/ecma-48/), [UAX 11](https://www.unicode.org/reports/tr11/) | Normes ou références techniques | Le terminal, pas l'ergonomie |
| [XDG Base Directory](https://specifications.freedesktop.org/basedir/latest/), [NO_COLOR](https://no-color.org/) | Conventions établies | Dossiers et couleurs seulement |
| [dialog](https://invisible-island.net/dialog/manpage/dialog.html), [newt](https://github.com/mlichvar/newt/blob/master/form.c), [nmtui](https://networkmanager.dev/docs/api/latest/nmtui.html) | Usage de fait | Tab, flèches, Entrée, Échap. Ils se contredisent : F12 **valide** dans newt et **annule** dans CUA |
| [Bubble Tea](https://github.com/charmbracelet/bubbletea), [Textual](https://textual.textualize.io/guide/design/), [Ratatui](https://ratatui.rs/) | Documentation de bibliothèque | Décrivent leur outil, pas une règle commune |
| [« Rules » de Julia Evans](https://jvns.ca/blog/2024/11/26/terminal-rules/) | Avis d'auteur, observations | `q` quitte une TUI, 16 couleurs au plus ; « lots of exceptions » |
| [Monospace Design TUI](https://coreyt.github.io/monospace-design-tui/), [VT-HIG](https://gist.github.com/subtleGradient/fd3d1ef74053d9ed3481b84a2c198751) | Avis d'auteur | Se disent « Standard » et « Guidelines ». Projets d'une personne ; le premier date de mars 2026 et a 13 étoiles sur GitHub. Idées à comparer, pas une autorité |

GitHub fait le même constat pour l'accessibilité : « there is no equivalent, comprehensive standard for the terminal and CLIs » ([article](https://blog.github.com/engineering/user-experience/building-a-more-accessible-github-cli/)).

### Accessibilité : la limite principale

- Une TUI n'expose que du texte, sans rôle ni état. Une barre de sélection dessinée, sans déplacer le vrai curseur, peut échapper aux lecteurs d'écran (WCAG2ICT, B.3).
- L'étude [Sampath et al., CHI 2021](https://research.google/pubs/accessibility-of-command-line-interfaces/), sur 12 développeurs, trouve déjà les CLI difficiles, car non structurées. Elle ne porte pas sur les TUI plein écran, et seul son résumé a été lu. Aucune étude sur celles-ci n'a été trouvée.
- GitHub (article ci-dessus) juge que les réaffichages constants et les indicateurs animés passent mal en synthèse vocale.
- Pratique retenue ailleurs : **quitter le plein écran**. `huh`, de Charm, a un mode accessible qui « will drop TUIs in favor of standard prompts » ([README](https://github.com/charmbracelet/huh/blob/main/README.md#accessibility)). La bibliothèque du mode texte d'Anaconda ajoute des lignes et ne les réécrit jamais ([simpleline](https://github.com/rhinstaller/python-simpleline)), pour les consoles série.
- Ratatui n'a ni focus ni état : un mainteneur ne voit pas de solution simple ([nº 2610](https://github.com/ratatui/ratatui/issues/2610), fermé le 02/11/2026 et devenu une discussion). Un contributeur y a essayé un prototype AT-SPI avec Orca ; rien n'est dans une version publiée au 28/12/2026. Textual a toujours les lecteurs d'écran dans sa [feuille de route](https://textual.textualize.io/roadmap/). [`tui-a11y`](https://crates.io/crates/tui-a11y) 0.1.0 (septembre 2026) publie un arbre AT-SPI pour Orca : expérimental, un auteur.
- Orca lit le terminal du bureau par un [script dédié](https://github.com/GNOME/orca/blob/main/src/orca/scripts/terminal/script.py). En console, [BRLTTY](https://brltty.app/doc/Manual-BRLTTY/English/BRLTTY.html) et [Speakup](https://github.com/torvalds/linux/blob/master/Documentation/admin-guide/spkguide.txt) lisent l'écran du noyau ; leur effet avec kmscon est à essayer.
