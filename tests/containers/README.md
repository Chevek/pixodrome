# Essais dans des conteneurs

Chaque script lance de vraies commandes dans des conteneurs podman sans root, sur Fedora 44 et 45. Son en-tête dit ce qu'il essaie et ses options. Ils ont besoin du réseau, et GitHub les lance tous chaque nuit (`.github/workflows/containers.yml`).

## Choisir l'essai

| Ce qui change | Essai |
|---|---|
| Commandes du catalogue, scripts de `system/` qu'elles appellent | `leftovers.sh [44\|45] [CAS]` |
| Contrôle des transactions DNF (ADR 0007) | `dnf-actions.sh` |
| Application d'un plan : assistant root, `pkexec`, journal | `apply.sh` |
| Arrêt et interruption d'une application | `stop.sh` |
| Mise à jour préalable, installée au démarrage du conteneur | `update.sh` |
| Module NVIDIA de Terra compilé avant le redémarrage (`system/pixodrome-module-build`) | `nvidia-update.sh [44\|45] [CAS]`, plusieurs minutes par cas |
| Extensions GNOME, avec GNOME Shell sans écran | `gnome-extensions.sh` |
| Paquet RPM : installation, mise à jour, retrait | `package.sh` |

Lancer Fedora 44 et 45 côte à côte. Pendant un travail à plusieurs branches, chaque branche ne lance que ses cas ; l'ensemble des cas touchés tourne une seule fois, après la dernière fusion.

## Mémoire, disque, inotify

- Le nombre de conteneurs et de compilateurs suit la mémoire et le disque libres. Plusieurs lancements peuvent se croiser. `--jobs N` et `--compilers N` le fixent, pour `leftovers.sh` et `nvidia-update.sh`.
- Les conteneurs avec systemd (`apply`, `stop`, `update`, `gnome-extensions`, `nvidia-update`) attendent d'eux-mêmes si `fs.inotify.max_user_instances` (128 par défaut, pour tout l'utilisateur) est presque épuisé. Ce réglage appartient au mainteneur. Épuisé, il donne « Failed to connect to system scope bus: Connection refused » : ce n'est alors ni la charge ni le code.
- `nvidia-update.sh` garde l'ordinateur de départ en image locale jusqu'au lendemain ; `--remake` le refait.

## Ajouter un cas à `leftovers.sh`

1. Écrire une fonction `case_…` dans le fichier de `leftovers/` qui en traite le thème. Les outils communs sont dans `leftovers/container.sh`.
2. L'ajouter à `all_cases` et, s'il dépasse 1 minute, à `minutes`, dans `leftovers.sh`.
3. Lancer `tests/containers-common.sh`, qui contrôle que chaque cas est lancé, ici et sur GitHub.

Une commande qui retire ou remplace un paquet le déclare dans `removes`, d'après ce que `leftovers.sh` affiche.

## Paquet RPM local

`packaging/build-rpm.sh [DOSSIER]` le construit avec les versions de `Cargo.lock`, dans un conteneur Fedora 44, et le met dans `target/rpm/`. Il contient aussi les changements non validés dans git. Une image avec les outils reste sur la machine (`localhost/pixodrome-rpm-builder:44`). Pour ajouter un fichier au paquet : `packaging/pixodrome.spec` ; ceux de `system/` et `system/keys/` y entrent seuls.
