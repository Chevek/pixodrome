# Feuille de route

Décisions validées pour les étapes qui n'ont pas encore de spec. Quand une étape est spécifiée dans un ticket GitHub, retirer d'ici ce que la spec reprend, pour garder une seule source.

Terminé : moteur en lecture seule ([ticket nº 1](https://github.com/Chevek/pixodrome/issues/1)), reprise de l'ancien script ([ticket nº 11](https://github.com/Chevek/pixodrome/issues/11)). En cours : application des modifications ([ticket nº 23](https://github.com/Chevek/pixodrome/issues/23)).

Ordre des étapes suivantes (décisions du mainteneur, 27/12/2026) :

1. Corrections EAC v2
2. Essai EAC v2 sur la machine AMD
3. Mise à jour préalable et relance
4. Moteur ouvert aux autres bureaux, à la console et à SSH
5. Infrastructure des logiciels
6. Noyau OGC, et mises à jour hors dépôts
7. Interfaces : TUI, puis GNOME, puis KDE
8. Première liste de logiciels, traductions, distribution

La v1 demande GNOME et KDE. Elle peut sortir sans la TUI si celle-ci prend du retard.

## 1. Corrections EAC v2

Spécifié dans le [ticket nº 74](https://github.com/Chevek/pixodrome/issues/74).

## 2. Essai EAC v2 sur la machine AMD

- Étapes dans `documentations/essai-eac-pas-a-pas.md`, après un passage en machine virtuelle. Avec `pixodrome-cli`, sans attendre les interfaces.
- Décider ensuite de `module.sig_enforce=1` : le retirer de l'entrée EAC si le jeu fonctionne sans lui.
- Le mainteneur lance lui-même ce qui modifie le système, après une sauvegarde, phrase de passe du disque vérifiée s'il est chiffré.
- Vérifier d'abord qu'aucune carte n'a un firmware signé par « Microsoft Option ROM UEFI CA 2023 » : EAC a refusé un PC pour cela.

## 3. Mise à jour préalable et relance

Preuves : `documentations/recherche-mises-a-jour.md` et `documentations/recherche-relance-apres-redemarrage.md`.

**Mise à jour préalable**

- Paquets DNF hors ligne, au redémarrage ; Flatpak en ligne. Ni firmwares ni nouvelle version de Fedora : les firmwares en attente sont signalés, avec renvoi vers l'outil du bureau.
- L'analyse et les choix restent accessibles. « Appliquer » est bloqué tant que des mises à jour DNF attendent, ou si la vérification ou la mise à jour échoue. Pixodrome explique et propose de réessayer, sans « continuer quand même ».
- L'exigence se lève quand DNF n'a plus rien à préparer, pas quand `check-upgrade` rend 0 : un paquet qui dépend d'un noyau verrouillé y reste annoncé sans fin.
- Avertir sans bloquer : échec d'un Flatpak, dépôt tiers en panne (le nommer). Un dépôt de Fedora en panne bloque.
- Si Discover a déjà programmé sa mise à jour, proposer de redémarrer pour elle, puis vérifier ce qui reste.
- Retraits montrés et confirmés (ADR 0007).

**Relance**

- Fichier de démarrage dans `~/.config/autostart`, à usage unique, avec les choix dans `~/.local/state/pixodrome/` : ni commande ni code MOK.
- Annoncée avant le redémarrage par une case, cochée au départ. Oubliée après 30 jours.
- Elle refait l'analyse, retrouve les choix et propose « Continuer ». Rien ne s'applique sans clic ni mot de passe.
- Démarrage sur l'entrée EAC : une notification, pas de fenêtre. Console et SSH : une ligne de rappel à la connexion.
- GNOME et KDE redémarrent par leur propre demande, qui laisse enregistrer les documents ; `systemctl reboot` reste pour la console.

## 4. Moteur ouvert aux autres bureaux, à la console et à SSH

- L'analyse et l'assistant root acceptent une session sans GNOME ni KDE, sans les modifications propres à un bureau. L'assistant refait ce constat lui-même (ADR 0002).

## 5. Infrastructure des logiciels

- Un logiciel est une modification optionnelle de `modifications.toml`, jamais cochée au départ, avec ses catégories (magasins de jeux, création…) et sa page « Logiciels » dans chaque interface. Steam et ProtonPlus y passent.
- Installer seulement : ni mise à jour ni désinstallation. Une sélection courte, pas un magasin.
- Deux formes nouvelles : l'étape guidée (Pixodrome ouvre la page officielle, l'utilisateur indique le fichier téléchargé) et l'AppImage installée sans root dans le dossier personnel, avec son raccourci.

## 6. Noyau OGC, et mises à jour hors dépôts

- Noyau OGC proposé dès la v1 (ADR 0009) : noyau par défaut et noyau de l'entrée EAC. Le noyau Fedora reste installé, en secours.
- Jamais coché au départ. Recommandé, avec sa raison, si un matériel qu'il est seul à gérer est détecté : liste dans `documentations/recherche-configuration-par-noyau.md`.
- Groupe de choix exclusifs avec les noyaux CachyOS. Avec une carte limitée au pilote 580, seule sa version LTS est proposée.
- **Réglages du système par noyau.** Chaque noyau vient avec les siens : ceux de CachyOS pour CachyOS, ceux de Bazzite pour OGC, ceux de Fedora pour le noyau Fedora. Ils suivent le noyau démarré, et ceux de Fedora reviennent quand ces noyaux sont retirés. Aujourd'hui, `cachyos-settings` s'applique quel que soit le noyau démarré, et rien ne le défait. Preuves, liste complète des réglages et décisions : `documentations/recherche-configuration-par-noyau.md`.
  - Bazzite fait autorité pour le jeu. *Lockdown* n'est pas ajouté au quotidien avec OGC. En mode « Performances », `tuned` garde la main sur la mémoire, et Pixodrome le signale.
  - Un profil de Pixodrome remplace le paquet `cachyos-settings`, un autre reprend les valeurs de Bazzite pour OGC. Le contenu des deux est fixé.
- Outils pour consoles portables, volants et adaptateur Xbox : dans la v1. Les modules viennent déjà signés des images d'Universal Blue, car un module compilé ici empêcherait EAC.
- Catalogue : retirer `setsebool` des trois noyaux CachyOS, déjà actif dans Fedora ; ajouter `ntsync-autoload` pour tous les noyaux.
- Vérification quotidienne et notification, pour les noyaux et pilotes que le bureau ne voit pas (ADR 0010). Condition de la première version publique.

## 7. Interfaces

- Les parcours et règles sont dans `documentations/interface-tui.md`, `interface-gnome.md` et `interface-kde.md`. La TUI vient d'abord : la plus simple à tester, elle éprouve le moteur avant les deux autres.
- Les modifications automatiques se refusent dans un volet au nom explicite, jamais « Avancé ». Les indispensables ne se refusent pas.
- Chaque modification automatique affiche sa raison, par exemple « Carte AMD détectée ».
- Le code MOK, tiré par Pixodrome, s'affiche avec les touches à presser, et l'utilisateur confirme l'avoir noté avant de continuer ([ticket nº 20](https://github.com/Chevek/pixodrome/issues/20)).
- L'envoi du journal sur 0x0.st est une fonction de l'application, décochée au départ. Prévenir avant l'envoi : le journal contient le nom d'utilisateur et le détail du matériel.

## 8. Logiciels, traductions, distribution

**Première liste de logiciels**

- Seulement des logiciels entièrement automatisables, choisis à ce moment-là.
- Epic Games Store : le lanceur officiel, une AppImage en préversion pour Fedora 43 et plus, en étape guidée (décision du mainteneur, 27/12/2026). Pixodrome ouvre la page officielle, l'utilisateur télécharge et accepte les conditions lui-même, puis Pixodrome peut ajouter l'icône au menu. Epic ne publie aucune somme de contrôle.
  - Conditions d'utilisation pour l'UE, version du 10/09/2026, lues le 27/12/2026 : aucune clause n'interdit nommément ce téléchargement. La licence est personnelle, limitée et sans droit de redistribution : l'AppImage n'entre donc jamais dans notre paquet ni sur nos serveurs. L'utilisateur accepte lui-même les conditions, avec un parent s'il est mineur.
  - Elles couvrent « les lanceurs », mais renvoient l'Epic Games Store à son propre contrat, illisible sans connexion et non lu. L'étape guidée n'en dépend pas.

**Traductions**

- Les 11 langues sont visées dès la v1. Une relecture par des locuteurs natifs est souhaitée.

**Distribution**

- RPM dans un COPR au nom du mainteneur, ce qui demande un compte Fedora (ADR 0003).
- `modifications.toml` et les scripts installés appartiennent à root.
- L'API libadwaita 1.9 reste la base jusqu'à l'abandon de Fedora 44.

## Fin de l'ancien script

- `fedora-CCG.sh` reste jusqu'à ce que l'application fasse aussi bien et sache reprendre une machine qu'il a préparée, puis il est retiré : l'historique git le conserve.
- Garder la licence AGPL-3.0, l'historique et le crédit de Cardiac.

## Après la v1

- DaVinci Resolve, en étape guidée.
- `linux-cachyos-eac`, aux conditions de l'ADR 0009.
- Annuler une modification : défaire un pilote ou un remplacement de paquets est risqué.
