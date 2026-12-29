# Deux choix exclusifs pour NVIDIA

> Remplacé en partie par l'[ADR 0011](0011-une-seule-cle-locale-enrolee-en-mok.md) (28/12/2026) : CachyOS écarté avec une carte NVIDIA et Secure Boot actif, et la clé personnelle. Restent valables : aucun pilote en place remplacé sans demande, et le choix du pilote laissé à l'utilisateur avec une clé MOK inconnue. Depuis le 29/12/2026, CachyOS vient sur demande avec « Performance » et la clé locale, une fois Secure Boot actif. Le code ne suit encore ce texte que pour la clé personnelle et le Setup Mode, jusqu'à leur retrait.

EAC v2 exige un module NVIDIA signé par une clé reconnue. Universal Blue en publie un, mais compilé pour le noyau Fedora seulement. L'utilisateur choisit donc entre « Protected Games » (noyau Fedora, module d'Universal Blue) et « Performance » (pilote de Terra, noyau CachyOS). Le premier est présélectionné si Secure Boot est actif. Le catalogue a une paire de pilotes pour chaque série de cartes, actuelle et 580.

Refuser le pilote présélectionné, ou la clé dont il a besoin, n'en retient aucun : l'autre ne vient jamais sans être demandé. La carte utilise alors nouveau, le pilote libre de Fedora, avec NVK pour Vulkan ; le plan le dit. Nova, son futur remplaçant, est désactivé dans les noyaux 7.3 de Fedora 45 (constaté le 24/12/2026).

Un pilote déjà appliqué n'est jamais remplacé sans demande, même s'il ne convient plus : clé MOK inconnue apparue depuis, détection sans réponse, incompatibilité avec un choix. Le plan n'en retient alors aucun, dit que ce pilote reste en place, et l'utilisateur peut ajouter l'autre. Seule exception : un pilote prévu pour une carte absente n'empêche pas de retenir le bon, et le plan signale l'incompatibilité.

Un pilote de Terra dont le module manque est « à faire » : ses commandes le compilent de nouveau. Il compte pourtant comme appliqué dans ces règles : il n'est pas remplacé sans demande, et la clé qui le signe déjà est gardée. Le champ `check_in_place` du catalogue le reconnaît.

Quand un pilote retenu en remplace un autre, le plan le dit, au lieu d'annoncer que l'ancien reste. Il ne compte plus la clé de l'ancien contre le redémarrage dans le firmware : si le remplacement n'aboutit pas, c'est cet échec qui retient tout redémarrage (demande du mainteneur, 27/12/2026). Le champ `replaces` du catalogue ne nomme que les remplacements essayés : chaque pilote remplace les trois autres, aussi d'une série à l'autre après un changement de carte (décision du mainteneur, 28/12/2026 ; voir `documentations/nvidia.md`).

Le pilote de RPM Fusion compte aussi comme un pilote appliqué, bien qu'il soit hors du catalogue. Tant qu'il est là, l'entrée EAC est écartée, comme avec celui de Terra : elle refuse un module signé sur la machine. Vers « Performance », sa clé MOK est gardée, et elle l'est encore aux analyses suivantes (voir plus bas). Vers « Protected Games », la clé d'`akmods` est supprimée au même redémarrage que l'enrôlement de celle d'Universal Blue : la supprimer avant laisserait la machine sans pilote NVIDIA. Les deux demandes se confirment bien au même redémarrage : vérifié en machine virtuelle le 24/12/2026 sur Fedora 45 (voir `documentations/secure-boot.md`).

Une clé MOK inconnue écarte « Protected Games » tant que l'utilisateur ne l'ajoute pas lui-même. S'il l'ajoute, la modification `akmods-key-removal` vient avec, après le pilote : elle redemande l'enrôlement de la clé d'Universal Blue s'il manque, puis demande la suppression de celle d'`akmods`. La refuser rend « Protected Games » impossible. Elle ne vise que la clé d'`akmods`, celle d'aujourd'hui ou l'ancienne dont Pixodrome garde le certificat, et échoue si aucune n'est enrôlée : la clé inconnue peut en être une autre. L'entrée EAC reste donc écartée jusqu'à une analyse sans clé inconnue. Avec Secure Boot actif aussi, il faut alors deux passages : le plan et le bilan annoncent le second, si rien d'autre n'écarte l'entrée (demande du mainteneur, 27/12/2026).

Avec Secure Boot actif, le pilote signé a besoin de `universal-blue-key`, qui demande l'enrôlement de sa clé. C'est une modification à part, car une demande non confirmée au redémarrage est perdue : le plan la propose alors seule, sans télécharger le pilote de nouveau, et avertit que la carte ne peut pas s'en servir. Elle vient avant le pilote. S'il échoue, la clé demandée ne gêne rien : Epic la reconnaît.

Si la clé inconnue ne peut pas être supprimée, l'installation s'arrête avant le téléchargement, et l'ancien pilote reste.

Quand le pilote de Terra est déjà appliqué, avec Secure Boot actif et une clé MOK inconnue, le plan garde aussi la clé MOK (décision du mainteneur, 24/12/2026). Sans cela, l'analyse qui suit le passage depuis RPM Fusion, où ce pilote n'est plus là, demanderait la clé personnelle, donc le Setup Mode, pour un module déjà signé et accepté. La clé inconnue est sans doute celle d'`akmods`, sans que le plan puisse l'affirmer. Un choix explicite de la clé personnelle l'emporte, et refuser la clé MOK ramène à elle. Une clé personnelle déjà dans le firmware est gardée, pendant le passage comme après (décision du mainteneur, 24/12/2026) : il n'y a plus de Setup Mode à éviter, et la modification de la clé MOK demanderait d'enrôler cette clé en MOK. Rien ne change si le pilote n'est pas appliqué, ou si une détection ou un état est indéterminé. L'entrée EAC et « Protected Games » restent écartés tant que cette clé est là.

En Setup Mode, Secure Boot est inactif mais doit être réactivé. Pixodrome demande donc l'usage (ADR 0008 ; décision du mainteneur, 27/12/2026). Jouer aux jeux protégés retient « Protected Games ». Utiliser CachyOS retient « Performance » avec la clé personnelle, enrôlable aussitôt, même si une clé MOK inconnue est là. Sans réponse, aucun pilote n'est présélectionné, et un pilote déjà appliqué reste en place.

Une clé MOK inconnue n'y empêche pas de proposer les jeux protégés, si la carte est NVIDIA (décision du mainteneur, 27/12/2026), ni avec les autres cartes depuis que le retour y est possible (spec nº 135). C'est l'état normal après l'installation du pilote comme Fedora la prévoit : sans cela, l'utilisateur ne voyait que CachyOS. Il faut deux passages. Le premier retient « Protected Games » et `akmods-key-removal`, puis demande le seul redémarrage normal. Le second, sans clé inconnue, retient l'entrée EAC ; viennent ensuite les clés d'usine et Secure Boot. La question, le plan et le bilan le disent. L'usage n'est pas proposé si autre chose écarte l'entrée EAC, qui ne viendrait alors jamais. Si la clé inconnue n'est pas celle d'`akmods`, l'installation s'arrête comme ailleurs, avant le téléchargement.

En Setup Mode, `universal-blue-key` est requise comme avec Secure Boot actif, puisqu'il sera réactivé : l'enrôlement est donc demandé dès le premier passage. Les noyaux CachyOS restent écartés avec une carte NVIDIA. Hors Setup Mode, les choix ne changent pas : si l'utilisateur ajoute « Performance » et que ce pilote attend la clé personnelle, le plan le met de côté avec elle, sans passer à la clé MOK, à l'autre pilote ni à l'entrée EAC. Rien n'est remplacé en attendant. Sans demande, ce pilote n'est pas retenu quand il lui faudrait la clé personnelle (ADR 0008) : avec Secure Boot actif et une clé MOK inconnue, la carte garde nouveau tant que l'utilisateur ne choisit pas (décision du mainteneur, 25/12/2026).

Exception : sur un ordinateur Dell ou Alienware, la clé personnelle est écartée, car effacer les clés du firmware peut l'empêcher de démarrer. Si l'utilisateur ajoute « Performance » sans la demander, c'est la clé MOK qui signe le pilote : elle n'efface aucune clé (voir `documentations/secure-boot.md`).

Avec deux cartes de séries différentes (actuelle et 580), un seul pilote est possible : le plan avertit que l'autre carte n'en reçoit pas.

## Considered Options

- **RPM Fusion ou Terra seuls** : le module est signé localement, donc refusé par EAC v2.
- **Les deux pilotes ensemble** : ils partagent les mêmes paquets, et chaque décalage de version casserait l'affichage.
- **CachyOS avec le pilote de Terra, et le noyau Fedora avec le module signé** : les paquets semblent compatibles à version égale (27/12/2026), mais il faudrait changer Secure Boot dans le firmware avant chaque jeu protégé et garder les deux pilotes à la même version. Écarté pour la v1 (décision du mainteneur, 27/12/2026).
- **Dépendre de NV Guardian** : limité à KDE et à Fedora 45, projet très récent.
- **Passer à l'autre pilote quand le premier est refusé** : ce serait changer de pilote sans demande, alors que « Protected Games » verrouille le noyau et fait enregistrer une clé.
- **Remplacer un pilote appliqué qui ne convient plus** : même objection, et l'écran pourrait être perdu pour une détection passagère.

## Consequences

- Le noyau Fedora est verrouillé : l'application devient responsable de proposer ses mises à jour, y compris de sécurité (ADR 0010). Seuls le noyau et les paquets de l'image sont verrouillés, et passer à « Performance » lève ces verrous.
- La confiance repose sur la clé cosign d'Universal Blue, livrée dans `system/keys/`.
