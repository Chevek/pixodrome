# Parcours commun aux interfaces

Tout ce qu'une interface montre et demande, dans l'ordre, de l'ouverture au retour après le redémarrage. À lire avant de concevoir ou de relire un écran, avec le document de son interface : [TUI](interface-tui.md), [GNOME](interface-gnome.md) ou [KDE](interface-kde.md), qui n'ont que leurs règles et leurs différences.

Ne sont pas ici : les fonctions et les champs à lire ([plan](../docs/plan-json.md), [événements](../docs/evenements-json.md)) et le fonctionnement interne des mises à jour et du redémarrage ([mises à jour](mises-a-jour.md)).

**Ce qui est un fait, et ce qui ne l'est pas.** Seul `pixodrome-cli` existe. Les tableaux décrivent ce qu'il fait au 28/12/2026, relevé dans `crates/cli/src/`. La place de chaque étape dans les écrans des trois interfaces n'est décidée que dans « Décidé pour les interfaces ».

## Règles communes

- Tout se fait au clavier seul, avec un lecteur d'écran et en grand texte. Jamais la couleur seule : un mot ou un symbole dit la même chose.
- Chaque modification montre le terme Linux et son équivalent Windows (`windows` dans le catalogue).
- Les textes supportent l'allongement dû à la traduction.
- L'intégration au bureau passe avant la symétrie : en cas de conflit, la HIG du bureau l'emporte.
- Aucune règle du moteur n'est refaite dans une interface : elle montre le plan, elle ne le corrige pas.
- Ne jamais promettre d'annuler une modification appliquée : aucune ne se défait.
- Un message sur un résultat suit `CODING_STANDARDS.md`.

## Le parcours en bref

1. Refus éventuel de l'ordinateur ou du bureau
2. Choix retenus avant un redémarrage
3. Question sur l'usage, en Setup Mode
4. Plan
5. Question sur Secure Boot
6. Mises à jour, qui passent avant l'application
7. Confirmation
8. Mot de passe et progression
9. Bilan
10. Ce qui reste, code MOK compris
11. Choix à retenir, puis redémarrage
12. Retour dans la session

La plupart des étapes n'apparaissent que si elles sont utiles. Sans rien de particulier, il reste 4, 5, 6, 7, 8, 9 et souvent 11.

## Avant le plan

| Étape | Quand | Ce qui est montré ou demandé | Code |
|---|---|---|---|
| 1. Refus | pas Fedora, version ou bureau non accepté | la raison, puis fin | `text.rs`, `refusal` |
| 2. Choix retenus | `apply --resume` | leur date, ce qui est fait, reste, attend encore la clé locale, est nouveau ou a disparu depuis, et les choix devenus impossibles avec leur raison | `resume.rs`, `write_changes` |
| 2. Choix retenus | `apply` avec d'autres choix | une note : ils existent et ne servent pas ici | `resume.rs`, `write_unused` |
| 3. Usage | Setup Mode sans clé personnelle, et aucun redémarrage attendu | « Que voulez-vous faire de cet ordinateur ? » : jouer aux jeux protégés, utiliser CachyOS, ou rien pour l'instant. Chaque réponse dit ses effets. Le plan est ensuite recalculé | `usage.rs` ; raisons : [ADR 0008](../docs/adr/0008-cachyos-sur-demande-avec-secure-boot.md) |

## Le plan

Dans cet ordre (`text.rs`, `write_plan`) :

1. Fedora et le bureau ; la phrase « rien ne change avant votre accord ».
2. Secure Boot : son état, ce que chaque état permet, sans conseil (`secure_boot.rs`).
3. Ce qui est détecté, « indéterminé » compris.
4. Les avertissements, celui du module NVIDIA manquant toujours en premier. Si le menu de démarrage ignore le noyau par défaut, ou si on ne peut pas le savoir (`default_kernel.rs`), le dire avant tout ce qui parle de ce noyau, avec la commande qui le corrige. Avec « Performance » à appliquer, l'ancien noyau de Fedora qui viendra peut-être, avec sa taille (pas tant que ce pilote attend la clé locale) ; puis, dans les plans suivants, le noyau gardé (`kept_kernel.rs`).
5. Déjà fait. Puis ce qui serait appliqué, numéroté dans l'ordre.
6. Ce qui viendra plus tard, une fois le firmware en Setup Mode, ou une fois la clé locale acceptée par Secure Boot.
7. Ce qui est écarté, avec toutes les raisons.
8. Les restes, et ce que Pixodrome en fait.

Chaque modification a son titre, son équivalent Windows, sa raison, son état, son avertissement (`notice`) s'il y en a un, et ses commandes exactes avec ce qu'elles font.

## Du plan à la confirmation

| Étape | Quand | Ce qui est montré ou demandé | Code |
|---|---|---|---|
| 5. Secure Boot | son état est « actif » ou « inactif », et le module NVIDIA ne manque pas. Pas si un redémarrage est attendu, sauf pour reprendre ce qui a échoué avant de l'activer | « Garder Secure Boot ainsi, ou le changer ? » Garder continue. Changer n'applique pas ce plan : Pixodrome fait d'abord appliquer ce qui doit l'être avant, puis montre les étapes dans le firmware, que seul l'utilisateur peut faire | `change.rs`, `firmware.rs` |
| Rien à appliquer | le plan n'a rien à exécuter | « Rien à appliquer », puis l'étape 10 : une clé ou un redémarrage peut rester | `apply.rs`, `confirm_and_apply` |
| Réparation du pilote | le module NVIDIA manque | seule la réparation est possible. Elle passe **avant** l'étape 6, et prévient si elle annule une mise à jour programmée | `driver_module.rs`, `scheduled.rs` |
| 6. Firmwares | des mises à jour de firmware attendent | une note, avec l'outil du bureau à ouvrir. Pixodrome ne les installe pas | `firmware_updates.rs` |
| 6. Mise à jour déjà programmée | par Pixodrome, Discover ou un outil inconnu, ou changement de version de Fedora ([détail](mises-a-jour.md#quand-les-mises-à-jour-sont-exigées)) | elle passe d'abord : redémarrer maintenant ? Sinon, rien n'est appliqué | `scheduled.rs` |
| 6. Recherche | toujours, sauf cas précédent | annoncer que cela peut durer quelques minutes ; ce qu'est devenue la mise à jour précédente ; dépôts tiers sans réponse, sans bloquer | `requirement.rs` |
| 6. Mise à jour programmée par GNOME Software | l'application commencerait sans mise à jour préalable, qui l'aurait remplacée | comme « Mise à jour déjà programmée », après la recherche | `requirement.rs`, `scheduled.rs` |
| 6. Résultat inconnu | Fedora ne répond pas | réessayer ? Rien n'est appliqué sans réponse, sauf si la dernière mise à jour a moins de 24 heures | `requirement.rs` |
| 6. Système à jour, mais pas redémarré | des paquets importants ont changé depuis le démarrage | redémarrer maintenant ? Refuser n'empêche rien | `requirement.rs`, `propose_restart` |
| 6. Mises à jour à installer | il y en a | taille, place manquante (qui arrête tout), Flatpak mis à jour sans attendre, puis : les installer d'abord ? Sur une connexion limitée, une seconde question | `update.rs`, `update_conditions.rs`, `flatpaks.rs` |
| 6. Préparation | accord donné | mot de passe, puis chaque phase, le module NVIDIA compilé d'avance, les paquets en attente, le résumé de la transaction | `update.rs`, `held_back.rs` |
| 6. Prête | la préparation a réussi | paquets qui partent, batterie, puis : redémarrer maintenant pour installer ? **Sans oui, tout est annulé**, sauf les Flatpak. Viennent alors les étapes 11 et 12, et l'application se fait au retour | `update.rs` |
| 7. Confirmation | le système est à jour | « Appliquer N changements ? » Après le oui, vérifier qu'aucune mise à jour n'a été programmée entre-temps | `apply.rs` |

## L'application et la suite

| Étape | Ce qui est montré ou demandé | Code |
|---|---|---|
| 8. Mot de passe | celui d'un administrateur, demandé par `pkexec`, jamais par Pixodrome. Fermer la demande n'est pas une erreur : rien n'a changé | `apply.rs`, `no_report` |
| 8. Progression | « 3 sur 12 », le titre, ce qui reste ; les sorties des commandes ; chaque transaction DNF, retraits en premier, avec un mot et un symbole. Puis les étapes de la session, sans root | `apply.rs`, `write_progress` |
| 8. Code MOK | dès qu'il est tiré : le noter ou le photographier | `apply.rs`, `Event::MokCode` |
| 8. Arrêt demandé | la modification en cours se termine, rien d'autre ne commence. Ne pas éteindre avant le bilan | `apply.rs`, `Event::StopRequested` |
| 9. Bilan | le résultat de chaque modification, les derniers messages d'un échec, « tout n'est pas appliqué » s'il le faut, et où sont les journaux | `apply.rs`, `write_report` |
| 10. Ce qui reste | redémarrage attendu et pour quoi ; étape suivante de Secure Boot, de l'entrée EAC ou du pilote qui attend la clé locale ; noyau que Secure Boot refuserait ; menu de démarrage qui ignore le noyau par défaut, si le pilote ou le choix concerné vient d'être lancé ; ancien noyau gardé pour le pilote NVIDIA ; **ne pas redémarrer** si un pilote se compile encore, ou si ce dont le démarrage dépend a échoué ; fermer la session si cela suffit | `apply.rs`, `finish` |
| 10. Étapes dans le firmware | seulement si le redémarrage vers le firmware est proposé, juste avant la question | `firmware.rs` |
| 10. Écran MOK | le code de nouveau, les étapes de cet écran en anglais, quoi faire s'il est perdu, puis : l'avez-vous noté ? Sans oui, pas de redémarrage | `apply.rs`, `write_mok_screen`, `confirm_code` |
| 11. Choix à retenir | seulement si un redémarrage est proposé et qu'il reste quelque chose à faire ou à confirmer : les garder 30 jours ? | `resume.rs`, `offer` |
| 11. Redémarrage | enregistrer son travail, puis : redémarrer, redémarrer dans le firmware, ou pas maintenant. Dire avant que GNOME redémarre seul après une minute, et KDE après deux. Annuler dans le bureau n'est pas un échec | `apply.rs`, `propose_restart` ; `restart.rs` |
| 12. Retour | un nouveau terminal affiche une ligne de rappel. Ouvrir Pixodrome refait tout le parcours, depuis l'étape 2 | `resume.rs`, `write_reminder` |

## Les questions et leur réponse par défaut

Une interface garde le même défaut : la touche Entrée, une fenêtre fermée ou une absence de réponse ne doivent jamais faire plus que ce tableau.

| Question | Par défaut | Avec `--yes` |
|---|---|---|
| Usage en Setup Mode | rien pour l'instant | non posée, rien n'est choisi |
| Secure Boot | le garder ainsi | non posée, il reste ainsi |
| Installer les mises à jour, réessayer, redémarrer pour elles | non | non posée : rien n'est fait, code de sortie 10. L'application continue si le système est à jour mais pas redémarré, s'il ne reste que des paquets en attente, ou si nos mises à jour datent de moins de 24 heures |
| Télécharger sur une connexion limitée | non | jamais atteinte |
| Appliquer | non | oui, sauf une réparation du pilote qui annulerait une mise à jour programmée : code 10 |
| Code MOK noté | non, donc pas de redémarrage | posée quand même |
| Retenir les choix | **oui**, sauf si personne ne peut répondre | posée quand même |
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

**Pas encore décidé** : où se placent, dans ces écrans, les étapes 2, 3, 5, 6, 10 et 11. À poser au mainteneur en écrivant la spec de l'étape 7.
