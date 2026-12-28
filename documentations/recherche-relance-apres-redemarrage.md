# Recherche : relancer Pixodrome après un redémarrage ou une nouvelle session

Recherche du 27/12/2026, sans décision prise. « Essayé » : exécuté ce jour dans des conteneurs jetables, avec les vraies sessions `gnome-session` (Fedora 44 et 45) et Plasma 6.8.4 (Fedora 45), sans écran ni vraie carte graphique. « Lu » : vu dans le code source ou la documentation, pas exécuté.

## Verdict

| Interface | Faisable ? | Comment |
|---|---|---|
| GNOME | Oui | fichier XDG autostart à usage unique. La fenêtre s'ouvre, mais **dans la vue d'ensemble**, que GNOME affiche à l'ouverture de session |
| KDE Plasma | Oui | le même fichier. La fenêtre s'ouvre et devient active |
| TUI, dans un bureau | Oui, en nommant le terminal | `Terminal=true` marche sous GNOME, **pas sous KDE** |
| TUI, en tty ou SSH | Rappel seulement | une ligne à la connexion, jamais de lancement d'office |

« Reprendre » veut dire : refaire l'analyse, rendre les choix de l'utilisateur, montrer ce qui reste. Rien n'est appliqué sans un clic et un mot de passe.

## Mécanisme recommandé

Deux fichiers, écrits sans root par l'interface, au bilan, si l'utilisateur laisse cochée une option du type « Rouvrir Pixodrome après le redémarrage » :

1. `~/.local/state/pixodrome/resume.json` : version du format, date, `boot_id` (`/proc/sys/kernel/random/boot_id`), ce qui est attendu (`restart`, `new-session`, `offline-update`, `firmware`), identifiants ajoutés et refusés. Ni commande, ni code MOK.
2. `~/.config/autostart/<identifiant de l'application>.desktop` :

```ini
[Desktop Entry]
Type=Application
Name=Pixodrome
Exec=/usr/bin/pixodrome --resume
TryExec=/usr/bin/pixodrome
OnlyShowIn=GNOME;KDE;
```

`pixodrome --resume` est à écrire. C'est la commande unique de l'ADR 0001, donc un changement de bureau ne demande rien de plus. Elle :

1. quitte sans bruit si `resume.json` manque, est illisible ou trop ancien, et supprime alors les deux fichiers ;
2. quitte **en gardant** les fichiers si un redémarrage est attendu et que `boot_id` n'a pas changé : l'utilisateur a seulement rouvert sa session ;
3. sinon, supprime les deux fichiers **avant** d'ouvrir la fenêtre. Un plantage ne peut donc pas créer de boucle ;
4. refait l'analyse, qui seule dit ce qui a réussi. `resume.json` n'est jamais une preuve.

Une seule fenêtre par session (`GtkApplication`, `KDBusService`). Un lancement à la main supprime aussi les deux fichiers.

`/run/pixodrome-restart.json` ne suffit pas : tout démarrage le vide, ce qui est voulu. `/var/lib` serait commun à tous les utilisateurs et demanderait root. Le dossier d'état de l'utilisateur sert déjà à la copie du journal.

**Fait le 27/12/2026** : `resume.json` et la ligne de rappel, avec `pixodrome-cli apply --resume` et `--forget`. Le format est dans `docs/evenements-json.md`. Trois différences avec ce qui précède : le fichier garde aussi les identifiants de ce qui restait à faire, pour dire ce qui a changé ; il reste tant que la reprise n'est pas appliquée, puisque rien ne s'ouvre tout seul ; un fichier illisible est ignoré, pas supprimé. L'ouverture automatique attend la TUI.

## Options comparées

| Option | Avis |
|---|---|
| `~/.config/autostart`, supprimé après usage | **Recommandé.** Standard, propre à l'utilisateur, sans root. Essayé : lancé une fois, pas à la session suivante (GNOME 44 et 45) |
| Unité `systemd --user` du paquet, avec `ConditionPathExists=%S/pixodrome/resume.json` | **Solution de rechange.** Un seul fichier d'état, et le retrait du RPM enlève tout. Essayé sous GNOME 45 : ignorée sans le fichier, lancée avec. Mais invisible dans les réglages, et l'activation par défaut suit les règles de Fedora |
| `/etc/xdg/autostart` avec condition | Non. Un programme lancé à chaque session de chaque utilisateur, car GNOME n'évalue plus `AutostartCondition` (voir plus bas) |
| Portail Background | Non. Il écrit le même fichier dans `~/.config/autostart`, sans `TryExec` ni `OnlyShowIn`, et n'apporte rien à un programme hors bac à sable (lu, [`background.c`](https://github.com/flatpak/xdg-desktop-portal/blob/main/desktop-portal/background.c)) |
| Restauration de session GNOME | Non. Retirée en 49, code revenu en 50 mais désactivé et reporté ; toujours désactivé en 51 ([NEWS](https://gitlab.gnome.org/GNOME/gnome-session/-/blob/51.0/NEWS), et `gsm-manager.c`) |
| Restauration de session KDE | Non. C'est un réglage de l'utilisateur, et Fedora le met à « session vide » (`loginMode=emptySession`, paquet [`kde-settings`](https://src.fedoraproject.org/rpms/kde-settings) 44.1) |
| Notification seule | En complément. La HIG de GNOME dit de ne pas compter sur elle seule |

## Ce que les essais et les sources apprennent

**GNOME**
- `gnome-session` lance lui-même les fichiers autostart. Il n'utilise pas `xdg-desktop-autostart.target`, contrairement à KDE.
- `AutostartCondition` est ignorée en 50 et 51 : un fichier à condition fausse a été lancé (essayé ; [`gsm-app.c`](https://gitlab.gnome.org/GNOME/gnome-session/-/blob/51.0/gnome-session/gsm-app.c)). La condition doit donc être dans le programme.
- `OnlyShowIn`, `TryExec` et `Hidden` sont respectés (essayé).
- La fenêtre est affichée, mais la vue d'ensemble reste ouverte et la fenêtre n'est pas active (essayé). L'utilisateur la voit en miniature et clique. Une application peut fermer la vue d'ensemble par D-Bus (`OverviewActive`, essayé) : à ne pas faire, ce choix appartient au bureau.

**KDE**
- Plasma passe par [`systemd-xdg-autostart-generator`](https://www.freedesktop.org/software/systemd/man/latest/systemd-xdg-autostart-generator.html). `OnlyShowIn` devient un `ExecCondition` ; un `TryExec` absent supprime l'unité (essayé).
- **Le générateur ignore `Terminal=`** ([source](https://raw.githubusercontent.com/systemd/systemd/v262/src/xdg-autostart-generator/xdg-autostart-service.c)). Essayé : le programme démarre, sans terminal, donc invisible.
- La fenêtre est devenue active, sans jeton d'activation (essayé, avec une fenêtre Qt). KWin l'accorde si aucune autre fenêtre n'est active ([`activation.cpp`](https://invent.kde.org/plasma/kwin/-/blob/v6.8.4/src/activation.cpp)) ; sinon, elle peut seulement demander l'attention.
- Si l'utilisateur a choisi de restaurer sa session, Plasma relance Pixodrome resté ouvert, **sauf** si un fichier autostart porte le même nom que son lanceur. Essayé avec les outils de Plasma lancés à la main : nom différent, relancé ; même nom, pas relancé ([`restore.cpp`](https://invent.kde.org/plasma/plasma-workspace/-/blob/v6.8.4/startkde/session-restore/restore.cpp)). D'où le nom conseillé plus haut.

**TUI**
- `xdg-terminal-exec` est dans les dépôts de Fedora 44 et 45, mais aucun bureau ne l'exige, et sa [spécification](https://github.com/Vladimir-csp/xdg-terminal-exec) est encore une proposition.
- `Terminal=true` ouvre Ptyxis sous GNOME grâce à un [correctif de Fedora](https://src.fedoraproject.org/rpms/glib2/blob/f45/f/default-terminal.patch) (essayé, 44 et 45).
- Le plus sûr est que `pixodrome --resume` choisisse : `xdg-terminal-exec` s'il existe, sinon `ptyxis --standalone -- …` ou `konsole -e …` (ces deux commandes essayées), sinon une notification.
- En tty ou SSH : un petit fichier `/etc/profile.d/pixodrome.sh` affiche une ligne si `resume.json` existe et que `boot_id` a changé. Seulement dans un shell de connexion interactif : lancer un programme là gênerait `scp`, les scripts et les connexions automatiques. Sur Fedora, bash et zsh lisent ce dossier aussi dans un shell interactif sans connexion, comme celui d'un onglet de terminal ; fish ne le lit pas. Essayé le 27/12/2026 dans un conteneur Fedora 45 pour zsh et fish, et avec le RPM sur Fedora 44 et 45 pour bash, `ssh` et `scp` (`tests/containers/package.sh`).
- **Limite existante** : l'assistant root refuse une application sans session GNOME ou KDE ouverte (`unsupported-desktop`). En tty ou SSH seuls, reprendre permettrait de lire le plan, pas de l'appliquer.

## Scénarios limites

| Cas | Comportement proposé |
|---|---|
| Mise à jour DNF hors ligne, deux redémarrages | Le premier démarrage va dans `system-update.target`, sans session, puis redémarre toujours, même après un échec ([systemd](https://www.freedesktop.org/software/systemd/man/latest/systemd.offline-updates.html)). La relance vient donc au second |
| Mise à jour hors ligne en échec, ou jamais lancée | `boot_id` a changé, donc Pixodrome s'ouvre. Il doit lire le résultat (`dnf offline status`, `dnf offline log`), pas le supposer |
| Écran MOK confirmé, refusé ou manqué | L'analyse le voit. Si la demande a disparu, tout refaire donne un nouveau code. Ne jamais écrire l'ancien dans `resume.json` |
| Setup Mode du firmware | Même chose. Si l'utilisateur est ressorti sans rien changer, montrer de nouveau l'étape, sans relance automatique de plus |
| Simple fermeture de session | Relance si `new-session` est attendu. Sinon, attendre le redémarrage |
| Redémarrage repoussé de plusieurs jours | Les fichiers attendent. Proposition : les oublier après 30 jours |
| Machine qui ne démarre plus, puis réparée | Relance à la prochaine session, avec une analyse neuve |
| Autre utilisateur | Rien ne s'ouvre chez lui : les fichiers sont dans le dossier du premier |
| Session ouverte automatiquement | La fenêtre s'ouvre, mais `pkexec` demande toujours le mot de passe |
| Changement de bureau | `pixodrome` choisit l'interface. Si elle n'est pas installée, ouvrir la TUI. Autre bureau que GNOME et KDE : rien, les fichiers attendent |
| Démarrage sur l'entrée EAC | L'utilisateur veut jouer : notification plutôt que fenêtre, et fichiers gardés |
| RPM retiré | Essayé : avec `TryExec`, le fichier restant est ignoré. Le paquet ne doit pas l'effacer : Fedora interdit d'y toucher (ci-dessous) |

**Sécurité** : `resume.json` est modifiable par l'utilisateur, donc non fiable. Il ne contient que des identifiants, que l'assistant vérifie déjà (ADR 0002). La relance se fait sans root, et aucune règle polkit ne doit supprimer le mot de passe.

## Demander le redémarrage

Fait dans le ticket nº 93 (`crates/application/src/desktop_restart.rs`). Essayé le 27/12/2026 en machine virtuelle : GNOME 50 (Fedora 44), GNOME 51 et Plasma 6.8.4 (Fedora 45). KDE sur Fedora 44 n'a pas été essayé.

- `systemctl reboot` : autorisé sans mot de passe dans une session active, sauf si un programme le bloque. Il ne laisse pas le bureau demander d'enregistrer les documents ouverts. Il ne sert plus que si le bureau ne peut pas recevoir la demande.
- GNOME : `org.gnome.SessionManager.Reboot` ouvre une fenêtre qui nomme les applications ayant un document non enregistré, et ne répond qu'après elle. Annuler donne l'erreur `org.gtk.GDBus.UnmappedGError.Quark._g_2dio_2derror_2dquark.Code19` (`G_IO_ERROR_CANCELLED`), au message traduit. **Sans réponse, il redémarre après 60 secondes**, document enregistré ou non.
- Si Logiciels a préparé des mises à jour, cette fenêtre propose de les installer, case cochée au départ : le délai écoulé les installe. Si DNF en a déjà armé, elle devient « Redémarrer et installer les mises à jour », sans case, et l'annuler les laisse armées.
- KDE : `org.kde.Shutdown.logoutAndReboot` répond aussitôt, puis ferme les fenêtres ; chaque application peut demander d'enregistrer. Le résultat n'est jamais donné : le nom `org.kde.Shutdown` quitte le bus si l'utilisateur annule, et reste jusqu'au redémarrage sinon.
- KDE, après quelques secondes, montre une notification avec les applications encore ouvertes. **Sans réponse, il redémarre après 2 minutes et perd les documents**, même si l'utilisateur a répondu « Annuler » dans l'application : seule la notification annule.
- Konsole demande s'il faut fermer la fenêtre où `pixodrome-cli` attend le résultat. C'est le prix pour pouvoir dire qu'un redémarrage a été annulé ; le texte affiché avant prévient l'utilisateur. Ptyxis ne demande rien.
- Firmware : `SetRebootToFirmwareSetup` de logind d'abord, sans mot de passe dans une session active, puis la demande au bureau. logind garde ce choix : il faut l'effacer après une annulation, sinon un redémarrage ultérieur ouvrirait le firmware. `Ctrl+C` pendant l'attente laissait ce choix, même si le redémarrage était ensuite annulé dans KDE [essai du 28/12/2026, Fedora 44]. Depuis, `Ctrl+C` l'efface, et dit que le bureau peut encore redémarrer [essai du 28/12/2026 dans un conteneur Fedora 45, faux `gdbus` : les appels sont bien envoyés ; pas essayé avec un vrai logind]. La fermeture du terminal ne l'efface pas : KDE ferme Konsole pendant un redémarrage voulu. Avant tout redémarrage normal, le choix est lu (`RebootToFirmwareSetup`) et effacé, d'où qu'il vienne.
- Redémarrage hors ligne : `dnf offline reboot`, en root, donc par l'assistant. Il prépare le lien `/system-update`, puis redémarre. Un redémarrage ordinaire ne lance pas cette transaction. PackageKit permet de déclencher sa propre mise à jour sans mot de passe dans une session active (`trigger-offline-update`), mais pas une montée de version.
- Écrire les fichiers de reprise **avant** de demander le redémarrage, et les garder s'il est refusé.

## Règles

- **Autostart** : la [spécification](https://specifications.freedesktop.org/autostart/latest/) est un brouillon (0.5, 2006), mais GNOME et KDE la suivent. Un fichier de l'utilisateur l'emporte sur celui du même nom dans `/etc/xdg`.
- **Fedora** : un paquet ne contient rien sous `/home` et ne doit pas y modifier de fichiers ([guide](https://docs.fedoraproject.org/en-US/packaging-guidelines/)). L'application peut les écrire à l'exécution. Une unité active par défaut suit les [règles des services](https://docs.fedoraproject.org/en-US/packaging-guidelines/DefaultServices/). Un COPR n'y est pas tenu, mais autant les suivre.
- **HIG de GNOME et de KDE** : aucune règle trouvée sur le lancement automatique dans les pages consultées. Elles demandent des notifications rares et utiles ([GNOME](https://developer.gnome.org/hig/patterns/feedback/notifications.html), [KDE](https://develop.kde.org/hig/status_changes/)). Demander l'accord et ne relancer qu'une fois en respecte l'esprit : c'est notre lecture, pas une citation.

## À essayer en machine virtuelle

- [ ] GNOME 44 et 45 : aspect de la fenêtre dans la vue d'ensemble, clavier seul, lecteur d'écran. Une notification au même moment aide-t-elle ?
- [ ] KDE 44 et 45 : la fenêtre est-elle visible et active avec une autre application en autostart, et avec l'écran de bienvenue ?
- [ ] KDE avec « restaurer la session » : une vraie fermeture de session avec Pixodrome ouvert. Elle n'a pas abouti en conteneur, cause non cherchée.
- [ ] Mise à jour DNF hors ligne réussie, puis en échec : une seule relance, après le second redémarrage.
- [ ] Écran MOK accepté puis ignoré, et passage par le Setup Mode.
- [ ] Redémarrage refusé, puis session fermée et rouverte : rien ne s'ouvre et les fichiers restent.
- [x] Redémarrage demandé à GNOME et KDE avec un document non enregistré, et vers le firmware : essai P de `essai-machine-virtuelle.md`.
- [ ] Connexion automatique, second utilisateur, changement de bureau, entrée EAC.
- [ ] TUI : ouverture dans Ptyxis et Konsole, puis ligne affichée en tty et SSH, sans effet sur `scp`.
