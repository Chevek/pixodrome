# Essayer DaVinci Resolve dans un conteneur

Comment installer DaVinci Resolve avec Pixodrome dans un conteneur, puis l'ouvrir, le piloter et le contrôler avec `tools/resolve.sh`, sans rien changer sur l'ordinateur. À lire avant d'essayer une nouvelle version, ou de vérifier ce qu'elle lit et exporte. Ce qui est déjà connu est dans [`recherche-logiciels.md`](../../documentations/recherche-logiciels.md#davinci-resolve).

Il faut `podman`, une carte graphique AMD et le `.zip` téléchargé sur le site de l'éditeur. **Ce fichier et ce qu'il contient n'entrent jamais dans le dépôt** : la licence interdit de copier le logiciel. Avec une carte NVIDIA, l'installation échoue : le conteneur n'a pas son pilote.

## Contrôler une nouvelle version

```sh
tools/resolve.sh create 45 ~/Téléchargements/DaVinci_Resolve_21.0.4_Linux.zip
tools/resolve.sh export 45
tools/resolve.sh reinstall 45
tools/resolve.sh remove 45
```

Environ cinq minutes, et 15 Go sur le disque. Fedora 44 et 45 peuvent tourner en même temps. Un contrôle qui échoue écrit `FAILED` et rend un code d'erreur.

| Commande | Ce qu'elle prouve | Durée |
|---|---|---|
| `create` | `pixodrome-cli`, construit depuis ce dépôt, installe Resolve sans rien d'autre que les paquets du catalogue ; puis comme `libraries` | 1 à 2 min |
| `libraries` | aucune bibliothèque ni aucun symbole ne manque. **Un paquet oublié dans le catalogue échoue**, même si les outils de l'essai l'ont apporté ensuite | 1 s |
| `export` | ouverture par l'entrée de menu, import, montage et export, à la souris ; l'image et le son du résultat sont mesurés. Ce que Resolve a chargé vient aussi du catalogue | 1 min |
| `reinstall` | Resolve ouvert n'est pas désinstallé ; fermé, il part et le projet reste ; réinstallé, il ouvre ce projet et l'exporte | 1 min 50 |
| `install` | donne un autre fichier à Pixodrome, dans le même conteneur, puis comme `libraries` : une version plus récente, ou n'importe laquelle si Resolve y est désinstallé | 1 min |
| `update` | Resolve ouvert n'est pas mis à jour ; fermé, le fichier plus récent prend sa place, les projets sont copiés, et le projet fait avant s'ouvre et s'exporte, avec la langue et la table de couleurs de l'utilisateur. Deux fichiers de versions différentes sont nécessaires | 2 min |
| `formats` | ce que Resolve lit et exporte, par un script ; `formats 45 v` ou `a` pour les images ou les sons seulement | 1 min 40 |
| `import` | Resolve lit l'image et le son des fichiers donnés, comparés à ce qu'il en exporte | 40 s |
| `titles` | un titre dans chaque langue de Pixodrome ; l'image `titles.png` est à regarder | 1 min |
| `open`, puis `do` | rien : laisse Resolve ouvert, pour le piloter | 35 s |

Images et résultats : `target/resolve/VERSION`. `apply.txt` et `uninstall.txt` : ce que Pixodrome a dit.

`create` refuse le reste du plan de Pixodrome, sauf Terra, indispensable, et ce qui fait calculer la carte (`others.py`) : une autre modification pourrait apporter le paquet oublié. Le reste est vrai : le paquet RPM, l'assistant root, DNF. Seul le mot de passe est remplacé par une règle de polkit.

## Contrôler les vidéos converties

Après un changement de ce que le [convertisseur](../../documentations/recherche-convertisseur.md) produit avant le montage, ou avec une nouvelle version de Resolve :

```sh
tests/containers/converter.sh --keep target/converted 45
tools/resolve.sh import 45 target/converted/45/*/*"DaVinci Resolve"*
```

La première commande fabrique des vidéos et les convertit ; la seconde demande le conteneur de `create`. Elle échoue si l'image ou le son d'un seul fichier n'est pas lu. `no track` : le fichier n'a pas de son, ce qui est accepté. N'importe quelle autre vidéo peut être donnée, de quelques secondes seulement : un export est arrêté après 10 secondes.

## Quelle version de Resolve

**La 21.0.4**, tant que le but n'est pas d'essayer une version précise (décision du mainteneur, 31/12/2026) : c'est la dernière essayée dont la version gratuite accepte un script. `formats`, `import` et `titles` en ont besoin. Les autres commandes marchent aussi avec la 21.2.2.

## Piloter Resolve

```sh
tools/resolve.sh open 45
tools/resolve.sh do 45 c:1112,1062 s:3 p:color
```

`c:X,Y` clique, `d:X,Y` double-clique, `k:TOUCHES` appuie, `t:TEXTE` écrit, `s:SECONDES` attend, `p:NOM` prend une image. L'écran mesure 1920 × 1080. Chaque `do` finit par l'image `last.png` : la regarder avant l'étape suivante.

## Pièges

- **Sans entrée son, un export ne finit jamais.** L'outil crée un micro factice ; `--no-microphone` montre le blocage.
- L'écran virtuel est dessiné par la carte graphique. Avec un rendu logiciel (`Xvfb`), Resolve reste à « Loading color page ».
- Avec deux puces graphiques, l'entrée de menu choisit la plus puissante. `--card 0` ou `--card 1`, dans l'ordre de ROCm, impose une autre carte, comme le ferait un utilisateur. La commande affiche celle qui dessine (« Draws with ») et celle qui calcule (« Computes with ») : ce doit être la même.
- Resolve refuse d'exporter hors de `~/Videos`, et sa fenêtre d'erreur bloque un script.
- Les clics visent des endroits fixes : après une nouvelle version, regarder les images avant de conclure à une panne.
- `open`, `export`, `reinstall`, `update`, `formats`, `import` et `titles` commencent par effacer les projets de l'essai précédent.
- La 21.2.2 cache ce qu'elle a chargé : `export` écrit alors « Not checked » au lieu de le contrôler.
- Un conteneur ne prouve rien sur SELinux, une vraie session, ni un PC sans micro.
