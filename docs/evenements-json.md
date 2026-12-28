# Les événements de l'application en JSON

L'assistant root, `/usr/libexec/pixodrome/pixodrome-helper`, écrit un objet JSON par ligne sur sa sortie standard, au fil de l'application. La source est `crates/application/src/event.rs`, et `crates/application/tests/events.rs` fixe le format.

Une interface en Rust n'a pas à les lire elle-même : `pixodrome_application::session::apply` lance l'assistant, donne chaque événement, exécute les commandes de session, puis dit comment l'application s'est terminée.

## Appel

`pkexec /usr/libexec/pixodrome/pixodrome-helper ID…` : les identifiants à appliquer, dans l'ordre du plan, modifications puis restes (`Plan::ids_to_run`). Rien d'autre : l'utilisateur vient de `pkexec`, son bureau du gestionnaire de connexion, et les commandes du catalogue installé.

L'assistant refait les détections et refuse toute la liste si elle ne convient pas à la machine (ADR 0002). Il accepte tout plan calculé sur la même machine : un refus vient d'une interface boguée, ou d'une machine qui a changé depuis l'analyse. Montrer la raison et proposer une nouvelle analyse.

L'entrée standard ne sert qu'à demander l'arrêt : la fermer suffit, et la fin de l'interface, même tuée, a donc le même effet. La garder ouverte jusqu'au bilan ; lancé avec `< /dev/null`, l'assistant n'applique rien. La modification en cours se termine, les suivantes ne démarrent pas. En Rust, `Pkexec::stop` s'en charge.

`pkexec /usr/libexec/pixodrome/pixodrome-helper --update-system`, sans rien d'autre, lance la mise à jour préalable au lieu d'une application : voir plus bas.

L'assistant quitte la session du terminal : ni Ctrl+C ni la fermeture du terminal ne l'atteignent, ni ses commandes. L'interface doit donc transmettre Ctrl+C elle-même.

Codes de sortie de `pkexec` sans aucun événement : 126, l'utilisateur a fermé la demande de mot de passe ; 127, il n'est pas autorisé, ou l'assistant n'a pas pu démarrer. Dans les deux cas, rien n'a été exécuté.

## Format

`format`, dans le premier événement, vaut 1. Il augmente quand un programme existant ne comprendrait plus les événements ; un événement, un code ou un champ ajouté ne l'augmente pas. Ignorer un événement inconnu, et prévoir un affichage pour un code inconnu.

| `event` | Champs | Sens |
|---|---|---|
| `refused` | `format`, `reasons` | toute la liste est refusée, aucune commande n'a été lancée. Rien ne suit |
| `started` | `format`, `steps` (identifiants) | la liste est acceptée |
| `sleep-not-blocked` | `detail` : message du système, non traduit | la veille et l'extinction n'ont pas pu être bloquées. L'application continue : demander à l'utilisateur d'y veiller jusqu'au bilan |
| `step-started` | `id`, `position` (à partir de 1), `total` | le tour de cette modification, ou de ce reste, commence : ses commandes, ou d'abord sa vérification si seul root peut la faire |
| `output` | `id`, `line` | une ligne de leur sortie, erreurs comprises. Texte brut : retirer les caractères de contrôle avant de l'afficher |
| `transaction` | `id`, `removed`, `installed`, `updated`, `unexpected` ; `to_confirm`, seulement pour la mise à jour préalable | DNF a calculé ce qu'il ferait et n'a encore rien fait. À montrer dans cet ordre, chaque liste avec un mot et un symbole. Rien n'est envoyé s'il n'y a rien à faire |
| `step-finished` | `id`, `outcome` | elles sont finies ou sautées, et la vérification est faite |
| `session-step-started` | `id` | **donné par `session::apply`, jamais par l'assistant** : il a fini, et les commandes de session de cette modification commencent, sans root. Suivent leurs `output`, puis un second `step-finished`, avec son vrai résultat |
| `stop-requested` | aucun | l'arrêt est demandé. La modification commencée et pas encore finie se termine, et aucune autre ne démarre. Au plus une fois, entre `started` et `report` |
| `waiting-for-build` | | tout est fini, mais un pilote se compile encore en arrière-plan : le bilan attend sa fin, 20 minutes au plus. Dire de ne pas redémarrer |
| `mok-code` | `code` | **secret** : le code à taper à l'écran MOK, 6 lettres minuscules. Une seule fois par application, avant la première demande, et seulement s'il y en a une. À montrer aussitôt sans rien bloquer, puis de nouveau avec le bilan, qui ne le contient pas. Jamais à écrire dans un fichier |
| `restart-not-remembered` | aucun | le redémarrage attendu n'a pas pu être noté : s'il est refusé, rien ne le rappellera. L'application continue. Au plus une fois |
| `log-incomplete` | aucun | un journal ne peut plus être écrit, par exemple parce que le disque est plein : la suite y manquera. L'application continue. `session::apply` le donne aussi quand il s'agit de la copie |
| `report` | `steps` : `id` et `outcome` de chacune, dans l'ordre ; `driver_build`, absent si tout va bien : `unfinished`, la compilation n'a pas fini à temps ; `failed`, elle a échoué, ou une plus ancienne. Dans les deux cas, ne pas proposer de redémarrer ; `mok_screen`, absent sans `mok-code` : voir « Le code MOK » | le bilan, toujours en dernier |

Dans `transaction`, chaque paquet a `name`, `arch` et `version`, avec en plus :

- `removed` : `cause`, qui vaut `removed`, `replaced` (un paquet d'un autre nom prend sa place) ou `old-kernel` (ancien noyau que DNF retire d'habitude, ou module compilé pour lui) ;
- `updated` : `change`, qui vaut `upgrade`, `downgrade` ou `reinstall`, et `from`, l'ancienne version, parfois `null`.

`unexpected` donne les noms des paquets dont le retrait n'est pas déclaré : si la liste n'est pas vide, la transaction est bloquée et rien de ce qu'elle montre n'est fait. Sinon, DNF continue, mais peut encore échouer. Une transaction peut venir d'un programme laissé en arrière-plan par une étape précédente, comme `akmods` : `id` est l'étape en cours.

## Mise à jour préalable

`--update-system` prépare les mises à jour DNF, attend l'accord de l'utilisateur, puis les arme : le prochain démarrage les installe. L'assistant ne redémarre pas. En Rust, `pixodrome_application::update::session::update` s'en charge, et pose la question par `Interface::agrees`.

Les Flatpak sont mis à jour d'abord, sans attendre le redémarrage. Ceux de l'utilisateur le sont dans sa session, avant le mot de passe et jamais par l'assistant ; ceux du système le sont par l'assistant. Sans Flatpak, aucun événement. Un échec est seulement signalé, et la suite continue. **Un refus ou une annulation ne les défait pas** : après une phase `user-flatpaks` ou `system-flatpaks`, ne pas dire que rien n'a changé. Des Flatpak en attente n'exigent jamais à eux seuls une mise à jour.

| `event` | Champs | Sens |
|---|---|---|
| `refused` | comme plus haut | `no-session-user`, `already-running`, `lock-unavailable`, `unsupported-machine`, `unsupported-desktop`, `other-update-scheduled`, `transactions-not-controlled` ou `log-not-writable`. Rien ne suit |
| `update-started` | `format` | acceptée |
| `update-phase` | `phase` | ce qui commence : `user-flatpaks`, **donnée par `update::session::update`, jamais par l'assistant**, avant `update-started` ou `refused` ; `system-flatpaks` ; `preparing-module` et `building-module`, seulement avec le pilote NVIDIA de Terra : voir plus bas ; `preparing`, DNF télécharge et vérifie, sans rien installer ; `arming`, après l'accord ; `cleaning`, ce qui était préparé est supprimé. Ignorer une phase inconnue |
| `output`, `transaction` | `id` vaut `system-update` | comme pour une application, sauf les retraits : voir plus bas |
| `flatpaks-not-updated` | `installation` (`user` ou `system`), `names` | Flatpak n'a pas pu mettre à jour ceux-ci, ou leur dépôt n'a pas répondu. Liste vide : il n'a pas dit lesquels. Au plus une fois par installation. À rappeler avant la question ou avec le bilan |
| `module-build` | `kernel`, `position` (à partir de 1), `total` | le module du pilote NVIDIA va être compilé pour ce noyau |
| `module-not-built` | `kernel`, `messages` | cette compilation a échoué. La mise à jour continue : `preparing-module` revient, sans ce que cet échec met en attente. Les `messages` donnent les erreurs et le chemin du journal complet |
| `held-back` | `causes`, `packages` | ce que cette mise à jour laisse de côté parce que le pilote NVIDIA ne se compile pas, juste avant `preparing`. Rien n'est envoyé s'il n'y a rien. À montrer : voir plus bas |
| `update-ready` | aucun | tout est prêt, rien n'est armé. L'assistant attend la réponse |
| `update-changed` | aucun | l'utilisateur a accepté, mais ce qui est préparé n'est plus ce qui lui a été montré. Rien n'est armé : la préparation est supprimée puis refaite, avec un nouveau `transaction`, et `update-ready` revient si tout va bien. Poser de nouveau la question |
| `update-report` | `outcome` ; `left_behind` et `module_left_behind`, présents seulement s'ils valent `true` | toujours en dernier |

`sleep-not-blocked`, `stop-requested` et `log-incomplete` gardent leur sens. La veille et l'extinction ne sont pas bloquées pendant l'attente de la réponse.

**Retraits.** `to_confirm` donne les noms des paquets retirés, ou remplacés par un paquet d'un autre nom ; absent s'il n'y en a pas. Les montrer avant la question, avec le mot et le symbole de leur `cause`, et dire que l'accord vaut aussi pour eux. Les anciens noyaux n'y sont pas : un résumé suffit. Le noyau en cours d'utilisation est dans `unexpected`, et bloque la préparation. En Rust, `Interface::agrees` reçoit ces paquets. L'interface n'envoie aucun nom : l'assistant garde lui-même ce qu'il a montré, et le compare à ce que DNF a préparé avant d'armer.

**La réponse** est une ligne sur l'entrée de l'assistant, `accept`, et seulement après `update-ready`, une fois pour chacun. Toute autre ligne, `accept` envoyé trop tôt ou la fin de l'entrée annulent. Une commande DNF commencée se termine d'abord. Une fois l'accord donné, l'entrée ne compte plus, sauf après `update-changed` : si elle est fermée, tout est annulé. Tant que rien n'est armé, même un assistant tué ne laisse rien s'installer.

| `outcome` | Sens |
|---|---|
| `armed` | le lien `/system-update` a été relu : le prochain démarrage installe les mises à jour. L'interface demande alors le redémarrage |
| `nothing-to-do` | DNF n'a rien à préparer, même s'il annonçait quelque chose |
| `cancelled` | pas d'accord, ou arrêt demandé |
| `failed` (`reason`, `messages`) | les codes de `failed` plus bas, sauf `still-to-do`, et `not-armed` : le prochain démarrage n'installerait pas cette mise à jour, par exemple parce que Discover a armé la sienne entre-temps, qui reste en place |

**Une mise à jour déjà programmée** par un autre outil passe d'abord : une seule peut l'être à la fois. À regarder avant toute recherche, sans root, avec `update::scheduled::scheduled` : `PackageKit` (Discover), `FedoraUpgrade` (changement de version de Fedora par DNF), `Other`, ou `None`. Dans les trois premiers cas, ne rien préparer ni appliquer, même si le système est à jour : une transaction ordinaire annulerait celle de Discover. Proposer de redémarrer ; sans accord, ne rien faire. Au retour, chercher de nouveau ce qui reste. `None` vaut aussi pour les mises à jour de GNOME Software, que la nôtre remplace. Regarder alors `update::last::waits_for_restart` : si des mises à jour déjà acceptées n'attendent que leur redémarrage, proposer seulement celui-ci. `update::scheduled::downloaded_version` nomme une version de Fedora téléchargée mais pas programmée : dire, avant l'accord, que la préparation la remplace. La réparation du pilote NVIDIA reste possible, mais annule ce qui est programmé : le dire avant l'accord. Regarder de nouveau après chaque question. Exemple : `crates/cli/src/scheduled.rs`.

**Module NVIDIA.** Avec le pilote de Terra et sa carte, `preparing-module` cherche si la mise à jour change un noyau ou le pilote, et installe aussitôt les en-têtes nécessaires, d'où un `transaction`. Si oui, `building-module` puis un `module-build` par noyau : montrer l'avancement et dire de ne pas éteindre. Une compilation dure de 30 secondes à plusieurs minutes et ne donne qu'une ligne `output` toutes les 30 secondes. Un arrêt l'interrompt aussitôt, contrairement à une commande DNF. Après `update-changed`, seul ce qui manque est compilé. `module_left_behind` : des fichiers de cette compilation restent ; ils n'installent rien, et la mise à jour suivante les retire.

**Paquets en attente.** Chaque cause de `held-back` a `held`, ce qui attend (`kernel`, un nouveau noyau, ou `driver`, le nouveau pilote), sa `version`, le noyau `kernel` de la compilation et `reason` : `not-built`, la compilation a échoué ; `no-headers`, aucun en-tête trouvé pour ce noyau, qui reste : retirés des dépôts, ou dépôt sans réponse. `log` donne le chemin du journal de la compilation, lisible par un administrateur ; absent si elle n'en a pas laissé, par exemple sans place sur le disque. `packages` nomme, avec leur version, tous les paquets qui ne viennent pas à cause de cela. La même liste reste dans `/var/lib/pixodrome/held-back`, lue sans root par `update::held::held_back`. Rien n'est verrouillé : chaque mise à jour préalable réessaie tout.

**L'exigence** n'est pas contrôlée par l'assistant : c'est à l'interface de ne rien appliquer avant. `pixodrome_application::system_updates` dit, sans root, si DNF a quelque chose à installer : `None`, `Available`, `HeldBack`, ou `Unknown` avec sa cause, qui bloque aussi. `HeldBack` : il ne reste que les paquets en attente, dans ces versions précises ; les nommer avec leur cause, sans bloquer. `unreachable` nomme les dépôts tiers sans réponse, à montrer sans bloquer. `update::last::last_update` dit ce qu'est devenue la dernière mise à jour armée, après le redémarrage : `Installed` (`is_recent` : moins de 24 heures, ce qui suffit pour appliquer), `Failed` ou `NotRun` ; `None` si le système a été mis à jour autrement depuis un échec. `changed_since_start` nomme les paquets du système changés depuis le démarrage : proposer alors de redémarrer. Exemple complet : `crates/cli/src/requirement.rs`.

Une fois la mise à jour armée, l'assistant écrit `/var/lib/pixodrome/update.json`, lisible par tous : `at` (date), `boot_id` et `last_transaction`, le dernier numéro de l'historique de DNF. S'il reste une mise à jour en échec, il la supprime (`cleaning`) avant `preparing`.

Après `cancelled` et `failed`, ce qui était préparé est supprimé. `left_behind` dit que cela a échoué : conseiller `sudo dnf offline clean`.

**Avant de lancer l'assistant**, l'interface se renseigne elle-même, sans root et sans télécharger de paquet, avec `pixodrome_application::update::conditions`. Rien de cela ne passe par les événements.

| Fonction | À faire |
|---|---|
| `update_needs` | montrer `download`, en octets, avant l'accord. Si `shortages` n'est pas vide, dire où (`mount`), combien il faut (`needed`) et ce qui est libre (`free`), et ne pas lancer l'assistant. La compilation du module NVIDIA y est comptée, avec sa place dans `/tmp`. `None` : taille inconnue, le dire et continuer |
| `is_metered` | demander l'accord de télécharger sur cette connexion. Un état inconnu rend `false` : pas de question |
| `is_on_battery` | à `update-ready` : conseiller de brancher l'ordinateur, sans bloquer |

## Commandes de session

Certains réglages appartiennent à l'utilisateur, comme les extensions GNOME actives : l'assistant ne peut pas les changer. Il rend alors `session-pending`. Une fois terminé, `session::apply` exécute ces commandes (`user_commands`) sans root, dans l'ordre du bilan, puis la vérification, et remplace `session-pending` par le vrai résultat. Il ne donne `report` qu'ensuite : c'est toujours le dernier événement, et le seul bilan.

- Seules les modifications en `session-pending` sont concernées : leurs commandes root ont réussi. Un arrêt demandé laisse un bilan, donc elles sont finies aussi.
- Sans bilan (`Ending::Interrupted`), rien n'est exécuté dans la session. Rien n'est mémorisé non plus : la vérification répond encore « à faire », et relancer Pixodrome repasse les commandes root, sans effet, puis celles de session. Il en va de même si l'interface s'arrête entre les deux. Le mot de passe est redemandé.
- `Stop::request` répond `false` pendant les commandes de session : l'assistant est fini. Dans le terminal, Ctrl+C interrompt alors la commande, et relancer termine. Une interface graphique n'a qu'à les laisser finir, elles sont brèves.
- Un programme qui lit l'assistant sans `session::apply` doit les exécuter lui-même.

## Résultats

Une modification sautée ou non commencée n'a ni `step-started` ni `step-finished` : seul le bilan la cite.

Un échec n'arrête que ce qui en dépend, et celui d'une modification indispensable arrête tout. `failed`, dans `skipped`, nomme l'échec de départ, même s'il a d'abord fait sauter une autre modification. Quand une modification requise parmi plusieurs suffit, celle qui vient d'échouer ne compte pas, même si une ancienne version reste installée (décision du mainteneur, 25/12/2026).

`messages`, dans `failed`, reprend les dix dernières lignes non vides de `output`, la plus ancienne d'abord : aussi brutes ; la liste est vide si les commandes n'ont rien écrit.

**Sans `report` ni `refused`, l'application a été interrompue** : son résultat est inconnu, et une nouvelle analyse est nécessaire.

## Codes

Chaque code est dans `code`, avec ses paramètres à côté.

| Où | Codes |
|---|---|
| `outcome` | `applied` : commandes réussies, et vérification qui le confirme s'il y en a une ; `extensions-off` : appliquée, mais sans effet, car l'utilisateur a désactivé toutes les extensions GNOME ; Pixodrome ne change pas ce choix. Une réussite, à expliquer : elle sera active à la session qui suit leur réactivation ; seul `session::apply` le donne ; `already-done` : seul root pouvait le savoir, et ses commandes n'ont pas été lancées ; `awaiting-restart` : commandes réussies et demande enregistrée, mais rien n'est appliqué avant le redémarrage, où l'utilisateur confirme à l'écran MOK. Ni un échec, ni « appliquée » ; `unconfirmed` (`reason`) : commandes réussies, mais la vérification n'a pas répondu ; `session-pending` : commandes root réussies, restent celles de la session puis la vérification. Dans le bilan final, elles n'ont pas été lancées ; `failed` (`reason`, `messages`) ; `skipped` (`failed`, identifiants des échecs en cause) : pas lancée, car ce qu'elle requiert a échoué ; `not-started` : l'application s'est arrêtée avant, sur demande ou après l'échec d'une indispensable |
| `reason` de `failed` | `command-failed` (`exit_code`, `null` si un signal les a tuées) ; `command-not-run` : impossibles à lancer ; `still-to-do` : commandes réussies, mais la vérification répond « à faire » ou « mise à jour disponible », ou le reste est toujours là ; `unexpected-removal` (`packages`) : DNF aurait retiré ces paquets, que la modification ne déclare pas. Transaction bloquée, mais les précédentes de la même modification ont pu être faites ; `transactions-not-controlled` : le contrôle des transactions ne fonctionne plus, commandes non lancées ; `uncontrolled-transaction` : DNF a modifié des paquets pendant les commandes, sans passer par le contrôle. Un `dnf` lancé en même temps par l'utilisateur donne le même résultat ; celui d'un service (logithèque, `akmods`) est ignoré, sauf s'il retire un paquet ou le remplace par un autre d'un nom différent ; `not-armed` : seulement pour la mise à jour préalable |
| `reason` de `unconfirmed` | les codes de `state.reason` du plan : voir `plan-json.md`. `tool` n'y est pas filtré |
| `reasons` de `refused` | `no-session-user` : lancé par root, ou sans `pkexec` ; `already-running` : une application ou une mise à jour préalable est en cours sur cette machine, peut-être dans un autre terminal ; `lock-unavailable` : impossible de le savoir ; `invalid-catalogue` : le catalogue installé est illisible ou invalide ; `unsupported-machine` : ni Fedora 44 ni 45, ou système impossible à identifier ; `unsupported-desktop` : aucune session GNOME ou KDE ouverte pour l'utilisateur par le gestionnaire de connexion ; `empty-list` ; `transactions-not-controlled` : le contrôle des transactions ne bloque pas un retrait imprévu (greffon `libdnf5-plugin-actions` absent, désactivé ou sans réponse) ; `other-update-scheduled` : un autre outil a déjà programmé une mise à jour pour le prochain démarrage, que DNF annulerait. Une application n'est acceptée alors que pour réparer le pilote NVIDIA ; `log-not-writable` : le journal ne peut pas être créé ; puis les raisons propres à la liste, ci-dessous |
| `reasons` de `refused`, liste | `unknown` (`id`) : le catalogue n'a pas cette modification, ni de reste avec ses propres commandes sous ce nom ; `duplicate` (`id`) ; `other-desktop` (`id`, `desktops`), `not-detected`, `none-detected`, `ruled-out`, `undetermined` (`id`, `detections`) : ne convient pas à la machine, avec le sens de `plan-json.md` ; `ruled-out` et `undetermined` valent aussi pour les conditions d'un reste ; `awaiting-setup-mode` (`id`) : ses commandes exigent le Setup Mode ; `incompatible` (`ids`, deux) ; `missing-prerequisite` (`id`, `candidates`) : il lui faut une de ces modifications, ni appliquée ni dans la liste ; `wrong-order` (`id`, `after`) : doit venir après une de celles-ci ; `leftover-absent` (`id`) : ce reste n'est pas sur la machine ; `leftover-undetermined` (`id`, `reason`) : sa vérification n'a pas répondu ; `driver-module-missing` (`ids`) : le noyau en cours n'a pas le module du pilote NVIDIA installé, et celles-ci ne servent pas à le réparer (`plan-json.md`, « Module NVIDIA manquant »). `unknown` et `duplicate` cachent les autres raisons |

## Journal

L'assistant écrit un fichier par application dans `/var/log/pixodrome/`, au fil de l'eau : les événements, et les commandes root de chaque étape. Dossier `0700` et fichiers `0600`, à root. Une liste refusée n'en laisse pas. Si le fichier ne peut pas être créé, la liste est refusée avec `log-not-writable`.

`session::LogCopy` garde ce que l'interface reçoit dans `$XDG_STATE_HOME/pixodrome/` (par défaut `~/.local/state/pixodrome/`), pour l'utilisateur seul. La créer avant `session::apply`, dire à l'utilisateur si c'est impossible, et donner son chemin (`path`) avec le bilan. Une application qui n'a pas commencé n'en laisse pas.

- Nom : date et heure UTC, `2026-12-25_011211.042.log`. Les dix derniers sont gardés dans chaque dossier.
- Texte : les secondes depuis le début, puis l'événement. `|` précède une ligne de sortie, `$` une commande. Un événement nouveau s'écrit de lui-même, avec ses champs en JSON.
- La copie contient aussi les commandes de session et leur sortie, absentes du journal de root, que l'assistant a déjà terminé.
- Un dossier qui est un lien symbolique, qui appartient à un autre utilisateur ou qu'un autre peut modifier est refusé.
- Le retrait du RPM supprime `/var/log/pixodrome/`, une mise à jour non. Les copies restent : elles appartiennent aux utilisateurs.

**Secrets** : un texte secret a le type `Secret`, qui ne peut être ni sérialisé ni affiché. Un événement qui en contient un ne compile qu'avec `#[serde(skip_serializing)]`, et ne peut alors entrer dans aucun journal. Seul `Event::to_interface` l'écrit, pour l'interface. Le journal ne reconnaît pas un secret dans la sortie d'une commande : aucune ne doit l'afficher.

## Choix retenus

`SavedChoices` garde les choix de l'utilisateur avant un redémarrage, dans `resume.json`, à côté des copies du journal. La source est `crates/application/src/saved_choices.rs`.

- `saved_choices::remaining` dit, d'après `NextSteps` et le bilan, ce qui reste à faire ou à confirmer. `None` : ne rien proposer. Avant une application, donner `Plan::ids_to_run`.
- `SavedChoices::save` remplace les choix précédents. L'appeler avant de demander le redémarrage, seulement si l'utilisateur est d'accord. Un échec est à dire, sans rien empêcher.
- `SavedChoices::read` rend `None` si le fichier manque, a plus de 30 jours, ou n'est pas exactement ce que `save` écrit. Refaire l'analyse : ce fichier ne prouve rien.
- `SavedChoices::forget` : à l'abandon, ou quand la reprise n'a plus rien à faire. Les garder si l'utilisateur refuse le plan, ou si l'application échoue.

| Champ | Contenu |
|---|---|
| `format` | 1. Un autre nombre, ou un champ inconnu, fait ignorer le fichier |
| `saved_at` | secondes depuis 1970 |
| `boot_id` | identifiant du démarrage : le rappel ne s'affiche que s'il a changé |
| `awaited` | `restart`, `firmware` ou `offline-update` |
| `remaining` | identifiants de ce qui restait à faire ou à confirmer. Vide s'il ne restait que les réglages du firmware |
| `added`, `refused` | les choix, par identifiant |

Ni commande ni code MOK. L'utilisateur, ou un programme à lui, peut modifier ce fichier : seuls des identifiants de forme simple sont acceptés, et l'assistant juge la liste comme d'habitude.

Le rappel vient de `/etc/profile.d/pixodrome.sh`, qui lance `pixodrome-cli reminder` dans un terminal interactif si le fichier existe et appartient à l'utilisateur. bash et zsh le lisent, pas fish.

## Le code MOK

L'assistant tire un nouveau code à chaque application, quand une modification du catalogue va faire une demande (`mok_request`), et le donne à ses commandes sur leur entrée. Si elles l'écrivaient par erreur, `output` et `messages` auraient `******` à la place.

`mok_screen`, dans le bilan, dit ce qui attend le redémarrage :

- `requests` : `enroll`, `delete`, dans l'ordre à suivre à l'écran MOK. Vide : rien n'est enregistré, l'écran ne viendra pas et le code ne sert à rien. Une demande que `mokutil` n'a pas pu lire est comptée ;
- `code_is_certain` : `false` si toutes les commandes qui ont reçu le code ont échoué. Une demande plus ancienne attend alors peut-être encore, avec son propre code : conseiller de relancer avant de redémarrer.

L'interface :

1. montre le code dès `mok-code`, avec le conseil de le noter ou de le photographier, en minuscules, sans Maj ni Verr. Maj ;
2. le montre de nouveau avec le bilan, et les étapes de l'écran MOK ;
3. fait confirmer qu'il est noté avant de proposer le redémarrage, et ne le propose pas sinon ;
4. dit quoi faire s'il est perdu : `NextSteps::gives_new_mok_code` dit si relancer la même application, avec les mêmes choix, refait les demandes avec un nouveau code. Avec `eac-entry-later`, nommer les choix de son `add` : la question sur l'usage n'est pas reposée avant le redémarrage. Sinon, Secure Boot est inactif : « Continue boot » à l'écran MOK, et la clé sera redemandée une fois Secure Boot actif ;
5. sans bilan (application interrompue), montre aussi le code, comme incertain.

## Après le bilan

`applied` ne dit pas si l'effet est immédiat : c'est `takes_effect`, dans le plan. `pixodrome_application::NextSteps` croise le plan et le bilan, et dit ce qui attend un redémarrage ou une nouvelle session, ce qui reste à faire dans le firmware, et quels redémarrages proposer. La liste est vide si un redémarrage pourrait laisser la machine sans affichage ou incapable de démarrer : pilote non compilé (`driver_build`), ou modification marquée `needed_to_start` dans le catalogue (pilote, noyau, clé de signature) qui n'a pas abouti. L'échec d'une autre, un réglage de la mémoire par exemple, n'empêche rien. Toujours demander avant de redémarrer, puis appeler `session::restart` : voir « Demander le redémarrage ».

Si l'application a installé un noyau que rien ne signe, `unsigned_kernels` reprend l'avertissement `unsigned-kernels` du plan, avec les seuls noyaux installés : le bilan doit le répéter.

Pour Secure Boot, `firmware` reprend l'avertissement du plan (`plan-json.md`). Quand la clé personnelle vient d'être enrôlée, seul le redémarrage normal est proposé. De même quand le retrait de la clé d'`akmods` attend l'écran MOK en Setup Mode : `firmware` vaut alors `eac-entry-later`, et `not_ready` attend l'analyse suivante. Avec Secure Boot actif, le même avertissement est dans `eac_entry_later` : dire de relancer Pixodrome après le redémarrage, sans rien changer au reste. `not_ready` y compte toujours, car le prochain démarrage refuserait déjà ce qu'il nomme. `not_ready` reprend l'avertissement `not-ready-for-secure-boot` : tant qu'il est là, le redémarrage dans les réglages du firmware n'est pas proposé, ni le redémarrage normal si `at_next_start` vaut `true`. Dire quoi faire pour chaque élément. Pour `unfinished`, dire d'appliquer de nouveau sans refuser la modification : la refuser ne lève pas la prudence.

### Demander le redémarrage

`session::restart(restarter, bureau, redémarrage)` est la seule façon de redémarrer, vers le firmware comprise. Elle s'adresse à GNOME ou à KDE, qui laissent enregistrer les documents, et à `systemctl reboot` seulement si le bureau ne peut pas recevoir la demande. Un refus du bureau n'est jamais contourné.

- Elle ne rend la main qu'une fois le résultat connu, parfois après plusieurs minutes : l'appeler hors du fil de l'interface. Le bureau peut fermer l'interface avant.
- `NotRestarted::Cancelled` : annulé dans le bureau, ou empêché par une application. Ce n'est pas un échec : le dire comme tel. `NotRestarted::Failed` donne la raison, non traduite.
- Prévenir avant l'appel : sans réponse, GNOME redémarre après 60 secondes et KDE après 2 minutes, même avec un document non enregistré.
- Vers le firmware, la demande est faite à logind avant de s'adresser au bureau, puis retirée si le bureau refuse. Une interface que l'utilisateur interrompt pendant l'attente (`Ctrl+C`) appelle donc `SessionRestarter::give_up` avant de finir, et dit que le bureau peut encore redémarrer. Pas quand le terminal ou la fenêtre se ferme : le bureau ferme les applications pendant un redémarrage voulu, et le firmware doit alors s'ouvrir.
- `pixodrome-cli` passe par `restart::restart` (`crates/cli/src/restart.rs`), avec ses textes.

### Redémarrage refusé

Après chaque étape, l'assistant note ce qui attend le redémarrage dans `/run/pixodrome-restart.json` : écrit par root, lisible par tous, sans le code MOK. Tout démarrage vide `/run`, donc le rappel disparaît de lui-même, même après une coupure de courant. Seul `systemctl soft-reboot` garde ce dossier, mais il ne change pas de noyau non plus : le redémarrage reste attendu.

Le plan le lit et donne l'avertissement `restart-expected` (`plan-json.md`). `NextSteps` en tient compte : `after_restart` et `unfinished` contiennent aussi ce qui vient des applications précédentes, et `expected` dit qu'il y en a.

- S'il n'y a rien à appliquer, donner à `NextSteps::new` le bilan de `without_application` : le redémarrage est proposé de nouveau, sauf si un pilote se compile encore ou si sa compilation a échoué.
- Une modification de `unfinished` n'empêche plus de redémarrer dès qu'une application la réussit, ou que sa vérification la dit déjà faite. De même si une modification appliquée depuis, qui attend le redémarrage, l'annule.
- `earlier_mok_screen` : des demandes attendent l'écran MOK avec le code d'une application précédente. Rappeler les étapes, ou conseiller de relancer si `code_is_certain` vaut `false`. Dans les deux cas, faire confirmer que l'utilisateur a encore ce code avant de proposer le redémarrage.

## Données personnelles

`line` et `messages` sont la sortie brute des commandes : elle peut contenir le nom de l'utilisateur ou des détails du matériel. Les journaux aussi.
