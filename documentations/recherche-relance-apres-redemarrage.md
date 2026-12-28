# Recherche : ouvrir Pixodrome tout seul après un redémarrage

La **relance** (`GLOSSARY.md`) : la fenêtre s'ouvre d'elle-même, une seule fois. **Rien n'en est écrit** : elle attend la TUI (étape 7). À lire avant de l'écrire, dans une interface ou une autre. Ce que le mainteneur en a décidé est dans la feuille de route, étape 7.

Ce qui existe déjà, les choix retenus, le rappel dans le terminal, `apply --resume` et la demande de redémarrage au bureau, est dans `mises-a-jour.md`.

Recherche du 27/12/2026. « Essayé » : exécuté ce jour dans des conteneurs jetables, avec les vraies sessions `gnome-session` (Fedora 44 et 45) et Plasma 6.8.4 (Fedora 45), sans écran ni vraie carte graphique. « Lu » : vu dans le code source ou la documentation, pas exécuté.

## Verdict

| Interface | Faisable ? | Comment |
|---|---|---|
| GNOME | Oui | fichier XDG autostart à usage unique. La fenêtre s'ouvre, mais **dans la vue d'ensemble**, que GNOME affiche à l'ouverture de session |
| KDE Plasma | Oui | le même fichier. La fenêtre s'ouvre et devient active |
| TUI, dans un bureau | Oui, en nommant le terminal | `Terminal=true` marche sous GNOME, **pas sous KDE** |
| TUI, en tty ou SSH | Rappel seulement, déjà fait | jamais de lancement d'office |

## Mécanisme proposé

En plus de `resume.json`, l'interface écrit sans root `~/.config/autostart/<identifiant de l'application>.desktop` :

```ini
[Desktop Entry]
Type=Application
Name=Pixodrome
Exec=/usr/bin/pixodrome --resume
TryExec=/usr/bin/pixodrome
OnlyShowIn=GNOME;KDE;
```

`pixodrome` est la commande unique de l'ADR 0001, qui choisit l'interface du bureau. `pixodrome --resume` :

1. sans choix utilisables (`SavedChoices::read`), supprime le fichier autostart et quitte sans bruit ;
2. si l'ordinateur n'a pas redémarré, quitte **en gardant** les fichiers : l'utilisateur a seulement rouvert sa session ;
3. sinon, supprime le fichier autostart **avant** d'ouvrir la fenêtre. Un plantage ne peut donc pas créer de boucle. `resume.json` reste, lui, jusqu'à ce que les choix soient appliqués ou abandonnés ;
4. refait l'analyse, qui seule dit ce qui a réussi.

Une seule fenêtre par session (`GtkApplication`, `KDBusService`). Écrire le fichier avant de demander le redémarrage, et le garder si celui-ci est refusé.

## Options comparées

| Option | Avis |
|---|---|
| `~/.config/autostart`, supprimé après usage | **Retenu.** Standard, propre à l'utilisateur, sans root. Essayé : lancé une fois, pas à la session suivante (GNOME, Fedora 44 et 45) |
| Unité `systemd --user` du paquet, avec `ConditionPathExists=%S/pixodrome/resume.json` | **Solution de rechange.** Un seul fichier d'état, et le retrait du RPM enlève tout. Essayé sous GNOME (Fedora 45) : ignorée sans le fichier, lancée avec. Mais invisible dans les réglages, et l'activation par défaut suit les [règles de Fedora](https://docs.fedoraproject.org/en-US/packaging-guidelines/DefaultServices/) |
| `/etc/xdg/autostart` avec condition | Non. Un programme lancé à chaque session de chaque utilisateur, car GNOME n'évalue plus `AutostartCondition` |
| Portail Background | Non. Il écrit le même fichier, sans `TryExec` ni `OnlyShowIn`, et n'apporte rien hors bac à sable (lu, [`background.c`](https://github.com/flatpak/xdg-desktop-portal/blob/main/desktop-portal/background.c)) |
| Restauration de session GNOME | Non. Retirée en 49, code revenu en 50 mais désactivé, toujours en 51 ([NEWS](https://gitlab.gnome.org/GNOME/gnome-session/-/blob/51.0/NEWS)) |
| Restauration de session KDE | Non. C'est un réglage de l'utilisateur, et Fedora le met à « session vide » (`loginMode=emptySession`, paquet [`kde-settings`](https://src.fedoraproject.org/rpms/kde-settings) 44.1) |
| Notification seule | En complément. La HIG de GNOME dit de ne pas compter sur elle seule |

## Ce que les essais et les sources apprennent

**GNOME**

- `AutostartCondition` est ignorée en 50 et 51 : un fichier à condition fausse a été lancé (essayé ; [`gsm-app.c`](https://gitlab.gnome.org/GNOME/gnome-session/-/blob/51.0/gnome-session/gsm-app.c)). La condition doit donc être dans le programme.
- `OnlyShowIn`, `TryExec` et `Hidden` sont respectés (essayé).
- La vue d'ensemble reste ouverte et la fenêtre n'est pas active : l'utilisateur la voit en miniature et clique (essayé). Une application peut fermer la vue d'ensemble par D-Bus (`OverviewActive`, essayé) : à ne pas faire, ce choix appartient au bureau.

**KDE**

- Plasma passe par [`systemd-xdg-autostart-generator`](https://www.freedesktop.org/software/systemd/man/latest/systemd-xdg-autostart-generator.html), contrairement à GNOME. `OnlyShowIn` et `TryExec` y sont respectés (essayé).
- **Le générateur ignore `Terminal=`** ([source](https://raw.githubusercontent.com/systemd/systemd/v262/src/xdg-autostart-generator/xdg-autostart-service.c)). Essayé : le programme démarre sans terminal, donc invisible.
- La fenêtre est devenue active, sans jeton d'activation (essayé, avec une fenêtre Qt). KWin l'accorde si aucune autre fenêtre n'est active ([`activation.cpp`](https://invent.kde.org/plasma/kwin/-/blob/v6.8.4/src/activation.cpp)) ; sinon, elle peut seulement demander l'attention.
- Si l'utilisateur restaure sa session, Plasma relance Pixodrome resté ouvert, **sauf** si un fichier autostart porte le même nom que son lanceur (essayé avec les outils de Plasma lancés à la main ; [`restore.cpp`](https://invent.kde.org/plasma/plasma-workspace/-/blob/v6.8.4/startkde/session-restore/restore.cpp)). D'où le nom du fichier : l'identifiant de l'application.

**TUI**

- `xdg-terminal-exec` est dans les dépôts de Fedora 44 et 45, mais aucun bureau ne l'exige, et sa [spécification](https://github.com/Vladimir-csp/xdg-terminal-exec) est encore une proposition.
- `Terminal=true` ouvre Ptyxis sous GNOME grâce à un [correctif de Fedora](https://src.fedoraproject.org/rpms/glib2/blob/f45/f/default-terminal.patch) (essayé, 44 et 45).
- Le plus sûr est que `pixodrome --resume` choisisse : `xdg-terminal-exec` s'il existe, sinon `ptyxis --standalone -- …` ou `konsole -e …` (ces deux commandes essayées), sinon une notification.

**Règles**

- La [spécification autostart](https://specifications.freedesktop.org/autostart/latest/) est un brouillon (0.5, 2006), mais GNOME et KDE la suivent. Un fichier de l'utilisateur l'emporte sur celui du même nom dans `/etc/xdg`.
- Un paquet Fedora ne doit rien contenir ni modifier sous `/home` ([guide](https://docs.fedoraproject.org/en-US/packaging-guidelines/)). L'application peut y écrire à l'exécution. Après le retrait du RPM, `TryExec` fait ignorer le fichier restant (essayé).
- Aucune règle trouvée sur le lancement automatique dans les HIG de [GNOME](https://developer.gnome.org/hig/patterns/feedback/notifications.html) et de [KDE](https://develop.kde.org/hig/status_changes/). Demander l'accord et n'ouvrir qu'une fois en respecte l'esprit : c'est notre lecture, pas une citation.

## Scénarios limites

| Cas | Comportement proposé |
|---|---|
| Mise à jour préalable, deux redémarrages | Le premier démarrage n'ouvre pas de session : la relance vient au second, réussite ou échec |
| Écran MOK ou Setup Mode refusé ou manqué | L'analyse le voit. Montrer de nouveau l'étape, sans autre relance automatique |
| Session fermée sans redémarrage | Rien, les fichiers attendent. `resume.json` n'est écrit que pour un redémarrage |
| Autre utilisateur | Rien ne s'ouvre chez lui |
| Démarrage sur l'entrée EAC | L'utilisateur veut jouer : une notification, et les fichiers sont gardés pour le démarrage suivant |
| Session ouverte automatiquement | La fenêtre s'ouvre, mais `pkexec` demande toujours le mot de passe |
| Changement de bureau | `pixodrome` choisit l'interface. Si elle n'est pas installée, ouvrir la TUI. Autre bureau que GNOME et KDE : rien, les fichiers attendent |

## À essayer en machine virtuelle, une fois écrit

- [ ] GNOME, Fedora 44 et 45 : aspect de la fenêtre dans la vue d'ensemble, clavier seul, lecteur d'écran. Une notification au même moment aide-t-elle ?
- [ ] KDE, Fedora 44 et 45 : la fenêtre est-elle visible et active avec une autre application en autostart, et avec l'écran de bienvenue ?
- [ ] KDE avec « restaurer la session » : une vraie fermeture de session avec Pixodrome ouvert. Elle n'a pas abouti en conteneur, cause non cherchée.
- [ ] Mise à jour préalable réussie, puis en échec : une seule relance, après le second redémarrage.
- [ ] Redémarrage refusé, puis session fermée et rouverte : rien ne s'ouvre et les fichiers restent.
- [ ] Connexion automatique, second utilisateur, changement de bureau, entrée EAC.
- [ ] TUI : ouverture dans Ptyxis et Konsole.
