# Réglages du système selon le noyau démarré (Fedora, CachyOS, OGC)

Recherche du 27/12/2026. **Aucun noyau OGC ou CachyOS n'a été démarré, aucun gain en jeu mesuré.**

**Constaté** : lu dans les dépôts ou les paquets, ou essayé en conteneur Fedora 44 (systemd 259.10) et 45 (systemd 262.2). **Documenté** : écrit par une source, citée. **Supposé** : déduit, à essayer.

## En bref

1. **Le noyau OGC n'exige aucun réglage du système.** Sa configuration est presque celle de Fedora ; son apport est le matériel. Les réglages de Bazzite pour un PC de bureau tiennent en une dizaine de valeurs, sans mesure publiée trouvée.
2. **Aucun RPM ne les contient** : Bazzite les copie dans son image. Il faut écrire notre propre profil.
3. **Suivre le noyau démarré est faisable et simple** : une unité systemd avec `ConditionKernelVersion=`, des règles udev qui lisent la version du noyau, et un calcul dans `zram-generator`. Essayé en conteneur sur 44 et 45.
4. **`cachyos-settings` ne peut pas suivre le noyau proprement.** Mieux vaut le remplacer par un profil CachyOS de même forme. Le noyau Fedora n'a alors aucun profil : la configuration d'origine revient seule.
5. **`setsebool -P domain_kernel_load_modules on` ne sert à rien** sur Fedora 44 et 45 : ce booléen y est déjà actif d'origine.

## A. Comment Bazzite est configuré

Source : [ublue-os/bazzite](https://github.com/ublue-os/bazzite/tree/7f9bea07279444adb1d084a949a4a88a8711dbc2), commit `7f9bea0` du 20/12/2026, licence Apache-2.0. Dossiers `system_files/desktop` (tous), `system_files/deck` (consoles et mode Steam), `build_files`.

### Réglages communs, donc aussi pour un PC de bureau

« Défaut Fedora » : lu dans les paquets de 44 et 45, et sur une machine Fedora 45. « — » : `cachyos-settings` n'y touche pas.

| Réglage | Bazzite | Défaut Fedora | cachyos-settings 1.4.9 | But et preuve | Risque |
|---|---|---|---|---|---|
| `kernel.split_lock_mitigate` | 0 | 1 | — | Évite un ralentissement volontaire de certains jeux Windows. **Seul gain documenté**, par le [noyau](https://github.com/torvalds/linux/commit/727209376f49) | Un programme local peut ralentir la machine |
| `vm.max_map_count` | 2147483642 | 1048576 | — | Valeur de SteamOS ; Fedora l'a déjà relevée | Faible |
| zram | zstd, min(RAM/2, 16 Gio) | lzo-rle, min(RAM, 8 Gio) | zstd, taille = RAM | Plus de mémoire compressée au-delà de 16 Gio de RAM ; **moins** que Fedora en dessous | Processeur plus sollicité |
| Disques | kyber (SSD, NVMe), bfq (disque dur, microSD) | bfq (SATA, SD), rien pour NVMe | bfq, mq-deadline, aucun | Éviter les blocages pendant l'installation d'un jeu (README). Aucune mesure | Débit NVMe peut-être réduit |
| Réseau | BBR, `tcp_mtu_probing=1` | cubic, 0 | — | But non annoncé ; aucun gain en jeu établi | Comportement réseau changé |
| inotify ; mémoire verrouillable ; IPv6 temporaire | 8192 et 524288 ; 2 Gio ; 2 | 128 et calculé ; 8 Mio ; NetworkManager | — | Non annoncé ; émulateurs pour la mémoire (supposé) | Faible |
| Récupération Btrfs | active | inactive | — | Éviter « disque plein » à tort | Écritures en plus ; sans lien avec le noyau |
| Règle « GPU reset » | tue le jeu, puis relance GDM ou SDDM | absente | — | Reprise après un plantage du GPU | **Ferme la session** |
| `mt7921e disable_aspm=Y` | oui | non | — | Wi-Fi MediaTek instable (supposé) | Consommation |
| `bluetooth.disable_ertm=1` | argument du noyau | non | — | « Nécessaire au Bluetooth », sans détail | Faible |
| `tsc=directsync` | si l'horloge est `hpet` ou `acpi_pm` | — | — | Retrouver l'horloge rapide. **Demande un correctif hors noyau officiel**, présent dans OGC | Matériel précis |

- THP : Bazzite ne change rien. `cachyos-settings` règle seulement `defrag` sur `defer+madvise`.
- Ordonnanceurs `scx` : installés, mais `scx_loader` est **désactivé**. Les profils `tuned` de Bazzite ne font guère que choisir le mode `scx` s'il est actif, et ajustent un peu l'économie d'énergie.
- systemd-oomd : aucun changement trouvé. Mesa, Xwayland, WirePlumber, BlueZ : paquets de Terra, hors sujet pour un profil de noyau.
- `cardwire` (choix du GPU) et `dmemcg-booster` (priorité de mémoire vidéo) sont actifs. Ils viennent de Terra et ne dépendent pas d'OGC : Fedora 7.3.11 a aussi `CGROUP_DMEM`. À étudier à part.

### À ne pas reprendre

- **Consoles et mode Steam** (`system_files/deck`) : `vm.swappiness=180`, `watermark_*`, `dirty_bytes`, watchdogs coupés, InputPlumber, `steamos-manager`, PowerStation, ventilation, session gamescope, autorisations d'écriture pour tous dans `/sys`.
- **Système atomique** : `bootc`, `greenboot`, `uupd`, contournements rpm-ostree et incus. **NVIDIA** : `RMDisableNoncontigAlloc=1` et énergie dynamique, qui relèvent de nos modifications NVIDIA.

### Matériel : ce que le noyau OGC ajoute

Constaté en comparant `7.3.9-ogc2.1.fc45` (image `akmods:ogc-45`, `sha256:fcd667df…`) et Fedora `7.3.11-300.fc45` : configuration, modules, identifiants reconnus. Titres des commits : [branche ogc-7.3.y](https://github.com/OpenGamingCollective/linux/tree/ogc-7.3.y), tête `108021c`.

| Matériel | Apport | Détection possible |
|---|---|---|
| ASUS ROG Ally, Ally X, Xbox Ally | `hid-asus-ally` : modes, boutons, zones mortes, vibrations, LED. Fedora n'a que `hid-asus`, de base | USB `0b05:1abe`, `0b05:1b4c` |
| Zotac Gaming Zone | `zotac-zone-hid` | USB `1e19:1590`, `1ee9:1590` |
| Ayaneo 3 | `hid-ayaneo` : manettes détachables | USB `1c4f:0002` **et** fabricant AYANEO |
| Ayaneo 2S, Next 2, KONKR FIT, SuiPlay0X1 | Modèles ajoutés à `ayaneo-ec` | DMI |
| Ayn Loki, Tectoy Zeenix Lite | `ayn-ec` : ventilateur, capteurs, LED | DMI |
| Steam Deck | Contrôleur, capteurs, LED, dock | ACPI `VLV0100` |
| Steam Machine | LED, CEC | DMI Valve « Fremont » |
| MSI Claw, Legion Go et Go S, OneXPlayer | **Pilotes déjà dans Fedora 7.3** ; OGC ajoute corrections, ventilation du Claw, modèles récents | DMI |
| Gyroscope BMI270/BMI260 | Identifiants de consoles récentes | ACPI `BOSC0160`, `BOSC0260`, `10EC5280` |
| Son des consoles | `aw87xxx` | ACPI `AWDZ8830` |
| **PC de bureau AMD** | VRR en HDMI, corrections HDMI 2.1 | Pas d'identifiant sûr |
| Divers | Volant Logitech G920, lecteurs SD Realtek, orientation d'écrans, couleurs HDR AMD et Intel | — |

- Les pilotes de volants (Logitech, Thrustmaster, Fanatec), `xone`, `openrazer` ou `nct6687d` **ne sont pas dans le noyau**. Ce sont des modules à part, signés par Universal Blue dans `akmods` et `akmods-extra`. `hid-fanatecff`, demandé par la recette de Bazzite, manque dans l'image `akmods-extra:ogc-45` lue. `blacklist hid_logitech` ne sert qu'avec `new-lg4ff`.
- Pas de réglage de réactivité propre à OGC : 1000 Hz, préemption, THP, `sched_ext`, BFQ et BBR sont identiques chez Fedora. La branche `features/scheduler` n'est pas fusionnée dans 7.3.

**Écart de sécurité constaté** : Fedora active le verrouillage du noyau (*lockdown*) dès que Secure Boot est actif (`LOCK_DOWN_IN_EFI_SECURE_BOOT=y`). OGC n'a pas cette option. Au quotidien, il devrait donc démarrer sans *lockdown* (supposé, à essayer), sauf si l'argument `lockdown=integrity` est ajouté. L'entrée EAC l'a déjà.

### EAC v2

- Le [contrôle de Bazzite](https://github.com/ublue-os/bazzite/blob/7f9bea07279444adb1d084a949a4a88a8711dbc2/system_files/desktop/shared/usr/share/ublue-os/just/96-bazzite-anticheat.just) exige `lockdown=integrity iommu.passthrough=0 intel_iommu=on sysctl.kernel.kexec_load_disabled=1`. Il signale `iommu=pt`, `iommu.passthrough=1`, `amd_iommu=pt`, `lockdown=confidentiality`, tout IOMMU coupé et tout module non signé.
- Aucun réglage proposé plus bas n'est dans cette liste (non essayé avec un jeu). `ryzenadj` et les outils qui écrivent directement en mémoire sont gênés par *lockdown*.

## B. Sous quelle forme sur Fedora classique

| Source (lue par `dnf repoquery`) | Contenu utile | Fedora |
|---|---|---|
| COPR `ublue-os/bazzite` | Outils de console, WirePlumber, UPower. **Pas de paquet de réglages** | 44, 45 |
| COPR `ublue-os/packages` | `ublue-os-udev-rules` 0.10 (manettes, VR), Apache-2.0 | 44, 45 |
| Terra | `inputplumber` 0.86.1 (GPL-3.0), `game-devices-udev` (MIT), `dmemcg-booster` (MIT), `scx-scheds`, modules en `akmod` | 44, 45 |
| Fedora | `steam-devices`, `openrgb-udev-rules`, `tuned`, `ntsync-autoload` | 44, 45 |

**Avis** : écrire nos fichiers. Ce sont des valeurs, pas du code à reprendre ; citer Bazzite (Apache-2.0) et CachyOS (GPL-3.0-or-later) comme sources. Un `akmod` compilé et signé ici empêcherait EAC de fonctionner : préférer les modules signés des images.

## C. Ce que fait `cachyos-settings`, et comment le défaire

RPM 1.4.9-2, identique pour 44 et 45 (GPL-3.0-or-later) : 12 commandes dans `/usr/bin`, le reste dans `/usr/lib`, **aucun script d'installation, rien dans `/etc`**. Source : [CachyOS-Settings](https://github.com/CachyOS/CachyOS-Settings), [recette](https://github.com/CachyOS/copr-linux-cachyos/blob/190e52817f085ce0a31552ea32670272455d5f28/sources/cachyos-settings/cachyos-settings.spec).

| Sujet | Contenu |
|---|---|
| sysctl | swappiness 100 (150 une fois zram prêt), `vfs_cache_pressure=50`, `dirty_ratio=10`, `dirty_background_ratio=3`, `page-cluster=0`, `nmi_watchdog=0`, `kptr_restrict=2`, `netdev_max_backlog=4096`, `file-max`, **`sysrq=1`** (toutes les touches ; Fedora : 16) |
| modprobe | `amdgpu` pour les GCN 1 et 2, watchdogs bloqués, **NVIDIA sans effacement de la mémoire allouée** (risque annoncé par CachyOS) |
| udev | Disques, SATA sans économie d'énergie, `hdparm`, plafond d'écriture des disques lents, audio, énergie NVIDIA, région Wi-Fi |
| systemd | Arrêt forcé après 10 s (Fedora : 45 s), limites de fichiers, journal limité à 50 Mo, oomd aussi sur le swap |
| Divers | zram, THP `defrag`, `ntsync` chargé, DNS par systemd-resolved, vidages mémoire gardés 3 jours |

**Il remplace** `zram-generator-defaults` (zram de 8 Gio au plus) et `systemd-oomd-defaults` (pression mémoire 80 %, délai de 20 s).

### Retour à Fedora, essayé en conteneur sur 44 et 45

```text
dnf do -y --setopt=clean_requirements_on_remove=0 --action=remove cachyos-settings --action=install zram-generator-defaults systemd-oomd-defaults
dracut -f --regenerate-all
```

- Fichiers et unités redeviennent identiques. Restent `lua`, `lua-luv` et `libuv`, inoffensifs : les laisser, un autre programme peut s'en servir. `removes` doit déclarer `cachyos-settings`.
- **L'initramfs garde sinon** les trois fichiers modprobe, le sysctl, `ntsync` et les délais de systemd. `dracut` est donc nécessaire, puis un redémarrage.
- `ntsync` n'est plus chargé d'avance. Il est utile à Wine avec tous les noyaux : installer `ntsync-autoload` (Fedora) à part. Aucun paquet ne le demande.

### Les autres

| Élément | Ce qu'il laisse | Retour |
|---|---|---|
| `ananicy-cpp` | Le paquet COPR active le service à l'installation et le désactive au retrait. Les règles de `/etc/ananicy.d` partent avec le paquet | `dnf remove`, puis redémarrage pour les priorités déjà données |
| `scx-*` | Service non activé. `scx-manager` peut laisser un choix dans `/etc/scx_loader.toml` | Désactiver `scx_loader`, retirer les paquets, laisser et signaler ce fichier |
| KSM | `/sys/kernel/mm/ksm/run` à 1 et `MemoryKSM=yes` pour les sessions. `ksmctl` peut créer `/etc/tmpfiles.d/ksm.conf` | Retirer le paquet, redémarrer |
| `domain_kernel_load_modules` | Une copie locale de la valeur d'origine | **Rien à restaurer** : actif d'origine (politiques 44.13 et 45.35). Ne jamais le mettre à `off` |

## D. Suivre le noyau démarré

### Versions et motifs, essayés avec un faux `uname`

Noms : `7.3.11-300.fc45.x86_64`, `7.3.9-ogc2.1.fc45.x86_64`, `…cachyos1….fc45.x86_64`.

- `ConditionKernelVersion=*-ogc*` et `=*cachyos*` donnent le résultat attendu sur 44 et 45. Le motif porte sur **toute** la version : `ogc` seul ne correspond jamais.
- Deux motifs dans une même ligne s'additionnent (ET). Pour OU, deux lignes avec `|`. `ConditionVersion=`, plus récent (systemd 258), n'apporte rien ici.

### Mécanismes comparés

| Mécanisme | Suit le noyau ? | Constat |
|---|---|---|
| **Unité `oneshot` avec condition** | **Oui** | Lance `systemd-sysctl FICHIER` et `systemd-tmpfiles --create FICHIER`. Essayé : seules les valeurs du bon profil sont appliquées |
| **Règle udev** `SYSCTL{kernel.osrelease}=="*-ogc*"` | **Oui** | Essayé avec `udevadm test` ; aucun programme à écrire |
| **`zram-generator` avec `set!`** | **Oui, pour la taille** | La taille peut dépendre de `uname -r`. Une taille nulle supprime le périphérique : deux sections, `zram0` et `zram1`, permettent aussi deux compressions. Unités produites correctes, zram non créé |
| Service existant + condition dans `/etc/systemd/system/….d/` | Oui | Pour `ananicy-cpp` et `scx_loader` |
| Arguments de l'entrée de démarrage ; `tuned` avec `uname_regex` | Oui | Crochet `kernel-install`, comme l'entrée EAC ; lu dans le code de `tuned`, non essayé |
| `sysctl.d`, `modprobe.d`, `tmpfiles.d`, `oomd.conf.d` | **Non** | Aucune condition de noyau |
| Générateur qui masque des fichiers dans `/run` | Oui, mais | Voir ci-dessous |

### Pourquoi ne pas masquer `cachyos-settings`

Un lien vers `/dev/null` de même nom dans `/run/sysctl.d`, posé par un générateur, neutralise bien le fichier du paquet (essayé). Mais :

- systemd demande aux générateurs de n'écrire que des unités. SELinux n'autorise pas l'écriture dans `/run/sysctl.d` : elle ne passe que parce que ce domaine est encore permissif sur 44 et 45.
- Les générateurs tournent en parallèle : masquer la configuration de zram peut arriver trop tard.
- `system.conf.d` est lu avant les générateurs, l'initramfs a déjà chargé ses modules, et les noms à masquer peuvent changer à chaque version.

### Recommandation

1. Fichiers dans `/usr/lib/pixodrome/kernel-profiles/{ogc,cachyos}/`, **hors** des dossiers lus d'office. Ni systemd ni dracut ne les prennent : l'initramfs reste celui de Fedora.
2. Une unité par profil : `DefaultDependencies=no`, `After=systemd-sysctl.service systemd-modules-load.service`, `Before=sysinit.target`, avec sa condition.
3. Une règle udev par profil, au nom classé après `60-block-scheduler.rules`.
4. Un seul `/etc/systemd/zram-generator.conf`, dont la branche « autre noyau » reprend la valeur de Fedora. Si l'utilisateur en a déjà un, ne pas y toucher.
5. **Pas de profil Fedora** : rien ne s'applique, donc rien à défaire. Retirer un noyau laisse un profil sans effet.
6. `cachyos-settings` déjà installé devient un reste, remplacé par le profil CachyOS avec la commande de la partie C.

Ordre au démarrage : initramfs (udev, modules, sysctl), générateurs (dont zram), puis `systemd-sysctl` et udev, **notre unité**, `sysinit.target`, enfin `tuned`.

### Ce qui ne peut pas suivre, ou pas toujours

- **`tuned` passe après nous.** En mode « Performances », Fedora met `vm.swappiness=10` et ses propres `dirty_*`. Constaté sur une machine Fedora 45. Tout réglage de mémoire de CachyOS y est donc déjà annulé aujourd'hui.
- Installer un paquet qui ajoute un fichier dans `/usr/lib/sysctl.d` relance les valeurs de Fedora. Seul `vm.max_map_count` serait touché, jusqu'au redémarrage.
- Options de modules : fixées au chargement, parfois dans l'initramfs. Seul un argument de l'entrée de démarrage est fiable.
- `system.conf.d` (délais, limites) et les réglages de NetworkManager : à abandonner.

## Réglages proposés

| Profil | Réglage | Avis |
|---|---|---|
| OGC | `kernel.split_lock_mitigate=0` | Garder : seul gain documenté |
| OGC | `vm.max_map_count=2147483642` | Garder : valeur de SteamOS, risque faible |
| OGC | zram zstd, `max(min(ram, 8192), min(ram / 2, 16384))` | Garder, sans descendre sous Fedora ; écart assumé avec Bazzite |
| OGC | kyber pour SSD et NVMe, bfq pour disques durs et microSD | Garder par fidélité à Bazzite ; gain non démontré, à dire |
| OGC, selon le matériel | `tsc=directsync` ; `mt7921e.disable_aspm=Y` ; `bluetooth.disable_ertm=1` | Pas dans la première version : seulement après un cas constaté |
| OGC | BBR, IPv6, inotify, mémoire verrouillable, « GPU reset » | Écarter |
| CachyOS | sysctl de mémoire, zram, disques, plafond d'écriture, THP `defrag` | Garder les valeurs du paquet |
| CachyOS | `sysrq=1`, option NVIDIA, watchdogs bloqués, `hdparm`, délais, journal, DNS, NTP, région Wi-Fi | Écarter : sécurité, ou sans rapport avec le noyau |
| CachyOS | `ananicy-cpp`, `scx_loader` | Condition `*cachyos*`. Pour KSM, remplacer le paquet par une ligne du profil et des `MemoryKSM` : à étudier |
| Tous | `ntsync-autoload` | Modification séparée, sans condition |

## Reste à essayer

1. En machine virtuelle 44 et 45, SELinux *enforcing* : unité, règle udev et zram avec les trois noyaux, puis `ausearch` sans refus.
2. zram réel : une seule zone de swap active, algorithme et taille attendus. `zram-generator` lance `uname` dans un domaine encore permissif.
3. Passage de `cachyos-settings` au profil, et retour, avec mesure avant et après redémarrage.
4. `tuned` : passer de « Équilibré » à « Performances » et revenir, valeurs relevées.
5. Noyau OGC avec Secure Boot : état de *lockdown* sans argument, puis avec.
6. Fortnite par l'entrée EAC avec le profil OGC.
7. kyber contre le réglage de Fedora sur NVMe : installation d'un jeu pendant une partie.

## Décisions à prendre

1. **Remplacer le paquet `cachyos-settings` par notre profil** (recommandé), ou garder le paquet sans suivi du noyau.
2. **Étendue du profil OGC** : les quatre réglages ci-dessus (recommandé), ou tout Bazzite.
3. **`lockdown=integrity` aussi au quotidien avec OGC** quand Secure Boot est actif (recommandé : c'est la protection de Fedora), au prix de `ryzenadj` sur console.
4. **Mode « Performances »** : laisser `tuned` décider de la mémoire (recommandé), ou fournir un profil `tuned` par noyau.
5. **Retirer `setsebool`** des trois modifications CachyOS (recommandé).
6. **Matériel** : recommander OGC si un matériel du tableau est détecté. InputPlumber, `steamos-manager` et modules signés des images `akmods` (`xone`, volants) : hors de la v1 ?
