# Noyaux acceptés par Easy Anti-Cheat v2, autres que celui de Fedora

**Question :** quels autres noyaux que celui de Fedora permettent de jouer aux jeux protégés, et à quel prix ?

**Réponse au 28/12/2026 :** le noyau OGC de Bazzite convient à Fedora 44 et 45. Celui de CachyOS pour EAC (`linux-cachyos-eac`) marche ailleurs, mais n'est pas fait pour Fedora. Les noyaux CachyOS des COPR ne conviennent pas : ils ne sont pas signés.

À lire avant de travailler sur le noyau OGC, ou de rouvrir la question de CachyOS EAC. Réglages du système qui vont avec chaque noyau, et matériel géré par OGC : [`recherche-configuration-par-noyau.md`](recherche-configuration-par-noyau.md). Règles d'EAC : [`recherche-eac-v2.md`](recherche-eac-v2.md).

| Décidé (27/12/2026) | Où | Dans le code |
|---|---|---|
| Noyau Fedora par défaut | [ADR 0005](../docs/adr/0005-entree-eac-avec-le-noyau-fedora.md) | Fait : `eac-boot-entry` |
| Noyau OGC proposé dès la v1, optionnel | [ADR 0009](../docs/adr/0009-noyaux-reconnus-ogc-oui-cachyos-eac-non.md), étape 6 de la [feuille de route](../docs/feuille-de-route.md) | **Rien encore** : « Ce qu'il faudra changer » plus bas |
| `linux-cachyos-eac` écarté | ADR 0009, avec les conditions pour y revenir | Rien, exprès |

**Aucun de ces noyaux n'a été démarré ici, aucun jeu lancé avec eux.** Aucune source ne démontre un gain en jeu par rapport au noyau Fedora. **Constaté** : lu dans les paquets, les images ou les dépôts, ou essayé en conteneur Fedora 45, le 27/12/2026 sauf mention. **Documenté** : écrit par une source, citée. **Supposé** : déduit, à essayer.

## Comparaison

| | Fedora | OGC | CachyOS EAC |
|---|---|---|---|
| Clé dans la liste d'Epic | Oui | Oui | Non, acceptée en pratique |
| Clé à enrôler | Aucune (NVIDIA : MOK) | MOK, même sans NVIDIA | « db », Setup Mode |
| SELinux | Par défaut | Par défaut | À ajouter dans `lsm=` |
| Paquets | DNF | RPM tirés d'une image | Paquet Arch à convertir |
| NVIDIA 620 / 580 | Oui / oui | Oui / noyau LTS seulement | Oui / oui |
| Version au 28/12 | 7.3.11 | 7.3.9 | 7.3.9 |
| Module compilé sur l'ordinateur | Chargé, mais refusé par EAC | De même | Jamais chargé |

## Noyau OGC de Bazzite

L'Open Gaming Collective maintient un [noyau commun](https://github.com/OpenGamingCollective/linux) et le construit en RPM pour Fedora ([recettes](https://github.com/OpenGamingCollective/kernel-packages)). Universal Blue le signe et le publie avec ses modules dans les images [`akmods`](https://github.com/ublue-os/akmods). Bazzite l'utilise.

Constaté sur `akmods-nvidia-open:ogc-45` (`sha256:deabd786…`, 24/12/2026, encore la dernière le 28/12) :

- Noyau 7.3.9-ogc2.1.fc45 et module NVIDIA 620.85.02, tous deux signés « ublue kernel ». `sbverify` valide le noyau avec `system/keys/ublue-secure-boot.der`, **déjà livré par Pixodrome**.
- L'image contient `kernel-core`, `kernel-modules`, `kernel-devel` et le pilote complet, en RPM. **`kernel-modules-core` et `kernel-modules-extra` n'y sont pas.**
- Les RPM du noyau et du module ne sont pas signés : la confiance vient de la signature cosign de l'image, que `system/pixodrome-nvidia-signed` sait vérifier pour les images `main`. Elle n'a **pas été vérifiée** pour les images `ogc` : à faire avant de proposer ce noyau.
- `CONFIG_LSM="yama,integrity,selinux,bpf,landlock,ipe"` : SELinux et BPF actifs par défaut.
- Lockdown est compilé mais jamais activé d'office, même avec Secure Boot : l'argument `lockdown=integrity` est nécessaire. L'entrée EAC l'a.
- GCC de Fedora, sans LTO, 1000 Hz, `sched_ext`, Btrfs intégré.

**Reconnu par Epic.** « Universal Blue » est dans la liste, pour « db » **et pour les MOK** : l'écran MOK suffit, sans Setup Mode. Epic dit avoir essayé Bazzite avec succès, et Bazzite ajoute les mêmes options que notre entrée.

**Images et rythme**, relus le 28/12/2026 :

| Image | Étiquettes | Noyau |
|---|---|---|
| `akmods`, `akmods-extra`, `akmods-nvidia-open` | `ogc-44`, `ogc-45` | 7.3.9-ogc2.1 |
| `akmods`, `akmods-nvidia-lts` (pilote 580) | `ogc-lts-44`, `ogc-lts-45` | 6.18.68-ogc1.1 |
| `akmods-nvidia-lts` | `ogc-45` | **N'existe pas** : pas de pilote 580 avec le noyau courant |
| `akmods-nvidia-open`, `akmods-nvidia-lts` | `main-45` (noyau Fedora) | 7.3.11-300.fc45, comme le dépôt Fedora |

- OGC avance donc moins vite que Fedora. Treize versions 7.3.x étiquetées entre le 23/11 et le 18/12.
- Les anciennes versions gardent leur étiquette, ce qui permet de revenir en arrière ; durée de conservation non établie.
- Aucun dépôt RPM ni COPR officiel trouvé pour la version signée.

### Ce qu'il faudra changer dans Pixodrome

- **Verrous DNF.** Le noyau s'appelle `kernel-core`, comme celui de Fedora : DNF peut le remplacer par la version supérieure de Fedora.
- **`system/pixodrome-nvidia-signed`** ne connaît que les images `main` et installe aussi `kernel-modules-core` et `kernel-modules-extra`, absents ici.
- **`system/97-pixodrome-eac.install`** (`usable`) et **`system/pixodrome-default-kernel`** (`is_chosen`) ne reconnaissent que la forme de nom de Fedora (`7.3.11-300.fc45.x86_64`) : ils ignorent `7.3.9-ogc2.1.fc45.x86_64`.
- **Contrôle EAC** : relever le signataire des modules propres à ce noyau. `MODULE_SIGNERS` (`crates/engine/src/eac/signatures.rs`) n'accepte que ceux de Fedora et « ublue kernel ».

### À essayer

1. En machine virtuelle Fedora 44 et 45 : clé MOK, démarrage avec Secure Boot, SELinux *enforcing*, puis mise à jour et retour au noyau Fedora.
2. Sur un PC AMD, puis Fortnite ; ensuite une carte NVIDIA.

## Noyau EAC de CachyOS : pourquoi il est écarté

À relire seulement si une condition de l'ADR 0009 change : RPM pour Fedora avec SELinux actif par défaut. Vérifié le 28/12/2026 : le dépôt des COPR n'a aucune recette EAC, et le paquet Arch publié reste 7.3.9-1, sans mise à jour depuis le 17/12.

**Clé.** Constaté sur `linux-cachyos-eac` 7.3.9-1 :

- Une seule signature, « CachyOS EAC Signing 2026 A », émise par « CachyOS EAC CA ». Empreinte SHA-256 de cette CA (DER) : `2decb6430e3ad1221a4e6fd32000297f13be51dc76ab76f41f26fe44c5e836ad`.
- Absente de la liste publiée par [Epic](https://onlineservices.epicgames.com/news/introducing-easy-anti-cheat-linux-v2) (lue le 27/12/2026), mais acceptée : Epic dit avoir essayé CachyOS avec succès ([02/12/2026](https://onlineservices.epicgames.com/news/eac-linux-v2-brings-fortnite-to-linux-in-beta)), et des utilisateurs jouent avec ([317](https://github.com/CachyOS/CachyOS-Settings/pull/317), [336](https://github.com/CachyOS/CachyOS-Settings/issues/336)).
- Elle se met dans « db », donc par le Setup Mode : la même étape délicate que la clé personnelle, Dell compris. En MOK, l'effet est inconnu, et un refus toucherait aussi l'entrée EAC de Fedora.

**Démarrage.** CachyOS n'a prévu que systemd-boot signé par lui, et GRUB à titre expérimental, sans disque chiffré ([wiki](https://wiki.cachyos.org/configuration/easy_anti_cheat/), relu le 28/12/2026). Aucun essai trouvé avec shim et le GRUB de Fedora. systemd-boot ne lit que la partition EFI : il faudrait y copier noyau et initramfs. Ne jamais ajouter de signature à ce noyau : EAC le refuserait (documenté).

**Configuration**, comparée au noyau Fedora 7.3.9-300.fc45 (constaté) :

- **SELinux compilé, mais absent de la liste active** (`CONFIG_LSM="landlock,lockdown,yama,integrity,bpf"`). Il faudrait `lsm=lockdown,yama,integrity,selinux,bpf,landlock` ; la liste du wiki l'omet. Un utilisateur d'Arch a joué avec `selinux` ajouté (317). La politique de Fedora avec ce noyau n'est pas essayée.
- Le noyau n'accepte **que** ses clés intégrées pour les modules : ni MOK, ni « db ». Aucun `akmod` ne s'y charge.
- `X86_NATIVE_CPU=y` : optimisé pour le processeur qui l'a compilé. Au moins x86-64-v3, sans que le paquet l'annonce.

**Paquets.** Le format `.pkg.tar.zst` est inconnu de DNF : ni mise à jour, ni retrait, ni contrôle des transactions (ADR 0007). Le miroir ne garde que la dernière version. En conteneur Fedora 45, fichiers copiés à la main : `depmod`, `kernel-install add` et l'initramfs réussissent.

**NVIDIA.** Modules 620.85.02 et 580.196.11, signés par la clé interne du noyau, chacun pour son noyau exact. Un seul pilote sert tous les noyaux installés : il faudrait donc le verrouiller sur la version de CachyOS, même au quotidien.

**Piège si un utilisateur l'installe lui-même** : `system/96-pixodrome-sign.install` signe les noyaux dont la version contient `cachyos`, et EAC refuserait celui-ci. Il laisse donc de côté `*cachyos-eac*` : sa version est `7.3.9-1-cachyos-eac` (liste des fichiers du dépôt de CachyOS, lue le 28/12/2026).

## Qui le fait déjà sur Fedora ?

| Projet | Ce qu'il fait | Résultat annoncé, non vérifié ici |
|---|---|---|
| `mrvokintos/bazzite-ogc-nvidia` (GitHub), lu le 27/12/2026, introuvable depuis le 28/12 | Noyau OGC et NVIDIA pour Fedora 45, par un dépôt RPM | Essayé par l'auteur sur RTX 4070 Ti SUPER, « including Fortnite ». Créé le 25/12/2026, aucun autre retour connu |
| [LinuxToys](https://github.com/psygreg/linuxtoys) | Noyau Fedora et module d'Universal Blue | Même choix que Pixodrome |
| [EasyAntiCheat-nosystemd](https://github.com/Crafer32/EasyAntiCheat-nosystemd) | Noyau EAC de CachyOS, mais sur Void | Parties de Fortnite réussies sur AMD |

Noyau EAC de CachyOS sur Fedora : aucun cas trouvé. **COPR de CachyOS** : le [README](https://github.com/CachyOS/copr-linux-cachyos) dit que ces noyaux ne sont pas signés pour Secure Boot, et le [ticket 101](https://github.com/CachyOS/copr-linux-cachyos/issues/101) reste ouvert le 28/12/2026.

## Fichiers inspectés

Téléchargés le 27/12/2026 depuis `mirror.cachyos.org/repo/x86_64/cachyos/` et `ghcr.io/ublue-os`, jamais exécutés. SHA-256 :

```text
25a8218e41ae5ce4d1cd1cc3e86bec1e3da61086f111ff2e753341b940718c7b  linux-cachyos-eac-7.3.9-1
3b1d0798996a782f729ba701cbe174920218cb5a04e59486f28b83772fd4be8c  linux-cachyos-eac-headers-7.3.9-1
9d17b01e45da0af337e707b5be7001c580c00d8b1e5dbd68fa0b199354f9c34c  kernel-core-7.3.9-ogc2.1.fc45
6d615de6cd649dd2b18c0f21f4ca66e0838e8459cd026e0b9f54ef64a76686df  kmod-nvidia-7.3.9-ogc2.1.fc45 (620.85.02-3)
```
