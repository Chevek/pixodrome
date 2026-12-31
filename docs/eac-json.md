# Le contrôle EAC en JSON

Chaque champ et chaque code de `pixodrome-cli eac --json`, avec ce qu'une interface doit en dire. Le **contrôle EAC** dit ce que **le démarrage en cours** réunit parmi les conditions connues d'Easy Anti-Cheat v2. À lire pour l'afficher, ou pour changer ce qu'il vérifie.

- D'où viennent ces conditions, et comment l'entrée EAC est faite : [eac.md](../documentations/eac.md).
- L'entrée EAC dans le plan (`eac-entry-blocked`, `eac-entry-later`) : [plan-json.md](plan-json.md#avertissements).
- **Une interface écrite en Rust n'a pas besoin du JSON** : elle appelle `crates/engine/src/eac.rs`. À distance, `flow::OnSite::for_eac` dit si une correction est à faire dans les réglages du firmware : donner alors le conseil de la faire [sur place](../documentations/interface-parcours.md#à-distance).

Le contrôle est dans `crates/engine/src/eac.rs`, son écriture dans `crates/cli/src/json.rs`, ses phrases en anglais dans `crates/cli/src/eac.rs`. `crates/cli/tests/eac.rs` fixe le format.

**À changer ensemble** : les règles sur les options de démarrage sont aussi dans le crochet qui fait l'entrée, `system/97-pixodrome-eac.install`, essayé par `tests/eac-entry.sh`.

## Lancer la commande

`pixodrome-cli eac --json`, sans root, sans catalogue et sans rien changer. Un seul objet JSON arrive sur la sortie standard.

| `result` | Code de sortie | Contenu |
|---|---|---|
| `eac` | 0 si `overall` vaut `met`, sinon 9 | le contrôle |
| `unsupported-machine` | 3 | `errors`, avec les [codes du plan](plan-json.md#machine-non-prise-en-charge), dont `version-too-recent` : Pixodrome est à mettre à jour, et `past-end-of-life` : Fedora l'est |

Une ligne de commande mal écrite donne le code 2 et un texte sur la sortie d'erreur, sans JSON.

`format` vaut 1. Il est indépendant de celui du plan, et augmente quand un programme existant ne comprendrait plus le JSON. Un champ ou un code ajouté ne l'augmente pas : prévoir un affichage pour un code inconnu.

## Le contrôle

Ne jamais afficher « compatible », mais « conditions connues réunies » : Epic peut changer ses règles.

| Champ | Valeurs | Sens |
|---|---|---|
| `overall` | `met`, `missing`, `undetermined` | `missing` si au moins une condition manque, même si d'autres sont indéterminées |
| `startup` | voir ci-dessous | si ce démarrage peut être l'**entrée EAC** |
| `entry_installed` | `yes`, `no`, `undetermined` | si l'entrée est installée. Elle n'est lisible que par root : ne rien affirmer de ses options actuelles, seulement de celles avec lesquelles elle est faite |
| `personal_key` | `yes`, `no`, `undetermined` | si le firmware a une ancienne **clé personnelle**. Une remarque, qui ne change ni `overall` ni le code de sortie. Avec `yes`, dire qu'Epic refuse les clés créées par l'utilisateur, mais ne dit pas si en avoir une suffit : si le jeu ne démarre pas, c'est une cause possible |
| `conditions` | liste | toujours toutes les 15, dans l'ordre d'affichage. Voir [Conditions](#conditions) |

### Est-ce l'entrée EAC ?

Rien ne nomme l'entrée démarrée, seules ses options renseignent. Avec `other` et `incomplete`, **le dire avant les conditions**.

| `startup` | Sens | Conduite |
|---|---|---|
| `complete` | les quatre arguments d'Epic sont là | rien à dire |
| `incomplete` | quelques options de l'entrée EAC sont là, d'autres manquent. C'est une autre entrée, ou bien l'entrée EAC abîmée depuis : `grubby` modifie toutes les entrées | ne pas affirmer que ce n'est pas elle. Ne pas seulement dire de redémarrer dessus, ce qui tournerait en rond : donner aussi la commande qui la refait |
| `other` | aucune option de l'entrée EAC : ce n'est pas elle | dire de redémarrer sur l'entrée, « Fedora (Easy Anti-Cheat) » dans le menu, ou de l'ajouter : `eac-boot-entry` |
| `undetermined` | la ligne de démarrage est illisible | rien à dire |

**Refaire l'entrée** : `sudo /etc/kernel/install.d/97-pixodrome-eac.install refresh`, puis redémarrer dessus. Ne donner cette commande que si `entry_installed` ne vaut pas `no`. Relancer `pixodrome-cli apply` ne suffit pas : la modification est « déjà faite ». Si une option a `blocks_entry` à `true`, elle doit partir d'abord.

## Conditions

Chaque condition a un `code` et un `state` : `met`, `missing` ou `undetermined`. Indéterminée, elle n'a pas pu être lue : ce n'est jamais un non.

| `code` | Réunie si | Si elle manque |
|---|---|---|
| `secure-boot` | Secure Boot est actif, hors Setup Mode | selon `secure_boot` : voir [ci-dessous](#secure-boot-manque) |
| `mok-keys` | toutes les clés MOK sont des clés reconnues | une clé inconnue bloque, même inutilisée. Remplacer d'abord ce qu'elle signe, puis la supprimer |
| `kernel-signature` | une clé reconnue a signé le fichier du noyau démarré | l'entrée EAC démarre le noyau de Fedora, qui l'est. Avec `startup` à `complete`, cela n'aiderait pas : cette entrée choisit le noyau d'après son nom, et il vient sans doute d'ailleurs |
| `tpm2` | un TPM 2.0 est présent | l'activer dans le firmware : fTPM, PTT ou Security Device |
| `measured-boot` | le registre PCR 7 du TPM n'est pas nul | vérifier le TPM dans le firmware, et le démarrage en UEFI |
| `argument`, quatre fois | la ligne de démarrage a ce texte exact | l'entrée EAC est faite avec |
| `contrary-options` | aucune option ne contredit ces arguments | voir [Options contraires](#options-contraires) |
| `lockdown` | le lockdown du noyau est au niveau *integrity* | l'entrée EAC le règle, sauf si une autre option l'empêche |
| `kexec-disabled` | kexec est désactivé | l'entrée EAC le désactive |
| `iommu` | une unité IOMMU est en service. Les groupes en mode `identity` ne comptent pas | selon `announced` : voir le tableau suivant |
| `bpf-lsm` | BPF est parmi les LSM actifs | Fedora l'a d'office : vérifier que l'option `lsm=` ne l'écarte pas |
| `module-signatures` | une clé reconnue a signé chaque module chargé | voir [Modules en cause](#modules-en-cause) |

Champs en plus :

| Condition | Champ | Sens |
|---|---|---|
| `secure-boot` | `secure_boot` | `on`, `off`, `setup-mode`, `undetermined` ou `unsupported`, comme `secure_boot.state` du [plan](plan-json.md#secure-boot). `null` sans UEFI, ou si sa présence est inconnue |
| `argument` | `argument` | le texte : `lockdown=integrity`, `iommu.passthrough=0`, `intel_iommu=on`, `sysctl.kernel.kexec_load_disabled=1`, dans cet ordre |
| `argument` | `without_effect` | `true` pour `intel_iommu=on` avec un processeur AMD. Dire alors qu'il est sans effet sur cette machine, mais demandé par le guide d'Epic |
| `contrary-options` | `options` | les options en cause. Vide si `state` vaut `met` ou `undetermined` |
| `iommu` | `announced` | `yes`, `no` ou `undetermined` : si la machine en a une. `yes` avec `missing` : le noyau ne s'en sert pas, l'entrée EAC l'active ; déjà sur elle, chercher une option contraire, puis le réglage du firmware. Sinon : l'activer dans le firmware (IOMMU, AMD-Vi ou Intel VT-d) |
| `module-signatures` | `modules`, `modification` | voir [Modules en cause](#modules-en-cause) |

### Secure Boot manque

| `secure_boot` | Conduite |
|---|---|
| `null` | le système n'a pas démarré en UEFI, que Secure Boot exige |
| `unsupported` | ce firmware ne connaît pas Secure Boot |
| `setup-mode` | lancer Pixodrome : il prépare l'ordinateur, puis dit quand restaurer les clés d'usine et activer Secure Boot. Ne pas conseiller de les restaurer avant : l'ordinateur pourrait ne plus démarrer |
| `off` | proposer « changer Secure Boot » dans Pixodrome. S'il est déjà actif dans le firmware, ce sont les contrôles de shim qui sont désactivés : `sudo mokutil --enable-validation` les réactive |
| `undetermined` | Secure Boot est inactif, mais le Setup Mode est illisible : Pixodrome ne peut rien préparer. Dire de démarrer sur le noyau de Fedora avant de l'activer dans le firmware |

Tant qu'un redémarrage est attendu, Pixodrome ne pose pas la question « changer Secure Boot », sauf pour reprendre ce qui a échoué avant de l'activer : dire de relancer Pixodrome, qui propose le redémarrage dès qu'il est sûr, et de choisir « changer » si la question vient. **Le JSON ne dit pas qu'un redémarrage est attendu** : c'est l'avertissement `restart-expected` du plan, si `modifications` n'est pas vide.

## Modules en cause

`modules` nomme les modules chargés dont la signature ne convient pas, dans l'ordre du noyau. Chacun a un `name` et une `signature` :

| `signature` | Sens |
|---|---|
| `unknown-key` | signé par une clé qui n'est pas reconnue, comme un pilote compilé sur la machine |
| `none` | non signé |
| `unreadable` | chargé, mais son signataire n'a pas pu être lu |

- La condition manque dès qu'un module est `unknown-key` ou `none`. Elle est indéterminée s'il n'y a que des `unreadable`.
- Liste vide avec `undetermined` : rien n'a pu être lu d'aucun module, par exemple sans `modinfo`.
- `modification` : `nvidia-signed` ou `nvidia-signed-580xx`, selon la carte, si le pilote NVIDIA est en cause. Proposer alors « Protected Games ». Sinon `null` : dire de retirer le programme qui a installé le pilote, puis de redémarrer.
- Si `kernel-signature` manque aussi, parler d'abord du noyau, sans dire de redémarrer sur l'entrée EAC, qui est peut-être déjà celle-ci. Les modules du noyau démarré sont alors presque tous en cause, et la liste peut dépasser cent noms : n'en montrer que quelques-uns.

## Options contraires

| Option | `blocks_entry` |
|---|---|
| `iommu=pt`, `iommu.passthrough=1`, `lockdown=confidentiality` | `false` |
| `iommu=off`, `amd_iommu=off`, `intel_iommu=off`, une liste `lsm=` sans `bpf` | `true` |

`iommu=`, `amd_iommu=` et `intel_iommu=` acceptent plusieurs valeurs séparées par des virgules : `iommu=soft,pt` compte donc. De plusieurs `lsm=`, le noyau ne suit que la dernière.

Chaque élément de `options` :

| Champ | Sens |
|---|---|
| `option` | son texte exact |
| `blocks_entry` | `false` : l'entrée EAC est faite sans elle, mais peut l'avoir reçue depuis ; la refaire. `true` : l'entrée n'est ni créée ni refaite tant que le démarrage habituel a cette option. Pixodrome ne la retire pas, c'est à l'utilisateur de décider. Absent dans l'avertissement `eac-entry-blocked` du plan, où toutes bloquent |
| `from_tuned` | le profil TuneD la donne, et `grubby` ne peut pas la retirer. Dire de l'enlever de ce profil, nommé par `tuned-adm active`, puis d'appliquer de nouveau ce profil : `sudo tuned-adm profile NOM`. `false` ne prouve pas l'inverse : le profil a pu changer depuis le démarrage |
| `times` | combien de fois elle est là. Une option qui vient de TuneD et d'ailleurs a deux éléments |

**Retirer une option bloquante**, hors TuneD : `sudo grubby --update-kernel=ALL --remove-args=OPTION`. Dire d'abord ce que cela permet et le risque : elle contourne souvent un défaut du matériel, qui peut revenir ; pour `lsm=`, des modules de sécurité qu'elle désactivait peuvent revenir.

- Donner le texte **entier** : le nom seul (`intel_iommu`) retirerait aussi `intel_iommu=on` de l'entrée EAC.
- Le répéter `times` fois entre apostrophes : `grubby` n'en retire qu'un à chaque fois.
- Ensuite, si `entry_installed` ne vaut pas `no`, refaire l'entrée.

## Données personnelles

Le JSON ne contient ni nom d'utilisateur, ni ligne de démarrage complète, ni nom de clé locale, qui reprend souvent celui de la machine : seulement les options et les modules en cause.
