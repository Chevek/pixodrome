# Les transactions DNF sont contrôlées automatiquement, sans confirmation une par une

Les commandes ajoutent des dépôts, puis y prennent des paquets : sur une machine neuve, une grande partie des transactions ne peut pas être calculée avant « Appliquer ». Le résumé montre donc les commandes exactes. Ensuite, chaque transaction est calculée, affichée et enregistrée juste avant son exécution, sans pause.

La protection vient d'un contrôle, pas d'une relecture : le catalogue déclare les retraits prévus de chaque modification, et tout autre retrait bloque la transaction, sans moyen de forcer. Deux exceptions : l'ancienne version d'un paquet mis à jour, et les anciens noyaux que DNF retire d'habitude. Un paquet remplacé par un autre d'un nom différent compte comme un retrait : il doit être déclaré (décision du mainteneur, 25/12/2026). Le nettoyage automatique des dépendances est désactivé pendant l'application.

Le contrôle passe par le greffon officiel `libdnf5-plugin-actions`, qui peut refuser une transaction déjà calculée. S'il ne répond pas, rien n'est appliqué.

## Considered Options

- **Confirmer chaque transaction** : des dizaines de pauses, pour des listes que peu de gens liraient.
- **Une seule grande transaction, dépôts ajoutés d'abord** : une bonne partie du catalogue à réécrire, et un seul paquet en défaut bloquerait tout.
- **Enregistrer la transaction (`--store`), puis la rejouer (`dnf replay`)** : au rejeu, DNF avertit qu'il saute la vérification des signatures.

## Consequences

- Le paquet RPM exige ce greffon, et l'assistant vérifie avant de commencer qu'il bloque vraiment.
- Une option de `dnf` peut écarter le greffon sans laisser de trace. L'assistant compare donc l'historique de DNF avec ce que le contrôle a noté : une transaction absente des notes met la modification en échec.
- Le contrôle reste sans effet sur les commandes `dnf` lancées hors de Pixodrome.
- Il ne voit ni `rpm -e`, qui échoue de lui-même si un autre paquet a besoin de celui qu'on retire, ni Flatpak.
