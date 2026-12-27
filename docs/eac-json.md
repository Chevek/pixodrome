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
- `startup` : si ce démarrage peut être l'**entrée EAC**. Rien ne nomme l'entrée démarrée, seules ses options renseignent. Sauf avec `complete` et `undetermined`, **le dire en premier** :

  | Valeur | Sens |
  |---|---|
  | `complete` | les quatre arguments d'Epic sont là |
  | `incomplete` | quelques options de l'entrée EAC sont là, d'autres manquent. C'est une autre entrée, ou bien l'entrée EAC abîmée depuis : `grubby` modifie toutes les entrées. Ne pas affirmer que ce n'est pas elle, et ne pas seulement dire de redémarrer dessus, ce qui tournerait en rond : donner aussi la commande qui la refait |
  | `other` | aucune option de l'entrée EAC : ce n'est pas elle |
  | `undetermined` | la ligne de démarrage est illisible |
- `entry_installed` : `yes`, `no` ou `undetermined`. Avec `other`, dire de redémarrer sur l'entrée, ou de l'ajouter (`eac-boot-entry`). L'entrée elle-même n'est lisible que par root : ne rien affirmer de ses options actuelles, seulement de celles avec lesquelles elle est faite.
- La commande qui refait l'entrée est `sudo /etc/kernel/install.d/97-pixodrome-eac.install refresh`. Ne la donner que si `entry_installed` ne vaut pas `no`. Relancer `pixodrome-cli apply` ne suffit pas : la modification est « déjà faite ».
- `personal_key` : `yes`, `no` ou `undetermined`, si le firmware a la **clé personnelle**. C'est une remarque, qui ne change ni `overall` ni le code de sortie. Avec `yes`, dire qu'Epic refuse les clés créées par l'utilisateur, mais ne dit pas si en avoir une suffit : si le jeu ne démarre pas, c'est une cause possible.
- `conditions` : toujours toutes, dans l'ordre d'affichage.

Chaque condition a un `code` et un `state` : `met`, `missing` ou `undetermined`. Indéterminée, elle n'a pas pu être lue : ce n'est jamais un non.

| `code` | Réunie si | Champs en plus |
|---|---|---|
| `secure-boot` | Secure Boot est actif, hors Setup Mode | `secure_boot` : `on`, `off`, `setup-mode`, `undetermined` ou `unsupported`, comme `secure_boot.state` du plan ; `null` sans UEFI. En `setup-mode`, dire de restaurer les clés d'usine, puis d'activer Secure Boot. Ne proposer « changer Secure Boot » dans Pixodrome que s'il pose la question : ni avec `undetermined`, ni tant qu'un redémarrage est attendu |
| `mok-keys` | toutes les clés MOK sont des clés reconnues. Une clé inconnue bloque même inutilisée | |
| `kernel-signature` | une clé reconnue a signé le fichier du noyau démarré. Sinon, dire que l'entrée EAC démarre le noyau de Fedora, qui l'est. Avec `startup` à `complete`, cela n'aiderait pas : cette entrée choisit le noyau d'après son nom, et il vient sans doute d'ailleurs | |
| `tpm2` | un TPM 2.0 est présent | |
| `measured-boot` | le registre PCR 7 du TPM n'est pas nul | |
| `argument`, quatre fois | la ligne de démarrage a ce texte exact | `argument` : le texte ; `without_effect` : vrai pour `intel_iommu=on` avec un processeur AMD. Dire alors qu'il est sans effet sur cette machine, mais demandé par le guide d'Epic |
| `contrary-options` | aucune option ne contredit ces arguments | `options` : les options en cause, voir « Options contraires » |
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
- Si `kernel-signature` manque aussi, parler d'abord du noyau, sans dire de redémarrer sur l'entrée EAC, qui est peut-être déjà celle-ci : ses propres modules sont alors presque tous en cause, et la liste peut dépasser cent noms.

## Options contraires

| Option | `blocks_entry` |
|---|---|
| `iommu=pt`, `iommu.passthrough=1`, `lockdown=confidentiality` | faux |
| `iommu=off`, `amd_iommu=off`, `intel_iommu=off`, une liste `lsm=` sans `bpf` | vrai |

Chaque élément de `options` a :

- `option` : son texte ;
- `blocks_entry`. Faux : l'entrée EAC est faite sans elle, mais peut l'avoir reçue depuis. Vrai : l'entrée n'est ni créée ni refaite tant que le démarrage habituel a cette option ; Pixodrome ne la retire pas, et c'est à l'utilisateur de décider ;
- `from_tuned` : le profil TuneD la donne. `grubby` ne peut alors pas la retirer : dire de l'enlever de ce profil, nommé par `tuned-adm active`, puis d'appliquer de nouveau ce profil (`sudo tuned-adm profile NOM`). Faux ne prouve pas l'inverse : le profil a pu changer depuis le démarrage ;
- `times` : combien de fois elle est là. Une option qui vient de TuneD et d'ailleurs a deux éléments.

Hors TuneD, la commande qui retire une option bloquante est `sudo grubby --update-kernel=ALL --remove-args=OPTION`, avec le texte **entier**, répété `times` fois entre apostrophes : `grubby` n'en retire qu'un à chaque fois. Le nom seul (`intel_iommu`) retirerait aussi `intel_iommu=on` de l'entrée EAC. Ensuite, si `entry_installed` ne vaut pas `no`, refaire l'entrée.

`iommu=`, `amd_iommu=` et `intel_iommu=` acceptent plusieurs valeurs séparées par des virgules : `iommu=soft,pt` compte donc. De plusieurs `lsm=`, le noyau ne suit que la dernière. Le crochet de l'entrée EAC (`system/97-pixodrome-eac.install`) a les mêmes règles : les changer ensemble.
