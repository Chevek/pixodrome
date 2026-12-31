# Seuls les logiciels se désinstallent, et root ne reçoit jamais un fichier téléchargé

Un logiciel comme l'AppImage d'Epic Games ou DaVinci Resolve s'installe avec des réglages qu'aucun outil de Fedora ne connaît, donc qu'aucun ne sait retirer ni refaire. Pixodrome installe, met à jour si personne d'autre ne le fait, et désinstalle ses **logiciels** (`GLOSSARY.md`) (décisions du mainteneur, 31/12/2026). Le reste du catalogue ne se défait toujours pas : retirer un pilote, un codec ou un noyau peut laisser l'ordinateur sans image.

**La désinstallation est une action à part, jamais une ligne du plan.** Le plan ne fait qu'ajouter, et écarter une modification appliquée ne l'annule pas : si décocher désinstallait, un clic pourrait retirer un logiciel sans que l'utilisateur l'ait compris. L'action a sa confirmation, et n'exige pas la mise à jour préalable. Root ne reçoit que l'identifiant du logiciel ([ADR 0002](0002-assistant-root-par-identifiants.md)).

**Part avec un logiciel tout ce qui a été ajouté pour lui seul**, même lié au noyau, comme le module de la caméra virtuelle d'OBS Studio. Restent les clés Secure Boot, le noyau, les bibliothèques devenues inutiles, et toujours les données de l'utilisateur. Une désinstallation qui risque d'en effacer est refusée.

**Un fichier téléchargé par l'utilisateur ne va jamais à l'assistant root.** Rien ne prouve son origine, et l'assistant exécuterait en root ce qu'une interface compromise lui désigne. Une AppImage s'installe sans root, dans le dossier personnel. L'installeur de DaVinci Resolve, qui exige root, est lancé par le système, avec un mot de passe à part : l'utilisateur voit qu'il autorise le programme de Blackmagic, et non Pixodrome.

Au 31/12/2026, le groupe des logiciels dans le plan, leur désinstallation (`crates/application/src/flow/uninstall.rs`) et ce qu'elle dit des données de l'utilisateur (`crates/engine/src/user_data.rs`) sont écrits, comme les étapes sans root et la question sur le fichier téléchargé (`crates/application/src/flow/downloaded_file.rs`), mais pas les mises à jour : [ticket nº 214](https://github.com/Chevek/pixodrome/issues/214), étape 5 de la [feuille de route](../feuille-de-route.md#5-infrastructure-des-logiciels).

## Considered Options

- **Installer seulement**, décision précédente : l'utilisateur ne saurait ni retirer ni réparer ce que Pixodrome a rendu facile à installer.
- **Tout pouvoir annuler** : dangereux pour un pilote ou un remplacement de paquets.
- **Désinstaller seulement ce que Fedora ne gère pas** : l'utilisateur devrait savoir d'où vient chaque logiciel.
- **Donner le fichier à l'assistant root** : un seul mot de passe, mais la règle de l'ADR 0002 tomberait.

## Consequences

- Chaque logiciel demande trois essais, sur chaque version de Fedora : installer, mettre à jour, désinstaller. La sélection reste donc courte.
- DaVinci Resolve demandera deux ou trois mots de passe.
- Une désinstallation qui a besoin de root est refusée si une mise à jour attend le redémarrage : DNF abandonnerait celle-ci, car la base des paquets aurait changé. Sans root, aucun paquet ne change : elle reste possible.
