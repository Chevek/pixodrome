# Easy Anti-Cheat v2 : preuves et résultats d'essai

**Question :** que contrôle vraiment EAC v2 sur Fedora, et de quoi l'entrée EAC a-t-elle besoin ?

**Réponse au 28/12/2026 :** Fortnite marche sur un PC AMD, avec le noyau Fedora et les quatre arguments du guide d'Epic. `intel_iommu=on` est exigé, même sur AMD. `module.sig_enforce=1` ne sert à rien.

À lire avant de changer un argument de l'entrée EAC, une condition du contrôle, ou pour comprendre un refus du jeu. Ce fichier garde les preuves. Ailleurs :

- ce qu'Epic demande, l'entrée et le contrôle tels qu'ils sont : [`eac.md`](eac.md) ; format JSON : [`docs/eac-json.md`](../docs/eac-json.md) ;
- refaire l'essai sur un vrai PC : [`essai-eac-pas-a-pas.md`](essai-eac-pas-a-pas.md) ;
- autres noyaux acceptés par EAC : [`recherche-noyaux-signes.md`](recherche-noyaux-signes.md).

| Décision | Où elle est écrite | Dans le code |
|---|---|---|
| Entrée de démarrage séparée, avec le noyau Fedora | [ADR 0005](../docs/adr/0005-entree-eac-avec-le-noyau-fedora.md) | `eac-boot-entry` dans `modifications.toml`, `system/97-pixodrome-eac.install` |
| Garder `intel_iommu=on` sur AMD, retirer `module.sig_enforce=1` | Mainteneur, après l'essai du 27/12/2026 : [`eac.md`](eac.md#quexige-epic-) | `eac_args` dans ce crochet, `ARGUMENTS` dans `crates/engine/src/eac.rs` |
| Laisser de côté les options contraires, ne pas créer l'entrée si l'IOMMU est coupée exprès | [Ticket nº 74](https://github.com/Chevek/pixodrome/issues/74) | Mêmes listes dans le crochet et dans `contrary_options` (`eac.rs`) |
| Contrôle sans root, qui dit « conditions connues réunies », jamais « compatible » | Ticket nº 74 | `pixodrome-cli eac` |
| En Setup Mode, demander l'usage | [ADR 0008](../docs/adr/0008-cachyos-sur-demande-avec-secure-boot.md) | `crates/engine/src/usages.rs`, `crates/cli/src/usage.rs` |
| NVIDIA : module signé par Universal Blue | [ADR 0006](../docs/adr/0006-deux-choix-pour-nvidia.md) | `nvidia-signed` et `nvidia-signed-580xx` |

**Niveaux de preuve.** **[essai]** : fait par nous, avec sa date. **[code]** : lu dans le noyau 7.3, le correctif de Fedora 45 ou `/boot/config-7.3.9-300.fc45.x86_64`. **[constaté]** : lu sans root sur un PC AMD. **[rapporté]** : écrit par un tiers, non reproduit ici. **[supposé]** : déduction, à vérifier.

## Ce que l'essai en jeu a montré

[essai] 27/12/2026, un PC AMD, Fedora 45 KDE Plasma, Secure Boot actif, noyau Fedora. Fait par le mainteneur avec `essai-eac-pas-a-pas.md` ; les deux contrôles ont été relus.

| Essai | Résultat |
|---|---|
| Contrôle, entrée habituelle | 5 conditions manquent : les quatre arguments et kexec |
| Contrôle, entrée EAC | Les 15 conditions sont réunies |
| A. Entrée EAC | **Fortnite marche** : trois parties entières, avec le lanceur d'Epic Games |
| B. Entrée habituelle | Refusé : « This game requires sysctl.kernel.kexec_load_disabled set to at boot. » (la valeur manque dans le message d'EAC) |
| C. Sans `intel_iommu=on` | **Refusé : l'argument est exigé, même sur AMD** |
| D. Sans `module.sig_enforce=1` | **Le jeu marche : l'argument est inutile** |
| E. Après une mise à jour du noyau | **Pas encore essayé** |

- L'essai C prouve que la ligne de commande est contrôlée, pas seulement l'état : cet argument ne change rien d'autre sur AMD.
- Le message de B ne nomme que kexec, alors que trois autres arguments manquaient aussi. Le message d'EAC ne donne donc pas toute la liste : c'est `pixodrome-cli eac` qui la donne.

## Pourquoi chaque argument est là

| Argument | Effet technique, Secure Boot actif | Exigé littéralement par EAC ? |
|---|---|---|
| `lockdown=integrity` | Aucun : Fedora active déjà ce niveau (`CONFIG_LOCK_DOWN_IN_EFI_SECURE_BOOT`) [code] | Oui [rapporté] |
| `iommu.passthrough=0` | Aucun : c'est le défaut de Fedora [code] | Oui, cité par le message d'erreur [rapporté] |
| `intel_iommu=on` | Utile sur Intel, nul sur AMD [code] | Oui [essai] |
| `sysctl.kernel.kexec_load_disabled=1` | **Réel** : lockdown bloque `kexec_load`, mais `kexec_file_load` accepte encore un noyau signé [code]. Désactive aussi kdump | Oui, cité par le message d'erreur [essai] |

Écartés :

- `module.sig_enforce=1`, repris de la liste de CachyOS : sans effet, car Secure Boot l'active par la règle IMA et lockdown refuse déjà un module non signé [code]. Le jeu marche sans [essai].
- `lsm=` : un responsable de CachyOS a compris d'Epic que seule la présence de BPF est contrôlée ([316](https://github.com/CachyOS/CachyOS-Settings/issues/316), [317](https://github.com/CachyOS/CachyOS-Settings/pull/317)) [rapporté]. BPF est déjà dans la liste active de Fedora, avec SELinux [constaté]. La liste du wiki CachyOS omet SELinux : ne pas la copier.
- `amd_iommu=on` : **ce n'est pas une valeur valide**, le pilote répond « Unknown option - 'on' » [code].

### L'IOMMU dans le noyau [code]

- `intel_iommu=on` ne règle que le pilote Intel, qui a besoin de la table ACPI `DMAR`. Une machine AMD a une table `IVRS` et pas de `DMAR` [constaté] : l'argument écrit au plus « IOMMU enabled » dans le journal. Ce message **ne prouve pas** qu'une IOMMU est active. Sur Intel, il est nécessaire : Fedora n'a pas `CONFIG_INTEL_IOMMU_DEFAULT_ON`.
- Le pilote AMD est actif d'office si le firmware annonce l'IOMMU. `ivhd0` présent sans argument le confirme [constaté].
- Le mode traduit est le défaut (`CONFIG_IOMMU_DEFAULT_DMA_LAZY=y`). **`iommu=pt` équivaut à `iommu.passthrough=1`** : le DMA contourne la traduction, ce qu'Epic interdit.
- Des groupes `identity` peuvent rester pour des GPU AMD [constaté] : le pilote AMD choisit ce mode lui-même pour un appareil compatible PASID sans chiffrement de la mémoire, et `iommu.passthrough=0` n'y change rien. Ce n'est pas un défaut de configuration, et le contrôle EAC ne les signale pas.
- `lockdown=confidentiality` l'emporterait sur *integrity*, car le noyau refuse ensuite de baisser le niveau. L'entrée EAC le laisse donc de côté.
- Le contrôle de Bazzite signale aussi `amd_iommu=pt`, que le nôtre ne regarde pas. Son effet pour EAC n'est pas établi.

### Témoignages sur le contrôle de la ligne de commande [rapporté]

| Témoignage | Portée |
|---|---|
| [KompassOS](https://github.com/L0g0ff/KompassOS/issues/122) (Intel), IOMMU et lockdown déjà actifs, arguments absents : « This game requires iommu.passthrough=0 and intel_iommu=on at boot. Make sure they're on the kernel cmdline. » Ajoutés, une partie entière est jouée | Même conclusion que notre essai C. Le lanceur y signale aussi `Lockdown`, déjà actif par Secure Boot |
| [Lemmy](https://lemmy.world/post/55545581), Fedora et AMD : bloqué sans `intel_iommu=on` | Un utilisateur, bloqué ensuite par une erreur « Machine Owner Key » sans clé ajoutée : cause inconnue |
| **Contraires** : [Lemmy](https://lemmy.zip/post/76652632), Mint, « intel » remplacé par « amd » ; [deandark](https://deandark.me/FortniteOnLinux/), qui n'indique pas l'argument sur AMD | Le premier réparait aussi son BIOS, le second n'a pas de résultat AMD. Notre essai C tranche |

## Ce qu'Epic dit des clés

Annonce du 14/10/2026 et sa FAQ, bêta de Fortnite ouverte le 02/12/2026.

- **Clés reconnues** : Canonical, Fedora, Universal Blue, Debian, openSUSE, SUSE Linux Enterprise, Rocky Linux, AlmaLinux et Microsoft UEFI CA. Lue dans l'annonce le 27/12/2026. Epic gère cette liste et annonce vouloir la publier.
- **MOK** : toute clé enrôlée inconnue bloque, même inutilisée, car le noyau l'accepte pour vérifier un module [rapporté].
- **Clé personnelle dans « db »** : elle ne devrait pas gêner. La FAQ limite l'exigence aux clés qui vérifient la chaîne de démarrage et les modules **du démarrage où le jeu tourne**. Avec shim, elle demande de mettre ses propres clés dans « db », pas en MOK ([résumé de la FAQ](https://braindetox.kr/en/posts/epic_eac_linux_v2_ebpf_anticheat_2026.html), lu le 28/12/2026) [rapporté]. Un utilisateur de CachyOS joue avec ses clés `sbctl` dans « db » ([nº 336](https://github.com/CachyOS/CachyOS-Settings/issues/336)) [rapporté]. **Non essayé sur Fedora.**
- **La chaîne de démarrage compte aussi** : un noyau reconnu lancé par un rEFInd signé avec sa propre clé est refusé, alors que tous les contrôles de Bazzite passent ([ticket 6510](https://github.com/ublue-os/bazzite/issues/6510), toujours ouvert au 28/12/2026) [rapporté]. Pixodrome ne signe donc jamais une seconde fois shim, GRUB ou le noyau Fedora, et ne change pas de chargeur.
- **Carte d'extension** : EAC refuse un démarrage où « Microsoft Option ROM UEFI CA 2023 » a vérifié le firmware d'une carte, ici une carte réseau. Sans la carte, Fortnite démarre (nº 336) [rapporté]. Changer de noyau n'y fait rien. `pixodrome-cli eac` ne le voit pas : l'information est dans le journal du TPM, réservé à root.
- Une exigence manquante donne une erreur, pas un bannissement. Les tournois ne sont pas pris en charge sous Linux [rapporté, 03/12/2026].
- EAC v2 n'installe pas de module noyau, mais un service systemd actif pendant le jeu. Le lanceur demande lui-même à l'installer : Pixodrome ne le fait pas. Avec un lanceur en Flatpak, il faut l'installer à part sur le système.

**Lire ces pages.** Le site d'Epic demande souvent une connexion ou refuse la lecture automatique (constaté de nouveau le 28/12/2026) : les relire dans un navigateur. Le guide du joueur (https://www.easy.ac/support/articles#linux-setup) a été lu par capture d'écran du mainteneur le 27/12/2026.

## NVIDIA : pièges rapportés

Aucun essai de jeu avec une carte NVIDIA n'a été fait ici.

- Tout module hors noyau compte, pas seulement `nvidia` : `evdi` (DisplayLink) et les pilotes de cartes de capture bloquent aussi (Chris Titus). Le contrôle EAC vérifie donc tous les modules chargés (`crates/engine/src/eac/signatures.rs`).
- Ne pas démarrer avec `lockdown=integrity` tant que Secure Boot est inactif : les clés MOK sont alors ignorées et le pilote ne se charge plus (Bazzite).
- GTX 900 et 10 (`akmods-nvidia-lts`) : aucun témoignage de jeu trouvé.

## Si le jeu refuse de démarrer

1. `pixodrome-cli eac` sur l'entrée EAC : corriger ce qui manque.
2. Tout est réuni et le jeu refuse : chercher du côté de la chaîne de démarrage et des cartes d'extension (plus haut).
3. Comparer deux démarrages avec ce relevé, sans root (essayé le 27/12/2026) :

```bash
releve() { mkdir -p ~/essai-eac; { date; uname -r; cat /proc/cmdline; mokutil --sb-state; mokutil --list-enrolled | grep Subject:; head /sys/kernel/security/{lockdown,lsm} /proc/sys/kernel/{tainted,kexec_load_disabled} /sys/class/tpm/tpm0/pcr-sha256/{4,7,8,9,14}; ls /sys/class/iommu; pixodrome-cli eac; } > ~/essai-eac/"$1".txt 2>&1; }
releve nom-du-releve
```

Journal du lanceur : `~/.local/share/com.epicgames.eglv2/logs/`. **Ne jamais publier** ces relevés, qui décrivent le PC, ni `coredumpctl info` ou la ligne de commande du jeu, qui contiennent des jetons de connexion [rapporté].

## Chiffrement du disque et Secure Boot

- **BitLocker** peut être actif d'office, même sur Windows Famille, avec un compte Microsoft ([Microsoft](https://support.microsoft.com/en-us/windows/device-encryption-in-windows-cf7e2b6f-3e70-4882-9532-18633605b7df)). `-rc 0` le suspend sans limite de redémarrages : les données restent chiffrées, mais la clé est lisible sur le disque ([syntaxe](https://learn.microsoft.com/en-us/windows-server/administration/windows-commands/manage-bde-protectors)). Anaconda ne réduit pas ses partitions ([Fedora](https://pagure.io/fedora-workstation/issue/278)). Depuis GRUB, Windows peut demander la clé ([Red Hat](https://bugzilla.redhat.com/show_bug.cgi?id=2049849)).
- **LUKS** : la phrase de passe ne dépend ni de Secure Boot ni du TPM. Un déverrouillage lié au TPM échoue si la PCR 7 change, donc avec Secure Boot ou ses clés ([systemd](https://www.freedesktop.org/software/systemd/man/latest/systemd-cryptenroll.html)). L'entrée EAC change aussi les PCR 8 et 9. Avec un disque chiffré, garder une copie de l'en-tête (`cryptsetup luksHeaderBackup`) sur un support **externe et chiffré**.
- L'entrée EAC garde les options de déverrouillage (`rd.luks.uuid`) : testé dans une fausse racine seulement (`tests/eac-entry.sh`).
- **Clés d'usine** : elles doivent contenir les CA UEFI de Microsoft et la CA Option ROM, pour que le shim de Fedora et la carte graphique soient acceptés.
- Un autre système qui lance GRUB directement, ou un ancien shim, peut être refusé avec Secure Boot [supposé].

## Ce que font les autres projets

| Projet | Licence | Ce qu'il fait |
|---|---|---|
| [Bazzite](https://github.com/ublue-os/bazzite/pull/6481) | Apache-2.0 | Noyau OGC, les quatre arguments sur demande, contrôle écrit d'après le guide d'Epic |
| [KompassOS](https://github.com/L0g0ff/KompassOS/issues/122) | Apache-2.0 | Message d'erreur exact et partie jouée |
| [Chris Titus](https://christitus.com/play-fortnite-on-fedora-linux-with-eac-v2/), [Ahmet Bilen](https://bilenahmet.com/blog/fortnite-on-fedora-linux-eac-v2-setup-guide) | Aucune licence libre | Fedora 45 avec le noyau OGC, versions figées à la main |
| [deandark](https://deandark.me/FortniteOnLinux/) | Non indiquée | Noyau Fedora et module NVIDIA d'Universal Blue, mise à jour quotidienne |
| [NV Guardian](https://github.com/CrowOfTheNorth/nv-guardian) | GPL-3.0-or-later | De même, pour Fedora 45 KDE |
| [CachyOS](https://wiki.cachyos.org/configuration/easy_anti_cheat/) | Non vérifiée | Noyau `linux-cachyos-eac`, clé dans « db », entrée séparée ; GRUB « supported experimentally », sans disque chiffré |

Autres sources de citations d'Epic : [Starry Hope](https://www.starryhope.com/linux/fortnite-linux-easy-anti-cheat/), [munderdiffl.in](https://munderdiffl.in/blog/fortnite-on-linux/).

**Salle blanche.** Ce fichier ne décrit que des faits et des comportements. Des lignes du contrôle de Bazzite et quelques lignes de NV Guardian ont été affichées pendant la recherche : ne pas les rouvrir pour écrire notre code.

## Ce qui reste incertain

- Jouer après une mise à jour du noyau (essai E), avec un disque chiffré, avec une carte NVIDIA, sur un PC Intel.
- Jouer avec la clé personnelle dans « db » sur Fedora : voir plus haut ce qu'en dit Epic.
- L'effet sur EAC de GPU en mode `identity`, ou d'un noyau `tainted`.
- Toute évolution des règles d'Epic après le 27/12/2026.
