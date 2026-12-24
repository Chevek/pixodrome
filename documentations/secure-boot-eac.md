# Noyau, Secure Boot et Easy Anti-Cheat v2

État au 24/12/2026. Rien ici n'a encore été exécuté par le projet.

## Ce qui démarre, ce qui joue

| Noyau | Secure Boot | EAC v2 |
|---|---|---|
| Fedora | Signé d'origine | Oui, par l'entrée EAC |
| CachyOS, signé avec la clé personnelle | Oui | Non |
| CachyOS, non signé | Non | Non |
| Fedora + module NVIDIA compilé localement | Oui | Non |

## Exigences d'EAC v2

Noyau et modules signés par une clé reconnue, TPM 2.0, Secure Boot, démarrage mesuré, IOMMU sans passthrough, lockdown *integrity*, kexec désactivé, LSM BPF. « Fedora Secure Boot CA » et « Universal Blue » sont dans la liste d'Epic. Sans ces conditions, le jeu affiche une erreur ; Epic annonce qu'il n'y a pas de bannissement.

- Constaté sur Fedora 45 : BPF est déjà dans `CONFIG_LSM` et GRUB est signé par Fedora.
- Ne pas copier le `lsm=` du wiki CachyOS : sa liste omet SELinux.
- Ne jamais ajouter de signature au noyau Fedora. Le paquet `sbctl` de Terra le ferait (crochet `91-sbctl.install` et déclencheur RPM) : il est retiré après l'enrôlement.

## Correctif des modules signés (ticket 101)

Le noyau CachyOS du COPR refuse un module signé par une clé de la base « db », ce que Fedora accepte grâce à un correctif maison. Deux utilisateurs ont confirmé que ce correctif règle le problème (19 et 20/12/2026). Il n'est pas encore dans le COPR officiel : CachyOS avec NVIDIA et Secure Boot reste donc exclu du catalogue. Quand il arrive, retirer `when_none = ["secure-boot"]` de `kernel-cachyos-gcc` et `nvidia-with-secure-boot` de `kernel-cachyos-lts`, et ajouter ces noyaux à `kernel-cachyos-signing`.

## NVIDIA et EAC v2

Il faut des modules signés par une clé reconnue. Piste : le noyau de l'Open Gaming Collective, utilisé par Universal Blue, publié en images OCI et non en dépôt DNF.

## LTO ou GCC

Les deux recettes du COPR ne diffèrent que par l'option LTO. Phoronix (Linux 6.19) : peu de changement sur la plupart des 163 tests, environ 6 % sur une vingtaine. Aucune mesure trouvée en jeu. LTO pour AMD et Intel ; GCC pour NVIDIA, dont le module devrait sinon être compilé avec Clang.

## À tester

- L'entrée EAC dans un vrai jeu, et sa mise à jour quand le noyau Fedora change (aujourd'hui, il faut la recréer).
- L'enrôlement en Setup Mode sur plusieurs firmwares. Le wiki CachyOS signale des échecs avec `--firmware-builtin` sur des cartes ASUS et Gigabyte.
- L'ordre des crochets `kernel-install` : la signature doit suivre la copie du noyau dans `/boot`.

## Sources

- https://onlineservices.epicgames.com/news/introducing-easy-anti-cheat-linux-v2
- https://github.com/CachyOS/copr-linux-cachyos et son ticket 101
- https://wiki.cachyos.org/configuration/easy_anti_cheat/
- https://www.phoronix.com/review/linux-kernel-llvm-clang-lto
