# Ce qui reste à vérifier

La seule liste de ce qui n'a pas encore été essayé dans Pixodrome, rangée par matériel nécessaire. À lire avant d'écrire « vérifié », avant de publier, ou quand un nouveau matériel est disponible. État au 28/12/2026.

Pas ici : les pistes pour des fonctions futures, dans « Reste à essayer » ou « À essayer » de [`recherche-configuration-par-noyau.md`](recherche-configuration-par-noyau.md), [`recherche-noyaux-signes.md`](recherche-noyaux-signes.md), [`recherche-relance-apres-redemarrage.md`](recherche-relance-apres-redemarrage.md) et [`recherche-mises-a-jour.md`](recherche-mises-a-jour.md), et de [`interface-tui.md`](interface-tui.md) pour la TUI.

**Tenir la liste à jour** : une ligne essayée quitte cette liste, et son résultat, avec sa date et la version de Fedora, va dans le document du sujet ou dans [`resultats-machine-virtuelle.md`](resultats-machine-virtuelle.md). Une étape changée et pas encore refaite s'y ajoute.

## Ce que prouve chaque sorte d'essai

| Essai | Ce qui est vrai | Ce qui est imité |
|---|---|---|
| `tools/check.sh` | Règles du moteur, textes, scripts dans une fausse racine | L'ordinateur et les commandes |
| `tests/containers/` | Paquets, DNF, RPM, compilation des modules ; selon l'essai, `systemd`, `pkexec` et l'assistant root | Carte, firmware, `mokutil`, noyau en cours ; aucun module n'est chargé, SELinux n'agit pas |
| `tests/vm/` | Session, mot de passe, SELinux, démarrage, Secure Boot, écran MOK, TPM | Carte (sans pilote), firmware (OVMF), clavier, batterie, connexion limitée |
| Vrai PC | Tout | Rien |

Aucun essai en machine virtuelle ne prouve qu'un jeu protégé démarre : seules les conditions connues y sont contrôlées.

## Déjà fait sur un vrai PC

- **24/12/2026, un PC AMD, Fedora 45 GNOME** : `pixodrome-cli plan`, sans root. Les 14 détections et les 43 états de ce jour ont été confirmés par le mainteneur, sauf celui de LACT, corrigé depuis. Paquets, Flatpak et fichiers de `/etc` lisibles sans root : identiques avant et après.
- **27/12/2026, un PC AMD, Fedora 45 KDE** : `terra` et `eac-boot-entry` appliqués, puis trois parties de Fortnite ([`recherche-eac-v2.md`](recherche-eac-v2.md)).

## Vraie carte NVIDIA

Rien n'y est vérifié. Les paquets, les scripts et la compilation le sont en conteneur, les étapes en machine virtuelle.

**Ordre pour une journée**, validé par le mainteneur le 28/12/2026. Il lance lui-même chaque commande qui modifie le système ; un agent ne fait que des relevés. Construire le RPM la veille. Les lettres sont celles de [`essai-machine-virtuelle.md`](essai-machine-virtuelle.md).

1. Secure Boot inactif, « Performance », redémarrer : une image à l'écran.
2. Mise à jour avec le module compilé d'avance (T).
3. Module retiré, nouveau, puis réparation (T, étape 3).
4. « Protected Games », puis Secure Boot actif (I).
5. Entrée EAC, puis un jeu.

Tout ce qui reste à y voir :


- Chaque pilote affiche une image : « Performance » et « Protected Games », série actuelle et série 580.
- Le module compilé avant le redémarrage se charge, et la carte affiche une image dès le premier démarrage.
- Sans module, `pixodrome-nouveau.service` charge nouveau, et la session s'ouvre pour lancer la réparation. Ensuite, ou avec un noyau retenu, la carte fonctionne avec le nouveau pilote.
- Les mêmes, avec Secure Boot actif : module signé par la clé d'`akmods`, par la clé personnelle, puis par Universal Blue.
- Une mise à jour de noyau faite par la logithèque ou hors ligne : l'ancien noyau démarre, puis le nouveau au redémarrage qui suit la compilation de son module.
- `pixodrome-nvidia-signed check` avec un pilote en place.
- L'écran MOK manqué pendant le passage à « Performance » : l'ancien pilote affiche encore.
- Remplacement du pilote de RPM Fusion, et changement de série après un changement de carte.
- Ordinateur portable à deux cartes ; deux cartes NVIDIA de séries différentes.
- L'entrée EAC avec le pilote signé, puis un jeu.
- **CachyOS et « Performance » avec Secure Boot actif**, tous deux signés par la clé locale : l'ordinateur démarre sur ce noyau, la carte affiche, puis encore après une mise à jour du noyau et une du pilote. Série actuelle et série 580. Seulement en conteneur le 29/12/2026.
- **Série 580** : en conteneur seulement. `machine.sh card MACHINE nvidia-580` montre une carte de cette série depuis le 28/12/2026, mais aucune machine virtuelle ne l'a encore essayée. À y essayer : le passage du noyau CachyOS courant au noyau LTS, suivi d'un vrai redémarrage ; le démarrage sur un noyau repris dans l'archive de Fedora, aussi avec Secure Boot actif, la place qu'il prend vraiment dans `/boot`, et une mise à jour de noyau avant puis après ce démarrage.

## Vrai matériel Intel

- Détection de la carte : `gpu-intel`, `gpu-intel-recent`, `gpu-intel-opencl`. Accélération vidéo.
- IOMMU et contrôle EAC ; l'IOMMU d'Intel n'est pas essayée non plus en machine virtuelle.

## Vrai PC AMD

- L'application complète, sur le PC du mainteneur, avec son accord ce jour-là.
- Un jeu protégé après une mise à jour du noyau (essai E de `recherche-eac-v2.md`), et avec la clé personnelle dans « db ». En machine virtuelle, les 15 conditions sont remplies avec cette clé ; ce qu'en pense EAC n'est pas connu.
- Accélération vidéo, Steam.
- `ntsync` : module chargé dès l'application, puis au démarrage suivant, avec les noyaux Fedora et CachyOS.

## Vrai firmware et vrai clavier

- Passage en Setup Mode avec les étapes de chaque marque, Dell compris.
- Enrôlement avec `--firmware-builtin`, quand le firmware expose ses clés d'usine.
- Retour aux clés d'usine, puis clé MOK gardée.
- Écran MOK avec un vrai clavier AZERTY.
- Noyau CachyOS avec la clé locale, toutes les cartes : écran MOK manqué, le noyau de Fedora démarre ; puis confirmé, le noyau CachyOS arrive signé et démarre. Relever alors `/sys/kernel/security/lockdown`.
- Revenir aux jeux protégés depuis la clé locale, avec et sans carte NVIDIA : « Delete MOK » manqué, puis confirmé. L'ordinateur démarre les deux fois sur le noyau de Fedora, le plan propose ensuite l'entrée EAC, et `pixodrome-cli eac` réussit. Seulement en conteneur le 29/12/2026.
- Clé d'`akmods` présente seulement dans « db » : son nouveau certificat confirmé à l'écran MOK, puis un module compilé avant qui se charge encore.
- Variables du firmware pleines ; dbx rétablie par `fwupd`.

## Ordinateur portable

- Vraie batterie, vrai partage de connexion : simulés dans l'essai U.
- Mise en veille, extinction et fermeture de l'écran refusées pendant une application, et ce que GNOME et KDE affichent alors. Le refus de logind est vérifié en conteneur.

## Tout vrai PC

- Disque chiffré (LUKS).
- Fedora 44.
- Mise à jour du firmware d'un vrai appareil, coupure de courant pendant une mise à jour.
- DisplayLink ou carte de capture, dans le contrôle EAC.

## Possible sans autre matériel

En machine virtuelle ou en conteneur :

- N, étape 6 : l'entrée EAC avec le pilote d'Universal Blue installé.
- « Performance » à la place d'un autre pilote, Secure Boot actif : manquer l'écran MOK, retrouver le même pilote, puis confirmer la clé et finir avec `apply --resume`.
- Q, étapes 3 et 4, jusqu'au bout sur les deux versions de Fedora.
- Sur KDE : un échec de la mise à jour de Discover au redémarrage, ou un changement de version de Fedora lancé par Discover, puis Pixodrome.
- Une mise à jour complète de Fedora avec un vrai paquet remplacé par un autre nom : fait seulement avec de petits paquets, en conteneur.
- Le module NVIDIA compilé d'avance, avec trois noyaux déjà installés par de vrais paquets, et avec les paquets 32 bits du pilote.
- La recherche des mises à jour sur une connexion lente.
- Lecture sans root de clés MOK ajoutées, sur Fedora 44.
- Installation de `kde-connect` : déjà présent dans les machines KDE.
- Mise à jour du RPM pendant une application, ou depuis un dépôt. Le paquet n'est pas signé.
- `pixodrome-nouveau.service` avec le pilote signé et avec la série 580.
- Où vont les messages des crochets de noyau : lu seulement dans la source de DNF.
- Les titres `[no NVIDIA driver]` à l'écran de GRUB.
- Les codes de `skopeo inspect` sur Fedora 44 (1.22.4).
- `pixodrome-driver-key rebuild` et `rebuild-local` avec la série 580.
- Quitter une ancienne clé personnelle avec un vrai firmware et un vrai écran MOK, clés d'usine comprises.
- Le verrou du noyau (`versionlock`) avec le temps, et la nouvelle tentative après le trousseau RPM occupé : simulés seulement.

Sur l'ordinateur simulé seulement : processeur x86-64-v2, système sans Btrfs, disque plein pour les journaux, DaVinci Helper présent.
