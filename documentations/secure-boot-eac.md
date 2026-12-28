# Noyau, Secure Boot et Easy Anti-Cheat v2

État au 24/12/2026. « Constaté » : vérifié sur les fichiers ou par simulation. L'entrée EAC a démarré le 27/12/2026 en machine virtuelle, Fedora 44 et 45 (essais K à N de `essai-machine-virtuelle.md`). Le même jour, Fortnite a marché avec elle sur un vrai PC AMD, Fedora 45, pendant trois parties entières (résultats dans `recherche-eac-v2.md`).

## Ce qui démarre, ce qui joue

| Noyau | Secure Boot | EAC v2 |
|---|---|---|
| Fedora | Signé d'origine | Oui, par l'entrée EAC |
| CachyOS, signé avec la clé personnelle | Oui | Non |
| CachyOS, non signé | Non | Non |
| Fedora + module NVIDIA compilé localement (RPM Fusion, Terra) | Oui | Non |
| Fedora + module NVIDIA signé par Universal Blue | Oui, avec sa clé en MOK | Oui, selon des utilisateurs |

## Exigences d'EAC v2

Guide du joueur d'Epic (https://www.easy.ac/support/articles#linux-setup), lu par capture d'écran du mainteneur le 27/12/2026, car il refuse la lecture automatique :

- Toutes distributions : Secure Boot, TPM 2.0 et IOMMU activés dans le BIOS. « Secure Boot must use keys managed by your distribution, not self-signed keys that you generate on your own machine. »
- Fedora : ajouter `lockdown=integrity iommu.passthrough=0 intel_iommu=on sysctl.kernel.kexec_load_disabled=1`, puis redémarrer. **Aucun cas particulier pour AMD.** Pas de `lsm=` ni de `module.sig_enforce=1`.
- Lanceur en Flatpak : installer en plus le service d'EAC sur le système.

`intel_iommu=on` reste donc dans l'entrée EAC sur AMD. Il n'a aucun effet technique : l'IOMMU AMD s'active seule, et `amd_iommu=on` n'est pas une valeur valide. Mais EAC cherche le texte même de l'argument : sans lui, le jeu a refusé de démarrer sur un PC AMD (Fedora 45, 27/12/2026). `module.sig_enforce=1`, repris de la liste de CachyOS, est retiré de l'entrée : le jeu marche sans lui, et le lockdown refuse déjà un module non signé. Preuves et avis contraires : `recherche-eac-v2.md`.

**À éclaircir** : la phrase d'Epic sur les clés créées soi-même vise peut-être aussi une clé personnelle présente dans « db », même si elle ne sert pas à démarrer Fedora. C'est notre organisation (ADR 0005) ; à essayer.

Noyau et modules signés par une clé reconnue, TPM 2.0, Secure Boot, démarrage mesuré, IOMMU sans passthrough, lockdown *integrity*, kexec désactivé, LSM BPF. « Fedora Secure Boot CA » et « Universal Blue » sont dans la liste d'Epic. Sans ces conditions, le jeu affiche une erreur ; Epic annonce qu'il n'y a pas de bannissement.

- Constaté sur Fedora 45 : BPF est déjà dans `CONFIG_LSM` et GRUB est signé par Fedora.
- Ne pas copier le `lsm=` du wiki CachyOS : sa liste omet SELinux.
- Ne jamais ajouter de signature au noyau Fedora. Le paquet `sbctl` de Terra le ferait (crochet `91-sbctl.install` et déclencheur RPM) : il est retiré après l'enrôlement.

## Ce que le moteur lit sans root

Vérifié le 24/12/2026 sur un PC AMD, Fedora 45, avec `pixodrome-cli plan` lancé sans root. À confirmer sur Fedora 44 et sur Intel.

| Détection | Source |
|---|---|
| UEFI | `/sys/firmware/efi` |
| Secure Boot | `SecureBoot`, `SetupMode` et `MokSBStateRT` dans `/sys/firmware/efi/efivars`, avec la même règle que le noyau (`efi_get_secureboot`) |
| Firmware sans Secure Boot | ni `SecureBoot` ni `SetupMode` dans ce dossier, qui contient d'autres variables. `mokutil --sb-state` répond alors « This system doesn't support Secure Boot ». Vu le 27/12/2026 en machine virtuelle Fedora 44 (OVMF sans Secure Boot) |
| Setup Mode | `SetupMode`, même dossier : 1 pour oui. Sans cette variable, non si `SecureBoot` manque aussi (firmware sans Secure Boot), sinon indéterminé |
| Clé personnelle | `db-d719b2cb-3d3a-4596-a3bc-dad00e67656f`, même dossier : contient le certificat de cette installation, lu dans `/var/lib/pixodrome/personal-key.pem`, et `/var/lib/sbctl/keys/db/db.key` existe. Voir « Reconnaître la clé personnelle » |
| Clés MOK | `MokListRT`, `MokListRT1`… dans le même dossier ; la copie de `/sys/firmware/efi/mok-variables` n'est lisible que par root |
| TPM 2.0 | `/sys/class/tpm/tpm*/tpm_version_major` |
| IOMMU | `/sys/class/iommu`, sinon la table `DMAR` (Intel) ou `IVRS` (AMD) dans `/sys/firmware/acpi/tables` (son nom suffit) |
| Niveau x86-64 | `flags` de `/proc/cpuinfo` ; LZCNT y est nommé `abm` et SSE3 `pni` |
| Btrfs | `/proc/self/mounts` |
| Marque | `board_vendor`, `sys_vendor`, `chassis_type` et `product_version` dans `/sys/class/dmi/id`. Le numéro de série n'est jamais lu |

- Le noyau Fedora 45 laisse l'IOMMU d'Intel inactive (`CONFIG_INTEL_IOMMU_DEFAULT_ON` absent). L'entrée EAC l'active avec `intel_iommu=on` : la détection répond donc oui dès que le firmware l'annonce.
- Sur AMD, `/sys/class/iommu` est vide si une option coupe l'IOMMU. La table `IVRS` évite alors d'écarter l'entrée EAC sans nommer l'option : c'est son crochet qui l'explique. Vérifié le 27/12/2026 en machine virtuelle Fedora 45, démarrée avec `amd_iommu=off`.
- Shim découpe une liste de clés trop longue en plusieurs variables : toutes sont lues.
- Une empreinte de programme enrôlée (sans certificat) compte comme une clé inconnue, par prudence.

### Ce que lit le contrôle EAC

`pixodrome-cli eac` lit en plus, sans root, pour le démarrage en cours. Format et conditions : `docs/eac-json.md`.

| Condition | Source |
|---|---|
| Démarrage mesuré | `/sys/class/tpm/tpm*/pcr-*/7`, qui n'est pas nul |
| Arguments et options contraires | `/proc/cmdline` |
| Lockdown et LSM en vigueur | `/sys/kernel/security/lockdown` (le niveau entre crochets) et `lsm` |
| Kexec | `/proc/sys/kernel/kexec_load_disabled` |
| IOMMU en service | une unité dans `/sys/class/iommu` ; les tables `DMAR` et `IVRS` ne suffisent pas |
| Entrée EAC installée | le témoin `/var/lib/pixodrome/eac-boot-entry` |
| Signature du noyau démarré | les signatures à la fin de `/boot/vmlinuz-VERSION`, avec la version de `/proc/sys/kernel/osrelease` |
| Signature des modules chargés | `modinfo`, pour chaque nom de `/proc/modules` |

Lancé le 27/12/2026 sur un PC AMD, Fedora 45 : tout se lit sans root. Le même jour, en machine virtuelle Fedora 44 et 45 avec TPM 2.0 et IOMMU : 5 conditions manquent sur l'entrée habituelle, les 15 sont remplies sur l'entrée EAC, et chaque ligne concorde avec l'état lu séparément en root. Mêmes résultats ce jour-là sur un vrai PC AMD, Fedora 45. Non essayé : un PC Intel.

Signatures du noyau et des modules :

- Le moteur lit lui-même le fichier du noyau : une installation normale de Fedora 44 ou 45 n'a ni `pesign`, ni `sbverify`, ni la commande `openssl`.
- Noyau reconnu si une de ses signatures nomme « Fedora Secure Boot CA 20200709 », l'autorité qui a émis le certificat « kernel-signer », ou « ublue kernel ». Un noyau signé une seconde fois sur place reste reconnu : ce qu'en pense EAC n'est pas connu.
- Module reconnu si son signataire est « Fedora kernel signing key » ou « ublue kernel ». La clé des modules de Fedora change à chaque noyau, seul son nom est stable.
- Seuls les noms sont comparés. La signature elle-même est vérifiée au démarrage, par Secure Boot. Un noyau compilé ailleurs avec les sources de Fedora peut donner le même nom à ses modules : c'est la signature du noyau qui le révèle.
- `modinfo` lit le fichier installé, pas le module en mémoire. S'il a été remplacé depuis le démarrage, la réponse vaut pour le nouveau.
- Les signataires des modules propres au noyau OGC ne sont pas relevés : à faire avant de le proposer.

Vérifié le 27/12/2026, sans root :

- Un PC AMD, Fedora 45 : noyau et modules reconnus, contrôle complet en 0,4 s.
- Machines virtuelles avec Secure Boot actif, Fedora 44 (noyau 7.3.11-200.fc44, `kmod` 34.2-4) et 45 (7.3.11-300.fc45, 34.2-6) : noyau et modules reconnus, contrôle complet en moins de 0,2 s.
- Les mêmes en Setup Mode, avec trois modules de Fedora modifiés et chargés : signé par une clé locale, sans signature, et fichier retiré après le chargement. Chacun est nommé avec le bon résultat.
- Machine virtuelle Fedora 45, noyau CachyOS 7.4.0-5 signé par la clé personnelle : noyau et 74 modules non reconnus, comme attendu. Sur l'entrée EAC, avec cette clé dans « db », les 15 conditions sont remplies et la clé fait l'objet d'une remarque. Ce qu'en pense EAC n'est pas connu.
- Non essayé : un vrai pilote NVIDIA, DisplayLink ou une carte de capture. Ces cas sont testés sur machine simulée seulement.


Pour retirer une option bloquante, le contrôle donne `sudo grubby --update-kernel=ALL --remove-args=intel_iommu=off`, avec le texte entier de l'option, puis la commande qui refait l'entrée EAC. Avec le nom seul, `grubby` retire toutes les valeurs : `intel_iommu=on` partait donc aussi de l'entrée EAC, et le contrôle renvoyait sans fin vers elle. `--args=intel_iommu=off` a le même effet. Avec le texte entier, `grubby` ne retire qu'un exemplaire à chaque fois qu'il est nommé : un doublon est donc nommé deux fois. Vérifié le 27/12/2026 en conteneur (cas `eac_options`), Fedora 44 (`grubby` 8.40-88) et 45 (8.40-91), pour `intel_iommu=off`, `iommu=soft,off`, `lsm=lockdown,yama` et `amd_iommu=off` en double : l'option part des entrées et de `/etc/kernel/cmdline`, les autres valeurs restent, et l'entrée se refait.

### Empreintes des clés reconnues

SHA-256 du certificat DER, comparées par le moteur :

| Clé | Empreinte | Source |
|---|---|---|
| Fedora Secure Boot CA 20200709 | `a3b384810d48f1666d5df01c0684c5f5325b57ef5dee5223d9bf66aeefef332e` | Extraite le 24/12/2026 de `shimx64.efi`, paquets signés `shim-x64` 16.1-5 (Fedora 44) et 16.1-7 (Fedora 44 et 45). `openssl verify` confirme qu'elle a émis le certificat qui signe le noyau 7.3.9-300.fc45. |
| Universal Blue, `KSIGN_20240711` | `4e5c68474cb133fd8984d9599762cece9100c3e6cd8a9709aeaabd85dd9e70d1` | `system/keys/ublue-secure-boot.der` |

Shim ajoute lui-même la clé de Fedora à `MokListRT` : elle y figure même si l'utilisateur n'a rien enrôlé.

## Enrôler la clé personnelle en Setup Mode

**Non essayé sur un vrai firmware.** Essayé à la main le 25/12/2026 en machine virtuelle : Fedora 45, noyau 7.3.10-300.fc45, `sbctl` 0.18-4, OVMF `edk2-ovmf` 20261117-3. Les commandes `sbctl` du catalogue y échouaient de deux façons, corrigées depuis :

- si seule la clé PK est effacée, le noyau protège les fichiers des clés restantes (KEK, db), et `sbctl` refuse : « File is immutable ». Il faut `chattr -i` sur ces fichiers ;
- `--firmware-builtin` échoue si le firmware n'expose pas ses clés d'usine (`dbDefault`, `KEKDefault`), comme OVMF. L'option n'est donc donnée que si elles existent. Le cas où elles existent n'est pas essayé.

Ainsi corrigées, elles enrôlent la clé à côté de celles de Microsoft, PK seule effacée ou toutes les clés absentes. Au redémarrage, ce firmware réactive Secure Boot de lui-même, et le noyau de Fedora démarre.

Le même jour, le mainteneur a essayé l'application complète sur Fedora 45 en machine virtuelle : clé enrôlée, Secure Boot actif et noyau CachyOS signé démarré (essais A et B de `essai-machine-virtuelle.md`).

Les plans ci-dessous sont testés sur machine simulée (25/12/2026). La détection du Setup Mode se lit sans root, sur Fedora 45 aussi. Depuis le 27/12/2026, ce plan attend un choix : essayé le même jour en machine virtuelle Fedora 45, GNOME et KDE (essais A, B et K).

`sbctl enroll-keys` exige le Setup Mode, et le noyau considère alors Secure Boot comme inactif. Le plan suit donc deux passages :

1. Secure Boot actif, hors Setup Mode, clé absente : le noyau CachyOS et cette clé ne viennent que si l'utilisateur les ajoute (ADR 0008). La clé et ce qui en dépend et reste à faire (noyau CachyOS, signature, réglages) sont alors mis de côté, le reste est appliqué. Le plan annonce l'étape, et `pixodrome-cli apply` montre les gestes à suivre juste avant de proposer le redémarrage (voir plus bas).
2. En Setup Mode : la clé, le noyau et sa signature ne sont retenus que si l'utilisateur ajoute CachyOS, comme avec Secure Boot actif. Sans choix, le plan montre les deux usages, jeux protégés ou CachyOS, et les options `--add` de chacun (ADR 0008) ; `pixodrome-cli apply` le demande avant de montrer le plan (voir « L'usage en Setup Mode »). Une fois la clé enrôlée, seul le redémarrage normal est proposé, puis une nouvelle analyse vérifie Secure Boot (voir « Après l'enrôlement »). À l'inverse, si le plan n'enrôle pas de clé, il faut restaurer les clés d'usine pour réactiver Secure Boot.

Une clé déjà dans la base « db » ne redemande pas le Setup Mode. Si sa vérification ne répond pas, elle est mise de côté : ses commandes échoueraient hors Setup Mode. Si le Setup Mode est indéterminé, ce qui en dépend est écarté, sans rien deviner. Pixodrome ne désactive jamais Secure Boot.

### Le chemin vers le Setup Mode, par marque

Le Setup Mode s'obtient en effaçant la clé PK, souvent dans un menu « Custom Mode », qui n'est pas cet état. **Aucun de ces chemins n'est essayé sur un vrai PC** : ils viennent des sources ci-dessous, lues le 25/12/2026, et Pixodrome le dit à l'utilisateur. Un chemin faux serait pire qu'une consigne générale : seuls les ordinateurs décrits par une source ont le leur.

| Code | Chemin | À éviter | Source |
|---|---|---|---|
| `asus-desktop` | `F7`, Boot, Secure Boot, Secure Boot Mode = Custom, Key Management, « Clear Secure Boot Keys » | « Install Default Secure Boot Keys » | [ASUS](https://www.asus.com/support/faq/1050047/) |
| `asus-laptop` | `F7`, Security, Secure Boot, Key Management, « Reset To Setup Mode » | « Restore Factory Keys » | même page |
| `msi-desktop` | `F7`, Settings, Security, Secure Boot, Secure Boot Mode = Custom, Key Management, « Provision Factory Default keys » = Disabled, « Delete all Secure Boot variables » | « Enroll all Factory Default keys » | [Manuel MSI des cartes AM5](https://download-2.msi.com/archive/mnu_exe/mb/AMDAM5BIOS.pdf) ; le réglage « Provision » vient d'une photo du [wiki CachyOS](https://wiki.cachyos.org/configuration/secure_boot_setup/) |
| `gigabyte-desktop` | Boot, Secure Boot, Secure Boot Mode = Custom, « Reset To Setup Mode » ; refuser « reset without saving », puis Save & Exit, Boot Override | « Restore Factory Keys » | Texte et photo du wiki CachyOS seulement |
| `thinkpad` | Security, Secure Boot, « Reset to Setup Mode » | « Clear All Secure Boot Keys », qui efface aussi la liste d'interdiction (dbx) ; « Restore Factory Keys » | [Lanzaboote](https://nix-community.github.io/lanzaboote/getting-started/enable-secure-boot.html) |
| `framework-laptop` | « Administer Secure Boot », effacer un par un les éléments de PK, KEK et DB, pas ceux de DBX | « Erase all Secure Boot Settings » ; « Restore Secure Boot to Factory Settings » | Lanzaboote, et [un utilisateur](https://community.frame.work/t/putting-secureboot-into-setup-mode-breaks-several-efi-tools/62033) : après « Erase all », Linux ne lit plus `SetupMode` |
| `null` | Consigne générale, avec les noms possibles | Les trois noms des clés d'usine | |

- **La liste des programmes interdits (dbx)** : sur ces chemins, l'effacement peut l'emporter aussi. Secure Boot ne refuse alors plus les programmes connus comme dangereux.
  - **MSI** : le manuel le dit. « Delete all Secure Boot variables » efface « PK, KEK, db, dbt, dbx ».
  - **ASUS**, fixes et portables : la page annonce « the deletion of all Secure Boot key databases », sans nommer dbx. C'est donc probable, pas affirmé.
  - Les commandes de Pixodrome ne la remettent pas : `sbctl enroll-keys --firmware-builtin` ne reprend que db et KEK ([manuel de sbctl](https://github.com/Foxboron/sbctl/blob/master/docs/sbctl.8.txt)).
  - Retour par `fwupd` : LVFS distribue des mises à jour de dbx signées par la KEK de Microsoft ([documentation de fwupd](https://github.com/fwupd/fwupd/blob/main/docs/uefi-db.md)), et Pixodrome enrôle cette clé. Aucune source ne dit qu'elles rétablissent une liste effacée, et ce n'est pas essayé : l'application ne le promet pas. Sources relues le 25/12/2026.
- **Gigabyte** : aucun document du fabricant n'a pu être lu (accès refusé). Le CSM doit être désactivé d'après des guides de tiers. Pixodrome ne le dit pas : Secure Boot est déjà actif quand ces étapes s'affichent.
- **MSI** : le wiki CachyOS conseille aussi le réglage de compatibilité « maximum security ». Le manuel MSI n'en parle pas, donc le texte non plus.
- **ThinkPad** : la page d'aide de Lenovo (ht509044) refuse la lecture automatique. « Restore Factory Keys » n'est connu que par des résumés de recherche.
- Sans chemin, faute de source : portables MSI et Gigabyte, autres Lenovo, Framework Desktop, mini-PC et tout-en-un.

La marque est celle de la carte mère (`board_vendor`). Si le fabricant de l'ordinateur (`sys_vendor`) est nommé et différent, il a pu changer le firmware : consigne générale. Le type de boîtier sépare fixes et portables, et « ThinkPad » se lit dans `product_version`. Noms de fabricants lus dans la base matérielle de systemd (Fedora 45) et le code du noyau ; que Framework se nomme aussi dans `board_vendor` reste à confirmer. Détection testée sur machine simulée seulement.

### Reconnaître la clé personnelle

`sbctl` donne le même nom, « Database Key », à toutes ses clés. Celle d'une autre installation de Linux passait donc pour la nôtre, et chaque signature échouait ensuite. `system/pixodrome-personal-key`, sans root, cherche maintenant le certificat lui-même dans la variable `db` du firmware, et exige que la clé privée existe. La détection `personal-key` suit les mêmes règles.

- Le dossier de `sbctl` est lisible par tous, mais pas `db.key` ni `db.pem` (mode 0400) : l'existence de la clé privée se voit donc sans root. Constaté le 25/12/2026 en conteneur Fedora 45, `sbctl` 0.18-4.
- **Ne pas utiliser `mokutil --db` après un enrôlement.** `mokutil` 0.7.2 lit d'abord `/sys/firmware/efi/mok-variables/db`, la copie des clés faite au démarrage, et seulement à défaut `efivars`. Cette copie est réservée à root (mode 0400) : root ne voit donc la nouvelle clé qu'au démarrage suivant, alors qu'un utilisateur ordinaire la voit tout de suite. Constaté le 25/12/2026 en machine virtuelle Fedora 45, après un passage en Setup Mode qui n'efface que PK : 5 clés pour root, 6 pour l'utilisateur, au même moment. La signature du noyau était notée en échec alors qu'elle avait réussi. Source : `mok_get_variable` et `list_keys_in_var`, dans `src/util.c` et `src/mokutil.c`. Sans aucune clé au démarrage, il n'y a pas de copie, donc pas d'erreur : c'est sans doute pourquoi l'essai en `setup-mode` ne la montrait pas.
- **Machine préparée par la première version**, sans copie publique : seul le nom est comparé. La première signature publie la copie, et échoue si le firmware a une autre clé ; l'analyse suivante demande alors d'enrôler la bonne. Un seul échec, jamais répété.
- **Clé privée absente** : `sbctl create-keys` ne recrée rien tant que son dossier existe, et réussit pourtant (constaté dans le même conteneur). Pixodrome supprime donc ce dossier avant de créer des clés.
- Tant que la clé est à enrôler, tout ce qu'elle signe est à signer de nouveau dans la même application.

Vérifié le 25/12/2026 dans des conteneurs Fedora 44 et 45 (`tests/containers/leftovers.sh`, cas `secure_boot_key` et `boot_states`) : autre clé du même nom, clé privée absente, clé recréée puis noyau CachyOS signé de nouveau. Le firmware était simulé.

### Après l'enrôlement : vérifier Secure Boot

En machine virtuelle, Secure Boot se réactive seul au redémarrage. Certains vrais firmwares demandent de le faire à la main : Pixodrome le vérifie donc à l'analyse suivante, au lieu de le supposer.

- **Secure Boot actif** : rien n'est demandé.
- **Clé enrôlée, Secure Boot inactif, hors Setup Mode** : une information montre comment le réactiver et propose de redémarrer dans les réglages du firmware. Elle s'affiche aussi si l'utilisateur l'a désactivé exprès, ou seulement dans shim (`mokutil --disable-validation`) ; dans ce dernier cas, il est déjà actif dans le firmware, et les étapes disent alors de ne rien changer.
- **Quelque chose que Secure Boot refuserait, et que le plan laisse ainsi** : pas d'invitation. Dès que la clé est enrôlée ou va l'être, le redémarrage normal n'est pas proposé non plus, car il peut réactiver Secure Boot tout seul. Le plan et le bilan disent quoi faire :
  - signature refusée par l'utilisateur : l'appliquer aussi ;
  - noyau CachyOS incompatible déjà installé, avec une carte NVIDIA : le retirer avec DNF, après avoir démarré sur le noyau Fedora s'il est en cours d'utilisation ;
  - pilote NVIDIA compilé avec une autre clé : voir plus bas.
  - un noyau CachyOS refusé ne compte plus ici si le noyau Fedora est celui par défaut, ou va le devenir avec ce plan : l'ordinateur démarre alors sans lui.
- La clé enrôlée compte comme Secure Boot actif pour les règles du catalogue : la signature reste retenue, et le noyau CachyOS pour NVIDIA reste exclu.

Ne pas restaurer les clés d'usine : cela effacerait la clé personnelle.

| Code | Réactiver Secure Boot | Source, lue le 25/12/2026 |
|---|---|---|
| `asus-desktop` | `F7`, Boot, Secure Boot, « OS Type » = « Windows UEFI mode » (« Other OS » désactive) ; laisser « Secure Boot Mode » sur Custom | [ASUS](https://www.asus.com/support/faq/1049829/), [ASUS](https://www.asus.com/support/faq/1050047/) et [wiki CachyOS](https://wiki.cachyos.org/configuration/secure_boot_setup/) |
| `asus-laptop` | `F7`, Security, Secure Boot, « Secure Boot Control » = Enabled | [ASUS](https://www.asus.com/support/faq/1050047/) |
| `msi-desktop` | `F7`, Settings, Security, Secure Boot, « Secure Boot » ; laisser « Secure Boot Mode » sur Custom, car Standard charge les clés d'usine | [Manuel MSI des cartes AM5](https://download-2.msi.com/archive/mnu_exe/mb/AMDAM5BIOS.pdf) |
| `thinkpad` | Security, Secure Boot, « Secure Boot » | [Lanzaboote](https://nix-community.github.io/lanzaboote/getting-started/enable-secure-boot.html) |
| `framework-laptop` | « Administer Secure Boot », « Enforce Secure Boot » | Lanzaboote, même page |
| `gigabyte-desktop`, `null` | Consigne générale : aucune source ne nomme ce réglage | |

**Aucun de ces chemins n'est essayé sur un vrai PC**, et tout ce parcours n'est testé que sur machine simulée (25/12/2026).

### Choisir l'état de Secure Boot, et en changer

L'état de Secure Boot est un choix d'usage. Pixodrome part de celui qu'il trouve, dit ce qu'il permet et empêche ici, et accompagne qui veut changer. Il ne recommande aucun état et ne change jamais le réglage lui-même (ADR 0008).

| | Secure Boot actif | Secure Boot inactif |
|---|---|---|
| NVIDIA | noyau Fedora, « Protected Games », jeux EAC v2 | noyau CachyOS, « Performance », pas de jeux EAC v2 |
| AMD, Intel | noyau Fedora, jeux EAC v2 ; CachyOS en plus, sur demande | noyau CachyOS, pas de jeux EAC v2 |

Ce que disent les textes, et d'où cela vient (sources lues le 25/12/2026) :

| Affirmation | Source |
|---|---|
| Fortnite sous Linux exige Secure Boot (EAC v2) | [Epic, Fortnite](https://onlineservices.epicgames.com/news/eac-linux-v2-brings-fortnite-to-linux-in-beta), [Epic, EAC v2](https://onlineservices.epicgames.com/news/introducing-easy-anti-cheat-linux-v2) |
| Battlefield 6 l'exige sous Windows | [EA](https://www.ea.com/games/battlefield/battlefield-6/news/secure-boot-information) |
| Secure Boot contrôle ce qui démarre ; sans lui, une protection manque | [Microsoft](https://support.microsoft.com/en-us/windows/secure-boot-overview-a8ff1202-c0d9-42f5-940f-843abef64fad) |
| Avoir la clé de récupération BitLocker et suspendre BitLocker avant de changer | [Microsoft](https://learn.microsoft.com/en-us/windows/security/operating-system-security/data-protection/bitlocker/faq) |
| CachyOS peut améliorer la réactivité quand le processeur est très occupé ; aucun gain d'images par seconde n'est démontré | [margine.dev](https://margine.dev/docs/kernel-performance/), dont l'auteur teste son propre produit |

`pixodrome-cli apply` demande, avant la confirmation du plan, de garder l'état ou de le changer. « Garder » est la réponse par défaut. La question n'est pas posée sans UEFI, si le firmware ne connaît pas Secure Boot, avec `--yes`, en Setup Mode, si un redémarrage est attendu ou si l'état est illisible. Exception : Secure Boot est inactif et une application précédente n'a pas abouti (`unfinished`). « Changer » reprend alors la préparation.

#### L'usage en Setup Mode

En Setup Mode, `pixodrome-cli apply` pose une autre question, avant le plan, car la réponse le change : jouer aux jeux protégés (`p`), utiliser CachyOS (`c`), ou ne rien choisir (Entrée). Avec NVIDIA, « CachyOS » n'apporte que « Performance », et la question le dit. Un usage impossible n'est pas proposé. La réponse ajoute les mêmes modifications que `--add`.

Avec NVIDIA et une clé MOK inconnue, celle d'`akmods` si le pilote vient de RPM Fusion ou de GNOME Logiciels, jouer demande deux passages :

1. répondre `p` : clé d'Universal Blue, « Protected Games », puis retrait de la clé d'`akmods`. Redémarrer normalement et confirmer les deux demandes à l'écran MOK. Le redémarrage dans le firmware n'est pas encore proposé ;
2. relancer Pixodrome, toujours en Setup Mode : il retient l'entrée EAC, quelle que soit la réponse à la question, sauf « CachyOS ». Ensuite seulement, restaurer les clés d'usine et activer Secure Boot.

Si seule la suppression a été confirmée, le second passage redemande la clé d'Universal Blue. Si elle ne l'a pas été, l'usage est proposé de nouveau, en deux passages. Avant le redémarrage, la question n'est pas reposée : pour un code perdu, relancer avec l'option `--add` que le texte nomme.

Secure Boot est inactif pendant ces deux passages, mais les demandes MOK sont les mêmes. Shim ouvre l'écran MOK dès qu'une demande existe, sans regarder l'état de Secure Boot (`check_mok_request`, appelé par `import_mok_state`, shim 16.1, lu le 27/12/2026). La clé enrôlée est gardée à part des clés du firmware : elle devrait donc rester après la restauration des clés d'usine, et le pilote se charger une fois Secure Boot actif. Vérifié le 27/12/2026 en machine virtuelle Fedora 45, avec une fausse carte et une vraie clé d'`akmods` (essai N) : l'écran MOK en Setup Mode, les deux passages, la clé gardée après le retour aux clés d'usine, et le module `nvidia` accepté par le noyau, Secure Boot actif. **Non essayé** : un firmware réel, une vraie carte. Le même jour, dans des conteneurs Fedora 44 et 45 qui annoncent le Setup Mode, avec de faux `mokutil` et firmware (`tests/containers/leftovers.sh`, cas `signed_rpmfusion`) : le plan nomme le pilote, celui de RPM Fusion est vraiment remplacé, les deux demandes sont faites dans l'ordre, puis l'entrée EAC est retenue une fois la clé inconnue partie. Une clé inconnue autre que celle d'`akmods` arrête tout avant le téléchargement.

Elle n'est pas posée avec `--yes`, si les options `--add` y répondent déjà, si un redémarrage est attendu, avec une clé personnelle déjà enrôlée ou hors Setup Mode. Les étapes vers le Setup Mode disent de choisir « CachyOS » au retour, ou de relancer la même commande. Vérifié le 27/12/2026 en machine virtuelle : la question en Setup Mode, `--add` qui y répond, et ces étapes (essais A, B, J et K). Le reste est testé sur machine simulée.

#### Deux passages avec Secure Boot actif

Avec NVIDIA et une clé MOK inconnue, ajouter « Protected Games » demande aussi deux passages : redémarrer, confirmer les deux demandes à l'écran MOK, puis relancer Pixodrome, qui retient l'entrée EAC s'il ne reste aucune clé inconnue. Le plan et le bilan l'annoncent, sans parler du firmware, où rien n'est à faire. Rien n'est annoncé si l'entrée ne viendrait pas : TPM 2.0 ou IOMMU absents, entrée refusée. Testé sur machine simulée (27/12/2026).

#### Changer l'état

« Changer » n'applique pas le plan. Vers « inactif », rien n'est à préparer : les étapes s'affichent, puis le redémarrage dans le firmware est proposé. Vers « actif », le moteur (`precautions`) cherche ce que Secure Boot refuserait :

1. un noyau refusé est installé, quel que soit le noyau CachyOS : `kernel-fedora-default` d'abord, puis les étapes aussitôt ;
2. un pilote NVIDIA autre que « Protected Games », ou celui de RPM Fusion : la clé d'Universal Blue et « Protected Games » d'abord, avec le retrait de la clé d'`akmods` si une clé inconnue est enrôlée. Il faut alors **redémarrer normalement, accepter la clé à l'écran MOK, puis relancer Pixodrome** : le firmware n'est proposé qu'à ce second passage, une fois la clé acceptée. Une clé manquée est redemandée ;
3. la clé personnelle est déjà dans le firmware : ce qu'elle n'a pas signé est un obstacle, et le plan dit quoi faire. Elle ne signe ni « Protected Games », ni le pilote de RPM Fusion : le point 2 vaut alors aussi. « Performance » reste s'il est signé par une clé acceptée.

Une réponse manquante, sur la présence d'un noyau, d'un pilote ou sur sa signature, est un obstacle. Le rappel de réactiver Secure Boot (`turn-secure-boot-back-on`, `secure-boot-still-off`) suit les mêmes règles : `not-ready-for-secure-boot` retient alors le redémarrage dans le firmware. Un pilote que le plan remplace ne compte plus, même signé par une autre clé. Si son remplacement échoue ou ne commence pas, aucun redémarrage n'est proposé, et le plan suivant le nomme de nouveau (testé sur machine simulée, 27/12/2026).

Chaque précaution demande un accord. Si elle échoue, est refusée ou ne peut pas être établie, le redémarrage dans le firmware n'est pas proposé, et le texte dit pourquoi. De même pendant la compilation d'un pilote.

Si une préparation échoue en partie, relancer Pixodrome et répondre de nouveau « changer » ne refait que ce qui manque. Le firmware n'est pas proposé si un redémarrage normal doit venir d'abord : demande en attente à l'écran MOK, pilote qui vient d'être remplacé, ou toute autre modification en attente que le noyau par défaut. Si ce qui n'a pas abouti ne fait pas partie de la préparation, c'est un obstacle : il faut d'abord appliquer le plan habituel.

Avant ce redémarrage, le plan n'annule pas non plus ce qui vient d'être appliqué : `kernel-cachyos-default` est écarté (`undoes-before-restart`) tant que `kernel-fedora-default` attend, sauf avec `--add kernel-cachyos-default`. Défaut vu le 26/12/2026 en machine virtuelle : la clé d'Universal Blue avait échoué, et relancer Pixodrome sans redémarrer remettait CachyOS par défaut sans poser la question. Correction testée sur machine simulée seulement.

Les noms de menus sont ceux du tableau ci-dessus, dans les deux sens. Pour désactiver, seule la valeur « Other OS » d'ASUS (fixes) est nommée par une source ; ailleurs, le texte dit de désactiver le réglage, sans inventer le nom de la valeur. Sans clé personnelle, il ne parle pas du mode « Custom ».

Testé sur machine simulée le 25/12/2026 (`crates/cli/tests/secure_boot.rs`, `crates/engine/tests/real_catalogue.rs`). Vérifié le 26/12/2026 en machine virtuelle Fedora 45 GNOME, sans carte NVIDIA : les deux sens du changement, et Secure Boot activé sans Pixodrome (essais G, H et J de `essai-machine-virtuelle.md`). Vérifié les 26 et 27/12/2026 en machine virtuelle Fedora 45 KDE, avec une fausse carte NVIDIA : l'ordre des étapes, la clé redemandée puis acceptée à l'écran MOK, et Fedora démarré avec Secure Boot actif (essai I). Non essayé : un vrai PC, et le pilote NVIDIA, **non vérifié** sans vraie carte.

#### Pilote NVIDIA compilé avant la clé personnelle

`akmods` signe avec la clé du jour, et ne signe pas de nouveau un module déjà compilé quand la clé change. Vérifié le 25/12/2026 dans des conteneurs Fedora 44 (noyau 7.3.11-200) et 45 (noyau 7.3.11-300), avec le vrai pilote de Terra 620.85.02 et une clé de `sbctl` :

- `akmods --kernels NOYAU` ne fait rien, et le module garde l'ancienne clé ;
- `akmods --force --rebuild --kernels NOYAU` le compile et le signe avec la nouvelle, en 40 secondes environ. `dnf check` ne trouve rien à redire ;
- `modinfo -F sig_key` donne le numéro de série du certificat, sans root.

`system/pixodrome-driver-key check` compare ce numéro avec ceux de `mokutil --db` et `--list-enrolled`, pour chaque noyau installé ; `rebuild` recompile ce qui est refusé. Le plan prévient seulement, sans rien recompiler lui-même : l'utilisateur lance `rebuild` une fois le reste appliqué. Script essayé dans les mêmes conteneurs, avec un faux `mokutil`. Non essayé : le chargement du module avec Secure Boot actif, et le pilote 580.

### Dell : la clé personnelle seulement sur demande

Certains ordinateurs Dell ne démarrent plus une fois leurs clés Secure Boot effacées. Le mainteneur a lu les trois pages en entier le 25/12/2026, dans un navigateur : le site refuse la lecture automatique.

- [258764](https://www.dell.com/support/kbdoc/en-us/000258764/) (version 4, 23/10/2026) : XPS 8950 et 8960 seulement. Écran noir au démarrage et voyant « 3 jaunes, 2 blancs » si « Microsoft Corporation UEFI CA 2011 » ou toutes les clés sont effacées, et que l'écran est branché à la carte graphique. Affichage normal avec la sortie vidéo intégrée. **Réparable** : brancher l'écran à cette sortie ; dans le BIOS, Security, mettre « Secure Boot » et « Custom Mode » sur Enabled, choisir « Reset All Keys » puis Yes, enregistrer, et rebrancher l'écran à la carte graphique.
- [401256](https://www.dell.com/support/kbdoc/en-us/000401256/) (version 7, 08/06/2026) : Dell 14 DC14255, 14 Plus DB04255 et DB14255, 16 Plus DB16255, Pro 14 Essential PV14255 ; Inspiron 14 5425, 5435, 5445, 7425, 7435 et 7445, 15 3515, 16 5625, 5635 et 7635, et 7415 ; Vostro 15 3515, 5415 et 5515. Il faut le Custom Mode, toutes les clés effacées **et** l'installation de certaines versions du BIOS, qui rechargent la PK. Messages : « No Bootable Device » ou « Windows Boot Manager has been blocked by the current security policy ». Corrigé par un BIOS plus récent. Réparation : désactiver Secure Boot, « Expert Key Management », « Reset All Keys », puis réactiver en Deployed Mode.
- [368610](https://www.dell.com/support/kbdoc/en-us/000368610/) (version 2, 23/05/2026) : toutes les plateformes depuis 2012, Alienware compris. Ne parle pas d'effacer les clés, mais de « Reset All Keys », qui réécrit la base « db » active depuis celle d'usine. Avertit d'un risque de ne plus démarrer, et conseille de désactiver BitLocker avant.

Dans les menus Dell, PK, KEK, db et dbx sont des entrées séparées d'« Expert Key Management ». Les pages ne montrent le bouton « Delete » que pour db.

**« Reset All Keys »** est donc le nom Dell du choix à éviter pour garder le Setup Mode ou la clé personnelle. C'est aussi la réparation : elle remet les clés d'usine et retire la clé personnelle. L'application la montre à qui demande la clé, juste avant le redémarrage.

Pixodrome ne sait donc pas quels modèles sont sûrs. Si `sys_vendor` **ou** `board_vendor` commence par « Dell » ou « Alienware », avec Secure Boot actif, hors Setup Mode et clé pas encore enrôlée, la clé et ce qui en dépend sont écartés, sans invitation au Setup Mode. Le noyau Fedora reste.

- **Alienware** : marque de Dell, incluse par prudence. Seule la page 368610 la nomme ; un utilisateur d'un [Alienware 15 R3](https://www.dell.com/community/Alienware/15-R3-erased-secure-boot-values-doesn-t-start/td-p/7616258) signale une panne semblable (lu dans un résumé de recherche seulement).
- **Demander la clé** : `--add secure-boot-key` rend le parcours habituel, avec l'avertissement dans le plan et juste avant les étapes. Hors Setup Mode, elle est donc mise de côté, car ses commandes y échoueraient. Ajouter seulement le noyau CachyOS ne suffit pas.
- **NVIDIA** : si l'utilisateur ajoute le pilote « Performance » sans la clé personnelle, c'est la clé MOK qui le signe : elle ne demande pas d'effacer de clés.
- Le conseil d'effacer la clé PK seule, si le firmware le permet, est déduit de la page 258764 : aucune page ne le décrit, et il n'est pas essayé.

Testé sur machine simulée seulement (25/12/2026), jamais sur un vrai Dell.

## Correctif des modules signés (ticket 101)

Le noyau CachyOS du COPR refuse un module signé par une clé de la base « db », ce que Fedora accepte grâce à un correctif maison. Deux utilisateurs ont confirmé que ce correctif règle le problème (19 et 20/12/2026). Il n'est pas encore dans le COPR officiel : CachyOS avec NVIDIA et Secure Boot reste donc exclu du catalogue. Quand il arrive, retirer `secure-boot`, `setup-mode` et `personal-key` de `when_none` dans `kernel-cachyos-gcc` et `nvidia-with-secure-boot` de `kernel-cachyos-lts`, et ajouter ces noyaux à `kernel-cachyos-signing`.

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

**Quand une mise à jour est annoncée.** `check` compare les versions, sans télécharger l'image : le noyau dans l'étiquette `ostree.linux`, et le module (`nvidia_akmod_evr`, par exemple `3:620.85.02-3.fc45`) dans `io.github.ublue-os.akmods.fingerprint-inputs`, la même que celle du paquet `kmod-nvidia`. Étiquettes lues le 27/12/2026 sur les images `open` et `lts`, 44 et 45. Universal Blue reconstruit souvent une image à l'identique, et l'empreinte seule faisait alors télécharger 800 Mo pour rien.

- Noyau plus récent, ou même noyau et pilote plus récent : mise à jour disponible. Un noyau plus ancien n'en est jamais une, même avec un pilote plus récent.
- Étiquette absente ou illisible : réponse indéterminée (12). Le pilote en place reste.
- Relancer les commandes de la modification ne télécharge rien si rien n'est plus récent.
- Avant la première installation, `older-kernel` compare le noyau de l'image au plus récent parmi celui en cours et les noyaux Fedora installés. Le plan prévient s'il est plus ancien ou inconnu (`docs/plan-json.md`). `skopeo` vient donc avec le paquet de Pixodrome.

**Dans GRUB**, le titre des noyaux sans ce module commence par `[no NVIDIA driver]`, au début, car GRUB coupe les titres longs. `system/96-pixodrome-nvidia-titles.install`, copié dans `/etc/kernel/install.d` avec `pixodrome-driver-module`, suit les ajouts et retraits de noyaux ; le greffon `actions` de DNF le relance quand `kmod-nvidia` arrive ou part. Sans carte NVIDIA, sans ce pilote, ou si aucun noyau n'a son module, les titres sont ceux de Fedora. L'entrée EAC garde le sien. Une installation faite par un Pixodrome plus ancien n'a ces titres qu'à la prochaine exécution des commandes du pilote.

Vérifié le 28/12/2026 en conteneur, Fedora 44 et 45 (`tests/containers/leftovers.sh`, cas `signed_update`), avec une image factice plus ancienne, puis la vraie : noyau plus ancien annoncé, mise à jour annoncée puis faite, titres après chaque étape, y compris un `dnf remove kmod-nvidia` à la main et une entrée refaite par `kernel-install`, puis titres d'origine avec le pilote de Terra. DNF n'y propose ni noyau ni pilote plus récents tant qu'ils sont verrouillés : le retard d'Universal Blue ne bloque pas la mise à jour préalable. Non vérifié : le menu de GRUB à l'écran, une vraie carte.
### Garder la clé MOK en passant à « Performance »

Avec Secure Boot actif, une clé MOK inconnue et le pilote de RPM Fusion, le plan retient la clé MOK au lieu de la clé personnelle, qui demande le Setup Mode, sauf si cette clé est déjà dans le firmware. Les deux pilotes signent avec la même clé, `/etc/pki/akmods/certs/public_key.der` : vérifié en conteneur le 24/12/2026, sur Fedora 44 et 45, pour les remplacements réussis (voir `fedora.md`). Les commandes n'enrôlent la clé que si `mokutil --test-key` ne la dit pas « already enrolled » : essayé avec un faux `mokutil` seulement. Non vérifié sur une vraie carte ni avec Secure Boot actif.

Le plan la retient encore quand le pilote de Terra est déjà appliqué et que celui de RPM Fusion n'est plus là (testé sur machine simulée seulement).

La clé inconnue peut être une autre que celle d'`akmods` : la commande demande alors d'enrôler celle-ci, à confirmer au redémarrage.

### Supprimer une clé MOK et en enrôler une autre

Vérifié le 24/12/2026 en machine virtuelle : Fedora 45 (Cloud), noyau 7.2.11-300.fc45, `shim-x64` 16.1-7, `mokutil` 0.7.2-7, firmware OVMF avec Secure Boot actif, sans carte NVIDIA. Les étapes de l'écran sont les mêmes sur Fedora 44 (25/12/2026, voir plus bas). Un vrai firmware n'est pas essayé. Les essais de cette section et de la suivante ont été faits à la main, avec des scripts de pilotage qui ne sont pas dans le dépôt.

**Un seul redémarrage suffit.** `mokutil --delete` (clé d'`akmods`) et `mokutil --import` (clé d'Universal Blue) enregistrent deux demandes indépendantes, chacune avec son mot de passe. Étapes de l'écran MOK, dont le texte est en anglais :

1. « Press any key to perform MOK management » : appuyer sur une touche dans les 10 secondes. Avec `mokutil --timeout -1`, que Pixodrome lance après chaque demande, cette étape disparaît (voir plus bas).
2. « Enroll MOK », « Continue », « Yes », code MOK.
3. Le menu revient, avec « Reboot » présélectionné : **ne pas valider**, descendre sur « Delete MOK ».
4. « Continue », « Yes », code MOK.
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
- `mokutil --timeout -1`, lancé après la demande, supprime le compte à rebours : le menu s'ouvre directement et attend. Vérifié dans la même machine virtuelle, menu encore ouvert après 14 secondes. Cela ne vaut que pour un démarrage : la variable a disparu après le redémarrage (25/12/2026). Les commandes de Pixodrome le lancent après chaque demande, et seulement après ; s'il échoue, la demande reste valable (essayé avec un faux `mokutil`).
- `--revoke-delete` et `--revoke-import` annulent une demande avant le redémarrage.
- **Clavier à l'écran MOK : presque toujours en QWERTY américain**, quelle que soit la langue de Fedora. Lu dans le code le 24/12/2026, non essayé sur un vrai clavier AZERTY : shim 16.1 reprend les caractères du firmware, et celui d'EDK2 utilise la disposition américaine par défaut. Certains firmwares ont leur propre réglage (Lenovo). RPM Fusion et le README d'`akmods` avertissent aussi du QWERTY.
- Lettres sûres, les seules que Pixodrome tire pour son code : `b c d e f g h j k l n o p r s t u v x`, à la même place sur les dispositions par défaut de nos langues (calculé avec xkeyboard-config 2.48 ; ni bépo, ni Dvorak, ni turc F). À éviter : `a q z w m` (français), `y z` (allemand), `i` (turc), les chiffres (Maj en français) et le pavé numérique (souvent inactif).
- En russe, passer d'abord à une disposition latine : shim réduit chaque caractère à un octet, donc un code en cyrillique ou avec accents n'est jamais accepté.
- Rien ne s'affiche pendant la frappe, pas même des étoiles. Trois essais, de 1 à 256 caractères.

### Donner le code à `mokutil` sans terminal

Vérifié le 25/12/2026 en machine virtuelle (OVMF `edk2-ovmf` 20261117-3, Secure Boot actif, session sans terminal), avec les mêmes résultats sur :

| Fedora (Cloud) | Noyau | `mokutil` | `shim-x64` |
|---|---|---|---|
| 45 | 7.2.11-300.fc45 | 0.7.2-7 | 16.1-7 |
| 44 | 6.19.10-300.fc44 | 0.7.2-3 | 16.1-5 |

**Cela fonctionne.** `mokutil --import` et `--delete` lisent sur l'entrée standard le code **deux fois, avec un retour à la ligne après chacune**, le dernier compris : `printf '%s\n%s\n' "$code" "$code" | mokutil --import clé.der`, où `printf` est la commande interne de bash. Le même code de 6 lettres a servi pour enrôler la clé d'Universal Blue et supprimer une autre clé, au même redémarrage. Il n'était ni dans les arguments ni dans l'environnement d'aucun processus pendant les deux demandes, ni dans la sortie de `mokutil`.

- **Une entrée par appel** : deux `mokutil` ne peuvent pas partager le même tube. Le premier lit tout, le second échoue. Un script qui en lance plusieurs lit d'abord le code avec `read -r`, puis le redonne à chacun.

| Entrée ou situation | Code de retour | Message | Demande enregistrée |
|---|---|---|---|
| Vide, `/dev/null`, fermée, ou lignes vides | 255 | « password should be 1~256 characters », puis « Abort » | Non |
| Une seule ligne, ou pas de retour à la ligne final | 255 | « password doesn't match », puis « Abort » | Non |
| Deux codes différents, puis le bon sur la 3e ligne | 0 | « password doesn't match » | Oui |
| Fichier introuvable | 255 | « Failed to get file status » | Non |
| Fichier qui n'est pas un certificat DER | 255 | « Abort!!! … is not a valid x509 certificate in DER format » | Non |
| Demande identique déjà en attente | **0** | « SKIP: … is already in the enrollment request » ou « deletion request » | Inchangée, **avec l'ancien code** |
| Demande contraire en attente pour la même clé | 0 | « Removed … from MokDel » ou « MokNew » | L'ancienne est annulée, la nouvelle **n'est pas** enregistrée |

- Un échec ne touche pas aux demandes déjà en attente ni à leur code.
- Le code de retour 0 ne prouve donc pas que le nouveau code est enregistré : lire aussi « SKIP » et « Removed ».
- **Un seul code par type de demande** : enrôler une autre clé avec un nouveau code change celui de toutes les clés déjà en attente d'enrôlement. La suppression garde le sien.
- **Code perdu avant le redémarrage** : refaire la demande ne suffit pas. Lancer `mokutil --revoke-import` et `--revoke-delete`, qui réussissent même sans rien à annuler, puis refaire les demandes avec un nouveau code. Vérifié jusqu'à l'écran MOK : l'ancien code y est refusé, le nouveau accepté. Ces commandes annulent aussi les demandes faites par d'autres programmes.
- Annuler **avant** de relancer l'analyse : tant que l'enrôlement est en attente, `mokutil --test-key` répond « already in the enrollment request ». La vérification de `universal-blue-key` compte cette réponse comme « à faire », pour qu'une nouvelle application puisse remplacer un code perdu.
- **Les demandes en attente ne se lisent qu'en root.** `mokutil` crée `MokNew` et `MokDel` en mode 0600. Sans root, `--test-key` répond « is not enrolled » pour une clé demandée, et `--list-new` ou `--list-delete` ne listent rien, avec le code 0 et sans dire que la lecture est refusée. Constaté le 26/12/2026 en machine virtuelle Fedora 45 (`mokutil` 0.7.2-7), essai I, pour `MokNew` ; déduit de la source (`update_request`, `src/mokutil.c`) pour `MokDel`. `universal-blue-key` était donc notée en échec alors que la demande était enregistrée, et le pilote signé n'était pas installé.
- **Code faux à l'écran MOK** : « Password doesn't match », valider « OK » et retaper ; ce message reste affiché au-dessus du nouvel essai. Après trois erreurs, « Failed to enroll keys », puis le menu revient. Avec « Continue boot », Fedora démarre et la demande est perdue.

Non essayés : vrai firmware et vrai clavier, échec d'écriture des variables du firmware (mémoire pleine), Secure Boot désactivé.

**Avant le redémarrage, aucune vérification ne peut dire « enrôlée ».** Le champ `check_pending` du catalogue lit donc la demande après les commandes, **toujours en root** : texte « already in the enrollment request » de `--test-key`, ou empreinte SHA-1 du certificat dans `--list-delete`. Le bilan dit alors « demandée », jamais « appliquée », et un `mokutil` qui réussit sans rien enregistrer est un échec. Essayé le 25/12/2026 avec un faux `mokutil` seulement, qui reprend les textes relevés en machine virtuelle.

### Le code tiré par Pixodrome

`system/pixodrome-mok` est le seul à faire des demandes à `mokutil`. L'assistant root tire le code et le donne sur l'entrée des commandes, qui le passent à ce script. Pour chaque appel, il :

1. ignore une clé déjà enrôlée ; s'il ne reste rien à demander, il n'annule rien. Exception : si cette clé attend d'être supprimée au redémarrage, il annule les suppressions en attente (`--revoke-delete`), sans code, car l'écran MOK n'a alors plus rien à demander. `--test-key` répond en effet encore « already enrolled » : la vérification (`pixodrome-mok --trusted`) lit donc aussi `--list-delete`, et compte une telle clé comme « à faire ». Si seul root peut lire `MokDel`, elle répond « indéterminé » (essayé les 25 et 26/12/2026 avec un faux `mokutil`, `tests/mok.sh`) ;
2. annule toutes les demandes en attente, d'enrôlement et de suppression, puis refait les siennes. Sans cela, une demande ancienne garderait son code, peut-être perdu, et l'écran MOK en demanderait deux. Les demandes d'autres programmes sont annulées aussi : l'avertissement du catalogue le dit, et le script l'écrit quand il en trouve une ;
3. vérifie dans `mokutil` que la demande est enregistrée : un code de retour 0 ne le prouve pas ;
4. supprime le compte à rebours.

**Code perdu** : relancer la même commande avant de redémarrer. Une demande en attente compte comme « à faire » dans le plan, donc elle est refaite avec un nouveau code. Exception : sans Secure Boot, le pilote signé demande lui-même sa clé, et rien n'est à refaire une fois qu'il est là. Choisir alors « Continue boot » : le pilote se charge sans la clé, et le plan la propose une fois Secure Boot actif.

Une interface fermée juste avant l'envoi du code laisse une demande dont personne n'a vu le code. Même remède.

Essayé le 25/12/2026 dans des conteneurs Fedora 44 et 45 (`tests/containers/apply.sh`), avec le RPM, le vrai assistant, `pkexec` et un **faux** `mokutil` : le code montré est celui que `mokutil` reçoit, un nouveau à chaque application, absent des journaux, des arguments et de l'environnement de tous les processus. `tests/mok.sh` essaie de même les commandes du catalogue. Avec le vrai remplacement du pilote de RPM Fusion par le pilote signé, le même jour (`tests/containers/leftovers.sh`, cas `signed_rpmfusion` et `signed_update`) : le script et le faux `mokutil` enregistrent l'enrôlement, puis la suppression. Vérifié les 26 et 27/12/2026 en machine virtuelle Fedora 45, avec le vrai `mokutil` : la demande d'enrôlement de `pixodrome-mok`, et son code accepté à l'écran MOK (essai I de `essai-machine-virtuelle.md`).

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

`system/97-pixodrome-eac.install` s'exécute à chaque ajout ou retrait de noyau et fait pointer l'entrée vers le noyau Fedora le plus récent. Avec le pilote signé, il n'accepte qu'un noyau qui possède le module d'Universal Blue. `tests/eac-entry.sh` le vérifie dans une fausse racine. Le nom de fichier commence par une majuscule pour que GRUB place l'entrée en dernier et ne la choisisse pas par défaut : il compare les noms comme RPM compare les versions, et une majuscule y passe après les chiffres et les minuscules d'un identifiant de machine. Des zéros, choisis d'abord, la plaçaient **en premier** quand cet identifiant commence par une lettre (vu le 27/12/2026 en machine virtuelle).

L'entrée copie les options de démarrage habituelles, puis ajoute celles d'EAC à la fin, une seule fois chacune. Elle laisse de côté celles qui les contredisent : `iommu=pt`, `iommu.passthrough=1` et `lockdown=confidentiality`. Seul le texte exact compte : `iommu=pt2` reste. Le noyau lit `iommu=` comme une liste : `iommu=soft,pt` devient `iommu=soft`. Les entrées habituelles ne changent pas.

Quatre options empêchent l'entrée : `iommu=off`, `amd_iommu=off` et `intel_iommu=off`, seules ou dans une liste (`iommu=soft,off`), et une dernière liste `lsm=` sans `bpf`. Quelqu'un les a mises exprès, souvent pour contourner un défaut du matériel : le crochet ne les retire jamais. Il ne crée pas l'entrée, retire celle qui existe avec son témoin, et nomme l'option. Lancé par Pixodrome (`refresh`), il rend 1, et la modification est en échec dans le bilan ; lancé par `kernel-install`, il rend 0, pour qu'une mise à jour de noyau n'échoue jamais pour cela. Le contrôle EAC a les mêmes règles.

Vérifié le 27/12/2026 dans des conteneurs Fedora 44 et 45 (`tests/containers/leftovers.sh`, cas `eac_options`), avec de vrais noyaux Fedora (6.19.10-300.fc44, 7.3.11-200.fc44, 7.2.11-300.fc45, 7.3.11-300.fc45) et leur mise à jour par DNF : le contenu des entrées, et une entrée d'un ancien crochet refaite. Vérifié ensuite en machine virtuelle, Fedora 44 et 45 : l'entrée démarre (essais K et M).

Ce démarrage a montré un défaut que les conteneurs ne voyaient pas. `20-grub.install` finit chaque entrée par une ligne vide, et GRUB arrête de lire une entrée à sa première ligne vide. Les options ajoutées après elle étaient perdues, `root=` compris : Fedora s'arrêtait dans la console de secours. Le crochet retire donc les lignes vides.

`grubby --update-kernel=ALL --args=…` modifie aussi l'entrée EAC. Une option contraire ajoutée ainsi y reste jusqu'au prochain ajout ou retrait de noyau, et la modification reste « déjà faite ». Le contrôle le dit et donne la commande qui refait l'entrée : `sudo /etc/kernel/install.d/97-pixodrome-eac.install refresh`. Vérifié le 27/12/2026 en machine virtuelle Fedora 45 (essai L). `grubby` peut aussi lui ôter une option : si l'une des siennes manque, le contrôle ne dit plus que ce n'est pas l'entrée EAC, mais donne aussi cette commande (essai O, Fedora 44 et 45).

**Options de TuneD.** Chaque entrée habituelle de Fedora contient la variable de GRUB `$tuned_params`, que copie l'entrée EAC. TuneD y met le `cmdline` de son profil sans appeler le crochet. Relevé le 27/12/2026 en machine virtuelle, Fedora 44 et 45, `tuned` 2.29.0-1 :

- il écrit la même valeur dans `/boot/grub2/grub.cfg` (`set tuned_params="…"`, que GRUB lit en dernier), dans `grubenv` et dans `/etc/tuned/bootcmdline`, lisible par tous ;
- `tuned-ppd`, installé d'origine, remet à chaque démarrage le profil de son mode d'énergie. Un profil choisi avec `tuned-adm profile` ne dure donc que jusque-là, et ses options ne servent qu'à un démarrage, sauf si `/etc/tuned/ppd.conf` le nomme. Dans ce cas, `tuned-adm profile balanced` ne les retire que jusqu'au prochain démarrage ;
- retirer l'option du profil, puis `sudo tuned-adm profile NOM` avec le même nom, la retire partout. C'est ce que conseillent le crochet et le contrôle.

Le crochet lit donc `grub.cfg`, sinon `grubenv`, sans rien en exécuter. Une option bloquante y empêche l'entrée comme les autres. Si une option contraire y est, l'entrée reçoit les autres options du profil à la place de la variable : elle ne suit alors plus le profil jusqu'à ce qu'elle soit refaite. Sinon, elle garde la variable. Le contrôle reconnaît ces options avec `/etc/tuned/bootcmdline`. Vérifié le même jour avec le vrai TuneD, Fedora 44 et 45, démarrages compris (essai O).

Limites : une option contraire reste dans l'entrée si la valeur de TuneD contient des guillemets, une barre oblique inverse ou un dollar ; une autre variable de GRUB n'est pas lue. Le contrôle nomme quand même l'option.

Vérifié le même jour, dans le même cas et avec les mêmes noyaux : `amd_iommu=off` ajouté par le vrai `grubby`, retrait puis installation d'un noyau par DNF, qui réussissent, entrée retirée et raison écrite, échec des commandes de la modification avec l'option nommée, puis option retirée par la commande conseillée, entrée refaite et raison effacée. Vérifié aussi en machine virtuelle Fedora 45, redémarrages compris (essai L). Les autres options bloquantes ne sont essayées que dans une fausse racine (`tests/eac-entry.sh`).

Limite : une option bloquante ajoutée après l'entrée ne la retire qu'au prochain ajout ou retrait de noyau. D'ici là, la modification reste « déjà faite », et seul le contrôle EAC nomme l'option.

Ne pas utiliser `grubby --remove-kernel` pour cette entrée : il retire toutes les entrées du même noyau.

## Le noyau par défaut

Essayé le 25/12/2026 dans des conteneurs Fedora 44 et 45 (`grubby` 8.40-88.fc44 et 8.40-91.fc45), avec de vrais noyaux Fedora et CachyOS et le vrai `grubby`. GRUB lui-même n'a pas démarré.

- `/etc/sysconfig/kernel` (paquet `grubby`) contient `UPDATEDEFAULT=yes` et `DEFAULTKERNEL=kernel-core`. À l'installation d'un noyau, `20-grub.install` puis `95-set-boot-entry.install` écrivent `saved_entry` dans `grubenv`.
- **Avec `UPDATEDEFAULT=yes`, le dernier noyau installé devient celui par défaut, quelle que soit son origine.** Une mise à jour de CachyOS le remet donc par défaut, même sans réglage de Pixodrome.

| Installés l'un après l'autre | Par défaut après chacun |
|---|---|
| Fedora 44 : 6.19.10-300, CachyOS LTO 7.4.0-1, 7.3.11-200, CachyOS 7.4.0-3 | le dernier, à chaque fois |
| Fedora 45 : 7.2.11-300, CachyOS LTO 7.4.0-1, 7.3.11-300, CachyOS 7.4.0-3 | le dernier, à chaque fois |

- Avec `cachy-default.actions` (`kernel-cachyos-default`), CachyOS revient aussi par défaut après une mise à jour du noyau Fedora. Retirer ce fichier ne suffit donc pas pour revenir à Fedora.
- `UPDATEDEFAULT=no` ne suffit pas non plus : le défaut reste sur l'ancien noyau. Quand DNF le retire, `saved_entry` ne désigne plus rien et `grubby` prend la première entrée, celle de CachyOS.

`kernel-fedora-default` installe donc `98-pixodrome-fedora-default.install`, qui passe après ces crochets et remet par défaut le noyau Fedora le plus récent. Avec un pilote NVIDIA, il ne prend qu'un noyau qui a son module (voir plus bas). Vérifié le 25/12/2026 sur Fedora 44 et 45 (`tests/containers/leftovers.sh`, cas `default_kernel`) :

- le noyau Fedora reste par défaut après une mise à jour de CachyOS, et suit celles de Fedora ;
- si le noyau par défaut est retiré, un autre noyau Fedora prend sa place ;
- l'entrée EAC, qui a le même noyau, n'est jamais choisie ;
- sans noyau Fedora utilisable, la modification échoue et ne change rien ;
- `kernel-cachyos-default` l'annule, et inversement.

**Deux entrées pour un noyau.** `grubby --set-default=/boot/vmlinuz-…` prend la première entrée de ce noyau dans son propre ordre (`sort -Vr` sur les noms de fichiers). Celle d'EAC, `Fedora-pixodrome-eac`, passe avant les entrées habituelles si l'identifiant de la machine commence par un chiffre, soit 10 fois sur 16 : elle devenait alors l'entrée par défaut. Constaté le 27/12/2026 en conteneur, Fedora 44 et 45. `system/pixodrome-default-kernel` choisit donc l'entrée habituelle par son numéro (`--set-default-index`), et tout ce qui change le noyau par défaut passe par lui.

La modification échoue aussi, sans rien changer, si `/etc/default/grub` n'a pas `GRUB_DEFAULT=saved` : GRUB ne lirait pas ce choix. Essayé dans une fausse racine seulement (`tests/fedora-default.sh`).

### Jamais un noyau sans son module NVIDIA

Avec une carte NVIDIA et un pilote installé, un noyau ne devient celui par défaut que s'il a le module de ce pilote : signé par Universal Blue pour le pilote signé, de la même version que le pilote pour ceux de Terra et de RPM Fusion. `system/pixodrome-driver-module check [NOYAU]` est seul à le dire, sans root. Les deux choix, Fedora et CachyOS, suivent les mêmes règles (`system/pixodrome-default-kernel`) :

- à la demande, le module qui manque au noyau le plus récent est compilé aussitôt. S'il ne se compile pas, un noyau plus ancien du même choix convient ; sinon la modification échoue ;
- après une mise à jour, le nouveau noyau attend son module. `akmods` le compile en arrière-plan, puis l'arrivée du paquet `kmod-nvidia*` déclenche le changement (greffon `actions` de DNF) ;
- pendant une mise à jour hors ligne, le crochet d'`akmods` ne compile rien, et `akmods.service` ne compile au démarrage que pour le noyau en cours : le nouveau noyau n'aurait jamais son module. Pixodrome active donc `akmods@NOYAU.service`, qui le compile au démarrage suivant, quel que soit le noyau démarré, puis le désactive. Le nouveau noyau ne sert alors qu'au redémarrage d'après ;
- si plus aucun noyau du choix n'a le module, comme après une mise à jour du pilote : avec CachyOS, un noyau Fedora qui l'a prend la place ; sinon le plus récent du choix reste par défaut, et `akmods` compile son module au démarrage, comme avant.

Les scripts sont copiés dans `/etc/kernel/install.d`, et une copie différente de celle du paquet rend la modification « à faire » : une machine déjà préparée reçoit ainsi la nouvelle règle.

Vérifié le 27/12/2026 en conteneur, Fedora 44 et 45 (`tests/containers/leftovers.sh`, cas `default_kernel_nvidia`), avec les vrais noyaux Fedora et CachyOS, `grubby`, `akmods` et le pilote de Terra de la série actuelle : pilote « à faire » sans son module puis réparé, compilation à la demande, attente du module, puis changement à l'arrivée de `kmod-nvidia`. Rien n'exécute les services dans un conteneur : `akmods@NOYAU.service` est seulement activé, et sa commande lancée à la main. Non vérifié : un vrai démarrage, une vraie mise à jour hors ligne, une vraie carte NVIDIA. La série 580 et l'échec de compilation sont essayés dans une fausse racine seulement.

### Module NVIDIA absent au démarrage

Les paquets de Terra bloquent nouveau et nova-core, dans `modprobe.d` et sur la ligne de démarrage. Cela empêche seulement leur chargement automatique : `modprobe nouveau`, par son nom, reste possible.

Les quatre pilotes du catalogue installent donc `pixodrome-nouveau.service` (`system/pixodrome-nouveau`), avant leur transaction, pour qu'il serve même si la compilation échoue. À chaque démarrage sans `/sys/module/nvidia`, après `akmods.service` et `akmods@NOYAU.service`, et avant l'écran de connexion :

- sans carte NVIDIA, il ne fait rien ; sans pilote installé, il se retire lui-même. Il ne part donc pas dans la transaction qui retire le pilote, mais au démarrage suivant ;
- si le module est là, il essaie de le charger ; sinon, ou si cela échoue, il charge nouveau.

Ses scripts sont copiés dans `/etc/pixodrome` : il marche encore si Pixodrome est désinstallé. SELinux n'a pas de règle pour un programme de `/etc` : le service lance donc `/usr/bin/bash` avec le script en argument (règles lues avec `sesearch` sur Fedora 44 et 45, le 27/12/2026 ; pas essayé au démarrage).

Un pilote déjà installé par une version précédente, sans ce service ou avec d'anciennes copies, redevient « à faire » pour Terra et « mise à jour disponible » pour le pilote signé, dont les titres du menu sont comparés de même.

Pendant ce temps, Pixodrome n'applique que la réparation du pilote, avant toute mise à jour du système (`docs/plan-json.md`, « Module NVIDIA manquant »). Pour choisir l'ancien noyau : `sudo grub2-editenv - set menu_show_once=1` montre une fois, pendant 60 secondes, le menu que Fedora cache (lu dans `/etc/grub.d/12_menu_auto_hide`, Fedora 45).

Essayé dans une fausse racine (`tests/nouveau.sh`) et sur l'ordinateur simulé (`crates/cli/tests/driver_module.rs`). Vérifié le 27/12/2026 en conteneur, Fedora 44 et 45 (`tests/containers/leftovers.sh`, cas `default_kernel_nvidia`), avec le pilote de Terra de la série actuelle : le service est activé et `systemd-analyze verify` l'accepte, nouveau est bloqué mais `modprobe -n nouveau` le chargerait, et le noyau qui a le module est nommé. nouveau est dans `kernel-modules`, pas dans `kernel-core`. Le pilote signé et la série 580 n'ont pas été essayés avec ce service. **Non vérifié : l'affichage réel**, le chargement de nouveau et l'ordre des services pendant un vrai démarrage, faute de vraie carte NVIDIA.

### Le pilote « Performance » et le noyau par défaut

Les commandes de « Performance » compilent le pilote pour le noyau en cours. Si ses en-têtes manquent, `system/pixodrome-driver-kernel` le compile pour le plus récent qui a les siens, et met ce noyau par défaut, seulement si le module est là : `akmods` rend 0 même après un échec. Jusqu'au 25/12/2026, ce choix ignorait l'origine du noyau. Constaté ce jour-là dans des conteneurs Fedora 44 et 45 : avec Secure Boot actif, le retour au noyau Fedora fait et les seuls en-têtes de CachyOS présents, `grubby` remettait par défaut le noyau CachyOS 7.4.0-3, que Secure Boot refuse. `akmods` se contente en effet des en-têtes de CachyOS.

Le script ne prend donc qu'un noyau Fedora si Secure Boot est actif, ou illisible, ou si `98-pixodrome-fedora-default.install` est en place. Sans en-têtes de Fedora, il installe `kernel-devel-matched`, qui apporte aussi son noyau, et `kernel-modules` depuis le 28/12/2026 : sans lui, ce noyau n'a ni nouveau ni la plupart des pilotes. Vérifié le 25/12/2026 sur Fedora 44 et 45 (`tests/containers/leftovers.sh`, cas `driver_kernel`), avec les vrais noyaux, `grubby` et `akmods`, et un firmware simulé : le noyau par défaut reste celui de Fedora, et il a le pilote. Non essayé : une vraie carte.

### La série 580 et le noyau CachyOS

Le pilote 580.196.11 ne se compile pas pour le noyau CachyOS courant, 7.4.0 (`recherche-mises-a-jour.md`). Avec une carte de cette série, même à côté d'une carte récente, le catalogue ne propose donc que `kernel-cachyos-lts`, aux processeurs x86-64-v2 et plus récents (décision du mainteneur, 28/12/2026). Le COPR le compile pour x86-64-v2, avec `sched_ext` (configuration du paquet 6.18.70 lue le 28/12/2026, Fedora 44 et 45).

Si le noyau courant est déjà installé :

- le plan retient le noyau LTS, et dit que l'autre reste installé (`superseded-kernel`). Aucune commande ne le retire. L'utilisateur peut le faire une fois démarré sur le noyau LTS : `sudo dnf remove kernel-cachyos-core kernel-cachyos-devel` ;
- `pixodrome-default-kernel cachyos` met le noyau LTS avant les autres noyaux CachyOS tant que le pilote 580 est là, même si un autre a encore son module (`pixodrome-driver-module order`) ;
- si l'ordinateur tourne justement sur le noyau sans module, seule la réparation du pilote est permise, et elle ne peut pas aboutir pour ce noyau. `pixodrome-driver-kernel` essaie alors les autres noyaux qui ont leurs en-têtes, et met par défaut le premier qui réussit. `/var/lib/pixodrome/driver-not-built` note les échecs et `/var/lib/pixodrome/driver-kernel` le noyau choisi, pour que le pilote compte ensuite comme fait. Après le redémarrage sur ce noyau, le plan propose le noyau LTS.

Vérifié le 28/12/2026 en conteneur, Fedora 44 et 45 (`tests/containers/leftovers.sh`, cas `lts_580xx`), avec les vrais noyaux, `grubby`, `akmods` et le pilote 580.196.11 de Terra : réparation sur le noyau 7.4.0-5, qui rend le noyau Fedora 7.3.11 par défaut, puis passage au noyau LTS 6.18.70, compilé et mis par défaut sans aucun retrait, gardé par défaut après une réinstallation de l'autre, et enfin retrait de l'autre par la commande montrée. `uname -r` et la carte étaient simulés. **Non vérifié sur une vraie carte**, ni avec un vrai redémarrage.

Sans partition séparée pour `/boot`, `grubby --default-kernel` répond `/boot/boot/vmlinuz-…` : le crochet ne compare donc que le nom du fichier.

## Secure Boot activé après CachyOS

L'utilisateur installe le noyau CachyOS sans Secure Boot, puis active Secure Boot dans le firmware, sans Pixodrome. Vu le 25/12/2026 en machine virtuelle : Fedora Cloud 44 (noyau 7.3.11-200) et 45 (7.3.11-300), OVMF avec Secure Boot actif, vrais shim et GRUB réglé comme sur Fedora Workstation (menu caché, 5 secondes), noyau CachyOS LTO 7.4.0-3 par défaut. Même résultat sur les deux versions :

1. L'écran affiche « bad shim signature », « you need to load the kernel first », puis « Press any key to continue... ». Viennent ensuite « Failed to boot both default and fallback entries. » et la même invitation.
2. Sans rien toucher, le menu de démarrage apparaît après une vingtaine de secondes. Une touche l'affiche plus vite.
3. Toutes les lignes commencent par « Fedora Linux ». Seule la version, entre parenthèses, distingue les noyaux : celle de CachyOS contient `cachyos`. Avec les flèches, choisir une ligne sans ce mot, puis Entrée : Fedora démarre, Secure Boot actif.
4. Les commandes de `kernel-fedora-default` réussissent. Après `dnf reinstall kernel-cachyos-lto-core` puis un redémarrage, le noyau Fedora démarre seul.
5. `dnf remove 'kernel-cachyos*-core' 'kernel-cachyos*-devel'`, depuis le noyau Fedora, retire le noyau CachyOS et ses entrées. Fedora reste par défaut et démarre seul.

Le plan ne peut pas lire le noyau par défaut sans root. Il voit seulement qu'un noyau CachyOS est installé et que la clé personnelle ne le signe pas. Il retient alors d'office `kernel-fedora-default`, que l'utilisateur peut refuser, et montre les autres issues sans les retenir (ADR 0008) :

| Machine | Issues, dans l'ordre |
|---|---|
| AMD, Intel | rester sur le noyau Fedora ; CachyOS signé, par le Setup Mode ; désactiver Secure Boot |
| NVIDIA avec « Performance » | « Protected Games » ; signer « Performance », par le Setup Mode ; désactiver Secure Boot |
| NVIDIA avec « Performance » déjà signé par une clé MOK | « Protected Games » ; rester sur le noyau Fedora ; désactiver Secure Boot |

- Signer « Performance » ne fait pas démarrer le noyau CachyOS, qui reste écarté avec une carte NVIDIA.
- Une fois CachyOS signé, `kernel-cachyos-default` revient dans le plan et retire le crochet de Fedora. Il revient aussi si Secure Boot est désactivé, mais jamais de lui-même avant le redémarrage qu'attend `kernel-fedora-default`.
- Le noyau CachyOS n'est pas désinstallé. `dnf remove kernel-cachyos-lto` ne retire que le paquet vide de ce nom. La commande montrée est `sudo dnf remove 'kernel-cachyos*-core' 'kernel-cachyos*-devel'`. Un noyau resté sans ce paquet, ou une variante hors du catalogue (`-rt`, `-server`, `-lts-lto`, présentes dans les COPR pour Fedora 44 et 45 le 25/12/2026), est le reste `other-cachyos-kernel` : il compte comme les autres noyaux refusés, et est signé avec eux.
- Sur une image de Fedora pas à jour, l'installation de CachyOS peut échouer : `dracut` s'est arrêté sur deux versions différentes de `zstd` et de `libzstd`. `dnf upgrade`, puis la réinstallation du noyau, ont suffi.

Vérifié le 25/12/2026 dans des conteneurs Fedora 44 et 45 (`tests/containers/leftovers.sh`, cas `refused_kernel`), avec de vrais noyaux et un firmware simulé : retour retenu d'office, noyau Fedora gardé après les mises à jour des deux noyaux, échec sans rien changer faute de noyau Fedora puis réparation une fois `kernel-core` réinstallé, noyau toujours vu et refusé une fois `kernel-cachyos-lto` retiré seul, retrait de CachyOS, puis CachyOS signé de nouveau par défaut, mises à jour comprises. Les variantes hors du catalogue sont essayées avec un faux `rpm` seulement (`tests/catalogue-checks.sh`).

Installer la clé personnelle peut aussi mettre CachyOS à jour : `akmods` exige des en-têtes de noyau (`kernel-devel-matched`), que CachyOS fournit aussi.

Non essayé : un vrai PC, une vraie carte NVIDIA, et le démarrage réel d'un noyau CachyOS signé après cette réparation (essai J de `essai-machine-virtuelle.md`).

## Vérifier sans root la signature et l'entrée EAC

Le certificat de `sbctl` et le dossier des entrées de démarrage sont réservés à root. Les crochets `kernel-install` laissent donc dans `/var/lib/pixodrome/` trois fichiers lisibles par tous, que lit le plan :

| Fichier | Écrit par | Sens |
|---|---|---|
| `personal-key.pem` | Les commandes de la clé personnelle, avant l'enrôlement, et `96-pixodrome-sign.install` | Copie du certificat, jamais de la clé privée. `sbverify` contrôle avec elle **chaque** noyau CachyOS de `/boot` : un seul non signé, ou signé par une autre clé, et la signature est à faire |
| `eac-boot-entry` | `97-pixodrome-eac.install` | Vide. Présent tant que l'entrée existe, retiré avec elle faute de noyau utilisable, ou si une option l'empêche |
| `eac-boot-entry-blocked` | `97-pixodrome-eac.install` | Les options de démarrage qui empêchent l'entrée, une ligne par exemplaire, suivie de `tuned` si le profil TuneD la donne. Retiré dès que l'entrée est faite, ou s'il n'y a plus de noyau utilisable. Le plan avertit, mais retient la modification : le constat peut dater |

- Une machine préparée avant ces fichiers voit les deux modifications « à faire » une fois ; les appliquer de nouveau suffit.
- L'entrée EAC est aussi « à faire » si le crochet installé diffère de celui du paquet : il vient d'une autre version de Pixodrome. L'appliquer de nouveau remplace le crochet et refait l'entrée.
- Limite : une entrée supprimée à la main, sans passer par `kernel-install`, garde son témoin jusqu'au prochain ajout ou retrait de noyau.

Vérifié le 25/12/2026 dans des conteneurs Fedora 44 et 45 (`tests/containers/leftovers.sh`, cas `boot_states`), plan lancé par un utilisateur ordinaire, avec de vrais noyaux Fedora et CachyOS, de vraies signatures et les crochets lancés par DNF : noyau non signé, signé par une autre clé, réinstallé, fichiers absents puis rétablis, dernier noyau Fedora retiré. Le firmware et l'enrôlement étaient simulés. Non essayé : SELinux, et une vraie machine déjà préparée.

## LTO ou GCC

Les deux recettes du COPR ne diffèrent que par l'option LTO. Phoronix (Linux 6.19) : peu de changement sur la plupart des 163 tests, environ 6 % sur une vingtaine. Aucune mesure trouvée en jeu. LTO pour AMD et Intel ; GCC pour NVIDIA, dont le module devrait sinon être compilé avec Clang.

Le COPR du noyau LTO remplace aussi `akmods` de Fedora par le sien. **Ne pas l'exclure (`excludepkgs`) et ne pas remettre celui de Fedora** : lui seul compile avec Clang les modules de ce noyau. Avec celui de Fedora, ils échouent tous, et `akmods` rend quand même 0. Preuves, différences et création de la clé : `recherche-akmods-cachyos.md`. Le COPR `kernel-cachyos` ne fournit que des noyaux, aucun paquet de Fedora (`dnf repoquery` du 28/12/2026, Fedora 44 et 45).

## À tester

- Un jeu protégé sur un PC Intel, après une mise à jour du noyau, et avec une clé personnelle dans « db ».
- Le pilote signé sur de vraies cartes, en 620 et en 580.
- Le verrouillage du noyau sur la durée. En conteneur, il suit un vrai changement de version, revient après un échec, et part avec le pilote (voir `fedora.md`).
- L'enrôlement en Setup Mode sur plusieurs firmwares. Le wiki CachyOS signale des échecs avec `--firmware-builtin` sur des cartes ASUS et Gigabyte.
- L'ordre des crochets `kernel-install` : la signature doit suivre la copie du noyau dans `/boot`.

## Sources

- Variables de shim : https://github.com/rhboot/shim/blob/main/mok.c
- Lecture du code par `mokutil` : `get_password` et `issue_mok_request` dans https://github.com/lcp/mokutil/blob/0.7.2/src/mokutil.c, `read_hidden_line` dans `src/util.c`
- Clavier de l'écran MOK : https://github.com/rhboot/shim/blob/16.1/MokManager.c, https://github.com/tianocore/edk2/blob/edk2-stable202411/MdeModulePkg/Bus/Usb/UsbKbDxe/KeyBoard.c et https://rpmfusion.org/Howto/Secure%20Boot
- Secure Boot vu par le noyau : `drivers/firmware/efi/libstub/secureboot.c`
- Niveaux x86-64 : https://gitlab.com/x86-psABIs/x86-64-ABI
- https://onlineservices.epicgames.com/news/introducing-easy-anti-cheat-linux-v2
- https://www.easy.ac/support/articles#linux-setup
- https://github.com/CachyOS/copr-linux-cachyos et son ticket 101
- https://wiki.cachyos.org/configuration/easy_anti_cheat/
- https://github.com/ublue-os/akmods
- https://discussion.fedoraproject.org/t/204992
- https://www.phoronix.com/review/linux-kernel-llvm-clang-lto
