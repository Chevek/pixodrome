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
- Délai d'arrêt des services : 15 s (Fedora : 45 s). Watchdogs et `sysrq` : inchangés, proposés en option.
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

Liste complète, relue fichier par fichier le 27/12/2026. « Suit le noyau » : le mécanisme de la partie D peut-il l'appliquer selon le noyau démarré ? « Bazzite » : ce qu'il fait du même élément (commit `7f9bea0`).

| Réglage | Ce qu'il fait | Fedora 45 | Bazzite | Suit le noyau |
|---|---|---|---|---|
| **Mémoire** | | | | |
| `vm.swappiness=100`, puis 150 avec zram ; zswap coupé | Utiliser volontiers la mémoire compressée | 60 (10 en « Performances ») | Rien sur PC de bureau ; 180 sur console | Oui |
| `vm.vfs_cache_pressure=50` | Garder plus longtemps la liste des fichiers en mémoire | 100 | — | Oui |
| `vm.dirty_ratio=10`, `vm.dirty_background_ratio=3` | Écrire sur le disque plus tôt, par petites quantités | 20 et 10 (40 et 10 en « Performances ») | Console seulement | Oui |
| `vm.page-cluster=0` | Relire la mémoire compressée page par page | 3 | — | Oui |
| zram : zstd, taille = toute la RAM, priorité 100 | Mémoire compressée | lzo-rle, 8 Gio au plus | **zstd, moitié de la RAM, 16 Gio au plus** | Oui |
| `xswap-generator` et sa condition | Utiliser xswap à la place de zram, si le noyau l'a | Absent | — | Inutile hors CachyOS |
| THP `defrag=defer+madvise` | Préparer les grandes pages en arrière-plan | `madvise` | — | Oui |
| oomd : tue un groupe si le swap est plein ou la mémoire sous pression à 80 % ; épargne la session | Éviter le blocage complet | Pression seulement, à 80 %, après 20 s | — | Non |
| **Disques** | | | | |
| Ordonnanceur | bfq (disque dur), mq-deadline (SSD, SD), aucun (NVMe) | bfq (SATA, SD), aucun (NVMe) | **kyber (SSD, NVMe), bfq (disque dur, SD)** | Oui |
| Plafond d'écriture en attente : 256 Mio (disque dur, SD, amovible), 16 Mio (USB) | Copies vers une clé USB qui finissent vraiment | Aucun | — | Oui |
| `hdparm -B 254 -S 0` | Disque dur jamais en veille | Réglage du disque | — | Oui, mais garde l'effet jusqu'à l'arrêt |
| SATA `max_performance` | Pas d'économie d'énergie du lien SATA | Choix du noyau | — | Oui |
| **Noyau et sécurité** | | | | |
| `kernel.nmi_watchdog=0` ; modules watchdog Intel, AMD et ACPI bloqués | Moins d'interruptions ; plus de redémarrage automatique d'une machine figée | Actifs | **Actifs ; proposé en option** | Le premier seulement |
| `kernel.sysrq=1` | Toutes les touches de secours du clavier, sans être connecté | 16 (synchroniser) | **Proposé en option** | Oui |
| `kernel.kptr_restrict=2` | Cacher les adresses du noyau, même à root | 0 | — | Oui |
| `kernel.printk=3 3 3 3` | Moins de messages dans la console | 3 4 1 7 | — | Oui |
| `kernel.unprivileged_userns_clone=1` | Conteneurs sans root | N'existe pas : déjà permis | — | Sans objet |
| `ntsync` chargé | Synchronisation rapide pour Wine et Proton | Paquet `ntsync-autoload` à part | **Chargé aussi** | À part, tous noyaux |
| **Limites et délais** | | | | |
| `fs.file-max=2097152` | Nombre total de fichiers ouverts | Presque illimité : **le paquet le réduit** | — | Oui |
| `DefaultLimitNOFILE` : 2 097 152 (système), 1 048 576 (session) | Fichiers ouverts par programme, au plus | 524 288 ; 1 048 576 une fois le paquet `steam` installé | — | Non |
| `DefaultTimeoutStopSec=10s` | Arrêt forcé d'un service après 10 s | 45 s | **15 s** | Non |
| `Delegate=cpu cpuset io memory pids` | Limiter processeur et disque dans la session | `cpu io memory pids` avec `uresourced`, sans `cpuset` | — | Non |
| **Réseau** | | | | |
| `net.core.netdev_max_backlog=4096` | File d'attente des paquets reçus | 1000 | — (BBR à la place) | Oui |
| DNS par systemd-resolved | Choix du résolveur | Déjà le défaut de Fedora | — | Sans objet |
| NTP Cloudflare, Google et Arch | Serveurs de l'heure, pour systemd-timesyncd | chrony, donc sans effet sauf si timesyncd est actif | — | Non |
| Région Wi-Fi d'après le fuseau horaire | Canaux et puissance permis | `iw` ou NetworkManager | — | Non |
| **Graphique** | | | | |
| `amdgpu` pour GCN 1 et 2 (`si_support`, `cik_support`) | Pilote moderne pour les Radeon de 2012 à 2015 | Compilé dans le noyau ; choix automatique (`-1`) | — | Non : option de module |
| `NVreg_InitializeSystemMemoryAllocations=0` | Ne pas effacer la mémoire donnée au GPU. **CachyOS annonce lui-même un risque de sécurité** | 1 | — | Non : option de module |
| Énergie NVIDIA automatique (`power/control`) | Laisser la carte s'endormir | Selon le pilote | **`NVreg_DynamicPowerManagement=0x02`** | Oui |
| **Son** | | | | |
| Pas d'économie d'énergie du son sur secteur | Éviter craquements et coupures | Après 1 s | **Coupée aussi, sur Framework 13 AMD** | Oui |
| `rtc0`, `hpet`, `cpu_dma_latency` ouverts au groupe `audio` | Musique en temps réel | root seulement | — | Oui, sans lien avec le jeu |
| `rtkit` moins bavard | Journal plus court | Tout est noté | — | Non |
| `pci-latency` | Délais des cartes PCI ; **service fourni mais non activé** | — | — | Sans objet |
| **Journal** | | | | |
| 50 Mo au plus ; vidages mémoire gardés 3 jours | Moins de place, moins d'historique pour chercher une panne | 10 % du disque, 4 Go au plus ; 14 jours | — | Non |

Les 12 commandes ne règlent rien d'elles-mêmes : rapport de bogue et envoi de texte à CachyOS (`cachyos-bugreport.sh`, `paste-cachyos`), DLSS (`dlss-swapper`, `dlss-swapper-dll`), OpenGL par Vulkan (`zink-run`), mode performances pendant un jeu (`game-performance`), informations (`kerver`, `topmem`), EAC et signatures pour CachyOS (`eac-setup`, `eac-status`, `sbctl-batch-sign-cachyos`), `pci-latency`.

### Comparaison avec Bazzite

- **Touchés par les deux, avec des valeurs différentes** : zram, ordonnanceur des disques, délai d'arrêt des services, énergie NVIDIA, son. Avec le même choix : `ntsync`.
- **Laissés en option par Bazzite, imposés par CachyOS** : watchdogs et `sysrq`.
- **Seulement CachyOS** : `vfs_cache_pressure`, `dirty_*` et swappiness sur un PC de bureau, `page-cluster`, THP, oomd, plafond d'écriture.
- **Seulement Bazzite** : `split_lock_mitigate`, `vm.max_map_count`, BBR, inotify, mémoire verrouillable, récupération Btrfs.
- Les deux profils ne s'appliquent jamais ensemble, car le noyau démarré n'en choisit qu'un. Aucun conflit n'est donc possible.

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
| OGC | zram zstd, `min(ram / 2, 16384)` | Garder la valeur de Bazzite (décision 1). Moins que Fedora si la machine a moins de 16 Gio de RAM |
| OGC | kyber pour SSD et NVMe, bfq pour disques durs et microSD | Garder par fidélité à Bazzite ; gain non démontré, à dire |
| OGC, selon le matériel | `tsc=directsync` ; `mt7921e.disable_aspm=Y` ; `bluetooth.disable_ertm=1` | Pas dans la première version : seulement après un cas constaté |
| OGC | BBR et `tcp_mtu_probing`, inotify, récupération Btrfs | Garder (décision 7) |
| OGC | IPv6 temporaire, mémoire verrouillable, « GPU reset », délai d'arrêt de 15 s | Écarter |
| CachyOS | sysctl de mémoire, zram, disques, plafond d'écriture, THP `defrag`, son sur secteur | Garder les valeurs du paquet |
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

## Décisions du mainteneur, 27/12/2026

1. Bazzite fait autorité pour le jeu : sur un élément que les deux règlent, le profil OGC prend sa valeur.
2. *Lockdown* n'est pas ajouté au quotidien avec OGC. L'entrée EAC l'a toujours.
3. En mode « Performances », `tuned` garde la main sur la mémoire. Pixodrome le signale.
4. `setsebool` est retiré des trois modifications CachyOS ; `ntsync-autoload` est ajouté pour tous les noyaux.
5. Outils pour consoles portables, volants et adaptateur Xbox : dans la v1.

6. **Profil CachyOS**, à la place du paquet, avec ses valeurs : swappiness, `page-cluster`, zram, `vfs_cache_pressure`, `dirty_*`, THP `defrag`, ordonnanceur des disques, plafond d'écriture, son sans économie d'énergie sur secteur. Tout le reste de la liste est écarté, sauf l'énergie NVIDIA, à traiter avec le pilote.
7. **Profil OGC**, avec les valeurs de Bazzite : `split_lock_mitigate`, `vm.max_map_count`, zram, ordonnanceur des disques, BBR et `tcp_mtu_probing`, inotify, récupération Btrfs. Écartés : la règle « GPU reset » et le délai d'arrêt de 15 s.
8. Aucun équivalent de `game-performance` (mode « Performances » pendant un jeu) n'est ajouté.
