# Easy Anti-Cheat v2 : recherche, spécification et protocole d'essai

État au 27/12/2026. Rien n'a été modifié ni essayé en jeu : ce fichier prépare l'essai. Chaque point porte son niveau de preuve :

**[code]** : lu dans le noyau 7.3, le correctif de Fedora 45 ou `/boot/config-7.3.9-300.fc45.x86_64`. **[constaté]** : lu sans root sur un PC AMD. **[rapporté]** : écrit par un tiers, non reproduit ici. **[supposé]** : déduction, à vérifier.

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

- Secure Boot actif, avec une clé reconnue.
- Noyau et modules signés par une clé reconnue.
- TPM 2.0 et démarrage mesuré.
- IOMMU active, sans passthrough, hors consoles portables.
- Lockdown *integrity*, « explicitly enabled at boot time ».
- Kexec désactivé, « explicitly disabled at boot time ».
- LSM BPF actif.

Précisions :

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
- Des groupes `identity` peuvent rester pour des GPU AMD [constaté]. Le pilote AMD choisit lui-même `identity` pour un appareil compatible PASID sans chiffrement de la mémoire. **`iommu.passthrough=0` ne le changera pas** : ce n'est pas un défaut de configuration.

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

Aucune source ne montre le code d'EAC. Les témoignages contraires peuvent venir d'une autre version. Le protocole tranche ce point (essai C).

## Les autres arguments

| Argument | Effet technique avec Secure Boot actif | Exigé littéralement ? | Décision proposée |
|---|---|---|---|
| `lockdown=integrity` | Redondant : Fedora active ce niveau seul (`CONFIG_LOCK_DOWN_IN_EFI_SECURE_BOOT`) [code] | Oui [rapporté] | Garder |
| `iommu.passthrough=0` | Redondant avec le défaut de Fedora [code] | Oui, cité par l'erreur | Garder |
| `intel_iommu=on` | Utile sur Intel, nul sur AMD [code] | Oui, cité par l'erreur | Garder partout |
| `sysctl.kernel.kexec_load_disabled=1` | **Pas redondant** : lockdown bloque `kexec_load`, mais `kexec_file_load` accepte encore un noyau signé [code]. Désactive aussi kdump | Oui, guide d'Epic | Garder |
| `module.sig_enforce=1` | Redondant : Secure Boot l'active par la règle IMA, et lockdown refuse aussi un module non signé [code] | **Non** : seulement dans la liste de CachyOS | Facultatif, voir essai D |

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
- **En Setup Mode**, le plan retenait la clé personnelle et le noyau CachyOS d'office [constaté]. Pour qui veut seulement jouer, restaurer les clés d'usine suffit et évite tout enrôlement : le plan montre donc les deux usages, sans rien retenir (ADR 0008).
- La clé personnelle dans db ne devrait pas gêner, puisqu'elle ne sert pas à démarrer Fedora ; CachyOS procède ainsi. **Non essayé** sur Fedora.

### NVIDIA

- « Protected Games » seulement : noyau, module et pilote de la même image, module signé par Universal Blue, clé en MOK, aucune autre clé MOK inconnue. L'entrée n'apparaît que pour un noyau qui a ce module (déjà fait).
- Contrôler le signataire de **tous** les modules hors noyau, pas seulement `nvidia` : `evdi` (DisplayLink) et les cartes de capture bloquent aussi [rapporté, Chris Titus].
- Mises à jour : l'image `main-45` du 25/12/2026 fournit 7.3.11-300.fc45, comme le dépôt Fedora ce jour. Un retard d'un ou deux jours reste normal [rapporté]. GTX 16 et plus : `akmods-nvidia-open` ; GTX 900 et 10 : `akmods-nvidia-lts`, sans témoignage de jeu trouvé.
- Ne pas activer lockdown avant Secure Boot : les clés MOK sont alors ignorées et le pilote ne se charge plus [rapporté, Bazzite].

## Protocole d'essai sur la machine AMD

PC 100 % AMD, sur une installation fraîche de Fedora 45 GNOME, avec le noyau de Fedora. **À faire par le mainteneur : rien n'est lancé par un agent.** Changer une seule chose à la fois. Le détail du PC et ses relevés ne sont jamais publiés.

Ce qui modifie le système est marqué **[modifie]**. Écrit le 27/12/2026 ; la fonction de relevé et le filtre du plan ont été essayés ce jour-là en lecture seule, `apply` avec ce filtre non.

### Ce qu'il faut savoir avant

**BitLocker**, si Windows est sur ce PC, même sur un autre disque :

- Il peut être actif sans avoir été demandé, même sur Windows Famille, si un compte Microsoft a servi à la configuration ([Microsoft](https://support.microsoft.com/en-us/windows/device-encryption-in-windows-cf7e2b6f-3e70-4882-9532-18633605b7df)). Le vérifier, en administrateur : `manage-bde -status`.
- Récupérer la clé sur [aka.ms/myrecoverykey](https://aka.ms/myrecoverykey) et la garder hors du PC. Microsoft ne peut pas la recréer.
- Le suspendre avant de toucher au BIOS ou d'installer Fedora : `manage-bde -protectors -disable C: -rc 0`. Les données restent chiffrées, mais ne sont plus protégées pendant ce temps. À la fin, depuis Windows : `manage-bde -protectors -enable C:` ([syntaxe](https://learn.microsoft.com/en-us/windows-server/administration/windows-commands/manage-bde-protectors)).
- L'installateur de Fedora ne sait pas réduire une partition BitLocker ([Fedora](https://pagure.io/fedora-workstation/issue/278)) : le faire depuis Windows.
- Lancer Windows par le menu du BIOS : depuis GRUB, il peut demander la clé ([Red Hat](https://bugzilla.redhat.com/show_bug.cgi?id=2049849)).

**LUKS** :

- La phrase de passe ne dépend ni de Secure Boot ni du TPM. Un déverrouillage lié au TPM échoue si la PCR 7 change, donc avec Secure Boot ou ses clés ([systemd](https://www.freedesktop.org/software/systemd/man/latest/systemd-cryptenroll.html)). L'entrée EAC change aussi les mesures de GRUB (PCR 8 et 9). Ne pas l'activer avant la fin de l'essai.
- Taper la phrase avec succès dès le premier redémarrage, surtout avec des caractères sensibles à la disposition du clavier.
- L'entrée EAC garde les options de déverrouillage : vérifié dans une fausse racine seulement. **Non essayé sur un disque chiffré.** Pour isoler les problèmes, installer sans LUKS s'il n'y a rien de sensible.
- Avec LUKS, une fois Fedora installé : `cryptsetup luksHeaderBackup` vers un support **externe et chiffré** (root).

**Le reste** :

- **Ne pas vider le TPM** (« Clear TPM ») : cela détruit ses clés.
- **Clés d'usine** : vérifier qu'elles contiennent les CA UEFI Microsoft et la CA Option ROM, pour que le shim de Fedora et la carte graphique soient acceptés.
- **Autres systèmes** : un système qui lance GRUB directement, ou un ancien shim, peut être refusé avec Secure Boot [supposé].
- **Lockdown** bloque l'accès direct à la mémoire et aux MSR, et l'hibernation : noter les outils matériels qui cessent de marcher.

### 0. Préparer

1. Sauvegarder les données sur un autre disque et vérifier la copie. Préparer une clé USB Fedora 45.
2. Si Windows reste : clé BitLocker récupérée et BitLocker suspendu.
3. **[modifie]** Dans le BIOS, chemins **à confirmer à l'écran** avec la notice de la carte mère. Photographier les réglages, puis :
   - restaurer les clés d'usine de Secure Boot, **puis** activer Secure Boot ;
   - TPM du processeur (fTPM) actif ;
   - IOMMU sur **Enabled** plutôt qu'Auto ;
   - CSM inactif. SVM n'est pas exigé par Epic.

**Écran noir** : brancher l'écran à la carte mère si le processeur a un GPU intégré, puis désactiver Secure Boot. En dernier recours, vider le CMOS, ce qui remet aussi les autres réglages du BIOS.

### 1. Installer Fedora et Pixodrome

1. **[modifie]** Installer Fedora 45, le mettre à jour et redémarrer.
2. Coller cette fonction dans le terminal, et de nouveau après chaque redémarrage. Elle ne fait que lire, sans root, et garde le relevé dans `~/essai-eac` :

```bash
releve() { mkdir -p ~/essai-eac; { date; uname -r; cat /proc/cmdline; mokutil --sb-state; mokutil --list-enrolled | grep Subject:; head /sys/kernel/security/{lockdown,lsm} /proc/sys/kernel/{tainted,kexec_load_disabled} /sys/class/tpm/tpm0/pcr-sha256/{4,7,8,9,14}; ls /sys/class/iommu; pixodrome-cli eac; } > ~/essai-eac/"$1".txt 2>&1; tail -n 70 ~/essai-eac/"$1".txt; }
```

3. **[modifie]** Installer la [version d'essai](https://github.com/Chevek/pixodrome/releases/tag/v0.1.0-test.1), puis lancer `releve 1-avant` :

```bash
sudo dnf install https://github.com/Chevek/pixodrome/releases/download/v0.1.0-test.1/pixodrome-0.1.0-0.20261227162810.x86_64.rpm
```

Attendu : « SecureBoot enabled », `[integrity]` sans argument, et des conditions manquantes, car l'entrée EAC n'existe pas encore.

### 2. Ajouter l'entrée EAC

1. **[modifie]** Appliquer seulement cette entrée. Le dépôt Terra vient avec elle, car le plan ne permet pas de le refuser. À la question sur Secure Boot, répondre Entrée :

```bash
R=$(pixodrome-cli plan --json | python3 -c 'import json,sys; print(*("--refuse "+m["id"] for m in json.load(sys.stdin)["retained"] if m["mode"]!="essential" and m["id"]!="eac-boot-entry"))')
pixodrome-cli apply --add eac-boot-entry $R
```

2. Avant de confirmer, vérifier que seuls `terra` et `eac-boot-entry` sont retenus. Sinon, s'arrêter.
3. Redémarrer sur **l'entrée habituelle** et lancer `releve 2-habituelle`. Attendu : tout marche comme avant.

### 3. Démarrer l'entrée EAC

1. Redémarrer et choisir « Fedora (Easy Anti-Cheat) », en bas du menu. Si le menu n'apparaît pas, appuyer sur Échap au démarrage.
2. Lancer `releve 3-eac`. Attendu : toutes les conditions connues sont réunies. Sinon, suivre la correction affichée avant de lancer le jeu.
3. Vérifier écran, son, réseau, Bluetooth, veille et outils matériels. En cas d'échec, redémarrer sur l'entrée habituelle.

### 4. Le jeu

Lanceur AppImage d'Epic, **jamais en root**. Accepter le service d'EAC. À chaque essai, une vraie partie entière, pas seulement le salon. Lancer `releve` avant, par exemple `releve 4-A`.

| Essai | Démarrage | Question |
|---|---|---|
| A | Entrée EAC | Le jeu marche-t-il ? |
| B | Entrée habituelle | Texte exact du refus |
| C | Entrée EAC sans `intel_iommu=on` | **Exigé sur AMD ?** S'il est refusé, essayer aussi `amd_iommu=on` à la place |
| D | Entrée EAC sans `module.sig_enforce=1` | Peut-on le retirer du crochet ? |
| E | Entrée EAC, après une mise à jour du noyau | L'entrée suit-elle ? |

- **Si A échoue, s'arrêter là** et noter le message : C et D n'apprendraient rien.
- **C et D** : dans le menu, sélectionner l'entrée EAC, appuyer sur `e`, effacer seulement ce texte, puis `Ctrl+X`. Cela ne vaut que pour un démarrage. Le clavier y est sans doute en QWERTY. Le contrôle EAC signale un manque pour C, pas pour D.
- **E** : **[modifie]** `sudo dnf upgrade` quand un nouveau noyau sort, puis redémarrer sur l'entrée EAC. `uname -r` doit donner la nouvelle version.

Noter date, versions du jeu, du lanceur et du noyau, et message exact. Journal du lanceur : `~/.local/share/com.epicgames.eglv2/logs/`. **Ne pas publier les relevés, `coredumpctl info` ni la ligne de commande du jeu** : les deux derniers contiennent des jetons de connexion [rapporté].

### 5. Terminer

1. L'entrée habituelle n'a pas changé : démarrer dessus suffit pour revenir au fonctionnement d'avant. Secure Boot et les clés d'usine peuvent rester.
2. **[modifie]** Pour retirer l'entrée EAC, sans utiliser `grubby --remove-kernel` :

```bash
sudo rm /etc/kernel/install.d/97-pixodrome-eac.install /boot/loader/entries/Fedora-pixodrome-eac.conf /var/lib/pixodrome/eac-boot-entry
```

3. Démarrer Windows par le menu du BIOS, puis réactiver BitLocker.
4. Désinstaller le jeu et le service d'EAC s'ils ne servent plus, puis refaire le relevé et le comparer à `1-avant`.

## Écarts avec `secure-boot-eac.md`

- Il ne dit pas que les arguments sont contrôlés **littéralement**, ni pourquoi `intel_iommu=on` reste sur AMD.
- « Une clé reconnue » : ajouter que la chaîne de démarrage compte aussi (rEFInd, ticket 6510).
- `module.sig_enforce=1`, dans notre crochet, n'y est pas expliqué : il vient de la liste de CachyOS, pas du guide d'Epic.
- Les images du 24/12 (7.3.10) sont dépassées : 7.3.11-300 depuis le 25/12/2026.

## Ce qui reste incertain

- Le texte actuel d'Epic, à relire dans un navigateur, et toute évolution depuis le 02/12/2026.
- `intel_iommu=on` sur AMD : très probable, mais pas prouvé ici avant l'essai C.
- L'effet sur EAC de GPU en `identity`, d'un noyau `tainted` et d'une clé personnelle dans db. L'erreur « Machine Owner Key » vue sur un Fedora AMD sans clé ajoutée (Lemmy) : cause inconnue. À surveiller ici.
- Aucune partie entière sur Fedora Workstation, 100 % AMD, noyau Fedora, n'a été trouvée : l'essai serait une première pour nous.
