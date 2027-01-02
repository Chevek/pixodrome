# Les événements de l'assistant root en JSON

Ce que l'assistant root reçoit et écrit quand il applique des modifications, prépare la mise à jour préalable ou désinstalle un logiciel, et ce qu'une interface fait ensuite : bilan, écran MOK, redémarrage, reprise, journal. À lire pour écrire l'écran d'application d'une interface, ou un programme qui lit l'assistant.

- **Une interface écrite en Rust ne lit pas ces lignes elle-même** : `flow::ApplyAuthorisation::send`, pour une application, et `flow::UpdatePreparation::run`, pour la mise à jour préalable, dans `crates/application`, lancent l'assistant, donnent chaque événement et disent comment il s'est terminé. Elles ne rendent la main qu'à la fin : les appeler hors du fil de l'interface. Les types Rust portent les noms de ce document.
- Dans quel ordre montrer tout cela, et quelles questions poser : [parcours commun aux interfaces](../documentations/interface-parcours.md).
- Le plan, ses codes et ses avertissements : [plan-json.md](plan-json.md). Comment la mise à jour et le redémarrage marchent à l'intérieur, et leurs pannes : [mises-a-jour.md](../documentations/mises-a-jour.md). Où est quoi dans le code : [carte du code](architecture.md). Pourquoi l'assistant ne reçoit que des identifiants : [ADR 0002](adr/0002-assistant-root-par-identifiants.md).

La source est `crates/application/src/event.rs`. `crates/application/tests/events.rs` et `crates/application/tests/update.rs` fixent le format.

| Sujet | Section |
|---|---|
| Lancer l'assistant, l'arrêter, ses codes de sortie | [Lancer l'assistant](#lancer-lassistant) |
| Suivre une application | [Déroulement](#déroulement-dune-application), [événements](#événements-dune-application), [commandes de session](#commandes-de-session), [fichier à télécharger](#fichier-à-télécharger) |
| Comprendre un refus, un résultat, un échec | [Refus](#refus), [résultats](#résultats-dune-étape), [raisons d'un échec](#raisons-dun-échec) |
| Mise à jour préalable | [Avant de la lancer](#avant-la-mise-à-jour-préalable), [déroulement](#mise-à-jour-préalable), [question](#la-question-et-la-réponse), [module NVIDIA](#module-nvidia), [paquets en attente](#paquets-en-attente) |
| Désinstaller un logiciel, et le document de `pixodrome-cli uninstall --json` | [Désinstallation](#désinstallation) |
| Écran MOK et son code | [Le code MOK](#le-code-mok) |
| Redémarrer | [Après le bilan](#après-le-bilan), [demander le redémarrage](#demander-le-redémarrage), [redémarrage refusé](#redémarrage-refusé) |
| Rappel et reprise après le redémarrage | [Choix retenus](#choix-retenus) |
| Journaux | [Journal](#journal) |

## Lancer l'assistant

| Commande | Effet |
|---|---|
| `pkexec /usr/libexec/pixodrome/pixodrome-helper ID…` | une **application** : ces identifiants, modifications puis restes, dans l'ordre du plan (`Plan::ids_to_run`) |
| `pkexec /usr/libexec/pixodrome/pixodrome-helper --update-system` | la **mise à jour préalable**, sans autre argument |
| `pkexec /usr/libexec/pixodrome/pixodrome-helper --uninstall ID…` | la **désinstallation** de ces logiciels, et de rien d'autre : voir [Désinstallation](#désinstallation) |

**Seulement s'il a quelque chose à faire** (`Plan::needs_root`, `ApplyAuthorisation::needs_root` une fois les [fichiers](#fichier-à-télécharger) demandés, `Uninstallation::needs_root`) : voir [Sans root](#étapes-sans-root). Il ne reçoit jamais l'identifiant d'une étape qui n'a que des commandes de session, et la refuse (`nothing-for-root`).

L'assistant ne reçoit rien d'autre : l'utilisateur vient de `pkexec`, et les commandes du catalogue installé. Il cherche lui-même les bureaux installés, refait les détections, et refuse toute la liste si elle ne convient pas à la machine. Il accepte tout plan calculé sur la même machine : un refus vient d'une interface boguée, ou d'une machine qui a changé depuis l'analyse. Montrer la raison et proposer une nouvelle analyse.

**Sortie standard** : un objet JSON par ligne, au fil de l'eau.

**Entrée standard** :

| Pendant | Ce que l'interface écrit | Effet |
|---|---|---|
| une application, une désinstallation | n'importe quoi, ou la fin de l'entrée | demande l'arrêt : la modification en cours se termine, les suivantes ne démarrent pas |
| la mise à jour préalable | la ligne `accept`, après `update-ready` seulement | donne l'accord. Tout le reste annule : voir [la question](#la-question-et-la-réponse) |

- Garder l'entrée ouverte jusqu'au bilan. Lancé avec `< /dev/null`, l'assistant n'applique rien. La fin de l'interface, même tuée, demande donc l'arrêt. En Rust, `Pkexec::stop` s'en charge.
- L'assistant quitte la session du terminal : ni Ctrl+C ni la fermeture du terminal ne l'atteignent, ni ses commandes. L'interface transmet Ctrl+C elle-même.
- Il quitte aussi la session de l'utilisateur, pour sa propre unité systemd : même fermée de force, elle ne tue ni l'assistant ni ses commandes. L'interface, elle, est tuée, ce qui demande l'arrêt.

**Comment il se termine**. Le code de sortie ne dit rien du résultat : l'assistant rend 0 dès qu'il a pu démarrer, même après un refus ou un échec. Seul le dernier événement compte.

| Ce qui est reçu | `Ending` en Rust | Sens |
|---|---|---|
| `report` | `Finished` | le bilan |
| `refused` | `Refused` | rien n'a été exécuté |
| rien, code 126, ou tué par un signal | `Dismissed` | l'utilisateur a fermé la demande de mot de passe, ou fait Ctrl+C. Rien n'a été exécuté |
| rien, code 127 | `NotAuthorised` | mot de passe refusé, ou l'assistant n'a pas pu démarrer. Rien n'a été exécuté |
| rien, `pkexec` introuvable | `NotLaunched` | rien n'a été exécuté |
| des événements, sans `report` ni `refused` | `Interrupted` | **interrompue** : son résultat est inconnu, et une nouvelle analyse est nécessaire |

Pour la mise à jour préalable, `UpdateEnding` est `Finished`, avec `update-report`, ou `WithoutReport`, avec l'un des autres cas.

## Format

`format`, dans le premier événement, vaut 1. Il augmente quand un programme existant ne comprendrait plus les événements ; un événement, un code ou un champ ajouté ne l'augmente pas. **Ignorer un événement inconnu, et prévoir un affichage pour un code inconnu.** Cela arrive vraiment : le paquet peut être mis à jour pendant qu'une interface est ouverte.

- **Un code inconnu n'est jamais une réussite.** Un `outcome` inconnu compte comme un échec : ne pas dire que tout est appliqué, et retenir le redémarrage dans les mêmes cas. Un `driver_build` inconnu le retient aussi, et un `update-report` inconnu ne redémarre pas. Une raison inconnue laisse un refus, ou un échec, tel quel.
- En Rust, chaque énumération a pour cela une variante `Other`, qui garde le texte du code, sans les champs qui l'accompagnent. Elle reçoit aussi un code connu dont les champs sont incompréhensibles, comme une détection inconnue dans un refus. La fin du parcours (`flow::End`) suit déjà ces règles.
- Une ligne qui n'est pas du JSON est ignorée.

- Le nom de l'événement est dans `event`. Un code qui peut avoir des paramètres est dans `code`, avec eux à côté.
- Les champs marqués « absent si » manquent tout à fait, au lieu de valoir `null`.
- `line`, `messages` et `detail` sont des textes bruts, non traduits : retirer les caractères de contrôle avant de les afficher.

## Déroulement d'une application

1. `started`, ou `refused`, et rien ne suit.
2. `session-not-left`, si l'assistant n'a pas pu quitter la session de l'utilisateur, puis `sleep-not-blocked`, si la veille n'a pas pu être bloquée.
3. Pour chaque étape : `step-started`, puis `mok-code` la première fois qu'il en faut un, puis des `output` et des `transaction`, puis `step-finished`, puis parfois `restart-not-remembered`.
4. `waiting-for-build`, si un pilote se compile encore.
5. Donné par la bibliothèque, une fois l'assistant terminé : pour chaque étape de root qui a aussi des commandes de session, `session-step-started`, des `output`, puis un second `step-finished`. Ensuite, pour chaque [étape sans root](#étapes-sans-root) : `step-started`, des `output`, `step-finished`.
6. `report`, toujours en dernier.

`stop-requested` et `log-incomplete` peuvent venir à tout moment entre `started` et `report`. Une étape sautée, sans son fichier, inutile sans un autre ou non commencée n'a ni `step-started` ni `step-finished` : seul le bilan la cite. Des commandes qui échouent parce que la base des clés de RPM est occupée sont relancées, trois fois au plus : leurs `output` et leurs `transaction` peuvent donc se répéter.

## Événements d'une application

| `event` | Champs | Sens et conduite |
|---|---|---|
| `refused` | `format`, `reasons` | toute la liste est refusée, aucune commande n'a été lancée. Voir [Refus](#refus) |
| `started` | `format`, `steps` : identifiants | la liste est acceptée. La bibliothèque y ajoute les étapes sans root et celles qui sont laissées de côté, à la fin, et les compte dans `total` |
| `session-not-left` | `detail` : message du système | l'assistant n'a pas pu se placer dans sa propre unité systemd : fermer la session de force pourrait le tuer pendant une transaction. L'application continue : demander à l'utilisateur de ne pas fermer sa session avant le bilan |
| `sleep-not-blocked` | `detail` : message du système | la veille et l'extinction n'ont pas pu être bloquées. L'application continue : demander à l'utilisateur d'y veiller jusqu'au bilan |
| `step-started` | `id`, `position` à partir de 1, `total` | le tour de cette modification, ou de ce reste, commence : ses commandes, ou d'abord sa vérification si seul root peut la faire |
| `mok-code` | `code` | **secret** : le code à taper à l'écran MOK. Une seule fois par application, avant la première demande. À montrer aussitôt sans rien bloquer, puis de nouveau avec le bilan, qui ne le contient pas. Jamais à écrire dans un fichier. Voir [Le code MOK](#le-code-mok) |
| `output` | `id`, `line` | une ligne de la sortie des commandes, erreurs comprises |
| `transaction` | `id`, `removed`, `installed`, `updated`, `unexpected` ; `to_confirm`, absent s'il est vide | DNF a calculé ce qu'il ferait et n'a encore rien fait. Voir [ci-dessous](#ce-que-dnf-va-changer) |
| `step-finished` | `id`, `outcome` | l'étape est finie, et sa vérification faite. Voir [Résultats](#résultats-dune-étape) |
| `restart-not-remembered` | aucun | le redémarrage attendu n'a pas pu être noté : s'il est refusé, rien ne le rappellera. L'application continue. Au plus une fois |
| `stop-requested` | aucun | l'arrêt est demandé. L'étape commencée se termine, et aucune autre ne démarre. Au plus une fois |
| `log-incomplete` | aucun | un journal ne peut plus être écrit, le disque est peut-être plein : la suite y manquera. L'application continue. La bibliothèque le donne aussi pour la copie de l'utilisateur |
| `waiting-for-build` | aucun | tout est fini, mais un pilote se compile encore en arrière-plan : le bilan attend sa fin, 20 minutes au plus. Dire de ne pas redémarrer |
| `session-step-started` | `id` | **donné par la bibliothèque, jamais par l'assistant** : voir [Commandes de session](#commandes-de-session) |
| `report` | `steps`, `driver_build`, `kept_kernel`, `mok_screen` | le bilan |

Champs de `report` :

| Champ | Sens |
|---|---|
| `steps` | `id` et `outcome` de chaque étape, dans l'ordre de la liste |
| `driver_build` | absent si tout va bien. `unfinished` : la compilation d'un pilote n'a pas fini à temps, ou rien ne permet de le savoir. `failed` : elle a échoué, ou une plus ancienne. Dans les deux cas, **ne pas proposer de redémarrer** |
| `kept_kernel` | absent, sauf si cette application a lancé « Performance » et qu'un [noyau gardé](../GLOSSARY.md) est maintenant celui par défaut. `kernel`, `newest`, `driver_version` : comme dans l'avertissement [`kernel-kept`](plan-json.md#ancien-noyau-de-fedora) |
| `mok_screen` | absent s'il n'y a pas eu de `mok-code`. Voir [Le code MOK](#le-code-mok) |

### Ce que DNF va changer

Dans `transaction`, à montrer dans l'ordre retraits, installations, mises à jour, chaque liste avec un mot et un symbole. Rien n'est envoyé si DNF n'a rien à faire.

| Liste | Champs de chaque élément |
|---|---|
| `removed` | `name`, `arch`, `version`, `cause` : `removed`, retiré ; `replaced`, un paquet d'un autre nom prend sa place ; `old-kernel`, ancien noyau que DNF retire d'habitude, ou module compilé pour lui |
| `installed` | `name`, `arch`, `version` |
| `updated` | `name`, `arch`, `version`, `from` : l'ancienne version, parfois `null`, `change` : `upgrade`, `downgrade` ou `reinstall` |
| `unexpected` | des noms de paquets, dont le retrait n'est pas déclaré. Si la liste n'est pas vide, **la transaction est bloquée** : rien de ce qu'elle montre n'est fait |
| `to_confirm` | des noms de paquets. Seulement pour la mise à jour préalable : voir [la question](#la-question-et-la-réponse) |

Sinon, DNF continue, mais peut encore échouer. Une transaction peut venir d'un programme laissé en arrière-plan par une étape précédente, comme `akmods` : `id` est l'étape en cours.

## Refus

Les codes de `reasons`, dans `refused`. L'assistant s'arrête à la première cause, dans cet ordre. Seule la liste peut donner plusieurs raisons. Une désinstallation a les mêmes que ce qui est noté « les deux », et `invalid-catalogue`, `empty-list` et la liste.

| Code | Pour | Sens |
|---|---|---|
| `no-session-user` | les deux | lancé par root, ou sans `pkexec` |
| `already-running` | les deux | une application, une mise à jour préalable ou une désinstallation est en cours sur cette machine, peut-être dans un autre terminal |
| `lock-unavailable` | les deux | impossible de savoir s'il y en a une |
| `invalid-catalogue` | application | le catalogue installé est illisible ou invalide |
| `empty-list` | application | aucun identifiant |
| `unsupported-machine` | les deux | pas Fedora, version trop ancienne ou illisible, Fedora Atomic, ou système impossible à identifier |
| `version-too-recent` | les deux | cette version de Fedora est plus récente que toutes celles que l'assistant accepte, avec les champs `found` et `supported` du [plan](plan-json.md#machine-non-prise-en-charge) : dire de mettre Pixodrome à jour. Il vaut aussi pour réparer le pilote NVIDIA |
| `past-end-of-life` | les deux | cette version de Fedora est finie depuis plus de 30 jours, avec les champs `fedora`, `end` et `today` du [plan](plan-json.md#machine-non-prise-en-charge) : conseiller la montée de version, et de vérifier l'horloge. Il vaut aussi pour réparer le pilote NVIDIA |
| la liste | application | voir le tableau suivant |
| `other-update-scheduled` | les deux | une mise à jour est déjà programmée pour le prochain démarrage, et DNF l'annulerait. Dire de redémarrer d'abord. Une application est refusée quelle que soit cette mise à jour, même la nôtre, sauf pour réparer le pilote NVIDIA. Une mise à jour préalable ne l'est pas pour celles que DNF garde (GNOME Software, la nôtre) : elle les remplace |
| `transactions-not-controlled` | les deux | le contrôle des transactions ne bloque pas un retrait imprévu : greffon `libdnf5-plugin-actions` absent, désactivé ou sans réponse ([ADR 0007](adr/0007-transactions-controlees-sans-confirmation.md)) |
| `log-not-writable` | les deux | le journal ne peut pas être créé |
| `run-again` | application | toujours en dernier, après ce qui ne va pas dans la liste : root vient de laisser à tous ce qu'il est seul à pouvoir lire de la clé locale, et le plan de cette liste ne le savait pas. Dire de relancer Pixodrome avec les mêmes choix : le nouveau plan en tient compte |

Ce qui ne va pas dans la liste. `unknown` et `duplicate` cachent les autres.

| Code | Champs | Sens |
|---|---|---|
| `unknown` | `id` | le catalogue n'a pas cette modification, ni de reste avec ses propres commandes sous ce nom |
| `duplicate` | `id` | présent deux fois |
| `other-desktop` | `id`, `desktops` | faite pour un bureau qui n'est pas installé, quel que soit celui de la session |
| `not-detected`, `none-detected`, `ruled-out`, `undetermined` | `id`, `detections` | ne convient pas à la machine, avec le [sens du plan](plan-json.md#pourquoi-une-modification-est-écartée). `ruled-out` et `undetermined` valent aussi pour les conditions d'un reste |
| `awaiting-local-key` | `id` | c'est un noyau CachyOS, ce qui le met par défaut, ou ce qui remplacerait un pilote en place, avant que la clé locale, demandée par cette liste ou par une précédente, soit confirmée. Ou c'est un logiciel dont cette clé signera le module, comme la caméra virtuelle d'OBS Studio |
| `awaiting-universal-blue-key` | `id` | « Protected Games » remplacerait un pilote qui marche, ou peut-être, avant que la clé d'Universal Blue soit confirmée. Un pilote que root constate refusé par Secure Boot n'attend pas, ni la mise à jour de ce même pilote, que la même clé signe |
| `incompatible` | `ids`, deux | ces deux-là ne vont pas ensemble |
| `incompatible-with-computer` | `id`, `with` | ne va pas avec cette modification ou ce reste, qui est sur la machine ou que le prochain démarrage demande |
| `perhaps-incompatible-with-computer` | `id`, `with` | ne va pas avec ce reste, et rien ne dit s'il est sur la machine |
| `nothing-for-root` | `id` | elle n'a que des commandes de session : c'est à l'interface de les exécuter |
| `missing-prerequisite` | `id`, `candidates` | il lui faut une de ces modifications, ni appliquée ni dans la liste |
| `wrong-order` | `id`, `after` | doit venir après une de celles-ci |
| `leftover-absent` | `id` | ce reste n'est pas sur la machine |
| `leftover-undetermined` | `id`, `reason` | sa vérification n'a pas répondu. `reason` a les codes de [`state.reason`](plan-json.md#état-dune-modification) |
| `not-software` | `id` | désinstallation : ce n'est pas un logiciel. Rien d'autre ne se désinstalle |
| `not-installed` | `id` | désinstallation : ce logiciel n'est pas installé, et rien de ce que Pixodrome a rangé pour lui ne reste |
| `another-form` | `id`, `leftover`, `title`, `removed_with` | désinstallation : ce logiciel est là, mais sous une autre forme que Pixodrome ne désinstalle pas. `leftover` et `title` : le reste qui la décrit ; `removed_with` : la commande que l'utilisateur lance lui-même pour la retirer |
| `installed-undetermined` | `id`, `reason` | désinstallation : rien ne dit s'il est installé, ou s'il est là sous une autre forme. `reason` : comme `leftover-undetermined` |
| `software-open` | `id` | désinstallation : il est ouvert, peut-être sans fenêtre ou par un autre utilisateur. Dire de le quitter |
| `software-open-undetermined` | `id`, `reason` | désinstallation : rien ne dit s'il est ouvert |
| `would-erase-data` | `id`, `path` | désinstallation : ses commandes effaceraient ces données de l'utilisateur. Donner le chemin, et dire de les déplacer |
| `erased-data-undetermined` | `id`, `reason` | désinstallation : rien ne dit si elles en effaceraient |
| `driver-module-missing` | `ids` | le noyau en cours n'a pas le module du pilote NVIDIA installé, et ceci ne sert pas à le réparer. Voir [Module NVIDIA manquant](plan-json.md#module-nvidia-manquant) |

Code retiré : `unsupported-desktop`, le 31/12/2026 ([ticket nº 202](https://github.com/Chevek/pixodrome/issues/202)). L'assistant ne refuse plus un ordinateur sans GNOME ni KDE : seule une modification faite pour eux l'est, par `other-desktop`.

## Résultats d'une étape

Les codes de `outcome`, dans `step-finished` et dans `report`.

| Code | Sens et conduite |
|---|---|
| `uninstalled` | désinstallation seulement : commandes réussies, et sa vérification ne trouve plus le logiciel. Une réussite |
| `applied` | commandes réussies, et vérification qui le confirme s'il y en a une. **Ne dit pas si l'effet est immédiat** : c'est `takes_effect`, dans le plan |
| `parts-missing` (`parts`) | appliquée, mais sans ces parties, comme un greffon : les nommer. Ce qui la requiert continue. Tout n'est pourtant pas appliqué : une nouvelle application les réessaie |
| `already-done` | seul root pouvait le savoir : déjà faite, ses commandes n'ont pas été lancées |
| `awaiting-restart` | commandes réussies et demande enregistrée, mais rien n'est appliqué avant le redémarrage, où l'utilisateur confirme à l'écran MOK. Ni un échec, ni « appliquée » |
| `extensions-off` | appliquée, mais sans effet : l'utilisateur a désactivé toutes les extensions GNOME, et Pixodrome ne change pas ce choix. Une réussite, à expliquer : elle sera active à la session qui suit leur réactivation. Seule la bibliothèque le donne, jamais l'assistant |
| `unconfirmed` (`reason`) | commandes réussies, mais la vérification n'a pas répondu. `reason` a les codes de [`state.reason`](plan-json.md#état-dune-modification) ; `tool` n'y est pas filtré |
| `session-pending` | commandes root réussies ; restent celles de la session, puis la vérification. Dans le bilan final, elles n'ont pas été lancées |
| `failed` (`reason`, `messages`) | échec. `messages` : les dix dernières lignes non vides de sa sortie, la plus ancienne d'abord ; vide si elle n'a rien écrit |
| `skipped` (`failed`) | pas lancée, car ce qu'elle requiert a échoué, ou n'a pas eu son fichier ou l'accord à sa licence (les trois lignes suivantes). `failed` nomme les causes de départ, même si elles ont d'abord fait sauter une autre modification |
| `file-not-given` | pas lancée : il lui faut un [fichier à télécharger](#fichier-à-télécharger), que l'utilisateur n'a pas donné. Pour une mise à jour, la version en place reste, et ce qui en dépend est appliqué. Ni un échec, ni une réussite. Seule la bibliothèque le donne, jamais l'assistant |
| `license-not-accepted` | pas lancée : l'utilisateur a donné le fichier, mais n'a pas accepté la [licence](#licence-à-accepter) qui s'y trouve. Ni un échec, ni une réussite. Seule la bibliothèque le donne, jamais l'assistant |
| `license-not-shown` (`reason`) | pas lancée : la licence n'a pas pu être montrée, donc personne n'a pu l'accepter. `reason.code` : `no-space`, avec `needed` et `free`, en octets ; `not-prepared`, le fichier n'a pas pu être préparé ; `unreadable`, sa licence manque, est vide ou n'est pas un texte. Seule la bibliothèque le donne, jamais l'assistant |
| `not-needed` (`left_out`) | pas lancée : elle ne vient que [sur demande](../GLOSSARY.md), et tout ce qui la requiert est laissé de côté ; ou elle accompagne un logiciel laissé de côté (`accompanies`), et l'utilisateur ne l'a pas ajoutée. `left_out` nomme les logiciels en cause : fichier non donné, licence non acceptée ou non montrée. Root ne l'a pas reçue. Ni un échec, ni une réussite. Seule la bibliothèque le donne, jamais l'assistant |
| `not-started` | l'application s'est arrêtée avant, sur demande ou après l'échec d'une indispensable |

Un échec n'arrête que ce qui en dépend, et celui d'une modification indispensable arrête tout. Quand une modification requise parmi plusieurs suffit, celle qui vient d'échouer ne compte pas, même si une ancienne version reste installée (décision du mainteneur, 25/12/2026).

### Raisons d'un échec

Les codes de `reason`, dans `failed`, pour une étape comme pour la mise à jour préalable.

| Code | Sens |
|---|---|
| `command-failed` (`exit_code`) | une commande s'est terminée avec ce code. `null` si un signal l'a tuée |
| `command-not-run` | commandes impossibles à lancer, ou code MOK impossible à tirer. `messages` est alors vide |
| `still-to-do` | étape : commandes réussies, mais la vérification répond « à faire » ou « mise à jour disponible », ou le reste, ou le logiciel à désinstaller, est toujours là. **Mise à jour préalable** : ce dont le module NVIDIA a besoin n'a pas pu être établi |
| `unexpected-removal` (`packages`) | DNF aurait retiré ces paquets, que la modification ne déclare pas, ou qui sont ceux du noyau en cours ou par défaut. Transaction bloquée, mais les précédentes de la même modification ont pu être faites |
| `transactions-not-controlled` | le contrôle des transactions ne fonctionne plus, commandes non lancées |
| `uncontrolled-transaction` | DNF a modifié des paquets pendant les commandes, sans passer par le contrôle. Un `dnf` lancé en même temps par l'utilisateur donne le même résultat ; celui d'un service (logithèque, `akmods`) est ignoré, sauf s'il retire un paquet ou le remplace par un autre d'un nom différent |
| `not-armed` | mise à jour préalable seulement : le prochain démarrage n'installerait pas cette mise à jour. Aussi quand un autre outil, comme Discover, a programmé la sienne entre-temps, même avant la question : celle-ci reste en place |

## Commandes de session

Certains réglages appartiennent à l'utilisateur, comme les extensions GNOME actives : l'assistant ne peut pas les changer. Il rend alors `session-pending`. Une fois l'assistant terminé, `ApplyAuthorisation::send` exécute ces commandes (`user_commands`) sans root, dans l'ordre du bilan, puis la vérification, et remplace `session-pending` par le vrai résultat. Il ne donne `report` qu'ensuite : c'est toujours le dernier événement, et le seul bilan.

- Seules les modifications en `session-pending` sont concernées : leurs commandes root ont réussi. Un arrêt demandé laisse un bilan, donc elles sont finies aussi.
- Sans bilan (`Ending::Interrupted`), rien n'est exécuté dans la session. Rien n'est mémorisé non plus : la vérification répond encore « à faire », et relancer Pixodrome repasse les commandes root, sans effet, puis celles de session. Il en va de même si l'interface s'arrête entre les deux. Le mot de passe est redemandé.
- `Stop::request` répond `true` jusqu'au bilan. Un arrêt demandé pendant ces commandes les laisse finir, comme en root, et empêche seulement les étapes sans root qui suivent. Dans le terminal, Ctrl+C n'atteint pas la commande en cours.
- Un programme qui lit l'assistant sans cette bibliothèque doit les exécuter lui-même.

### Étapes sans root

Une étape peut n'avoir que des commandes de session (`commands` vaut `null`). L'[autorisation](#laccord-et-lautorisation) l'exécute alors en entier, sans que root la voie : elle fait le tri.

| Le plan | Ce qui se passe |
|---|---|
| aucune étape de root | ni `pkexec`, ni mise à jour préalable, ni refus à cause d'une mise à jour programmée. `started` vient de la bibliothèque |
| des deux sortes | mise à jour préalable et mot de passe comme d'habitude. Root passe en premier, puis les étapes sans root, dans l'ordre du plan. Sans mot de passe, ou si root refuse sa liste, rien n'est exécuté, même dans la session |

- **Mêmes règles des deux côtés** (`crates/application/src/in_order.rs`) : un échec ne fait sauter que ce qui en dépend, où que ce soit exécuté ; celui d'une indispensable arrête tout ; un arrêt laisse finir l'étape en cours.
- Le bilan est unique, dans l'ordre du plan. `driver_build`, `kept_kernel` et `mok_screen` viennent de root : sans lui, `flow::End` regarde lui-même si un pilote se compile avant de proposer un redémarrage attendu depuis une application précédente.
- Sans root, le seul journal est la copie de l'utilisateur. Rien n'empêche la veille ni une seconde application au même moment. Fermer le terminal demande l'arrêt, mais peut aussi interrompre la commande en cours : relancer reprend ce qui n'est pas fait.

### Fichier à télécharger

Une étape de session peut avoir besoin d'un fichier que seul l'utilisateur peut télécharger (`guided_step` vaut `downloaded-file` dans le [plan](plan-json.md#une-modification)). Le parcours le demande, dans `crates/application/src/flow/downloaded_file.rs`. Quand le demander, et la réponse par défaut : [parcours commun](../documentations/interface-parcours.md#le-fichier-à-télécharger).

| Appel | Ce qu'il donne |
|---|---|
| `Planned::offering_updates(catalogue, analyse)` | le plan avec les mises à jour des logiciels dont un fichier plus récent est dans Téléchargements, sans que l'utilisateur les ait ajoutés ; leurs identifiants sont dans `offered`, jamais dans les choix retenus. À appeler avant de montrer le plan d'une application, si l'utilisateur est là pour répondre. `SavedChoices::resume` le fait déjà |
| `flow::file_questions(plan)` | une `FileQuestion` par étape à exécuter qui en a besoin, dans l'ordre. Aucune si l'étape est seulement `incomplete` dans le [plan](plan-json.md#une-modification) : son fichier est déjà à sa place. `is_update` : le logiciel est là, et un fichier plus récent aussi ; sans réponse, il reste tel quel |
| `FileQuestion::look(machine)` | le fichier à proposer : le plus récent du dossier Téléchargements qui porte un tel nom, sauf s'il vient d'être refusé et n'a pas changé. À rappeler chaque fois que la question est montrée |
| `FileQuestion::can_open_page(machine)`, puis `open_page(executor)` | si l'utilisateur a un navigateur devant lui (un bureau, et pas à distance), puis l'ouvre. `false` : la page n'a pas pu s'ouvrir. L'adresse, `file.page`, se montre toujours |
| `FileQuestion::answer(machine, réponse, files)` | `FileAnswer::File`, un chemin complet, est jugé sans rien changer, et retenu dans `files`. `FileAnswer::Without`, la valeur par défaut, continue sans. Une erreur (`FileRefusal`) dit pourquoi le fichier ne va pas : la montrer, puis reposer la question |
| `flow::left_out(plan, files)` | ce qui ne sera pas exécuté, dans l'ordre du plan, avec le résultat que le bilan donnera : sans fichier, ce qui en dépend, et ce qui ne vient que pour eux. Seulement à montrer, à mesure que l'utilisateur répond : les préalables le calculent de nouveau, et ni root ni la session ne l'exécutent |

`files` commence par `GivenFiles::for_plan(plan)`, qui sait quels fichiers sont déjà à leur place, puis va dans `Preliminaries::given`. Les préalables retirent alors eux-mêmes du plan les mises à jour proposées que l'utilisateur a laissées, avec ce qui ne venait que pour elles : le bilan n'en dit rien. `Preliminaries::plan` est donc celui qu'il faut suivre ensuite. Sans aucune réponse, comme avec `--yes`, ces étapes finissent en `file-not-given`, ce qui ne vient que pour elles en `not-needed`, et le reste continue. Le chemin n'est donné qu'aux commandes de session de cette étape, dans `$DOWNLOADED_FILE` : ni l'assistant root, ni un événement, ni les choix retenus ne l'ont, et Pixodrome ne l'écrit dans aucun journal. Après un redémarrage, la question revient donc.

| `FileRefusal` | Sens |
|---|---|
| `Absent`, `NotAFile`, `Unreadable` | rien à ce chemin, ou l'utilisateur ne peut pas le voir ; un dossier, par exemple ; pas le droit de le lire |
| `Wrong` (`why`) | ce n'est pas le bon fichier. `why` : la raison du catalogue, en anglais, la fin d'une phrase ; parfois absente |
| `NotNow` (`why`) | c'est le bon fichier, mais autre chose empêche de l'installer, comme le disque débranché d'une bibliothèque de projets. `why` dit pourquoi, puis quoi faire. Le même fichier est proposé de nouveau |
| `SoftwareOpen` | le fichier n'a pas été regardé : il sert à mettre à jour un logiciel qui est ouvert. Dire de le fermer, puis de répondre de nouveau |
| `NotChecked` (`reason`) | la vérification n'a pas répondu, comme [`state.reason`](plan-json.md#état-dune-modification). Le fichier n'est pas accepté |

### Licence à accepter

Le fichier donné peut contenir une licence (`guided_step.license` dans le [plan](plan-json.md#une-modification)). Le parcours la fait accepter, dans `crates/application/src/flow/license.rs`, juste après chaque `FileQuestion::answer`. Chaque étape donne la suivante : une interface ne peut pas en sauter une, et si elle s'arrête en route, le logiciel finit en `license-not-accepted`. Règles et réponse par défaut : [parcours commun](../documentations/interface-parcours.md#la-licence).

| Appel | Ce qu'il donne |
|---|---|
| `flow::remove_left(machine)` | rien : supprime ce qu'une préparation a laissé quand l'ordinateur s'est arrêté. À appeler chaque fois que l'utilisateur vient appliquer quelque chose, avant tout le reste |
| `FileQuestion::license(machine, files)` | `None` : pas de licence, ou pas de fichier. Sinon une `Preparation`, avec la place nécessaire et la place libre (`space`), à dire avant de continuer. Une erreur (`LicenseProblem`) : la raison de `license-not-shown`, déjà notée dans `files` |
| `Preparation::run(machine, executor, files, on_line)` | prépare le fichier, parfois en plusieurs minutes, donc hors du fil de l'écran. `on_line` reçoit ce qui s'affiche, qui peut nommer le fichier : jamais dans un journal. Puis `LicenseStatus::ToAccept`, la question, ou `LicenseStatus::AlreadyAccepted`, si ce même texte a déjà été accepté |
| `LicenseQuestion::answer(réponse, files)` | `LicenseAnswer::Accepted`, ou `Refused`, la valeur par défaut. `text` est le texte entier, tel que dans le fichier : en retirer les caractères de contrôle avant de l'afficher |

`files` garde le dossier préparé, donné aux commandes de session de cette étape dans `$PREPARED_FOLDER`, et le supprime en disparaissant : **il doit disparaître avant qu'un redémarrage soit proposé**. Rendu à `given`, il passe des préalables à l'autorisation, et `send` le supprime avant de répondre. Si l'application ne commence pas, lâcher les préalables et l'autorisation suffit. Si l'interface est arrêtée ou tuée, un petit shell, lancé avec la préparation, le supprime à sa place. Ni le fichier, ni ce dossier ne vont à root, à un événement ou à un journal.

## Désinstallation

L'utilisateur désinstalle un **logiciel** (`GLOSSARY.md`) par une action à part, jamais par le plan. Raisons : [ADR 0013](adr/0013-seuls-les-logiciels-se-desinstallent.md). Dans quel ordre la montrer, et sa question : [parcours commun](../documentations/interface-parcours.md#désinstaller-un-logiciel).

**En Rust**, dans `crates/application/src/flow/uninstall.rs`, sans root et sans rien changer avant la dernière ligne :

| Appel | Ce qu'il donne |
|---|---|
| `flow::uninstall(machine, catalogue, id)` | `Uninstallation` : `software`, la liste de ce qui part, le logiciel nommé d'abord, puis ceux qui l'accompagnent (`accompanies`) et sont là, chacun avec `uninstall` (ses commandes et les paquets qui partent), `kept`, ce qui reste, et `data`, où sont les données de l'utilisateur, et `notices`, ce qu'il doit savoir de plus. Dure quelques secondes au plus : une taille trop longue à calculer est inconnue. Ou les raisons du refus, avec les codes de [Refus](#refus), avant toute question et tout mot de passe |
| `Uninstallation::request(answers)` | la demande, si `Answers::uninstall` vaut `true`. Sinon `None` : la touche Entrée, une fenêtre fermée ou une absence de réponse ne désinstallent rien |
| `UninstallRequest::send(…)` | lance l'assistant s'il y a quelque chose à faire en root, donne chaque événement, puis une fin (`Ending`), comme `ApplyAuthorisation::send` |

**La demande est jugée de nouveau**, par l'assistant pour ce qu'il retire, et avant lui par `UninstallRequest::send` pour ce que la session retire seule : une interface qui se trompe, ou un logiciel ouvert entre-temps, ne change rien. Un autre paquet qui a besoin du logiciel se voit plus tard, quand DNF calcule la transaction : elle est bloquée (`failed`, `unexpected-removal`), et `packages` le nomme.

**Le déroulement** est celui d'une application : `started`, puis pour chaque logiciel `step-started`, des `output` et `transaction`, `step-finished`, puis `report`. Des commandes de session (`uninstall_user_commands`) suivent celles de root, ou sont seules : comme pour [une application](#commandes-de-session), sans mot de passe dans le second cas, et une mise à jour programmée n'empêche alors rien. Il n'y a jamais de `mok-code` ni de `waiting-for-build`. Aucune mise à jour ne vient avant, aucun redémarrage n'est proposé après. Si plusieurs logiciels partent, root passe en premier : sans mot de passe, aucun ne part. Ensuite, l'échec de l'un n'arrête pas l'autre.

### Le document de `pixodrome-cli uninstall ID --json`

Un seul objet, écrit à la fin. Sans `--yes`, rien n'est demandé et rien n'est désinstallé.

| Champ | Sens |
|---|---|
| `format` | 1. Augmente dans les mêmes cas que celui des événements |
| `result` | voir le tableau suivant |
| `software` | `null` si rien n'est à proposer. Sinon `id`, `title`, `summary` (ce que font les commandes), `commands` (en root) et `user_commands` (dans la session), l'un des deux pouvant valoir `null`, `removes` (les paquets qui partent s'ils sont là), `with`, les logiciels qui partent avec lui, avec les mêmes champs jusqu'ici, et `kept` : `data`, les fichiers et réglages de l'utilisateur ; `libraries`, les autres paquets venus avec lui, même si rien n'en a plus besoin. `data`, tableau suivant. Et `notices`, des phrases en anglais, à montrer avant la question puis au bilan : ce que l'utilisateur ne devinerait pas, comme des raccourcis qui ne marcheront plus. Seulement celles qui concernent cet ordinateur |
| `reasons` | avec `refused` seulement : les codes de [Refus](#refus) |
| `report` | avec `finished` seulement : le `report` des événements |
| `detail` | avec `not-launched` seulement : le message du système |

`software.data` liste les données de l'utilisateur que le catalogue connaît et qui sont là, lues avant la désinstallation avec ses droits. Vide, il ne promet pas qu'il n'y en a aucune. Un dossier vide n'y est pas, ni un endroit contenu dans un autre.

| Champ | Sens |
|---|---|
| `holds` | ce que c'est, en anglais : « games, their saves and settings » |
| `path` | chemin complet, à montrer tel quel. `null` si rien n'a pu dire s'il y en a, ni où : le dire, car se taire ferait croire qu'il n'y en a pas |
| `bytes` | place prise sur le disque, en octets. `null` si elle est inconnue : trop longue à calculer, ou une partie est illisible |

| `result` | Sens | Code de sortie |
|---|---|---|
| `to-confirm` | possible, mais sans `--yes` : rien n'a changé | 7 |
| `refused` | refusé, avant le mot de passe ou par l'assistant : rien n'a changé | 7, ou 2 si l'identifiant est inconnu ou n'est pas celui d'un logiciel |
| `finished` | l'assistant a donné son bilan : lire `outcome` | 0 si tout est parti, sinon 8 |
| `dismissed`, `not-authorised`, `not-launched` | [pas de mot de passe, ou pas d'assistant](#lancer-lassistant) : rien n'a changé | 7 |
| `interrupted` | l'assistant s'est arrêté sans bilan : le résultat est inconnu | 8 |
| `unsupported-machine`, `invalid-catalogue` | comme pour [le plan](plan-json.md), avec `errors`, et sans `software` | 3, 5 |

## Avant la mise à jour préalable

L'assistant ne vérifie pas que le système est à jour : **c'est à l'interface de ne rien appliquer avant**, sauf si le plan n'a [aucune étape de root](#étapes-sans-root). Elle se renseigne elle-même, sans root et sans télécharger de paquet. Rien de cela ne passe par les événements. Les [préalables](#les-préalables) le font pour elle. Exemple complet : `crates/cli/src/preliminaries.rs`.

Exception : avec [`driver-module-missing`](plan-json.md#module-nvidia-manquant), la réparation du pilote passe avant toute mise à jour. Deux autres : [une étape inachevée dont le démarrage a besoin](#une-étape-inachevée-avant-les-mises-à-jour), et [un code MOK perdu ou incertain](#le-code-mok-avant-les-mises-à-jour).

### Les préalables

`flow::Preliminaries` (`crates/application/src/flow/preliminaries.rs`) commence à « Appliquer », à partir du plan et de ses choix. `next_step` rend une étape à la fois. L'interface la montre, donne la réponse si l'étape en attend une, puis demande la suivante. **Sans réponse, c'est non.** Abandonner les préalables n'applique rien et ne redémarre rien.

| `PreliminaryStep` | Ce que fait l'interface |
|---|---|
| `NothingAllowed` | le module du pilote NVIDIA manque et ce plan ne le répare pas : rien ne peut être appliqué. [`driver-module-missing`](plan-json.md#module-nvidia-manquant) dit quoi faire |
| `RepairCancels` | la réparation annule cette mise à jour programmée : le dire avant l'accord |
| `FirmwareUpdates` | annoncer ces mises à jour du firmware : `device`, `installed`, `available`. Pixodrome ne les installe pas. Sans cette étape, rien ne prouve qu'il n'y en a aucune |
| `Unfinished` | dire [ce qui est inachevé](#une-étape-inachevée-avant-les-mises-à-jour). `scheduled` : la mise à jour déjà programmée qui passerait d'abord ; `None` pour celles à installer. Avec `ApplyFirst`, et quelqu'un pour répondre, ce plan passe avant elles. Sinon, rien ne suit |
| `ScheduledUpdate` | dire qu'une mise à jour est déjà programmée, par qui, et qu'elle passe d'abord |
| `Build` | [un pilote se compile](#un-pilote-se-compile-avant-les-mises-à-jour), ou n'a pas pu l'être. S'il se compile, proposer d'attendre, puis rendre `build` à `waited` |
| `ScheduledRestart` | dire ce que fait le redémarrage. Avec un `code`, poser [ses questions](#le-code-mok-avant-les-mises-à-jour), puis donner les réponses à `answer`. Sans personne pour répondre, dire de redémarrer sans Pixodrome, après la compilation si `is_building` |
| `Restart` | les choix sont déjà retenus : le dire, [proposer ce redémarrage](#demander-le-redémarrage), et l'envoyer après un oui. Rien ne suit, même après un non |
| `AgreedRestart` | l'utilisateur vient d'accepter ce redémarrage, et les choix sont retenus depuis : le dire, et l'envoyer sans autre question. Rien ne suit, même s'il n'a pas lieu |
| `Search` | dire que la recherche peut durer quelques minutes, la lancer avec `run` hors du fil de l'interface, puis la rendre à `searched`. Voir [la recherche](#la-recherche) |
| `Searched` | la recherche est finie. `last` : ce qu'est devenue la dernière mise à jour préalable, si cela dit encore quelque chose. `unreachable` : dépôts tiers sans réponse, à montrer sans bloquer |
| `HeldBack` | il ne reste que les [paquets en attente](#paquets-en-attente) : les nommer avec leur cause, sans bloquer. `all_answered` vaut `false` si un dépôt n'a pas répondu : ne pas dire que le reste est à jour |
| `ChangedPackages` | le système est à jour, mais ces paquets ont changé depuis le démarrage : les nommer. Si `is_restart_advised`, proposer de redémarrer, puis donner la réponse à `answer` (`restart`). Sans oui, l'application continue, et rien n'est retenu |
| `UpdatesCanWait` | d'autres mises à jour sont sorties, mais les nôtres ont moins de 24 heures : avertir et continuer |
| `UnknownUpdates` | personne ne sait si des mises à jour attendent, avec la cause. **Jamais à dire « à jour ».** `can_wait` : les nôtres ont moins de 24 heures, cela suffit. Sinon rien ne peut être appliqué : proposer de réessayer, puis appeler `search_again` |
| `UpdatesFirst` | des mises à jour passent d'abord : voir [les installer](#installer-les-mises-à-jour-dabord). Sans personne pour répondre, dire de les installer autrement : les étapes suivantes disent seulement ce qu'il faut savoir pour cela |
| `CodeBeforeUpdates` | une demande de clé attend l'écran MOK : poser [ses questions](#le-code-mok-avant-les-mises-à-jour), puis donner les réponses à `answer`. `next`, avec les mêmes réponses, dit ce qui suit. Sans personne pour répondre, le dire seulement |
| `CalculateNeeds` | dire que le calcul peut durer, le lancer avec `run` hors du fil de l'interface, 3 minutes au plus, puis rendre `needs` à `calculated`. `replaced_fedora` : cette version de Fedora est téléchargée, mais pas programmée, et les mises à jour la remplacent. Le dire avant l'accord |
| `NotEnoughSpace` | pas assez de place : dire où (`mount`), combien il faut (`needed`) et ce qui est libre (`free`). Rien ne peut être téléchargé, et rien ne suit |
| `ProposedUpdates` | montrer ce que prennent les mises à jour, demander l'accord, puis le donner à `agree` |
| `PrepareUpdates` | l'accord est donné : lancer `preparation`, puis la rendre à `prepared`. Si `needs_presence`, rappeler avec la dernière question d'être devant l'ordinateur au redémarrage, à cause de l'écran MOK |
| `Files` | des fichiers que seul l'utilisateur peut télécharger manquent : poser les questions de `flow::file_questions`, pour `Preliminaries::plan`, et celles de leur licence ([comment](#fichier-à-télécharger)), dire ce que `flow::left_out` laisse de côté, puis rendre les réponses à `given`. Sans personne pour répondre, dire seulement ce qui est laissé de côté |
| `MokScreenOnSite` | la session est à distance, et ce plan peut demander une clé : dire que le prochain démarrage attendra alors quelqu'un devant l'ordinateur, sur l'écran MOK. Appliquer reste possible |
| `FinalAgreement` | demander s'il faut appliquer `changes`, puis rendre cette même liste à `accept` après un oui. Voir [l'accord](#laccord-et-lautorisation) |
| `NothingToApply` | le plan n'a rien à exécuter, peut-être parce que l'utilisateur a laissé les mises à jour qui lui étaient proposées. Le dire, puis passer à [la fin](#après-le-bilan), avec `Preliminaries::plan` |
| `Ready` | plus rien ne passe avant l'application, et l'utilisateur l'a acceptée : la lancer avec l'[autorisation](#laccord-et-lautorisation) de `authorise` |
| `Stopped` | s'arrêter : les étapes précédentes ont dit pourquoi, ou l'utilisateur n'a pas dit oui |

`may_have_changed_flatpaks`, à tout moment et donc aussi après `Ready` ou `Stopped` : des Flatpak ont pu être mis à jour, même si rien d'autre n'a changé. Ne jamais dire alors que rien n'a changé, ni pendant les préalables, ni si l'application ne commence pas. Tant que la préparation donnée n'est pas rendue, la réponse est `true`.

`is_attended` : `false` si personne ne peut répondre (`--yes`). Les étapes sont alors seulement à dire : rien n'est attendu, retenu ni redémarré. Seule exception, l'accord final, que l'utilisateur a pu donner d'avance : `--yes` accepte ce qui reste de la liste.

### L'accord et l'autorisation

`Ready` ne lance rien. `Preliminaries::authorise` donne alors un `flow::ApplyAuthorisation`, que rien d'autre ne fabrique, et dont `send` lance l'application. À utiliser aussitôt : elle ne sert qu'une fois, et seulement pour la liste acceptée. Elle emprunte les préalables : la prendre dans le fil qui appelle `send`. **Aucun autre chemin de la bibliothèque n'applique une liste.** Un programme peut lancer lui-même l'assistant, qui juge alors seul ce qu'il reçoit, mais pas si le système est à jour ([ADR 0012](adr/0012-un-parcours-commun-que-chaque-interface-mene.md)).

**Le clic sur « Appliquer » est déjà un accord** si l'interface donne dans `agreed_on` la liste qu'elle montrait au moment du clic (`Plan::ids_to_run`), et non celle du plan en main : c'est ce qui révèle un plan changé entre-temps. Il suffit si rien n'a été demandé depuis et si c'est toujours la liste à exécuter. Ce qui est seulement annoncé, comme un firmware ou des paquets en attente, n'y change rien. Une question sans rapport avec la liste, une étape inachevée qui passe avant les mises à jour, un code MOK à redonner, une mise à jour que la réparation du pilote annule ou un logiciel laissé de côté demandent un nouvel accord : `FinalAgreement`. Sans bouton, comme `pixodrome-cli`, `agreed_on` vaut `None` et l'accord est toujours demandé.

- `changes` : ce qui serait exécuté, dans l'ordre, sans ce qui est laissé de côté. Un accord sur une autre liste n'autorise rien.
- Liste vide, mais quelque chose est laissé de côté : aucun accord n'est demandé, et l'application ne donne que le bilan.
- Dans l'autorisation : `plan`, à donner à la fin ; `changes` ; `needs_root`, s'il faudra un mot de passe ; `may_have_changed_flatpaks`, comme ci-dessus.

`authorise` refuse avec sa raison, `AuthorisationRefusal` :

| Raison | Quand |
|---|---|
| `NothingToApply` | le plan n'a rien à exécuter |
| `UpdatesNotSettled` | les préalables n'ont pas laissé passer l'application. L'inverse ne veut pas dire que le système est à jour : des mises à jour peuvent encore attendre, avec moins de 24 heures pour les nôtres, ou parce que ce plan passe exceptionnellement avant elles |
| `NotAgreed` | personne n'a accepté, ou cet accord a déjà servi |
| `OtherList` | l'accord porte sur une autre liste |
| `UpdateScheduled` | une mise à jour a été programmée depuis, et root l'annulerait. Dire laquelle, et de relancer. Jamais si root n'a rien à faire, ni pour celle dont `RepairCancels` a parlé |

### La recherche

Les préalables la donnent, et disent seuls ce que sa réponse permet. Aucune autre fonction de la bibliothèque ne donne cette recherche, ni ce qui est déjà programmé.

- Elle commence à « Appliquer » et **vaut pour cette tentative**. Revenir aux choix abandonne les préalables, et le prochain « Appliquer » cherche de nouveau. Aucune limite en heures. Le résultat d'une recherche précédente est refusé.
- `SearchInProgress::run` demande toujours aux dépôts, sans root et sans télécharger de paquet : 5 minutes au plus. L'abandonner ne change rien.
- Seuls les dépôts de Fedora doivent répondre. Sans eux, l'état est inconnu, même si les autres n'ont rien.
- Une dernière mise à jour préalable réussie depuis moins de 24 heures suffit pour commencer, même si d'autres attendent ou si l'état est inconnu.
- `last` n'est donné qu'une fois, et seulement s'il dit quelque chose de l'ordinateur d'aujourd'hui : une réussite de moins de 24 heures (`Installed`), ou un problème tant que le système n'est pas à jour. `Failed` : `messages` de DNF, vide si l'utilisateur ne peut pas les lire. `NotRun` : rien n'a été installé.
- Le redémarrage conseillé (`ChangedPackages`) vient après la question sur [un pilote qui se compile](#un-pilote-se-compile-avant-les-mises-à-jour). Il n'est pas proposé si le plan rappelle déjà un redémarrage.

### Mise à jour déjà programmée

Une seule peut l'être à la fois. Les préalables le regardent avant toute recherche, et après elle si l'application peut commencer sans notre mise à jour préalable. L'[autorisation](#laccord-et-lautorisation) le regarde de nouveau, après l'accord sur l'application. `flow::ScheduledUpdate` dit de qui elle est :

| De qui | Ce que font les préalables |
|---|---|
| `OfOther` : `PackageKit` (Discover), `FedoraUpgrade` (changement de version de Fedora par DNF) ou `Other` | rien n'est préparé ni appliqué, même si le système est à jour : une transaction ordinaire annulerait celle de Discover. Ils donnent le redémarrage ; sans accord, rien. Au retour, chercher de nouveau |
| `Ours` : des mises à jour déjà acceptées, qui n'attendent que leur redémarrage | ils donnent seulement ce redémarrage |
| `OfOther` : `Updates`, d'autres mises à jour que DNF garde, de GNOME Software par exemple | la recherche vient d'abord : notre mise à jour préalable les remplace, sans rien demander de plus. Mais si l'application commencerait sans elle (système à jour, paquets en attente d'un module, ou nôtre de moins de 24 heures), même conduite que pour `PackageKit` |

Rien n'est programmé tant que DNF a seulement téléchargé quelque chose.

La réparation du pilote NVIDIA reste possible, mais annule ce qui est programmé : le dire avant l'accord.

### Installer les mises à jour d'abord

Les préalables les installent, et donnent seuls leur redémarrage. Dans cet ordre : [une étape inachevée](#une-étape-inachevée-avant-les-mises-à-jour), `UpdatesFirst`, [un pilote qui se compile](#un-pilote-se-compile-avant-les-mises-à-jour), [le code MOK](#le-code-mok-avant-les-mises-à-jour) et la présence devant l'ordinateur à distance, ce que prennent les mises à jour, l'accord, la préparation, puis le redémarrage. Rien n'est téléchargé avant l'accord.

`ProposedUpdates` donne :

| Champ | Ce que l'interface en fait |
|---|---|
| `download` | montrer la taille, en octets. 0 : DNF ne trouve rien à installer. `None` : ni la taille ni la place ne sont connues, le dire ; cela n'empêche rien. La compilation du module NVIDIA est comptée dans la place, dans `/tmp`, ou dans `/var/tmp` si `/tmp` est trop petit |
| `updates_flatpaks` | dire que les Flatpak sont mis à jour aussi, sans attendre le redémarrage, et que leur taille n'est pas connue |
| `is_metered` | la connexion est limitée : demander un second accord, `on_metered`. Un état inconnu vaut `false` |

`agree` reçoit un `UpdateAgreement` : `install`, et `on_metered` si la connexion est limitée. Sans les accords nécessaires, rien ne suit.

`UpdatePreparation::run` lance la [mise à jour préalable](#mise-à-jour-préalable). Elle garde sa forme : elle appelle l'interface (`update::session::Interface`) pour montrer l'avancement et poser la dernière question. Une fenêtre la lance donc dans un fil à part. À cette question, conseiller aussi de brancher l'ordinateur si `update::conditions::is_on_battery`, sans bloquer. Ce qu'elle rend sert seulement à montrer le résultat ; la suite vient des préalables :

| La préparation | Suite des préalables |
|---|---|
| `armed` | `AgreedRestart` : l'utilisateur vient d'accepter ce redémarrage. Les choix ne sont retenus qu'à ce moment |
| `nothing-to-do` | l'application peut suivre |
| `cancelled`, `failed`, résultat inconnu ou fin sans bilan | `Stopped` |
| pas rendue, ou celle d'une tentative précédente | `Stopped` |

## Mise à jour préalable

`--update-system` prépare les mises à jour DNF, attend l'accord de l'utilisateur, puis les arme : le prochain démarrage les installe. L'assistant ne redémarre pas. En Rust, `flow::UpdatePreparation::run` s'en charge, et pose la question par `Interface::agrees`. Les [préalables](#installer-les-mises-à-jour-dabord) la donnent, une fois les accords obtenus.

Déroulement :

1. `update-phase` `user-flatpaks`, avant le mot de passe : les Flatpak de l'utilisateur, dans sa session.
2. `update-started`, ou `refused`, et rien ne suit.
3. `system-flatpaks` : ceux du système.
4. `cleaning`, si une mise à jour en échec est encore là.
5. `preparing-module`, puis `building-module`, avec le pilote NVIDIA de Terra : voir [Module NVIDIA](#module-nvidia). Puis `held-back`, si des paquets attendent.
6. `preparing` : `transaction`, puis `update-ready`, et l'assistant attend la réponse.
7. Avec l'accord : `arming`. Si ce qui est préparé a changé, `update-changed`, et retour à l'étape 5. Sans accord, ou après un échec : `cleaning`.
8. `update-report`, toujours en dernier.

| `event` | Champs | Sens et conduite |
|---|---|---|
| `refused` | `format`, `reasons` | voir [Refus](#refus) |
| `update-started` | `format` | acceptée |
| `update-phase` | `phase` | ce qui commence. Voir le tableau suivant |
| `output`, `transaction` | `id` vaut `system-update` | comme pour une application |
| `flatpaks-not-updated` | `installation` : `user` ou `system`, `names` | Flatpak n'a pas pu mettre à jour ceux-ci, ou leur dépôt n'a pas répondu. Liste vide : il n'a pas dit lesquels. Au plus une fois par installation. À rappeler avant la question ou avec le bilan |
| `module-build` | `kernel`, `position` à partir de 1, `total` | le module du pilote NVIDIA va être compilé pour ce noyau |
| `module-not-built` | `kernel`, `messages` | cette compilation a échoué. La mise à jour continue : `preparing-module` revient, sans ce que cet échec met en attente. `messages` donne les erreurs et le chemin du journal complet |
| `held-back` | `causes`, `packages` | ce que cette mise à jour laisse de côté. Jamais vide. À montrer : voir [Paquets en attente](#paquets-en-attente) |
| `update-ready` | aucun | tout est prêt, rien n'est armé. L'assistant attend la réponse, sans bloquer la veille |
| `update-changed` | aucun | l'utilisateur a accepté, mais ce qui est préparé n'est plus ce qui lui a été montré. Rien n'est armé : tout est supprimé puis refait, avec un nouveau `transaction`, et `update-ready` revient si tout va bien. Poser de nouveau la question |
| `update-report` | `outcome`, `left_behind`, `module_left_behind` | le bilan. Les deux derniers sont absents s'ils sont faux |

`session-not-left`, juste après `update-started`, `sleep-not-blocked`, `stop-requested` et `log-incomplete` gardent leur sens.

| `phase` | Ce qui commence |
|---|---|
| `user-flatpaks` | les Flatpak de l'utilisateur. **Donnée par `UpdatePreparation::run`, jamais par l'assistant** |
| `system-flatpaks` | ceux du système |
| `preparing-module` | recherche de ce dont le module NVIDIA a besoin |
| `building-module` | sa compilation |
| `preparing` | DNF télécharge et vérifie, sans rien installer. Souvent la plus longue |
| `arming` | l'accord est donné |
| `cleaning` | ce qui était préparé est supprimé |

**Flatpak** : ils sont mis à jour aussitôt, sans attendre le redémarrage. Sans Flatpak, aucun événement. Un échec est seulement signalé. **Un refus ou une annulation ne les défait pas** : après l'une de ces deux phases, ne pas dire que rien n'a changé. Des Flatpak en attente n'exigent jamais à eux seuls une mise à jour.

| `outcome` | Sens et conduite |
|---|---|
| `armed` | le prochain démarrage installe les mises à jour : le lien `/system-update` a été relu. Les préalables donnent alors le redémarrage |
| `nothing-to-do` | DNF n'a rien à préparer, même s'il annonçait quelque chose. L'application peut suivre |
| `cancelled` | pas d'accord, ou arrêt demandé |
| `failed` (`reason`, `messages`) | voir [Raisons d'un échec](#raisons-dun-échec) |

- `left_behind` : ce qui était préparé n'a pas pu être supprimé, et le prochain démarrage peut encore l'installer. Conseiller `sudo dnf offline clean`.
- `module_left_behind` : des fichiers de la compilation restent. Ils n'installent rien, et la mise à jour suivante les retire.
- Une fois la mise à jour armée, l'assistant écrit `/var/lib/pixodrome/update.json`, lisible par tous : `at` (secondes depuis 1970), `boot_id` et `last_transaction`, le dernier numéro de l'historique de DNF. `last_update` s'en sert.

### La question et la réponse

**Retraits à confirmer.** `to_confirm`, dans `transaction`, donne les noms des paquets retirés, ou remplacés par un paquet d'un autre nom. Les montrer avant la question, avec le mot et le symbole de leur `cause`, et dire que l'accord vaut aussi pour eux. En Rust, `Interface::agrees` reçoit ces paquets. Les anciens noyaux n'y sont pas : un résumé suffit. Le noyau en cours d'utilisation est dans `unexpected`, et bloque la préparation.

**La réponse** est la ligne `accept`, une fois pour chaque `update-ready`. Toute autre ligne, `accept` envoyé trop tôt ou la fin de l'entrée annulent. Une commande DNF commencée se termine d'abord. L'entrée ne lit que 1024 octets en tout.

L'interface n'envoie aucun nom : l'assistant garde lui-même ce qu'il a montré, et le compare à ce que DNF a préparé avant d'armer. Une fois l'accord donné, l'entrée ne compte plus, sauf après `update-changed` : si elle est fermée, tout est annulé. Tant que rien n'est armé, même un assistant tué ne laisse rien s'installer.

### Module NVIDIA

Seulement avec le pilote de Terra et sa carte. `preparing-module` cherche si la mise à jour change un noyau ou le pilote, et installe aussitôt les en-têtes nécessaires, d'où un `transaction`. Si oui, `building-module`, puis un `module-build` par noyau : montrer l'avancement et dire de ne pas éteindre.

- Une compilation dure de 30 secondes à plusieurs minutes, et ne donne qu'une ligne `output` toutes les 30 secondes.
- Un arrêt l'interrompt aussitôt, contrairement à une commande DNF.
- Après `update-changed`, seul ce qui manque est compilé.

### Paquets en attente

Un nouveau noyau ou un nouveau pilote est laissé de côté si le module NVIDIA ne se compile pas. Chaque élément de `causes` :

| Champ | Sens |
|---|---|
| `held` | ce qui attend : `kernel`, un nouveau noyau, ou `driver`, le nouveau pilote |
| `version` | sa version ; pour un noyau, comme `uname -r` |
| `reason` | un simple texte. `not-built` : la compilation a échoué. `no-headers` : aucun en-tête trouvé pour ce noyau, qui reste ; ils sont retirés des dépôts, ou leur dépôt n'a pas répondu |
| `kernel` | le noyau de la compilation |
| `log` | chemin du journal de la compilation, lisible par un administrateur. Absent si elle n'en a pas laissé, faute de place par exemple |

`packages` nomme tous les paquets qui ne viennent pas à cause de cela, chacun en un seul texte : le nom, une espace, la version. La même liste reste dans `/var/lib/pixodrome/held-back`, lue sans root par les préalables, qui la donnent dans `HeldBack`. Rien n'est verrouillé : chaque mise à jour préalable réessaie tout.

## Le code MOK

L'assistant tire un nouveau code à chaque application, quand une modification du catalogue va faire une demande (`mok_request`), et le donne à ses commandes sur leur entrée. Il a 6 lettres minuscules, parmi celles qui sont à la même place sur les claviers de toutes nos langues. Si les commandes l'écrivaient par erreur, `output` et `messages` auraient `******` à la place.

`mok_screen`, dans le bilan, dit ce qui attend le redémarrage :

| Champ | Sens |
|---|---|
| `requests` | `enroll`, `delete`, dans l'ordre à suivre à l'écran MOK. Vide : rien n'est enregistré, l'écran ne viendra pas et le code ne sert à rien. Une demande que `mokutil` n'a pas pu lire est comptée |
| `code_is_certain` | `false` si toutes les commandes qui ont reçu le code ont échoué. Une demande plus ancienne attend alors peut-être encore, avec son propre code : conseiller de relancer avant de redémarrer |

L'interface garde le code, et le parcours ne le reçoit jamais : le bilan lui dit seulement qu'il y en a eu un.

1. Elle montre le code dès `mok-code`, avec le conseil de le noter ou de le photographier, en minuscules, sans Maj ni Verr. Maj.
2. À la fin, elle suit `Remaining::MokCode`, dont le `CodeAdvice` (`crates/application/src/flow/code.rs`) dit quoi faire du code :

| `CodeAdvice` | Quand | Ce que l'interface en fait | Le redémarrage attend un oui à « code noté ? » |
|---|---|---|---|
| `WriteDown` | cette application a donné le code | le montrer de nouveau, avec les étapes de l'écran MOK (`requests`, dans l'ordre) et quoi faire s'il est perdu (`if_lost`) | oui |
| `Find` | une application précédente l'a donné, et Pixodrome ne le connaît plus | les mêmes étapes, en disant de retrouver ce code | oui |
| `Forget` | rien n'est enregistré | dire que l'écran MOK ne le demandera pas | non |
| `AskAgain` | le code est incertain | conseiller de relancer avec les mêmes choix avant de redémarrer : cela annule les demandes en attente et donne un nouveau code. Si `is_earlier` vaut `false`, montrer aussi le code reçu : l'écran MOK le demandera peut-être | aucun redémarrage n'est proposé |
| `LeaveScreen` | le code est incertain, mais rien n'en donnerait un autre, et rien n'a besoin de la clé tant que Secure Boot est inactif | dire de choisir « Continue boot » si l'écran vient. La clé sera redemandée quand elle servira | non |

**Application finie sans bilan** (`Ending::Interrupted`, par exemple) : ne pas construire la fin. Montrer l'interruption, puis suivre `CodeAdvice::without_report`, à qui l'interface dit si elle a reçu `mok-code` : si oui, le conseil est `AskAgain`. Aucun redémarrage n'est proposé, et les choix déjà retenus le restent.

Avec `AskAgain`, le code, même noté, n'est peut-être pas le bon : la fin ne propose alors aucun redémarrage, et les choix ne sont pas retenus (décision du mainteneur, 31/12/2026). `CodeAdvice::allows_restart` est seul à en décider.

**Code perdu.** `if_lost` dit quoi faire :

- `AskedAgain` : relancer la même application, avec les mêmes choix, refait les demandes avec un nouveau code. Avec `eac-entry-later`, nommer les choix de son `add`, ici comme pour `AskAgain`.
- `KeyLater` : Secure Boot est inactif. Choisir « Continue boot » à l'écran MOK, et la clé sera redemandée une fois Secure Boot actif.
- `KeyBeforeSecureBoot` : de même, mais l'utilisateur s'apprête à activer Secure Boot. Relancer Pixodrome et demander de nouveau ce changement avant de l'activer.

Les phrases et les étapes de l'écran sont dans `crates/cli/src/apply.rs`, fonctions `write_code_advice` et `write_mok_screen`.

## Après le bilan

`flow::End::new` (`crates/application/src/flow/end.rs`) construit la fin : ce qui reste, dans l'ordre à montrer, puis les questions à poser. **Une interface ne le décide pas elle-même.** Exemple : `finish` et `write_remaining`, dans `crates/cli/src/apply.rs`.

L'appeler une fois le bilan reçu, et aussi quand le plan n'a rien à exécuter. Jamais après une [application finie sans bilan](#le-code-mok) : la fin pourrait oublier les choix et proposer un redémarrage. Après une préparation pour [activer Secure Boot](#changer-secure-boot), `SecureBootPreparation::end` à la place. `EndInputs` est le même dans les deux cas :

| Champ | Contenu |
|---|---|
| `plan`, `choices`, `catalogue` | le plan calculé avant l'application, et les choix qu'il suit |
| `report` | le bilan. `None` veut seulement dire qu'il n'y avait rien à appliquer : le redémarrage est alors proposé de nouveau s'il est attendu, sauf si un pilote se compile encore ou si sa compilation a échoué |
| `is_resumed` | si les choix sont ceux d'une [reprise](#la-reprise) |

**La construire enregistre** : le choix du noyau Fedora par défaut, puis les [choix](#choix-retenus), retenus ou oubliés. L'interface n'a rien à écrire. L'abandonner, par exemple en fermant la fenêtre, ne fait rien de plus : les choix sont déjà retenus, et rien ne redémarre.

`remaining` est la liste de ce qui reste. Elle est fermée : un élément ajouté empêche une interface de compiler tant qu'elle ne le montre pas. Dans cet ordre :

| Élément | Ce que l'interface en fait |
|---|---|
| `OtherChoicesLater` | cette application ne faisait que réparer le pilote NVIDIA, réussie ou non : dire de relancer Pixodrome avec les autres choix une fois le pilote en marche. Sans ce cas, un oubli laisserait croire que tout a été appliqué |
| `ChoicesNotForgotten` | les choix retenus ont servi, mais n'ont pas pu être supprimés : dire pourquoi (`reason`) |
| `KernelChoiceNotSaved` | le choix du noyau par défaut n'a pas pu être enregistré : dire pourquoi, et de le redonner au prochain plan |
| `RestartExpected` | des applications précédentes attendaient déjà un redémarrage : dire tout ce qui l'attend maintenant (`ids`) |
| `NotReadyForSecureBoot` | l'avertissement `not-ready-for-secure-boot`. Dire quoi faire pour chaque élément |
| `FinishBeforeSecureBoot` | en Setup Mode : ne pas réactiver Secure Boot avant d'avoir fini ce que disent le bilan, `DriverBuild`, `DriverNotBuilt` ou `Unfinished` |
| `RestartBeforeSecureBoot` | en Setup Mode : redémarrer normalement, puis relancer Pixodrome, et **ne pas** restaurer les clés d'usine avant |
| `TurnSecureBootBackOn` | l'avertissement `turn-secure-boot-back-on`, une fois l'ordinateur prêt : le redémarrage proposé ouvre les réglages du firmware |
| `FirmwareOnSite` | la session est [à distance](../documentations/interface-parcours.md#à-distance) : ce redémarrage vers le firmware n'est pas proposé. Dire de faire devant l'ordinateur ce que demande `TurnSecureBootBackOn`, qui le précède toujours |
| `EacEntryLater` | l'avertissement `eac-entry-later` : dire de relancer Pixodrome après le redémarrage |
| `NextPass` | ce qui attend une clé, la clé locale ou celle d'Universal Blue (`key`), selon l'avertissement `local-key-first`. `starts_on` : le noyau qui démarre d'ici là, comme dans cet avertissement. `start` dit quand relancer avec les mêmes choix : `AfterMokScreen`, après le redémarrage et l'écran MOK ; `Now`, tout de suite, car Secure Boot accepte déjà la clé ; `OnceKeyIsAskedFor`, la demande n'a pas abouti et elle est à refaire. Cet échec n'est pas dans `Unfinished` : ni le pilote en place ni le noyau de Fedora n'ont besoin de cette clé. Sauf si seul un logiciel l'attend : un pilote du même passage peut en avoir besoin |
| `Kernel` | un avertissement sur un noyau, à répéter : `unsigned-kernels`, avec les seuls noyaux installés ; `default-kernel-ignored` ou `default-kernel-unknown`, si cette application a lancé le pilote ou le choix qu'il nomme, car un autre noyau peut démarrer ; `kernel-kept`, sans attendre l'analyse suivante |
| `DriverBuild` | un pilote se compile encore, ou sa compilation a échoué : dire de ne pas redémarrer, et comment la suivre |
| `DriverNotBuilt` | le pilote NVIDIA n'a pas pu être compilé pour ces noyaux (`kernels`), dont l'un peut démarrer, alors que systemd annonce une réussite ([détail](../documentations/mises-a-jour.md#si-un-pilote-se-compile-encore)). Seulement si un redémarrage serait proposé sans cela, ou une fois l'ordinateur préparé pour Secure Boot : dire de ne pas redémarrer, sauf en choisissant un autre noyau dans le menu de démarrage |
| `Unfinished` | ce dont le démarrage a besoin et qui n'a pas abouti (`ids`). Déconseiller de redémarrer, dire d'appliquer de nouveau **sans refuser la modification** : la refuser ne lève pas la prudence |
| `Afterwards` | une ligne que l'utilisateur colle lui-même ailleurs, comme dans les options de lancement d'un jeu (`told` : `explanation`, `line`), pour une modification (`id`) qui est là et qu'il a demandée, même déjà faite. Montrer la ligne telle quelle, facile à copier. Pixodrome ne la colle jamais lui-même |
| `AppliedNotice` | ce que l'utilisateur ne devinerait pas (`says`), pour une modification (`id`) que cette application vient de faire : le fichier téléchargé ne sert plus, par exemple, ou ce qui l'empêche de bien marcher sur cet ordinateur (`notice_once_there` du [plan](plan-json.md#une-modification)), dit en premier. À montrer tel quel. Rien si elle était déjà faite ou a échoué |
| `NewSession` | ce qui attend la prochaine session (`ids`), si rien n'attend un redémarrage |
| `Choices` | ce que sont devenus les choix, si un redémarrage est proposé, ou s'il ne l'est pas seulement parce que la session est à distance, et qu'il reste quelque chose à faire ou à confirmer : comme `choices` dans [Demander le redémarrage](#demander-le-redémarrage) |
| `MokCode` | quoi faire du code MOK, s'il y en a un : voir [Le code MOK](#le-code-mok) |

`questions` vient ensuite : trois au plus, dans l'ordre où les poser une par une, en s'arrêtant au premier non. Une fenêtre peut les réunir sur un seul écran. La liste est fermée aussi.

| Question | Réponse, dans `Answers` |
|---|---|
| `CodeIsNoted` : l'utilisateur a-t-il le code dont parle `MokCode` ? Seulement si un redémarrage est proposé | `code_is_noted` |
| `IsInFront` : l'utilisateur sera-t-il devant l'ordinateur au redémarrage ? Seulement à distance, si un redémarrage est proposé et que l'écran MOK peut venir (`WriteDown`, `Find` ou `LeaveScreen`) : l'ordinateur s'y arrête et attend, injoignable | `is_in_front` |
| `Restart` : redémarrer, normalement ou vers le firmware (`during`) ? Dire avant ce que deviennent les applications : [qui redémarre](#demander-le-redémarrage) | `restart` |

`End::restart_request` reçoit les réponses, chacune par son nom. **Sans réponse, c'est non.** Elle rend la [demande de redémarrage](#demander-le-redémarrage), à envoyer, ou la refuse, et rien n'est alors demandé au bureau :

| `RestartRefusal` | Raison |
|---|---|
| `NotProposed` | aucun redémarrage n'est proposé, quelles que soient les réponses : voir ci-dessous |
| `CodeNotNoted` | l'utilisateur n'a pas dit avoir le code : redémarrer perdrait ses demandes de clé |
| `NobodyInFront` | à distance, il n'a pas dit qu'il serait devant l'écran MOK |
| `NotAgreed` | il n'a pas dit oui au redémarrage |

`questions` est vide, et le redémarrage refusé, quand :

- rien n'attend de redémarrage ;
- ou un redémarrage pourrait laisser la machine sans affichage ou incapable de démarrer : pilote non compilé (`DriverBuild`, `DriverNotBuilt`), ou une modification marquée `needed_to_start` dans le catalogue (pilote, noyau, clé de signature) qui n'a pas abouti. L'échec d'une autre, un réglage de la mémoire par exemple, n'empêche rien ;
- ou il ouvrirait les réglages du firmware, et la session est à distance (`FirmwareOnSite`) ;
- ou `NotReadyForSecureBoot` l'interdit, si rien n'attend le redémarrage normal : jamais de redémarrage dans les réglages du firmware tant qu'il est là.

En Setup Mode, si quelque chose attend le redémarrage, seul le redémarrage normal est proposé : ce que cette application a changé n'est jugé qu'après lui. Les clés d'usine ne sont proposées qu'au passage suivant, si l'ordinateur est alors prêt.

### Une étape inachevée avant les mises à jour

Installer des mises à jour redémarre l'ordinateur. Si une application précédente attend un redémarrage et que ce dont le démarrage a besoin n'a pas abouti, la fin a dit de ne pas redémarrer (`Unfinished`) : les mises à jour ne doivent pas le faire non plus (décision du mainteneur, 01/01/2027). `flow::UnfinishedBeforeUpdates` (`crates/application/src/flow/unfinished.rs`) le dit. Les [préalables](#les-préalables) le regardent chaque fois que des mises à jour passent avant le plan, à installer ou déjà programmées, avant tout téléchargement et **avant** [`CodeBeforeUpdates`](#le-code-mok-avant-les-mises-à-jour) : aucun redémarrage ne suit, donc la question sur le code ne se pose pas. Cette étape ne vient pas pour un échec isolé, sans rien qui attend un redémarrage : les mises à jour passent alors d'abord, comme d'habitude.

| `UnfinishedBeforeUpdates` | Quand | Ce que fait l'interface |
|---|---|---|
| `ApplyFirst` (`ids`) | ce plan relance toutes ces étapes | le dire, appliquer ce plan avant les mises à jour, cette fois seulement, et dire de relancer Pixodrome pour elles après le redémarrage |
| `CancelScheduled` (`ids`, `scheduled`) | de même, mais une mise à jour est déjà programmée, par l'outil que dit `scheduled` | s'arrêter, et dire comment l'annuler avant de relancer : l'assistant root refuse toute application d'ici là |
| `NotAppliedAgain` (`ids`) | ce plan ne relance pas celles-ci, refusées par exemple, même s'il en relance d'autres | ne rien proposer, ni ce plan, ni les mises à jour, ni un redémarrage. Les nommer, et dire de relancer avec les mêmes choix que la fois où elles ont échoué, sans les refuser |

### Le code MOK avant les mises à jour

Installer des mises à jour redémarre l'ordinateur : si une demande de clé d'une application précédente attend encore, l'écran MOK vient à ce moment. `flow::CodeBeforeUpdates` (`crates/application/src/flow/before_updates.rs`) le dit. Les [préalables](#les-préalables) le donnent chaque fois que des mises à jour passent avant le plan, à installer ou déjà programmées, et avant tout téléchargement, si une demande attend.

`advice` est `Find` : montrer les étapes, puis demander si l'utilisateur a encore le code. `AskAgain` : ne rien demander, car aucune réponse ne permet ce redémarrage. `LeaveScreen` : le montrer, puis continuer. `asks_presence`, à appeler avec la réponse sur le code, dit s'il faut demander aussi si l'utilisateur sera devant l'ordinateur. `needs_presence` : la session est à distance et le prochain démarrage peut s'arrêter sur cet écran, même avec `AskAgain` ; le dire à quelqu'un qui devra redémarrer sans Pixodrome. `asks_code` dit laquelle de ces conduites suivre pour la question. `next` reçoit les réponses, dans `Answers` comme à la fin, et dit la suite. Si le code est demandé et que l'interface ne donne aucune réponse aux préalables, rien ne suit, pas même ce plan :

| `UpdatesNext` | Quand | Ce que fait l'interface |
|---|---|---|
| `Updates` | il a le code, ou `LeaveScreen` | continuer comme d'habitude |
| `OnceInFront` | à distance, il ne sera pas devant l'ordinateur | s'arrêter sans rien changer, et dire de relancer Pixodrome quand il pourra y être : la demande attend toujours. Ce plan ne passe pas avant : il ne donnerait qu'un autre code, pour le même écran |
| `ApplyFirst` | pas de code sûr, et ce plan en redonne un | appliquer ce plan avant les mises à jour, cette fois seulement. Sinon l'utilisateur serait bloqué : un nouveau code demande une application, et les mises à jour passent toujours avant (décision du mainteneur, 31/12/2026) |
| `CancelScheduled` | pas de code sûr, une application en redonnerait un, mais une mise à jour est déjà programmée, par l'outil qu'il donne | s'arrêter, et dire comment l'annuler avant de relancer : l'assistant root refuse toute application d'ici là |
| `FollowAdvice` | pas de code sûr, et ce plan n'en redonne pas | s'arrêter, et renvoyer au conseil de `advice` |

### Un pilote se compile avant les mises à jour

`flow::BuildBeforeRestart` (`crates/application/src/flow/background_build.rs`) dit pourquoi le pilote NVIDIA empêche un redémarrage. Les [préalables](#les-préalables) le donnent sans root, avant tout téléchargement et avant de proposer le redémarrage, avec le `UpdateRestart` concerné : `ToInstall`, `Scheduled` ou `ChangedPackages`. Pour les mises à jour, après [`UnfinishedBeforeUpdates`](#une-étape-inachevée-avant-les-mises-à-jour), car la réparation n'attend pas, et avant la question sur le code MOK.

- `InProgress` : il se compile, ou rien ne permet de le savoir. Proposer d'attendre. Après un oui, appeler `wait`, hors du fil de l'interface, jusqu'à ce qu'il ne rende plus `None` : chaque appel dure 10 secondes au plus, et le tout 30 minutes. Ne plus l'appeler suffit pour abandonner.
- `Failed` : une compilation précédente a échoué, et le module manque toujours.

| Résultat | Suite |
|---|---|
| `BuildEnd::Ready` | reprendre là où l'on en était, sans refaire la recherche |
| `Failed`, `next` vaut `Restart` (à installer, ou déjà programmée) | le dire, avec `kernels`, et proposer quand même la mise à jour ou son redémarrage |
| `Failed`, `next` vaut `WithoutRestart` (système à jour, échec déjà là) | le dire, ne pas proposer de redémarrer, et continuer : ce plan connaît l'échec |
| `Failed`, `next` vaut `RunAgain` (système à jour, échec pendant l'attente) | le dire, ne pas proposer de redémarrer, s'arrêter et dire de relancer : un nouveau plan peut réparer |
| `BuildEnd::Unfinished`, refus, abandon, ou attente d'une tentative précédente rendue à `waited` | s'arrêter sans rien changer, et dire de relancer plus tard. Une mise à jour déjà programmée le reste |

Sans personne pour répondre (`--yes`), n'attendre jamais : avertir seulement.

### Changer Secure Boot

Action séparée, `flow::SecureBootChange` (`crates/application/src/flow/secure_boot.rs`) : l'interface l'offre quand elle veut, à côté d'un plan qui n'est alors pas appliqué. Seul l'utilisateur change Secure Boot, dans les réglages du firmware. **Le parcours ne donne ce redémarrage que si l'ordinateur est prêt.** Exemple : `crates/cli/src/change.rs`.

1. `SecureBootTurn::new` dit, sans rien lancer, si le changement est à offrir et dans quel sens : `On` ou `Off`.
2. Si l'utilisateur le demande, `SecureBootChange::new` vérifie de nouveau, regarde aussi les compilations, et donne ce qu'il faut montrer, puis `next`. Il interroge systemd et `akmods` : hors du fil de l'interface.
3. Suivre `next`.

Les deux premières étapes refusent avec leur raison, `SecureBootRefusal`. Rien n'est changé ni retenu :

| Raison | Quand |
|---|---|
| `UnknownState` | rien ne dit si Secure Boot est actif |
| `SetupMode` | le firmware est en Setup Mode : le plan dit quand réactiver Secure Boot |
| `Unsupported` | ce firmware n'a pas Secure Boot, ou l'ordinateur a démarré en BIOS ancien |
| `DriverModuleMissing` | le pilote NVIDIA est à réparer d'abord |
| `RestartExpected` | un redémarrage est attendu. Sauf pour reprendre une préparation en échec : activer est alors la seule façon de la relancer |
| `DriverBuild` | un pilote se compile encore, ou sa compilation a échoué. Seulement à l'étape 2, puis par `FirmwareSettings::restart` |
| `DriverNotBuilt` | le pilote NVIDIA n'a pas pu être compilé pour ces noyaux (`kernels`), dont l'un peut démarrer. De même |

À montrer avant toute autre question, pour activer seulement : `refused_kernels`, les noyaux que Secure Boot refuserait ; `stopped_software`, les logiciels qu'il arrêterait, à coup sûr ou non (`is_certain`) ; `default_kernel_ignored`, le menu de démarrage qui ignore le noyau par défaut.

| `next` | Ce que l'interface en fait |
|---|---|
| `Prevented` | dire de ne pas activer Secure Boot, et pourquoi (`Obstacle`). Rien ne suit |
| `Prepare` | montrer `plan`, à appliquer avant, et non le plan déjà vu. Si `restart_first`, dire qu'il faudra ensuite redémarrer normalement, avec une clé à confirmer à l'écran MOK si `asks_for_key`. Puis mener ses `preliminaries`, comme pour [toute application](#les-préalables), et lancer ce qu'ils [autorisent](#laccord-et-lautorisation) |
| `RestartFirst` | rien n'est à appliquer, mais une demande d'une application précédente attend l'écran MOK, et pourrait y être perdue. Dire de ne pas encore activer Secure Boot, montrer `advice` ([le code MOK](#le-code-mok)), puis dire de redémarrer normalement et de redemander le changement. Si `needs_presence`, la session est à distance : dire que ce démarrage attendra quelqu'un devant l'ordinateur. Aucun redémarrage n'est donné |
| `Firmware` | rien n'est à préparer, et rien n'attend l'écran MOK : montrer les étapes dans le firmware |

`SecureBootPreparation::after` dit ce qui suit la préparation, d'après le bilan que le parcours a lui-même reçu, par l'autorisation de cette préparation : une application lancée autrement donne `NotDone`, même réussie. Une interface ne peut donc pas annoncer une réussite :

| `after` | Conduite |
|---|---|
| `NotDone` | rien n'a été appliqué, ou aucun bilan ne le dit. Ne pas activer Secure Boot |
| `Incomplete` | le bilan dit ce qui a échoué. Ne pas l'activer ; une fois le problème réglé, redemander le changement. Puis la fin |
| `DriverNotBuilt` | le prochain démarrage pourrait se faire sans le pilote NVIDIA. De même |
| `RestartFirst` | redémarrer d'abord normalement, ce que la fin propose, puis redemander le changement. Ne pas encore activer Secure Boot |
| `Firmware` | l'ordinateur est prêt : montrer les étapes dans le firmware |

**La fin**, pour `Incomplete`, `DriverNotBuilt` et `RestartFirst`, est celle de `SecureBootPreparation::end`, à montrer comme [toute autre](#après-le-bilan) : le parcours y tient compte de ce que l'utilisateur allait faire. Elle retient les choix, donc l'appeler une seule fois. `None` : aucun bilan n'est arrivé, suivre [le code MOK](#le-code-mok), « Application finie sans bilan ».

`FirmwareSettings`, dans les deux cas `Firmware` : `has_personal_key` dit de ne jamais restaurer les clés d'usine. `restart`, à appeler quand on montre les étapes, vérifie de nouveau les pilotes, car autre chose a pu être appliqué entre-temps. Si l'un n'est plus prêt, il refuse avec `DriverBuild` ou `DriverNotBuilt`, sans rien retenir : ne pas montrer les étapes, et dire pourquoi. Sinon, il retient les choix, puis donne `Proposed`, la [demande](#demander-le-redémarrage) à proposer, ou, à distance, `OnSite` : rien à proposer, les étapes sont à suivre devant l'ordinateur. Il interroge systemd et `akmods` : hors du fil de l'interface. Il ne revoit que les pilotes : si l'interface sait qu'autre chose a été appliqué, refaire un `SecureBootChange`.

### Demander le redémarrage

`flow::RestartRequest` (`crates/application/src/flow/restart.rs`) est la seule façon de redémarrer, vers le firmware comprise. Elle va en deux temps, car le bureau peut fermer l'interface aussitôt :

1. Le parcours retient les [choix](#choix-retenus) et donne la demande, avec ce qu'il faut montrer avant de poser la question. Exceptions, que les préalables donnent après le oui : `ChangedPackages`, car sans ce redémarrage l'application continue, et `PreparedUpdates`, car une mise à jour annulée ne laisse rien à reprendre. S'arrêter là ne redémarre rien, et les choix restent retenus.
2. `send`, seulement après un oui, demande le redémarrage.

Après une application, ou sans rien à appliquer, `End` prépare cette demande et seul `End::restart_request` la donne : elle la refuse tant que le code MOK n'est pas noté, qu'une étape nécessaire au démarrage n'a pas abouti ou qu'un pilote se compile. `reason` y vaut `None`.

**À distance**, aucune demande vers les réglages du firmware n'est donnée, mais les choix sont retenus : `Remaining::FirmwareOnSite` ou `FirmwareRestart::OnSite` le dit. Ne rien demander alors, et dire de le faire devant l'ordinateur. `send` la refuserait de toute façon.

**Aucune interface ne fabrique une demande** : seule l'étape qui a écarté ces dangers la donne, c'est-à-dire la [fin](#après-le-bilan), les [préalables](#les-préalables) ou le [changement de Secure Boot](#changer-secure-boot).

**Qui redémarre ?** `flow::restarting_desktop` le dit, à appeler avant chaque question sur un redémarrage. `Some` : GNOME ou KDE, qui laisse enregistrer les documents. C'est celui de la session ou, depuis une console ou par SSH, celui que **le même utilisateur** a ouvert sur l'ordinateur. `screen` dit où il affiche sa demande : `OfThisSession`, `OtherConsole` (l'utilisateur est devant l'ordinateur, dans une console : lui dire de passer à son bureau) ou `Distant` (la session est à distance). Hors d'`OfThisSession`, dire avant la question que des documents y sont peut-être ouverts, et après le oui, où la demande s'affiche. `None`, dans un autre bureau ou si aucun des deux n'est ouvert : `systemctl reboot`. **Dire alors avant la question que toutes les applications seront fermées sans rien demander.** Ce n'est pas toujours le `desktop` du plan : un bureau installé peut être fermé, et le lui demander pourrait lancer son service. Le constat : [mises-a-jour.md](../documentations/mises-a-jour.md#bureau-ouvert-vu-dune-console-ou-de-ssh).

Les redémarrages qu'elle sert à demander :

| `reason` | Situation |
|---|---|
| `SecureBoot` | vers les réglages du firmware, pour [changer Secure Boot](#changer-secure-boot). Seulement par `FirmwareSettings::restart` |
| `PreparedUpdates` | nos mises à jour viennent d'être programmées. Seulement par les préalables |
| `ScheduledUpdate` | une mise à jour l'était déjà, par Pixodrome (`is_ours`) ou par un autre programme. Seulement par les [préalables](#les-préalables) |
| `ChangedPackages` | des paquets ont changé depuis le démarrage. Seulement par les préalables |

| Champ | Ce que l'interface en fait |
|---|---|
| `desktop` | dire ce que fait ce bureau, où l'utilisateur peut encore annuler le redémarrage, et où il affiche sa demande (`screen`). `None` : les applications sont fermées aussitôt |
| `during` | `Nothing` : rien de particulier. `OpensFirmware` : les réglages du firmware s'ouvrent ; sans ce redémarrage, le suivant ne les ouvre pas. `InstallsUpdates` : dire de ne pas éteindre ; sans ce redémarrage, les mises à jour restent programmées et le suivant les installe. `can_be_cancelled` : dire comment y renoncer |
| `choices` | `Saved` : dire ce qui reste (`remaining`), que les choix sont retenus et comment y renoncer. `NotSaved` : dire pourquoi, sans rien empêcher. `NotNeeded` : rien ne reste après ce redémarrage |

`send` s'adresse à GNOME ou à KDE, qui laissent enregistrer les documents, et à `systemctl reboot` seulement sans eux, ou si le bureau ne peut pas recevoir la demande. Un refus du bureau n'est jamais contourné.

- `send` ne rend la main qu'une fois le résultat connu, parfois après plusieurs minutes : l'appeler hors du fil de l'interface, avec une copie (`clone`) de la demande. Le bureau peut fermer l'interface avant.
- `Ok` : le redémarrage est accepté. `NotRestarted::Cancelled` : annulé dans le bureau, ou empêché par une application. Ce n'est pas un échec : le dire comme tel. `NotRestarted::OutOfReach` : à distance, l'ordinateur se serait ouvert sur les réglages du firmware ; rien n'a été demandé. `NotRestarted::Failed` donne la raison, non traduite.
- Prévenir avant l'appel : sans réponse, GNOME redémarre après 60 secondes et KDE après 2 minutes, même avec un document non enregistré. C'est vrai aussi avec `OtherConsole` et `Distant`, sans mot de passe. Avec `Distant` et KDE, dire aussi que rien ne se voit tant que l'écran est verrouillé ; GNOME, lui, affiche sa demande par-dessus. Ce que fait chaque bureau : [mises-a-jour.md](../documentations/mises-a-jour.md#demander-le-redémarrage).
- Un redémarrage normal annule une demande de redémarrage vers le firmware, même faite par un autre programme. À distance, logind refuse souvent de l'annuler : le redémarrage n'a alors pas lieu (`OutOfReach`). Dire comment l'annuler soi-même.
- Vers le firmware, la demande est faite à logind avant de s'adresser au bureau, puis retirée si le bureau refuse. Une interface que l'utilisateur interrompt pendant l'attente (Ctrl+C) appelle donc `SessionRestarter::give_up` avant de finir. Il rend ce qui reste possible (`Interrupted`) : dire que le bureau peut encore redémarrer, et où l'annuler. Pour un redémarrage normal, le dire seulement si ce bureau est ailleurs que dans la session : sinon l'utilisateur voit sa demande. Pas quand le terminal ou la fenêtre se ferme : le bureau ferme les applications pendant un redémarrage voulu, et le firmware doit alors s'ouvrir.
- Exemple, avec ses textes : `crates/cli/src/restart.rs`.

### Redémarrage refusé

Après chaque étape, l'assistant note ce qui attend le redémarrage, ou seulement l'écran MOK, dans `/run/pixodrome-restart.json` : écrit par root, lisible par tous, sans le code MOK. Tout démarrage vide `/run`, donc le rappel disparaît de lui-même, même après une coupure de courant. Seul `systemctl soft-reboot` garde ce dossier, mais il ne change pas de noyau non plus : le redémarrage reste attendu.

Le plan le lit et donne l'avertissement [`restart-expected`](plan-json.md#avant-tout). [La fin](#après-le-bilan) en tient compte : `RestartExpected` et `Unfinished` contiennent aussi ce qui vient des applications précédentes.

- Une modification de `Unfinished` n'empêche plus de redémarrer dès qu'une application la réussit, ou que sa vérification la dit déjà faite. De même si une modification appliquée depuis, qui attend le redémarrage, l'annule.
- Des demandes peuvent attendre l'écran MOK avec le code d'une application précédente : `CodeAdvice::Find`, ou `AskAgain` avec `is_earlier`. Pour `Find`, le redémarrage attend que l'utilisateur dise avoir encore ce code ; pour `AskAgain`, il n'est pas proposé. Voir [Le code MOK](#le-code-mok).

## Choix retenus

Les choix de l'utilisateur, gardés avant un redémarrage pour les reprendre après. Le parcours (`crates/application/src/flow/`) les écrit dans `resume.json`, à côté des [copies du journal](#journal), et en tire le plan de la reprise. Exemple : `show_and_apply` dans `crates/cli/src/lib.rs`, et ses phrases dans `crates/cli/src/resume.rs`.

| Fonction | Usage |
|---|---|
| `flow::End::new`, `SecureBootPreparation::end` | après une application, ou sans rien à appliquer : retient les choix à la place des précédents, si un redémarrage est proposé et qu'il reste quelque chose à faire ou à confirmer. Les oublie s'ils ont servi, sauf après la seule réparation du pilote NVIDIA. `SecureBootPreparation::end` garde aussi ceux d'une reprise tant qu'ils donnent quelque chose à appliquer ensuite. Sans demander l'accord. Voir [Après le bilan](#après-le-bilan) |
| `flow::Preliminaries` | retient les choix juste avant la question, pour une mise à jour déjà programmée ; seulement après le oui, pour des paquets changés depuis le démarrage, ou pour des mises à jour que Pixodrome vient de préparer, une fois programmées. Voir [Les préalables](#les-préalables) |
| `flow::FirmwareSettings::restart` | avant de changer Secure Boot, si aucun pilote ne l'empêche : retient les choix, avec ce que le plan a encore à faire ensuite. Voir [Changer Secure Boot](#changer-secure-boot) |
| `flow::plan` | le plan, à partir de choix donnés ; pour des choix retenus, `SavedChoices::resume`. Ne pas appeler `compute_plan`, du moteur, qui oublierait le choix du noyau. Y ajoute le noyau Fedora par défaut, s'il a été choisi avant. La rappeler à chaque choix changé, avec la même analyse. Donner ensuite au parcours les `choices` qu'elle rend |
| `flow::SavedChoices::left_unused` | si l'utilisateur donne d'autres choix à appliquer : les choix retenus, s'il y en a. L'appeler avant de montrer le plan, et dire qu'ils existent, que cette application ne s'en sert pas et comment les reprendre. Ne les oublie pas |
| `flow::SavedChoices::read` | les choix retenus, à proposer à la reprise. Rend aussi `date`, le jour en UTC, et `has_restarted`, `None` si c'est inconnu. Rend `None` si le fichier manque, a plus de 30 jours, ou n'est pas exactement ce que Pixodrome écrit |
| `SavedChoices::reminder_is_due` | s'il faut rappeler ces choix à qui ne les demande pas : seulement si l'ordinateur a redémarré, pas si c'est inconnu |
| `SavedChoices::resume` | le plan de la reprise, avec une nouvelle analyse, car ce fichier ne prouve rien. Ne change rien : les choix restent retenus. Voir [La reprise](#la-reprise) |
| `SavedChoices::forget` | dit s'il y en avait, même inutilisables. Seulement si l'utilisateur les abandonne : `End` les oublie quand ils ont servi |

### La reprise

| Champ de `Resumed` | Contenu |
|---|---|
| `planned` | comme `flow::plan` : le plan, et les choix qu'il suit |
| `changes` | ce qu'est devenu, depuis, ce qui restait. Chaque identifiant n'est que dans une liste |
| `left_out` | les choix devenus impossibles (`choices`) avec leur raison (`reason`), les mêmes que les [erreurs du plan](plan-json.md#erreurs). Les autres sont repris |

| Liste de `changes` | Ce qu'il faut en dire |
|---|---|
| `done` | c'est fait |
| `to_do` | reste à faire, et le plan le fait |
| `unknown` | dans le plan, mais peut-être déjà fait : ne pas dire que cela reste à faire |
| `awaiting_key` | viendra plus tard, une fois une clé acceptée par Secure Boot ([`local-key-first`](plan-json.md#avertissements)) |
| `new` | dans ce plan, sans être dans ce qui restait |
| `gone` | n'est plus dans ce plan, ni peut-être dans le catalogue |

### Les fichiers

| Champ de `resume.json` | Contenu |
|---|---|
| `format` | 1. Un autre nombre, ou un champ inconnu, fait ignorer le fichier |
| `saved_at` | secondes depuis 1970 |
| `boot_id` | identifiant du démarrage : le rappel ne s'affiche que s'il a changé |
| `awaited` | ce que les choix attendent : `restart`, `firmware` (réglages du firmware) ou `offline-update` (mise à jour préalable) |
| `remaining` | identifiants de ce qui restait à faire ou à confirmer. Vide s'il ne restait que les réglages du firmware, tout de suite ou, avec `restart`, au passage qui suit le redémarrage |
| `added`, `refused` | les choix, par identifiant |

Ni commande ni code MOK. L'utilisateur, ou un programme à lui, peut modifier ce fichier : seuls des identifiants de forme simple sont acceptés, et l'assistant juge la liste comme d'habitude.

**Le noyau Fedora par défaut** est un autre choix retenu, dans un fichier vide du même dossier, `fedora-kernel` (`crates/application/src/kernel_choice.rs`). Le système ne le distingue pas de ce que Pixodrome fait de lui-même quand Secure Boot refuserait un noyau, et là, CachyOS reprend sa place une fois signé.

- `flow::plan` et `SavedChoices::resume` ajoutent `kernel-fedora-default` aux choix : l'interface n'a rien à faire ni à dire. Sauf si l'utilisateur demande CachyOS ou refuse Fedora, ou si CachyOS a été remis par défaut depuis. Un utilisateur qui décoche ce noyau le refuse : l'enlever seulement des choix ajoutés le ferait revenir.
- `flow::End::new` retient ce choix, ou l'oublie, même s'il n'y a rien à appliquer. Il n'a pas de durée. Un échec est à dire (`KernelChoiceNotSaved`).
- Il est propre à chaque utilisateur, et l'assistant root ne le lit pas.

**Le rappel** vient de `/etc/profile.d/pixodrome.sh` (`packaging/pixodrome.sh`), qui lance `pixodrome-cli reminder` dans un terminal interactif si le fichier existe et appartient à l'utilisateur. bash et zsh le lisent, pas fish.

## Journal

L'assistant écrit un fichier par application, **par mise à jour préalable et par désinstallation**, si root y a quelque chose à faire, dans `/var/log/pixodrome/`, au fil de l'eau : les événements, et les commandes root de chaque étape. Dossier `0700` et fichiers `0600`, à root. Une demande refusée n'en laisse pas. Si le fichier ne peut pas être créé, la demande est refusée avec `log-not-writable`.

`session::LogCopy` garde ce que l'interface reçoit dans `$XDG_STATE_HOME/pixodrome/` (par défaut `~/.local/state/pixodrome/`), pour l'utilisateur seul. La créer avant `ApplyAuthorisation::send`, `UninstallRequest::send` ou `UpdatePreparation::run`, qui la reçoivent, dire à l'utilisateur si c'est impossible, et donner son chemin (`path`) avec le bilan. Si l'assistant n'a pas commencé, elle est supprimée.

- Nom : date et heure UTC, `2026-12-25_011211.042.log`. Les dix derniers sont gardés dans chaque dossier.
- Texte : les secondes depuis le début, puis l'événement. `|` précède une ligne de sortie, `$` une commande. Un événement nouveau s'écrit de lui-même, avec ses champs en JSON. La première ligne donne la version et la date, sans dire l'action : `started` ouvre une application ou une désinstallation, dont les résultats sont `uninstalled`, et `update-started` une mise à jour préalable.
- La copie contient aussi ce qui s'exécute dans la session, absent du journal de root : les commandes de session, les étapes sans root, et les Flatpak de l'utilisateur.
- Les compilations du module NVIDIA qui échouent laissent leur propre journal, `/var/log/pixodrome/nvidia-NOYAU.log`. Il ne compte pas dans les dix, et la compilation suivante pour ce noyau le supprime ou le remplace.
- Un dossier qui est un lien symbolique, qui appartient à un autre utilisateur ou qu'un autre peut modifier est refusé.
- Le retrait du RPM supprime `/var/log/pixodrome/`, une mise à jour non. Les copies restent : elles appartiennent aux utilisateurs.

**Secrets** : un texte secret a le type `Secret`, qui ne peut être ni sérialisé ni affiché. Un événement qui en contient un ne compile qu'avec `#[serde(skip_serializing)]`, et ne peut alors entrer dans aucun journal. Seul `Event::to_interface` l'écrit, pour l'interface. Le journal ne reconnaît pas un secret dans la sortie d'une commande : aucune ne doit l'afficher.

## Données personnelles

`line` et `messages` sont la sortie brute des commandes : elle peut contenir le nom de l'utilisateur ou des détails du matériel. Les journaux aussi, et `path`, dans le document et les refus d'une désinstallation : root ne reçoit pas ce document, et un refus ne laisse pas de journal. Prévenir l'utilisateur avant de les envoyer où que ce soit.
