# Les transactions DNF sont contrôlées automatiquement, sans confirmation une par une

Les commandes ajoutent des dépôts, puis y prennent des paquets : sur une machine neuve, une grande partie des transactions ne peut pas être calculée avant « Appliquer ». Le résumé montre donc les commandes exactes. Ensuite, chaque transaction est calculée, affichée et enregistrée juste avant son exécution, sans pause.

La protection vient d'un contrôle, pas d'une relecture : le catalogue déclare les retraits prévus de chaque modification, et tout autre retrait bloque la transaction, sans moyen de forcer. Deux exceptions d'origine : l'ancienne version d'un paquet mis à jour, et les anciens noyaux que DNF retire d'habitude, jamais le plus récent des noyaux installés. Le noyau en cours et celui qui démarre par défaut ne partent jamais, même déclarés (ticket nº 141, 28/12/2026) : le noyau gardé peut être le plus ancien, et attendre un redémarrage. Si `grubby` ne nomme pas le noyau par défaut, comme avec un autre menu de démarrage que celui de Fedora, seul celui en cours est protégé : refuser bloquerait toute mise à jour. Un paquet remplacé par un autre d'un nom différent compte comme un retrait : il doit être déclaré (décision du mainteneur, 25/12/2026). Une troisième exception vient avec le noyau gardé (ticket nº 139, accepté par le mainteneur le 29/12/2026) : les en-têtes d'un noyau qui n'est pas installé, et qui n'arrive pas dans la même transaction. Ils ne sont venus que pour compiler le pilote NVIDIA, et repartent si la compilation échoue. L'arrivée d'un noyau plus ancien ne permet aucun retrait : elle se fait sans limite du nombre de noyaux (`installonly_limit=0`). Le nettoyage automatique des dépendances est désactivé pendant l'application.

Le contrôle passe par le greffon officiel `libdnf5-plugin-actions`, qui peut refuser une transaction déjà calculée. S'il ne répond pas, rien n'est appliqué.

Une exception : la mise à jour préalable, qui concerne tous les paquets et dont le catalogue ne peut pas prévoir les remplacements. Pixodrome n'autorise pas DNF à retirer un paquet pour résoudre un conflit (pas de `--allowerasing`). S'il reste un paquet retiré ou remplacé, hors anciens noyaux, il le montre et demande une confirmation ; sinon, un résumé suffit. Le retrait du noyau en cours d'utilisation reste bloqué (décision du mainteneur, 27/12/2026), et celui du noyau par défaut aussi. Le contrôle agit quand DNF prépare la transaction. Avant de l'armer, l'assistant relit ce que DNF a gardé : si ce n'est plus ce qui a été confirmé, ou si une autre transaction a eu lieu depuis, il l'annule, prépare de nouveau et repose la question. Au redémarrage, DNF rejoue la liste contrôlée et refuse si la base RPM a changé.

## Considered Options

- **Confirmer chaque transaction** : des dizaines de pauses, pour des listes que peu de gens liraient.
- **Une seule grande transaction, dépôts ajoutés d'abord** : une bonne partie du catalogue à réécrire, et un seul paquet en défaut bloquerait tout.
- **Enregistrer la transaction (`--store`), puis la rejouer (`dnf replay`)** : au rejeu, DNF avertit qu'il saute la vérification des signatures.

## Consequences

- Le paquet RPM exige ce greffon, et l'assistant vérifie avant de commencer qu'il bloque vraiment.
- Une option de `dnf` peut écarter le greffon sans laisser de trace. L'assistant compare donc l'historique de DNF avec ce que le contrôle a noté : une transaction absente des notes met la modification en échec.
- Une excuse : un service, comme celui de la logithèque ou d'`akmods`, peut utiliser DNF au même moment. Sa transaction, reconnue à son identifiant de connexion différent, n'est qu'ignorée, à condition de ne rien retirer : ni paquet supprimé, ni paquet remplacé par un autre d'un nom différent, car les commandes ont pu lancer ce service.
- Le contrôle reste sans effet sur les commandes `dnf` lancées hors de Pixodrome.
- Il ne voit ni `rpm -e`, qui échoue de lui-même si un autre paquet a besoin de celui qu'on retire, ni Flatpak.
