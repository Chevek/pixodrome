# Interface TUI

Les règles de l'interface en plein écran dans un terminal, `pixodrome-tui`. À lire avant d'écrire, de changer ou de relire un de ses écrans ou de ses textes. Aucun guide reconnu n'existe pour les TUI : ces règles sont celles du projet, tirées de [recherche-interface-tui.md](recherche-interface-tui.md) (décision du mainteneur, 27/12/2026).

- Le contenu de chaque écran, dans l'ordre, et les règles communes aux trois interfaces : [interface-parcours.md](interface-parcours.md), à lire d'abord.
- Quand la faire, et ce qui est décidé : étape 7 de la [feuille de route](../docs/feuille-de-route.md).
- La sortie de `pixodrome-cli`, qui n'est pas une TUI : « Ce que `pixodrome-cli` fait déjà », plus bas.

## Tenir ce document à jour

Ce document a la même autorité que `interface-gnome.md` et `interface-kde.md`, mais aucun organisme ne le tient à jour pour nous.

- Un changement de la TUI qui touche une règle modifie ce document dans la même PR.
- Une règle qu'un test peut vérifier a son test, qui la cite. Les autres sont vérifiées à la relecture ou dans « À essayer ».
- Une règle contredite par un essai est corrigée ici, avec la date, au lieu d'être contournée dans le code.

État au 28/12/2026 : aucune ligne de la TUI n'est écrite, aucune règle n'a encore de test.

## Ce que `pixodrome-cli` fait déjà

À reprendre plutôt qu'à refaire. Tests : `crates/cli/tests/`.

- **Styles nommés par leur sens**, dans `crates/cli/src/style.rs` : `Failed`, `Warning`, `Action`… Aucun texte ne choisit une couleur. Rien hors d'un terminal, ni avec `NO_COLOR` non vide.
- **Couleurs** : celles du thème, sans le bleu, illisible sur fond noir dans plusieurs thèmes, ni couleurs en gras. Seule exception à la règle « jamais de couleur en dur » : les options et les citations d'un script, en bleu et orange fixes, choisis pour leur contraste.
- **Retour à la ligne** aux mots, à la largeur du terminal (`wrap.rs`). Une commande à recopier, ou une ligne à coller ailleurs, n'est jamais coupée.
- **Sorties des commandes** sans caractère de contrôle, avec le dernier état d'une barre de progression (`printable`, dans `apply.rs`).
- **Transactions DNF** : un mot et un symbole par paquet, `- remove`, `+ install`, `^ update`, `! blocked`.
- **Licence d'un logiciel** : page par page, à la hauteur du terminal, car une console ne garde rien de ce qui a défilé. Entrée passe à la page suivante, `e` va à la fin. La question est celle de l'installeur de DaVinci Resolve, `y` accepte (`license.rs`).
- **Ctrl+C et fermeture du terminal** demandent l'arrêt pendant l'application ou la désinstallation, et l'écho du terminal est rétabli après `pkexec` (`main.rs`).

## Règles

Statut : **N** norme ou texte d'un organisme, **C** convention établie, **P** choix du projet. Une règle N tirée de WCAG2ICT reste informative.

### Touches

| Règle | Statut et source |
|---|---|
| Tout se fait au clavier ; la souris est facultative, jamais nécessaire | N, WCAG 2.1.1 par [WCAG2ICT](https://www.w3.org/TR/wcag2ict-22/) |
| Flèches dans une liste, Tab et Maj+Tab entre zones, Espace coche, Entrée active | C, [dialog](https://invisible-island.net/dialog/manpage/dialog.html) |
| Échap annule ou revient, sans jamais rien appliquer | C, dialog |
| `?` et F1 ouvrent l'aide ; `q` quitte hors d'un champ de saisie | C, CUA pour F1, [J. Evans](https://jvns.ca/blog/2024/11/26/terminal-rules/) pour `q` ; P pour `?` |
| Ne pas utiliser F12 ; aucune action par touche de fonction seule | P, à cause du conflit entre CUA et newt |
| Toute lettre raccourci a un équivalent par Tab et Entrée, et n'agit pas pendant une saisie | P, inspiré de WCAG 2.1.4, qui demande plus : pouvoir désactiver ou changer la touche, ou la limiter au focus |
| Les touches utiles de l'écran sont écrites en bas, avec leur action | P, usage de CUA |
| Ctrl+C quitte avant l'application ; pendant, il demande l'arrêt après la modification en cours et le dit | C, [clig.dev](https://github.com/cli-guidelines/cli-guidelines/blob/main/content/_index.md) ; comportement de `docs/evenements-json.md` |
| Ne jamais promettre d'annuler une modification appliquée : « Arrêter », pas « Annuler ». Décocher un logiciel installé ne le désinstalle pas : c'est une [action à part](interface-parcours.md#désinstaller-un-logiciel), avec sa confirmation, jamais l'effet d'Espace dans la liste | P |

En mode brut, Ctrl+C et Ctrl+Z n'envoient plus de signal ([termios](https://man7.org/linux/man-pages/man3/termios.3.html)) : le programme doit les traiter lui-même.

### Affichage

| Règle | Statut et source |
|---|---|
| Complet en 80×24, sans perte. Plus petit : message avec la taille voulue, jamais de plantage. Se redessiner au redimensionnement | C, taille du VT100 dans terminfo ; P |
| Une colonne ; volet de détail seulement si la largeur le permet | P |
| Les 16 couleurs du thème, fond et texte par défaut du terminal ; jamais de fond imposé ni de couleur en dur | N pour le principe (WCAG2ICT, B.3) ; C, [GitHub CLI](https://blog.github.com/engineering/user-experience/building-a-more-accessible-github-cli/) |
| `NO_COLOR` non vide : aucune couleur ; gras et inversion restent permis | C, [no-color.org](https://no-color.org/) |
| Tout état a un mot et un symbole, jamais la couleur seule. L'élément actif a un repère texte (`>`), et le vrai curseur du terminal s'y trouve | N, WCAG 1.4.1 ; WCAG2ICT, B.3 pour le curseur |
| Repli ASCII pour cadres et symboles : `[x]`, `[ ]`, `>`, `-`, `...` | P |
| Mesurer les textes en colonnes, jamais en octets ni en caractères ; ne pas couper un caractère double | N, [UAX 11](https://www.unicode.org/reports/tr11/), qui prévient toutefois que la propriété seule ne suffit pas à un terminal |
| Cadres légers, ou aucun ; aucun alignement ne dépend d'un caractère « ambigu » | P. `─ │ ● → …` sont ambigus dans [Unicode 18](https://www.unicode.org/Public/UCD/latest/ucd/EastAsianWidth.txt) : 1 ou 2 colonnes selon le réglage. `✓` et `✗` ne le sont pas |
| Pas d'animation. La progression est un texte : « 3 sur 12 », nom, état | C, GitHub CLI |

### Parcours et sécurité

| Règle | Statut et source |
|---|---|
| Même contenu que les autres interfaces | P, [parcours commun](interface-parcours.md) |
| Résumé puis confirmation avant d'appliquer ou de désinstaller ; le focus initial n'est ni sur « Appliquer », ni sur « Désinstaller » | N pour la confirmation, WCAG 3.3.4 par analogie ; P pour le focus |
| Une licence défile dans son cadre, avec les flèches et Page suivante ; dessous, la case de l'accord est décochée, et « Suivant » désactivé sans elle. Échap refuse, et rien de ce qui est tapé pendant la préparation ne coche la case | P, [parcours commun](interface-parcours.md#la-licence) |
| Mode **lignes simples**, sans plein écran ni réécriture, au même contenu : option et variable d'environnement, annoncés dans l'aide | C naissante, `huh` et simpleline |
| Sans terminal en entrée et en sortie, ou avec `TERM=dumb` : ne pas ouvrir le plein écran, indiquer `pixodrome-cli` | P |
| Rétablir le terminal à la sortie, après un panic et après SIGTERM | C ; [Ratatui](https://github.com/ratatui/ratatui/blob/main/ratatui/src/init.rs) ne le fait que pour la sortie normale et le panic |
| Après la sortie, laisser dans le terminal un court bilan et le chemin du journal, **sans le code MOK** | P, `GLOSSARY.md` |
| Retirer les caractères de contrôle des sorties de commandes | P, déjà exigé par `docs/evenements-json.md` |

### Mot de passe : `pkexec`

Lu dans [`pkexec.c`](https://github.com/polkit-org/polkit/blob/127/src/programs/pkexec.c) et [`polkitagenttextlistener.c`](https://github.com/polkit-org/polkit/blob/127/src/polkitagent/polkitagenttextlistener.c) de polkit 127, version de Fedora 44 et 45 :

- Sans agent pour la session, `pkexec` crée **lui-même** un agent texte. Lancer `pkttyagent` est donc inutile ; sans `--fallback`, celui-ci remplacerait même l'agent graphique (`man pkttyagent`).
- Cet agent écrit directement sur le terminal de contrôle, coupe l'écho, puis lit jusqu'à `\n`. Dans une TUI, il abîmerait l'écran. Surtout, en mode brut, Entrée envoie `\r` : **la question ne finirait jamais**. Essayé ici avec un pseudo-terminal et les mêmes réglages, sans `pkexec`.
- Sans terminal de contrôle, il échoue.

**Règle (P)** : si une étape a besoin de root (`ApplyAuthorisation::needs_root`, `Uninstallation::needs_root`), avant `pkexec`, quitter l'écran secondaire et le mode brut, cesser de lire le clavier, écrire une phrase qui annonce la demande. Reprendre le plein écran au premier événement de l'assistant : `started` pour une application ou une désinstallation, `update-started` pour la mise à jour préalable. Pour celle-ci, `UpdatePreparation::run` met d'abord à jour les Flatpak de l'utilisateur, puis lance `pkexec` sans prévenir : suspendre l'écran dans `Helper::run`, en enveloppant `Pkexec`. Si `pkexec` finit avant (126, 127 ou `refused`), rétablir l'écho et expliquer. Faire de même avec un agent graphique, car la TUI ne sait pas lequel répondra. Ratatui documente cette [suspension](https://ratatui.rs/recipes/apps/spawn-vim/). Ne jamais demander ni transmettre le mot de passe soi-même.

### Console, SSH, tmux

- **Console du noyau** : 512 glyphes au plus ([documentation](https://docs.kernel.org/admin-guide/unicode.html)), donc ni chinois, ni japonais, ni coréen. Règle (P) : avec `TERM=linux` et l'une de ces langues, passer à l'anglais et le dire. `TERM=linux` n'annonce pas non plus d'écran secondaire (`infocmp`, essayé ici) : effacer l'écran en sortant.
- **Fedora 45** remplace cette console par [kmscon](https://fedoraproject.org/wiki/Changes/UseKmsconVTConsole), en espace utilisateur ; le préréglage systemd l'active. Une machine mise à jour depuis Fedora 44 peut garder l'ancienne ([témoignage](https://discussion.fedoraproject.org/t/no-kmscon/207455), et ce PC). Le paquet contient une police Unifont : le CJK y est plausible, non essayé.
- **SSH, tmux** : se fier à `TERM`, sans supposer 24 bits ni souris. L'application survit à la perte du terminal selon les règles déjà essayées (`essai-moteur.md`).

### Bibliothèque Rust

**Ratatui 0.30.2 avec crossterm 0.29**, seul choix bien placé :

| | [Ratatui](https://crates.io/crates/ratatui) | [crossterm](https://crates.io/crates/crossterm) | [Cursive](https://crates.io/crates/cursive) |
|---|---|---|---|
| Version | 0.30.2, 19/06/2026 | 0.29.0, 05/04/2025 | 0.21.1, 03/08/2024 |
| Dépôt actif en décembre 2026 | oui | oui | oui |
| Licence | MIT | MIT | MIT |
| Fedora 44 et 45 (`dnf repoquery`) | 0.30.2 | 0.29.0 | 0.21.1 |

- MIT est compatible avec l'AGPL-3.0. Ses dépendances directes et indirectes sont toutes sous licence permissive (`cargo tree`, essayé ici). Rust 1.88 au moins.
- Cursive fournit focus, dialogues et formulaires, que Ratatui laisse à écrire. Mais sa dernière version a plus de deux ans, et rien n'indique une meilleure accessibilité.
- Ratatui place les caractères doubles avec [`unicode-width`](https://crates.io/crates/unicode-width). Des défauts touchant les caractères doubles ont été corrigés après la version 0.30.2 : décalage de la ligne après certains émojis ([nº 2651](https://github.com/ratatui/ratatui/issues/2651)), et arrêt du programme si un caractère double occupe la toute dernière case de l'écran, sur un fond coloré ([nº 2695](https://github.com/ratatui/ratatui/issues/2695)). Donc aucun texte dans cette case et pas d'émoji dans l'interface (P), et essai en zh_CN, ja et ko avant de choisir la version.

## Décisions du projet

- **Paquet et commande** : `pixodrome-tui`, à part. `pixodrome` l'ouvre aussi quand il n'y a ni GNOME ni KDE (ADR 0001).
- **Lignes simples** : option `--plain` de la TUI, une question à la fois, même contenu. `pixodrome-cli` reste réservé aux scripts et au diagnostic.
- **Sans GNOME ni KDE** : le moteur choisit les modifications et donne l'avertissement (`untested-desktop`, `no-desktop`), selon le tableau de l'[ADR 0001](../docs/adr/0001-moteur-commun-deux-interfaces-natives.md#hors-de-gnome-et-de-kde). La TUI les montre, sans refaire la règle, et l'avertissement ne bloque rien. Elle nomme alors `dnf` et `fwupdmgr`, et dit avant de redémarrer que les applications seront fermées sans rien demander, ou que GNOME ou KDE, ouvert sur l'ordinateur, le demandera sur son écran ([règle](../docs/evenements-json.md#demander-le-redémarrage)).
- **Par SSH** : le parcours dit ce qui demande d'être devant l'ordinateur, et refuse le redémarrage vers le firmware. La TUI le montre, sans refaire la règle ([À distance](interface-parcours.md#à-distance)).
- **`tui-a11y`** est écarté tant qu'il reste expérimental.

## À essayer, en machine virtuelle

- `pkexec` depuis la TUI : terminal GNOME et KDE, console, SSH, tmux ; mauvais mot de passe, Ctrl+C, 126 et 127.
- Orca dans Ptyxis et Konsole, BRLTTY ou Speakup en console, avec et sans kmscon ; mode plein écran, puis mode lignes simples. Au mieux avec une personne qui les utilise.
- zh_CN, ja et ko : alignement dans Ptyxis, Konsole, tmux et kmscon.
- 80×24, redimensionnement, thèmes clair et sombre, `NO_COLOR`, `TERM=linux`, fermeture brutale du terminal.
