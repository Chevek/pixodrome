# CachyOS ne vient que sur demande

> Remplacé en partie par l'[ADR 0011](0011-une-seule-cle-locale-enrolee-en-mok.md) (28/12/2026) : la clé personnelle, qui signe CachyOS depuis le firmware. Restent valables : CachyOS sur demande, et aucun état de Secure Boot recommandé. Depuis le 29/12/2026, avec Secure Boot actif, CachyOS passe par la clé locale, sans Setup Mode. En Setup Mode, plus de question sur l'usage : le plan est celui d'un Secure Boot actif, puis rappelle les clés d'usine ([ticket nº 151](https://github.com/Chevek/pixodrome/issues/151)). La clé personnelle est retirée du code depuis le même jour ([ticket nº 152](https://github.com/Chevek/pixodrome/issues/152)).

Quand Secure Boot est actif et qu'aucune clé personnelle n'est enrôlée, Pixodrome ne retient plus d'office ni le noyau CachyOS, ni cette clé, ni ce qui en dépend. Le noyau Fedora reste. L'utilisateur peut ajouter CachyOS : il retrouve alors le chemin du Setup Mode, avec son avertissement et l'obligation d'ajouter la clé elle-même sur un Dell (décision du mainteneur, 25/12/2026).

Le plan d'avant invitait tout le monde à effacer des clés du firmware. C'est l'étape la plus délicate de Pixodrome, et son gain n'est pas démontré :

- le noyau CachyOS peut améliorer la réactivité quand le processeur est très occupé, mais aucun gain d'images par seconde n'est établi. La mesure la plus complète trouvée, https://margine.dev/docs/kernel-performance/ (lue le 25/12/2026), vient d'un auteur qui teste son propre produit ;
- Secure Boot actif est un choix d'usage : Fortnite sous Linux l'exige (EAC v2), comme certains jeux sous Windows. Ces jeux passent par le noyau Fedora, jamais par CachyOS (ADR 0005).

L'état de Secure Boot est donc un fait que le plan explique, sans recommander l'un ou l'autre. Pixodrome accompagne un changement, sans jamais le faire lui-même.

Quand Secure Boot est inactif hors Setup Mode, CachyOS ne demande aucune étape dans le firmware. Il n'y vient pourtant plus d'office non plus ([spec nº 135](https://github.com/Chevek/pixodrome/issues/135), 29/12/2026) : son gain n'est pas démontré, et il ne démarrerait plus si Secure Boot était activé sans repasser par Pixodrome. L'utilisateur voit un seul choix, « CachyOS » ; Pixodrome calcule la variante. Un noyau CachyOS déjà installé reste, avec ses réglages.

En Setup Mode, Secure Boot est inactif, mais va être réactivé. Pixodrome fait donc le même plan que s'il était actif, et ne conseille de restaurer les clés d'usine que lorsque rien de ce qui démarrerait ne serait refusé ([règle](../../documentations/secure-boot.md#le-setup-mode)). Avant, il demandait à quoi servirait l'ordinateur, et CachyOS menait à la clé personnelle : un noyau CachyOS non signé, par défaut dans cet état, ne démarrait plus une fois ces clés restaurées.

La règle porte sur la clé, pas sur le noyau : tout ce qui n'a pas d'autre moyen d'être signé attend la même demande. C'est le cas de « Performance » quand une clé MOK inconnue écarte « Protected Games » (ADR 0006).

## Considered Options

- **Garder CachyOS en attente d'office** : chaque plan se termine par une invitation à effacer des clés, pour un gain que personne n'a démontré.
- **Signer CachyOS avec une clé MOK** : EAC v2 refuse toute MOK inconnue (ADR 0005).
- **Proposer de désactiver Secure Boot pour installer CachyOS** : ce serait recommander un état, et retirer une protection.

## Consequences

- Un noyau CachyOS installé pendant que Secure Boot était inactif devient un noyau refusé si l'utilisateur l'active. Pixodrome rend donc le noyau Fedora à nouveau par défaut avant d'accompagner ce changement.
- Si Secure Boot a été activé sans Pixodrome, le plan retient d'office ce retour au noyau Fedora, que l'utilisateur peut refuser. C'est la seule chose qu'il fait seul : le noyau CachyOS reste installé, et le signer, changer de pilote ou désactiver Secure Boot restent des demandes. Avec NVIDIA et « Performance », « Protected Games » est montré en premier, sans être retenu (ADR 0006).
- Un noyau CachyOS ne redevient le noyau par défaut qu'une fois signé, ou Secure Boot désactivé. Tant que la clé locale n'est pas confirmée, le noyau Fedora garde cette place, même si l'utilisateur a ajouté CachyOS. La règle qui l'assure après chaque mise à jour est posée avant le noyau, quelle que soit la carte : l'échec ou le refus de `kernel-cachyos-default` ne l'enlève pas (29/12/2026).
- Tant que le redémarrage est attendu, le plan n'annule pas de lui-même ce qui vient d'être appliqué : le noyau CachyOS ne reprend pas la place du noyau Fedora entre la préparation de Secure Boot et ce redémarrage, sauf si l'utilisateur le demande. Une exception, par sécurité : si Secure Boot est actif et refuse un noyau installé, le retour au noyau Fedora reste retenu d'office.
