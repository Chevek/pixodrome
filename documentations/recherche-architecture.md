# Recherche : réorganiser le code avant les prochaines étapes

**Question :** quelles parties du code gêneront les étapes 5 à 8 de la [feuille de route](../docs/feuille-de-route.md), et quand les réorganiser ? À lire avant la spec d'une de ces étapes, et avant toute nouvelle revue d'architecture.

Revue du 30/12/2026, par lecture seule du code, sans essai. **Ce sont des propositions : le mainteneur n'a décidé que la première, la deuxième et la cinquième.** Une fois choisie, chacune se discute, puis reçoit sa spec. Le code bouge : revérifier les preuves avant d'agir. Elles nomment des fichiers et des fonctions, pas des lignes.

| Proposition | Conseil | Quand |
|---|---|---|
| 1. Un parcours commun aux interfaces | décidée | [spec nº 186](https://github.com/Chevek/pixodrome/issues/186), puis tranche 2, [spec nº 269](https://github.com/Chevek/pixodrome/issues/269) |
| [2. Toute la décision derrière `decide`](#2-toute-la-décision-derrière-decide) | décidée | [spec nº 290](https://github.com/Chevek/pixodrome/issues/290), avant la spec de l'étape 6 |
| [3. Un seul endroit qui reconnaît un noyau](#3-un-seul-endroit-qui-reconnaît-un-noyau) | fort | début de l'étape 6 |
| [4. L'image d'Universal Blue à part du pilote](#4-limage-duniversal-blue-à-part-du-pilote) | à étudier | premier ticket du noyau OGC, étape 6 |
| [5. Une étape sans root à part entière](#5-une-étape-sans-root-à-part-entière) | faite, sauf l'étape guidée | [ticket nº 218](https://github.com/Chevek/pixodrome/issues/218) |
| [6. Des phrases pour les quatre interfaces](#6-des-phrases-pour-les-quatre-interfaces) | à étudier | avant la TUI, étape 7 |
| [7. Connaître l'ordinateur sans calculer un plan](#7-connaître-lordinateur-sans-calculer-un-plan) | à étudier | notifications de l'étape 6 |
| [8. Des réponses d'exemple vérifiées](#8-des-réponses-dexemple-vérifiées) | incertain | si l'étape 6 ajoute plusieurs scripts à interroger |

## 2. Toute la décision derrière `decide`

**Problème.** `crates/engine/src/decision.rs` annonçait que rien d'autre ne décide du noyau, du pilote et de la clé. Mais `crates/engine/src/decided.rs` corrigeait la décision après coup, là où la preuve (`crates/engine/src/decision/proof.rs`) ne regarde pas.

**Idée.** Les faits donnés à `decide` disent aussi que le pilote a une mise à jour à recevoir, et chaque refus garde sa cause. `decided.rs` ne fait plus que traduire.

**Preuves**

- Fait : « aucun noyau à signer » est un fait ([ticket nº 291](https://github.com/Chevek/pixodrome/issues/291)) ; compléter le pilote est une étape de `decide` ([nº 292](https://github.com/Chevek/pixodrome/issues/292)), qui demande aussi la clé locale qu'il lui faut ([nº 293](https://github.com/Chevek/pixodrome/issues/293)). Le plan n'ajoute plus rien à la demande.
- Reste : avant d'activer Secure Boot, `settle` (`crates/engine/src/decided.rs`) ramène toutes les étapes en un seul passage, et `next_steps` devine ce que chacune attend. `Follower::later`, dans le même fichier, tait aussi une étape que `decide` a remise à plus tard : compléter le pilote déjà là, s'il est refusé par Secure Boot ou si c'est « Protected Games ». Avant d'activer Secure Boot, cette étape peut donc manquer dans la liste appliquée.
- `kernels_not_ready` (`crates/engine/src/decided/readiness.rs`) refait la table « qui a signé, quelle clé est là », déjà dans `crates/engine/src/decision/decide/steps.rs`.
- Seuls `acceptance.rs` et `told.rs` couvrent ce qui reste, sur un ordinateur simulé sur 211.

**Gain.** La preuve couvre toute la décision. Le noyau OGC devient une table à compléter, et le compilateur réclame chaque cas.

**À garder.** `decide`, `check` et `proof` ne partagent aucune règle ([ADR 0002](../docs/adr/0002-assistant-root-par-identifiants.md)). `crates/engine/tests/real_catalogue.rs` (environ 6 000 lignes) redit une partie de ces règles : l'alléger après, jamais avant, car c'est aujourd'hui leur contrôle le plus large.

## 3. Un seul endroit qui reconnaît un noyau

**Problème.** Un noyau OGC s'appelle `7.3.9-ogc2.1.fc45.x86_64`. Huit fichiers de `system/` reconnaissent les noms de noyaux, chacun avec sa formule, et aucun ne connaît cette forme. La note [`recherche-noyaux-signes.md`](recherche-noyaux-signes.md) n'en nomme que deux à corriger.

**Idée.** Un module répond à « quel est ce noyau ? » et donne ce qui en découle : qui le signe, s'il convient aux jeux protégés. La règle du noyau par défaut quitte le catalogue pour le script qui l'applique déjà.

**Preuves**

- Les huit : `97-pixodrome-eac.install`, et `pixodrome-` suivi de `default-kernel`, `driver-kernel`, `fedora-kernel`, `kept-kernel`, `module-build`, `nvidia-signed` et `signatures`. Pour les retrouver : `grep -lF 'fc[0-9]' system/*`.
- L'exception `cachyos-eac` est écrite dans trois scripts, dans le catalogue et dans `crates/engine/src/detections/local_key.rs`.
- `headers` (`crates/application/src/update/module.rs`) tient à la main la liste des variantes de CachyOS.
- Le moteur ne connaît que deux noyaux par défaut, Fedora et CachyOS, opposés l'un à l'autre (`crates/engine/src/role.rs`). Le script `pixodrome-default-kernel` devine ce choix d'après la présence de fichiers. OGC en ferait un troisième.

**Gain.** OGC s'ajoute à un endroit, et un oubli ne passe plus en silence. Les réglages par noyau posent la même question. Les tests deviennent une table de noms.

**À garder.** Les scripts copiés dans `/etc/kernel/install.d` doivent marcher même sans Pixodrome.

## 4. L'image d'Universal Blue à part du pilote

**Problème.** Le noyau OGC doit reprendre ce que `system/pixodrome-nvidia-signed` fait pour le pilote : trouver la dernière image, vérifier sa signature, installer, verrouiller, rétablir après un échec. Mais tout y est mêlé à NVIDIA. Sans cette carte, le noyau OGC ne serait même pas reconnu comme installé.

**Idée.** Un module installe et surveille les paquets d'une image signée. Le pilote et le noyau OGC s'en servent.

**Preuves**

- `has_signed_module` prouve l'installation par le module `nvidia`.
- `look_for_latest` efface de la réponse un noyau qui n'a pas un nom de Fedora.
- `kernel_packages` compte deux paquets que l'image OGC n'a pas.

**Gain.** Une seule vérification de signature et un seul verrouillage, et les mises à jour hors dépôts valent pour les deux.

**À garder.** Pas avant le noyau OGC : avec le pilote seul, cette séparation ne servirait qu'une fois. Les essais du pilote restent.

## 5. Une étape sans root à part entière

**Problème.** Le travail sans root n'existe que comme la fin d'une étape root. Une AppImage installée dans le dossier personnel demanderait donc un mot de passe, pour lancer un script root vide.

**Idée.** Chaque étape dit qui l'exécute et ce qu'elle attend de l'utilisateur. L'ordre, les sauts et la vérification sont les mêmes des deux côtés.

**Fait** (31/12/2026). Chaque `Step` dit s'il a des commandes de root, de session, ou les deux. L'ordre et les sauts sont dans `crates/application/src/in_order.rs`, commun aux deux côtés. Sans étape de root, il n'y a ni mot de passe ni mise à jour préalable ([format](../docs/evenements-json.md#étapes-sans-root)).

`guided` dit ce que l'étape attend de l'utilisateur : l'écran MOK, ou un fichier à télécharger ([question](interface-parcours.md#le-fichier-à-télécharger)).

**À garder.** Le chemin du fichier choisi ne va jamais à root.

## 6. Des phrases pour les quatre interfaces

**Problème.** Les phrases sont privées à `pixodrome-cli` et parlent de ses commandes : « run pixodrome-cli apply again and answer c again ». Une fenêtre a besoin d'un bouton. Copiées dans chaque interface, elles seraient aussi à traduire plusieurs fois en 11 langues.

**Idée.** Les phrases communes vivent à un seul endroit, avec leur gravité. L'action à faire reste une donnée, que chaque interface dessine.

**Preuves**

- Une trentaine de textes citent `pixodrome-cli`, et environ 70 fonctions écrivent directement dans la sortie.
- Plus de 300 `format!`, dont des phrases assemblées par morceaux, que gettext ne sait pas traduire.
- La gravité est une liste tenue à la main (`write_plan`, `crates/cli/src/text.rs`). Elle s'était écartée de `docs/plan-json.md` pour `kernel-without-driver`, corrigé le 31/12/2026.

**À garder.** Faire d'abord un court essai avec gettext : la forme en dépend. Le parcours commun donne des faits, jamais des phrases ([ADR 0012](../docs/adr/0012-un-parcours-commun-que-chaque-interface-mene.md)).

## 7. Connaître l'ordinateur sans calculer un plan

**Problème.** La fin de vie de Fedora, un noyau resté en arrière ou un module inachevé ne sortent du moteur que comme avertissements d'un plan complet. La vérification quotidienne n'aura besoin que d'eux.

**Idée.** Ces constats deviennent une réponse du moteur à part entière, que le plan lit comme les autres.

**Preuves**

- Dix champs d'`Analysis` n'ont qu'une valeur provisoire tant que `check_states` n'est pas passé : c'est un ordre à connaître (`crates/engine/src/analysis.rs`).
- `pixodrome-signatures` est interrogé depuis quatre fichiers, qui lisent chacun ses codes de sortie : `setup_mode.rs`, `driver_module.rs`, `former_key.rs` et `kept_kernel.rs`.
- Trois fonctions disent s'il y a une carte NVIDIA, et deux d'entre elles comptent aussi une carte inconnue : `has_nvidia` et `may_have_nvidia_card` (`crates/engine/src/secure_boot.rs`), et `may_have_nvidia_card` (`crates/engine/src/decision/decide.rs`).

**Gain.** Des notifications sans plan ni états de tout le catalogue, et des tests par sujet, plus courts.

## 8. Des réponses d'exemple vérifiées

**Problème.** `crates/engine/src/decision/simulated.rs` et `crates/cli/examples/decision-map.rs` répondent `7.3.8-300 …` à la place de `pixodrome-kept-kernel`. Le vrai script n'écrit que des noms complets, comme `7.3.8-300.fc45.x86_64`, et `tools/check.sh` ne peut pas le voir.

**Idée.** Une seule liste de réponses, vérifiée contre le script et rejouée par les simulations.

**Sans conséquence aujourd'hui** : le moteur accepte trois mots quelconques. À faire seulement si l'étape 6 ajoute plusieurs scripts à interroger.

## Regardé, à laisser tel quel

- **`decide`, `check` et `proof` séparés** : voulu par l'ADR 0002.
- **`Machine`, `Executor`, `SessionExecutor`, `Restarter`** : chacun a une version réelle et une version simulée.
- **`helper.rs` et `update/helper.rs`** : ils partagent déjà l'essentiel.
- **`crates/cli/src/json.rs`** : long, mais le compilateur le surveille.
- **Les petits fichiers de phrases** (`kept_kernel.rs`, `end_of_life.rs`…) : les réunir ne ferait que déplacer des lignes.
- **Les mises à jour hors dépôts** : pas de troisième action root, l'application normale suffit.

## À décider en passant

- `settle_alone` (`crates/engine/src/plan.rs`) semble ne servir qu'aux catalogues des tests, car le vrai a toujours des rôles. À retirer si l'étape 5 n'a pas de choix exclusifs.
- `pixodrome-driver-key check` et `pixodrome-signatures` répondent tous deux à « cette clé est-elle acceptée ? ». Comprendre d'abord pourquoi les deux existent.

## Limites

Peu ou pas lus : le contrôle des transactions (`transaction.rs`, `control.rs`, `check.rs` dans `crates/application/src/`), les détections, et la plupart des cas de `tests/containers/leftovers/`.
