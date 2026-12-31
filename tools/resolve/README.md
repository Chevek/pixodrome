# Essayer DaVinci Resolve dans un conteneur

Comment ouvrir, piloter et contrôler DaVinci Resolve avec `tools/resolve.sh`, sans rien installer sur l'ordinateur. À lire avant d'essayer une nouvelle version, ou de vérifier ce qu'elle lit et exporte. Ce qui est déjà connu est dans [`recherche-logiciels.md`](../../documentations/recherche-logiciels.md#davinci-resolve).

Il faut `podman`, une carte graphique et le `.zip` téléchargé sur le site de l'éditeur. **Ce fichier et ce qu'il contient n'entrent jamais dans le dépôt** : la licence interdit de copier le logiciel.

## Commandes

```sh
tools/resolve.sh create 45 ~/Téléchargements/DaVinci_Resolve_21.0.4_Linux.zip
tools/resolve.sh libraries 45
tools/resolve.sh export 45
tools/resolve.sh remove 45
```

| Commande | Ce qu'elle prouve | Durée |
|---|---|---|
| `create` | l'installation sans root, par dépliage ; environ 10 Go sur le disque | 45 s, une fois les paquets rapides à télécharger |
| `libraries` | aucune bibliothèque ni aucun symbole ne manque (`ldd -r`) | 1 s |
| `export` | ouverture, import, montage et export, à la souris ; l'image et le son du résultat sont mesurés | 1 min |
| `formats` | ce que Resolve lit et exporte, par un script ; `formats 45 v` ou `a` pour les images ou les sons seulement | 1 min 40 |
| `titles` | un titre dans chaque langue de Pixodrome ; l'image `titles.png` est à regarder | 1 min |
| `open`, puis `do` | rien : laisse Resolve ouvert, pour le piloter | 35 s |

Images et résultats : `target/resolve/VERSION`. Un conteneur par version de Fedora : deux essais peuvent tourner en même temps, un sur chacune.

## Quelle version de Resolve

**La 21.0.4**, tant que le but n'est pas d'essayer une version précise (décision du mainteneur, 31/12/2026) : c'est la dernière essayée dont la version gratuite accepte un script. `formats` et `titles` en ont besoin. `libraries` et `export` marchent aussi avec la 21.2.2.

## Piloter Resolve

```sh
tools/resolve.sh open 45
tools/resolve.sh do 45 c:1112,1062 s:3 p:color
```

`c:X,Y` clique, `d:X,Y` double-clique, `k:TOUCHES` appuie, `t:TEXTE` écrit, `s:SECONDES` attend, `p:NOM` prend une image. L'écran mesure 1920 × 1080. Chaque `do` finit par l'image `last.png` : la regarder avant l'étape suivante.

## Pièges

- **Sans entrée son, un export ne finit jamais.** L'outil crée un micro factice ; `--no-microphone` montre le blocage.
- L'écran virtuel est dessiné par la carte graphique. Avec un rendu logiciel (`Xvfb`), Resolve reste à « Loading color page ».
- Avec deux puces graphiques, Resolve peut calculer sur la petite : la commande affiche laquelle. `--card 0` ne lui en laisse voir qu'une.
- Resolve refuse d'exporter hors de `~/Videos`, et sa fenêtre d'erreur bloque un script.
- Les clics visent des endroits fixes : après une nouvelle version, regarder les images avant de conclure à une panne.
- Un conteneur ne prouve rien sur SELinux, une vraie session, ni un PC sans micro.
