# Pixodrome

Application qui prépare Fedora pour le jeu, le multimédia et la création de contenu. Cibles : Fedora 44 et 45, GNOME et KDE Plasma. Code, commits et textes sources de l'interface en anglais ; `documentations/` en français.

## Sources de vérité

- Pour Rust, lis la source dans `~/.cargo/registry/src` ou lance `cargo doc` ; vérifie la version dans `Cargo.lock`.
- Versions épinglées : `Cargo.lock` est versionné, et les commandes cargo utilisent `--locked`.
- Oracle avant de conclure : `tools/check.sh` (format, clippy, tests Rust, `tests/*.sh`, `shellcheck`), environ 30 s sur ce PC. C'est lui qui autorise une fusion, avec l'essai de `tests/containers/` qui concerne le changement, lancé ici aussi. Essais longs : pendant un travail à plusieurs branches, chaque branche ne lance que ses cas ; l'ensemble des cas touchés tourne une seule fois, après la dernière fusion. GitHub n'est qu'un filet : ne pas attendre ses contrôles. Il relance `tools/check.sh` sur chaque PR et sur `main`, et tous les conteneurs chaque nuit ; au début d'une session, `gh run list --branch main --status failure --limit 5` montre ce qui a échoué.
- Voir le plan de cette machine, sans root et sans rien modifier : `cargo run --locked -q -p pixodrome-cli -- plan --catalogue modifications.toml` (`--json`, `--commands`, `--add ID`, `--refuse ID`). Sans `--catalogue`, la commande lit le catalogue installé, absent en développement. `script NOM --directory system` montre en entier un script appelé par ces commandes.
- `modifications.toml` est la seule source des commandes système ; les scripts trop longs pour lui sont dans `system/`, testés par `tests/*.sh` et `shellcheck`. Vérifie chaque paquet avec `dnf repoquery` sur Fedora 44 et 45 avant de l'ajouter.
- Commandes qui remplacent un reste : `tests/containers/leftovers.sh [44|45] [CAS]` les exécute vraiment, dans des conteneurs podman sans root (réseau nécessaire, à lancer à part). Plusieurs cas tournent ensemble, et plusieurs lancements peuvent se croiser : le nombre de conteneurs et de compilateurs suit la mémoire et le disque libres (`--jobs N`, `--compilers N` pour le fixer). `--part 2/4` ne prend qu'une part des cas, comme sur GitHub. Un nouveau cas est une fonction `case_…` de ce script, à ajouter à `all_cases` et, s'il dépasse 1 minute, à `minutes` ; `tests/containers-common.sh` contrôle que rien n'est oublié.
- Contrôle des transactions DNF (ADR 0007) : `tests/containers/dnf-actions.sh [44|45]` l'essaie de même. Une commande qui retire ou remplace un paquet le déclare dans `removes`, d'après ce que `leftovers.sh` affiche.
- Appliquer un plan : `pixodrome-cli apply`, jamais sur cette machine. Seule exception : l'essai EAC v2 de `documentations/essai-eac-pas-a-pas.md`, après la machine virtuelle. Le mainteneur y lance lui-même chaque commande qui modifie le système ; un agent ne fait que des relevés en lecture seule. Tout ce qui modifie le système est dans `crates/application`, derrière `Executor` ; les tests le simulent avec `crates/application/tests/fake_computer`. `tests/containers/apply.sh [44|45]` l'essaie vraiment, avec le RPM, `pkexec` et un petit catalogue sans danger.
- Mise à jour préalable : `tests/containers/update.sh [44|45]` la prépare, l'arme et la laisse s'installer au démarrage du conteneur. Ne jamais lancer `pixodrome-helper --update-system` ici.
- Module NVIDIA de Terra compilé avant le redémarrage (`system/pixodrome-module-build`) : `tests/containers/nvidia-update.sh [44|45] [CAS]` met vraiment à jour un ancien pilote et d'anciens noyaux, plusieurs minutes par cas. L'ordinateur de départ est gardé en image locale jusqu'au lendemain (`--remake` le refait) ; celles des jours passés sont supprimées au lancement suivant.
- Conteneurs avec systemd (`apply`, `stop`, `update`, `gnome-extensions`, `nvidia-update`) : ils attendent d'eux-mêmes si `fs.inotify.max_user_instances` (128 par défaut, pour tout l'utilisateur) est presque épuisé. Ne pas changer ce réglage.
- Extensions GNOME : `tests/containers/gnome-extensions.sh [44|45]` les active vraiment, avec GNOME Shell sans écran. Ne jamais lancer `system/pixodrome-gnome-extension` ici : il change la session.
- Paquet RPM local : `packaging/build-rpm.sh [DOSSIER]` le construit avec les versions de `Cargo.lock`, dans un conteneur Fedora 44, et le met dans `target/rpm/`. Il contient aussi les changements non validés dans git. Une image avec les outils reste sur la machine (`localhost/pixodrome-rpm-builder:44`). `tests/containers/package.sh [44|45]` le construit, l'installe et le retire dans des conteneurs. Pour ajouter un fichier au paquet : `packaging/pixodrome.spec` ; ceux de `system/` et `system/keys/` y entrent seuls.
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
