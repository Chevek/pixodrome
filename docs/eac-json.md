# Le contrôle EAC en JSON

`pixodrome-cli eac --json` écrit le **contrôle EAC** sur la sortie standard : ce que **le démarrage en cours** réunit parmi les conditions connues d'Easy Anti-Cheat v2. Sans root, sans catalogue et sans rien changer. Des codes remplacent les phrases : chaque interface les traduit. Le contrôle est dans `crates/engine/src/eac.rs`, son écriture dans `crates/cli/src/json.rs`, et `crates/cli/tests/eac.rs` fixe le format.

Ne jamais afficher « compatible », mais « conditions connues réunies » : Epic peut changer ses règles.

Le JSON ne contient ni nom d'utilisateur ni ligne de démarrage complète, seulement les options en cause.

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
- `conditions` : toujours toutes, dans l'ordre d'affichage.

Chaque condition a un `code` et un `state` : `met`, `missing` ou `undetermined`. Une condition indéterminée a aussi une `reason` : `unreadable`, ou `not-checked` si Pixodrome ne la contrôle pas encore. Ce n'est jamais un non.

| `code` | Réunie si | Champs en plus |
|---|---|---|
| `secure-boot` | Secure Boot est actif, hors Setup Mode | `secure_boot` : `on`, `off`, `setup-mode`, `undetermined` ou `unsupported`, comme `secure_boot.state` du plan ; `null` sans UEFI. En `setup-mode`, dire de restaurer les clés d'usine, puis d'activer Secure Boot |
| `mok-keys` | toutes les clés MOK sont des clés reconnues. Une clé inconnue bloque même inutilisée | |
| `kernel-signature` | une clé reconnue a signé le noyau démarré. **Pas encore contrôlé** : toujours `not-checked` | |
| `tpm2` | un TPM 2.0 est présent | |
| `measured-boot` | le registre PCR 7 du TPM n'est pas nul | |
| `argument`, quatre fois | la ligne de démarrage a ce texte exact | `argument` : le texte ; `without_effect` : vrai pour `intel_iommu=on` avec un processeur AMD. Dire alors qu'il est sans effet sur cette machine, mais demandé par le guide d'Epic |
| `contrary-options` | aucune option ne contredit ces arguments | `options` : les options en cause, chacune avec `option`, son texte, et `blocks_entry`. Faux : l'entrée EAC s'en passe. Vrai : elle n'est pas créée tant que le démarrage habituel a cette option ; Pixodrome ne la retire pas, et c'est à l'utilisateur de décider |
| `lockdown` | le lockdown du noyau est au niveau *integrity* | |
| `kexec-disabled` | kexec est désactivé | |
| `iommu` | une unité IOMMU est en service. Les groupes en mode `identity` ne comptent pas | `announced` : `yes`, `no` ou `undetermined`, si la machine en a une. `yes` avec `missing` : le noyau ne s'en sert pas |
| `bpf-lsm` | BPF est parmi les LSM actifs | |
| `module-signatures` | une clé reconnue a signé chaque module chargé. **Pas encore contrôlé** : toujours `not-checked` | |

Tant que `kernel-signature` et `module-signatures` ne sont pas contrôlés, `overall` ne vaut jamais `met`.

## Options contraires

| Option | `blocks_entry` |
|---|---|
| `iommu=pt`, `iommu.passthrough=1`, `lockdown=confidentiality` | faux |
| `iommu=off`, `amd_iommu=off`, `intel_iommu=off`, une liste `lsm=` sans `bpf` | vrai |

`iommu=`, `amd_iommu=` et `intel_iommu=` acceptent plusieurs valeurs séparées par des virgules : `iommu=soft,pt` compte donc. De plusieurs `lsm=`, le noyau ne suit que la dernière. Le crochet de l'entrée EAC (`system/97-pixodrome-eac.install`) a les mêmes règles : les changer ensemble.
