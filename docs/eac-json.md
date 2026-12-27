# Le contrôle EAC en JSON

`pixodrome-cli eac --json` écrit le **contrôle EAC** sur la sortie standard : ce que **le démarrage en cours** réunit parmi les conditions connues d'Easy Anti-Cheat v2. Sans root, sans catalogue et sans rien changer. Des codes remplacent les phrases : chaque interface les traduit. Le contrôle est dans `crates/engine/src/eac.rs`, son écriture dans `crates/cli/src/json.rs`, et `crates/cli/tests/eac.rs` fixe le format.

Ne jamais afficher « compatible », mais « conditions connues réunies » : Epic peut changer ses règles.

Le JSON ne contient ni nom d'utilisateur, ni ligne de démarrage complète, ni nom de clé locale, qui reprend souvent celui de la machine : seulement les options et les modules en cause.

## Résultat

`format` vaut 1. Il est indépendant de celui de `plan-json.md`, et augmente quand un programme existant ne comprendrait plus le JSON ; un champ ou un code ajouté ne l'augmente pas, donc prévoir un affichage pour un code inconnu.

| `result` | Code de sortie | Contenu |
|---|---|---|
| `eac` | 0 si `overall` vaut `met`, sinon 9 | le contrôle |
| `unsupported-machine` | 3 | `errors`, avec les codes de `plan-json.md` |

Une ligne de commande mal écrite reste en texte sur la sortie d'erreur, avec le code 2 et sans JSON.

## Contrôle

- `overall` : `met`, `missing` si au moins une condition manque, même si d'autres sont indéterminées, ou `undetermined`.
- `is_other_startup` : vrai si l'un des quatre arguments d'Epic manque. Ce démarrage n'est alors pas l'**entrée EAC** : **le dire en premier**. Faux aussi si la ligne de démarrage est illisible.
- `entry_installed` : `yes`, `no` ou `undetermined`. Avec `is_other_startup`, dire de redémarrer sur l'entrée, ou de l'ajouter (`eac-boot-entry`).
- `personal_key` : `yes`, `no` ou `undetermined`, si le firmware a la **clé personnelle**. C'est une remarque, qui ne change ni `overall` ni le code de sortie. Avec `yes`, dire qu'Epic refuse les clés créées par l'utilisateur, mais ne dit pas si en avoir une suffit : si le jeu ne démarre pas, c'est une cause possible.
- `conditions` : toujours toutes, dans l'ordre d'affichage.

Chaque condition a un `code` et un `state` : `met`, `missing` ou `undetermined`. Indéterminée, elle n'a pas pu être lue : ce n'est jamais un non.

| `code` | Réunie si | Champs en plus |
|---|---|---|
| `secure-boot` | Secure Boot est actif, hors Setup Mode | `secure_boot` : `on`, `off`, `setup-mode`, `undetermined` ou `unsupported`, comme `secure_boot.state` du plan ; `null` sans UEFI. En `setup-mode`, dire de restaurer les clés d'usine, puis d'activer Secure Boot |
| `mok-keys` | toutes les clés MOK sont des clés reconnues. Une clé inconnue bloque même inutilisée | |
| `kernel-signature` | une clé reconnue a signé le fichier du noyau démarré. Sinon, dire que l'entrée EAC démarre le noyau de Fedora, qui l'est | |
| `tpm2` | un TPM 2.0 est présent | |
| `measured-boot` | le registre PCR 7 du TPM n'est pas nul | |
| `argument`, quatre fois | la ligne de démarrage a ce texte exact | `argument` : le texte ; `without_effect` : vrai pour `intel_iommu=on` avec un processeur AMD. Dire alors qu'il est sans effet sur cette machine, mais demandé par le guide d'Epic |
| `contrary-options` | aucune option ne contredit ces arguments | `options` : les options en cause, chacune avec `option`, son texte, et `blocks_entry`. Faux : l'entrée EAC s'en passe. Vrai : elle n'est pas créée tant que le démarrage habituel a cette option ; Pixodrome ne la retire pas, et c'est à l'utilisateur de décider |
| `lockdown` | le lockdown du noyau est au niveau *integrity* | |
| `kexec-disabled` | kexec est désactivé | |
| `iommu` | une unité IOMMU est en service. Les groupes en mode `identity` ne comptent pas | `announced` : `yes`, `no` ou `undetermined`, si la machine en a une. `yes` avec `missing` : le noyau ne s'en sert pas |
| `bpf-lsm` | BPF est parmi les LSM actifs | |
| `module-signatures` | une clé reconnue a signé chaque module chargé | `modules` et `modification`, voir « Modules en cause » |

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
- Si `kernel-signature` manque aussi, parler d'abord du noyau : ses propres modules sont alors presque tous en cause, et la liste peut dépasser cent noms.

## Options contraires

| Option | `blocks_entry` |
|---|---|
| `iommu=pt`, `iommu.passthrough=1`, `lockdown=confidentiality` | faux |
| `iommu=off`, `amd_iommu=off`, `intel_iommu=off`, une liste `lsm=` sans `bpf` | vrai |

`iommu=`, `amd_iommu=` et `intel_iommu=` acceptent plusieurs valeurs séparées par des virgules : `iommu=soft,pt` compte donc. De plusieurs `lsm=`, le noyau ne suit que la dernière. Le crochet de l'entrée EAC (`system/97-pixodrome-eac.install`) a les mêmes règles : les changer ensemble.
