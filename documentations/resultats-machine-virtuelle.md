# Résultats des essais en machine virtuelle

Les preuves : quel essai a réussi, à quelle date, avec quel code. À lire pour savoir si un comportement a déjà été vu, ou pour noter un nouveau résultat. Les étapes sont dans [`essai-machine-virtuelle.md`](essai-machine-virtuelle.md) ; ce qui n'est pas encore vérifié est dans [`reste-a-verifier.md`](reste-a-verifier.md).

- Un résultat ne vaut que pour le commit indiqué. Aucun essai n'a été refait en entier après les petites corrections qui l'ont suivi.
- La version de Fedora est le premier nombre du nom de la machine.
- « Par Claude » : touches envoyées à la fenêtre de la machine, dans une vraie session, et captures de son écran. Sinon, essai du mainteneur.
- Les défauts cités sont corrigés depuis, sauf mention contraire.

## Tableau

| Essai | Date | Code | Résultat |
|---|---|---|---|
| A à F | 25/12/2026 | 83a4ca8, avec la correction de l'enrôlement de la clé personnelle, validée ensuite | OK, première version |
| A | 25/12/2026 | 0a98986 | Deux échecs au second passage, `kernel-cachyos-signing` et `cachyos-settings`, réussis en relançant |
| A | 25/12/2026 | 15c595c | `kernel-cachyos-signing` encore noté en échec alors que le noyau était signé : `mokutil` montrait à root les clés du démarrage |
| A | 25/12/2026 | 9d1e733 | OK, essai complet. Avant le redémarrage, `mokutil` ne montrait toujours pas la clé à root, et le nouveau contrôle la trouvait |
| A | 27/12/2026 | a6ded5c | Étapes 3, 5 et 6 OK, par Claude : clé, noyau CachyOS 7.4.0-5 et signature en un passage. L'entrée EAC remplit aussi les 15 conditions avec la clé personnelle dans « db », et le contrôle le signale |
| B | 25/12/2026 | 9d1e733 | OK : 29 modifications en un passage, Secure Boot actif, noyau CachyOS signé et démarré |
| B | 27/12/2026 | a6ded5c | Étapes 1 à 3 OK, par Claude : 30 modifications avec `c` |
| C | 27/12/2026 | 3982813 | OK, par Claude : 32 modifications en un passage. Lisibilité sur fond clair et sombre confirmée par le mainteneur sur les captures. Deux défauts : Secure Boot proposé alors que ce firmware ne l'a pas, et lignes coupées au milieu des mots |
| D | 27/12/2026 | 5fcff08 | OK, par Claude. `Ctrl+C` pendant l'installation du noyau CachyOS : 5 modifications appliquées, 22 non commencées, redémarrage déconseillé. Reprise : les 22 seulement |
| E | 27/12/2026 | 41db419 | OK, par Claude : 23 modifications, code accepté, clé enrôlée. Demande perdue avec « Continue boot » : la même commande la refait, avec un nouveau code |
| F | 27/12/2026 | 41db419 | OK, par Claude, avec `--add extension-manager --add refine` : 36 modifications, `lact` 0.10.2 seul et actif, aussi après le redémarrage |
| G | 26/12/2026 | 9d1e733 | OK avec `45-gnome-secure-boot` |
| G | 27/12/2026 | 103fa09 | OK avec `44-kde-secure-boot`, par Claude |
| H | 26/12/2026 | 9d1e733 | OK avec `45-gnome-secure-boot` |
| H | 27/12/2026 | 103fa09 | OK avec `44-kde-secure-boot`, par Claude : 27 modifications, précaution refusée puis acceptée. La barre de progression de Flatpak remplissait l'écran |
| I | 26/12/2026 | 3c81c35 | Trois défauts : clé d'Universal Blue notée en échec alors que la demande était enregistrée ; noyau CachyOS remis par défaut en relançant sans redémarrer ; mise à jour de « Protected Games » notée « non vérifiable » |
| I | 26 et 27/12/2026 | e33148f | OK, dont l'étape de la clé avec la première correction seulement. Module `nvidia` 620.85.02 signé « ublue kernel », noyau 7.3.11-300. Les deux dernières corrections n'ont pas été mises à l'épreuve : la situation ne s'est pas reproduite |
| J | 26/12/2026 | 9d1e733 | OK avec `45-gnome-secure-boot`, étape 7 comprise |
| J | 27/12/2026 | 103fa09, plus `flatpak install --noninteractive` | OK avec `44-kde-secure-boot`, par Claude, étape 7 comprise. Le menu de démarrage vient seul 24 à 27 secondes après la sortie du firmware |
| J | 27/12/2026 | d5749da | Étapes 1 à 3 et 7 OK avec `45-gnome-secure-boot`, par Claude, sans `dnf upgrade` à l'étape 1 |
| K | 27/12/2026 | d890391 | Échec, par Claude : l'entrée EAC ne démarrait pas. GRUB s'arrête à la première ligne vide d'une entrée, et les options venaient après. Elle était aussi en tête du menu |
| K | 27/12/2026 | a6ded5c | OK, par Claude, noyau 7.3.11-300 : 28 modifications, puis l'entrée refaite par le RPM corrigé |
| L | 27/12/2026 | a6ded5c | Étapes 3 à 6 OK, par Claude. À l'étape 1, le contrôle disait que l'entrée EAC laissait l'option de côté, sans issue |
| L | 27/12/2026 | 01c2ecd | Étapes 1 et 2 OK, par Claude |
| M | 27/12/2026 | a6ded5c | OK, par Claude, noyau 7.3.11-200 : 28 modifications |
| N | 27/12/2026 | d5749da | OK, par Claude, sauf l'entrée EAC avec le pilote installé, non essayée. Pilote 620.85.02 signé « ublue kernel » |
| O | 27/12/2026 | branche `review-fixes`, avant son premier commit | OK sur Fedora 44 et 45, par Claude, noyaux 7.3.11-200 et 7.3.11-300, `tuned` 2.29.0-1. L'entrée est posée avec le script du RPM, pas avec `apply`. Sur Fedora 45, un redémarrage à chaud sur l'entrée habituelle s'est arrêté une fois sur « Booting », avant le noyau |
| P | 27/12/2026 | branche `spec-89-ticket-93`, avant sa fusion | OK, par Claude. Étapes 1 à 3 sur Fedora 45, GNOME et KDE ; étape 4 en annulant dans GNOME et en acceptant dans KDE ; étape 5 sous GNOME. Sur Fedora 44, GNOME seulement, sans document ouvert |
| P | 28/12/2026 | branche `spec-89-ticket-105`, avant sa fusion | OK sur Fedora 44 KDE, par Claude : étapes 1 et 3 avec `44-kde-secure-boot`, étape 2 avec `44-kde-off`. Défaut : après `Ctrl+C` pendant l'attente, puis annulation, `RebootToFirmwareSetup` restait à `b true` |
| P | 28/12/2026 | branche `spec-89-review-fixes`, avant sa fusion | Cette correction OK avec `45-kde-secure-boot`, par Claude : `RebootToFirmwareSetup` repasse à `b false`, et KDE redémarre après deux minutes sans ouvrir le firmware. Konsole fermée pendant l'attente : le firmware s'ouvre |
| Q | 28/12/2026 | branche `spec-89-ticket-100`, avant sa fusion | OK, par Claude. Étapes 1 et 2 sur Fedora 44 et 45 ; étape 3 jusqu'à la préparation sur les deux, jusqu'à l'application sur Fedora 45 ; étape 4 sur Fedora 44. Défaut : la première recherche croyait le système à jour, à cause des listes de root |
| R | 28/12/2026 | branche `spec-89-ticket-105`, avant sa fusion | OK, par Claude, sur les quatre machines, `dnf5` 5.4.10.0-1 : 31 modifications avec GNOME, 26 avec KDE. Noyaux 6.19.10-300 vers 7.3.11-200 (Fedora 44), 7.2.11-300 vers 7.3.11-300 (Fedora 45), puis CachyOS 7.4.0-5. Faite avec T sur `45-gnome-off`, avec S sur `45-kde-off`. Étape 4 sur `44-gnome-off` et `45-kde-off`. Défaut : le texte ne nommait pas le paquet en cause ; corrigé et revu, puis simplifié et essayé en conteneur |
| S | 28/12/2026 | branche `spec-89-ticket-105`, avant sa fusion | OK, par Claude |
| T | 28/12/2026 | branche `spec-89-ticket-105`, avant sa fusion | OK, par Claude : pilote 620.73.04 vers 620.85.02. Arrêt en huit secondes au plus, 279 Mo dans `/tmp` avant, 8 Ko après. `akmods.service` : 477 ms au premier démarrage |
| U | 28/12/2026 | branche `spec-89-ticket-105`, avant sa fusion | OK, par Claude : noyau 7.3.11-200 retenu, puis construit et installé à la mise à jour suivante. 33 modifications appliquées avec le noyau retenu |
| V | 29/12/2026 | branche `spec-135-ticket-149` (16b211c) | OK sur `45-gnome-secure-boot`, par Claude, variante LTO 7.4.0-5. Premier passage : la clé seule. Écran MOK manqué (« Continue boot ») : Fedora 7.3.11-300 démarre, aucune clé enrôlée, `apply --resume` donne un nouveau code. Écran confirmé, `apply --resume` : noyau installé, signé, par défaut ; il démarre avec Secure Boot actif. `lockdown` : `none` avec CachyOS, `integrity` avec Fedora |
| W | 29/12/2026 | le même | OK sur la même machine. 7.4.0-4, encore dans le dépôt, installé par `dnf install` : signé par le crochet, démarre. `dnf upgrade` seul vers 7.4.0-5 : signé, par défaut, démarre |
| X | 29/12/2026 | le même | OK sur la même machine, fausse carte NVIDIA, CachyOS et clé déjà là, un seul passage : pilote 620.85.02 et noyau GCC 7.4.0-5. Module compilé pour LTO, GCC, puis Fedora 7.3.11-300 (à son démarrage). Les trois noyaux l'acceptent (« No NVIDIA GPU found », sans refus de clé), et refusent le même module sans signature ou signé par une autre clé. Rien ne dit que la carte affiche |
| Y | 29/12/2026 | branche `spec-135-ticket-149` (244fddf) | OK sur la même machine, avec la fausse carte, depuis CachyOS et « Performance ». `--add nvidia-signed` : quatre modifications, dans l'ordre prévu. Écran manqué : Fedora démarre, la clé locale reste, mais le pilote signé est refusé tant que la clé d'Universal Blue n'est pas confirmée. `apply --resume`, puis « Enroll MOK » et « Delete MOK » avec le même code, dans les menus que le texte décrit : le certificat n'est plus dans `MokListRT`, le module d'Universal Blue est accepté, GRUB refuse CachyOS (« bad shim signature ») et son menu ramène à Fedora. L'entrée EAC vient au passage suivant et remplit les 15 conditions |
| W | 29/12/2026 | le même | `/boot` plein, OK. Plein avant la mise à jour : RPM refuse toute la transaction (« nécessite 95MB d'espace supplémentaire »), rien ne change. Rempli entre la copie du noyau et sa signature, par un crochet d'essai : DNF réussit, le noyau reste celui du paquet, sans signature, l'ancien garde la place par défaut et démarre. Une fois la place libérée, `apply` le signe et le met par défaut |
| Z | 29/12/2026 | le même | Clé recréée par `akmods` (`kmodgenca -a -f`), OK. Le noyau réinstallé ensuite par DNF reste sans signature, et l'ancien, signé par la clé d'avant, démarre par défaut. Le premier `apply` est refusé sans rien changer, car le plan croyait encore l'ancienne copie ; le suivant dit `replaced`. Nouvelle clé confirmée, noyaux signés, démarrage. L'ancien noyau garde ses deux signatures |
| Y | 29/12/2026 | le même | OK sans carte, avec les deux clés enrôlées : `--add akmods-key-removal` met Fedora par défaut et demande la suppression des deux. Écran manqué : Fedora démarre, les clés restent. Confirmé : elles ne sont plus dans la liste de `shim`, Fedora démarre, l'entrée EAC est proposée |
| Y | 29/12/2026 | branche `spec-135-ticket-149`, corrigée | Clé dans « db » et dans la liste de `shim` à la fois. Défaut : `mokutil` nomme « db » d'abord, et Pixodrome disait la clé « not enrolled », donc jamais supprimable. Corrigé dans `pixodrome-mok`, `pixodrome-local-key-removal` et `pixodrome-nvidia-signed`, puis revu : elle quitte la liste de `shim`, reste dans « db », et seules les options de l'entrée EAC manquent ensuite au contrôle |
| Z | 29/12/2026 | le même | Clé seulement dans « db », OK. Le noyau CachyOS démarre et refuse son module. `--add secure-boot-mok` renouvelle le certificat ; une fois confirmé, le module compilé avant se charge sans être recompilé, et CachyOS démarre |
| Z | 29/12/2026 | branche `spec-135-ticket-149`, corrigée | Ancienne clé personnelle, OK sur `45-gnome-secure-boot`, par Claude : créée en Setup Mode par `secure-boot-key`, 36 modifications, CachyOS 7.4.0-5 démarre. Clé locale demandée, écran manqué puis confirmé : CachyOS démarre chaque fois. Il reçoit la seconde signature, et le plan dit alors que rien n'a plus besoin de l'ancienne clé. Retirée de « db » dans le firmware (« Delete Signature », à la place d'un retour aux clés d'usine, que ce firmware ne sait pas faire) : CachyOS démarre encore, et le reste disparaît du plan |
| Z | 29/12/2026 | le même | Clé enrôlée hors de Pixodrome (`kmodgenca -a`, puis `mokutil --import` à la main), OK sur `44-kde-secure-boot`, par Claude. Le plan la réutilise sans rien demander sur l'écran MOK : après « Secure Boot accepts the key made on this computer », le second passage se fait sans redémarrer. Noyau LTS 6.18.70 signé, démarre avec Secure Boot |
| X | 29/12/2026 | le même | OK sur la même machine, fausse carte de la série 580, pilote 580.196.11. Le module d'`akmods` est accepté par le LTS 6.18.70 et par le noyau 7.2.15-200 des archives de Fedora ; le même module sans signature, ou signé par une autre clé, est refusé. LTS sans module : `akmods` le compile au démarrage suivant, puis il reprend la place par défaut |
| X | 29/12/2026 | le même | Vrais noyaux des archives de Fedora, 7.1.13-200 et 7.2.15-200, installés par Pixodrome car le pilote 580 ne se compilait pas pour 7.3.11 : ils démarrent avec Secure Boot, verrouillage `integrity`. `/boot`, 2 Go : 700 Mio pris par six noyaux et l'image de secours |
| X | 29/12/2026 | le même | Défaut ancien, corrigé ensuite (ticket nº 162, essayé en conteneur). Machine de 6 Go, `/tmp` de 2,9 Go : la compilation du pilote 580 le remplit, `strip` tronque `nvidia.ko` et `akmods` dit « Successful ». Pixodrome installe ce module illisible, attend dix minutes, puis dit l'échec et déconseille de redémarrer. `akmods` croit ensuite ce module à jour et ne le refait pas : il a fallu agrandir `/tmp` et retirer à la main les paquets `kmod-nvidia-580xx-*` tronqués. La machine démarre à chaque étape |
| Z | 29/12/2026 | branche `spec-135-ticket-149`, corrigée | Secure Boot activé après coup, à la main, OK sur `44-kde-secure-boot`, par Claude : CachyOS LTO 7.4.0-5 installé Secure Boot éteint, sans clé, démarre. Secure Boot allumé dans le firmware : GRUB refuse ce noyau (« bad shim signature »), puis son menu permet Fedora 7.3.11-200. Le plan par défaut remet Fedora par défaut. `--add kernel-cachyos-lto` : clé demandée et Fedora par défaut, puis après l'écran MOK, `--resume` signe le noyau déjà là, qui démarre |
| Z | 29/12/2026 | le même | Secure Boot activé après coup, par Pixodrome (réponse `c`), OK sur la même machine : Fedora mis par défaut avant de redémarrer dans le firmware. Secure Boot allumé, Fedora démarre sans passer par le menu |
| AA | 29/12/2026 | branche `spec-135-ticket-151` (0431224) | OK sur `45-gnome-secure-boot`, par Claude, noyaux 7.3.11-300 et CachyOS LTO 7.4.0-5, `shim` 16.1-7. Les modifications sans lien avec le démarrage étaient refusées, pour aller plus vite. En Setup Mode, le noyau CachyOS non signé démarre ; Fedora repasse par défaut, seul le redémarrage normal est proposé, puis les clés d'usine sont conseillées. PK remise à cette étape aussi : Fedora démarre seule, avec le noyau CachyOS non signé à côté. De nouveau en Setup Mode : clé locale demandée, confirmée à l'écran MOK, noyau signé et par défaut, clés d'usine conseillées seulement après son démarrage. PK remise : Secure Boot actif, CachyOS démarre seul, la clé locale est toujours là |

## Démarrages figés

Jusqu'au 28/12/2026, les machines se figeaient parfois au démarrage ([ticket nº 109](https://github.com/Chevek/pixodrome/issues/109)). Pixodrome n'y est pour rien : c'étaient des Fedora neuves. Cause établie sur une machine figée :

1. `systemd` interroge le terminal du démarrage, par exemple sur sa taille, et le terminal répond.
2. Plymouth, prévenu que des caractères arrivent, les lit sans délai limite. Si `systemd` les a déjà lus, il attend sans fin.
3. Plymouth détourne `/dev/console` et ne la vide plus : `systemd` se bloque en y écrivant, et tout s'arrête.

Preuve : `plymouthd` est arrêté dans `n_tty_read` sur `/dev/ttyS0`, le processus 1 dans `n_tty_write`, et un seul caractère envoyé à ce terminal réveille la machine. Défaut connu de Plymouth ; sa correction n'était pas acceptée le 28/12/2026 ([MR 523](https://gitlab.freedesktop.org/plymouth/plymouth/-/merge_requests/523)).

L'installateur recopiait son `console=ttyS0` dans le système installé, sans `rhgb quiet`, et QEMU répond sur ce port comme un vrai terminal. `machine.sh update`, appelé par `install`, donne maintenant à ces machines le démarrage d'une Fedora installée normalement.

Démarrages comptés le 28/12/2026, `machine.sh start --hidden`, 3 Go par machine, Fedora 44 et 45, noyaux 7.3.11-200 et 7.3.11-300 :

| Démarrage | Nombre | Figés |
|---|---|---|
| Ancien : `console=ttyS0`, sans `rhgb quiet` | 67 | 5 |
| Ancien, avec `-serial null` : QEMU ne répond plus | 40 | 0 |
| Sans `console=ttyS0`, ni `rhgb quiet` | 84 | 0 |
| Corrigé : `rhgb quiet`, sans `console=ttyS0` | 278 | 0 |

- Avec une console de secours sur `hvc0`, sans `console=ttyS0` ni `rhgb quiet`, trois blocages de plus sur Fedora 44. Pour celui qui a été examiné, Plymouth attendait sur `/dev/tty1`. Cette console peut en être la cause.
- Sur un vrai PC, avec `rhgb quiet` et sans port série, Plymouth ne lit pas ce terminal (lu dans les sources, 24.004.60 et 26.134.222) : le risque semble très faible, mais il n'est pas exclu.
- L'arrêt **avant** le noyau, noté à l'essai O, est un autre problème. Il n'est ni expliqué, ni revenu.
