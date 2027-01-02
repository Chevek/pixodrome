# Parcours commun aux interfaces

Tout ce qu'une interface montre et demande, dans l'ordre, de l'ouverture au retour après le redémarrage. À lire avant de concevoir ou de relire un écran, avec le document de son interface : [TUI](interface-tui.md), [GNOME](interface-gnome.md) ou [KDE](interface-kde.md), qui n'ont que leurs règles et leurs différences.

Ne sont pas ici : les fonctions et les champs à lire ([plan](../docs/plan-json.md), [événements](../docs/evenements-json.md)) et le fonctionnement interne des mises à jour et du redémarrage ([mises à jour](mises-a-jour.md)).

**Ce qui est un fait, et ce qui ne l'est pas.** Seul `pixodrome-cli` existe. Les tableaux décrivent ce qu'il fait au 31/12/2026. Ses phrases sont dans `crates/cli/src/`. Ce qui est décidé pour toutes les interfaces, sur le plan, les choix retenus, la fin et le redémarrage, est dans `crates/application/src/flow/`, comme tout ce qui va de « Appliquer » à la première commande, et ce qui suit la demande de changer Secure Boot. La bibliothèque n'a pas d'autre chemin pour appliquer ou pour redémarrer ([ADR 0012](../docs/adr/0012-un-parcours-commun-que-chaque-interface-mene.md)). Seules les autres étapes, comme montrer le plan et la progression, ne sont que dans `crates/cli/src/`. La place de chaque étape dans les écrans des trois interfaces n'est décidée que dans « Décidé pour les interfaces ».

## Règles communes

- Tout se fait au clavier seul, avec un lecteur d'écran et en grand texte. Jamais la couleur seule : un mot ou un symbole dit la même chose.
- Chaque modification montre le terme Linux et son équivalent Windows (`windows` dans le catalogue).
- Les textes supportent l'allongement dû à la traduction.
- L'intégration au bureau passe avant la symétrie : en cas de conflit, la HIG du bureau l'emporte.
- Aucune règle du moteur n'est refaite dans une interface : elle montre le plan, elle ne le corrige pas.
- Ne jamais promettre d'annuler une modification appliquée : aucune ne se défait. Seul un **logiciel** se désinstalle, et par une [action à part](#désinstaller-un-logiciel) : le décocher ou le refuser dans le plan ne le retire pas.
- Un message sur un résultat suit `CODING_STANDARDS.md`.

## Le parcours en bref

1. Refus éventuel de l'ordinateur
2. Choix retenus avant un redémarrage
3. Plan
4. Question sur Secure Boot
5. Mises à jour, qui passent avant l'application
6. Fichier à télécharger, puis confirmation
7. Mot de passe et progression
8. Bilan
9. Ce qui reste, code MOK compris
10. Redémarrage, une fois les choix retenus
11. Retour dans la session

[Désinstaller un logiciel](#désinstaller-un-logiciel) n'est pas une étape de ce parcours : c'est une action à part.

La plupart des étapes n'apparaissent que si elles sont utiles. Sans rien de particulier, il reste 3, 4, 5, 6, 7, 8 et souvent 10. Si aucune étape du plan n'a besoin de root, il n'y a ni mises à jour (5) ni mot de passe (7) ([étapes sans root](../docs/evenements-json.md#étapes-sans-root)).

## Avant le plan

| Étape | Quand | Ce qui est montré ou demandé | Code |
|---|---|---|---|
| 1. Refus | pas Fedora, version non acceptée, ou version finie depuis plus de 30 jours | la raison, puis fin. Version trop ancienne : mettre Fedora à jour. Trop récente : mettre Pixodrome à jour, et peut-être attendre. Illisible : ni l'un ni l'autre. Finie : passer à une version suivante, avec la date de fin de vie, la date du jour lue et le conseil de vérifier l'horloge | `text.rs`, `refusal` ; `end_of_life.rs` |
| 2. Choix retenus | `apply --resume` | leur date, ce qui est fait, reste, attend encore une clé, est nouveau ou a disparu depuis, et les choix devenus impossibles avec leur raison | `crates/application/src/flow/resume.rs`, qui le décide ; `resume.rs`, `write_changes` |
| 2. Choix retenus | `apply` avec d'autres choix | une note : ils existent et ne servent pas ici | `crates/application/src/flow/resume.rs`, `left_unused` ; `resume.rs`, `write_unused` |

Le choix du noyau Fedora par défaut tient d'un plan au suivant, sans être redemandé ni annoncé : le parcours l'ajoute à tout plan, reprise et commande `plan` comprises (`crates/application/src/flow/plan.rs`).

## Le plan

Dans cet ordre (`text.rs`, `write_plan`) :

1. Fedora, et le bureau s'il y en a un de retenu ; la phrase « rien ne change avant votre accord ».
2. Secure Boot : son état, ce que chaque état permet, sans conseil (`secure_boot.rs`).
3. Ce qui est détecté, « indéterminé » compris.
4. Les avertissements, celui du module NVIDIA manquant toujours en premier, puis le redémarrage attendu, puis la fin de vie de Fedora, comme un avertissement et non une information : sa date, si elle est passée, et le dernier jour où Pixodrome agit (`end_of_life.rs`). Ensuite, avec « Protected Games » après une montée de version, le noyau resté sur l'ancienne version de Fedora, comme un avertissement aussi : lequel, ce que cela coûte, et si ce plan le remplace, sinon de revenir plus tard, sans confondre « rien de plus récent » et « recherche impossible » (`former_fedora_kernel.rs`). Puis, hors de GNOME et de KDE, bureau non testé ou aucun bureau, avec ce qui est installé et comment avoir ses modifications (`other_desktops.rs`, [tableau](../docs/adr/0001-moteur-commun-deux-interfaces-natives.md#hors-de-gnome-et-de-kde)) : il ne bloque rien. Si le menu de démarrage ignore le noyau par défaut, ou si on ne peut pas le savoir (`default_kernel.rs`), le dire avant tout ce qui parle de ce noyau, avec la commande qui le corrige. Avec « Performance » à appliquer, l'ancien noyau de Fedora qui viendra peut-être, avec sa taille (pas tant que ce pilote attend la clé locale) ; puis, dans les plans suivants, le noyau gardé (`kept_kernel.rs`), ou le module NVIDIA inachevé du dernier noyau, sa cause seulement si elle est prouvée, et sa réparation (`unfinished_driver.rs`).
5. Déjà fait. Puis ce qui serait appliqué, numéroté dans l'ordre.
6. Ce qui viendra plus tard, une fois la clé locale, ou celle d'Universal Blue, acceptée par Secure Boot.
7. Les logiciels que l'utilisateur n'a pas ajoutés, dans leur propre groupe, absent s'il est vide. Aucun n'est coché au départ. Celui qui est déjà installé, même sans Pixodrome, y est « déjà fait », ou « une mise à jour est disponible » si un fichier plus récent est dans Téléchargements. Une application propose alors cette mise à jour sans qu'il soit ajouté : il est au point 5, avec sa raison, et peut être refusé comme le reste. Pas avec `--yes` : personne n'est là pour donner un fichier. La commande `plan` le laisse aussi dans ce groupe. Une fois ajouté, un logiciel passe au point 5, à sa place dans l'ordre. Celui qui est là sous une autre forme, comme l'OBS Studio de Fedora, le dit : l'ajouter remplace l'autre, que le point 9 montre avec ce qui part et où restent ses réglages, avant l'accord. Une forme que rien ne remplace, comme l'OBS Studio installé pour un seul utilisateur, compte comme installée : le point 9 dit où elle est et comment la retirer, et l'ajouter n'en apporte pas une seconde. Celui qui vient avec un autre (`selected_with`), comme la caméra virtuelle d'OBS Studio, est coché avec lui et peut être refusé ; sans lui, il n'est pas montré. De même pour celui qui en accompagne un autre sans en avoir besoin (`accompanies`), comme le convertisseur avec DaVinci Resolve, sauf que la mise à jour de ce dernier ne le ramène pas : l'utilisateur a pu le retirer. S'il ne peut pas venir encore, il est au point 8, avec sa raison et son `notice` : l'ajouter ne suffirait pas.
8. Le reste de ce qui est écarté, avec toutes les raisons.
9. Les restes, et ce que Pixodrome en fait.

Chaque modification a son titre, son équivalent Windows, sa raison, son état, ses avertissements s'il y en a (`notice`, puis `notice_here`, propre à cet ordinateur, puis `notice_once_there`, ce qui empêche de bien marcher ce qui est déjà là), et ses commandes exactes avec ce qu'elles font.

## Du plan à la confirmation

| Étape | Quand | Ce qui est montré ou demandé | Code |
|---|---|---|---|
| 4. Secure Boot | son état est « actif » ou « inactif », pas le Setup Mode, et le module NVIDIA ne manque pas. Pas si un redémarrage est attendu, sauf pour reprendre ce qui a échoué avant de l'activer | « Garder Secure Boot ainsi, ou le changer ? » Garder continue. Changer n'applique pas ce plan. Si un pilote se compile encore ou n'a pas pu être compilé, rien ne change. Avant d'activer, Pixodrome nomme les noyaux que Secure Boot refuserait et les logiciels qu'il arrêterait, fait d'abord appliquer ce qui doit l'être avant, puis montre les étapes dans le firmware, que seul l'utilisateur peut faire. Ce qui doit l'être avant passe par les étapes 5 et 6, comme tout plan, avec la même autorisation. Le redémarrage vers le firmware n'est proposé qu'ensuite, jamais après un échec, ni s'il faut d'abord redémarrer normalement, par exemple parce qu'une demande attend encore l'écran MOK. Une interface peut offrir ce changement ailleurs, comme [action séparée](../docs/evenements-json.md#changer-secure-boot) | `crates/application/src/flow/secure_boot.rs` ; `change.rs`, `firmware.rs` |
| Rien à appliquer | le plan n'a rien à exécuter | « Rien à appliquer », puis l'étape 9 : une clé ou un redémarrage peut rester | `crates/application/src/flow/preliminaries.rs` ; `apply.rs`, `nothing_to_apply` |
| Réparation du pilote | le module NVIDIA manque | seule la réparation est possible. Elle passe **avant** l'étape 5, et prévient si elle annule une mise à jour programmée | `crates/application/src/flow/preliminaries.rs` ; `driver_module.rs`, `scheduled.rs` |
| 5. Firmwares | des mises à jour de firmware attendent | une note, avec l'outil du bureau à ouvrir, ou `fwupdmgr` sans bureau retenu. Pixodrome ne les installe pas | `crates/application/src/flow/preliminaries.rs` ; `firmware_updates.rs` |
| 5. Mise à jour déjà programmée | par Pixodrome, Discover ou un outil inconnu, ou changement de version de Fedora ([détail](mises-a-jour.md#quand-les-mises-à-jour-sont-exigées)) | elle passe d'abord : redémarrer maintenant ? Sinon, rien n'est appliqué | `crates/application/src/flow/preliminaries.rs` ; `scheduled.rs` |
| 5. Recherche | toujours, sauf cas précédent | annoncer que cela peut durer quelques minutes ; ce qu'est devenue la mise à jour précédente ; dépôts tiers sans réponse, sans bloquer. Vaut pour cette tentative : après un retour aux choix, « Appliquer » cherche de nouveau | `crates/application/src/flow/search.rs` ; `search.rs` |
| 5. Mise à jour programmée par GNOME Software | l'application commencerait sans mise à jour préalable, qui l'aurait remplacée | comme « Mise à jour déjà programmée », après la recherche | `crates/application/src/flow/preliminaries.rs` ; `scheduled.rs` |
| 5. Étape inachevée avant les mises à jour | des mises à jour vont redémarrer l'ordinateur, à installer ou déjà programmées, et ce dont le démarrage a besoin n'a pas abouti dans une application qui attend un redémarrage | nommer ce qui n'est pas fini. Si ce plan relance tout, il passe exceptionnellement avant les mises à jour : le dire, et dire de relancer ensuite pour elles. Si une mise à jour est déjà programmée, s'arrêter et dire comment l'annuler, puis de relancer. Si ce plan en laisse, ne rien proposer et nommer ce qui reste. La question sur le code MOK ne vient pas avant ([chaque cas](../docs/evenements-json.md#une-étape-inachevée-avant-les-mises-à-jour)) | `crates/application/src/flow/unfinished.rs`, `unfinished_before_updates.rs` |
| 5. Pilote qui se compile | un redémarrage va être proposé pour des mises à jour à installer, pour une mise à jour déjà programmée, ou pour des paquets changés depuis le démarrage, et un pilote se compile en arrière-plan, ou rien ne permet de le savoir. Avant tout téléchargement | ne pas redémarrer, puis : attendre la fin, 30 minutes au plus ? Dire avant l'attente que l'arrêter ne change rien. Réussie, reprendre là où l'on en était. Refusée, arrêtée ou sans fin, s'arrêter et dire de relancer plus tard. Échouée, le dire, puis suivre le [tableau](../docs/evenements-json.md#un-pilote-se-compile-avant-les-mises-à-jour) | `crates/application/src/flow/background_build.rs`, `background_build.rs` |
| 5. Code MOK avant les mises à jour | des mises à jour vont redémarrer l'ordinateur, et une demande de clé précédente attend | les étapes de l'écran MOK, puis : avez-vous encore ce code ? Sans oui, ou si le code est incertain, pas de redémarrage : ce plan passe exceptionnellement avant les mises à jour, s'il redonne un code. Si une mise à jour est déjà programmée, s'arrêter et dire de l'annuler d'abord ([chaque cas](../docs/evenements-json.md#le-code-mok-avant-les-mises-à-jour)) | `crates/application/src/flow/before_updates.rs`, `code_before_updates.rs` |
| 5. Résultat inconnu | Fedora ne répond pas | réessayer ? Rien n'est appliqué sans réponse, sauf si la dernière mise à jour a moins de 24 heures | `crates/application/src/flow/preliminaries.rs` ; `search.rs` |
| 5. Système à jour, mais pas redémarré | des paquets importants ont changé depuis le démarrage | redémarrer maintenant ? Refuser n'empêche rien. Pas proposé si la compilation du pilote a échoué. Les choix ne sont retenus qu'après le oui | `crates/application/src/flow/preliminaries.rs` ; `search.rs` |
| 5. Mises à jour à installer | il y en a | taille, place manquante (qui arrête tout), Flatpak mis à jour sans attendre, puis : les installer d'abord ? Sur une connexion limitée, une seconde question | `crates/application/src/flow/updates_first.rs` ; `update.rs`, `update_conditions.rs`, `flatpaks.rs` |
| 5. Préparation | accord donné | mot de passe, puis chaque phase, le module NVIDIA compilé d'avance, les paquets en attente, le résumé de la transaction | `crates/application/src/flow/updates_first.rs` ; `update.rs`, `held_back.rs` |
| 5. Prête | la préparation a réussi | paquets qui partent, batterie, puis : redémarrer maintenant pour installer ? **Sans oui, tout est annulé**, sauf les Flatpak. Viennent alors les étapes 10 et 11, et l'application se fait au retour | `crates/application/src/flow/preliminaries.rs` ; `update.rs` |
| 6. Fichier à télécharger | les mises à jour sont réglées, et ce plan installe ce dont seul l'utilisateur peut prendre le fichier | une question par fichier, voir [ci-dessous](#le-fichier-à-télécharger). S'il contient une licence, elle vient juste après lui. Puis ce qui est laissé de côté sans lui. Rien d'autre n'est demandé avant l'accord | `crates/application/src/flow/downloaded_file.rs` et `left_out.rs` ; `downloaded_file.rs`, `ask` |
| 6. Licence | le fichier vient d'être accepté, et ce logiciel déclare une licence | la place nécessaire et la place libre, puis la préparation du fichier, le texte entier, et l'accord, voir [ci-dessous](#la-licence) | `crates/application/src/flow/license.rs` et `prepared.rs` ; `license.rs`, `ask` |
| 6. Clé à confirmer, à distance | ce plan peut demander une clé, et la session est [à distance](#à-distance) | avant la question, et aussi avec `--yes`, sans bloquer : le prochain démarrage attendra quelqu'un à l'écran MOK. Appliquer reste possible | `crates/application/src/flow/remote.rs` ; `remote.rs`, `write_mok_screen` |
| 6. Confirmation | les mises à jour sont réglées, et il reste quelque chose à exécuter | « Appliquer N changements ? » N ne compte pas ce qui est laissé de côté. Dans une fenêtre, le clic sur « Appliquer » suffit si rien n'a été demandé depuis et si la liste est la même ; `pixodrome-cli` n'a pas de bouton et demande toujours, sauf avec `--yes`. Après l'accord, une mise à jour programmée entre-temps arrête tout : dire laquelle, et de relancer ([détail](../docs/evenements-json.md#laccord-et-lautorisation)) | `crates/application/src/flow/preliminaries.rs` et `authorisation.rs` ; `preliminaries.rs`, `agrees` |

### Le fichier à télécharger

1. **Toujours montrer l'adresse officielle**, et dire que rien ne prouve d'où vient un fichier : l'utilisateur compare lui-même avec son navigateur.
2. Chercher dans son dossier Téléchargements, quel que soit son nom. S'il y a un fichier possible, proposer le plus récent, avec son chemin complet, sans rien ouvrir. Sinon, ouvrir la page dans le navigateur. Sans bureau, ou à distance, rien ne s'ouvre : l'adresse suffit.
3. Demander : prendre ce fichier, en indiquer un autre, chercher de nouveau, ouvrir la page, ou continuer sans.
4. Un mauvais fichier est refusé avec sa raison, sans avoir été lancé et avant tout changement. La question revient, et ne le propose plus tant qu'il n'a pas changé.
5. Ne rien demander si le fichier est déjà à sa place, et qu'il ne manque que le reste, comme l'entrée de menu : le plan dit que le logiciel est incomplet, et « Appliquer » le répare, même avec `--yes`.
6. **Une mise à jour** : le demander si un fichier plus récent que la version en place est dans Téléchargements, même si l'utilisateur n'a pas ajouté ce logiciel (décision du mainteneur, 31/12/2026). Dire que c'est une mise à jour, et que continuer sans elle garde la version en place ; le redire si elle est sautée, quelle que soit la cause. Un fichier plus ancien, ou de la même version, est refusé avec sa raison. Si le logiciel est ouvert, demander de le fermer avant de préparer quoi que ce soit, puis proposer le même fichier. Sans fichier, seule la mise à jour est sautée : ce que le logiciel requiert, et ce qui en dépend, est quand même appliqué.
7. **Une mise à jour que l'utilisateur n'avait pas demandée** : la laisser, elle ou sa licence, n'est ni un échec, ni « tout n'est pas appliqué ». Elle sort du plan avec ce qui ne venait que pour elle, et le bilan n'en parle pas. S'il ne reste rien, dire « Rien à appliquer ».
8. **Le bon fichier, mais autre chose empêche de l'installer** : dire quoi, et quoi faire, puis proposer le même fichier. Une mise à jour de DaVinci Resolve est ainsi refusée, avant toute préparation, si une bibliothèque de projets ne peut pas être copiée ([faits](recherche-logiciels.md#davinci-resolve)). Le contrôle revient juste avant la copie.

Sans fichier, ce logiciel est sauté avec ce qui en dépend, le bilan le dit, et le reste continue. **Rien n'est installé pour un logiciel sauté** : une modification [sur demande](../GLOSSARY.md) que lui seul requiert, comme ses bibliothèques, est laissée de côté avec lui, et le texte et le bilan la nomment. Un logiciel qui l'accompagne aussi, comme le convertisseur, sauf si l'utilisateur l'a ajouté lui-même. Elle est appliquée si autre chose dans le plan la requiert. Une modification qui n'est pas « sur demande » est toujours appliquée. S'il ne reste rien, « Appliquer » n'est pas demandé : le bilan vient tout de suite. S'il ne reste rien pour root, aucun mot de passe n'est demandé. La mise à jour préalable, elle, vient avant cette question, donc avant de le savoir, sauf avec `--yes`, qui ne donne jamais de fichier : elle n'est alors pas exigée. Le chemin n'est pas retenu : après un redémarrage pour des mises à jour, la question revient.

### La licence

Seulement pour un logiciel qui en déclare une, une fois son fichier accepté. Pixodrome l'installe sans lancer l'installeur de l'éditeur : il doit donc montrer lui-même cette licence ([ADR 0013](../docs/adr/0013-seuls-les-logiciels-se-desinstallent.md)).

1. **Dire la place nécessaire et la place libre avant de commencer.** Si elle manque, rien n'est préparé.
2. Annoncer la préparation : la licence peut être au fond du fichier, et l'en sortir prend de quelques secondes à plusieurs minutes. Aucune limite de temps ; l'utilisateur peut l'interrompre.
3. Montrer et demander **comme l'installeur de DaVinci Resolve** (décision du mainteneur, 31/12/2026 ; [ce qu'il fait](recherche-logiciels.md#davinci-resolve)) : le titre « License Agreement », le texte entier, sans caractère de contrôle, puis l'accord. Dans une fenêtre et dans la TUI : le texte défile dans un cadre, avec dessous une case **décochée**, « I agree to the terms and conditions of the license » ; « Suivant » reste désactivé tant qu'elle n'est pas cochée. Dans `pixodrome-cli` : « Do you agree to the terms and conditions of this license? [y/N] » ; tout ce qui n'est pas un oui refuse. Ce qui a été tapé avant que la question soit là est oublié.
4. Ne rien demander si l'utilisateur a déjà accepté exactement ce texte, gardé avec le logiciel : le dire. Ni pour une réparation, qui n'a pas besoin du fichier.
5. Une licence que rien ne permet de montrer n'est jamais acceptée d'office : dire pourquoi, et sauter le logiciel.

Sans accord, le logiciel est sauté comme sans fichier, avec les mêmes règles. Le bilan dit que c'est faute d'accord, ou pourquoi la licence n'a pas pu être montrée.

**Rien ne reste de la préparation** après l'installation, un refus, un « non » à « Appliquer », un mot de passe refusé, Ctrl+C ou une fenêtre fermée. Si l'ordinateur s'est éteint, elle est supprimée au passage suivant, quoi que l'utilisateur applique. Un autre Pixodrome ouvert garde la sienne.

## L'application et la suite

| Étape | Ce qui est montré ou demandé | Code |
|---|---|---|
| 7. Mot de passe | seulement si une étape a besoin de root. Celui d'un administrateur, demandé par `pkexec`, jamais par Pixodrome. Fermer la demande n'est pas une erreur : rien n'a changé | `apply.rs`, `no_report` |
| 7. Progression | « 3 sur 12 », le titre, ce qui reste ; les sorties des commandes ; chaque transaction DNF, retraits en premier, avec un mot et un symbole. Puis les étapes de la session, sans root | `apply.rs`, `write_progress` |
| 7. Code MOK | dès qu'il est tiré : le noter ou le photographier | `apply.rs`, `Event::MokCode` |
| 7. Arrêt demandé | la modification en cours se termine, rien d'autre ne commence. Ne pas éteindre avant le bilan | `apply.rs`, `Event::StopRequested` |
| 8. Bilan | le résultat de chaque modification, les parties qui lui manquent, comme un greffon, les derniers messages d'un échec, « tout n'est pas appliqué » s'il le faut, et où sont les journaux | `apply.rs`, `write_report` |
| 9. Ce qui reste | après la seule réparation du pilote, relancer Pixodrome avec les autres choix une fois le pilote en marche ; redémarrage attendu et pour quoi ; étape suivante de Secure Boot, de l'entrée EAC ou du pilote qui attend une clé ; noyau que Secure Boot refuserait ; menu de démarrage qui ignore le noyau par défaut, si le pilote ou le choix concerné vient d'être lancé ; ancien noyau gardé pour le pilote NVIDIA ; **ne pas redémarrer** si un pilote se compile encore ou n'a pas pu être compilé, ou si ce dont le démarrage dépend a échoué ; fermer la session si cela suffit ; la ligne à coller ailleurs, comme pour capturer un jeu avec OBS Studio, sur sa propre ligne et facile à copier ; ce que l'utilisateur ne devinerait pas de ce qui vient d'être fait (`notice_once_there`, puis `applied_notices` du catalogue), comme l'absence de micro, qui bloque les exports de DaVinci Resolve, un fichier téléchargé qui ne sert plus, ou une bibliothèque de projets qui n'a pas pu être copiée. Dans l'ordre de la liste [Après le bilan](../docs/evenements-json.md#après-le-bilan). Dire aussi ce qui n'a pas pu être enregistré, sans rien empêcher | `crates/application/src/flow/end.rs`, qui le décide ; `apply.rs`, `write_remaining` |
| 9. Étapes dans le firmware | seulement si le redémarrage vers le firmware est proposé, juste avant la question, ou à distance, sans la question. En Setup Mode, « restaurer les clés d'usine » n'est dit qu'une fois l'ordinateur prêt, jamais dans le même passage que ce qui attend un redémarrage ([règle](secure-boot.md#le-setup-mode)) | `firmware.rs` |
| 9. Choix retenus | seulement si un redémarrage est proposé, ou s'il ne l'est pas seulement parce que la session est à distance, et qu'il reste quelque chose à faire ou à confirmer. Sans question : ils sont gardés 30 jours, comment les reprendre, comment les abandonner. Avant les questions qui suivent, donc aucune réponse ne les perd ([règle](mises-a-jour.md#choix-retenus-rappel-et-reprise)). Oubliés d'eux-mêmes une fois qu'ils ont servi | `crates/application/src/flow/end.rs`, qui les retient ou les oublie ; `resume.rs`, `write_outcome` |
| 9. Écran MOK | le code de nouveau, les étapes de cet écran en anglais, quoi faire s'il est perdu, puis : l'avez-vous noté ? Sans oui, pas de redémarrage. Le code d'une application précédente est à retrouver. Un code inutile est à oublier. Un code incertain est à redemander en relançant : aucun redémarrage n'est alors proposé ([chaque cas](../docs/evenements-json.md#le-code-mok)) | `crates/application/src/flow/code.rs`, qui le décide sans connaître le code ; `apply.rs`, `write_code_advice`, `confirm_code` |
| 9. Être devant l'ordinateur | à distance, si l'écran MOK peut venir : serez-vous devant l'ordinateur à son redémarrage ? Sans oui, pas de redémarrage | `crates/application/src/flow/end.rs` ; `remote.rs`, `confirm_presence` |
| 10. Redémarrage | enregistrer son travail, puis : redémarrer, redémarrer dans le firmware, ou pas maintenant. Depuis une console ou par SSH, si l'utilisateur a GNOME ou KDE ouvert sur l'ordinateur, ce bureau redémarre : dire avant la question d'y enregistrer aussi son travail, puis où sa demande s'affiche : sur l'écran de l'ordinateur, vu de SSH ; sur une autre console, où passer avec Ctrl+Alt et une touche de fonction, si l'utilisateur est devant. Interrompu par Ctrl+C pendant cette attente, dire que ce bureau peut encore redémarrer l'ordinateur, et où l'annuler. Sans GNOME ni KDE ouvert, dire **avant la question** que toutes les applications seront fermées sans rien demander. Les deux, ici comme à l'étape 5. Dire avant que GNOME redémarre seul après une minute, et KDE après deux, depuis une autre console ou par SSH aussi. Par SSH, dire que KDE ne montre rien tant que son écran est verrouillé. Annuler dans le bureau n'est pas un échec. Le parcours refuse un redémarrage qui n'est pas proposé, ou dont le code MOK n'est pas noté | `crates/application/src/flow/end.rs`, `restart_request` ; `apply.rs`, `confirm_restart` ; `restart.rs` ; la demande, `crates/application/src/flow/restart.rs` |
| 11. Retour | un nouveau terminal affiche une ligne de rappel. Ouvrir Pixodrome refait tout le parcours, depuis l'étape 2 | `resume.rs`, `write_reminder` |

## Désinstaller un logiciel

Une action à part, que l'utilisateur demande pour un seul logiciel, qu'il ait été installé par Pixodrome ou non ([ADR 0013](../docs/adr/0013-seuls-les-logiciels-se-desinstallent.md)). Dans `pixodrome-cli` : `uninstall ID`. Ni mise à jour préalable, ni redémarrage proposé. Tout est décidé dans `crates/application/src/flow/uninstall.rs` ; les phrases sont dans `crates/cli/src/uninstall.rs`.

| Étape | Ce qui est montré ou demandé |
|---|---|
| 1. Refus | avant toute question, avec sa raison : l'ordinateur n'est pas pris en charge ; ce n'est pas un logiciel ; il n'est pas installé, même en partie, et rien de ce que Pixodrome a rangé pour lui ne reste ; il est là sous une autre forme, que Pixodrome ne désinstalle pas : dire laquelle, et la commande qui la retire ; il est ouvert, à quitter d'abord ; une mise à jour est programmée, à installer d'abord en redémarrant, sauf si root n'a rien à retirer ; ses commandes effaceraient des données de l'utilisateur, à déplacer d'abord. Une vérification sans réponse refuse aussi |
| 2. Ce qui part | le logiciel, d'où qu'il vienne : l'utilisateur n'a pas à le savoir. L'OBS Studio de Fedora part comme celui de Flathub, et n'est jamais dit « remplacé ». Le titre, ce que font les commandes, ces commandes exactes, et les paquets qui partent. Puis la même chose pour ce qui l'accompagne et qui est là, comme le convertisseur avec DaVinci Resolve : il part aussi. S'il ne peut pas partir, car il est ouvert par exemple, rien ne part |
| 3. Ce qui reste | les fichiers et les réglages de l'utilisateur, avec l'emplacement et la taille de ceux qui sont là. Une taille longue à calculer est dite inconnue : elle ne retarde pas la question. Ne jamais proposer de les supprimer. Et les autres paquets venus avec lui, comme les bibliothèques, même si rien n'en a plus besoin. Puis ce que l'utilisateur ne devinerait pas (`uninstall_notices` du catalogue) : des réglages que la version installée par Pixodrome ne relira pas, des raccourcis qui ne marcheront plus, un service qui reste |
| 4. Question | « Désinstaller X ? », ou « X et Y ? », tout ce qui part étant nommé. Entrée, une fenêtre fermée ou une absence de réponse : non |
| 5. Mot de passe | comme pour une application : aucun si root n'a rien à retirer. Refusé, rien ne part, pas même ce qui se retire sans lui. La demande est jugée de nouveau. L'assistant root refuse aussi si une autre action est en cours |
| 6. Progression | la sortie des commandes et la transaction DNF. Un autre paquet qui a besoin du logiciel bloque tout : le nommer, rien n'est retiré |
| 7. Bilan | désinstallé ou non, pourquoi, ce qui reste encore, avec les mêmes emplacements et tailles, les mêmes phrases en plus, et où sont les journaux |

## À distance

Deux moments, avant le démarrage de Fedora, demandent d'être devant l'ordinateur : l'**écran MOK**, où il s'arrête et attend sans compte à rebours, et les **réglages du firmware**. Depuis un autre ordinateur, on ne pourrait plus le joindre (décision du mainteneur, 31/12/2026).

**La session est distante** si logind l'indique (`Remote`) ou si la variable `SSH_CONNECTION` existe : l'un suffit, car `sudo` et `su` perdent la variable, et une connexion peut ne pas ouvrir de session. Une console et un bureau ouverts sur place ne le sont pas.

| | Ce qui change |
|---|---|
| Firmware | ce redémarrage n'est jamais proposé, ni à la fin, ni après la question sur Secure Boot, et le parcours le refuse. Les étapes restent montrées, avec le conseil de les faire sur place, et les choix sont retenus. Le plan qui nomme ces étapes donne le même conseil, et le contrôle EAC aussi, pour ce qui se corrige dans le firmware (TPM, IOMMU) |
| Clé que ce plan peut demander | un avertissement avant « Appliquer », puis une question avant le redémarrage |
| Clé qu'une application précédente a demandée | la même question avant des mises à jour, à installer ou déjà programmées, avant tout téléchargement ; un rappel juste avant de redémarrer. Sans oui, rien n'est changé : relancer plus tard. Avec `--yes`, un avertissement à la place, que la mise à jour soit à installer ou déjà programmée, et même si le code n'est pas sûr : l'utilisateur redémarrera sans Pixodrome |
| Demande de firmware restée en attente, faite par quelqu'un d'autre | un redémarrage normal l'annule. À distance, logind peut le refuser : l'ordinateur ne redémarre alors pas, et la commande qui l'annule est donnée |

- L'avertissement avant « Appliquer » dit « peut demander » : seul root sait si Secure Boot accepte déjà la clé. La question avant le redémarrage, elle, ne vient que si une demande attend.
- Essayé par une vraie session SSH, en conteneur, sur Fedora 44 le 31/12/2026 : `loginctl show-session auto` répond `yes`, même sans la variable. L'avertissement, la question et l'écran MOK : en machine virtuelle, Fedora 44 et 45, le même jour ([essai AE](essai-machine-virtuelle.md#ae-console-ssh-et-xfce)).
- **Limite connue** : un `tmux` ouvert sur place puis repris par SSH peut passer inaperçu, car ses programmes gardent la session et les variables du départ.

## Les questions et leur réponse par défaut

Une interface garde le même défaut : la touche Entrée, une fenêtre fermée ou une absence de réponse ne doivent jamais faire plus que ce tableau.

| Question | Par défaut | Avec `--yes` |
|---|---|---|
| Secure Boot | le garder ainsi | non posée, il reste ainsi |
| Installer les mises à jour, réessayer, redémarrer pour elles | non | non posée : rien n'est fait, code de sortie 10. L'application continue si le système est à jour mais pas redémarré, s'il ne reste que des paquets en attente, ou si nos mises à jour datent de moins de 24 heures |
| Télécharger sur une connexion limitée | non | jamais atteinte |
| Attendre la fin de la compilation d'un pilote | non : rien ne change, relancer plus tard | non posée, et aucune attente : un avertissement, et le même code de sortie que sans cette compilation |
| Quel fichier téléchargé | aucun : continuer sans ce logiciel, ou sans sa mise à jour, même si un fichier est proposé | non posée : il est sauté, avec ce qui ne vient que pour lui, et rien ne s'ouvre |
| Accepter une licence | non : continuer sans ce logiciel | jamais acceptée : sans fichier, ce logiciel est déjà sauté |
| Appliquer | non | oui, sauf une réparation du pilote qui annulerait une mise à jour programmée : code 10 |
| Désinstaller un logiciel | non | oui, le mot de passe reste demandé s'il en faut un |
| Code MOK noté | non, donc pas de redémarrage | posée quand même |
| Être devant l'ordinateur, à distance | non, donc pas de redémarrage | posée quand même |
| Redémarrer | non | posée quand même |

## Décidé pour les interfaces

Par le mainteneur ; raisons et reste à faire dans la [feuille de route](../docs/feuille-de-route.md), étape 7.

- Même contenu dans les trois : analyse, choix, résumé avec les commandes exactes, progression, bilan.
- L'utilisateur choisit dans l'écran au lieu de donner `--add` et `--refuse`. Les modifications automatiques se refusent dans un volet au nom explicite, jamais « Avancé » ; les indispensables ne se refusent pas.
- Chaque modification automatique affiche sa raison, par exemple « Carte AMD détectée ».
- Une page « Logiciels » (étape 5 de la feuille de route).
- L'écran du code MOK a un dessin des touches et un champ d'essai ([ticket nº 20](https://github.com/Chevek/pixodrome/issues/20)).
- Une case, cochée au départ, annonce l'ouverture automatique après le redémarrage.
- L'envoi du journal est proposé, décoché au départ.
- La forme : étapes successives pour [GNOME](interface-gnome.md#parcours-validé), écran d'accueil sans suite imposée pour [KDE](interface-kde.md#contraintes-du-projet), une question à la fois en [lignes simples](interface-tui.md#décisions-du-projet) dans la TUI.

**Pas encore décidé** : où se placent, dans ces écrans, les étapes 2, 4, 5, 9 et 10. À poser au mainteneur en écrivant la spec de l'étape 7.
