# Pixodrome

Application qui prépare Fedora pour le jeu, le multimédia et la création de contenu. Cibles : Fedora 44 et 45, GNOME et KDE Plasma. Code, commits et textes sources de l'interface en anglais ; `documentations/` en français.

## Sources de vérité

- Pour Rust, lis la source dans `~/.cargo/registry/src` ou lance `cargo doc` ; vérifie la version dans `Cargo.lock`.
- Versions épinglées : `Cargo.lock` est versionné, et les commandes cargo utilisent `--locked`.
- Oracle avant de conclure : `tools/check.sh` (format, clippy, tests Rust, `tests/*.sh`, `shellcheck`), environ 30 s sur ce PC. C'est lui qui autorise une fusion, avec l'essai de `tests/containers/` qui concerne le changement, lancé ici aussi. GitHub n'est qu'un filet : ne pas attendre ses contrôles. Il relance `tools/check.sh` sur chaque PR et sur `main`, et tous les conteneurs la nuit s'il y a eu un changement, sinon le dimanche ; au début d'une session, `gh run list --branch main --status failure --limit 5` montre ce qui a échoué.
- Voir le plan de cette machine, sans root et sans rien modifier : `cargo run --locked -q -p pixodrome-cli -- plan --catalogue modifications.toml` (`--json`, `--commands`, `--add ID`, `--refuse ID`). Sans `--catalogue`, la commande lit le catalogue installé, absent en développement. `script NOM --directory system` montre en entier un script appelé par ces commandes.
- `modifications.toml` est la seule source des commandes système ; les scripts trop longs pour lui sont dans `system/`, testés par `tests/*.sh` et `shellcheck`. Vérifie chaque paquet avec `dnf repoquery` sur Fedora 44 et 45 avant de l'ajouter.
- Commandes qui remplacent un reste : `tests/containers/leftovers.sh [44|45] [CAS]` les exécute vraiment, dans des conteneurs podman sans root (réseau nécessaire, à lancer à part). Un nouveau cas est une fonction `case_…` de ce script.
- Contrôle des transactions DNF (ADR 0007) : `tests/containers/dnf-actions.sh [44|45]` l'essaie de même. Une commande qui retire ou remplace un paquet le déclare dans `removes`, d'après ce que `leftovers.sh` affiche.
- Appliquer un plan : `pixodrome-cli apply`, jamais sur cette machine. Tout ce qui modifie le système est dans `crates/application`, derrière `Executor` ; les tests le simulent avec `crates/application/tests/fake_computer`. `tests/containers/apply.sh [44|45]` l'essaie vraiment, avec le RPM, `pkexec` et un petit catalogue sans danger.
- Extensions GNOME : `tests/containers/gnome-extensions.sh [44|45]` les active vraiment, avec GNOME Shell sans écran. Ne jamais lancer `system/pixodrome-gnome-extension` ici : il change la session.
- Paquet RPM local : `packaging/build-rpm.sh [DOSSIER]` le construit avec les versions de `Cargo.lock`, dans un conteneur Fedora 44, et le met dans `target/rpm/`. Il contient aussi les changements non validés dans git. Une image avec les outils reste sur la machine (`localhost/pixodrome-rpm-builder:44`). `tests/containers/package.sh [44|45]` le construit, l'installe et le retire dans des conteneurs. Pour ajouter un fichier au paquet : `packaging/pixodrome.spec` ; ceux de `system/` et `system/keys/` y entrent seuls.
- Vraies sessions : `tests/vm/machine.sh` crée des machines virtuelles Fedora 44 et 45, GNOME et KDE, sans root ; `type`, `key` et `screenshot` pilotent leur fenêtre. Étapes et résultats : `documentations/essai-machine-virtuelle.md`.
- Une commande n'est notée « vérifiée » dans `documentations/` qu'après exécution réelle, avec sa date et sa version de Fedora.

## Documentation, à lire selon la tâche

- Avant toute spec ou toute nouvelle étape : `docs/feuille-de-route.md` (décisions déjà validées)
- Paquets, dépôts, pilotes, codecs : `documentations/fedora.md`
- Noyau, signature, Secure Boot, anti-triche : `documentations/secure-boot-eac.md`
- Interface ou programme qui lit le plan en JSON : `docs/plan-json.md`
- Assistant root, application, événements en JSON : `docs/evenements-json.md`
- Détections, vérifications (`check`), ce qui reste à essayer : `documentations/essai-moteur.md`
- Écran ou texte de l'interface GNOME : `documentations/interface-gnome.md`
- Écran ou texte de l'interface KDE : `documentations/interface-kde.md`

Quand un essai apprend quelque chose que la documentation officielle ne dit pas, ajoute-le au fichier concerné.

## Dépôt

- `origin` est GitHub (`Chevek/pixodrome`), où se fait le travail. `codeberg` est l'ancien dépôt : ne rien y pousser, il n'accepte pas le code écrit avec une IA.
- GitHub supprime la branche d'une PR fusionnée ; supprimer aussi la branche locale.
- `Chevek/Fedora-GLF` est un autre projet : ne pas y toucher.

## Interfaces

L'intégration à chaque bureau est prioritaire : le moteur est commun, l'UX peut différer. En cas de conflit, la HIG du bureau l'emporte sur la symétrie entre les deux interfaces.

**GNOME HIG** (GTK 4 + libadwaita 1.9) — https://developer.gnome.org/hig/
- Une chose à la fois, divulgation progressive ; automatiser ce qui peut l'être.
- Listes encadrées avec lignes prédéfinies (`AdwSwitchRow`, `AdwActionRow`, `AdwExpanderRow`), un contrôle par ligne.
- Un seul bouton « suggéré » ou « destructif » par vue, libellé par un verbe précis.
- Toast pour l'erreur bénigne ; dialogue seulement en réponse à une action.
- Utilisable dès 1024×600 ; styles et couleurs Adwaita, personnalisation minimale.

**KDE HIG** (Qt 6 + Kirigami) — https://develop.kde.org/hig/
- Simple par défaut, puissant au besoin ; l'action principale est visible au lancement.
- Pas d'assistant pour demander des préférences, pas de page « Avancé » : montrer les détails sur une sous-page ou un volet au nom explicite.
- `Kirigami.FormLayout`, `InlineMessage`, `PlaceholderMessage` ; unités et couleurs de `Kirigami.Units` et `Kirigami.Theme`.
- Toute erreur dit ce qui s'est passé et propose une action ; aucun échec silencieux.
- Respecter thème, polices et raccourcis du système (`KStandardShortcut`).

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
