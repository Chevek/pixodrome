# Easy Anti-Cheat v2 : recherche, spécification et protocole d'essai

État au 27/12/2026. Rien n'a été modifié ni essayé en jeu : ce fichier prépare l'essai. Chaque point porte son niveau de preuve :

**[code]** : lu dans le noyau 7.3, le correctif de Fedora 45 ou `/boot/config-7.3.9-300.fc45.x86_64`. **[constaté]** : lu sans root sur la machine d'essai. **[rapporté]** : écrit par un tiers, non reproduit ici. **[supposé]** : déduction, à vérifier.

## Sources et limites

**Mise à jour du 27/12/2026** : le guide du joueur a été lu ensuite, par une capture d'écran du mainteneur. Il confirme les quatre arguments pour Fedora, sans exception pour AMD ni `module.sig_enforce=1` (voir `secure-boot-eac.md`). Une autre recherche a pu lire les deux annonces et la liste des clés (`recherche-noyaux-signes.md`). Le paragraphe suivant décrit l'état d'avant.

**Les pages d'Epic n'ont pas pu être lues.** Les deux annonces (`onlineservices.epicgames.com`) renvoient vers une connexion, et le guide du joueur (`easy.ac/support/articles#linux-setup`) répond 403. Rien n'a été contourné. Aucune page EAC v2 n'a été trouvée sur `dev.epicgames.com`. Ce qui est attribué à Epic vient donc de citations par des tiers, et reste **à relire dans un navigateur**.

| Source | Licence | Usage |
|---|---|---|
| [Starry Hope](https://www.starryhope.com/linux/fortnite-linux-easy-anti-cheat/), [munderdiffl.in](https://munderdiffl.in/blog/fortnite-on-linux/) | Non indiquée | Citations d'Epic |
| [Bazzite, PR 6481](https://github.com/ublue-os/bazzite/pull/6481) et [ticket 6510](https://github.com/ublue-os/bazzite/issues/6510) | Apache-2.0 | Contrôle écrit d'après le guide d'Epic |
| [KompassOS, ticket 122](https://github.com/L0g0ff/KompassOS/issues/122) | Apache-2.0 | Message d'erreur exact, partie jouée |
| [Chris Titus](https://christitus.com/play-fortnite-on-fedora-linux-with-eac-v2/), [Ahmet Bilen](https://bilenahmet.com/blog/fortnite-on-fedora-linux-eac-v2-setup-guide) | © auteurs, aucune licence libre | Fedora 45, noyau OGC |
| [deandark](https://deandark.me/FortniteOnLinux/) | Non indiquée | Fedora, NVIDIA |
| [NV Guardian](https://github.com/CrowOfTheNorth/nv-guardian) | GPL-3.0-or-later | Fedora 45 KDE, NVIDIA |
| [akmods d'Universal Blue](https://github.com/ublue-os/akmods/pkgs/container/akmods-nvidia-open) | Apache-2.0 | Modules NVIDIA signés |
| [Wiki CachyOS](https://wiki.cachyos.org/configuration/easy_anti_cheat/) | Non vérifiée | CachyOS, `linux-cachyos-eac` |
| [Forum Fedora](https://discussion.fedoraproject.org/t/204992) | Messages d'utilisateurs | 35 premiers messages environ |

**Salle blanche.** Ce fichier ne décrit que des faits et des comportements. Des lignes du contrôle de Bazzite et quelques lignes de NV Guardian ont été affichées pendant la recherche : ne pas les rouvrir pour écrire notre code, partir de la spécification ci-dessous.

## Exigences d'Epic

Annonce du 14/10/2026, bêta de Fortnite ouverte le 02/12/2026 [rapporté].

| Exigence | Machine d'essai aujourd'hui [constaté] |
|---|---|
| Secure Boot, avec une clé reconnue | **Non** : inactif, firmware en **Setup Mode** (PK, KEK et db absentes) |
| Noyau et modules signés par une clé reconnue | Oui : les 118 modules chargés sont signés par Fedora |
| TPM 2.0 | Oui |
| Démarrage mesuré | Oui : PCR 4, 7, 8 et 9 non nuls, journal présent |
| IOMMU active, sans passthrough (hors consoles portables) | Oui à l'exécution, arguments absents |
| Lockdown *integrity*, « explicitly enabled at boot time » | **Non** : `none` |
| Kexec désactivé, « explicitly disabled at boot time » | **Non** : `kexec_load_disabled` vaut 0 |
| LSM BPF actif | Oui |

- **Clés reconnues** : Canonical, Fedora, Universal Blue, Debian, openSUSE, SUSE Linux Enterprise, Rocky Linux, AlmaLinux et Microsoft UEFI CA [rapporté, Starry Hope et Bazzite concordent].
- **Arguments du guide d'Epic pour Fedora** : `lockdown=integrity iommu.passthrough=0 intel_iommu=on sysctl.kernel.kexec_load_disabled=1`, sans cas particulier pour AMD [rapporté].
- **Clés MOK** : toute clé enrôlée inconnue bloque, même inutilisée [rapporté]. **Chaîne de démarrage** : lancer un noyau reconnu depuis un rEFInd signé avec sa propre clé est refusé, alors que tous les contrôles de Bazzite passent (ticket 6510) [rapporté]. EAC examinerait donc ce qui a servi à ce démarrage [supposé].
- Une exigence manquante donne une erreur, pas un bannissement. Epic décrit une entrée de démarrage séparée. EAC v2 n'installe pas de module noyau, mais un service systemd actif pendant le jeu. Les tournois sont exclus [rapporté].
- Lanceur : AppImage pour Fedora 43 ou plus. Un lanceur Flatpak demande en plus le service d'EAC installé sur l'hôte [rapporté].

## Verdict : `intel_iommu=on` sur AMD

**À garder. Sans effet technique sur AMD, mais exigé par EAC, qui contrôle la présence littérale de l'argument.**

### Ce que fait le noyau [code]

- `intel_iommu=on` ne règle que le pilote Intel, qui a besoin de la table ACPI `DMAR`. Une machine AMD a une table `IVRS` et pas de `DMAR` [constaté] : l'argument est lu, écrit au plus « IOMMU enabled » dans le journal, et rien d'autre ne change. Sur Intel, il est utile : Fedora n'a pas `CONFIG_INTEL_IOMMU_DEFAULT_ON`. Ce message **ne prouve pas** qu'une IOMMU est active.
- Le pilote AMD est actif d'office si le firmware annonce l'IOMMU. `ivhd0` présent sans argument le confirme [constaté].
- **`amd_iommu=on` n'est pas une valeur valide.** Elle manque dans la documentation, et le pilote répond « Unknown option - 'on' ». Elle est sans effet. Valeurs utiles : `off`, `force_enable`, `pgtbl_v1`, etc.
- `CONFIG_IOMMU_DEFAULT_DMA_LAZY=y`, sans `DEFAULT_PASSTHROUGH` : le mode traduit est déjà le défaut. `iommu.passthrough=0` ne change donc que la mention « (set via kernel command line) » du journal.
- **`iommu=pt` équivaut à `iommu.passthrough=1`** : le DMA contourne la traduction, ce qu'Epic interdit.
- Les deux groupes `identity` sont la RX 7900 et le GPU intégré [constaté]. Le pilote AMD choisit lui-même `identity` pour un appareil compatible PASID sans chiffrement de la mémoire. **`iommu.passthrough=0` ne le changera pas** : ce n'est pas un défaut de configuration.

### Ce que fait EAC [rapporté]

| Témoignage | Portée |
|---|---|
| KompassOS (Intel), IOMMU et lockdown déjà actifs, arguments absents : « This game requires iommu.passthrough=0 and intel_iommu=on at boot. Make sure they're on the kernel cmdline. » Ajoutés, EAC se charge et une partie entière est jouée | **La preuve la plus forte** : la ligne de commande est contrôlée, pas seulement l'état |
| Même essai : le lanceur signale `Lockdown`, alors que Secure Boot l'avait déjà activé | Même règle pour `lockdown=integrity` |
| Bazzite : les deux arguments exigés « sur AMD aussi », d'après le guide d'Epic ; contrôle passé sur un PC AMD/Radeon | Contrôle de Bazzite, pas une partie jouée |
| [Lemmy](https://lemmy.world/post/55545581), Fedora et processeur AMD : bloqué sans `intel_iommu=on` | Un utilisateur, bloqué ensuite par une erreur MOK |
| Chris Titus : exigé même sur AMD | Partie entière non vérifiée |
| **Contraire** : [Lemmy](https://lemmy.zip/post/76652632), Mint, « intel » remplacé par « amd » et le jeu marche | Un utilisateur, qui réparait aussi son BIOS |
| **Contraire** : deandark n'indique pas `intel_iommu=on` sur AMD | Script destiné à NVIDIA, sans résultat AMD |

Aucune source ne montre le code d'EAC. Les témoignages contraires peuvent venir d'une autre version. Le protocole tranche ce point sur notre machine (essai 3).

## Les autres arguments

| Argument | Effet technique avec Secure Boot actif | Exigé littéralement ? | Décision proposée |
|---|---|---|---|
| `lockdown=integrity` | Redondant : Fedora active ce niveau seul (`CONFIG_LOCK_DOWN_IN_EFI_SECURE_BOOT`) [code] | Oui [rapporté] | Garder |
| `iommu.passthrough=0` | Redondant avec le défaut de Fedora [code] | Oui, cité par l'erreur | Garder |
| `intel_iommu=on` | Utile sur Intel, nul sur AMD [code] | Oui, cité par l'erreur | Garder partout |
| `sysctl.kernel.kexec_load_disabled=1` | **Pas redondant** : lockdown bloque `kexec_load`, mais `kexec_file_load` accepte encore un noyau signé [code]. Désactive aussi kdump | Oui, guide d'Epic | Garder |
| `module.sig_enforce=1` | Redondant : Secure Boot l'active par la règle IMA, et lockdown refuse aussi un module non signé [code] | **Non** : seulement dans la liste de CachyOS | Facultatif, voir essai 4 |

Pas de `lsm=` : BPF est déjà dans la liste active, avec SELinux [constaté].

## Comparaison des approches

| Projet | Noyau | Clé | Arguments | Particularités et limites |
|---|---|---|---|---|
| Epic, guide Fedora | Fedora | Fedora | Les quatre, sur tous les noyaux | Pas d'entrée séparée |
| Chris Titus, A. Bilen | OGC, signé par Universal Blue | MOK Universal Blue | Les quatre, sur ce noyau | Versions figées à la main ; inutile pour AMD seul, selon l'auteur ; retour arrière complet non essayé |
| deandark | Fedora, version de l'image | MOK Universal Blue | Sans `intel_iommu` sur AMD | Mise à jour quotidienne ; dit de ne pas lancer son script sur AMD ou Intel |
| NV Guardian | Fedora, version de l'image | MOK Universal Blue | Les quatre | Cherche l'ancien noyau jusque dans Koji ; garde l'ancien pilote ; essayé sur un seul vrai PC |
| Bazzite | OGC | Universal Blue | Les quatre, sur demande | Refuse d'agir si Secure Boot est inactif ou si l'IOMMU a été coupée exprès |
| CachyOS | `linux-cachyos-eac` | CA EAC de CachyOS dans db | Les quatre, plus `lsm=` et `module.sig_enforce=1` | Entrée séparée ; GRUB expérimental, sans disque chiffré |
| **Pixodrome** | Fedora | Fedora ; Universal Blue pour NVIDIA | Les quatre, plus `module.sig_enforce=1` | Entrée séparée qui suit les mises à jour |

Notre approche est la plus simple pour AMD : ni clé à enrôler, ni dépôt tiers, et les réglages habituels restent intacts au quotidien.

## Spécification proposée

### Commun

1. Garder l'entrée séparée, avec les quatre arguments d'Epic **présents littéralement**, y compris `intel_iommu=on` sur AMD. Le commenter dans le crochet : « contrôlé par EAC, sans effet sur AMD ».
2. **Nettoyer les options copiées de l'entrée source.** Le crochet ajoute aujourd'hui ses arguments sans rien retirer :
   - à retirer de la copie : `iommu=pt`, `iommu.passthrough=1` et `lockdown=confidentiality`, qui l'emporterait car le noyau refuse ensuite de baisser le niveau [code] ;
   - à ne pas retirer en silence : `iommu=off`, `amd_iommu=off`, `intel_iommu=off`, qui contournent souvent un défaut du matériel, et `lsm=` sans `bpf`. Ne pas créer l'entrée, et dire pourquoi.
3. Séparer trois états : « entrée installée », « conditions réunies au démarrage en cours », « jeu essayé ». Le premier ne prouve pas les autres. Ajouter un contrôle en lecture seule, sans root : Secure Boot, clés MOK, TPM, arguments littéraux, lockdown, kexec, IOMMU, LSM, modules non signés. Il lit le **démarrage en cours**, donc ne vaut qu'une fois démarré sur l'entrée EAC, et le dit sinon.
4. Ne jamais afficher « compatible », mais « conditions connues réunies » : Epic peut changer ses règles. Ne pas installer le service d'EAC : le lanceur le demande à l'utilisateur.
5. Ne jamais signer une seconde fois shim, GRUB ou le noyau Fedora, ni passer par un autre chargeur.

### AMD ou Intel, sans NVIDIA

- Noyau Fedora, aucune clé à enrôler. Le parcours est : entrée EAC, puis Secure Boot dans le firmware avec les **clés d'usine**, puis contrôle.
- **En Setup Mode**, le plan retient aujourd'hui la clé personnelle et le noyau CachyOS d'office [constaté avec `pixodrome-cli plan` sur cette machine]. Pour qui veut seulement jouer, restaurer les clés d'usine suffit et évite tout enrôlement : proposer ce choix avant le plan.
- La clé personnelle dans db ne devrait pas gêner, puisqu'elle ne sert pas à démarrer Fedora ; CachyOS procède ainsi. **Non essayé** sur Fedora.

### NVIDIA

- « Protected Games » seulement : noyau, module et pilote de la même image, module signé par Universal Blue, clé en MOK, aucune autre clé MOK inconnue. L'entrée n'apparaît que pour un noyau qui a ce module (déjà fait).
- Contrôler le signataire de **tous** les modules hors noyau, pas seulement `nvidia` : `evdi` (DisplayLink) et les cartes de capture bloquent aussi [rapporté, Chris Titus].
- Mises à jour : l'image `main-45` du 25/12/2026 fournit 7.3.11-300.fc45, comme le dépôt Fedora ce jour. Un retard d'un ou deux jours reste normal [rapporté]. GTX 16 et plus : `akmods-nvidia-open` ; GTX 900 et 10 : `akmods-nvidia-lts`, sans témoignage de jeu trouvé.
- Ne pas activer lockdown avant Secure Boot : les clés MOK sont alors ignorées et le pilote ne se charge plus [rapporté, Bazzite].

## Protocole d'essai sur la machine AMD

Ryzen 9 9950X, RX 7900, ASRock X670E Taichi (BIOS 4.43 du 24/06/2026), Fedora 45 GNOME, noyau 7.3.9-300.fc45. **À faire par le mainteneur : rien n'est lancé par un agent.** Changer une seule chose à la fois.

### Ce qu'il faut savoir avant

- **LUKS et PCR 7.** Activer Secure Boot change la PCR 7. L'entrée EAC change aussi les mesures de GRUB (PCR 8 et 9). La phrase de passe LUKS n'en dépend pas. Un déverrouillage lié au TPM échouerait et redemanderait la phrase. Aucun `tpm2-device` sur la ligne de commande [constaté], mais `/etc/crypttab` n'est pas lisible sans root : vérifier. **Ne pas vider le TPM** (« Clear TPM ») : cela détruit ses clés.
- **Windows.** Une entrée « Windows Boot Manager » existe sur la même partition EFI que Fedora, et le disque Windows apparaît en `ntfs`, donc sans doute sans BitLocker [constaté]. Vérifier dans Windows. Si BitLocker est actif : sauvegarder la clé et le suspendre.
- **Autres systèmes.** L'autre disque a des entrées Ubuntu, Debian, openSUSE et Arch. Arch lance GRUB directement : il ne démarrera sans doute plus avec Secure Boot. Un ancien shim peut aussi être refusé [supposé].
- **Clés d'usine.** Elles contiennent les CA UEFI Microsoft 2011 et 2023 et la CA Option ROM 2023 [constaté]. Le shim de Fedora 16.1-7 et la carte graphique devraient donc être acceptés.
- **Outils matériels.** CoreCtrl, LACT et CoolerControl sont installés. Lockdown bloque l'accès direct à la mémoire et aux MSR : noter ce qui cesse de marcher. L'hibernation est bloquée aussi.

### 0. Sauvegardes (root)

1. Sauvegarde des données sur un autre disque, vérifiée, et clé USB Fedora 45 prête.
2. Phrase de passe LUKS tapée une fois avec succès. `cryptsetup luksDump` : noter la présence ou non d'un jeton `systemd-tpm2`. `cryptsetup luksHeaderBackup` vers un support **externe et chiffré**.
3. Copies de `/boot/loader/entries`, de `/boot/efi` et de `/etc/default/grub` hors de la machine. Sortie d'`efibootmgr`, photos du BIOS. Garder un ancien noyau Fedora.

### 1. Relevé « avant », sans root

Enregistrer les sorties, et refaire **exactement** le même relevé après chaque étape :

- `uname -r`, `/proc/cmdline`, `/proc/sys/kernel/{tainted,kexec_load_disabled}`, `/sys/kernel/security/{lockdown,lsm}`, `/sys/module/module/parameters/sig_enforce` ;
- `mokutil --sb-state`, `mokutil --list-enrolled`, `fwupdmgr security`, `/sys/class/tpm/tpm0/tpm_version_major` et `pcr-sha256/{0,4,7,8,9,14}` ;
- `/sys/class/iommu`, `/sys/kernel/iommu_groups/*/type`, `journalctl -k -b`, filtré sur `iommu`, `AMD-Vi`, `secureboot`, `lockdown`, `Loading of`.

Valeurs de départ : `ivhd0`, 39 groupes `DMA-FQ` et 2 `identity`, `tainted` = 4 (processeur hors spécification, cause à chercher), seule la clé MOK « Fedora Secure Boot CA ».

### 2. L'entrée EAC, Secure Boot encore inactif

1. Mettre Fedora à jour, redémarrer, refaire le relevé. Appliquer **uniquement** `eac-boot-entry`, en refusant la clé personnelle et le noyau CachyOS. Vérifier le plan avant. Essayer d'abord en machine virtuelle.
2. Redémarrer, choisir « Fedora (Easy Anti-Cheat) ». Attendu : `[integrity]`, kexec à 1, `sig_enforce` à Y, et les mêmes groupes IOMMU.
3. Vérifier écran, son, réseau, Bluetooth, veille, outils matériels. En cas d'échec : redémarrer sur l'entrée normale.

### 3. Activer Secure Boot

Chemin **à confirmer à l'écran** : les FAQ ASRock [531](https://www.asrock.com/support/faq.asp?id=531) et [551](https://www.asrock.com/Support/faq.us.asp?id=551) n'ont été lues que par un résumé de recherche.

1. `F2` ou `Suppr`. Vérifier : TPM du processeur (fTPM) actif, CSM inactif, IOMMU **Enabled** plutôt qu'Auto. SVM n'est pas exigé par Epic.
2. Security, Secure Boot : mode Custom, « Install default Secure Boot keys », confirmer. Répondre **No** si le BIOS propose de quitter sans enregistrer. Puis Secure Boot sur Enabled, et enregistrer.
3. Démarrer l'entrée Fedora **normale**, taper la phrase LUKS. Attendu : `SecureBoot enabled`, plus de Setup Mode, `[integrity]` sans argument, PCR 7 changée.
4. Démarrer l'entrée EAC, refaire le relevé. Puis tester Windows.
5. **Écran noir** : brancher l'écran à la carte mère (GPU intégré), puis désactiver Secure Boot. En dernier recours, vider le CMOS, ce qui remet aussi les autres réglages du BIOS.

### 4. Le jeu

Lanceur AppImage d'Epic, jamais en root. Accepter le service d'EAC. Une vraie partie entière, pas seulement le salon. Pour les essais 2 à 4, modifier la ligne dans GRUB avec `e` : cela ne vaut que pour un démarrage.

| Essai | Arguments | Question |
|---|---|---|
| 1 | Entrée complète | Le jeu marche-t-il ? |
| 2 | Entrée Fedora normale | Texte exact du refus |
| 3 | Sans `intel_iommu=on` | **Exigé sur AMD ?** S'il est refusé, essayer aussi `amd_iommu=on` à la place |
| 4 | Sans `module.sig_enforce=1` | Peut-on le retirer du crochet ? |
| 5 | Entrée complète, après une mise à jour du noyau | L'entrée suit-elle ? |

Noter date, versions du jeu, du lanceur et du noyau, et message exact. Journal du lanceur : `~/.local/share/com.epicgames.eglv2/logs/`. **Ne pas publier `coredumpctl info` ni la ligne de commande du jeu** : elles contiennent des jetons de connexion [rapporté].

### 5. Retour arrière

1. Désactiver Secure Boot dans le BIOS suffit pour revenir au fonctionnement actuel. Les clés d'usine peuvent rester.
2. Retirer `/etc/kernel/install.d/97-pixodrome-eac.install`, l'entrée `…-pixodrome-eac.conf` et son témoin `/var/lib/pixodrome/eac-boot-entry`. Ne pas utiliser `grubby --remove-kernel`.
3. Désinstaller le jeu et le service d'EAC, puis refaire le relevé et le comparer à celui de l'étape 1.

## Écarts avec `secure-boot-eac.md`

- Il ne dit pas que les arguments sont contrôlés **littéralement**, ni pourquoi `intel_iommu=on` reste sur AMD.
- « Une clé reconnue » : ajouter que la chaîne de démarrage compte aussi (rEFInd, ticket 6510).
- `module.sig_enforce=1`, dans notre crochet, n'y est pas expliqué : il vient de la liste de CachyOS, pas du guide d'Epic.
- Les images du 24/12 (7.3.10) sont dépassées : 7.3.11-300 depuis le 25/12/2026. ASRock n'a pas de chemin de firmware : à écrire d'après l'essai.

## Ce qui reste incertain

- Le texte actuel d'Epic, à relire dans un navigateur, et toute évolution depuis le 02/12/2026.
- `intel_iommu=on` sur AMD : très probable, mais pas prouvé ici avant l'essai 3.
- L'effet sur EAC des deux GPU en `identity`, de `tainted` = 4 et d'une clé personnelle dans db. L'erreur « Machine Owner Key » vue sur un Fedora AMD sans clé ajoutée (Lemmy) : cause inconnue. À surveiller ici.
- Aucune partie entière sur Fedora Workstation, 100 % AMD, noyau Fedora, n'a été trouvée : l'essai serait une première pour nous.
