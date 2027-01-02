# Pixodrome

Application qui prépare Fedora pour le jeu, le multimédia et la création de contenu. Cibles : Fedora 44 et 45, GNOME et KDE Plasma. Code, commits, PR et textes sources de l'interface en anglais ; documentation et tickets en français.

## Sources de vérité

- Oracle avant de conclure : `tools/check.sh` (format, clippy, tests Rust, `tests/*.sh`, `shellcheck`, liens et carte de la documentation), environ deux minutes et 6 Go de mémoire sur ce PC. Avant une fusion, il a réussi sur ce contenu exact, et l'essai de `tests/containers/` qui concerne le changement a réussi ici aussi. GitHub n'est qu'un filet : ne pas attendre ses contrôles, mais lire ceux qui sont finis, et corriger un échec avant de continuer. Une session de Claude Code commence par ses derniers échecs, s'il y en a ; sinon : `gh run list --branch main --limit 5`.
- `modifications.toml` est la seule source des commandes système ; les scripts trop longs pour lui sont dans `system/`.
- Voir le plan de cette machine, sans root et sans rien modifier : `cargo run --locked -q -p pixodrome-cli -- plan --catalogue modifications.toml` (`--json`, `--commands`, `--add ID`, `--refuse ID`). Sans `--catalogue`, la commande lit le catalogue installé, absent en développement. `script NOM --directory system` montre en entier un script appelé par ces commandes.
- Commandes cargo avec `--locked`. Pour une bibliothèque Rust, lis sa source dans `~/.cargo/registry/src`, à la version de `Cargo.lock`.
- Une commande n'est notée « vérifiée » dans la documentation qu'après exécution réelle, avec sa date et sa version de Fedora.

## Sécurité de cet ordinateur

- Cet ordinateur reste inchangé : `pixodrome-cli apply`, `pixodrome-helper`, `system/pixodrome-gnome-extension` et `sudo` ne se lancent que dans un conteneur ou une machine virtuelle. Pour un essai prévu sur ce PC (`documentations/reste-a-verifier.md`), le mainteneur lance lui-même chaque commande ; un agent ne fait que des relevés en lecture seule.
- Avant de supprimer ce qu'on n'a pas créé, regarder son contenu, et demander s'il contient quelque chose dont le mainteneur n'a pas parlé.

## Ce que les autres voient

- Fusionner une PR, ou écrire dans un autre projet (ticket, commentaire) : seulement après l'accord du mainteneur. Pour un autre projet, lui montrer d'abord le texte exact : court, neutre, et qui dit qu'une IA l'a écrit et qu'il l'a relu.
- Dépôt, tickets et PR sont publics : écrire « un PC AMD, Fedora 45 GNOME » et le résultat. Ni modèle, ni version du BIOS, ni état de Secure Boot ou du chiffrement, ni logiciel installé, ni projet privé.
- Un pas à pas ou une explication pour le mainteneur : des mots simples, et chaque terme technique expliqué.

`.claude/hooks/judge-command.py` fait respecter ce qui peut l'être et dit quoi faire à la place. Un refus à tort se corrige là, avec son cas dans `tests/agent-hooks.sh`.

## Documentation, à lire selon la tâche

`docs/` contient les décisions, les formats et la carte du code ; `documentations/`, les faits vérifiés, les règles des interfaces et les essais. Chaque document dit en tête à quoi il répond. Pour un long document, lister ses titres (`grep -n '^#' FICHIER`), puis lire la section utile.

**Écrire du code**

- Trouver où est quelque chose, ou ajouter une modification, une détection, un avertissement, une demande à l'assistant root, un script ou une version de Fedora : `docs/architecture.md`. `tools/code-map.sh MOT` dit quel fichier fait quoi ; `tools/catalogue-entry.sh ID` montre une modification entière du catalogue, avec ses numéros de ligne, et sans `ID` la liste.
- Écrire un `check` du catalogue, ou toucher à l'assistant root, ses pièges : `documentations/essai-moteur.md`
- Changer ce que root accepte ou exécute : `docs/adr/0002-assistant-root-par-identifiants.md` et `docs/adr/0007-transactions-controlees-sans-confirmation.md`

**Comprendre ou diagnostiquer un sujet**

- Ce que le moteur décide selon la carte, le noyau et Secure Boot, et le sens de chaque paramètre : `docs/decisions-materiel.md`, produit par `tools/decision-map.py` (`--compare COPIE` : ce qu'un autre catalogue changerait ; `--compare main` : les plans que le changement en cours modifie). Avant de changer une de ces décisions : `documentations/recherche-decisions-materiel.md`
- DNF, dépôts, codecs, Flathub, extensions GNOME, polices : `documentations/fedora.md`
- Pilote NVIDIA, ses séries, ses modules, sa signature ; listes de cartes graphiques : `documentations/nvidia.md`
- Noyau par défaut, noyaux CachyOS : `documentations/noyaux.md`
- Clé locale, Setup Mode, clés et écran MOK, état de Secure Boot, ancienne clé personnelle : `documentations/secure-boot.md`
- Easy Anti-Cheat, son entrée de démarrage, son contrôle : `documentations/eac.md`
- Mise à jour préalable, module compilé d'avance, redémarrage, rappel et reprise : `documentations/mises-a-jour.md`
- Preuves et options écartées, avant de rouvrir une décision : `documentations/recherche-*.md`

**Interfaces** (avant d'écrire, de changer ou de relire un écran ou un texte)

- D'abord, les étapes et les règles communes aux trois : `documentations/interface-parcours.md`
- Règles de chaque bureau : `documentations/interface-gnome.md`, `documentations/interface-kde.md`
- Règles de la TUI, à modifier dans la même PR que le code et ses tests : `documentations/interface-tui.md`
- Formats JSON : le plan, `docs/plan-json.md` ; les événements, les choix retenus et le journal, `docs/evenements-json.md` ; le contrôle EAC, `docs/eac-json.md` ; le convertisseur, `docs/convertisseur-json.md`

**Essayer**

- Dans un conteneur, construire le RPM, comprendre un échec de la nuit (`Containers`) : `tests/containers/README.md`
- Un échec de `Random machines`, la nuit aussi : « Tests » dans `docs/architecture.md`
- DaVinci Resolve dans un conteneur, l'ouvrir, le piloter, savoir ce qu'il lit : `tools/resolve/README.md`
- Dans une machine virtuelle : `tests/vm/README.md`, puis l'essai qui concerne le changement dans `documentations/essai-machine-virtuelle.md`
- Avant de dire que quelque chose est vérifié : `documentations/reste-a-verifier.md`

**Défaut trouvé en chemin**

- Créé par le changement en cours : le corriger. Plus ancien : pas de code sans l'accord du mainteneur, sauf une ou deux lignes.
- Un ticket `needs-triage` seulement si :
  - il a été vu dans un essai (PC, machine virtuelle, conteneur ; pas un plan simulé), ou un usage ordinaire y mène, sans cumuler deux situations rares ;
  - ou, même rare, il peut empêcher de démarrer ou d'avoir une image, faire perdre ou fuiter des données, affaiblir root ou Secure Boot, ou faire croire à tort que c'est réussi, à jour ou sûr.
- Sinon : une ligne dans la PR, une seule par cause.
- Avant de coder un ticket `needs-triage`, même demandé : dire au mainteneur si le cas est probable, ce que l'utilisateur y perd et ce que coûte la correction, puis attendre sa réponse.

**Organiser le travail**

- Avant toute spec ou toute nouvelle étape : `docs/feuille-de-route.md` (décisions déjà validées)
- Nommer quelque chose, écrire un message ou un ticket : `GLOSSARY.md`, avec le terme anglais du code
- Réorganiser le code, ou lancer une revue d'architecture : `documentations/recherche-architecture.md`, ce qui est déjà proposé, et ce qu'il faut laisser tel quel
- Relecture d'une branche ou d'une PR : `CODING_STANDARDS.md`
- Avant de lancer des sous-agents, ou de choisir quand lancer les essais longs d'une spec : `docs/agents/travail-en-parallele.md`. L'orchestrateur transmet à ses agents le lien vers ces règles d'essais, sans les réécrire ni en ajouter.

Un changement corrige dans la même PR le document de son sujet, et `docs/architecture.md` s'il déplace un rôle. Une décision du mainteneur entre aussitôt dans `docs/feuille-de-route.md`, avec sa date. Quand un essai apprend quelque chose que la documentation officielle ne dit pas, ajoute-le au fichier concerné.

## Dépôt

- `origin` est GitHub (`Chevek/pixodrome`), où se fait le travail. `codeberg` est l'ancien dépôt, qui n'accepte pas le code écrit avec une IA.
- `Chevek/Fedora-GLF` est un autre projet : ne pas y toucher.
- `main` ne change que par une PR. `gh pr merge N --merge --delete-branch` supprime aussi la branche locale.

## Interfaces

L'intégration à chaque bureau est prioritaire : le moteur est commun, l'UX peut différer. La TUI a le même statut que GNOME et KDE.

## Agent skills

- Issue tracker : GitHub Issues, via `gh`. Voir `docs/agents/issue-tracker.md`.
- Triage labels : les cinq étiquettes par défaut. Voir `docs/agents/triage-labels.md`.
- Domain docs : contexte unique, `GLOSSARY.md` et `docs/adr/`. Voir `docs/agents/domain.md`.
