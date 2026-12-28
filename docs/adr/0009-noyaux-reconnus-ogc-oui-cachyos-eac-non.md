# Noyaux reconnus par EAC v2 : OGC oui, CachyOS EAC non

Deux noyaux autres que celui de Fedora permettent de jouer aux jeux protégés par EAC v2. Pixodrome proposera le noyau OGC dès la v1, et n'ajoute pas `linux-cachyos-eac` (décisions du mainteneur, 27/12/2026).

Le noyau OGC, celui de Bazzite, prend en charge du matériel de jeu que le noyau Fedora n'a pas encore, ce qui est un but premier du projet. Il active SELinux par défaut, existe en RPM pour Fedora 44 et 45, et sa clé, celle d'Universal Blue, est dans la liste d'Epic et déjà livrée par Pixodrome.

`linux-cachyos-eac` démarre sans SELinux : il est compilé, mais absent de la liste active. Un noyau sans SELinux actif par défaut n'a pas sa place sur une base Fedora. Il demande aussi le Setup Mode et n'existe qu'en paquet Arch, donc hors de DNF. Les noyaux CachyOS des COPR pour Fedora ne sont pas concernés : leur recette active SELinux.

Détails et preuves : `documentations/recherche-noyaux-signes.md`. Au 28/12/2026, le noyau OGC n'est pas encore dans le catalogue : étape 6 de la [feuille de route](../feuille-de-route.md).

Le noyau OGC sert tous les jours et dans l'entrée EAC. Il est optionnel, jamais coché au départ, et exclusif avec les noyaux CachyOS. Le noyau Fedora reste installé, en secours.

## Considered Options

- **Le noyau Fedora seul** : le plus simple et le plus à jour, mais sans ce matériel. Il reste le choix par défaut.
- **`linux-cachyos-eac` avec `selinux` ajouté à `lsm=`** : la protection de Fedora dépendrait d'un argument de démarrage.

## Consequences

- Le noyau OGC demande une clé MOK même sans NVIDIA, et des verrous DNF, car il porte le même nom de paquet que celui de Fedora. Ses mises à jour suivent l'ADR 0010.
- Il vient avec les réglages du système de Bazzite, comme CachyOS avec les siens. Les réglages suivent le noyau démarré, et ceux de Fedora reviennent quand ce noyau est retiré.
- Il avance moins vite que celui de Fedora (7.3.9 contre 7.3.11 le 27/12/2026).
- Le pilote NVIDIA 580 n'existe qu'avec sa version LTS.
- À réexaminer pour CachyOS si ce noyau paraît en RPM pour Fedora avec SELinux actif par défaut.
