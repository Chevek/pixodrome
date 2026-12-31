# L'assistant root ne reçoit que des identifiants

Les commandes s'exécutent en root, alors que l'interface tourne avec les droits de l'utilisateur. L'interface transmet donc à un petit programme lancé par polkit de simples identifiants de modification ; il lit les commandes dans le `modifications.toml` installé, qui appartient à root. Une interface compromise ne peut ainsi pas faire exécuter une commande arbitraire.

Un identifiant valide ne suffit pas : l'assistant refait les détections et refuse une liste incohérente, c'est-à-dire une modification qui ne convient pas à la machine, une incompatibilité, un prérequis absent ou un mauvais ordre. Sinon, une interface compromise ou boguée pourrait installer le mauvais pilote.

Ce qui touche au noyau, au pilote et aux clés est jugé une seconde fois, par des règles qui ne partagent rien avec celles du plan (`crates/engine/src/decision/check.rs`), sur des faits que root relève lui-même. Ces vérifications-là tournent toutes en root, même celles qui n'en ont pas besoin : un programme de l'utilisateur pourrait changer la réponse d'une vérification qui tourne avec ses droits, et faire croire qu'un pilote est refusé. Elles ne font que lire. Ce qui reste inconnu refuse ce qui serait dangereux ; une liste partielle mais sans danger est acceptée (ticket nº 157, 29/12/2026).

Une modification propre à GNOME ou à KDE est acceptée si ce bureau est **installé** : `gnome.desktop` ou `plasma.desktop` existe dans `/usr/share/wayland-sessions`. Aucun autre fichier ne compte, et seul root peut changer ceux-là : l'interface ne peut donc pas falsifier ce fait. L'assistant ne cherche plus le bureau de la session, qui n'existe pas toujours et qu'un fichier de l'utilisateur pouvait changer. Conséquence acceptée, car sans danger : depuis KDE, il accepterait une modification GNOME si GNOME est aussi installé (décision du mainteneur, 31/12/2026).

`pkexec` le lance pour une seule application, donc avec un seul mot de passe. Il n'est pas lancé si elle n'a rien à faire en root, et refuse une étape qui n'a que des commandes de session. Il envoie sa progression en JSON, une ligne par événement.

Il tire lui-même le code MOK et l'envoie à l'interface, qui l'affiche : il ne reçoit ainsi toujours que des identifiants. Ce code n'est jamais écrit dans le journal.

La mise à jour préalable est une action fixe, sans paramètre : ni nom de paquet ni option ne viennent de l'interface. L'assistant prépare la mise à jour, montre ce qu'elle retire, puis attend sur son entrée l'accord de l'utilisateur, avec le même mot de passe. Un refus, ou la fermeture de l'interface, annule la préparation (décision du mainteneur, 27/12/2026).

`pkexec` vide l'environnement, mais transmet le reste de la session : umask, limites de ressources, signaux ignorés ou bloqués, minuterie, priorité, ordonnancement, processeurs autorisés, score OOM (mesuré le 25/12/2026 sur Fedora 44 et 45). Un script de l'utilisateur pourrait ainsi rendre modifiables par tous les fichiers créés en root, ou interrompre une transaction. L'assistant rétablit donc des valeurs normales avant toute autre action.

Lancé depuis une console ou par SSH, il ferait encore partie de la session de l'utilisateur, et la fermer de force le tuerait avec DNF, au milieu d'une transaction. Il se place donc aussitôt dans sa propre unité systemd, `pixodrome-helper-PID.scope` dans `system.slice`, pour ses deux actions et sur tous les bureaux (décision du mainteneur, 31/12/2026). Il garde le même processus, son entrée et sa sortie : la fin de l'interface demande toujours l'arrêt. Il le demande à systemd par `busctl`, avec l'appel que fait `systemd-run --scope`. Cette commande-ci prend la place du programme qui la lance, puis se termine si l'unité est refusée : il ne resterait rien pour continuer. Sans cette unité, l'application continue et l'interface demande de ne pas fermer la session.

## Considered Options

- **Service D-Bus système** : survivrait mieux à un plantage de l'interface, mais bien plus lourd.
- **Vérifier seulement que les identifiants existent** : laisserait passer un choix dangereux pour cette machine.
- **Code MOK tiré par l'interface** : l'assistant recevrait autre chose que des identifiants.
