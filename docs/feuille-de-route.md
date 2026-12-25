# Feuille de route

Décisions validées pour les étapes qui n'ont pas encore de spec. Quand une étape est spécifiée dans un ticket GitHub, retirer d'ici ce que la spec reprend, pour garder une seule source.

Ordre : moteur en lecture seule ([ticket nº 1](https://github.com/Chevek/pixodrome/issues/1), terminé), reprise de l'ancien script ([ticket nº 11](https://github.com/Chevek/pixodrome/issues/11)), application des modifications ([ticket nº 23](https://github.com/Chevek/pixodrome/issues/23)), interfaces, traductions, distribution.

## Interfaces

- Les parcours sont dans `documentations/interface-gnome.md` et `documentations/interface-kde.md`.
- Les modifications automatiques se refusent dans un volet au nom explicite, jamais « Avancé ». Les indispensables ne se refusent pas.
- Chaque modification automatique affiche sa raison, par exemple « Carte AMD détectée ».
- Le code MOK, tiré par Pixodrome, s'affiche avec les touches à presser, et l'utilisateur confirme l'avoir noté avant de continuer ([ticket nº 20](https://github.com/Chevek/pixodrome/issues/20)).
- Le pilote NVIDIA signé verrouille le noyau : chercher régulièrement ses mises à jour et les proposer (ADR 0006). Condition de la première version publique.
- L'envoi du journal sur 0x0.st est une fonction de l'application, décochée au départ. Prévenir avant l'envoi : le journal contient le nom d'utilisateur et le détail du matériel.

## Traductions

- Les 11 langues sont visées dès la v1. Une relecture par des locuteurs natifs est souhaitée.

## Distribution

- RPM dans un COPR au nom du mainteneur, ce qui demande un compte Fedora (ADR 0003).
- `modifications.toml` et les scripts installés appartiennent à root.
- L'API libadwaita 1.9 reste la base jusqu'à l'abandon de Fedora 44.

## Fin de l'ancien script

- `fedora-CCG.sh` reste jusqu'à ce que l'application fasse aussi bien et sache reprendre une machine qu'il a préparée, puis il est retiré : l'historique git le conserve.
- Garder la licence AGPL-3.0, l'historique et le crédit de Cardiac.

## Après la v1

- Annuler une modification : défaire un pilote ou un remplacement de paquets est risqué.
