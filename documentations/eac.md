# Easy Anti-Cheat v2 : exigences, entrée EAC et contrôle

Ce qu'Epic exige pour jouer aux jeux protégés, comment l'entrée de démarrage est faite, et d'où viennent les réponses de `pixodrome-cli eac`. À lire avant de toucher à `system/97-pixodrome-eac.install`, à `eac-boot-entry` ou au contrôle.

Ailleurs :

- preuve de chaque exigence et de chaque argument, essai de Fortnite : [`recherche-eac-v2.md`](recherche-eac-v2.md) ;
- format et codes du contrôle en JSON : [`docs/eac-json.md`](../docs/eac-json.md) ;
- clés, Setup Mode, activer Secure Boot : [`secure-boot.md`](secure-boot.md) ; pilote signé : [`nvidia.md`](nvidia.md) ;
- autres noyaux acceptés par EAC (OGC, CachyOS EAC) : [`recherche-noyaux-signes.md`](recherche-noyaux-signes.md) et ADR 0009 ;
- refaire l'essai sur un vrai PC : [`essai-eac-pas-a-pas.md`](essai-eac-pas-a-pas.md).

Pourquoi une entrée séparée : [ADR 0005](../docs/adr/0005-entree-eac-avec-le-noyau-fedora.md). « Essai K » : essai en machine virtuelle, daté dans [`resultats-machine-virtuelle.md`](resultats-machine-virtuelle.md).

| Question | Code | Tests |
|---|---|---|
| Contenu de l'entrée, noyau choisi, options écartées | `system/97-pixodrome-eac.install` | `tests/eac-entry.sh`, `tests/containers/leftovers.sh`, cas `eac_options` et `boot_states` |
| Quand elle est proposée | `eac-boot-entry` dans `modifications.toml` | `crates/engine/tests/real_catalogue.rs` |
| Les 15 conditions du contrôle | `crates/engine/src/eac.rs` | `crates/cli/tests/eac.rs` |
| Signatures du noyau et des modules | `crates/engine/src/eac/signatures.rs` | le même |
| Phrases du contrôle | `crates/cli/src/eac.rs` | `crates/cli/tests/eac.rs` |

Les arguments d'Epic et les options contraires sont écrits deux fois, dans le crochet et dans `eac.rs` : les changer ensemble.

## Avec quel démarrage peut-on jouer ?

| Noyau | Démarre avec Secure Boot | EAC v2 |
|---|---|---|
| Fedora | Oui, signé d'origine | Oui, par l'entrée EAC |
| CachyOS signé par la clé locale | Oui | Non |
| CachyOS non signé | Non | Non |
| Fedora, avec un module NVIDIA compilé sur la machine (Terra, RPM Fusion) | Oui, si la clé du module est acceptée | Non |
| Fedora, avec le module NVIDIA signé par Universal Blue | Oui, avec sa clé en MOK | Oui, selon des utilisateurs. Aucun essai ici |

Fortnite a marché avec l'entrée EAC le 27/12/2026, sur un PC AMD, Fedora 45, pendant trois parties entières.

## Qu'exige Epic ?

- Secure Boot actif, TPM 2.0, démarrage mesuré, IOMMU active et sans passthrough. Epic excepte les consoles portables de la règle sur l'IOMMU ; Pixodrome ne fait pas cette différence.
- Noyau et modules signés par une clé reconnue. « Fedora Secure Boot CA » et « Universal Blue » sont dans la liste d'Epic.
- Lockdown *integrity*, kexec désactivé, LSM BPF actif.
- Aucune clé MOK inconnue, même inutilisée.
- Sur la ligne de démarrage de Fedora : `lockdown=integrity iommu.passthrough=0 intel_iommu=on sysctl.kernel.kexec_load_disabled=1`. **EAC cherche le texte même de ces arguments**, pas seulement leur effet.

Le guide du joueur d'Epic (https://www.easy.ac/support/articles#linux-setup) a été lu par capture d'écran du mainteneur le 27/12/2026, car il refuse la lecture automatique. Il ne prévoit aucun cas particulier pour AMD. Avec un lanceur en Flatpak, il demande d'installer en plus le service d'EAC sur le système : Pixodrome ne le fait pas.

Règles à ne pas défaire. Pour `intel_iommu=on` et `module.sig_enforce=1`, le mainteneur l'a décidé après l'essai du 27/12/2026 :

- **`intel_iommu=on` reste, même sur AMD.** Il n'y a aucun effet technique, mais le jeu a refusé de démarrer sans lui sur un PC AMD (Fedora 45, 27/12/2026). `amd_iommu=on` n'est pas une valeur valide.
- **Pas de `lsm=`** : BPF est déjà dans la liste de Fedora. Celle du wiki CachyOS omet SELinux.
- **Pas de `module.sig_enforce=1`** : le jeu marche sans lui, et le lockdown refuse déjà un module non signé.
- **Ne jamais ajouter de signature au noyau Fedora.** Le paquet `sbctl` de Terra le ferait, par son crochet `91-sbctl.install` et son déclencheur RPM : Pixodrome ne l'installe pas.
- Sans ces conditions, le jeu affiche une erreur. Epic annonce qu'il n'y a pas de bannissement.

### Une ancienne clé personnelle dans « db » gêne-t-elle ?

Pas essayé en jeu sur Fedora, et Epic se contredit. Le guide du joueur : « Secure Boot must use keys managed by your distribution, not self-signed keys that you generate on your own machine. » La FAQ ne vise que les clés qui servent au démarrage où le jeu tourne : voir [`recherche-eac-v2.md`](recherche-eac-v2.md#ce-quepic-dit-des-clés). Pixodrome ne crée plus cette clé, mais une version plus ancienne l'a peut-être laissée. Le contrôle en fait donc une remarque, pas une condition manquante.

## Comment l'entrée EAC est-elle faite ?

`eac-boot-entry` copie `97-pixodrome-eac.install` et `pixodrome-driver-module` dans `/etc/kernel/install.d`, puis lance le crochet avec `refresh`. Ensuite, `kernel-install` le relance à chaque ajout ou retrait de noyau. Il écrit `/boot/loader/entries/Fedora-pixodrome-eac.conf`. Relancé ainsi, il prévient d'un échec sans en rendre : sinon `kernel-install` ne lancerait pas [le crochet du noyau par défaut](noyaux.md). Seul `refresh` échoue.

La modification est écartée sans UEFI, avec un firmware qui n'a pas Secure Boot (inactif, il peut encore être activé), sans TPM 2.0, sans IOMMU, avec une clé MOK inconnue, avec un pilote NVIDIA compilé sur la machine.

### Quel noyau ?

Le noyau Fedora le plus récent parmi les utilisables. Les noms de noyaux doivent avoir la forme de Fedora (`7.3.11-300.fc45.x86_64`) : CachyOS, OGC et l'entrée de secours sont ignorés. Avec une carte NVIDIA, `pixodrome-driver-module origin` décide :

| Pilote en place | Noyaux utilisables |
|---|---|
| Aucun | tous ceux de Fedora |
| Signé par Universal Blue | ceux qui ont ce module |
| Réponse inconnue | en pratique aucun : l'entrée est retirée |
| Compilé sur la machine | aucun : l'entrée est retirée |

`pixodrome-nvidia-signed` refait aussi l'entrée quand il installe ou quitte le pilote signé.

### Quelles options ?

Celles de l'entrée habituelle du même noyau, puis les quatre d'Epic à la fin, une fois chacune. Les entrées habituelles ne changent pas.

- **Laissées de côté**, car elles contredisent Epic : `iommu=pt`, `iommu.passthrough=1`, `lockdown=confidentiality`. Seul le texte exact compte : `iommu=pt2` reste. `iommu=` est une liste : `iommu=soft,pt` devient `iommu=soft`.
- **Bloquantes** : `iommu=off`, `amd_iommu=off`, `intel_iommu=off`, seules ou dans une liste, et une dernière liste `lsm=` sans `bpf`. Quelqu'un les a mises exprès, souvent pour contourner un défaut du matériel. Le crochet ne les retire jamais : il retire l'entrée et nomme l'option. Lancé par Pixodrome (`refresh`), il rend 1 et la modification échoue ; lancé par `kernel-install`, il rend 0, pour ne jamais faire échouer une mise à jour du noyau.

### Deux pièges de GRUB

- **Le nom du fichier commence par une majuscule** pour que l'entrée soit la dernière du menu et jamais choisie d'office. GRUB compare les noms comme RPM compare des versions, où une majuscule passe après les chiffres et les minuscules d'un identifiant de machine. L'ancien nom, tout en zéros, passait en premier quand cet identifiant commence par une lettre (vu le 27/12/2026 en machine virtuelle).
- **GRUB arrête de lire une entrée à sa première ligne vide**, et `20-grub.install` finit chaque entrée par une ligne vide. Les options ajoutées après étaient perdues, `root=` compris, et Fedora s'arrêtait dans la console de secours. Le crochet retire donc les lignes vides. Les conteneurs ne voyaient pas ce défaut : seul un vrai démarrage l'a montré.

### Options de TuneD

Chaque entrée habituelle contient la variable de GRUB `$tuned_params`, que l'entrée EAC copie. TuneD y met le `cmdline` de son profil **sans appeler le crochet**. Relevé le 27/12/2026 en machine virtuelle, Fedora 44 et 45, `tuned` 2.29.0-1 :

- TuneD écrit la même valeur dans `/boot/grub2/grub.cfg` (que GRUB lit en dernier), dans `grubenv` et dans `/etc/tuned/bootcmdline`, lisible par tous ;
- `tuned-ppd`, installé d'origine, remet à chaque démarrage le profil de son mode d'énergie. Un profil choisi avec `tuned-adm profile` ne dure que jusque-là, sauf si `/etc/tuned/ppd.conf` le nomme ;
- pour retirer une option partout : l'enlever du profil, puis `sudo tuned-adm profile NOM` avec le même nom. C'est le conseil du crochet et du contrôle.

Le crochet lit `grub.cfg`, sinon `grubenv`, comme du texte. Une option bloquante du profil empêche l'entrée. Une option contraire fait remplacer la variable par les autres options du profil : l'entrée ne suit alors plus TuneD jusqu'à ce qu'elle soit refaite.

### Quand l'entrée est-elle en retard sur la réalité ?

- **`grubby --update-kernel=ALL` modifie aussi l'entrée EAC**, dans les deux sens : il peut y ajouter une option contraire ou lui ôter une des siennes. Elle reste ainsi jusqu'au prochain ajout ou retrait de noyau, et la modification reste « déjà faite ». La refaire : `sudo /etc/kernel/install.d/97-pixodrome-eac.install refresh`.
- Une option bloquante ajoutée après l'entrée ne la retire qu'au prochain ajout ou retrait de noyau. D'ici là, seul le contrôle la nomme.
- Une entrée supprimée à la main garde son témoin jusque-là aussi.
- Une option contraire reste dans l'entrée si la valeur de TuneD contient des guillemets, une barre oblique inverse ou un dollar. Une autre variable de GRUB n'est pas lue. Le contrôle nomme quand même l'option.
- Ne pas utiliser `grubby --remove-kernel` pour cette entrée : il retire toutes les entrées du même noyau.

Le plan ne peut pas lister les entrées, réservées à root. Il lit deux témoins dans `/var/lib/pixodrome` : `eac-boot-entry`, vide, présent tant que l'entrée existe ; `eac-boot-entry-blocked`, les options qui l'empêchent, une ligne par exemplaire, suivie de `tuned` si le profil la donne. Le constat peut dater : le plan avertit, mais retient la modification. Elle est aussi « à faire » si un des deux scripts copiés diffère de celui du paquet, donc vient d'une autre version de Pixodrome.

## D'où viennent les réponses du contrôle ?

`pixodrome-cli eac` juge **le démarrage en cours**, sans root et sans catalogue.

| Condition | Source |
|---|---|
| Secure Boot, clés MOK | celles du plan, voir [`secure-boot.md`](secure-boot.md#que-lit-pixodrome-sans-root-) |
| TPM 2.0 | `/sys/class/tpm/tpm*/tpm_version_major` |
| Démarrage mesuré | `/sys/class/tpm/tpm*/pcr-*/7`, qui n'est pas nul |
| Quatre arguments, options contraires | `/proc/cmdline` ; `/etc/tuned/bootcmdline` pour dire lesquelles viennent de TuneD |
| Lockdown, LSM BPF | `/sys/kernel/security/lockdown` (le niveau entre crochets) et `lsm` |
| Kexec | `/proc/sys/kernel/kexec_load_disabled` |
| IOMMU en service | une unité dans `/sys/class/iommu` |
| Signature du noyau | les signatures à la fin de `/boot/vmlinuz-VERSION`, avec la version de `/proc/sys/kernel/osrelease` |
| Signature des modules | `modinfo`, pour chaque nom de `/proc/modules` |

**L'IOMMU du plan n'est pas celle du contrôle.** Le plan se contente aussi de la table `DMAR` (Intel) ou `IVRS` (AMD) dans `/sys/firmware/acpi/tables` : l'ordinateur a une IOMMU, même coupée.

- Intel : Fedora la laisse inactive (`CONFIG_INTEL_IOMMU_DEFAULT_ON` absent, relu le 28/12/2026 sur 7.3.11-300.fc45). C'est l'entrée EAC qui l'active.
- AMD : `/sys/class/iommu` est vide si une option la coupe. La table évite d'écarter l'entrée sans raison dite : le crochet nomme alors l'option. Vérifié le 27/12/2026 en machine virtuelle Fedora 45, démarrée avec `amd_iommu=off`.

**Signatures.** Seuls des noms sont comparés ; la signature elle-même est vérifiée au démarrage par Secure Boot.

- Le moteur lit lui-même le fichier du noyau : une installation normale n'a ni `pesign`, ni `sbverify`, ni la commande `openssl`.
- Noyau reconnu : une signature nomme « Fedora Secure Boot CA 20200709 » ou « ublue kernel ». Signé une seconde fois sur place, il reste reconnu ; ce qu'en pense EAC n'est pas connu.
- Module reconnu : signataire « Fedora kernel signing key » ou « ublue kernel ». La clé des modules de Fedora change à chaque noyau, seul son nom est stable. Un noyau compilé ailleurs avec les sources de Fedora peut donner ce nom : c'est la signature du noyau qui le révèle.
- `modinfo` lit le fichier installé, pas le module en mémoire. S'il a été remplacé depuis le démarrage, la réponse vaut pour le nouveau.
- Les signataires des modules propres au noyau OGC ne sont pas relevés : à faire avant de le proposer.

**Retirer une option bloquante.** Le contrôle donne `sudo grubby --update-kernel=ALL --remove-args=intel_iommu=off`, avec **le texte entier** de l'option, puis la commande qui refait l'entrée. Avec le nom seul, `grubby` retire toutes les valeurs, donc aussi `intel_iommu=on` de l'entrée EAC, et le contrôle renverrait sans fin vers elle. Avec le texte entier, il ne retire qu'un exemplaire chaque fois qu'il est nommé : un doublon est donc nommé deux fois. Vérifié le 27/12/2026 en conteneur (cas `eac_options`), Fedora 44 (`grubby` 8.40-88) et 45 (8.40-91), pour `intel_iommu=off`, `iommu=soft,off`, `lsm=lockdown,yama` et `amd_iommu=off` en double : l'option part des entrées et de `/etc/kernel/cmdline`, les autres valeurs restent.

## Diagnostiquer

Commencer par `pixodrome-cli eac` : il nomme ce qui manque et la commande à lancer.

| Symptôme | Regarder | Cause possible |
|---|---|---|
| Pas de ligne « Fedora (Easy Anti-Cheat) » au démarrage | `ls /var/lib/pixodrome/` : pas de `eac-boot-entry` | Option bloquante : `cat /var/lib/pixodrome/eac-boot-entry-blocked`. Sans ce fichier : aucun noyau utilisable (`/etc/kernel/install.d/pixodrome-driver-module origin`, puis `kernels`), ou modification pas appliquée |
| Entrée disparue après une mise à jour du noyau | les mêmes, et les messages « pixodrome: … » du crochet : [où les lire](noyaux.md#où-vont-les-messages-des-crochets-) | Un pilote NVIDIA compilé sur la machine, ou une option ajoutée depuis |
| Le contrôle nomme une option contraire sur l'entrée EAC | `cat /proc/cmdline` | `grubby` ou TuneD a modifié l'entrée. La refaire avec `refresh` |
| `eac-boot-entry` absente du plan | `pixodrome-cli plan`, partie des modifications écartées | TPM 2.0, IOMMU, clé MOK inconnue ou pilote incompatible |
| Tout est réuni, le jeu refuse | [« Si le jeu refuse de démarrer »](recherche-eac-v2.md#si-le-jeu-refuse-de-démarrer) | Chaîne de démarrage, carte d'extension |

## Vérifié, et pas encore

| Quoi | Où et quand |
|---|---|
| L'entrée démarre, les 15 conditions sont réunies, chaque ligne du contrôle concorde avec l'état lu en root | Machines virtuelles Fedora 44 et 45, 27/12/2026 (essais K et M). 5 conditions manquent sur l'entrée habituelle |
| Le contrôle sans root, en 0,4 s | Un PC AMD, Fedora 45, 27/12/2026 |
| Option contraire ajoutée puis entrée refaite, option bloquante, retrait et installation d'un noyau par DNF | Conteneurs Fedora 44 et 45, cas `eac_options`, noyaux 6.19.10-300.fc44, 7.3.11-200.fc44, 7.2.11-300.fc45 et 7.3.11-300.fc45 ; machine virtuelle Fedora 45 (essai L), 27/12/2026 |
| TuneD, et une entrée abîmée par `grubby` | Machines virtuelles Fedora 44 et 45 (essai O), 27/12/2026 |
| Modules signés par une clé locale, sans signature, ou dont le fichier a disparu : chacun est nommé | Machines virtuelles Fedora 44 et 45 en Setup Mode, 27/12/2026 |
| Noyau CachyOS 7.4.0-5 signé par la clé personnelle : noyau et 74 modules non reconnus | Machine virtuelle Fedora 45, 27/12/2026 |
| Clé personnelle dans « db » : les 15 conditions sont réunies, avec une remarque | Machine virtuelle Fedora 45 (essai A), 27/12/2026 |
| Les autres options bloquantes | Fausse racine seulement (`tests/eac-entry.sh`) |

Pas encore essayé, dont jouer après une mise à jour du noyau, sur un PC Intel ou avec une carte NVIDIA : [`reste-a-verifier.md`](reste-a-verifier.md).

## Sources

- https://onlineservices.epicgames.com/news/introducing-easy-anti-cheat-linux-v2
- https://www.easy.ac/support/articles#linux-setup
- https://wiki.cachyos.org/configuration/easy_anti_cheat/
- https://discussion.fedoraproject.org/t/204992 (messages d'utilisateurs)
