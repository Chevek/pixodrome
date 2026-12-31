# Règles de relecture

Pour la personne ou l'agent qui relit une branche ou une PR. Seulement ce qu'aucun outil ne peut vérifier : le reste va dans `tools/check.sh`.

Relire ce que la PR change, sans chercher de défauts plus anciens. Ceux qu'on croise suivent « Défaut trouvé en chemin » (`AGENTS.md`) : les signaler à part.

## Messages

Concerne tout texte que l'utilisateur lit : les phrases de `crates/cli/src/` (surtout `text.rs`, `apply.rs` et `eac.rs`), et les champs `title`, `windows`, `summary` et `notice` de `modifications.toml`.

- **Un message sur un résultat reste vrai dans chaque cas qui y mène** : échec, refus, étape non commencée après une interruption. Retrouver ces cas dans le code qui appelle, et chercher le même défaut dans les autres phrases que la PR change.
  Exemple : « kernel-cachyos-default did not succeed » s'affichait aussi quand l'étape n'avait pas commencé ; « is not done » convient aux deux.
- **Quelqu'un qui vient de Windows le comprend** : un mot de Linux inévitable est expliqué (« the Linux kernel, the core of the system »).
- **Il emploie les mots de `GLOSSARY.md`**, à la ligne « En anglais », et aucun de la ligne « Avoid ».
- **Un message changé l'est aussi là où il est cité** : chercher l'ancien texte dans `documentations/`, `docs/` et `tests/`.
- **Un avertissement du plan (`Warning`) ajouté, retiré ou remplacé garde juste la fin de l'application** : chercher qui le lit dans `crates/application/src/`, car il décide aussi du redémarrage proposé, du bilan et des choix gardés.
  Exemple : « prêt » remplacé par « pas encore » faisait perdre les choix gardés, et taire « ne réactivez pas encore Secure Boot » après un échec.
- **La mise en forme de `pixodrome-cli`** (couleurs, largeur, symboles) suit `documentations/interface-tui.md`.

## Tests rapides

- **Un test de `tools/check.sh` donne le même résultat sur un ordinateur lent, chargé, avec peu de mémoire, sans `podman` et sur un autre système de fichiers** : il fixe lui-même l'heure, la mémoire, les signaux et les outils dont il dépend.
  Exemple : un journal d'essai daté d'une seconde trop tôt passait ici et échouait sur GitHub ; le test lui donne maintenant sa date. La place mesurée par `du` compte les dossiers dans ext4, pas dans Btrfs ni dans `/tmp`.

## Documentation

- **Un changement qui déplace un rôle, ou qui ajoute un fichier, un état ou une étape, corrige dans la même PR `docs/architecture.md` et le document de son sujet.** `tests/documentation.sh` trouve un lien ou un chemin mort, jamais une phrase devenue fausse : c'est à la relecture de la chercher.
- Un écran ou un texte d'interface suit les règles de son document, `documentations/interface-*.md`. Une règle changée l'est dans la même PR.
