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

## Correctif des modules signés (ticket 101)

Le noyau CachyOS du COPR refuse un module signé par une clé de la base « db », ce que Fedora accepte grâce à un correctif maison. Deux utilisateurs ont confirmé que ce correctif règle le problème (19 et 20/12/2026). Il n'est pas encore dans le COPR officiel : CachyOS avec NVIDIA et Secure Boot reste donc exclu du catalogue. Quand il arrive, retirer `when_none = ["secure-boot"]` de `kernel-cachyos-gcc` et `nvidia-with-secure-boot` de `kernel-cachyos-lts`, et ajouter ces noyaux à `kernel-cachyos-signing`.

## NVIDIA et EAC v2

RPM Fusion et Terra livrent un `akmod`, compilé et signé sur la machine : la clé est inconnue d'Epic. Le paquet `kmod-nvidia` de RPM Fusion est vide. Son mainteneur ne souhaite pas fournir de modules signés.

Universal Blue publie des modules signés par sa clé, dans des images OCI. Constaté sur les images `main-45` du 24/12/2026 :

- `akmods-nvidia-open` : pilote 620.85.02 (GTX 16 et plus) ; `akmods-nvidia-lts` : 580.196.11 (GTX 900 et 10).
- Chacune contient le module, le pilote complet et le noyau Fedora correspondant (7.3.10-300.fc45).
- Tous les modules sont signés « ublue kernel », avec le numéro de série du certificat `KSIGN_20240711`.
- La signature de l'image se vérifie avec `cosign.pub`. C'est indispensable : le RPM du module n'est pas signé.
- `nvidia-driver-selinux` manque dans l'image `open` : il vient de Terra.

Module, pilote et noyau doivent correspondre : `system/pixodrome-nvidia-signed` les installe ensemble et les verrouille avec `dnf versionlock`. Le noyau Fedora n'est donc plus mis à jour par DNF seul : l'application doit lancer `check` régulièrement et proposer `update`.

NV Guardian (GPL-3.0, KDE, Fedora 45) fait un travail proche. Aucun code n'en a été repris.

## L'entrée EAC suit le noyau

`system/97-pixodrome-eac.install` s'exécute à chaque ajout ou retrait de noyau et fait pointer l'entrée vers le noyau Fedora le plus récent. Avec le pilote signé, il n'accepte qu'un noyau qui possède le module d'Universal Blue. `tests/eac-entry.sh` le vérifie dans une fausse racine. Le nom de fichier commence par des zéros pour que GRUB place l'entrée en dernier et ne la choisisse pas par défaut.

Ne pas utiliser `grubby --remove-kernel` pour cette entrée : il retire toutes les entrées du même noyau.

## LTO ou GCC

Les deux recettes du COPR ne diffèrent que par l'option LTO. Phoronix (Linux 6.19) : peu de changement sur la plupart des 163 tests, environ 6 % sur une vingtaine. Aucune mesure trouvée en jeu. LTO pour AMD et Intel ; GCC pour NVIDIA, dont le module devrait sinon être compilé avec Clang.

## À tester

- L'entrée EAC dans un vrai jeu, puis après une vraie mise à jour du noyau.
- Le pilote signé sur de vraies cartes, en 620 et en 580.
- Le verrouillage du noyau, y compris après un échec d'installation.
- L'enrôlement en Setup Mode sur plusieurs firmwares. Le wiki CachyOS signale des échecs avec `--firmware-builtin` sur des cartes ASUS et Gigabyte.
- L'ordre des crochets `kernel-install` : la signature doit suivre la copie du noyau dans `/boot`.

## Sources

- https://onlineservices.epicgames.com/news/introducing-easy-anti-cheat-linux-v2
- https://github.com/CachyOS/copr-linux-cachyos et son ticket 101
- https://wiki.cachyos.org/configuration/easy_anti_cheat/
- https://github.com/ublue-os/akmods
- https://discussion.fedoraproject.org/t/204992
- https://www.phoronix.com/review/linux-kernel-llvm-clang-lto
