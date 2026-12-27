# Noyaux signés reconnus par Easy Anti-Cheat v2, autres que celui de Fedora

Recherche du 27/12/2026. **Aucun de ces noyaux n'a été démarré, aucun jeu lancé.** Décision prise ensuite : ADR 0009 (OGC dès la v1, CachyOS EAC écarté).

- **Constaté** : lu dans les paquets, les images ou les dépôts, ou essayé en conteneur Fedora 45.
- **Documenté** : écrit par une source, citée.
- **Supposé** : déduit, à essayer.

## En bref

| Option | Avis | Pourquoi |
|---|---|---|
| Noyau Fedora (entrée EAC actuelle) | **À garder par défaut** | Clé publiée par Epic, rien à enrôler sans NVIDIA, le plus vite à jour |
| Noyau OGC de Bazzite, signé par Universal Blue | **Faisable** | RPM pour Fedora 44 et 45, clé publiée par Epic, SELinux par défaut, NVIDIA signé dans la même image |
| Noyau EAC de CachyOS, tiré de la distribution | **Fragile** | Fonctionne sur d'autres distributions, mais paquet Arch, clé à mettre dans « db », absente de la liste publiée d'Epic |
| Noyau CachyOS des COPR Fedora | **À écarter pour EAC** | Toujours non signé |

Aucune source ne démontre un gain en jeu par rapport au noyau Fedora.

## 1. Noyau EAC de CachyOS (`linux-cachyos-eac`)

Constaté sur `linux-cachyos-eac` 7.3.9-1, construit le 17/12/2026 :

- Une seule signature, faite par « CachyOS EAC Signing 2026 A » (valable jusqu'au 28/10/2036), certificat émis par « CachyOS EAC CA » (jusqu'au 23/10/2056). `sbverify` la valide.
- Empreinte SHA-256 du certificat « CachyOS EAC CA » (DER) : `2decb6430e3ad1221a4e6fd32000297f13be51dc76ab76f41f26fe44c5e836ad`. La [recette](https://github.com/CachyOS/CachyOS-PKGBUILDS/tree/master/eac/cachyos-eac-signing-key) exige la même.
- `systemd-boot-cachyos-signed` 263_1-1 est signé par le même certificat.
- Les modules, NVIDIA compris, sont signés par une clé créée pendant la compilation et intégrée au noyau. Le noyau n'accepte **que** ses clés intégrées : ni MOK, ni « db ». Aucun `akmod` ne s'y charge donc.

### Epic la reconnaît-il ?

- **Absente de la liste publiée** ([Epic, 14/10/2026](https://onlineservices.epicgames.com/news/introducing-easy-anti-cheat-linux-v2), relue le 27/12/2026). La liste nomme Canonical, Fedora, Universal Blue, Debian, openSUSE, SUSE, Rocky, Microsoft UEFI CA et AlmaLinux.
- **Mais acceptée en pratique** : Epic dit avoir essayé CachyOS avec succès ([02/12/2026](https://onlineservices.epicgames.com/news/eac-linux-v2-brings-fortnite-to-linux-in-beta)), et des utilisateurs jouent avec cette clé ([316/317](https://github.com/CachyOS/CachyOS-Settings/pull/317), [336](https://github.com/CachyOS/CachyOS-Settings/issues/336)).
- Le [guide du joueur](https://www.easy.ac/support/articles#linux-setup) d'Epic, lu ensuite par capture d'écran, a une rubrique CachyOS qui renvoie au wiki de CachyOS : Epic le reconnaît donc comme distribution prise en charge.

### Chaîne de démarrage

| Chemin | État |
|---|---|
| Clé dans « db », systemd-boot signé par CachyOS, noyau | [Documenté par CachyOS](https://wiki.cachyos.org/configuration/easy_anti_cheat/), utilisé avec succès |
| Clé dans « db », shim et GRUB de Fedora, noyau | Supposé possible : CachyOS refuse GRUB parce qu'il y est signé par la clé de l'utilisateur, alors que celui de Fedora l'est par Fedora. Aucun essai trouvé |
| Clé en MOK, shim et GRUB de Fedora, noyau | **Inconnu**. Epic exige que toute MOK soit reconnue, et rien ne dit que celle-ci l'est à ce titre. Un refus toucherait aussi l'entrée EAC de Fedora |

- Mettre la clé dans « db » demande le Setup Mode, ou une KEK déjà créée par `sbctl` : la même étape délicate que la clé personnelle (ADR 0008), Dell compris.
- systemd-boot ne lit que la partition EFI : il faudrait y copier noyau et initramfs. Mesuré en conteneur : 18 et 68 Mo, sans les pilotes graphiques et sans `hostonly`.
- Ne jamais ajouter de signature à ce noyau ni à ce systemd-boot : CachyOS documente qu'EAC les refuse alors.

### Configuration

Constaté dans le `.config` de `linux-cachyos-eac-headers` 7.3.9-1, comparé au noyau Fedora 7.3.9-300.fc45 :

| Point | Noyau EAC de CachyOS |
|---|---|
| **SELinux** | **Compilé, avec les mêmes options que Fedora, mais inactif par défaut** : `CONFIG_LSM="landlock,lockdown,yama,integrity,bpf"` |
| Lockdown, BPF LSM | *integrity* forcé à la compilation ; BPF actif |
| Modules | Signature obligatoire (`MODULE_SIG_FORCE`), trousseau MOK désactivé |
| IOMMU d'Intel, hibernation | Active par défaut ; désactivée |
| Disques | Btrfs et ext4 intégrés ; XFS, `dm-crypt` (LUKS), NVMe et VFAT en modules, donc dans l'initramfs |
| Compilation | Clang 23.1.7, ThinLTO, `X86_NATIVE_CPU=y` : optimisé pour le processeur de la machine de compilation |

- **SELinux** : l'entrée doit ajouter `selinux` à `lsm=`, par exemple `lsm=lockdown,yama,integrity,selinux,bpf,landlock`. La liste du wiki CachyOS l'omet : la copier démarrerait Fedora sans SELinux.
- Un utilisateur d'Arch a joué à Fortnite avec `selinux` ajouté, et un responsable de CachyOS a compris d'Epic que seule la présence de BPF est contrôlée ([316](https://github.com/CachyOS/CachyOS-Settings/issues/316), [317](https://github.com/CachyOS/CachyOS-Settings/pull/317)). La politique de Fedora avec ce noyau n'est pas essayée.
- **Processeur** : les modules `xfs` et `mac80211` contiennent des instructions BMI2 et MOVBE. Il faut donc au moins x86-64-v3 (supposé suffisant). Le paquet, rangé dans le dépôt `x86_64`, ne l'annonce pas, et une prochaine compilation pourrait exiger plus.

### Compatibilité avec Fedora

Essayé en conteneur Fedora 45 (systemd 262.2, dracut 111), fichiers copiés sans exécuter le contenu du paquet :

- `depmod` et `kernel-install add` réussissent, l'initramfs contient `nvme` et `dm-crypt`, l'entrée BLS est créée. Le noyau copié dans `/boot` est identique : sa signature est intacte.
- L'entrée s'appelle « Fedora Linux (7.3.9-1-cachyos-eac) ». Or `96-pixodrome-sign.install` signe tout noyau dont le nom contient `cachyos` : **il ajouterait une signature à celui-ci**, que EAC refuserait. À exclure dans ce crochet et dans le catalogue, même si l'utilisateur installe ce noyau lui-même.
- Le format `.pkg.tar.zst` se lit avec `tar`, mais DNF ne le connaît pas : ni mise à jour, ni retrait, ni contrôle des transactions (ADR 0007). Il faudrait un script propre, ou construire un RPM local.

### Confiance, licence et mises à jour

- Constaté : les cinq paquets inspectés portent une signature GPG valide de « CachyOS », clé `882DCFE48E2051D48E2562ABF3B607488DB35A47`. À épingler et vérifier avant toute extraction.
- Licence : noyau GPL-2.0, redistribuable avec ses sources ; module 580 propriétaire. Télécharger depuis CachyOS sur la machine évite de redistribuer. La politique de marque de CachyOS n'a pas été lue.
- Versions publiées, relevées dans l'archive et le miroir : 7.3.5-2 (20/11), 7.3.7-2 (02/12), 7.3.7-3 (04/12), 7.3.9-1 (17/12). Le miroir ne garde que la dernière, et l'archive n'a pas tout (7.3.8-1 y manque) : Pixodrome devrait conserver la précédente.
- **Retard** : la recette est à 7.4.0-6 depuis le 26/12, mais le paquet publié reste 7.3.9-1. Fedora 45 a 7.3.10 depuis le 22/12 et 7.3.11 depuis le 25/12.

## 2. Pilote NVIDIA pour le noyau EAC de CachyOS

Constaté sur les paquets 7.3.9-1 :

| Paquet | Pilote | Espace utilisateur de même version sur Fedora 45 |
|---|---|---|
| `linux-cachyos-eac-nvidia-open` | 620.85.02 | Terra, negativo17, RPM Fusion et Universal Blue : oui |
| `linux-cachyos-eac-nvidia-580xx` (fermé) | 580.196.11 | Terra, negativo17 et Universal Blue : oui. RPM Fusion : non (580.196.07) |

- Les deux sont signés par la clé interne du noyau, la même pour les deux (`4A:22:D3:C7…`). Chaque module exige exactement son noyau.
- L'égalité d'aujourd'hui n'est pas garantie : CachyOS, Terra et Fedora avancent séparément. Un décalage prive ce noyau d'affichage NVIDIA.
- Un seul espace utilisateur sert tous les noyaux installés : il faudrait verrouiller le pilote sur la version de CachyOS, y compris pour l'usage quotidien.

## 3. Noyau OGC de Bazzite

L'Open Gaming Collective maintient un [noyau commun](https://github.com/OpenGamingCollective/linux) et le construit en RPM pour Fedora 43, 44 et 45 ([recettes](https://github.com/OpenGamingCollective/kernel-packages)). Universal Blue le signe pour Secure Boot et le publie avec ses modules dans les images [`akmods`](https://github.com/ublue-os/akmods). Bazzite l'utilise.

Constaté sur `akmods-nvidia-open:ogc-45` (`sha256:deabd786…`, 24/12/2026) :

- Noyau 7.3.9-ogc2.1.fc45 et module NVIDIA 620.85.02, tous deux signés « ublue kernel ». `sbverify` valide le noyau avec `system/keys/ublue-secure-boot.der`, **déjà livré par Pixodrome**.
- L'image contient `kernel-core`, `kernel-modules`, `kernel-devel` et le pilote complet, en RPM. `kernel-modules-core` et `kernel-modules-extra` n'y sont pas, alors que `pixodrome-nvidia-signed` les demande.
- Les RPM du noyau et du module ne sont pas signés : la confiance vient de la signature cosign de l'image. Elle n'a pas été vérifiée ici ; le script actuel sait le faire.
- `CONFIG_LSM="yama,integrity,selinux,bpf,landlock,ipe"` : SELinux et BPF actifs par défaut. Lockdown est compilé mais pas forcé : `lockdown=integrity` reste nécessaire, comme dans l'entrée actuelle.
- GCC de Fedora, sans LTO, 1000 Hz, `sched_ext`, Btrfs intégré.

### Reconnu par Epic

- « Universal Blue » est dans la liste publiée, pour « db » **et pour les MOK**. Pas de Setup Mode : l'écran MOK suffit, parcours déjà écrit et essayé en machine virtuelle.
- Epic dit avoir essayé Bazzite avec succès. Bazzite ajoute les mêmes options que notre entrée, sauf `module.sig_enforce=1`, et sans `lsm=`.
- Contrairement au noyau Fedora, il demande cette clé **aussi sur AMD et Intel**.

### Publication et rythme

- Images `ogc-44` et `ogc-45` : `akmods`, `akmods-extra`, `akmods-nvidia-open`. Construction quotidienne ; treize versions 7.3.x étiquetées par l'OGC entre le 23/11 et le 18/12 (hors LTS).
- **Pas de pilote 580 avec le noyau OGC courant** : il n'existe qu'avec `ogc-lts-44` et `ogc-lts-45` (noyau 6.18.68), dans `akmods-nvidia-lts`.
- Les anciennes versions gardent leur étiquette, ce qui permet de revenir en arrière ; durée de conservation non établie. Aucun dépôt RPM ni COPR officiel trouvé pour la version signée.
- **Retard** : 7.3.9 le 27/12, quand l'image `main-45` d'Universal Blue suit déjà Fedora 7.3.11.
- Le noyau s'appelle `kernel-core`, comme celui de Fedora. DNF peut donc le remplacer par la version supérieure de Fedora : il faut des verrous. `97-pixodrome-eac.install` ignore aujourd'hui ce noyau, d'après la forme de son nom : il faudrait l'y ajouter, comme dans le crochet du noyau par défaut.

## 4. Qui le fait déjà ?

| Projet | Ce qu'il fait | Résultat annoncé, non vérifié ici |
|---|---|---|
| [bazzite-ogc-nvidia](https://github.com/mrvokintos/bazzite-ogc-nvidia) | Noyau OGC et NVIDIA pour **Fedora 45** classique, par un dépôt RPM | Essayé par l'auteur sur RTX 4070 Ti SUPER, « including Fortnite ». Dépôt GitHub créé le 25/12/2026, aucun autre retour |
| [EasyAntiCheat-nosystemd](https://github.com/Crafer32/EasyAntiCheat-nosystemd) | Noyau EAC de CachyOS sur Void, clé dans « db », initramfs de dracut | Parties de Fortnite réussies sur AMD. L'auteur avertit d'un risque de bannissement |
| [LinuxToys](https://github.com/psygreg/linuxtoys) | Sur Fedora : noyau Fedora et module d'Universal Blue | Même choix que Pixodrome |

- **Noyau EAC de CachyOS sur Fedora : aucun cas trouvé.**
- **COPR de CachyOS** : le [README](https://github.com/CachyOS/copr-linux-cachyos) dit toujours que ces noyaux ne sont pas signés pour Secure Boot, et le dépôt n'a aucune recette EAC. Le ticket 101 reste ouvert.
- Epic annonce un message d'erreur, pas un bannissement, si les exigences manquent. Il ne dit rien d'un noyau reconnu utilisé sur une autre distribution.

## 5. Comparaison

| | Fedora (actuel) | OGC | CachyOS EAC |
|---|---|---|---|
| Clé publiée par Epic | Oui | Oui | Non, acceptée en pratique |
| Clé à enrôler | Aucune (NVIDIA : MOK) | MOK | « db », Setup Mode |
| SELinux | Par défaut | Par défaut | À ajouter dans `lsm=` |
| Paquets | DNF | RPM tirés d'une image | Paquet Arch à convertir |
| NVIDIA 620 / 580 | Oui / oui | Oui / noyau LTS seulement | Oui / oui |
| Version au 27/12 | 7.3.11 | 7.3.9 | 7.3.9 |
| Modules ajoutés par l'utilisateur | Refusés par EAC s'ils sont signés ici | De même | Jamais chargés |
| Effort (estimation) | Fait | Moyen : étendre `pixodrome-nvidia-signed`, l'entrée EAC et les verrous | Élevé : téléchargement, conversion, clé, démarrage, mises à jour, retrait |

**Avis** : garder le noyau Fedora. Si un second noyau est voulu, essayer OGC d'abord. Ne reprendre CachyOS EAC que s'il est publié en RPM ou si Epic ajoute sa clé à la liste.

### Un refus qui concerne aussi la solution actuelle

Un utilisateur a vu EAC refuser son PC parce qu'une carte réseau avait un firmware signé par « Microsoft Option ROM UEFI CA 2023 » ; sans la carte, Fortnite démarre ([336](https://github.com/CachyOS/CachyOS-Settings/issues/336)). Changer de noyau n'y ferait rien. Pixodrome pourrait le signaler en lisant le journal du TPM, réservé à root.

## Reste à essayer

1. OGC en machine virtuelle Fedora 44 et 45 : clé MOK, démarrage avec Secure Boot, SELinux *enforcing*, puis mise à jour et retour au noyau Fedora.
2. OGC sur la machine AMD, puis Fortnite ; ensuite une carte NVIDIA.
3. CachyOS EAC, seulement si l'option est gardée : `lsm=` avec SELinux, GRUB de Fedora avec la clé dans « db », puis le même essai avec systemd-boot.
4. La clé CachyOS en MOK, en dernier et sur une machine d'essai : elle peut bloquer l'entrée EAC de Fedora.

## Fichiers inspectés

Téléchargés le 27/12/2026 depuis `mirror.cachyos.org/repo/x86_64/cachyos/` et `ghcr.io/ublue-os`, jamais exécutés. Signature GPG des en-têtes non vérifiée.

```text
25a8218e41ae5ce4d1cd1cc3e86bec1e3da61086f111ff2e753341b940718c7b  linux-cachyos-eac-7.3.9-1
3b1d0798996a782f729ba701cbe174920218cb5a04e59486f28b83772fd4be8c  linux-cachyos-eac-headers-7.3.9-1
77191a40249fa4d0441076c9fc9aa922f7fc0daba7f2553ccb65c5f2199e494c  linux-cachyos-eac-nvidia-open-7.3.9-1
3d202c370f772bba12149a388666f65c204f40efda8b32b6603114d2033b7d3b  linux-cachyos-eac-nvidia-580xx-7.3.9-1
aa7af8efed0ac20818a0fc423221507242376abab3249bac41524ddf3b4bc48d  cachyos-eac-signing-key-1-2
28187ddefc9741d390fc72e471e2d70f3d26bfa97da6fe644fa2b3af588d64b1  systemd-boot-cachyos-signed-263_1-1
9d17b01e45da0af337e707b5be7001c580c00d8b1e5dbd68fa0b199354f9c34c  kernel-core-7.3.9-ogc2.1.fc45
6d615de6cd649dd2b18c0f21f4ca66e0838e8459cd026e0b9f54ef64a76686df  kmod-nvidia-7.3.9-ogc2.1.fc45 (620.85.02-3)
```
