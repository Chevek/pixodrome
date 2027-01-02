# Pixodrome

Vocabulaire de l'application qui prépare Fedora pour le jeu, le multimédia et la création de contenu.

À lire avant d'écrire un titre de ticket, un message, un nom de test ou un document. « En anglais » donne le mot du code et des messages, car tous deux sont en anglais ; « Avoid », les synonymes à ne pas employer. Ce fichier dit ce que sont les choses, pas comment elles marchent : voir la [carte du code](docs/architecture.md).

## Language

### Le catalogue

**Modification**:
Un changement cohérent apporté au système, que l'utilisateur peut comprendre comme un tout.
_En anglais_: modification, « change » dans les messages
_Avoid_: tweak, tâche, script

**Catalogue**:
L'ensemble des modifications que l'application sait appliquer, et des **restes** qu'elle reconnaît.
_En anglais_: catalogue
_Avoid_: liste de commandes, base

**Modification automatique**:
Modification retenue d'office, parce qu'elle sert à tous ou découle d'une **détection**. L'utilisateur peut la refuser.
_En anglais_: automatic (`auto`)
_Avoid_: obligatoire, par défaut

**Modification indispensable**:
Modification retenue d'office dont les autres dépendent, et qui ne peut pas être refusée.
_En anglais_: essential
_Avoid_: prérequis, système

**Modification optionnelle**:
Modification qui dépend des usages et que l'utilisateur choisit, qu'elle soit cochée ou non au départ.
_En anglais_: optional
_Avoid_: extra, bonus

**Sur demande**:
Se dit d'une modification qui ne vient jamais seule : une autre modification retenue la requiert, comme une clé dont un pilote a besoin. Si tout ce qui la requiert est sauté faute de **fichier à télécharger**, ou d'accord à sa licence, elle l'est aussi.
_En anglais_: on demand (`on_demand`)
_Avoid_: automatique, cachée

**Logiciel**:
Modification optionnelle qui installe une application choisie par l'utilisateur, comme un magasin de jeux ou un outil de création. Elle dépend des usages, donc n'est jamais cochée au départ. Un outil méconnu dont le projet a besoin, comme ProtonPlus ou Flatseal, n'en est pas un : il vient d'office ou coché. Une seule exception : un logiciel qui en complète un autre, comme la caméra virtuelle d'OBS Studio, ou qui l'accompagne sans en avoir besoin, comme le **convertisseur**, est coché avec lui (`selected_with`, `accompanies`). Le plan la montre dans un groupe à part. Pixodrome l'installe et la désinstalle. Il la met à jour si rien d'autre ne le fait, seulement quand l'utilisateur l'ajoute au plan.
_En anglais_: software (`category = "software"`)
_Avoid_: application, app, programme, paquet

**Désinstallation**:
Retrait d'un **logiciel**, demandé par l'utilisateur en dehors du plan, avec tout ce que Pixodrome avait ajouté pour lui seul. Elle ne touche jamais aux données de l'utilisateur. Ce qui est venu avec lui sans être pour lui seul, comme des bibliothèques, reste. Aucune autre modification ne se désinstalle. Dans le code : `uninstall`, `Step::Uninstall`.
_En anglais_: uninstall
_Avoid_: retrait, suppression, annulation

**Groupe de choix exclusifs**:
Modifications dont une seule peut être retenue, comme les pilotes NVIDIA. Le champ `choice` du catalogue nomme le groupe.
_En anglais_: choice, group of exclusive choices
_Avoid_: alternative, variante

**Étape guidée**:
Partie d'une modification que seul l'utilisateur peut accomplir. Elle a deux formes : confirmer une clé à l'**écran MOK**, au démarrage suivant, ou donner un **fichier à télécharger**, juste avant « Appliquer ».
_En anglais_: guided step (`guided = "mok-screen"` ou `"downloaded-file"`)
_Avoid_: étape manuelle

**Fichier à télécharger**:
Fichier que seul l'utilisateur peut prendre sur la page officielle d'un logiciel, comme l'AppImage d'un lanceur de jeux. Pixodrome le vérifie sans le lancer, mais rien ne prouve son origine. Il ne va jamais à l'**assistant root**. Sans lui, la modification est sautée, avec ce qui ne vient que pour elle.
_En anglais_: downloaded file
_Avoid_: installeur, pièce jointe

**Préparation d'un fichier**:
Ce que Pixodrome sort d'un **fichier à télécharger** avant « Appliquer », pour y lire la licence. Elle peut prendre des gigaoctets et plusieurs minutes, dans un dossier de l'utilisateur supprimé après l'installation, un refus ou une interruption.
_En anglais_: preparation of a file (`prepare_file`, `$PREPARED_FOLDER`)
_Avoid_: extraction, décompression

**Convertisseur**:
Programme séparé, « Pixodrome Converter », qui vient et repart avec DaVinci Resolve. Il convertit une vidéo **avant le montage**, vers un format que la version gratuite de Resolve lit, ou **après le montage**, vers un format à partager. L'original n'est jamais modifié.
_En anglais_: converter (`pixodrome-converter`)
_Avoid_: encodeur, transcodeur

**Usage d'une vidéo**:
Ce que l'utilisateur veut faire d'une vidéo après le montage, comme la mettre sur YouTube ou la lire sur une télé. Le **convertisseur** en déduit le format et la taille. Plusieurs à la fois donnent un fichier chacun, ou un seul pour ceux qui ont besoin du même.
_En anglais_: use
_Avoid_: destination, préréglage, profil

**Équivalent Windows**:
Nom connu d'un utilisateur de Windows pour ce que fait une modification.
_En anglais_: `windows`, « On Windows » à l'écran
_Avoid_: traduction

**Vérification**:
Commande du catalogue qui établit l'**état** d'une modification sans rien changer au système et sans root.
_En anglais_: check
_Avoid_: test, contrôle, scan

**Reste**:
Élément déjà présent sur la machine, que le catalogue n'installerait pas sous cette forme, comme un paquet d'une autre source. Pixodrome le remplace, le retire ou le laisse en place, et le dit toujours. Son origine n'est pas affirmée : il vient de l'ancien script, de l'utilisateur ou d'ailleurs.
_En anglais_: leftover
_Avoid_: résidu, vestige, paquet obsolète

**Retrait prévu**:
Paquet qu'une modification, ou un reste, déclare pouvoir retirer ou remplacer par un paquet d'un autre nom.
_En anglais_: declared removal (`removes`)
_Avoid_: suppression autorisée, exception

### Le plan

**Plan**:
Ce que Pixodrome propose pour cette machine et ces choix : modifications **retenues** et **écartées**, restes, avertissements, chacun avec sa raison. L'établir ne change rien au système.
_En anglais_: plan
_Avoid_: liste, configuration

**Détection**:
Constat sur la machine qui rend une modification pertinente : carte graphique, Btrfs, Secure Boot. Sa réponse est oui, non ou **indéterminée**.
_En anglais_: detection
_Avoid_: scan, condition

**Retenue**:
Se dit d'une modification présente dans le plan, avec la raison de sa présence. Une modification déjà faite peut être retenue : ses commandes ne sont pas à exécuter.
_En anglais_: retained
_Avoid_: sélectionnée, activée

**Écartée**:
Se dit d'une modification absente du plan, avec toutes les raisons de son absence. Écarter une modification **appliquée** ne l'annule pas.
_En anglais_: excluded
_Avoid_: exclue, ignorée, désactivée

**Présélectionnée**:
Se dit d'une modification optionnelle retenue sans que l'utilisateur l'ait demandée : cochée au départ, ou première possible de son **groupe de choix exclusifs**. Elle s'efface devant un choix explicite incompatible.
_En anglais_: preselected, « selected at first » à l'écran
_Avoid_: par défaut, recommandée

### L'état d'une modification

**État**:
Situation d'une modification sur la machine : à faire, déjà faite, mise à jour disponible ou indéterminée. Un échec n'est pas un état, mais un résultat noté dans le **bilan**.
_En anglais_: state
_Avoid_: statut, résultat

**À faire**:
État d'une modification dont la vérification a répondu non, ou qui n'en a pas. Elle peut être là, mais incomplète, comme un pilote sans son module : ses commandes la réparent, et rien ne la remplace sans demande.
_En anglais_: to do
_Avoid_: absente, manquante

**Déjà faite**:
État d'une modification dont la vérification a réussi : elle reste visible, mais ses commandes ne sont pas à exécuter.
_En anglais_: already done (`done`)
_Avoid_: installée

**Mise à jour disponible**:
État d'une modification appliquée, dont une version plus récente existe. Seule une vérification qui le déclare dans le catalogue peut l'annoncer.
_En anglais_: update available
_Avoid_: obsolète, périmée

**Indéterminée**:
État d'une modification dont la vérification n'a pas pu répondre : root nécessaire, outil absent, réseau absent, durée dépassée. Ce n'est ni « à faire » ni « déjà faite ». Se dit aussi d'une détection sans réponse.
_En anglais_: undetermined
_Avoid_: inconnue, erreur

**Appliquée**:
Se dit d'une modification présente sur la machine, même dans une version ancienne : déjà faite, mise à jour disponible, ou indéterminée parce que seule la recherche d'une mise à jour n'a pas abouti.
_En anglais_: applied
_Avoid_: installée, active

### L'application

**Application**:
Exécution, en une fois, des modifications retenues qui sont à faire. Le programme, lui, s'appelle Pixodrome.
_En anglais_: application
_Avoid_: installation, exécution du script

**Assistant root**:
Programme lancé par `pkexec`, le seul à changer le système. Il ne reçoit que des identifiants, refait l'analyse et refuse une liste qui ne convient pas à la machine.
_En anglais_: root helper, « administrator program » à l'écran
_Avoid_: service, démon, backend

**Contrôle des transactions**:
Examen de chaque transaction DNF avant qu'elle commence : tout retrait qui n'est pas un **retrait prévu** la bloque, sauf un ancien noyau, et les en-têtes d'un noyau absent. Pour la mise à jour préalable, l'utilisateur les accepte lui-même.
_En anglais_: control of the transactions
_Avoid_: vérification, confirmation

**Bilan**:
Ce que l'application a fait de chaque modification : appliquée, déjà faite, **en attente du redémarrage**, en échec, sautée, non commencée, ou non confirmée si la vérification n'a pas pu répondre. Une extension GNOME peut aussi être appliquée sans effet, ou rester à activer dans la session.
_En anglais_: report
_Avoid_: rapport, résultat

**Journal**:
Texte complet d'une application, écrit au fil de l'eau et lisible par root seulement : commandes, sorties, durées, bilan. L'utilisateur en garde une copie, sans les commandes de root. Aucun secret n'y entre.
_En anglais_: log
_Avoid_: log, historique, trace

### Versions de Fedora

**Montée de version**:
Passage de l'ordinateur à une version suivante de Fedora, comme de 44 à 45. Le bureau ou DNF la fait, jamais Pixodrome.
_En anglais_: release upgrade
_Avoid_: montée en niveau, mise à niveau, mise à jour

**Version maintenue**:
Version de Fedora que le projet Fedora corrige encore, jusqu'à sa **fin de vie**. Elle n'est pas toujours une **version acceptée**.
_En anglais_: maintained release
_Avoid_: version supportée, version prise en charge

**Fin de vie**:
Date à partir de laquelle Fedora ne corrige plus une version. Elle suit la sortie d'une version ultérieure, donc elle peut bouger.
_En anglais_: end of life
_Avoid_: expiration, fin de support

**Version acceptée**:
Version de Fedora sur laquelle Pixodrome accepte d'agir, parce que ses essais y ont réussi.
_En anglais_: supported release (`supported`)
_Avoid_: version maintenue, version compatible

### Mises à jour et redémarrage

**Mise à jour préalable**:
Mise à jour des paquets du système et des Flatpak, exigée avant l'application, sauf pour la **réparation du pilote**, si l'application finit ce dont le démarrage a besoin et qu'une précédente a laissé inachevé, ou si elle seule peut redonner un **code MOK** perdu ou incertain. Elle ne comprend ni les firmwares ni la **montée de version**.
_En anglais_: preliminary update, « system updates » à l'écran
_Avoid_: mise à niveau, mise à jour disponible

**Mise à jour programmée**:
Mise à jour que le prochain redémarrage installera, préparée par Pixodrome ou par un autre outil. Elle passe avant toute application.
_En anglais_: scheduled update
_Avoid_: mise à jour en attente, armée

**Paquet en attente**:
Paquet que la mise à jour préalable laisse de côté, parce que le **pilote de Terra** ne se compile pas : un nouveau noyau, ou le nouveau pilote. Il n'est pas verrouillé : la mise à jour préalable suivante réessaie. Il n'empêche pas l'application.
_En anglais_: held back
_Avoid_: paquet retenu, bloqué, verrouillé

**En attente du redémarrage**:
Se dit d'une modification dont la demande est enregistrée, mais que seul le redémarrage applique, comme une clé à confirmer à l'**écran MOK**. Une modification appliquée dont l'effet vient au redémarrage n'en est pas une.
_En anglais_: awaiting restart, « requested, not active yet » à l'écran
_Avoid_: appliquée, en cours

**Redémarrage attendu**:
Se dit de l'ordinateur, tant qu'il n'a pas redémarré depuis une application dont une modification ne prend effet qu'au redémarrage. Pixodrome le rappelle à chaque analyse.
_En anglais_: restart expected
_Avoid_: redémarrage en attente, redémarrage nécessaire

**Choix retenus**:
Modifications ajoutées et refusées que Pixodrome garde avant un redémarrage, pour 30 jours. L'utilisateur peut les abandonner à tout moment.
_En anglais_: saved choices
_Avoid_: session, sauvegarde, plan enregistré

**Rappel**:
Ligne qu'un nouveau terminal affiche après le redémarrage, tant que des choix retenus attendent. Elle n'ouvre rien.
_En anglais_: reminder
_Avoid_: notification, relance

**Reprise**:
Application que l'utilisateur lance lui-même après un redémarrage, avec ses choix retenus. Elle refait l'analyse, dit ce qui a changé, puis pose la question habituelle.
_En anglais_: resume
_Avoid_: relance, continuation

**Relance**:
Ouverture de Pixodrome, une seule fois et sans action de l'utilisateur, après un redémarrage qu'il a demandé. Elle montre où l'on en est ; elle n'applique rien d'elle-même. Prévue avec la **TUI**, pas encore écrite ([feuille de route](docs/feuille-de-route.md)).
_En anglais_: pas encore de terme : aucun code ne l'emploie
_Avoid_: reprise automatique, démarrage automatique

### NVIDIA

**Série**:
Génération de pilote NVIDIA qu'une carte accepte : actuelle, ou 580 pour les cartes plus anciennes (`580xx` dans les noms).
_En anglais_: series
_Avoid_: version, branche, legacy

**Pilote de Terra**:
Pilote NVIDIA du dépôt Terra, dont le **module** est compilé et signé sur la machine. Easy Anti-Cheat v2 le refuse.
_En anglais_: driver of Terra, « Performance » à l'écran
_Avoid_: pilote propriétaire, pilote local

**Pilote signé**:
Pilote NVIDIA d'Universal Blue, dont le module est déjà compilé pour le noyau Fedora et signé par une **clé reconnue**. Il verrouille ce noyau.
_En anglais_: driver signed by Universal Blue, « Protected Games » à l'écran
_Avoid_: pilote officiel, pilote EAC

**Module**:
Ajout que le noyau charge, et qui ne vaut que pour une version du noyau. Seul, le mot désigne celui du pilote NVIDIA : sans lui, l'affichage passe par nouveau, le pilote libre. La caméra virtuelle d'OBS Studio a aussi le sien, `v4l2loopback` : le nommer « module de la caméra ».
_En anglais_: module, « an addition to the Linux kernel » à l'écran
_Avoid_: pilote

**Module inachevé**:
**Module** du **pilote de Terra** qu'`akmods` seul, sans Pixodrome, a laissé coupé, ou n'a pas pu compiler faute de place. Le noyau concerné attend, et un plus ancien démarre. Pixodrome le compile de nouveau, sur le disque s'il le faut. Pas un **noyau gardé** : là, le pilote ne se compile pas.
_En anglais_: unfinished driver

**Pilote à compléter**:
Pilote NVIDIA de Pixodrome, en place, dont les commandes ont encore quelque chose à faire : une partie manque, ou une mise à jour existe. Il peut très bien marcher. Pas un **module inachevé**, ni un pilote sans son **module**, qui demande une **réparation du pilote**.
_En anglais_: driver to complete
_Avoid_: pilote inachevé, pilote cassé, pilote à réparer

**Module compilé d'avance**:
Module du pilote de Terra, compilé avant que la mise à jour préalable ou un changement de pilote soit installé, pour que le premier démarrage l'ait déjà.
_En anglais_: module built before the updates
_Avoid_: précompilé, préconstruit

**Réparation du pilote**:
Seule application permise quand le noyau en cours n'a pas le module du pilote installé. Elle passe avant la mise à jour préalable.
_En anglais_: repair of the NVIDIA driver
_Avoid_: mode de secours, récupération

### Démarrage, clés et anti-triche

**Noyau de secours**:
Noyau Fedora gardé pour démarrer si le noyau habituel ne convient plus. Avec une carte NVIDIA, il n'a pas toujours le module du pilote.
_En anglais_: pas de terme dans le code, qui dit « kernel of Fedora »
_Avoid_: noyau de récupération, entrée « rescue »

**Noyau gardé**:
Noyau Fedora plus ancien que le dernier, qui reste celui par défaut parce que le **pilote de Terra** ne se compile pas pour le dernier. Il était déjà installé, ou vient de l'archive de Fedora. Il ne reçoit plus de correctifs, et laisse sa place dès qu'un noyau plus récent a son **module**.
_En anglais_: kept kernel
_Avoid_: noyau verrouillé, noyau épinglé, noyau de secours

**Noyau refusé**:
Noyau installé qui ne convient pas avec Secure Boot actif. Soit aucune clé acceptée ne le signe, et il ne démarre pas ; soit il est signé et démarre, mais refuse le pilote de la carte NVIDIA.
_En anglais_: refused kernel
_Avoid_: noyau bloqué, noyau non signé, noyau incompatible

**Setup Mode**:
État du firmware qui accepte de nouvelles clés Secure Boot, une fois la clé PK effacée. Secure Boot est alors inactif, mais à réactiver : le plan le compte comme actif, et ne conseille de restaurer les **clés d'usine** qu'une fois l'ordinateur **prêt**. Pixodrome n'y conduit jamais. Le menu « Custom Mode » n'est pas cet état.
_En anglais_: Setup Mode
_Avoid_: mode configuration, mode installation, Custom Mode

**Clé personnelle**:
Clé Secure Boot propre à la machine, enregistrée dans la base « db » du firmware par une version d'avant le 29/12/2026, ou par l'utilisateur lui-même, sans Pixodrome. Pixodrome ne la crée plus et ne signe plus avec elle. Là où elle est déjà, ce qu'elle a signé démarre encore, et le plan la montre comme un **reste**.
_En anglais_: personal key
_Avoid_: MOK, clé akmods

**Clé locale**:
Unique clé propre à l'ordinateur, qui signe ce qui y est fabriqué : celle d'`akmods`, enrôlée comme **clé MOK**. Elle remplace la **clé personnelle**. Son certificat est public, sa clé secrète reste à root.
_En anglais_: local key
_Avoid_: clé personnelle, clé d'akmods seule, clé MOK seule

**Clés d'usine**:
Clés Secure Boot que le fabricant a mises dans le firmware. Les restaurer met fin au Setup Mode, et efface la clé personnelle s'il y en a une.
_En anglais_: factory keys
_Avoid_: clés par défaut, clés Microsoft

**Prêt** (pour Secure Boot):
Se dit de l'ordinateur quand rien de ce qui démarrerait ne serait refusé par Secure Boot, et que rien n'est inconnu ni en attente d'un redémarrage.
_En anglais_: ready
_Avoid_: compatible, préparé

**Clé reconnue**:
Clé de signature acceptée par Epic pour Easy Anti-Cheat v2, comme celles de Fedora et d'Universal Blue. Une clé personnelle n'en est jamais une.
_En anglais_: recognised key
_Avoid_: clé officielle, clé de confiance

**Clé MOK**:
Clé ajoutée par l'utilisateur à la liste de `shim`, le programme de démarrage de Fedora, sans toucher au firmware. **Inconnue**, elle n'est pas une clé reconnue, et Easy Anti-Cheat v2 la refuse même inutilisée ; c'est souvent la **clé locale**.
_En anglais_: MOK key
_Avoid_: clé personnelle, clé du firmware

**Écran MOK**:
Écran bleu en anglais, au redémarrage, où l'utilisateur confirme l'enrôlement ou la suppression d'une clé MOK.
_En anglais_: MOK screen, « blue screen » à l'écran
_Avoid_: écran bleu seul, menu du firmware

**Code MOK**:
Six lettres tirées par Pixodrome pour une application, à retaper à l'écran MOK pour confirmer ses demandes de clés. Il est secret, et remplacé à chaque application.
_En anglais_: MOK code
_Avoid_: mot de passe, PIN

**Entrée EAC**:
Entrée de démarrage séparée, avec le noyau Fedora, à choisir pour jouer aux jeux protégés par Easy Anti-Cheat v2.
_En anglais_: EAC entry
_Avoid_: mode jeu, noyau EAC

**Contrôle EAC**:
Constat, sans rien changer, de ce que le démarrage en cours réunit ou non parmi les conditions connues d'Easy Anti-Cheat v2. Il ne promet jamais qu'un jeu fonctionnera.
_En anglais_: EAC check
_Avoid_: vérification, test de compatibilité

### Les interfaces

**Bureau testé**:
Bureau où Pixodrome est essayé : GNOME ou KDE Plasma. Un autre bureau n'est pas refusé : Pixodrome y propose ce qui ne dépend d'aucun bureau, et prévient.
_En anglais_: tested desktop
_Avoid_: bureau pris en charge, bureau supporté, bureau accepté

**Session à distance**:
Session ouverte depuis un autre ordinateur, par SSH par exemple. L'utilisateur n'y voit ni l'**écran MOK** ni les réglages du firmware. Une console ou un bureau ouverts sur place n'en sont pas une.
_En anglais_: remote session
_Avoid_: session SSH seule, connexion externe

**Parcours**:
Tout ce qu'une interface montre et demande, de l'ouverture de Pixodrome au retour après le redémarrage. Il est le même pour toutes, mais son ordre n'est imposé qu'à partir de « Appliquer ».
_En anglais_: flow
_Avoid_: assistant, workflow, scénario

**Préalables**:
Partie du **parcours** qui va de « Appliquer » à la première commande : tout ce qui doit être réglé avant que l'**application** commence. La **mise à jour préalable** en est un, comme la question sur un **fichier à télécharger**, ou l'accord de l'utilisateur sur la liste finale.
_En anglais_: preliminaries
_Avoid_: prérequis, préparation, vérifications

**Autorisation d'appliquer**:
Ce que donnent les **préalables** une fois tout réglé et la liste finale acceptée, et que demande le lancement d'une **application**. Elle ne vaut que pour cette liste, et une seule fois. Sans rapport avec le mot de passe d'un administrateur.
_En anglais_: authorisation to apply
_Avoid_: permission, jeton, confirmation

**Fin**:
Partie du **parcours** qui suit une application, ou un plan sans rien à appliquer : ce qui reste, puis le redémarrage à proposer. Sans rapport avec la **fin de vie** de Fedora.
_En anglais_: end
_Avoid_: conclusion, résumé, étapes suivantes

**TUI**:
Interface de Pixodrome en plein écran dans un terminal, avec les mêmes possibilités que celles de GNOME et de KDE. Prévue, pas encore écrite. La commande `pixodrome-cli`, qui répond sans écran interactif, n'en est pas une.
_En anglais_: TUI
_Avoid_: ligne de commande, CLI, mode texte
