# Feuille de route

Décisions validées pour les étapes qui n'ont pas encore de spec. Quand une étape est spécifiée dans un ticket GitHub, retirer d'ici ce que la spec reprend, pour garder une seule source.

Ordre : moteur en lecture seule ([ticket nº 1](https://github.com/Chevek/pixodrome/issues/1), terminé), reprise de l'ancien script, application des modifications, interfaces, traductions, distribution.

## Reprise de l'ancien script

Une machine préparée par `fedora-CCG.sh` doit pouvoir passer à Pixodrome sans réinstaller Fedora. Le nettoyage passe avant toute autre modification.

- Le plan montre les restes de l'ancien script : ce qui sera remplacé, ce qui reste en place et pourquoi.
- **Remplacer, jamais retirer seul** : `dnf swap`, pas `dnf remove`, qui peut emporter tout ce qui dépend du paquet. Montrer la transaction avant de l'exécuter, et s'arrêter si elle retire autre chose que prévu.
- Un reste qui ne gêne rien est signalé, pas supprimé.
- Un paquet de l'ancien script ne compte comme « déjà fait » que s'il reçoit encore ses mises à jour.

| Reste | Problème | Reprise |
|---|---|---|
| `lact-libadwaita`, installé sans dépôt | Jamais mis à jour ; empêche d'installer `lact`. La vérification du catalogue l'accepte à tort | `dnf swap` vers `lact` du COPR, puis réactiver `lactd` |
| Pilote NVIDIA de RPM Fusion (`akmod-nvidia`, `xorg-x11-drv-nvidia*`) | Partage des noms de paquets avec celui de Terra | Remplacement à concevoir, uniquement si l'utilisateur le demande (ADR 0006) |
| Clé MOK d'`akmods` | Clé inconnue d'Epic : écarte l'entrée EAC et le pilote signé | Étape guidée, après le changement de pilote : `mokutil --delete`, puis redémarrage |
| Mesa « freeworld » de RPM Fusion | Remplacé par celui de Terra | Transaction à essayer, 32 bits compris |
| Dépôts RPM Fusion complets, *nonfree* et *tainted* | Le filtre `includepkgs` bloquerait les mises à jour des autres paquets déjà installés | Ne filtrer que si aucun autre paquet n'en dépend |
| `intel-media-driver` de RPM Fusion | Le catalogue installe `libva-intel-media-driver` | À vérifier |
| `/etc/dconf/db/local.d/00-extensions` | Active des extensions GNOME pour tous les utilisateurs | Laisser, et le signaler |
| Font Downloader, DaVinci Helper et son COPR, `unace`, `lha`, firmwares *tainted* | Hors du catalogue | Laisser, et les signaler |

`kernel-cachyos-headers` ne vient pas de l'ancien script, mais d'une ancienne installation du noyau CachyOS. S'il est resté sur une version de Fedora dépassée, le remplacer par `kernel-headers` avec `dnf swap`.

Essai : une machine virtuelle préparée par l'ancien script, puis reprise par Pixodrome. Constats et transactions simulées : `documentations/fedora.md`.

## Application des modifications

- Rien ne démarre avant le bouton « Appliquer ». Un seul mot de passe, au début (ADR 0002).
- Chaque action est enregistrée. Le bilan nomme les échecs : l'ancien script affichait « completed » même après une erreur.
- NVIDIA : attendre la fin de la compilation du module avant de proposer le redémarrage.
- Ne jamais désactiver Secure Boot à la place de l'utilisateur. Le noyau Fedora reste dans le menu de démarrage, en secours.
- Le pilote NVIDIA signé verrouille le noyau : l'application doit vérifier régulièrement ses mises à jour et les proposer (ADR 0006).
- L'annulation d'une modification attend la v2 : défaire un pilote ou un remplacement de paquets est risqué.
- Premier essai réel en machine virtuelle, puis sur du vrai matériel. NVIDIA et Intel demandent des testeurs.

## Interfaces

- Les parcours sont dans `documentations/interface-gnome.md` et `documentations/interface-kde.md`.
- Les modifications automatiques se refusent dans un volet au nom explicite, jamais « Avancé ». Les indispensables ne se refusent pas.
- Chaque modification automatique affiche sa raison, par exemple « Carte AMD détectée ».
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
