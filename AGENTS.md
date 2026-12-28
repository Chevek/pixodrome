# Pixodrome

Application qui prépare Fedora pour le jeu, le multimédia et la création de contenu. Cibles : Fedora 44 et 45, GNOME et KDE Plasma. Code, commits et textes sources de l'interface en anglais ; `documentations/` en français.

## Sources de vérité

- Oracle avant de conclure : `tools/check.sh` (format, clippy, tests Rust, `tests/*.sh`, `shellcheck`, liens et carte de la documentation), environ 35 s sur ce PC. C'est lui qui autorise une fusion, avec l'essai de `tests/containers/` qui concerne le changement, lancé ici aussi. GitHub n'est qu'un filet : ne pas attendre ses contrôles. Au début d'une session, `gh run list --branch main --status failure --limit 5` montre ce qui a échoué.
- `modifications.toml` est la seule source des commandes système ; les scripts trop longs pour lui sont dans `system/`.
- Voir le plan de cette machine, sans root et sans rien modifier : `cargo run --locked -q -p pixodrome-cli -- plan --catalogue modifications.toml` (`--json`, `--commands`, `--add ID`, `--refuse ID`). Sans `--catalogue`, la commande lit le catalogue installé, absent en développement. `script NOM --directory system` montre en entier un script appelé par ces commandes.
- Versions épinglées : `Cargo.lock` est versionné, et les commandes cargo utilisent `--locked`. Pour une bibliothèque Rust, lis sa source dans `~/.cargo/registry/src`, à la version de `Cargo.lock`.
- Une commande n'est notée « vérifiée » dans la documentation qu'après exécution réelle, avec sa date et sa version de Fedora.

## Sécurité de cet ordinateur

- Appliquer un plan : `pixodrome-cli apply`, jamais sur cette machine. Seule exception : l'essai EAC v2 de `documentations/essai-eac-pas-a-pas.md`, après la machine virtuelle. Le mainteneur y lance lui-même chaque commande qui modifie le système ; un agent ne fait que des relevés en lecture seule.
- Ne jamais lancer ici, seulement dans un conteneur : `pixodrome-helper --update-system`, qui prépare une vraie mise à jour, et `system/pixodrome-gnome-extension`, qui change la session.

## Documentation, à lire selon la tâche

`docs/` contient les décisions, les formats et la carte du code ; `documentations/`, les faits vérifiés, les règles des interfaces et les essais. Chaque document dit en tête à quoi il répond. Pour un long document, lister ses titres (`grep -n '^#' FICHIER`), puis lire la section utile.

**Écrire du code**

- Trouver où est quelque chose, ou ajouter une modification, une détection, un avertissement, une demande à l'assistant root, un script ou une version de Fedora : `docs/architecture.md`. `tools/code-map.sh MOT` dit quel fichier fait quoi.
- Écrire un `check` du catalogue, ou toucher à l'assistant root, ses pièges : `documentations/essai-moteur.md`
- Changer ce que root accepte ou exécute : `docs/adr/0002-assistant-root-par-identifiants.md` et `docs/adr/0007-transactions-controlees-sans-confirmation.md`

**Comprendre ou diagnostiquer un sujet**

- DNF, dépôts, codecs, Flathub, extensions GNOME, polices : `documentations/fedora.md`
- Pilote NVIDIA, ses séries, ses modules, sa signature ; listes de cartes graphiques : `documentations/nvidia.md`
- Noyau par défaut, noyaux CachyOS : `documentations/noyaux.md`
- Clé personnelle, Setup Mode, clés et écran MOK, état de Secure Boot : `documentations/secure-boot.md`
- Easy Anti-Cheat, son entrée de démarrage, son contrôle : `documentations/eac.md`
- Mise à jour préalable, module compilé d'avance, redémarrage, rappel et reprise : `documentations/mises-a-jour.md`
- Preuves et options écartées, avant de rouvrir une décision : `documentations/recherche-*.md`

**Interfaces** (avant d'écrire, de changer ou de relire un écran ou un texte)

- D'abord, les étapes et les règles communes aux trois : `documentations/interface-parcours.md`
- Règles de chaque bureau : `documentations/interface-gnome.md`, `documentations/interface-kde.md`
- Règles de la TUI, à modifier dans la même PR que le code et ses tests : `documentations/interface-tui.md`
- Formats JSON : le plan, `docs/plan-json.md` ; les événements, les choix retenus et le journal, `docs/evenements-json.md` ; le contrôle EAC, `docs/eac-json.md`

**Essayer**

- Dans un conteneur, construire le RPM, comprendre un échec de la nuit : `tests/containers/README.md`
- Dans une machine virtuelle : `tests/vm/README.md`, puis l'essai qui concerne le changement dans `documentations/essai-machine-virtuelle.md`
- Avant de dire que quelque chose est vérifié : `documentations/reste-a-verifier.md`

**Organiser le travail**

- Avant toute spec ou toute nouvelle étape : `docs/feuille-de-route.md` (décisions déjà validées)
- Nommer quelque chose, écrire un message ou un ticket : `GLOSSARY.md`, avec le terme anglais du code
- Relecture d'une branche ou d'une PR : `CODING_STANDARDS.md`
- Avant de lancer des sous-agents sur plusieurs branches : `docs/agents/travail-en-parallele.md`

Un changement corrige dans la même PR le document de son sujet, et `docs/architecture.md` s'il déplace un rôle. Quand un essai apprend quelque chose que la documentation officielle ne dit pas, ajoute-le au fichier concerné.

## Dépôt

- `origin` est GitHub (`Chevek/pixodrome`), où se fait le travail. `codeberg` est l'ancien dépôt : ne rien y pousser, il n'accepte pas le code écrit avec une IA.
- GitHub supprime la branche d'une PR fusionnée ; supprimer aussi la branche locale.
- `Chevek/Fedora-GLF` est un autre projet : ne pas y toucher.

## Interfaces

L'intégration à chaque bureau est prioritaire : le moteur est commun, l'UX peut différer. La TUI a le même statut que GNOME et KDE.

## Langues

en, zh_CN, ru, es, pt_BR, de, fr, ja, pl, ko, tr. Prévues avec gettext, source en ; rien n'est encore traduisible (étape 8 de la feuille de route).

## Agent skills

- Issue tracker : GitHub Issues, via `gh`. Voir `docs/agents/issue-tracker.md`.
- Triage labels : les cinq étiquettes par défaut. Voir `docs/agents/triage-labels.md`.
- Domain docs : contexte unique, `GLOSSARY.md` et `docs/adr/`. Voir `docs/agents/domain.md`.
