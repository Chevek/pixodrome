# Noyau, Secure Boot et Easy Anti-Cheat v2

État au 24/12/2026. « Constaté » : vérifié sur les fichiers ou par simulation. Aucun démarrage ni jeu n'a encore été essayé par le projet.

## Ce qui démarre, ce qui joue

| Noyau | Secure Boot | EAC v2 |
|---|---|---|
| Fedora | Signé d'origine | Oui, par l'entrée EAC |
| CachyOS, signé avec la clé personnelle | Oui | Non |
| CachyOS, non signé | Non | Non |
| Fedora + module NVIDIA compilé localement (RPM Fusion, Terra) | Oui | Non |
| Fedora + module NVIDIA signé par Universal Blue | Oui, avec sa clé en MOK | Oui, selon des utilisateurs |

## Exigences d'EAC v2

Noyau et modules signés par une clé reconnue, TPM 2.0, Secure Boot, démarrage mesuré, IOMMU sans passthrough, lockdown *integrity*, kexec désactivé, LSM BPF. « Fedora Secure Boot CA » et « Universal Blue » sont dans la liste d'Epic. Sans ces conditions, le jeu affiche une erreur ; Epic annonce qu'il n'y a pas de bannissement.

- Constaté sur Fedora 45 : BPF est déjà dans `CONFIG_LSM` et GRUB est signé par Fedora.
- Ne pas copier le `lsm=` du wiki CachyOS : sa liste omet SELinux.
- Ne jamais ajouter de signature au noyau Fedora. Le paquet `sbctl` de Terra le ferait (crochet `91-sbctl.install` et déclencheur RPM) : il est retiré après l'enrôlement.

## Ce que le moteur lit sans root

Vérifié le 24/12/2026 sur Fedora 45 (noyau 7.3.9-300.fc45, AMD, UEFI, Secure Boot inactif), avec `pixodrome-cli plan` lancé sans root. À confirmer sur Fedora 44, sur Intel et avec Secure Boot actif.

| Détection | Source |
|---|---|
| UEFI | `/sys/firmware/efi` |
| Secure Boot | `SecureBoot`, `SetupMode` et `MokSBStateRT` dans `/sys/firmware/efi/efivars`, avec la même règle que le noyau (`efi_get_secureboot`) |
| Setup Mode | `SetupMode`, même dossier : 1 pour oui. Sans cette variable, non si `SecureBoot` manque aussi (firmware sans Secure Boot), sinon indéterminé |
| Clés MOK | `MokListRT`, `MokListRT1`… dans le même dossier ; la copie de `/sys/firmware/efi/mok-variables` n'est lisible que par root |
| TPM 2.0 | `/sys/class/tpm/tpm*/tpm_version_major` |
| IOMMU | `/sys/class/iommu`, sinon la table `DMAR` dans `/sys/firmware/acpi/tables` (son nom suffit) |
| Niveau x86-64 | `flags` de `/proc/cpuinfo` ; LZCNT y est nommé `abm` et SSE3 `pni` |
| Btrfs | `/proc/self/mounts` |

- Le noyau Fedora 45 laisse l'IOMMU d'Intel inactive (`CONFIG_INTEL_IOMMU_DEFAULT_ON` absent). L'entrée EAC l'active avec `intel_iommu=on` : la détection répond donc oui dès que le firmware l'annonce.
- Shim découpe une liste de clés trop longue en plusieurs variables : toutes sont lues.
- Une empreinte de programme enrôlée (sans certificat) compte comme une clé inconnue, par prudence.

### Empreintes des clés reconnues

SHA-256 du certificat DER, comparées par le moteur :

| Clé | Empreinte | Source |
|---|---|---|
| Fedora Secure Boot CA 20200709 | `a3b384810d48f1666d5df01c0684c5f5325b57ef5dee5223d9bf66aeefef332e` | Extraite le 24/12/2026 de `shimx64.efi`, paquets signés `shim-x64` 16.1-5 (Fedora 44) et 16.1-7 (Fedora 44 et 45). `openssl verify` confirme qu'elle a émis le certificat qui signe le noyau 7.3.9-300.fc45. |
| Universal Blue, `KSIGN_20240711` | `4e5c68474cb133fd8984d9599762cece9100c3e6cd8a9709aeaabd85dd9e70d1` | `system/keys/ublue-secure-boot.der` |

Shim ajoute lui-même la clé de Fedora à `MokListRT` : elle y figure même si l'utilisateur n'a rien enrôlé.

## Enrôler la clé personnelle en Setup Mode

**Non essayé sur un vrai firmware**, ni en machine virtuelle : aucune clé n'a été enrôlée. Les plans ci-dessous sont testés sur machine simulée (25/12/2026). Le même jour, sur un vrai PC en Setup Mode (Fedora 45), la détection a répondu oui sans root et le plan nº 2 s'est affiché, sans rien exécuter.

`sbctl enroll-keys` exige le Setup Mode, et le noyau considère alors Secure Boot comme inactif. Le plan suit donc deux passages :

1. Secure Boot actif, hors Setup Mode, clé absente : la clé et ce qui en dépend et reste à faire (noyau CachyOS, signature, réglages) sont mis de côté, le reste est appliqué. Le plan explique l'étape : garder ses clés de récupération BitLocker et LUKS, redémarrer dans les réglages du firmware (`systemctl reboot --firmware-setup`), y choisir le Setup Mode ou effacer les clés, puis relancer Pixodrome. Le nom de ce réglage varie selon les fabricants.
2. En Setup Mode : la clé, le noyau et sa signature sont retenus comme avec Secure Boot actif, et le plan rappelle de le réactiver. Ne pas restaurer alors les clés d'usine, ce qui effacerait la clé personnelle. À l'inverse, si le plan n'enrôle pas de clé, il faut les restaurer pour réactiver Secure Boot.

Une clé déjà dans la base « db » ne redemande pas le Setup Mode. Si sa vérification ne répond pas, elle est mise de côté : ses commandes échoueraient hors Setup Mode. Si le Setup Mode est indéterminé, ce qui en dépend est écarté, sans rien deviner. Pixodrome ne désactive jamais Secure Boot.

## Correctif des modules signés (ticket 101)

Le noyau CachyOS du COPR refuse un module signé par une clé de la base « db », ce que Fedora accepte grâce à un correctif maison. Deux utilisateurs ont confirmé que ce correctif règle le problème (19 et 20/12/2026). Il n'est pas encore dans le COPR officiel : CachyOS avec NVIDIA et Secure Boot reste donc exclu du catalogue. Quand il arrive, retirer `when_none = ["secure-boot", "setup-mode"]` de `kernel-cachyos-gcc` et `nvidia-with-secure-boot` de `kernel-cachyos-lts`, et ajouter ces noyaux à `kernel-cachyos-signing`.

## NVIDIA et EAC v2

RPM Fusion et Terra livrent un `akmod`, compilé et signé sur la machine : la clé est inconnue d'Epic. Le paquet `kmod-nvidia` de RPM Fusion est vide. Son mainteneur ne souhaite pas fournir de modules signés.

Universal Blue publie des modules signés par sa clé, dans des images OCI. Constaté sur les images `main-45` du 24/12/2026 :

- `akmods-nvidia-open` : pilote 620.85.02 (GTX 16 et plus) ; `akmods-nvidia-lts` : 580.196.11 (GTX 900 et 10).
- Chacune contient le module, le pilote complet et le noyau Fedora correspondant (7.3.10-300.fc45).
- Tous les modules sont signés « ublue kernel », avec le numéro de série du certificat `KSIGN_20240711`.
- La signature de l'image se vérifie avec `cosign.pub`. C'est indispensable : le RPM du module n'est pas signé.
- `nvidia-driver-selinux` manque dans l'image `open` : il vient de Terra.

Module, pilote et noyau doivent correspondre : `system/pixodrome-nvidia-signed` les installe en une seule transaction, qui retire aussi l'ancien pilote, et les verrouille avec `dnf versionlock`. Le noyau Fedora n'est donc plus mis à jour par DNF seul : l'application doit lancer `check` régulièrement et proposer `update`. Les verrous portent sur le noyau et les seuls paquets de l'image, dont le script note les noms ; `leave` les lève pour l'arrivée d'un autre pilote. Les deux exigent que le module du noyau noté à l'installation soit toujours signé « ublue kernel » : le fichier d'état survit à un changement de pilote.

NV Guardian (GPL-3.0, KDE, Fedora 45) fait un travail proche. Aucun code n'en a été repris.

### Garder la clé MOK en passant à « Performance »

Avec Secure Boot actif, une clé MOK inconnue et le pilote de RPM Fusion, le plan retient la clé MOK au lieu de la clé personnelle, qui demande le Setup Mode, sauf si cette clé est déjà dans le firmware. Les deux pilotes signent avec la même clé, `/etc/pki/akmods/certs/public_key.der` : vérifié en conteneur le 24/12/2026, sur Fedora 44 et 45, pour les remplacements réussis (voir `fedora.md`). Les commandes n'enrôlent la clé que si `mokutil --test-key` ne la dit pas « already enrolled » : essayé avec un faux `mokutil` seulement. Non vérifié sur une vraie carte ni avec Secure Boot actif.

Le plan la retient encore quand le pilote de Terra est déjà appliqué et que celui de RPM Fusion n'est plus là (testé sur machine simulée seulement).

La clé inconnue peut être une autre que celle d'`akmods` : la commande demande alors d'enrôler celle-ci, à confirmer au redémarrage.

### Supprimer une clé MOK et en enrôler une autre

Vérifié le 24/12/2026 en machine virtuelle : Fedora 45 (Cloud), noyau 7.2.11-300.fc45, `shim-x64` 16.1-7, `mokutil` 0.7.2-7, firmware OVMF avec Secure Boot actif, sans carte NVIDIA. Fedora 44 et un vrai firmware ne sont pas essayés.

**Un seul redémarrage suffit.** `mokutil --delete` (clé d'`akmods`) et `mokutil --import` (clé d'Universal Blue) enregistrent deux demandes indépendantes, chacune avec son mot de passe. Étapes de l'écran MOK, dont le texte est en anglais :

1. « Press any key to perform MOK management » : appuyer sur une touche dans les 10 secondes. Avec `mokutil --timeout -1`, que Pixodrome lance après chaque demande, cette étape disparaît (voir plus bas).
2. « Enroll MOK », « Continue », « Yes », mot de passe de l'enrôlement.
3. Le menu revient, avec « Reboot » présélectionné : **ne pas valider**, descendre sur « Delete MOK ».
4. « Continue », « Yes », mot de passe de la suppression.
5. « Reboot ».

| Confirmé | Clés enrôlées ensuite, en plus de celle de Fedora | Clé inconnue détectée |
|---|---|---|
| Rien (avant l'essai) | `akmods` | Oui |
| Les deux | Universal Blue | Non |
| L'enrôlement seul | `akmods` et Universal Blue | Oui |
| La suppression seule | Aucune | Non |
| Rien, compte à rebours écoulé | `akmods` | Oui |

- **Une demande non confirmée est perdue** : après le redémarrage, `mokutil --list-new` et `--list-delete` sont vides. Il faut la refaire.
- La suppression seule est le cas à craindre : aucune clé n'accepte plus le module d'Universal Blue, donc pas de pilote NVIDIA sous Secure Boot (déduit, non essayé). D'où l'enrôlement en premier.
- `mokutil --delete` d'une clé non enrôlée affiche « SKIP » mais **réussit** (code 0) : vérifier avant avec `--test-key`. Un fichier introuvable donne le code 255.
- `mokutil --test-key` rend 1 si la clé est enrôlée et 0 sinon : lire son texte, pas son code.
- `mokutil --timeout -1`, lancé après la demande, supprime le compte à rebours : le menu s'ouvre directement et attend. Vérifié dans la même machine virtuelle, menu encore ouvert après 14 secondes. D'après le code de shim, cela ne vaut que pour un démarrage (non essayé). Les commandes de Pixodrome le lancent après chaque demande, et seulement après ; s'il échoue, la demande reste valable (essayé avec un faux `mokutil`).
- `--revoke-delete` et `--revoke-import` annulent une demande avant le redémarrage.
- **Clavier à l'écran MOK : presque toujours en QWERTY américain**, quelle que soit la langue de Fedora. Lu dans le code le 24/12/2026, non essayé sur un vrai clavier AZERTY : shim 16.1 reprend les caractères du firmware, et celui d'EDK2 utilise la disposition américaine par défaut. Certains firmwares ont leur propre réglage (Lenovo). RPM Fusion et le README d'`akmods` avertissent aussi du QWERTY.
- Mot de passe conseillé : seulement des lettres parmi `b c d e f g h j k l n o p r s t u v x`, à la même place sur les dispositions par défaut de nos langues (calculé avec xkeyboard-config 2.48 ; ni bépo, ni Dvorak, ni turc F). À éviter : `a q z w m` (français), `y z` (allemand), `i` (turc), les chiffres (Maj en français) et le pavé numérique (souvent inactif).
- En russe, passer d'abord à une disposition latine : shim réduit chaque caractère à un octet, donc un mot de passe en cyrillique ou avec accents n'est jamais accepté.
- Rien ne s'affiche pendant la frappe, pas même des étoiles. Trois essais, de 1 à 256 caractères.

### Passer à « Protected Games » avec une clé MOK inconnue

Choisir ce pilote entraîne `akmods-key-removal`, après lui (voir l'ADR 0006). Sa commande :

- vérifie que le pilote signé est en place ; sinon, la clé d'`akmods` sert encore ;
- ne vise que `/etc/pki/akmods/certs/public_key.der`, et échoue si ce fichier manque ou si `mokutil --test-key` ne le dit pas « already enrolled » ;
- demande l'enrôlement avant la suppression, si le premier manque : une demande non confirmée est perdue. Pour recommencer, ajouter de nouveau le pilote.

Si une clé inconnue est enrôlée, `pixodrome-nvidia-signed check-mok` fait ces vérifications avant toute demande et tout téléchargement. Il lit les clés avec `mokutil --export`, et ne bloque rien s'il ne peut pas les lire.

Limites :

- Si la clé personnelle est déjà en place, `public_key.der` la désigne : la commande échoue, et une ancienne clé d'`akmods` enrôlée est à supprimer à la main.
- Si seule la suppression est confirmée, ou aucune des deux, le plan avertit que la clé d'Universal Blue manque et propose de la redemander (`universal-blue-key`). Il lit pour cela le texte de `mokutil --test-key`, sans root. Essayé avec un faux `mokutil` seulement.
- Les autres modules compilés sur la machine ne se chargent plus sous Secure Boot.

Essayé le 24/12/2026 en conteneur, sur Fedora 44 et 45, avec de faux `mokutil` et firmware : les demandes et leur ordre (voir `fedora.md`). L'écran MOK l'est en machine virtuelle, voir plus haut. **Non vérifié sur une vraie carte.**

## L'entrée EAC suit le noyau

`system/97-pixodrome-eac.install` s'exécute à chaque ajout ou retrait de noyau et fait pointer l'entrée vers le noyau Fedora le plus récent. Avec le pilote signé, il n'accepte qu'un noyau qui possède le module d'Universal Blue. `tests/eac-entry.sh` le vérifie dans une fausse racine. Le nom de fichier commence par des zéros pour que GRUB place l'entrée en dernier et ne la choisisse pas par défaut.

Ne pas utiliser `grubby --remove-kernel` pour cette entrée : il retire toutes les entrées du même noyau.

## LTO ou GCC

Les deux recettes du COPR ne diffèrent que par l'option LTO. Phoronix (Linux 6.19) : peu de changement sur la plupart des 163 tests, environ 6 % sur une vingtaine. Aucune mesure trouvée en jeu. LTO pour AMD et Intel ; GCC pour NVIDIA, dont le module devrait sinon être compilé avec Clang.

## À tester

- L'entrée EAC dans un vrai jeu, puis après une vraie mise à jour du noyau.
- Le pilote signé sur de vraies cartes, en 620 et en 580.
- Le verrouillage du noyau sur la durée. En conteneur, il suit un vrai changement de version, revient après un échec, et part avec le pilote (voir `fedora.md`).
- L'enrôlement en Setup Mode sur plusieurs firmwares. Le wiki CachyOS signale des échecs avec `--firmware-builtin` sur des cartes ASUS et Gigabyte.
- L'ordre des crochets `kernel-install` : la signature doit suivre la copie du noyau dans `/boot`.

## Sources

- Variables de shim : https://github.com/rhboot/shim/blob/main/mok.c
- Clavier de l'écran MOK : https://github.com/rhboot/shim/blob/16.1/MokManager.c, https://github.com/tianocore/edk2/blob/edk2-stable202411/MdeModulePkg/Bus/Usb/UsbKbDxe/KeyBoard.c et https://rpmfusion.org/Howto/Secure%20Boot
- Secure Boot vu par le noyau : `drivers/firmware/efi/libstub/secureboot.c`
- Niveaux x86-64 : https://gitlab.com/x86-psABIs/x86-64-ABI
- https://onlineservices.epicgames.com/news/introducing-easy-anti-cheat-linux-v2
- https://github.com/CachyOS/copr-linux-cachyos et son ticket 101
- https://wiki.cachyos.org/configuration/easy_anti_cheat/
- https://github.com/ublue-os/akmods
- https://discussion.fedoraproject.org/t/204992
- https://www.phoronix.com/review/linux-kernel-llvm-clang-lto
