# Feuille de route

Ce qui reste à faire, et ce que le mainteneur a déjà décidé pour chaque étape. À lire avant toute spec et toute nouvelle étape. Ce qui existe est décrit ailleurs : [carte du code](architecture.md), [ADR](adr/), `documentations/`.

**Étape en cours : la 5, l'infrastructure des logiciels**, spécifiée dans le [ticket nº 214](https://github.com/Chevek/pixodrome/issues/214). Il en reste, pour le convertisseur de DaVinci Resolve ([nº 233](https://github.com/Chevek/pixodrome/issues/233)), écrit, l'essai avec de vraies vidéos ([nº 255](https://github.com/Chevek/pixodrome/issues/255)). **Étape suivante : la 6**, qui commence par la tranche 2 du [parcours commun](#parcours-commun-aux-interfaces), spécifiée dans le [ticket nº 269](https://github.com/Chevek/pixodrome/issues/269) ; le reste est à spécifier. Les étapes 1 à 4, la tranche 1 du [parcours commun](#parcours-commun-aux-interfaces) et le lot 1 de la montée de version de Fedora sont faits.

## Tenir ce document à jour

- Une décision du mainteneur y entre dès qu'elle est prise, avec sa date.
- Quand une étape est spécifiée dans un ticket GitHub, retirer d'ici ce que la spec reprend.
- Quand elle est faite, vérifier que ses décisions sont dans un ADR ou dans le document du sujet, puis retirer la section. Les numéros restent les mêmes.

## Ordre des étapes

Décidé par le mainteneur le 27/12/2026.

| Étape | État |
|---|---|
| 1. Corrections EAC v2 | Fait, [ticket nº 74](https://github.com/Chevek/pixodrome/issues/74) |
| 2. Essai EAC v2 sur la machine AMD | Réussi le 27/12/2026, un essai reste (voir plus bas) |
| 3. Mise à jour préalable et relance | Fait, [ticket nº 89](https://github.com/Chevek/pixodrome/issues/89), sauf l'ouverture automatique, reportée à l'étape 7 |
| 4. Moteur ouvert aux autres bureaux, à la console et à SSH | Fait, [ticket nº 200](https://github.com/Chevek/pixodrome/issues/200) ; décisions dans les ADR [0001](adr/0001-moteur-commun-deux-interfaces-natives.md) et [0002](adr/0002-assistant-root-par-identifiants.md) |
| 5. Infrastructure des logiciels | Fait, [ticket nº 214](https://github.com/Chevek/pixodrome/issues/214) ; DaVinci Resolve est écrit, [nº 232](https://github.com/Chevek/pixodrome/issues/232), et essayé sur un vrai PC ; son convertisseur est écrit, [nº 233](https://github.com/Chevek/pixodrome/issues/233) ; reste à l'essayer avec de vraies vidéos, [nº 255](https://github.com/Chevek/pixodrome/issues/255) |
| 6. Noyau OGC, et mises à jour hors dépôts | Tranche 2 du parcours commun spécifiée, [ticket nº 269](https://github.com/Chevek/pixodrome/issues/269) ; le reste est à spécifier |
| 7. Interfaces : TUI, puis GNOME, puis KDE | À spécifier, après les étapes 4 à 6 dans cet ordre |
| 8. Première liste de logiciels, traductions, distribution | À spécifier |

La v1 demande GNOME et KDE. Elle peut sortir sans la TUI si celle-ci prend du retard.

La TUI a besoin de l'étape 4, faite, pour servir hors de GNOME et de KDE, et de l'étape 5 pour sa page « Logiciels ». Rien dans le code ne la lie à l'étape 6 : seul l'ordre décidé la place après.

## Restes des étapes faites

- **Application des modifications** : la spec ([nº 23](https://github.com/Chevek/pixodrome/issues/23)) est fermée depuis le 28/12/2026, par décision du mainteneur, sans attendre l'application complète sur son PC AMD. Cet essai reste à faire, avec son accord ce jour-là.
- **Essais sur du vrai matériel** : EAC v2 après une mise à jour du noyau, toute carte NVIDIA, et le reste, dans `documentations/reste-a-verifier.md`.
- **`akmods` de CachyOS** : corrigé dans leur COPR le 29/12/2026 (0.6.2-23, [PR nº 138](https://github.com/CachyOS/copr-linux-cachyos/pull/138)). Le contournement du pays est retiré de `system/pixodrome-akmods-key` (décision du mainteneur, 30/12/2026).
- **Noyaux CachyOS et clé de « db »** : la [PR nº 139](https://github.com/CachyOS/copr-linux-cachyos/pull/139) est fusionnée depuis le 30/12/2026. Attendre que les noyaux LTO, GCC et LTS soient publiés avec elle : au 31/12/2026, aucun ne l'est. D'ici là, rien ne change dans le code (décision du mainteneur, 30/12/2026). La suite : `documentations/recherche-akmods-cachyos.md`.
- **Clé personnelle** : le code qui la reconnaît reste. Un utilisateur peut avoir mis la sienne dans « db » sans Pixodrome, pour un noyau CachyOS avec Secure Boot (décision du mainteneur, 30/12/2026).

## Noyaux, pilotes et clés plus simples

Spec : [ticket nº 135](https://github.com/Chevek/pixodrome/issues/135). Décisions du mainteneur :

- **28/12/2026** : reprendre d'anciens noyaux dans l'archive de Fedora, s'ils sont signés ; ne plus cocher CachyOS d'office ; une seule clé MOK pour tout signer. Le détail et ce qui est perdu sont dans la spec ; preuves et options écartées : `documentations/recherche-decisions-materiel.md`.
- **Résultat, 29/12/2026** : 8 décisions possibles sur un ordinateur neuf au lieu de 21, 99 combinaisons d'avertissements au lieu de 230. La carte des décisions (`docs/decisions-materiel.md`) les compte, et `tools/check.sh` échoue si elle n'est plus à jour. La spec est terminée et dans `main` depuis le 30/12/2026, essais en machine virtuelle compris. Reste : une vraie carte NVIDIA.
- **29/12/2026, noyau gardé** : jusqu'au redémarrage, DNF ne retire aucun ancien noyau, même en dehors de Pixodrome. Sans cela, un `dnf upgrade` fait avant de redémarrer retire le noyau gardé, et l'ordinateur perd son pilote (essayé en conteneur). Coût accepté : quelques noyaux de plus dans `/boot` pendant ce temps.
- **29/12/2026, pilote NVIDIA en place que Secure Boot refuse à coup sûr** : Pixodrome le remplace et demande la clé locale en un seul passage. Il ne marche déjà pas : rien n'est perdu si l'écran MOK est manqué. Un pilote qui marche, ou dont l'état est inconnu, garde les deux passages.
- **29/12/2026, passer d'un pilote qui marche à « Protected Games »** : deux passages, la clé d'Universal Blue d'abord, le pilote ensuite. Le pilote en place marche encore si l'écran MOK est manqué. Coût accepté : un redémarrage de plus qu'avant.
- **29/12/2026, `akmods` seul et `/tmp` trop petit** ([ticket nº 162](https://github.com/Chevek/pixodrome/issues/162)) : Pixodrome ne change pas le réglage du service de Fedora. Un module coupé par une mise à jour faite sans Pixodrome est réparé à son prochain passage. Le réglage écarté est dans `documentations/nvidia.md`.
- **30/12/2026, l'expliquer et le réparer** : quand Pixodrome peut établir de manière sûre que `/tmp` trop petit a abîmé ou empêché le module, il le dit et propose la solution. Sinon, il n'affirme rien. Le service de Fedora reste inchangé.
- **29/12/2026, essais longs** : une seule version de Fedora par ticket, les deux par lot ; un ticket peut commencer avant la fin des essais du précédent, sauf pour le démarrage et les clés ; les grands essais restent sur l'ordinateur du mainteneur, pas sur GitHub. Règles : `docs/agents/travail-en-parallele.md`.
- **30/12/2026, firmware sans Secure Boot** ([ticket nº 180](https://github.com/Chevek/pixodrome/issues/180)) : traité comme un BIOS ancien. Ni « Protected Games », ni entrée EAC ; « Performance » remplace « Protected Games » s'il est déjà là. Secure Boot seulement inactif : rien ne change, l'utilisateur peut encore l'activer.
- **29/12/2026, choix du noyau par défaut** : quand l'utilisateur choisit Fedora par défaut et garde CachyOS installé, Pixodrome respecte ce choix aux passages suivants, sauf pour protéger le démarrage.

## Parcours commun aux interfaces

Un module commun, le **parcours** (`GLOSSARY.md`), dit l'ordre des questions et ce qui bloque la suite, pour toutes les interfaces. Il a déjà la fin, les choix retenus et le redémarrage. Le reste n'est encore écrit que dans `crates/cli/src/`, mêlé à l'affichage : [ADR 0012](adr/0012-un-parcours-commun-que-chaque-interface-mene.md).

- **Tranche 1, avant l'étape 4** (la fin, les choix retenus, le redémarrage) : fait, [ticket nº 186](https://github.com/Chevek/pixodrome/issues/186).
- **Tranche 2, avant le reste de l'étape 6** (les préalables, les redémarrages hors de la fin, le changement de Secure Boot) : spécifiée le 01/01/2027, avec les décisions du mainteneur, dans le [ticket nº 269](https://github.com/Chevek/pixodrome/issues/269).

Décisions du mainteneur, 31/12/2026, valables aussi pour la tranche 2 :

- **Déplacer du code ne change ni les textes ni les codes de sortie de `pixodrome-cli`.** Un défaut trouvé en chemin est corrigé dans une autre PR.
- **Pas de phrases dans le parcours** : elles restent dans `pixodrome-cli` jusqu'à ce que la façon de traduire soit choisie, avant la TUI.
- Une nouvelle question sur une partie déjà déplacée s'écrit dans le parcours, jamais dans `pixodrome-cli`.
- **Code MOK incertain : ne plus proposer le redémarrage**, seulement le conseil de relancer, que ce code vienne de cette application ou d'une précédente. Fait.
- **Redémarrer pour des mises à jour alors qu'une demande de clé attend** : montrer d'abord les étapes de l'écran MOK et demander si l'utilisateur a encore le code. Sans oui, pas de redémarrage : l'application passe alors **avant les mises à jour, cette fois seulement**, car elle seule donne un nouveau code. Impossible si une mise à jour est déjà programmée, que root protège : dire de l'annuler d'abord. Fait.

## 5. Infrastructure des logiciels

Spec : [ticket nº 214](https://github.com/Chevek/pixodrome/issues/214), avec les décisions du mainteneur du 31/12/2026. Raisons : [ADR 0013](adr/0013-seuls-les-logiciels-se-desinstallent.md). Faits et sources : [recherche](../documentations/recherche-logiciels.md). Ici, seulement ce que la spec ne reprend pas.

- **Outil ou logiciel ?** (décision du mainteneur, 28/12/2026) Un outil nécessaire au projet et généralement méconnu vient d'office ou coché : ProtonPlus, Warehouse, Sitra, Embellish, Flatseal. Un logiciel connu, ou l'alternative à un logiciel connu, dépend des usages : il est laissé au choix, décoché.
- **DaVinci Resolve** (décisions du mainteneur, 31/12/2026) : écrit, [ticket nº 232](https://github.com/Chevek/pixodrome/issues/232). **Il entre dans la v1** (décision du mainteneur, 01/01/2027), après l'essai sur un vrai PC ([nº 243](https://github.com/Chevek/pixodrome/issues/243)). Cet essai a confirmé qu'un export demande un micro : Pixodrome prévient s'il n'y en a pas ([nº 244](https://github.com/Chevek/pixodrome/issues/244)). Faits mesurés : [`recherche-logiciels.md`](../documentations/recherche-logiciels.md#davinci-resolve).
- **Convertisseur pour DaVinci Resolve** (décisions du mainteneur, 31/12/2026) : écrit, [ticket nº 233](https://github.com/Chevek/pixodrome/issues/233) ; il reste l'essai avec de vraies vidéos, [nº 255](https://github.com/Chevek/pixodrome/issues/255). Formats, usages et mesures : [`recherche-convertisseur.md`](../documentations/recherche-convertisseur.md). Il garde tout ce que la vidéo dit d'elle-même avant le montage, dont la date de tournage, et retire tout des fichiers à partager ; « garder une copie » garde tout, et le dit (décisions du mainteneur, 01/01/2027). La carte graphique n'est employée que si son pilote, interrogé avant chaque conversion, accepte le fichier à produire ; l'essai d'une seconde de vidéo, relue et comparée, est abandonné (décision du mainteneur, 01/01/2027, [raison](../documentations/recherche-convertisseur.md#carte-graphique)). Restent pour plus tard :
  - à l'étape 7, ses interfaces GNOME, KDE et TUI, chacune après celle de Pixodrome et selon les mêmes règles. Celle qui est installée suit le bureau : GNOME, KDE, ou TUI ailleurs. Les usages d'abord ; les autres choix dans un volet « Autres formats », jamais « Avancé » ;
  - à l'étape 8, publier `pixodrome-converter` en même temps que `pixodrome`, dans un dépôt dont l'identifiant contient `pixodrome` : le convertisseur vient alors avec DaVinci Resolve, sans changer le catalogue. Retirer ensuite des deux README la phrase qui dit qu'il viendra avec le premier paquet publié.
- **Mise à jour de DaVinci Resolve** (décision du mainteneur, 31/12/2026) : Resolve annonce ses nouvelles versions et les télécharge par le navigateur, sans les installer. Un `apply` simple propose donc la mise à jour dès qu'un fichier plus récent est dans Téléchargements, sans `--add`. Entrée garde la version en place ; `--yes` ne met jamais à jour. Si une bibliothèque de projets ne peut pas être copiée, car son disque est débranché ou qu'elle est sur un serveur, la mise à jour est refusée, en disant laquelle et quoi faire.
- **Licence d'un logiciel** (décision du mainteneur, 31/12/2026) : présentée et acceptée comme dans l'installeur de DaVinci Resolve, case à cocher dans les fenêtres, question « y/N » dans `pixodrome-cli` ([parcours](../documentations/interface-parcours.md#la-licence)).
- **Essais de DaVinci Resolve** (décision du mainteneur, 31/12/2026) : avec `tools/resolve.sh` ([mode d'emploi](../tools/resolve/README.md)) et la 21.0.4, qui accepte les scripts, sauf pour essayer une version précise.
- **OBS Studio de Fedora** (décision du mainteneur, 31/12/2026) : `uninstall obs-studio` le désinstalle aussi, en paquet ou en Flatpak, car l'utilisateur n'a pas à savoir d'où vient son logiciel. Celui de Flathub installé pour un seul utilisateur (`--user`) est seulement expliqué.
- **GStreamerVaapi** (décision du mainteneur, 31/12/2026) : ce greffon d'OBS reste dans la liste. Il ne fait planter OBS que sans le dossier `/dev/dri/by-path`, donc dans nos conteneurs. Pas de ticket chez son auteur.
- **Lanceur d'Epic Games** : l'AppImage officielle, pas le paquet non vérifié de Flathub. À revoir si Epic publie un RPM ou un Flatpak vérifié.

## 6. Noyau OGC, et mises à jour hors dépôts

**La caméra virtuelle d'OBS** (décisions du mainteneur, 31/12/2026) vient aussi ici, avec le module d'Universal Blue : avec « Protected Games », avec le noyau OGC, et avec le noyau Fedora quand Secure Boot est actif sans clé locale. Sa clé est alors à confirmer une fois à l'écran MOK. Le noyau n'est pas verrouillé pour elle : après une mise à jour du noyau, elle peut manquer jusqu'à ce que Pixodrome installe le nouveau module. La notification quotidienne l'annonce, comme les mises à jour des logiciels.

La tranche 2 du [parcours commun](#parcours-commun-aux-interfaces) passe d'abord : [ticket nº 269](https://github.com/Chevek/pixodrome/issues/269).

Quatre réorganisations du code proposées, pas encore décidées ([raisons et preuves](../documentations/recherche-architecture.md)) : toute la décision derrière `decide`, avant cette étape ; un seul endroit qui reconnaît un noyau, au début ; l'image d'Universal Blue à part du pilote, au premier ticket du noyau OGC ; connaître l'ordinateur sans calculer un plan, avec les notifications.

**Le noyau** (raisons : [ADR 0009](adr/0009-noyaux-reconnus-ogc-oui-cachyos-eac-non.md))

- Proposé dès la v1, comme noyau par défaut et noyau de l'entrée EAC. Le noyau Fedora reste installé, en secours.
- Jamais coché au départ. Recommandé, avec sa raison, si un matériel qu'il est seul à gérer est détecté : liste dans `documentations/recherche-configuration-par-noyau.md`.
- Groupe de choix exclusifs avec les noyaux CachyOS.
- Proposer les noyaux d'après l'usage : jeux EAC v2, Fedora ou OGC ; sinon, Fedora, OGC ou CachyOS. Avec Secure Boot actif, CachyOS demande la clé locale, qui empêche les jeux protégés (décision du 28/12/2026).
- Avec une carte NVIDIA : seulement avec le pilote signé par Universal Blue, jamais celui de Terra. Le noyau Fedora avec ce pilote reste le choix d'office. L'utilisateur choisit un noyau, qui reçoit le pilote : les modules d'Universal Blue pour Fedora et pour OGC ont les mêmes nom et version de paquet, donc un seul peut être installé (images `main-45` et `ogc-45` lues le 27/12/2026).
- Avec une carte limitée au pilote 580, seule la version LTS du noyau OGC est proposée.

**Les réglages du système par noyau**

- Chaque noyau vient avec les siens : ceux de CachyOS, ceux de Bazzite pour OGC, ceux de Fedora. Ils suivent le noyau démarré, et ceux de Fedora reviennent quand ces noyaux sont retirés. Aujourd'hui, `cachyos-settings` s'applique quel que soit le noyau démarré, et rien ne le défait.
- Les décisions du 27/12/2026, avec le contenu exact des deux profils : [réglages selon le noyau](../documentations/recherche-configuration-par-noyau.md#ce-qui-est-décidé-mainteneur-27122026). Elles comprennent les outils pour consoles portables, volants et adaptateur Xbox dans la v1, dont les modules viennent déjà signés des images d'Universal Blue : un module compilé ici empêcherait EAC.

**Les mises à jour hors dépôts** (raisons : [ADR 0010](adr/0010-mises-a-jour-hors-depots-par-pixodrome.md))

- Vérification quotidienne et notification, pour les noyaux et pilotes que le bureau ne voit pas. Condition de la première version publique.
- Prévenir quand Universal Blue a plus de 7 jours de retard sur le noyau de Fedora.

**Montée de version de Fedora** (preuves : [`recherche-montee-de-version.md`](../documentations/recherche-montee-de-version.md) ; lot 2 à spécifier). Décisions du mainteneur, 30/12/2026 :

- Le bureau ou DNF fait la montée, jamais Pixodrome. Pixodrome vérifie avant si l'ordinateur et les dépôts sont prêts, et remet en état après. Il ne bloque pas les outils du bureau.
- La notification quotidienne s'étend à la montée et à la fin de vie, chez tous les utilisateurs, et plus seulement avec un noyau verrouillé.
- Une nouvelle version est acceptée quand nos essais y ont réussi et que les dépôts sont prêts. Les essais commencent à sa bêta : le 16/03/2027 pour Fedora 46, d'après le calendrier.
- Noyau resté sur l'ancienne version, avec « Protected Games » : la notification le dit aussi, en plus du plan.
- Avant la montée : dès qu'une nouvelle version est sortie, Pixodrome le dit à l'ouverture, avec ce qui est prêt ou non (dépôts, paquets installés, pilote). S'il manque quelque chose, il conseille d'attendre et de n'accepter aucun retrait de paquet. Sans réseau, il dit qu'il ne sait pas.
- Seule la version suivante est vérifiée. Le saut de deux versions n'est ni essayé ni bloqué : Pixodrome conseille de passer par la version intermédiaire.
- Notifications : une seule pour une nouvelle version, quand tout est prêt ; à 30 jours de la fin de vie, puis chaque semaine ; chaque semaine tant que le noyau reste celui de l'ancienne version.
- Fin de vie : avertissement dans le plan dès 30 jours avant la date écrite sur l'ordinateur, puis plus aucune action à partir du 31ᵉ jour après elle, réparation du pilote et mise à jour préalable comprises.
- `akmods` et `kernel-devel-matched`, qui faisaient refuser la montée, partent quand « Protected Games » remplace « Performance ».
- **Lot 1** : fait, [ticket nº 170](https://github.com/Chevek/pixodrome/issues/170). **Lot 2, avec cette étape 6** : vérification avant la montée et notifications, à finir avant la sortie de Fedora 46, visée le 20/04/2027.

## 7. Interfaces

La TUI vient d'abord : la plus simple à tester, elle éprouve le moteur avant les deux autres. Le parcours commun, tel que `pixodrome-cli` le suit déjà, est dans `documentations/interface-parcours.md` ; les règles de chaque interface, dans `interface-tui.md`, `interface-gnome.md` et `interface-kde.md`.

À trancher avant la TUI, avec la façon de traduire : [des phrases pour les quatre interfaces](../documentations/recherche-architecture.md#6-des-phrases-pour-les-quatre-interfaces).

- Les modifications automatiques se refusent dans un volet au nom explicite, jamais « Avancé ». Les indispensables ne se refusent pas.
- Chaque modification automatique affiche sa raison, par exemple « Carte AMD détectée ».
- Code MOK : le tirage, l'affichage et la confirmation existent. Restent le dessin des touches à presser et le champ d'essai ([ticket nº 20](https://github.com/Chevek/pixodrome/issues/20)).
- L'envoi du journal sur 0x0.st est une fonction de l'application, décochée au départ. Prévenir avant l'envoi : le journal contient le nom d'utilisateur et le détail du matériel.

**Ouverture automatique après un redémarrage** (la « relance » du glossaire ; preuves : `documentations/recherche-relance-apres-redemarrage.md`)

- Fichier de démarrage dans `~/.config/autostart`, à usage unique, annoncé avant le redémarrage par une case, cochée au départ.
- Elle refait l'analyse, retrouve les choix et propose « Continuer ». Rien ne s'applique sans clic ni mot de passe : `resume.json` est modifiable par l'utilisateur, donc non fiable, et aucune règle polkit ne doit supprimer le mot de passe.
- Démarrage sur l'entrée EAC : une notification, pas de fenêtre, et les fichiers sont gardés pour le démarrage suivant. La ligne de rappel du terminal ne reste alors qu'en console et en SSH.

## 8. Logiciels, traductions, distribution

**Première liste de logiciels**

- Steam, OpenRGB, Fastfetch, le lanceur d'Epic Games et OBS Studio viennent dès l'étape 5. Les suivants sont choisis à ce moment-là, et la sélection reste courte.
- Epic Games Store : le lanceur officiel, une AppImage en préversion pour Fedora 43 et plus, en étape guidée (décision du mainteneur, 27/12/2026). Pixodrome ouvre la page officielle, l'utilisateur télécharge et accepte les conditions lui-même, puis Pixodrome peut ajouter l'icône au menu. Epic ne publie aucune somme de contrôle.
  - Conditions d'utilisation pour l'UE, version du 10/09/2026, lues le 27/12/2026 : aucune clause n'interdit nommément ce téléchargement. La licence est personnelle, limitée et sans droit de redistribution : l'AppImage n'entre donc jamais dans notre paquet ni sur nos serveurs. L'utilisateur accepte lui-même les conditions, avec un parent s'il est mineur.
  - Elles couvrent « les lanceurs », mais renvoient l'Epic Games Store à son propre contrat, illisible sans connexion et non lu. L'étape guidée n'en dépend pas.

**Traductions**

- Rien n'existe encore : ni gettext, ni fichier `.po`. Les textes sont en anglais dans `crates/cli/src/` et dans `modifications.toml` (`title`, `windows`, `summary`, `notice`).
- 11 langues sont visées dès la v1, avec gettext et l'anglais pour source : en, zh_CN, ru, es, pt_BR, de, fr, ja, pl, ko, tr. Une relecture par des locuteurs natifs est souhaitée.

**Distribution**

- RPM dans un COPR au nom du mainteneur, ce qui demande un compte Fedora ([ADR 0003](adr/0003-rpm-copr-plutot-que-flatpak.md)). Le RPM se construit déjà : `packaging/build-rpm.sh`.
- L'API libadwaita 1.9 reste la base jusqu'à l'abandon de Fedora 44. Une version de Fedora est abandonnée à sa fin de vie officielle ([carte du code](architecture.md)).

## Fin de l'ancien script

- `fedora-CCG.sh` reste jusqu'à ce que l'application fasse aussi bien et sache reprendre une machine qu'il a préparée, puis il est retiré : l'historique git le conserve.
- Garder la licence AGPL-3.0, l'historique et le crédit de Cardiac.

## Après la v1

- `linux-cachyos-eac`, aux conditions de l'ADR 0009.
- Annuler une modification : défaire un pilote ou un remplacement de paquets est risqué.
