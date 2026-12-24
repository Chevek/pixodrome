# Deux choix exclusifs pour NVIDIA

EAC v2 exige un module NVIDIA signé par une clé reconnue. Universal Blue en publie un, mais compilé pour le noyau Fedora seulement. L'utilisateur choisit donc entre « Protected Games » (noyau Fedora, module d'Universal Blue) et « Performance » (pilote de Terra, noyau CachyOS). Le premier est présélectionné si Secure Boot est actif.

## Considered Options

- **RPM Fusion ou Terra seuls** : le module est signé localement, donc refusé par EAC v2.
- **Les deux pilotes ensemble** : ils partagent les mêmes paquets, et chaque décalage de version casserait l'affichage.
- **Dépendre de NV Guardian** : limité à KDE et à Fedora 45, projet très récent.

## Consequences

- Le noyau Fedora est verrouillé : l'application devient responsable de proposer ses mises à jour, y compris de sécurité.
- La confiance repose sur la clé cosign d'Universal Blue, livrée dans `system/keys/`.
