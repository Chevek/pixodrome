# Le plan en JSON

Chaque champ et chaque code de `pixodrome-cli plan --json`, avec ce qu'une interface doit en dire. À lire pour écrire une interface ou un programme qui montre le plan. Les mêmes codes nomment les raisons et les avertissements dans le moteur.

- **Une interface écrite en Rust n'a pas besoin du JSON** : elle appelle `crates/engine` et `crates/application`, dont les types portent les mêmes noms. Voir la [carte du code](architecture.md).
- Dans quel ordre montrer tout cela, et quelles questions poser : [parcours commun aux interfaces](../documentations/interface-parcours.md).
- Appliquer le plan, puis redémarrer : [événements de l'assistant root](evenements-json.md). Contrôle EAC : [son JSON](eac-json.md).
- Ajouter un code : [carte du code](architecture.md#un-avertissement-ou-un-code-du-plan).

La source est `crates/cli/src/json.rs`, et `crates/cli/tests/json.rs` fixe le format.

| Question | Section |
|---|---|
| Quels codes de sortie, quelle version du format ? | [Lancer la commande](#lancer-la-commande) |
| Que contient le plan, et qu'y a-t-il à appliquer ? | [Le plan](#le-plan) |
| Que dit chaque modification ? | [Une modification](#une-modification), [son état](#état-dune-modification) |
| Pourquoi est-elle là, ou non ? | [Retenue](#pourquoi-une-modification-est-retenue), [écartée](#pourquoi-une-modification-est-écartée) |
| Que devient un reste ? | [Un reste](#un-reste) |
| Que dire d'un avertissement ? | [Avertissements](#avertissements), puis [Module NVIDIA manquant](#module-nvidia-manquant), [Noyau refusé](#noyau-refusé) |
| Que montrer de Secure Boot, et que faire avant de l'activer ? | [Secure Boot](#secure-boot), [Avant d'activer Secure Boot](#avant-dactiver-secure-boot) |
| Que dire quand il n'y a pas de plan ? | [Erreurs](#erreurs) |
| Que veut dire une détection ? | [Détections](#détections) |
| Un code n'est plus ici ? | [Codes retirés](#codes-retirés) |

## Lancer la commande

`pixodrome-cli plan --json [--add ID]... [--refuse ID]... [--catalogue FICHIER]`, sans root et sans rien changer. Un seul objet JSON arrive sur la sortie standard. Pour suivre un choix de l'utilisateur, relancer avec les nouvelles options. Sans `--catalogue`, le catalogue installé est lu.

| `result` | Code de sortie | Contenu |
|---|---|---|
| `plan` | 0 | le plan |
| `unsupported-machine` | 3 | `errors` |
| `impossible-choices` | 2 pour `unknown` et `essential-refused`, 4 pour les autres | `errors` |
| `invalid-catalogue` | 5 | `errors` |

Une ligne de commande mal écrite donne le code 2 et un texte sur la sortie d'erreur, sans JSON.

- `format` vaut 1. Il augmente quand un programme existant ne comprendrait plus le JSON. Un champ ou un code ajouté ne l'augmente pas : **prévoir un affichage pour un code inconnu**. Un code retiré non plus : voir [Codes retirés](#codes-retirés).
- Un code qui peut avoir des paramètres est dans `code`, avec eux à côté. Les autres sont de simples textes : `mode`, `takes_effect`, `brand`, `secure_boot.state`, `fedora_default`. Piège : `reason` est un objet partout, **sauf** dans les éléments de `not-ready-for-secure-boot`, où c'est un texte.
- Les clés d'un objet n'ont pas d'ordre. Celui des listes compte.
- Un champ sans valeur vaut `null`. Deux champs sont absents au lieu d'être `null` : `lifted_by` et `leftover`.
- `title`, `windows`, `notice`, `notice_here`, `notice_once_there`, `summary` et `explanation` sont en anglais, langue source des traductions. Les codes sont à traduire par l'interface.

## Le plan

| Champ | Contenu |
|---|---|
| `fedora` | un nombre, 44 ou 45 |
| `desktop` | `gnome` ou `kde` : le bureau de la session, ou le seul installé depuis une console ou SSH. `null` sans bureau retenu : un avertissement [`untested-desktop` ou `no-desktop`](#avant-tout) dit alors pourquoi, et nommer `dnf` et `fwupdmgr` au lieu des outils du bureau |
| `secure_boot` | ce que Secure Boot permet et empêche ici, **à montrer avant les avertissements**. `null` sans UEFI, ou si sa présence est inconnue. Voir [Secure Boot](#secure-boot) |
| `warnings` | à montrer avant le reste du plan. Liste souvent vide. Voir [Avertissements](#avertissements) |
| `retained` | modifications retenues, **dans l'ordre d'application**, celles qui sont déjà faites comprises |
| `excluded` | modifications écartées, ou en attente d'une clé, dans l'ordre du catalogue |
| `leftovers` | restes trouvés, ou dont la présence est indéterminée, dans l'ordre du catalogue. Un reste absent n'y est pas |
| `detections` | chaque détection vaut `yes`, `no` ou `undetermined`. Voir [Détections](#détections) |
| `brand` | dit quels menus du firmware montrer : `asus-desktop`, `asus-laptop`, `msi-desktop`, `gigabyte-desktop`, `thinkpad`, `framework-laptop`. `null` si la marque est inconnue, ou ses menus non documentés : montrer alors la consigne générale, comme pour un code inconnu. Les chemins sont dans [secure-boot.md](../documentations/secure-boot.md) |

**Ce qu'il faut appliquer** : les `id` de `retained` dont `to_run` vaut `true`, dans l'ordre, puis ceux de `leftovers` dont `to_run` vaut `true`. C'est la liste que reçoit l'assistant root. En Rust, `Plan::ids_to_run`.

Une modification `on_demand` dont rien n'a besoin n'est nulle part, sauf si l'utilisateur l'a ajoutée ou refusée.

## Une modification

Les mêmes champs dans `retained` et dans `excluded`.

| Champ | Type | Sens |
|---|---|---|
| `id` | texte | son identifiant, celui des choix et de l'assistant |
| `mode` | code | `essential` : indispensable, ne peut pas être refusée. `auto` : retenue d'office, peut être refusée. `optional` : au choix |
| `category` | texte ou `null` | pour regrouper : `base`, `desktop`, `fonts`, `gaming`, `graphics`, `kernel`, `multimedia`, `privacy`, `security`, `software`, `tools`. `software` : un **logiciel** (`GLOSSARY.md`), à montrer dans son propre groupe, décoché. Déjà installé, même sans Pixodrome, son état est `done` |
| `choice` | texte ou `null` | son groupe : une seule modification du groupe peut être retenue |
| `on_demand` | booléen | ne vient que si une autre en a besoin |
| `title`, `windows` | textes | le terme Linux, et son équivalent Windows |
| `summary` | texte | une phrase qui dit ce que font toutes ses commandes |
| `notice` | texte ou `null` | avertissement à montrer avant le choix |
| `notice_here` | texte ou `null` | un second avertissement, propre à cet ordinateur, comme une seule carte Intel pour DaVinci Resolve. À montrer juste après `notice`, et comme lui : même si elle n'est pas retenue |
| `notice_once_there` | texte ou `null` | ce qui empêche de bien marcher, sur cet ordinateur, ce qui est déjà là, et qu'il n'explique pas lui-même : sans micro, un export de DaVinci Resolve ne finit jamais. À montrer après `notice_here`. Ne bloque rien. `null` si tout va bien, si on ne peut pas le savoir, à distance par exemple, ou si la modification n'est pas là |
| `source` | texte ou `null` | page de documentation |
| `guided` | booléen | demandera une action de l'utilisateur : `guided_step` dit laquelle |
| `guided_step` | objet ou `null` | l'[étape guidée](../GLOSSARY.md). `mok-screen` : confirmer une clé à l'écran MOK, au démarrage suivant. `downloaded-file` : donner un fichier que seul l'utilisateur peut télécharger, demandé juste avant l'application ([règles](evenements-json.md#fichier-à-télécharger)) ; `page`, son adresse officielle, à montrer ; `names`, les motifs de son nom ; `license`, `null` ou un objet : la licence à accepter, qui est dans ce fichier ([règles](evenements-json.md#licence-à-accepter)), et `prepare_file`, le script de session qui la sort, avant l'application. Pas lancé si l'entrée est `incomplete` |
| `requires` | liste | à appliquer avant, toutes |
| `requires_any` | liste | à appliquer avant, au moins une |
| `selected_with` | texte ou `null` | le logiciel avec lequel elle vient d'office, sauf refus. Sans lui, elle n'est nulle part, sauf si elle est là, ajoutée ou refusée |
| `accompanies` | texte ou `null` | le même lien, mais elle n'a pas besoin de ce logiciel, qui n'est pas dans `requires` : le convertisseur, avec DaVinci Resolve. Elle vient avec son installation, pas avec sa mise à jour, et le désinstaller la désinstalle aussi. Jamais avec `selected_with` |
| `requires_if_secure_boot` | liste | la clé qui signe ce qu'elle apporte, vide ou d'un seul élément, déduite du `role` : à appliquer avant si Secure Boot est actif, ou à réactiver (Setup Mode). Pas pour ce qui est déjà là et qu'une ancienne clé personnelle a signé |
| `requires_if_nvidia` | liste | au moins une si une carte NVIDIA a un pilote du catalogue, ou peut-être |
| `conflicts` | liste | incompatibles avec elle |
| `commands` | texte ou `null` | en root. Toujours là, même si elle est déjà faite. `null` si root n'a rien à faire : `user_commands` est alors toujours là. Si aucune de celles à exécuter n'en a, reste compris, il n'y a ni mot de passe ni mise à jour préalable |
| `user_commands` | texte ou `null` | ensuite, dans la session, sans root |
| `removes` | liste | paquets que `commands` peut retirer. Une `*` finale remplace la fin du nom |
| `takes_effect` | code ou `null` | `restart` : l'effet attend le redémarrage. `new-session` : la prochaine session. `null` : tout de suite, ou à la prochaine ouverture de l'application concernée |
| `afterwards` | objet ou `null` | une ligne que l'utilisateur colle lui-même ailleurs (`line`, à montrer telle quelle, jamais coupée), et ce qu'elle fait (`explanation`). À montrer [après le bilan](evenements-json.md#après-le-bilan) |
| `state` | objet ou `null` | [son état](#état-dune-modification) |
| `incomplete` | booléen | à faire, mais là quand même : il en manque une partie, que ses commandes remettent. Son fichier à télécharger est alors déjà à sa place, et n'est pas redemandé, quoi que dise `guided` |
| `to_run` | booléen | ses commandes seraient exécutées. Toujours `false` dans `excluded` |
| `reason` | objet | pourquoi elle est retenue ou écartée ; la raison principale si elle est écartée |
| `other_reasons` | liste | **dans `excluded` seulement** : toutes les autres raisons, avec les mêmes codes. À montrer aussi, car corriger la première ne suffirait pas |

Extrait, sans tous les champs :

```json
{
  "id": "terra",
  "mode": "essential",
  "category": "base",
  "title": "Terra Repository and OpenH264",
  "windows": "Additional software sources",
  "takes_effect": null,
  "state": { "code": "to-do" },
  "to_run": true,
  "reason": { "code": "essential" }
}
```

### Champs du catalogue absents du JSON

Ils servent au moteur ou à l'assistant, qui les appliquent eux-mêmes : `default`, `desktops`, `when`, `when_any`, `when_none`, `needs_module`, `role`, `needed_to_start`, `mok_request`, `check` et tous les `check_…`. Leur sens est en tête de `modifications.toml`.

Conséquence : le JSON seul ne dit pas quels redémarrages sont sans danger, car il faut `needed_to_start`. C'est le parcours, en Rust, qui le décide : voir [Après le bilan](evenements-json.md#après-le-bilan).

## État d'une modification

| `state.code` | Sens | `to_run` si retenue |
|---|---|---|
| `to-do` | à faire | `true` |
| `done` | déjà faite | `false` |
| `update-available` | appliquée, et une mise à jour existe. Avec un [fichier à télécharger](evenements-json.md#fichier-à-télécharger) : un fichier plus récent est dans le dossier Téléchargements, et une application le demande, sauf avec `--yes`, même si l'utilisateur n'a pas ajouté ce logiciel. Dit seulement s'il ne manque rien d'autre | `true` |
| `parts-missing` (`parts`) | appliquée, mais il manque ces parties, comme un greffon : une liste de textes anglais du catalogue, jamais vide. Elle compte comme installée ; ses commandes réessaient ces parties | `true` |
| `undetermined` (`reason`) | la vérification n'a pas répondu. Jamais à montrer comme un non | `true` |

`state` vaut `null`, dans `excluded` seulement, quand la modification ne convient pas à la machine et n'exclut aucune de celles qui conviennent : elle n'est alors pas vérifiée.

`state.reason.code` :

| Code | Sens |
|---|---|
| `not-checked` | la vérification n'a pas été faite |
| `needs-root` | seul root peut le savoir, ou il n'a pas encore laissé de quoi répondre. L'assistant vérifiera avant d'exécuter quoi que ce soit |
| `missing-tool` (`tool`) | il manque cet outil. `null` s'il ne peut pas être nommé |
| `timed-out` | plus de 15 secondes |
| `network-unavailable` | appliquée, mais le réseau ou le serveur manque pour savoir si une mise à jour existe |
| `update-unknown` | appliquée, mais une autre cause empêche de savoir si une mise à jour existe |
| `check-not-run` | la vérification n'a pas pu s'exécuter |

## Pourquoi une modification est retenue

| `reason.code` | Sens |
|---|---|
| `essential` | indispensable |
| `useful-to-everyone` | utile sur tout ordinateur |
| `made-for-desktop` (`desktop`) | faite pour ce bureau |
| `detected` (`detections`) | utile à cause de ce qui a été trouvé |
| `selected-by-default` | optionnelle, cochée au départ |
| `already-applied` | déjà appliquée : elle reste celle de son groupe, ou c'est un noyau CachyOS installé, ou un logiciel installé dont le module, ou sa signature, est à refaire |
| `preferred-with` (`detections`) | la première de son groupe, à cause de ce qui a été trouvé |
| `first-of-group` | la première possible de son groupe, sans autre raison |
| `chosen` | l'utilisateur l'a ajoutée |
| `update-offered` | jamais dans ce document. Un logiciel déjà là, dont l'utilisateur a téléchargé un fichier plus récent : une application propose sa mise à jour ([fichier à télécharger](evenements-json.md#fichier-à-télécharger)) |
| `required-by` (`choice`) | nécessaire à `choice`, que l'utilisateur a ajoutée |
| `selected-with` (`software`) | vient avec `software`, un logiciel retenu, tant que l'utilisateur ne la refuse pas |
| `needed-by` (`modifications`) | nécessaire à ces modifications retenues. Elle ne vient pas d'elle-même |
| `refused-kernels` (`kernels`, `cause`) | retour au noyau Fedora par défaut, retenu d'office car ces noyaux ne conviennent pas avec Secure Boot. `cause` : voir [Noyau refusé](#noyau-refusé). L'utilisateur peut le refuser |

## Pourquoi une modification est écartée

Mêmes codes dans `reason`, dans `other_reasons`, et dans la raison `replacement-excluded` d'un reste.

**Le noyau CachyOS est un seul choix.** Le catalogue en a trois variantes, de même titre, mais le plan ne nomme que celle de cet ordinateur, et celles qui y sont installées. Elle n'est jamais retenue d'office, sauf si elle est installée. `--add` et `--refuse` acceptent le nom de n'importe quelle variante, et l'appliquent à celle de l'ordinateur : ne pas demander à l'utilisateur laquelle il veut.

**Elle ne convient pas à l'ordinateur**

| Code | Sens |
|---|---|
| `other-desktop` (`desktops`) | faite seulement pour ces bureaux, et le plan est pour un autre, ou pour aucun (`desktop` vaut `null`). Sans bureau, ne pas parler d'un « autre bureau » : l'un d'eux est peut-être installé |
| `not-detected` (`detections`) | il faudrait tout cela, et cela manque |
| `none-detected` (`detections`) | il faudrait l'une de ces détections, et aucune n'est là |
| `ruled-out` (`detections`, parfois `lifted_by`) | ces détections l'excluent. Si l'utilisateur l'ajoute quand même, la modification `lifted_by` vient avec elle et y met fin : à proposer comme un choix, jamais d'office |
| `undetermined` (`detections`) | ces détections n'ont pas de réponse |

**Elle attend quelque chose**

| Code | Sens |
|---|---|
| `awaiting-local-key` (`key`) | c'est un noyau CachyOS, ou elle remplacerait un pilote en place, avant que la clé `key`, demandée par ce plan, soit confirmée : la clé locale (`secure-boot-mok`) ou celle d'Universal Blue (`universal-blue-key`). Ou c'est un logiciel dont cette clé signera le module, comme la caméra virtuelle d'OBS Studio. Ou elle dépend d'une telle modification, ou ne vient que pour elle, comme le convertisseur avec DaVinci Resolve. Voir l'avertissement `local-key-first`. La montrer à part. Toujours seule raison |
| `awaiting-key-removal` (`removal`) | l'entrée EAC, qui vient d'elle-même après `removal` et un redémarrage. Dire de relancer Pixodrome alors |
| `key-on-request` (`key`) | elle a besoin de cette clé, la clé locale, qui n'est pas enrôlée, et Secure Boot est actif ou à réactiver. L'utilisateur la confirme à l'écran MOK, en deux passages. Rien ne la retient d'office ([ADR 0008](adr/0008-cachyos-sur-demande-avec-secure-boot.md)) : la proposer comme un choix, sans la conseiller |
| `driver-module-missing` | elle serait retenue, ou l'utilisateur la demande, mais le pilote NVIDIA doit d'abord être réparé. Toujours seule raison |
| `undoes-before-restart` (`undone`) | elle annulerait ces modifications, qui viennent d'être appliquées et attendent le redémarrage. Jusque-là, elle ne vient que si l'utilisateur l'ajoute |

Une modification qui attend la clé locale peut en écarter une autre, qui a alors `other-choice` ou `incompatible`. Celle qui est déjà faite n'attend jamais : elle reste dans `retained`, parfois sans son prérequis.

**C'est un choix**

| Code | Sens |
|---|---|
| `not-selected` | optionnelle, décochée au départ |
| `not-required` | sur demande, et rien dans ce plan n'en a besoin, même si l'utilisateur l'a ajoutée |
| `refused` | l'utilisateur l'a refusée |
| `other-choice` (`retained`) | une seule de son groupe est possible, et c'est celle-ci |
| `no-substitute` (`preselected`) | elle pourrait remplacer celle que le refus de l'utilisateur écarte, mais seulement s'il l'ajoute : un refus n'en amène jamais une autre |
| `other-applied` (`applied`) | une autre de son groupe est en place. Seul l'utilisateur peut la remplacer, en ajoutant celle-ci |

**Autre chose l'empêche**

| Code | Sens |
|---|---|
| `incompatible` (`with`) | incompatible avec ces modifications retenues, ou avec ce pilote en place : pour un noyau CachyOS, voir `kernel-needs-driver` ; la caméra virtuelle d'OBS Studio, elle, ne va pas avec « Protected Games », retenu ou en place |
| `missing-prerequisites` (`missing`) | il lui faut ces modifications, qui ne sont pas retenues |
| `no-alternative-prerequisite` (`candidates`) | il lui faut l'une de ces modifications, et aucune n'est retenue |
| `leftover-in-place` (`leftover`) | ce reste tient la place du groupe, ou celle du logiciel, comme un OBS Studio de Fedora ; ou peut-être, si sa présence est indéterminée. Seul l'utilisateur peut le remplacer, en l'ajoutant. L'`explanation` du reste dit alors ce qui part, et où restent les réglages |
| `unsupported-replacement` (`leftover`) | de même, mais elle ne sait pas encore le remplacer : **ne pas la proposer** |
| `leftover-incompatible` (`leftovers`) | incompatible avec ces restes, trouvés ou indéterminés, sauf si l'utilisateur l'ajoute |

## Un reste

| Champ | Type | Sens |
|---|---|---|
| `id`, `title`, `explanation` | textes | ce que c'est, sans dire d'où il vient |
| `outcome` | objet | ce qu'il devient |
| `reason` | objet | pourquoi |
| `summary` | texte ou `null` | ce que font ses propres commandes. `null` s'il n'en a pas |
| `commands` | texte ou `null` | ses propres commandes, en root |
| `removes` | liste ou `null` | paquets qu'elles peuvent retirer |
| `to_run` | booléen | ses propres commandes seraient exécutées, après toutes les modifications. L'utilisateur les refuse par l'`id` du reste. Un retrait échoue de lui-même, sans rien changer, si un autre paquet en a besoin |

| `outcome.code` | Sens |
|---|---|
| `replaced` (`by`) | les commandes de `by`, retenue et à exécuter, le remplacent. `by` à `null` : ses propres commandes le remplacent |
| `removed` | ses propres commandes le retirent |
| `replaced-if-present` (`by`) | présence indéterminée ; s'il est là, les commandes de `by` le remplacent |
| `uncertain` (`by`) | `by`, de son groupe, serait appliquée, mais n'est pas faite pour le remplacer. Ne pas dire qu'il reste |
| `left-in-place` | il reste |

| `reason.code` | Avec | Sens |
|---|---|---|
| `replacement-to-run` | `replaced` avec `by` | la modification qui le remplace est à exécuter |
| `own-commands-to-run` (`absent`) | `replaced` sans `by`, `removed` | ses propres commandes. `absent` : les détections dont l'absence les permet, liste parfois vide |
| `unsupported-replacement` | `uncertain` | le reste est trouvé |
| `undetermined` (`reason`) | `replaced-if-present`, `uncertain`, `left-in-place` | sa présence est inconnue ; `reason` a les codes de `state.reason`. Ses propres commandes ne sont alors jamais exécutées |
| `only-reported` | `left-in-place` | trouvé, et seulement signalé |
| `only-on-request` (`candidates`) | `left-in-place` | remplacé seulement si l'utilisateur ajoute l'une de ces modifications |
| `replacement-excluded` (`by`, `reason`) | `left-in-place` | seule `by` le remplace, et elle n'est pas retenue. `reason` : sa raison principale, avec les [codes d'une modification écartée](#pourquoi-une-modification-est-écartée) |
| `replacement-done` (`by`) | `left-in-place` | seule `by` le remplace, et elle est déjà faite : ses commandes ne s'exécuteront pas |
| `repository-kept-whole` (`repository`) | `left-in-place` | Pixodrome ne limite pas ce dépôt, car un filtre bloquerait les mises à jour du reste |
| `repository-perhaps-filtered` (`repository`, `by`) | `left-in-place` | un filtre de Pixodrome est peut-être déjà posé sur ce dépôt. Seule `by` le retire, et elle n'est pas retenue |
| `refused` | `left-in-place` | l'utilisateur a refusé ses propres commandes |
| `ruled-out` (`detections`) | `left-in-place` | l'ordinateur s'en sert peut-être, à cause de ces détections |
| `undetermined-detections` (`detections`) | `left-in-place` | de même, car ces détections n'ont pas de réponse |
| `driver-module-missing` | `left-in-place` | ses propres commandes attendent la réparation du pilote NVIDIA |

Un reste remplacé par une modification que l'utilisateur a ajoutée ne compte plus dans les incompatibilités.

## Avertissements

Les tableaux suivent l'ordre de la liste, à garder à l'affichage. *Information* : à montrer comme telle, sans le mot « Avertissement ». Les phrases de `pixodrome-cli` sont dans `crates/cli/src/text.rs`, fonction `warning`.

### Avant tout

| Code | Champs | Sens et conduite |
|---|---|---|
| `driver-module-missing` | `kernels`, `repair`, `drivers` | **Toujours en premier.** Le pilote NVIDIA est installé, mais le noyau en cours n'a pas son module. Voir [Module NVIDIA manquant](#module-nvidia-manquant) |
| `restart-expected` | `modifications`, `unfinished`, `mok_screen` | Des applications précédentes attendent un redémarrage, ou une demande attend l'écran MOK. Voir le détail ci-dessous |
| `end-of-life` | `fedora`, `end`, `ended`, `last_day` | La fin de vie de cette version de Fedora est proche, ou passée : conseiller la montée de version. Voir le détail ci-dessous |
| `kernel-of-former-fedora` | `kernel`, `kernel_fedora`, `fedora`, `replacement` | Après une [montée de version](../GLOSSARY.md), « Protected Games » garde le noyau de l'ancienne version de Fedora, qui n'a plus de mises à jour. Un avertissement, pas une information. Voir le détail ci-dessous |
| `untested-desktop` | `found`, `installed` | La session est celle d'un autre bureau : aucune modification propre à GNOME ou à KDE n'est proposée. Dire que ce n'est pas un [bureau testé](../GLOSSARY.md), que Pixodrome s'utilise quand même, sans promettre que tout s'applique (`driver-module-missing` peut l'empêcher), et, pour chaque bureau d'`installed`, qu'y ouvrir Pixodrome donne ses modifications |
| `no-desktop` | `installed` | Une console ou SSH, sans bureau à retenir. `installed` vide : aucun bureau trouvé. Sinon il a `gnome` et `kde` : dire d'ouvrir Pixodrome dans le bureau voulu |
| `default-kernel-ignored` | `driver`, `kernel_choice`, `command` | Le menu de démarrage démarre toujours la même ligne : `GRUB_DEFAULT` n'est pas `saved` dans `/etc/default/grub`. Ce que les autres avertissements disent du noyau par défaut est sans effet tant que l'utilisateur ne l'a pas corrigé. Voir le détail ci-dessous |
| `default-kernel-unknown` | `driver`, `kernel_choice`, `check_command`, `command` | Ce fichier est illisible : le menu ignore peut-être le noyau par défaut. Ne pas l'affirmer |

`untested-desktop` et `no-desktop` ne bloquent rien. `installed` est une liste de `gnome` et `kde`, parfois vide. `found` est la liste des noms que la session annonce, comme `["Budgie", "GNOME"]`, sans ceux que Pixodrome ne connaît pas : elle peut donc être vide.

`end-of-life` vient du 30ᵉ jour avant la date au 30ᵉ jour après, les deux compris. Rien d'autre ne change dans le plan :

- `fedora` est un nombre, `44`. `end` est la date, `"2027-05-19"`, écrite sur l'ordinateur (`SUPPORT_END` de `/etc/os-release`) : c'est le **premier jour sans correctif**.
- `ended` vaut `true` dès ce jour-là. La date peut être en avance de deux semaines sur l'annonce de Fedora : dire « peut ne plus recevoir de correctifs », sans l'affirmer.
- `last_day` est le dernier jour où Pixodrome agit. Le lendemain, la machine est refusée : [`past-end-of-life`](#machine-non-prise-en-charge).
- Les jours sont comptés en UTC. Date absente ou illisible : ni avertissement ni refus.

`kernel-of-former-fedora` vient aussi sans réseau, et si Universal Blue n'a rien pour la nouvelle version. **Ne pas le déduire de l'état du pilote** : `done` et `undetermined` sont alors possibles.

- `kernel` est le noyau que le pilote verrouille, `"7.3.9-300.fc44.x86_64"`. `kernel_fedora` est sa version de Fedora, et `fedora` celle de l'ordinateur : deux nombres, `44` et `45`.
- `replacement`, un de ces codes :
  - `in-this-plan` : ce plan met ensemble le noyau et le pilote à la nouvelle version.
  - `left-out` : un noyau plus récent est prêt avec son pilote, mais ce plan écarte le pilote : renvoyer à sa raison.
  - `none-yet` : Universal Blue n'a rien de plus récent : dire de revenir plus tard.
  - `unknown` : impossible de le savoir, sans réseau par exemple, ou parce que rien n'est publié pour cette version de Fedora. Dire que la recherche n'a pas abouti, pas que rien n'existe, et de réessayer avec Internet.
- Ce que cela coûte : DNF ne met pas ce noyau à jour, même si le bureau affiche « à jour ». Dire que des correctifs de sécurité finiront par manquer, pas qu'il en manque déjà : l'ancienne version est peut-être encore maintenue.
- Jamais sans carte NVIDIA, ni avec « Performance », en place ou à la place de ce pilote dans ce plan.

`restart-expected` :

- `modifications` : celles qui l'attendent. Vide si seul l'écran MOK attend, pour une étape qui a échoué après sa demande : ne pas dire alors qu'un redémarrage est attendu, mais le déconseiller avant une nouvelle application.
- `unfinished` : celles dont le démarrage a besoin et qui n'ont pas abouti. Si la liste n'est pas vide, déconseiller de redémarrer et dire d'appliquer de nouveau.
- `mok_screen` : ce qui attend l'écran MOK, avec les champs du [bilan](evenements-json.md#le-code-mok), ou `null`. Le code n'est plus connu.
- Ne pas proposer le redémarrage d'après ce seul code : la fin du parcours vérifie aussi les pilotes en cours de compilation.

`default-kernel-ignored` et `default-kernel-unknown` :

- Donnés dès que le plan retient un pilote NVIDIA (`driver`) ou un choix de noyau par défaut (`kernel_choice`), même déjà faits. L'un des deux peut valoir `null`, jamais les deux.
- `driver` s'installe quand même, mais le noyau qui démarre n'a peut-être pas son module. `kernel_choice` échoue sans rien changer tant que ce n'est pas corrigé.
- `command` : à montrer entière, à lancer par l'utilisateur, de préférence avant d'appliquer. Pixodrome ne change pas ce fichier lui-même. `check_command` montre la valeur qu'il n'a pas pu lire : la dernière ligne doit être `GRUB_DEFAULT=saved`.
- **À répéter dans le bilan** (`Remaining::Kernel`), et avant d'activer Secure Boot (`Precautions`).

### Secure Boot et clés

| Code | Champs | Sens et conduite |
|---|---|---|
| `refused-kernels` | `kernels`, `cause`, `fedora_default`, `ways`, `remove_command` | Secure Boot est actif, et ces noyaux installés ne conviennent pas avec lui, même après ce plan. En Setup Mode, `refused` les nomme dans l'avertissement sur les clés d'usine. Voir [Noyau refusé](#noyau-refusé) |
| `kernels-unknown` | `kernels`, `fedora_default` | Rien ne dit si Secure Boot accepte ces noyaux installés : ni refusés, ni sûrs. Dire que l'ordinateur ne démarrera peut-être pas sur eux, et comment choisir le noyau Fedora dans le menu. `fedora_default` : voir [Noyau refusé](#noyau-refusé) |
| `local-key-first` | `key`, `waiting`, `kept`, `refused_driver`, `starts_on` | *Information.* La clé d'abord, la clé locale ou celle d'Universal Blue selon `key` : `waiting` ne vient qu'au passage suivant, et rien ne remplace `kept` d'ici là. Voir le détail ci-dessous |
| `eac-entry-later` | `id`, `after`, `add` | *Information.* L'entrée EAC ne peut pas encore venir, à cause d'une clé MOK inconnue. Voir le détail ci-dessous |
| `protected-games-on-request` | `add` | *Information.* La clé locale est enrôlée, et les jeux à EAC v2 la refusent. Dire que l'on peut y revenir avec `add`, et que rien ne change sans demande. Voir [Revenir aux jeux protégés](../documentations/secure-boot.md#revenir-aux-jeux-protégés) |
| `other-unknown-key` | `id`, `check_command` | *Information.* Une clé MOK inconnue est enrôlée, et ce n'est pas la clé locale, qu'il y en ait une ou non. Pixodrome ne la supprime jamais : l'entrée EAC `id` reste écartée. Montrer `check_command`, qui liste les clés |
| `not-ready-for-secure-boot` | `modifications`, `refused`, `remove_command` | Setup Mode, et `modifications` ne convient pas encore avec Secure Boot. Voir le détail ci-dessous |

Puis, en Setup Mode et si l'ordinateur est prêt. Le bilan doit le rappeler : la fin du parcours le donne (`Remaining::TurnSecureBootBackOn`).

| Code | Champs | Sens et conduite |
|---|---|---|
| `turn-secure-boot-back-on` | `erases` ou `null`, `refused`, `rebuild_modules_command` | Setup Mode, et l'ordinateur est **prêt** : dire de restaurer les clés d'usine dans les réglages du firmware, puis d'activer Secure Boot avant d'en sortir. `erases` : le reste `former-personal-key`, que ces clés effacent, et dont plus rien de connu n'a besoin. Le dire. `refused` : des noyaux installés que Secure Boot refusera, sans empêcher de démarrer sur celui de Fedora, avec leur `cause`, ou `null`. `rebuild_modules_command` : comme pour `former-personal-key`. Tant que l'ordinateur n'est pas prêt, `not-ready-for-secure-boot` vient à sa place |

Puis, à part :

| Code | Champs | Sens et conduite |
|---|---|---|
| `former-personal-key` | `leftover`, `signed`, `next`, `rebuild_modules_command` | *Information.* Le firmware a une ancienne clé personnelle, montrée comme le reste `leftover`. Jamais en Setup Mode, où `turn-secure-boot-back-on` la nomme. Voir le détail ci-dessous |

`local-key-first`, quand un noyau CachyOS, un pilote qui en remplacerait un autre, ou le module d'un logiciel, attend la clé qui le signe ([pourquoi](../documentations/secure-boot.md#la-clé-locale-dabord)) :

- `key` : la modification qui demande d'enrôler la clé. `universal-blue-key` vers « Protected Games », `secure-boot-mok` sinon : nommer la bonne clé. Elle est dans ce plan, avec tout ce qui n'attend pas.
- `waiting` : ce qui attend, dans l'ordre d'application, avec ce qui en dépend. Dans `excluded`, chacune a `awaiting-local-key`.
- `kept` : les modifications et les restes que rien ne remplace d'ici là. Un état indéterminé y compte : ne pas affirmer que le pilote est là, ni qu'il marche. Un pilote qui est aussi dans `waiting` attend sa propre mise à jour. Vide si aucun pilote n'attend, mais un noyau CachyOS ou un logiciel : dire alors `starts_on`.
- `refused_driver` : le pilote en place, si Secure Boot le refuse et que cette clé, ou le pilote qui attend, y met fin. Sinon `null`. Dire que la carte ne peut pas s'en servir d'ici là. `nvidia-key-missing` ne vient alors pas.
- `starts_on` : le noyau qui démarrera par défaut après ce passage, que l'écran MOK soit confirmé ou non. `fedora` ; `cachyos`, déjà installé et que Secure Boot accepte, par exemple signé par une ancienne clé personnelle ; ou `null`, si rien ne permet de le savoir (aucune règle de noyau par défaut, menu de démarrage qui n'en tient pas compte, clé inconnue qui peut être celle d'un noyau d'un autre programme) : ne nommer alors aucun noyau.
- Dire de redémarrer, de confirmer la clé à l'écran MOK, puis de relancer Pixodrome avec les mêmes choix. Dire aussi qu'un écran manqué ne change rien : le pilote en place reste, et `starts_on` démarre.
- Le bilan le rappelle : la fin du parcours le donne (`Remaining::NextPass`), avec le moment du passage suivant.

`former-personal-key` ([marche à suivre complète](../documentations/secure-boot.md#une-ancienne-clé-personnelle--quitter-cette-clé)) :

- Rien n'est urgent, et rien n'est converti d'office. Le dire.
- `signed` : les modifications et les restes que la clé locale n'a pas signés, ou peut-être. S'il n'est pas vide, dire **de ne pas restaurer les clés d'usine** : elles effacent cette clé, et Secure Boot refuserait alors ce que nomme `signed`. Seule exception, `restore-factory-keys` avec « Protected Games » : ce sont des noyaux CachyOS, inutilisables avec ce pilote. Dire seulement qu'ils ne démarreront plus.
- `next` : l'étape suivante, une seule à la fois. Après chacune, relancer Pixodrome.
- `rebuild_modules_command` : pour les autres modules d'`akmods`, que Pixodrome ne connaît pas. À donner avec `restore-factory-keys`, et à lancer une fois la clé locale acceptée.

| `next.code` | Conduite |
|---|---|
| `turn-secure-boot-on` | Secure Boot est inactif, ou son état inconnu : l'activer d'abord, par la question « garder ou changer », qui vérifie que l'ordinateur est prêt. Sans restaurer les clés d'usine |
| `ask-for-local-key` (`add`) | proposer d'ajouter `add` aux choix. Dire que les jeux à EAC v2 refusent cette clé |
| `confirm-local-key` | elle est demandée, par ce plan ou avant : redémarrer et la confirmer à l'écran MOK |
| `sign-kernels` | elle est acceptée : ce plan signe les noyaux, sauf refus |
| `rebuild-driver` (`command`) | montrer `command` entière, à lancer par l'utilisateur. Pixodrome ne l'exécute pas |
| `keep-it` | la clé locale part, pour les jeux protégés : l'ancienne clé est alors la seule à signer les noyaux de `signed`. Dire de la laisser |
| `restore-factory-keys` | plus rien de connu n'a besoin de l'ancienne clé : la laisser, ou restaurer les clés d'usine. Rappeler les clés de récupération BitLocker et LUKS |

`eac-entry-later`, en Setup Mode ou avec Secure Boot actif :

- `after`, dans ce plan ou dans une application précédente, demande de supprimer la clé d'`akmods`. Dire de redémarrer, de confirmer à l'écran MOK, puis de relancer Pixodrome : il pourra ajouter l'entrée `id` s'il ne reste aucune clé inconnue.
- `add` : ce qu'il faut ajouter aux choix pour refaire les demandes avec un nouveau code, si celui-ci est perdu.
- Absent si autre chose écarterait encore l'entrée : TPM 2.0, IOMMU, refus.
- Le bilan le rappelle : la fin du parcours le donne (`Remaining::EacEntryLater`).
- En Setup Mode, les clés d'usine et Secure Boot viennent seulement après : `not-ready-for-secure-boot` le dit.

`not-ready-for-secure-boot` :

- Ne vient qu'en Setup Mode. Dire de ne pas réactiver Secure Boot, ni restaurer les clés d'usine. Un redémarrage normal reste possible.
- `refused` : comme pour `turn-secure-boot-back-on`.
- `remove_command` : la commande à montrer, que Pixodrome n'exécute pas. `null` si aucun élément n'est `incompatible`.
- Un pilote que ce plan remplace n'est pas dans la liste. Si le remplacement n'aboutit pas, le bilan retient tout redémarrage, et le plan suivant le nomme.

Chaque élément de `modifications` a un `id`, celui d'une modification ou d'un reste, et une `reason`, simple texte :

| `reason` | Sens | Conduite |
|---|---|---|
| `to-do` | le retour au noyau Fedora, que le plan laisse de côté, et qu'il retiendrait si l'utilisateur l'ajoutait | l'ajouter aux choix, sans le refuser |
| `incompatible` | un noyau installé, inutilisable avec Secure Boot, et que ce plan ne fait pas signer | `remove_command`. DNF garde le noyau en cours : s'il s'agit de lui, démarrer d'abord sur celui de Fedora. Ou garder ce noyau, et ajouter `kernel-fedora-default` aux choix, sans la refuser |
| `other-key` | un pilote compilé ici avec une autre clé | une fois le plan appliqué : `sudo /usr/libexec/pixodrome/pixodrome-driver-key rebuild` |
| `missing-key` | un pilote installé dont la clé n'est ni enrôlée, ni dans ce plan | ajouter cette modification aux choix |
| `restart-first` | ce que ce plan ou une application précédente apporte, et que Secure Boot ne jugera qu'après le prochain redémarrage normal | appliquer, redémarrer normalement, relancer Pixodrome |
| `kernel-in-use` | Secure Boot refuserait le noyau en cours, ou rien ne permet de le savoir. `id` est le retour au noyau Fedora | redémarrer et choisir le noyau Fedora dans le menu. Si un autre démarre par défaut, ajouter `id` aux choix |
| `other-kernel` | un noyau d'un autre programme est installé, Secure Boot le refuserait ou rien ne permet de le savoir, et il démarre peut-être par défaut. `id` est le retour au noyau Fedora | ajouter `id` aux choix |
| `default-kernel-ignored` | le noyau Fedora est par défaut, mais le menu de démarrage n'en tient peut-être pas compte, et un noyau refusé est là | corriger ce menu : voir l'avertissement du même nom |
| `unknown-signer` | un reste : un pilote d'une autre source, dont la clé est inconnue | choisir un pilote de Pixodrome |
| `undetermined` | présence ou signature sans réponse | le dire. `kernel-fedora-default` suit alors avec `to-do`, si elle est possible |

Un doute suffit pour ne pas être prêt.

### Noyaux et entrée EAC

| Code | Champs | Sens et conduite |
|---|---|---|
| `unsigned-kernels` | `kernels` | Le plan installe ces noyaux sans que rien ne les signe, et Secure Boot est inactif. Activé plus tard, il les refuserait. Dire quoi faire alors : passer par « changer » dans Pixodrome, qui remet d'abord le noyau Fedora par défaut ; si c'est trop tard, choisir le noyau Fedora au démarrage, ou désactiver Secure Boot. **À répéter dans le bilan** (`Remaining::Kernel`) |
| `superseded-kernel` | `installed`, `by`, `remove_command` | *Information.* Le noyau CachyOS `installed` est là, mais le pilote de la série 580 ne se compile pas pour ses versions récentes. Le plan retient `by`, le noyau LTS. Dire que `installed` reste installé et dans le menu de démarrage. Montrer `remove_command`, à lancer par l'utilisateur une fois l'ordinateur démarré sur `by`. Donné tant que `installed` est là |
| `kernel-without-driver` | `kernels`, `driver` | *Information.* Ces noyaux CachyOS sont installés, mais `driver`, « Protected Games », ne va qu'avec le noyau Fedora : dire de choisir celui-ci dans le menu. Ne vient pas si un avertissement sur Secure Boot nomme déjà ces noyaux |
| `eac-entry-blocked` | `id`, `options` | La dernière fois, ces options de démarrage ont empêché l'entrée EAC. Voir ci-dessous |
| `older-kernel` | `id`, `kernel`, `current` | `id`, retenue, apporte `kernel`, plus ancien que `current`, le plus récent de cet ordinateur, et le met par défaut. À dire avant l'accord, avec ce que cela coûte : des correctifs de sécurité en moins jusqu'à la prochaine mise à jour de ce pilote. `current` reste dans le menu, sans pilote NVIDIA |
| `unknown-kernel` | `id` | La version du noyau que `id` apporte est inconnue, donc peut-être plus ancienne. À dire aussi avant l'accord |

`older-kernel` et `unknown-kernel` ne viennent jamais pour une modification déjà appliquée.

`eac-entry-blocked` : `id` est retenue quand même, car l'option a pu partir depuis. L'appliquer refait le constat, et échoue si l'option est toujours là. Chaque élément de `options` a `option`, `from_tuned` et `times`, décrits dans [Options contraires](eac-json.md#options-contraires). **Ne pas conseiller de retirer l'option** : dire ce que cela permettrait et le risque, comme `blocking_option` dans `crates/cli/src/eac.rs`.

### Ancien noyau de Fedora

Un seul des deux, au plus. Juste avant ceux de la carte NVIDIA. Pendant une réparation, `older-kernel-possible` est dans [`driver-module-missing`](#module-nvidia-manquant).

| Code | Champs | Sens et conduite |
|---|---|---|
| `older-kernel-possible` | `driver`, `download`, `needed`, `protected_games` | *Information.* Ce plan lance `driver`, « Performance ». S'il ne se compile pour aucun noyau récent, un noyau plus ancien vient de l'archive de Fedora. Dire « peut-être » : seule la compilation le dira. À montrer avant l'accord, avec les tailles |
| `kernel-kept` | `kernel`, `newest`, `driver_version`, `protected_games` | `kernel` est un [noyau gardé](../GLOSSARY.md) : le pilote `driver_version` ne s'est pas compilé pour `newest`, le dernier noyau de Fedora essayé ici, installé ou non. Dire que `kernel` ne reçoit plus de correctifs de sécurité. Donné aussi avant le redémarrage qui le démarre |

- `download` : ce que cet ancien noyau peut faire télécharger en plus. `needed` : la place libre qu'il peut falloir dans `/` et dans `/boot`. En octets, et des maximums ([mesures](../documentations/nvidia.md#taille-du-noyau-repris)). Si `/boot` n'est pas une partition à part, les deux s'ajoutent.
- `protected_games` : ce qu'il faut ajouter aux choix pour prendre plutôt « Protected Games », dont le noyau est encore suivi, à la place de tout autre pilote NVIDIA ajouté. Liste vide : impossible sur cet ordinateur ou avec les autres choix, comme le noyau CachyOS, ne pas en parler.
- Un noyau qui attend seulement qu'`akmods` compile son module ne donne aucun avertissement, ni une réponse inconnue.
- Aucun des deux si le plan retient « Protected Games ». Si « Performance » attend la clé locale (`local-key-first`), rien ne se compile encore : `older-kernel-possible` ne vient qu'au passage suivant.
- Avec Secure Boot : `older-kernel-possible` ne vient que s'il accepte les noyaux de Fedora, et `kernel-kept` que s'il accepte ce noyau et son pilote, ou si la clé du pilote attend l'écran MOK. Un pilote compilé mais refusé n'est pas une compilation ratée : c'est `nvidia-key-missing`, seul.

### Module NVIDIA inachevé

| Code | Champs | Sens et conduite |
|---|---|---|
| `driver-unfinished` | `kernel`, `starts`, `state`, `cause`, `needed`, `free_on_disk`, `repair` | `kernel`, plus récent que `starts`, attend un [module inachevé](../GLOSSARY.md) : `akmods`, sans Pixodrome, l'a laissé coupé ou n'a pas pu le compiler. Dire que `starts` démarre en attendant, et que `repair` le répare : `kernel` redevient ensuite le noyau par défaut |

- `state` : `cut-short`, le fichier est là mais coupé ; `not-built`, la compilation a échoué faute de place.
- `cause` : `null` si rien ne la prouve. **Ne rien supposer alors** : dire seulement `state`. Sinon, un `code` :
  - `tmp-too-small`, avec `size`, la taille totale de `/tmp` en octets, inférieure à `needed`. Dire que cela peut revenir à la prochaine mise à jour du noyau ou du pilote, et qu'il faudra alors relancer Pixodrome ;
  - `tmp-full` : `/tmp` est assez grand, mais était plein ;
  - `disk-full` : Pixodrome compilait sur le disque, qui était plein.
- `needed` : ce que la compilation peut prendre, en octets. `free_on_disk` : `null`, ou ce qui est libre sur le disque si une nouvelle compilation n'aurait pas la place. Dire alors d'en libérer avant d'appliquer.
- `repair` : le pilote que ce plan applique, ou `null` si l'utilisateur l'a refusé.
- Jamais avec `older-kernel-possible`, `kernel-kept` ni `driver-module-missing`. Pour le noyau en cours, les mêmes champs, sauf `starts` et `repair`, sont dans `unfinished` de [`driver-module-missing`](#module-nvidia-manquant). Absent si le plan retient « Protected Games ».

### Carte NVIDIA

| Code | Champs | Sens et conduite |
|---|---|---|
| `nvidia-too-old` | aucun | Une carte est trop ancienne pour tous les pilotes du catalogue. Elle garde son pilote actuel |
| `nvidia-two-series` | aucun | Deux cartes, de la série actuelle et de la série 580. Un seul pilote est possible : l'autre carte n'en reçoit pas |
| `nvidia-free-driver` | aucun | Le plan n'a pas de pilote NVIDIA, et aucun n'est connu sur l'ordinateur. Sauf pilote installé par l'utilisateur, la carte utilise `nouveau`, le pilote libre de Fedora |
| `nvidia-key-missing` | `driver`, `keys`, `planned_key`, `replaced_by`, `ways`, `rebuild_once_accepted` | Secure Boot est actif et refuse le pilote NVIDIA en place : la carte ne peut pas s'en servir. Voir [Pilote NVIDIA refusé](#pilote-nvidia-refusé). Sans réponse du noyau, donné seulement si aucune clé qui a pu le signer n'est connue |

### Ce qui est déjà là, et reste

`applied-…` suit l'ordre du catalogue, modification par modification. Pour le noyau, le pilote et la clé, `applied-incompatible` et `applied-kept` ne viennent pas : la raison dans `excluded` et l'état `done` le disent. Pixodrome ne sait pas encore annuler une modification, sauf un logiciel : le dire.

| Code | Champs | Sens et conduite |
|---|---|---|
| `leftover-incompatible` | `leftover`, `with` | Ce reste est là, et incompatible avec ces modifications, retenues à la demande de l'utilisateur. Rien dans ce plan ne le remplace |
| `kernel-needs-driver` | `kernel`, `applied`, `add`, `installed` | `kernel`, le noyau CachyOS demandé, a besoin du pilote « Performance », mais « Protected Games », `applied`, est là et ne va qu'avec le noyau Fedora. Le plan garde ce pilote et laisse ce noyau de côté. Proposer d'ajouter `add`, qui contient les deux. `installed` : les noyaux CachyOS déjà là, inutilisables avec ce pilote d'ici là, souvent vide |
| `applied-incompatible` | `applied`, `with` | `applied` est incompatible avec ces modifications retenues, et reste en place |
| `applied-kept` | `id` | Appliquée, dans un groupe exclusif, mais impossible à retenir. Elle reste, et rien ne la remplace sauf si l'utilisateur en ajoute une autre du groupe |
| `applied-incompatible-leftover` | `applied`, `leftovers` | `applied` est écartée, car incompatible avec ces restes. Tout reste en place |
| `software-lost` | `id`, `cause` | Ce logiciel installé ne servira plus. `cause` : `{ "code": "removed-by", "by": … }`, les commandes de `by`, un pilote retenu, le retirent ; `{ "code": "secure-boot" }`, Secure Boot refuse son module, et il reste installé ; `{ "code": "key-removed" }`, ce plan, ou le prochain démarrage, retire la clé locale sans laquelle Secure Boot refuse son module, et il reste installé |
| `applied-refused` | `id` | L'utilisateur l'a refusée, mais elle est déjà appliquée : elle reste |
| `installed-software-refused` | `id` | La même chose pour un [logiciel](evenements-json.md#désinstallation) : il reste aussi, mais il se désinstalle, par une action à part. Le dire |
| `unsupported-replacement` | `leftover`, `by` | Ce reste est là, ou peut-être, et les commandes de `by`, retenue, ne sont pas faites pour le remplacer. Elles peuvent échouer, ou laisser les deux |

## Module NVIDIA manquant

`driver-module-missing` ferme tout, sauf la réparation du pilote. Parmi ce qui est à exécuter, le plan ne retient qu'un pilote NVIDIA et ce dont il a besoin, et l'assistant root refait ce constat ([`driver-module-missing`](evenements-json.md#refus)). Il n'est donné que sur une réponse certaine, et pas pour un pilote appliqué depuis ce démarrage, qui attend seulement le redémarrage.

| Champ | Sens |
|---|---|
| `kernels` | versions des noyaux installés qui ont le module, comme `uname -r`, la plus récente d'abord. Dire comment démarrer sur la première : Fedora cache le menu de démarrage. Liste vide : aucun ne l'a, le dire. `null` : inconnu, ne pas dire qu'il n'y en a aucun |
| `repair` | le pilote que ce plan applique, ou `null` |
| `drivers` | sans `repair`, les pilotes que l'utilisateur peut ajouter. Liste parfois vide |
| `older_kernel` | `null`, ou les champs de [`older-kernel-possible`](#ancien-noyau-de-fedora), si la réparation peut reprendre un noyau plus ancien |
| `unfinished` | pourquoi il manque, si c'est établi : `kernel`, `state`, `cause`, `needed` et `free_on_disk`, comme dans [`driver-unfinished`](#module-nvidia-inachevé). Sinon `null`, et ne pas deviner |

Tant que cet avertissement est là, une interface :

- applique la réparation **avant** la mise à jour préalable, qui pourrait apporter un autre noyau sans module ;
- ne propose ni cette mise à jour, ni un changement de Secure Boot ;
- garde les choix enregistrés pour la reprise.

L'assistant ne refuse pas `--update-system` pour cette raison : si la réparation échoue, une mise à jour du système peut être la solution. Les phrases sont dans `crates/cli/src/driver_module.rs`.

## Noyau refusé

`refused-kernels` : des noyaux installés ne conviennent pas avec Secure Boot actif, souvent activé après leur installation. Il ne vient pas en Setup Mode : `refused` y donne `kernels` et `cause` seulement. Écrire alors au futur, car ils démarrent encore, jusqu'aux clés d'usine.

`cause`, un simple texte, la même pour tous les `kernels` :

| Valeur | Sens |
|---|---|
| `not-signed` | aucune clé acceptée ne les signe : ils ne démarrent pas |
| `loses-key` | ce plan demande de supprimer la clé locale, ou le prochain démarrage le fera : aucune autre clé ne les signe. Dire « une fois la clé supprimée », car ceux qu'elle a signés démarrent encore d'ici là |
| `refuses-driver` | seule une ancienne clé personnelle les signe, donc ils démarrent, mais ils refusent le pilote de la carte NVIDIA. Ne pas dire qu'ils ne sont pas signés, ni parler du message vu au démarrage |
| `undetermined` | seulement avec une carte NVIDIA, ou peut-être : rien ne dit si l'ancienne clé personnelle les a signés. C'est l'un ou l'autre des deux cas ci-dessus, donc ils ne conviennent pas. Ne dire ni qu'ils sont signés, ni qu'ils ne le sont pas |

- Sans carte NVIDIA, une signature sans réponse donne `kernels-unknown` à la place : ces noyaux sont peut-être signés. Le noyau Fedora n'est alors pas remis d'office.
- `kernels` nomme des modifications, ou le reste `other-cachyos-kernel` : un noyau CachyOS hors du catalogue, ou dont le paquet principal a été retiré.
- Le noyau par défaut ne se lit pas sans root : ne rien affirmer sur le prochain démarrage.
- Expliquer le message vu au démarrage, pour `not-signed` et `loses-key`, ou comme une possibilité pour `undetermined`, et le choix du noyau Fedora dans le menu : [noyaux.md](../documentations/noyaux.md).
- Dire que le noyau refusé n'est pas désinstallé. `remove_command` est la commande à montrer, que Pixodrome n'exécute pas.

`fedora_default`, un simple texte : ce que devient `kernel-fedora-default`.

| Valeur | Sens |
|---|---|
| `to-run` | ce plan remet le noyau Fedora par défaut. Sans noyau Fedora utilisable, la modification échoue sans rien changer, et son message dit quoi faire |
| `done` | c'est déjà fait |
| `left-out` | refusé ou impossible : il faudra peut-être choisir dans le menu à chaque démarrage |

`ways` : ce que l'utilisateur peut faire, **dans l'ordre d'affichage**. Rien n'y est retenu d'office. `add` : ce qu'il faut ajouter aux choix. Une issue impossible, ou déjà choisie, n'est pas dans la liste.

| Code | Sens |
|---|---|
| `protected-games` (`add`) | remplacer le pilote NVIDIA par « Protected Games ». Dire que rien n'est remplacé sans demande |
| `stay-on-fedora` | rester sur le noyau Fedora : rien d'autre à faire |
| `sign-driver` (`add`) | garder « Performance » et le signer, par une clé MOK. Le noyau CachyOS reste refusé : le texte dépend de `cause` |
| `sign-kernels` (`add`) | signer le noyau CachyOS avec la clé locale, qui signe aussi « Performance ». Avec une carte NVIDIA, remplace alors `sign-driver` ; absent avec « Protected Games », ou si la suppression de la clé locale est demandée. Dire de la confirmer à l'écran MOK, puis de relancer Pixodrome, qui signe ce noyau et le remet par défaut. Dire que les jeux protégés ne démarrent pas avec cette clé |
| `turn-secure-boot-off` | désactiver de nouveau Secure Boot, pour retrouver l'état précédent |

## Pilote NVIDIA refusé

`nvidia-key-missing` nomme `driver`, une modification ou le reste `nvidia-rpmfusion`. Il laisse la place à un avertissement qui nomme déjà ce pilote : `not-ready-for-secure-boot` en Setup Mode, `local-key-first` avec `refused_driver`, ou `driver-module-missing`.

- `keys` : les clés que Pixodrome sait faire accepter pour ce pilote. Une seule suffit. Pour un reste, ce sont celles de « Performance » : le même `akmods` compile et signe les deux.
- `planned_key` : celle que ce plan demande déjà, ou `null`. Dire de la confirmer à l'écran MOK du prochain démarrage. Si `replaced_by` est rempli, elle est pour le nouveau pilote, même si elle est aussi dans `keys`.
- `replaced_by` : le pilote de ce plan qui remplace celui-ci, ou `null`. Le plan peut demander sa clé en même temps ([pourquoi](../documentations/secure-boot.md#la-clé-locale-dabord)). Dire qu'un écran MOK manqué ne fait rien perdre, et que la clé est alors redemandée.
- `ways` : les autres solutions, dans l'ordre d'affichage, avec les codes de [Noyau refusé](#noyau-refusé) : `protected-games`, `sign-driver`, `turn-secure-boot-off`, et :

| Code | Sens |
|---|---|
| `rebuild-driver` (`command`) | une autre clé que celle d'aujourd'hui a signé ce pilote, ou aucune, et celle d'aujourd'hui est acceptée, ou peut-être (`local_key` à `unverified`) : le compiler de nouveau avec elle, une fois qu'elle est acceptée. Pixodrome n'exécute pas `command` |

- `rebuild_once_accepted` : la commande à donner si Secure Boot, une fois la clé de cet ordinateur acceptée, refuse encore le pilote. Le plan ne sait pas quelle clé l'a signé : ce peut être celle d'aujourd'hui, une plus ancienne, une inconnue, ou aucune. Ne donc jamais écrire que demander la clé suffit. `null` si `ways` a déjà `rebuild-driver`, si aucune clé n'est proposée, si un autre pilote remplace celui-ci, ou pour « Protected Games », que rien ne compile ici.

## Secure Boot

`secure_boot.state` :

| Valeur | Sens |
|---|---|
| `on` | actif |
| `off` | inactif |
| `setup-mode` | inactif, le firmware attend des clés. Le plan est celui d'un ordinateur où Secure Boot est actif, car il est à réactiver. Montrer `on` au futur, pas `off`, et ne pas demander « garder ou changer » |
| `undetermined` | illisible. Le dire, ne rien supposer, et montrer `on` et `off` au conditionnel |
| `unsupported` | ce firmware ne connaît pas Secure Boot. Le dire, ne montrer que `off`, car `on` est vide, et ne pas demander « garder ou changer » |

`on` et `off` : ce que vaut chaque état ici, **dans l'ordre d'affichage**. Montrer d'abord l'état actuel, puis ce que l'autre changerait. Ce qui est dit du noyau et du pilote suit les choix de l'utilisateur : ce que fait ce plan dans l'état actuel, et ce qu'il ferait dans l'autre. En Setup Mode, `on` vaut pour un firmware qui a retrouvé ses clés d'usine, donc sans clé personnelle.

| Code | Dans | Sens |
|---|---|---|
| `startup-checked` | `on` | l'ordinateur contrôle ce qui démarre |
| `startup-not-checked` | `off` | il ne le contrôle pas, ce qui retire une protection |
| `eac-v2-possible` (`missing`, `unknown_key`) | `on` | les jeux à EAC v2, comme Fortnite, peuvent démarrer sous Linux. `missing` : `tpm2` ou `iommu` s'ils sont absents, car il les faut aussi ; liste souvent vide. `unknown_key` à `true` : une clé MOK inconnue les en empêche |
| `eac-v2-impossible` | `off` | ils ne démarrent pas sous Linux |
| `windows-games-possible` | `on` | certains jeux sous Windows l'exigent, comme Battlefield 6 |
| `cachyos-signed` | `on` | la clé locale signe CachyOS, ou le signerait si l'utilisateur l'ajoutait. Ou une ancienne clé personnelle a signé celui qui est là |
| `cachyos-on-request` | `on` | noyau Fedora ; CachyOS seulement sur demande, une fois la clé locale confirmée à l'écran MOK |
| `cachyos-without-firmware-step` | `off` | CachyOS est dans le plan, ou possible sur demande, sans étape dans le firmware |
| `protected-games` | les deux | le plan a le pilote NVIDIA « Protected Games ». Avant d'activer Secure Boot, il remplace l'autre, sauf si la clé locale enrôlée ou une ancienne clé personnelle a signé celui-ci |
| `performance-driver` | les deux | le plan a le pilote NVIDIA « Performance » |
| `driver-kept` (`id`) | les deux | le plan n'a pas de pilote NVIDIA, et laisse celui-ci, modification ou reste, présent ou peut-être présent |
| `no-driver` | les deux | le plan n'a pas de pilote NVIDIA, et aucun n'est connu sur l'ordinateur |
| `refused-kernels-installed` (`kernels`, `cause`) | `on` | ces noyaux sont installés, et ne conviennent pas avec Secure Boot. Absent si le plan les signe : `cachyos-signed` suffit alors. `cause` : voir [Noyau refusé](#noyau-refusé). L'avertissement `refused-kernels`, lui, ne vient que si Secure Boot est actif |

`secure_boot.local_key` : la clé locale, celle d'`akmods`, est-elle dans la liste de `shim` ?

| Valeur | Sens |
|---|---|
| `absent` | non. Une clé MOK inconnue, s'il y en a une, en est une autre |
| `enrolled` | oui : Pixodrome la réutilise, sans nouvel écran MOK |
| `unverified` | une clé MOK inconnue est là, peut-être celle-ci. Le dire ainsi. La première action de l'assistant root les compare, ou constate qu'il n'y a pas de clé locale |
| `replaced` | une ancienne clé d'`akmods` est enrôlée, mais il ne signe plus avec elle. Le dire |
| `leaving` | elle y est encore, elle ou l'ancienne, mais le prochain démarrage demande de la supprimer. Le dire : Pixodrome ne signe plus rien avec elle. Sans root, toute suppression en attente compte, car rien ne dit laquelle |
| `undetermined` | la liste est illisible. Ne rien supposer |

Limite : `enrolled` date de la dernière action de l'assistant root. Si `akmods` a changé de clé depuis, ou si l'ancienne copie n'a pas pu être retirée (disque en lecture seule), le plan ne le voit pas. L'assistant, lui, interroge toujours la clé d'`akmods` : il refuse alors ce qui en dépend, avec `missing-prerequisite`.

Rien n'est dit du noyau ou du pilote si Pixodrome ne peut pas l'établir, par exemple si un noyau CachyOS installé est peut-être signé, ou si le noyau CachyOS est possible mais refusé, ou laissé de côté à cause du pilote. Les codes du pilote ne viennent qu'avec une carte NVIDIA.

Autour de ces codes, l'interface dit de choisir avant d'appliquer, sans recommander un état, et que Pixodrome ne le change jamais lui-même ([ADR 0008](adr/0008-cachyos-sur-demande-avec-secure-boot.md)). Sur CachyOS : ni chiffre, ni gain promis.

## Avant d'activer Secure Boot

Absent du JSON. Une interface en Rust n'applique pas ces règles elle-même : `flow::SecureBootTurn` et `flow::SecureBootChange` le font, et lui donnent ce qu'il faut montrer ([changer Secure Boot](evenements-json.md#changer-secure-boot)). Ce qu'ils suivent, avec `precautions`, du moteur (`crates/engine/src/precautions.rs`) :

- **Quand le changement est offert** : `state` vaut `on` ou `off`, et aucun redémarrage n'est attendu (`restart-expected` absent, ou `modifications` vide). Une exception : Secure Boot inactif et `unfinished` de `restart-expected` non vide, car la question sert alors à reprendre la préparation. Pas avec `driver-module-missing`.
- **D'abord, dans les deux sens** : si un pilote se compile encore (`crates/application/src/background.rs`), ou si sa compilation a échoué, rien n'est proposé.
- **Désactiver** : rien à préparer, montrer les étapes.
- **Activer** : nommer d'abord les noyaux que Secure Boot refuserait (`refused_kernels`) et les logiciels installés qu'il arrêterait (`lost_with_secure_boot`), que `precautions` ne donne pas. Puis `precautions` rend `Precautions` ou `Obstacle`.

| Réponse | Conduite |
|---|---|
| `Precautions` | montrer d'abord les avertissements de son `plan` sur le noyau par défaut, même s'il n'a rien à exécuter. Puis appliquer ce `plan`, comme tout autre, s'il a quelque chose à exécuter. Puis montrer les étapes, et proposer le redémarrage dans les réglages du firmware |
| `Precautions`, `restart_first` à `true` | un redémarrage normal vient avant, pour l'écran MOK par exemple : ne pas proposer le firmware, dire de relancer Pixodrome ensuite |
| `Obstacle::NotReady` (`ids`) | ceci n'est pas prêt. Liste vide : Pixodrome ne sait pas préparer cet ordinateur |
| `Obstacle::Undetermined` (`ids`) | impossible de savoir si ceci est sur l'ordinateur |
| `Obstacle::Unavailable` (`id`) | cette précaution est nécessaire, mais impossible ou refusée |
| `Obstacle::Unfinished` (`ids`) | une application précédente n'a pas fini ceci : appliquer d'abord le plan |

Avec un `Obstacle`, dire de ne pas activer Secure Boot, et ne proposer aucun redémarrage vers le firmware : l'ordinateur pourrait ne plus démarrer.

## Erreurs

`errors` a un seul élément, sauf pour `invalid-catalogue`, qui peut en avoir plusieurs.

### Machine non prise en charge

| Code | Champs | Sens |
|---|---|---|
| `not-fedora` | `found` ou `null`, `supported` | ce système n'est pas Fedora. `supported` : versions prises en charge, `[44, 45]` |
| `unsupported-version` | `found` ou `null`, `supported` | cette version de Fedora est trop ancienne si `found` est un nombre, `"43"` par exemple : conseiller de mettre Fedora à jour. Sinon elle est illisible : ne conseiller ni de mettre Fedora à jour, ni Pixodrome |
| `version-too-recent` | `found`, `supported` | cette version de Fedora, `"46"` par exemple, est plus récente que toutes les versions acceptées : conseiller de mettre Pixodrome à jour, et dire que même le dernier ne l'accepte peut-être pas encore |
| `past-end-of-life` | `fedora`, `end`, `today` | cette version de Fedora, `44`, est finie depuis plus de 30 jours : `end` est la date de l'avertissement [`end-of-life`](#avant-tout). Conseiller la montée de version. Montrer aussi `today`, la date du jour lue sur l'ordinateur, et conseiller de vérifier l'horloge. Ne vient que pour une version acceptée |
| `fedora-atomic` | aucun | Fedora Atomic : DNF ne peut pas y changer le système |
| `unreadable` | `path` | ce fichier système est illisible : `/etc/os-release` ou `/run/ostree-booted` |

### Choix impossibles

| Code | Champs | Sens |
|---|---|---|
| `unknown` | `id` ou `null` | le catalogue n'a pas cette modification. Aussi pour ajouter un reste, ou en refuser un sans commandes propres |
| `essential-refused` | `id` | une indispensable ne se refuse pas |
| `added-and-refused` | `id` | à la fois ajoutée et refusée |
| `prerequisite-refused` | `choice`, `prerequisite` | `choice`, ajoutée, a besoin de `prerequisite`, refusée |
| `incompatible` | `choices`, `conflict`, deux chacun | deux ajouts ne vont pas ensemble. `conflict` : les modifications en conflit, dans le même ordre ; ce sont les ajouts eux-mêmes, ou ce dont ils ont besoin |

### Catalogue invalide

Utile seulement à qui écrit un catalogue. Pour les autres, dire que le catalogue est illisible ou invalide.

| Code | Champs | Sens |
|---|---|---|
| `unreadable` | `cause` : `not-found`, `permission-denied` ou `other` | le fichier ne peut pas être lu |
| `syntax` | `line`, `column`, à partir de 1 | ce n'est pas du TOML |

Les suivants ont aussi `modification` : son `id`, `#N` si elle n'en a pas, ou `null` pour le fichier entier ou un reste. Et `leftover`, **présent seulement** pour un reste.

| Code | Champs | Sens |
|---|---|---|
| `unknown-format` | `found` | format du catalogue inconnu |
| `unknown-field`, `missing-field`, `invalid-value` | `field` | champ inconnu, absent, ou de valeur interdite |
| `duplicate-id` | | identifiant déjà pris |
| `unknown-reference` | `field`, `id` | `field` nomme une modification qui n'existe pas |
| `prerequisite-below` | `field`, `id` | ce prérequis vient après elle dans le fichier |
| `essential-needs-refusable` | `field`, `id` | une indispensable dépend d'une modification qui peut être refusée |
| `outside-group` | `field`, `id` | un reste nomme, dans `replaced_on_request_by`, une modification d'un autre groupe `choice`, qui n'est pas un logiciel |
| `other-form-outside-software` | `field` | un reste a `counts_as`, `uninstalled_as` ou `removed_with`, réservés à une autre forme d'un logiciel, sans en nommer un |
| `missing-role` | `role` | des entrées ont un `role`, mais aucune n'a celui-ci |
| `duplicate-role` | `role` | une entrée plus haut dans le fichier a déjà ce `role` |
| `one-sided-conflict` | `id` | le conflit n'est déclaré que d'un côté |
| `missing-default`, `misplaced-default` | | `default` manque à une optionnelle, ou n'a pas sa place |
| `software-not-optional` | | un logiciel (`category = "software"`) n'est pas optionnel |
| `software-selected-at-first` | `field` | un logiciel serait retenu sans être demandé, à cause de `default` ou de `choice` |
| `module-outside-software` | | `needs_module` n'est que pour un logiciel : un pilote a son `role` |
| `selected-without-need` | `id` | `selected_with` nomme `id`, mais elle n'est pas un logiciel, ou ne le cite pas dans `requires` |
| `accompanies-wrongly` | `id` | `accompanies` nomme `id`, mais l'une des deux n'est pas un logiciel, ou elle le requiert, ou elle a aussi `selected_with` |
| `software-without-uninstallation` | | un logiciel n'a ni `uninstall_commands` ni `uninstall_user_commands` : Pixodrome désinstalle tout logiciel qu'il installe |
| `uninstallation-outside-software` | `field` | `field`, réservé aux logiciels, est sur une autre modification |
| `root-field-without-commands` | `field` | seul root lit ce champ, mais elle n'a aucune commande root |
| `downloaded-file-for-root` | | elle a un fichier à télécharger et des commandes root : root ne le reçoit jamais |
| `file-field-outside-guided-step` | `field` | `field` décrit un fichier à télécharger, ou sa licence, sans `guided = "downloaded-file"` |
| `root-needs-session` | `field`, `id` | ses commandes root passeraient avant `id`, dont elle a besoin et qui n'a que des commandes de session |
| `check-pending-without-restart` | | `check_pending` sans `takes_effect = "restart"` |
| `needed-to-start-without-restart` | | `needed_to_start` sans `takes_effect = "restart"` |
| `check-extensions-off-without-user-commands` | | `check_extensions_off` sans `user_commands` |
| `several-outcomes` | `fields` | un reste a plusieurs champs qui décident de son issue, un seul est permis |
| `invalid-package-name` | `name` | `removes` ou `uninstall_removes` contient autre chose qu'un nom de paquet, ou que ses premières lettres, trois au moins, suivies de `*` |

## Détections

`undetermined` veut dire illisible ou, pour une carte NVIDIA, absente des listes connues, souvent parce qu'elle est plus récente : ce n'est jamais un non.

| Code | Oui si |
|---|---|
| `gpu-amd`, `gpu-intel` | une carte de cette marque est là, quel que soit son âge |
| `gpu-amd-rocm` | ROCm accepte la puce de la carte AMD. `undetermined` aussi sans pilote chargé, comme avec `nomodeset`, ou si la puce est plus récente que la liste |
| `gpu-intel-recent` | le pilote vidéo d'Intel la prend en charge |
| `gpu-intel-opencl` | le moteur OpenCL d'Intel la prend en charge ; il commence plus tard que le pilote vidéo |
| `gpu-nvidia-current`, `gpu-nvidia-580xx` | une carte NVIDIA de la série actuelle, ou limitée à la série 580 |
| `gpu-nvidia-too-old` | une carte NVIDIA trop ancienne pour tous les pilotes du catalogue |
| `cpu-x86-64-v3` | processeur de niveau v3 |
| `cpu-x86-64-v2` | niveau v2, avec ou sans v3 |
| `cpu-x86-64-v2-only` | niveau v2 sans v3 |
| `uefi` | le système a démarré en UEFI |
| `secure-boot-available` | le firmware a Secure Boot, actif ou non. `no` sans UEFI, ou si ce firmware ne le connaît pas : personne ne peut l'activer |
| `secure-boot` | Secure Boot est actif, **ou le firmware est en Setup Mode** : il est alors inactif, mais à réactiver, et le plan se prépare comme s'il était actif. L'état réel est dans `secure_boot.state` |
| `setup-mode` | le firmware accepte de nouvelles clés. Secure Boot est alors inactif, à réactiver |
| `personal-key` | l'ancienne clé personnelle est dans la base « db » du firmware. Ce qu'elle a signé convient avec Secure Boot, mais rien de nouveau ne l'est avec elle. `no` en Setup Mode, même si elle y est encore : les clés d'usine l'effaceront |
| `tpm2` | un TPM 2.0 est là |
| `iommu` | l'ordinateur a une unité IOMMU, même si ce démarrage ne s'en sert pas |
| `btrfs` | le système de fichiers racine est Btrfs |
| `unknown-mok` | au moins une clé MOK enrôlée n'est pas une clé reconnue |
| `default-kernel-followed` | le menu de démarrage démarre le noyau par défaut : `GRUB_DEFAULT` vaut `saved` dans `/etc/default/grub`. `no` si ce fichier n'existe pas |
| `cachyos-with-local-key` | un noyau CachyOS, autre que celui d'Easy Anti-Cheat, est dans `/boot`, et la clé locale est enrôlée, sans suppression demandée : elle peut le signer, même si Secure Boot est inactif |
| `removable-mok` | la clé locale, ou l'ancienne, est enrôlée, ou peut-être : `secure_boot.local_key` vaut `enrolled`, `replaced`, `unverified` ou `leaving`. L'utilisateur peut demander sa suppression |
| `pixodrome-repository` | DNF a un dépôt dont l'identifiant contient `pixodrome`, et `enabled` ne le coupe pas. Lu dans `/etc/yum.repos.d`, sans réseau : rien ne dit que le paquet voulu y est |

## Données personnelles

Le JSON ne contient ni nom d'utilisateur, ni nom de machine, ni numéro de série. Ce qui vient d'un texte libre est filtré :

- le chemin du catalogue et les messages d'erreur n'y sont jamais ;
- `leftovers` ne cite que des restes décrits dans le catalogue, jamais une liste des paquets installés ;
- `tool` vaut `null` si la vérification du catalogue ne nomme pas cet outil ;
- `found` d'`untested-desktop` ne cite que des bureaux connus ; pour `not-fedora` et `unsupported-version`, il vaut `null` si la valeur n'a pas la forme d'un identifiant ;
- `id` de `unknown` vaut `null` si la valeur n'a pas la forme d'un identifiant, un chemin par exemple.

Le contenu du catalogue est repris tel quel : un catalogue personnel, donné par `--catalogue`, ne doit donc rien contenir de privé.

## Codes retirés

Retirés le 29/12/2026 avec la clé personnelle ([ticket nº 152](https://github.com/Chevek/pixodrome/issues/152)). Pixodrome ne les écrit plus.

| Où | Code ou champ | À la place |
|---|---|---|
| Avertissements | `check-secure-boot-after-restart`, `secure-boot-still-off` | `former-personal-key`, avec `turn-secure-boot-on`, si l'ancienne clé est là |
| `not-ready-for-secure-boot` | `at_next_start`, et la raison `refuses-driver` | rien : l'avertissement ne vient plus qu'en Setup Mode |
| `secure_boot.on`, `secure_boot.off` | `cachyos-impossible` | `cachyos-on-request`, `cachyos-without-firmware-step` |
| Modifications | `secure-boot-key`, `kernel-cachyos-signing` | `secure-boot-mok`, `kernel-cachyos-local-signing` |

Retirés le 29/12/2026 avec l'ancienne décision ([ticket nº 156](https://github.com/Chevek/pixodrome/issues/156)) : une seule explication par cause.

| Où | Code ou champ | À la place |
|---|---|---|
| `nvidia-key-missing` | `replaced_later` | `local-key-first`, avec `refused_driver` |
| Avertissements, en Setup Mode | `refused-kernels`, `nvidia-key-missing` | `refused` et `modifications` dans `not-ready-for-secure-boot`, `refused` dans `turn-secure-boot-back-on` |
| Avertissements, pour le noyau, le pilote et la clé | `applied-replaced`, `applied-incompatible`, `applied-kept` | la raison dans `excluded`, avec l'état `done` |

Retirés le 29/12/2026 avec les champs du catalogue que `role` remplace ([ticket nº 158](https://github.com/Chevek/pixodrome/issues/158)).

| Où | Code ou champ | À la place |
|---|---|---|
| Avertissements | `applied-replaced` | la raison dans `excluded`, avec l'état `done` |
| Catalogue invalide | `undone-without-conflict`, `not-an-alternative`, `cannot-lift`, `default-when-without-choice` | `unknown-field` : ces champs n'existent plus |

Retirés le 31/12/2026 ([ticket nº 203](https://github.com/Chevek/pixodrome/issues/203)) : le bureau ne fait plus refuser un ordinateur, ni pour le plan, ni pour le contrôle EAC.

| Où | Code ou champ | À la place |
|---|---|---|
| Machine non prise en charge | `unsupported-desktop` | un plan, avec l'avertissement `untested-desktop` |
| Machine non prise en charge | `no-desktop` | un plan, avec l'avertissement du même nom si aucun bureau n'est retenu |

Une liste ou des choix enregistrés par une version plus ancienne peuvent encore nommer `secure-boot-key` et `kernel-cachyos-signing` :

- demandées par `--add` ou `--refuse` : erreur `unknown`, comme pour tout identifiant inconnu ;
- dans les choix à reprendre (`resume.json`) : laissées de côté, et la reprise le dit. Le reste est repris ;
- envoyées à l'assistant root : refusées (`unknown`), et rien n'est lancé ;
- dans le redémarrage attendu (`/run/pixodrome-restart.json`) : nommées telles quelles jusqu'au redémarrage.
