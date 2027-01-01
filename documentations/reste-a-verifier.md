# Ce qui reste à vérifier

La seule liste de ce qui n'a pas encore été essayé dans Pixodrome, rangée par matériel nécessaire. À lire avant d'écrire « vérifié », avant de publier, ou quand un nouveau matériel est disponible. État au 31/12/2026.

Pas ici : les pistes pour des fonctions futures, dans « Reste à essayer » ou « À essayer » de [`recherche-configuration-par-noyau.md`](recherche-configuration-par-noyau.md), [`recherche-noyaux-signes.md`](recherche-noyaux-signes.md), [`recherche-relance-apres-redemarrage.md`](recherche-relance-apres-redemarrage.md), [`recherche-logiciels.md`](recherche-logiciels.md), [`recherche-convertisseur.md`](recherche-convertisseur.md) et [`recherche-mises-a-jour.md`](recherche-mises-a-jour.md), et de [`interface-tui.md`](interface-tui.md) pour la TUI.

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
- Les mêmes, avec Secure Boot actif : module signé par la clé d'`akmods`, puis par Universal Blue.
- Une mise à jour de noyau faite par la logithèque ou hors ligne : l'ancien noyau démarre, puis le nouveau au redémarrage qui suit la compilation de son module.
- `pixodrome-nvidia-signed check` avec un pilote en place.
- L'écran MOK manqué pendant le passage à « Performance » : l'ancien pilote affiche encore.
- Remplacement du pilote de RPM Fusion, et changement de série après un changement de carte.
- Ordinateur portable à deux cartes ; deux cartes NVIDIA de séries différentes.
- **Convertisseur** : rien n'a été essayé avec une vraie carte NVIDIA, ni ses réglages mesurés. Sur le PC, avec `pixodrome-converter` et le `ffmpeg` de RPM Fusion, en simple utilisateur : `tests/containers/converter-card-inside.sh --card h264,h265`. À regarder :
  - aucune ligne `FAIL`, et « NVIDIA graphics card » pour H.264 et H.265 ; pour l'AV1, seulement à partir des RTX 40. Une carte ancienne peut refuser les images B en H.265 ou les 10 bits : le processeur doit prendre le relais, sans erreur ;
  - la limite de 5 Mo tenue avec la carte ;
  - la qualité : comparer par VMAF `-cq` 22 et 19 (H.264), 24 et 21 (H.265), 30 et 25 (AV1) aux réglages du processeur, avec les [mêmes extraits](recherche-convertisseur.md#carte-graphique), puis corriger `setting` dans `encoder.rs` ;
  - la mémoire de l'ordinateur pendant une conversion en 4K, à comparer à 0,3 Go ;
  - sur un portable, que la carte NVIDIA soit choisie avant la puce du processeur ; avec deux cartes NVIDIA, la plus rapide (`nvidia-smi`).
- DaVinci Resolve avec une carte NVIDIA, puis sur un portable qui la mélange à une puce AMD ou Intel : il s'ouvre par son entrée de menu, la carte NVIDIA dessine et calcule, et un export réussit. Le choix de la carte n'est essayé qu'avec de faux ordinateurs.
- L'entrée EAC avec le pilote signé, puis un jeu.
- Le retour à « Protected Games » depuis CachyOS et « Performance » (Y) : une image à chaque démarrage, même si une seule des deux demandes MOK est confirmée.
- Une montée de version de Fedora, avec « Performance » puis « Protected Games » : une image à chaque démarrage, de l'ancien noyau au nouveau. En machine virtuelle le 30/12/2026, sans vraie carte, « Protected Games » seulement.
- Un noyau gardé (série 580), puis le retour au plus récent (AB) : une image à chaque démarrage.
- **CachyOS et « Performance » avec Secure Boot actif**, tous deux signés par la clé locale : l'ordinateur démarre sur ce noyau, la carte affiche, puis encore après une mise à jour du noyau et une du pilote. Série actuelle et série 580. En machine virtuelle le 29/12/2026, sans vraie carte : le noyau démarre et accepte le module.
- **Série 580** : noyau LTS et noyaux de l'archive essayés en machine virtuelle, Fedora 44, Secure Boot actif, le 29/12/2026. Reste, en machine virtuelle : une mise à jour de noyau avant puis après le démarrage sur un noyau de l'archive.

## Vrai matériel Intel

- Détection de la carte : `gpu-intel`, `gpu-intel-recent`, `gpu-intel-opencl`. Accélération vidéo.
- DaVinci Resolve avec une carte Intel seule : s'ouvre-t-il, et calcule-t-il ? Pixodrome le propose avec un avertissement.
- DaVinci Resolve avec une puce Intel et une carte AMD : la carte AMD dessine et calcule. L'OpenCL d'Intel est caché, essayé sans puce Intel seulement.
- **Convertisseur** : rien n'a été essayé avec une vraie carte Intel. Lancer `tests/containers/converter-card.sh --mesa none`, ou, avec le pilote vidéo d'Intel que Pixodrome installe, `tests/containers/converter-card-inside.sh --card h264,h265` sur le PC. À regarder :
  - aucune ligne `FAIL`, et qui a converti chaque format ; l'image juste pour toutes les tailles en AV1, que seules les cartes récentes écrivent ;
  - si `-rc_mode VBR` avec `-qmin` est accepté : sinon tout passe au processeur, et il faut un autre mode dans `of_card` ;
  - la qualité par VMAF, comme pour NVIDIA, avec `-qmin` 20 et 18 (H.264), 24 et 22 (H.265) ;
  - avec une carte Intel à côté de la puce du processeur : la carte est choisie.
- IOMMU et contrôle EAC ; l'IOMMU d'Intel n'est pas essayée non plus en machine virtuelle.

## Vrai PC AMD

- L'application complète, sur le PC du mainteneur, avec son accord ce jour-là.
- Un jeu protégé après une mise à jour du noyau (essai E de `recherche-eac-v2.md`), et avec une ancienne clé personnelle dans « db ». En machine virtuelle, les 15 conditions sont remplies avec cette clé ; ce qu'en pense EAC n'est pas connu.
- Accélération vidéo, Steam.
- Convertisseur avec une carte AMD RX 9000 : AMD dit qu'elle écrit l'AV1 en 1920 × 1080 sans bande noire ([source](recherche-convertisseur.md#carte-graphique)). La carte doit alors convertir ce format, et non le processeur, et `tests/containers/converter-card.sh` doit trouver l'image juste.
- DaVinci Resolve avec une ancienne carte que ROCm accepte (R9 285 à RX 5000) : seule une carte récente l'a fait calculer. La détection `gpu-amd-rocm` elle-même n'a été lue que sur un PC AMD, Fedora 45 GNOME.
- DaVinci Resolve dans une vraie session, ce que l'[essai du 01/01/2027](recherche-logiciels.md#davinci-resolve) (21.0.4, Fedora 45 KDE) n'a pas fait : GNOME ; la 21.2.2 ; la coupe et l'export à la souris ; rouvrir les projets après une réinstallation ; un PC qui n'a jamais eu de micro. Le son en retard d'un export débloqué : vient-il du blocage, ou du service de son relancé pendant l'export ?
- Mise à jour de DaVinci Resolve avec de vrais projets, dont une bibliothèque sur un autre disque : ils s'ouvrent ensuite. Fait en conteneur avec la bibliothèque par défaut ; l'autre disque, en machine virtuelle, avec de faux projets.
- DaVinci Resolve avec deux puces AMD, dans une vraie session où la petite affiche par défaut : la plus puissante dessine et calcule. Fait en conteneur ; dans une vraie session, seulement avec la plus puissante par défaut.
- `ntsync` : module chargé dès l'application, puis au démarrage suivant, avec les noyaux Fedora et CachyOS.

## Vrai firmware et vrai clavier

- `/boot` plein pendant la mise à jour d'un noyau CachyOS, avec l'entrée EAC : l'ancien noyau démarre. Fait en machine virtuelle seulement (essai W).
- Setup Mode, préparation, puis retour aux clés d'usine avec le nom de ce choix chez chaque marque : la clé MOK est gardée, et l'ordinateur démarre. Fait en machine virtuelle seulement (essai AA).
- Écran MOK avec un vrai clavier AZERTY.
- Noyau CachyOS avec la clé locale, écran MOK manqué puis confirmé : fait en machine virtuelle seulement (essai V).
- Revenir aux jeux protégés depuis la clé locale, avec et sans carte NVIDIA : « Delete MOK » manqué, puis confirmé. Fait en machine virtuelle seulement (essai Y).
- Variables du firmware pleines ; dbx rétablie par `fwupd`.

## Ordinateur portable

- Vraie batterie, vrai partage de connexion : simulés dans l'essai U.
- Mise en veille, extinction et fermeture de l'écran refusées pendant une application, et ce que GNOME et KDE affichent alors. Le refus de logind est vérifié en conteneur.

## Tout vrai PC

- Disque chiffré (LUKS).
- Fedora 44.
- Mise à jour du firmware d'un vrai appareil, coupure de courant pendant une mise à jour.
- DisplayLink ou carte de capture, dans le contrôle EAC.
- Caméra virtuelle d'OBS Studio : dans une application de visioconférence, et avec une vraie carte NVIDIA. En machine virtuelle, Chromium la voit ; Firefox, pas sans un geste de plus ([`recherche-logiciels.md`](recherche-logiciels.md#obs-studio), 31/12/2026).
- OBS Studio : la capture directe d'un jeu lancé par Steam, avec la ligne que donne Pixodrome.
- OBS Studio avec GStreamerVaapi, dans une vraie session, avec une carte AMD, Intel ou NVIDIA : il devrait s'ouvrir et enregistrer. Le plantage vu en conteneur vient du conteneur ; en machine virtuelle, aucun encodeur VAAPI ne met ce code à l'épreuve ([`recherche-logiciels.md`](recherche-logiciels.md#obs-studio), 31/12/2026).
- Lanceur d'Epic Games, une fois un jeu protégé installé : le nom du service d'Easy Anti-Cheat (`systemctl list-unit-files '*nti*heat*'`), dont le bilan de la désinstallation dépend. Un jeu installé ailleurs que dans `~/Games` est-il montré avant elle ?

## Possible sans autre matériel

En machine virtuelle ou en conteneur :

- Le vrai lanceur d'Epic Games, une fois connecté à un compte : la connexion par le navigateur, un lien qui lance un jeu, les raccourcis de ses jeux. Fait jusqu'à l'écran de connexion ([essai AF](essai-machine-virtuelle.md#af-logiciels), 31/12/2026).
- Le lanceur d'Epic Games après sa propre mise à jour : même nom, même place, mêmes droits, entrée de menu qui marche, toujours vu comme installé. Il faut un compte connecté, et une version plus récente que la 0.139.0.
- Une étape qui échoue après avoir enregistré sa demande de clé, sans rien d'autre qui attende un redémarrage : Pixodrome s'en souvient, prévient de l'écran MOK et applique avant les mises à jour. Vu sur l'ordinateur simulé seulement (31/12/2026, PR nº 198).
- Un code MOK incertain, ou une mise à jour déjà programmée, alors qu'une demande de clé attend : ce que dit Pixodrome n'est vu que sur l'ordinateur simulé (31/12/2026). Le reste est [vérifié en machine virtuelle](resultats-machine-virtuelle.md#tableau).
- Par SSH, une clé demandée avant des mises à jour, sur Fedora 45 : fait sur Fedora 44 seulement (essai AE, étape 10).
- GNOME ou KDE ouvert, mais **un autre utilisateur** devant l'écran, ou l'écran de connexion : `apply` par SSH, puis redémarrer. Le bureau peut alors demander un mot de passe, qui ne se verrait pas. Rien d'essayé.
- GNOME **et** KDE installés sur la même machine, par SSH et en console : vu en conteneur et sur l'ordinateur simulé seulement.
- Un bureau ouvert depuis un autre ordinateur (Bureau à distance) : si logind le dit `Remote`.
- Choix retenus sans question avant le redémarrage pour une mise à jour de Discover (essai Q, étape 2), puis repris. Fait en conteneur seulement ; pour nos mises à jour, vu en machine virtuelle le 31/12/2026.
- « Performance » à la place d'un autre pilote, Secure Boot actif : manquer l'écran MOK, retrouver le même pilote, puis confirmer la clé et finir avec `apply --resume`.
- Q, étapes 3 et 4, jusqu'au bout sur les deux versions de Fedora.
- Sur KDE : un échec de la mise à jour de Discover au redémarrage, puis Pixodrome.
- Montée de version (AC, AD) : « Performance » après un vrai redémarrage ; un dépôt tiers absent pendant une montée par GNOME Software ou Discover ; la série 580 et un noyau gardé ; une montée qui échoue au redémarrage. Vers Fedora 46 : à refaire dès que Pixodrome l'accepte.
- Une mise à jour complète de Fedora avec un vrai paquet remplacé par un autre nom : fait seulement avec de petits paquets, en conteneur.
- Le module NVIDIA compilé d'avance, avec trois noyaux déjà installés par de vrais paquets, et avec les paquets 32 bits du pilote.
- La recherche des mises à jour sur une connexion lente.
- Lecture sans root de clés MOK ajoutées, sur Fedora 44.
- Installation de `kde-connect` : déjà présent dans les machines KDE.
- Mise à jour du RPM pendant une application, ou depuis un dépôt. Le paquet n'est pas signé.
- `pixodrome-nouveau.service` avec le pilote signé et avec la série 580.
- Où vont les messages des crochets de noyau : lu seulement dans la source de DNF.
- Les codes de `skopeo inspect` sur Fedora 44 (1.22.4).
- `pixodrome-driver-key rebuild` et `rebuild-local` avec la série 580.
- Quitter une ancienne clé personnelle par le retour aux clés d'usine : la clé a seulement été retirée de « db » à la main.
- En Setup Mode, avec une carte NVIDIA (essai N), et avec une ancienne clé personnelle : vus en conteneur seulement depuis le 29/12/2026.
- Le module NVIDIA abîmé par un `/tmp` trop petit, expliqué puis réparé par Pixodrome : vu en conteneur seulement (30/12/2026).
- Clé locale : GCC sur Fedora 44, LTS sur Fedora 45 ; une mise à jour du noyau CachyOS par DNF avec le module NVIDIA.
- Le verrou du noyau (`versionlock`) avec le temps, et la nouvelle tentative après le trousseau RPM occupé : simulés seulement.

Sur l'ordinateur simulé seulement : processeur x86-64-v2, système sans Btrfs, disque plein pour les journaux, DaVinci Helper présent.
