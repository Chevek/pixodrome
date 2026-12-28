# Pixodrome

Vocabulaire de l'application qui prépare Fedora pour le jeu, le multimédia et la création de contenu.

## Language

**Modification**:
Un changement cohérent apporté au système, que l'utilisateur peut comprendre comme un tout.
_Avoid_: tweak, tâche, script

**Catalogue**:
L'ensemble des modifications que l'application sait appliquer.
_Avoid_: liste de commandes, base

**Modification automatique**:
Modification retenue d'office, parce qu'elle sert à tous ou découle d'une détection. L'utilisateur peut la refuser, sauf si elle est indispensable.
_Avoid_: obligatoire, par défaut

**Modification indispensable**:
Modification automatique dont les autres dépendent et qui ne peut pas être refusée.
_Avoid_: prérequis, système

**Modification optionnelle**:
Modification qui dépend des usages et que l'utilisateur choisit, qu'elle soit cochée ou non au départ.
_Avoid_: extra, bonus

**Logiciel**:
Modification optionnelle qui installe une application choisie par l'utilisateur, comme un magasin de jeux ou un outil de création. Elle n'est jamais cochée au départ. Pixodrome l'installe, sans la mettre à jour ni la désinstaller.
_Avoid_: application, app, programme, paquet

**Groupe de choix exclusifs**:
Modifications dont une seule peut être retenue, comme les pilotes NVIDIA. Le champ `choice` du catalogue nomme le groupe.
_Avoid_: alternative, variante

**Retenue**:
Se dit d'une modification présente dans le plan, avec la raison de sa présence. Une modification déjà faite peut être retenue : ses commandes ne sont pas à exécuter.
_Avoid_: sélectionnée, activée

**Écartée**:
Se dit d'une modification absente du plan, avec toutes les raisons de son absence. Écarter une modification appliquée ne l'annule pas.
_Avoid_: exclue, ignorée, désactivée

**Mise de côté**:
Se dit d'une modification écartée pour une seule raison : elle est la clé personnelle, ou en dépend, et cette clé attend le Setup Mode. Le plan explique l'étape, et la retient de nouveau ensuite.
_Avoid_: reportée, bloquée, en échec

**Setup Mode**:
État du firmware qui accepte de nouvelles clés Secure Boot, nécessaire pour enrôler la clé personnelle. On l'obtient en effaçant la clé PK, souvent dans un menu « Custom Mode », qui n'est pas cet état. Secure Boot est alors inactif ; enrôler la clé personnelle met fin au Setup Mode.
_Avoid_: mode configuration, mode installation, Custom Mode

**Usage** (en Setup Mode):
Ce que l'utilisateur veut faire de l'ordinateur quand le firmware est en Setup Mode sans clé personnelle : jouer aux jeux protégés, ou utiliser CachyOS. Pixodrome le demande, car l'un mène aux clés d'usine et l'autre à la clé personnelle. Sans réponse, le plan ne retient ni l'un ni l'autre. La réponse n'est qu'une liste de modifications à ajouter.
_Avoid_: profil, mode, scénario

**Présélectionnée**:
Se dit d'une modification optionnelle retenue sans que l'utilisateur l'ait demandée : cochée au départ, ou première possible de son groupe de choix exclusifs. Elle s'efface devant un choix explicite incompatible.
_Avoid_: par défaut, recommandée

**Détection**:
Constat sur la machine qui rend une modification pertinente : carte graphique, Btrfs, Secure Boot, bureau.
_Avoid_: scan, condition

**Équivalent Windows**:
Nom connu d'un utilisateur de Windows pour ce que fait une modification.
_Avoid_: traduction

**Clé personnelle**:
Clé Secure Boot propre à la machine, enregistrée dans la base « db » du firmware, qui signe le noyau CachyOS et les modules compilés localement.
_Avoid_: MOK, clé akmods

**Clé reconnue**:
Clé de signature acceptée par Epic pour Easy Anti-Cheat v2, comme celles de Fedora et d'Universal Blue. Une clé personnelle n'en est jamais une.
_Avoid_: clé officielle, clé de confiance

**Noyau refusé**:
Noyau installé que Secure Boot, s'il est actif, ne laisse pas démarrer, parce qu'aucune clé acceptée ne le signe.
_Avoid_: noyau bloqué, noyau non signé, noyau incompatible

**Noyau de secours**:
Noyau Fedora gardé pour démarrer si le noyau habituel ne convient plus. Avec une carte NVIDIA, il n'a pas toujours le module du pilote : l'affichage passe alors par nouveau, et Pixodrome n'applique que la réparation du pilote.
_Avoid_: noyau de récupération, entrée « rescue »

**Entrée EAC**:
Entrée de démarrage séparée, avec le noyau Fedora, à choisir pour jouer aux jeux protégés par Easy Anti-Cheat v2.
_Avoid_: mode jeu, noyau EAC

**Contrôle EAC**:
Constat, sans rien changer, de ce que le démarrage en cours réunit ou non parmi les conditions connues d'Easy Anti-Cheat v2. Il ne promet jamais qu'un jeu fonctionnera.
_Avoid_: vérification, test de compatibilité

**Étape guidée**:
Partie d'une modification que seul l'utilisateur peut accomplir, comme l'enrôlement de la clé Secure Boot.
_Avoid_: étape manuelle

**État**:
Situation d'une modification sur la machine : à faire, déjà faite, mise à jour disponible, indéterminée ou en échec.
_Avoid_: statut, résultat

**À faire**:
État d'une modification dont la vérification a répondu non, ou qui n'en a pas. Elle peut être là, mais incomplète, comme un pilote sans son module : ses commandes la réparent, et rien ne la remplace sans demande.
_Avoid_: absente, manquante

**Déjà faite**:
État d'une modification dont la vérification a réussi : elle reste visible, mais ses commandes ne sont pas à exécuter.
_Avoid_: installée

**Appliquée**:
Se dit d'une modification présente sur la machine, même dans une version ancienne : déjà faite, mise à jour disponible, ou indéterminée parce que seule la recherche d'une mise à jour n'a pas abouti.
_Avoid_: installée, active

**Mise à jour disponible**:
État d'une modification appliquée, dont une version plus récente existe. Seule une vérification qui le déclare dans le catalogue peut l'annoncer.
_Avoid_: obsolète, périmée

**Indéterminée**:
État d'une modification dont la vérification n'a pas pu répondre : root nécessaire, outil absent, durée dépassée, vérification non exécutée. Ce n'est ni « à faire » ni « déjà faite ». Une modification appliquée l'est aussi quand le réseau, ou une autre cause, empêche de savoir si une mise à jour existe. Se dit aussi d'une détection sans réponse.
_Avoid_: inconnue, erreur

**Vérification**:
Commande du catalogue qui établit l'état d'une modification sans rien changer au système et sans root.
_Avoid_: test, contrôle, scan

**Reste**:
Élément déjà présent sur la machine, que le catalogue n'installerait pas sous cette forme, comme un paquet d'une autre source. Pixodrome le remplace, le retire ou le laisse en place, et le dit toujours. Son origine n'est pas affirmée : il vient de l'ancien script, de l'utilisateur ou d'ailleurs.
_Avoid_: résidu, vestige, paquet obsolète

**Mise à jour préalable**:
Mise à jour des paquets du système et des Flatpak, exigée avant l'application. Elle ne comprend ni les firmwares ni le passage à une nouvelle version de Fedora.
_Avoid_: mise à niveau, mise à jour disponible

**Paquet en attente**:
Paquet que la mise à jour préalable laisse de côté, parce que le pilote NVIDIA de Terra ne se compile pas : un nouveau noyau, ou le nouveau pilote. Il n'est pas verrouillé : la mise à jour préalable suivante réessaie. Il n'empêche pas l'application.
_Avoid_: paquet retenu, bloqué, verrouillé

**Application**:
Exécution, en une fois, des modifications retenues qui sont à faire. Le programme, lui, s'appelle Pixodrome.
_Avoid_: installation, exécution du script

**Bilan**:
Ce que l'application a fait de chaque modification : appliquée, déjà faite, en attente du redémarrage, en échec, sautée, non commencée, ou non confirmée si la vérification n'a pas pu répondre. Une extension GNOME peut aussi être appliquée sans effet, tant que l'utilisateur a désactivé toutes les extensions, ou rester à activer si la partie qui s'exécute dans la session n'a pas eu lieu.
_Avoid_: rapport, résultat

**En attente du redémarrage**:
Se dit d'une modification dont la demande est enregistrée, mais que seul le redémarrage applique, comme une clé à confirmer à l'écran MOK. Une modification appliquée dont l'effet vient au redémarrage n'en est pas une : elle est « appliquée, active après redémarrage ».
_Avoid_: appliquée, en cours

**Redémarrage attendu**:
Se dit de l'ordinateur, tant qu'il n'a pas redémarré depuis une application dont une modification ne prend effet qu'au redémarrage. Il concerne aussi bien celles qui sont « appliquées, actives après redémarrage » que celles « en attente du redémarrage ». Pixodrome le rappelle à chaque analyse si l'utilisateur l'a refusé.
_Avoid_: redémarrage en attente, redémarrage nécessaire

**Relance**:
Ouverture de Pixodrome, une seule fois et sans action de l'utilisateur, après un redémarrage ou une fermeture de session qu'il a demandés. Elle montre où l'on en est ; elle n'applique rien d'elle-même.
_Avoid_: reprise automatique, démarrage automatique

**Choix retenus**:
Modifications ajoutées et refusées que Pixodrome garde avant un redémarrage, avec l'accord de l'utilisateur et pour 30 jours, s'il reste quelque chose à faire ou à confirmer.
_Avoid_: session, sauvegarde, plan enregistré

**Reprise**:
Application que l'utilisateur lance lui-même après un redémarrage, avec ses choix retenus. Elle refait l'analyse, dit ce qui a changé, puis pose la question habituelle. La relance, elle, ne fait qu'ouvrir Pixodrome.
_Avoid_: relance, continuation

**TUI**:
Interface de Pixodrome en plein écran dans un terminal, avec les mêmes possibilités que celles de GNOME et de KDE. La commande `pixodrome-cli`, qui répond sans écran interactif, n'en est pas une.
_Avoid_: ligne de commande, CLI, mode texte

**Code MOK**:
Six lettres tirées par Pixodrome pour une application, à retaper à l'écran bleu du redémarrage pour confirmer ses demandes de clés. Il est secret, et remplacé à chaque application.
_Avoid_: mot de passe, PIN

**Journal**:
Texte complet d'une application, écrit au fil de l'eau et lisible par root seulement : commandes, sorties, durées, bilan. L'utilisateur en garde une copie, avec les commandes de sa session mais sans celles de root. Aucun secret n'y entre.
_Avoid_: log, historique, trace

**Retrait prévu**:
Paquet qu'une modification, ou un reste, déclare pouvoir retirer ou remplacer par un paquet d'un autre nom (champ `removes`). Tout autre retrait bloque la transaction.
_Avoid_: suppression autorisée, exception
