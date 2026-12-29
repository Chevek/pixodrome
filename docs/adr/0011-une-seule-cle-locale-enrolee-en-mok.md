# Une seule clé locale, enrôlée comme clé MOK, signe tout ce qui est fabriqué ici

Avec Secure Boot, le module NVIDIA compilé sur l'ordinateur et le noyau CachyOS ont besoin d'une clé propre à cet ordinateur. C'est la **clé locale** : celle qu'`akmods` crée déjà, enrôlée comme clé MOK. Elle demande un redémarrage et un écran à confirmer. La clé personnelle, dans la base « db » du firmware, demandait le Setup Mode : effacer des clés du firmware, avec un chemin par marque et un risque de ne plus démarrer sur un Dell. Ce coût dépasse son intérêt (décision du mainteneur, 28/12/2026).

Cette décision remplace :

- les ADR 0005 et 0008, sur la clé qui signe CachyOS : ce n'est plus une clé personnelle dans le firmware ;
- l'ADR 0006, sur CachyOS écarté avec une carte NVIDIA et Secure Boot actif : signé par une clé MOK, ce noyau accepte les modules que la même clé signe (essai du 28/12/2026). Une clé qui n'est que dans « db » ne suffit pas ([ticket 101 de CachyOS](https://github.com/CachyOS/copr-linux-cachyos/issues/101)).

Restent valables : les ADR 0002, 0007, 0009 et 0010 ; de l'ADR 0006, aucun pilote en place n'est remplacé sans demande, et une clé MOK inconnue laisse le choix du pilote à l'utilisateur ; de l'ADR 0008, CachyOS ne vient que sur demande, et l'état de Secure Boot est expliqué sans être recommandé.

La clé personnelle est retirée du code depuis le 29/12/2026 ([ticket nº 152](https://github.com/Chevek/pixodrome/issues/152)) : plus rien ne la crée, ni ne signe avec elle. Là où une version plus ancienne l'a mise, ce qu'elle a signé démarre encore, et elle est montrée comme un reste, avec la marche à suivre ([détail](../../documentations/secure-boot.md#une-ancienne-clé-personnelle--quitter-cette-clé)).

## La reconnaître sans root

Seul root peut lire la clé d'`akmods`. L'assistant root publie donc une copie de son certificat, jamais de la clé secrète, à l'enrôlement et avant de juger chaque demande. L'analyse compare cette copie à la liste de `shim`. « Enrôlée » veut dire présente dans cette liste.

Une clé enrôlée hors de Pixodrome n'a pas encore de copie : elle est « inconnue, peut-être la clé locale » jusqu'à la première action root, qui ne redemande rien si c'est elle. S'il n'y a pas de clé locale, cette action le laisse lisible aussi, dans un fichier vide. Si elle change ce que le plan savait et refuse la liste pour cela, elle dit de relancer Pixodrome : l'utilisateur n'a rien à choisir. Si `akmods` crée une autre clé, le certificat de l'ancienne est gardé tant qu'elle est enrôlée, pour pouvoir la désigner et la supprimer.

Le plan mène à cette action de lui-même quand « Performance » est là mais incomplet ou à mettre à jour, avec une clé inconnue ou l'ancienne clé d'`akmods` : il retient `secure-boot-mok`, puis le pilote au passage suivant (29/12/2026). L'utilisateur a déjà choisi ce pilote. Une clé inconnue écarte déjà les jeux protégés, et l'écran MOK ne vient que si la clé d'aujourd'hui n'est pas enrôlée. Sans clé inconnue, ou avec l'ancienne clé personnelle, rien n'est demandé d'office.

## Considered Options

- **Garder la clé personnelle à côté** : deux clés, deux parcours et le Setup Mode, pour le même résultat.
- **Rendre lisible le dossier d'`akmods`** : il contient aussi la clé secrète, et ses droits appartiennent au paquet.
- **Demander l'enrôlement dans le doute** : un écran MOK pour rien, que l'utilisateur ne peut pas comprendre.

## Consequences

- EAC v2 refuse toute clé MOK inconnue, même inutilisée (ADR 0005). Avec la clé locale, les jeux protégés ne sont donc pas possibles : y revenir demande de la supprimer, ce que le plan propose avec toutes les cartes, une fois le noyau de Fedora par défaut et, avec une carte NVIDIA, le pilote signé en place. Demander à la fois ces jeux et le noyau CachyOS est refusé, plutôt que de passer par la clé personnelle.
- Un écran MOK manqué perd la demande. Le noyau CachyOS n'est donc installé qu'au passage suivant, une fois la clé enrôlée.
- La copie est publiée à une action root, pas à la création de la clé : entre les deux, le plan peut se tromper de clé. L'assistant juge donc toujours avec la clé d'`akmods` elle-même, jamais avec la copie, et refuse une liste établie avec une ancienne.
