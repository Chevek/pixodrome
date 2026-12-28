# Pixodrome

Application qui prépare Fedora pour le jeu, le multimédia et la création de contenu. Cibles : Fedora 44 et 45, GNOME et KDE Plasma. Code, commits et textes sources de l'interface en anglais ; `documentations/` en français.

## Sources de vérité

- Pour Rust, lis la source dans `~/.cargo/registry/src` ou lance `cargo doc` ; vérifie la version dans `Cargo.lock`.
- Versions épinglées : `Cargo.lock` est versionné, et les commandes cargo utilisent `--locked`.
- Oracle avant de conclure : `tools/check.sh` (format, clippy, tests Rust, `tests/*.sh`, `shellcheck`), environ 35 s sur ce PC. C'est lui qui autorise une fusion, avec l'essai de `tests/containers/` qui concerne le changement, lancé ici aussi. GitHub n'est qu'un filet : ne pas attendre ses contrôles. Au début d'une session, `gh run list --branch main --status failure --limit 5` montre ce qui a échoué.
- Avant de lancer ou d'écrire un essai dans un conteneur, ou de construire le RPM : `tests/containers/README.md` (quel essai pour quel changement, mémoire, nouveau cas).
- Voir le plan de cette machine, sans root et sans rien modifier : `cargo run --locked -q -p pixodrome-cli -- plan --catalogue modifications.toml` (`--json`, `--commands`, `--add ID`, `--refuse ID`). Sans `--catalogue`, la commande lit le catalogue installé, absent en développement. `script NOM --directory system` montre en entier un script appelé par ces commandes.
- `modifications.toml` est la seule source des commandes système ; les scripts trop longs pour lui sont dans `system/`, testés par `tests/*.sh` et `shellcheck`. Vérifie chaque paquet avec `dnf repoquery` sur Fedora 44 et 45 avant de l'ajouter.
- Appliquer un plan : `pixodrome-cli apply`, jamais sur cette machine. Seule exception : l'essai EAC v2 de `documentations/essai-eac-pas-a-pas.md`, après la machine virtuelle. Le mainteneur y lance lui-même chaque commande qui modifie le système ; un agent ne fait que des relevés en lecture seule. Tout ce qui modifie le système est dans `crates/application`, derrière `Executor` ; les tests le simulent avec `crates/application/tests/fake_computer`.
- Ne jamais lancer ici, seulement dans un conteneur : `pixodrome-helper --update-system`, qui prépare une vraie mise à jour, et `system/pixodrome-gnome-extension`, qui change la session.
- Vraies sessions : `tests/vm/machine.sh` crée des machines virtuelles Fedora 44 et 45, GNOME et KDE, sans root ; `type`, `key` et `screenshot` pilotent leur fenêtre. Étapes et résultats : `documentations/essai-machine-virtuelle.md`.
- Une commande n'est notée « vérifiée » dans `documentations/` qu'après exécution réelle, avec sa date et sa version de Fedora.

## Documentation, à lire selon la tâche

- Avant toute spec ou toute nouvelle étape : `docs/feuille-de-route.md` (décisions déjà validées)
- Paquets, dépôts, pilotes, codecs : `documentations/fedora.md`
- Noyau, signature, Secure Boot, anti-triche : `documentations/secure-boot-eac.md`
- Interface ou programme qui lit le plan en JSON : `docs/plan-json.md`
- Contrôle EAC (`pixodrome-cli eac`), en texte ou en JSON : `docs/eac-json.md`
- Assistant root, application, événements en JSON : `docs/evenements-json.md`
- Détections, vérifications (`check`), ce qui reste à essayer : `documentations/essai-moteur.md`
- Avant d'écrire, de changer ou de relire un écran ou un texte de l'interface GNOME, ses règles : `documentations/interface-gnome.md`
- Avant d'écrire, de changer ou de relire un écran ou un texte de l'interface KDE, ses règles : `documentations/interface-kde.md`
- Avant d'écrire, de changer ou de relire un écran ou un texte de la TUI, ses règles, à modifier dans la même PR que le code et ses tests : `documentations/interface-tui.md`
- EAC v2, noyaux signés, `akmods` de CachyOS, mises à jour, relance après redémarrage, sources des règles TUI : les fichiers `documentations/recherche-*.md`, qui gardent les preuves ; les décisions sont dans la feuille de route et les ADR
- Relecture d'une branche ou d'une PR : `CODING_STANDARDS.md`
- Avant de lancer des sous-agents sur plusieurs branches : `docs/agents/travail-en-parallele.md`

Quand un essai apprend quelque chose que la documentation officielle ne dit pas, ajoute-le au fichier concerné.

## Dépôt

- `origin` est GitHub (`Chevek/pixodrome`), où se fait le travail. `codeberg` est l'ancien dépôt : ne rien y pousser, il n'accepte pas le code écrit avec une IA.
- GitHub supprime la branche d'une PR fusionnée ; supprimer aussi la branche locale.
- `Chevek/Fedora-GLF` est un autre projet : ne pas y toucher.

## Interfaces

L'intégration à chaque bureau est prioritaire : le moteur est commun, l'UX peut différer. En cas de conflit, la HIG du bureau l'emporte sur la symétrie entre les interfaces. La TUI a le même statut que GNOME et KDE.

**Commun** : clavier seul, lecteur d'écran, grand texte ; jamais la couleur seule. Chaque modification montre le terme Linux et son équivalent Windows. Les textes doivent supporter l'allongement dû à la traduction.

## Langues

en, zh_CN, ru, es, pt_BR, de, fr, ja, pl, ko, tr (gettext, source en).

## Agent skills

### Issue tracker

Tickets dans GitHub Issues, via `gh`. Voir `docs/agents/issue-tracker.md`.

### Triage labels

Les cinq étiquettes par défaut. Voir `docs/agents/triage-labels.md`.

### Domain docs

Contexte unique : `GLOSSARY.md` et `docs/adr/`. Voir `docs/agents/domain.md`.
