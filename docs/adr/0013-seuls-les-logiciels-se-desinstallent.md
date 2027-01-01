# Seuls les logiciels se désinstallent, et root ne reçoit jamais un fichier téléchargé

Un logiciel comme l'AppImage d'Epic Games ou DaVinci Resolve s'installe avec des réglages qu'aucun outil de Fedora ne connaît, donc qu'aucun ne sait retirer ni refaire. Pixodrome installe, met à jour si personne d'autre ne le fait, et désinstalle ses **logiciels** (`GLOSSARY.md`) (décisions du mainteneur, 31/12/2026). Le reste du catalogue ne se défait toujours pas : retirer un pilote, un codec ou un noyau peut laisser l'ordinateur sans image.

**La désinstallation est une action à part, jamais une ligne du plan.** Le plan ne fait qu'ajouter, et écarter une modification appliquée ne l'annule pas : si décocher désinstallait, un clic pourrait retirer un logiciel sans que l'utilisateur l'ait compris. L'action a sa confirmation, et n'exige pas la mise à jour préalable. Root ne reçoit que l'identifiant du logiciel ([ADR 0002](0002-assistant-root-par-identifiants.md)).

**Part avec un logiciel tout ce qui a été ajouté pour lui seul**, même lié au noyau, comme le module de la caméra virtuelle d'OBS Studio. Un logiciel qui en accompagne un autre, comme le convertisseur de DaVinci Resolve, part avec lui, par ses propres commandes : Resolve, qui se retire sans root, demande alors un mot de passe, et sans lui, rien ne part (décision du mainteneur, 31/12/2026). Restent les clés Secure Boot, le noyau, les bibliothèques devenues inutiles, et toujours les données de l'utilisateur. Une désinstallation qui risque d'en effacer est refusée.

**Un fichier téléchargé par l'utilisateur ne va jamais à l'assistant root.** Rien ne prouve son origine, et l'assistant exécuterait en root ce qu'une interface compromise lui désigne. Une AppImage s'installe donc sans root, dans le dossier personnel. DaVinci Resolve aussi : son fichier est une AppImage, que Pixodrome déplie, sans lancer l'installeur de l'éditeur, qui exige root (décision du mainteneur, 31/12/2026, après essai : [faits](../../documentations/recherche-logiciels.md#davinci-resolve)). L'assistant root n'installe que les paquets dont Resolve a besoin, par leur identifiant.

Au 31/12/2026, le groupe des logiciels dans le plan, leur désinstallation (`crates/application/src/flow/uninstall.rs`) et ce qu'elle dit des données de l'utilisateur (`crates/engine/src/user_data.rs`) sont écrits, comme les étapes sans root, la question sur le fichier téléchargé (`crates/application/src/flow/downloaded_file.rs`) et celle sur sa licence (`license.rs`, à côté). La mise à jour aussi, pour DaVinci Resolve, le seul que personne d'autre ne met à jour : un fichier plus récent dans Téléchargements est reconnu, et une application le propose sans que l'utilisateur ait à ajouter ce logiciel (`crates/engine/src/offered_update.rs`).

## Considered Options

- **Installer seulement**, décision précédente : l'utilisateur ne saurait ni retirer ni réparer ce que Pixodrome a rendu facile à installer.
- **Tout pouvoir annuler** : dangereux pour un pilote ou un remplacement de paquets.
- **Désinstaller seulement ce que Fedora ne gère pas** : l'utilisateur devrait savoir d'où vient chaque logiciel.
- **Donner le fichier à l'assistant root** : un seul mot de passe, mais la règle de l'ADR 0002 tomberait.
- **Lancer l'installeur de DaVinci Resolve en root, avec un mot de passe à part**, décision précédente : il donne `/opt/resolve` à l'utilisateur et ouvre des périphériques à tous. Resolve marche sans lui.

## Consequences

- Chaque logiciel demande trois essais, sur chaque version de Fedora : installer, mettre à jour, désinstaller. La sélection reste donc courte.
- DaVinci Resolve n'est installé que pour un utilisateur, et sans les règles qui servent aux pupitres de son éditeur.
- Pixodrome doit montrer lui-même la licence de DaVinci Resolve, car déplier le fichier saute cet accord.
- Une désinstallation qui a besoin de root est refusée si une mise à jour attend le redémarrage : DNF abandonnerait celle-ci, car la base des paquets aurait changé. Sans root, aucun paquet ne change : elle reste possible.
