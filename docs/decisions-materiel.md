# Carte des décisions : carte graphique, noyau, Secure Boot

Ce que Pixodrome décide selon la carte graphique, le noyau et l'état de Secure Boot, ce qui se passe ensuite, et le sens de chaque paramètre. À lire pour comprendre ces décisions, ou avant d'en changer une.

**Ce fichier est produit par `tools/decision-map.py` : ne pas le modifier à la main.** Les réponses viennent du vrai moteur, interrogé sur 57 507 situations simulées : 9 855 ordinateurs, et ce que l'utilisateur demande. Les mots viennent de `tools/decision-map/words.toml`, le texte de `tools/decision-map/document.md.in`.

| Besoin | Commande |
|---|---|
| Mettre ce fichier à jour après un changement du code ou du catalogue | `tools/decision-map.py` |
| Explorer un ordinateur précis, dans un navigateur | `tools/decision-map.py --page DOSSIER`, puis ouvrir `index.html` (demande Graphviz) |
| Voir ce qu'une décision changerait, avant de la coder | copier `modifications.toml`, changer la copie, puis `tools/decision-map.py --compare COPIE` |
| Voir quels plans un changement déjà fait modifie, et sur quels ordinateurs | `tools/decision-map.py --compare main`, ou une autre version de Git, sans toucher aux fichiers |

`tools/check.sh` échoue si un seul des 48 941 plans simulés change, même sans effet sur un dessin (empreinte : `5ef36a0f125f`), ou si un nom du code n'a pas de définition. Il ne vérifie pas le sens des phrases écrites à la main : les relire alors. Pourquoi ces choix, et ce qui a été écarté : [`recherche-decisions-materiel.md`](../documentations/recherche-decisions-materiel.md).

## L'idée en une minute

Au démarrage, chaque maillon vérifie le suivant. Avec Secure Boot actif, un noyau non signé ne démarre pas, et un module non signé n'est pas chargé.

```mermaid
flowchart LR
  firmware["Firmware<br>clés « db »"] -->|"vérifie"| shim["shim<br>signé par Microsoft"]
  shim -->|"clé de Fedora, « db » ou MOK"| kernel["Noyau"]
  kernel -->|"ses clés, MOK, et « db » chez Fedora"| module["Module NVIDIA"]
  module --> card["Carte graphique"]
  kernel -->|"AMD, Intel : pilote déjà dedans"| card
  eac(["Easy Anti-Cheat v2"]) -.->|"exige des clés reconnues partout"| kernel
  eac -.-> module
```

- **AMD et Intel** : le pilote est dans le noyau. Il reste deux questions : le noyau CachyOS, que Secure Boot refuse s'il n'est pas signé, et l'entrée EAC, qui dépend du matériel et des clés MOK.
- **NVIDIA** : le pilote est un module à part. Il doit exister pour chaque noyau et, avec Secure Boot actif, être signé par une clé que ce noyau connaît. Cette clé décide aussi des jeux protégés. Trois contraintes sur un seul objet : toute la difficulté est là.

### Qui va avec qui

| Pilote | Noyau Fedora | Noyau CachyOS, sur demande | Jeux protégés |
|---|---|---|---|
| AMD, Intel | toujours | oui ; avec Secure Boot, signé par la clé locale | oui, avec le noyau Fedora et sans la clé locale |
| NVIDIA « Performance » | oui, au besoin un noyau gardé, plus ancien ; avec Secure Boot, il faut la clé locale | oui, tous deux signés par la clé locale | jamais |
| NVIDIA « Protected Games » | un noyau précis, verrouillé | jamais : pas de module | oui, selon des utilisateurs ; pas essayé ici |
| NVIDIA, nouveau | toujours | seulement si la carte est trop ancienne ; sinon il faut « Performance » | l'entrée EAC est possible ; pas essayé en jeu |

- **Jeux protégés** : il faut aussi l'UEFI, Secure Boot actif, le TPM 2.0, l'IOMMU, et aucune clé MOK inconnue.
- **Une seule clé est créée ici, la clé locale.** Elle sert à « Performance » et à CachyOS, et empêche les jeux protégés tant qu'elle est enrôlée. Pour y revenir, le plan dit quoi ajouter.
- **CachyOS ne vient jamais d'office.**
- Le noyau OGC n'y est pas : il est décidé, pas encore codé.

### Les priorités du moteur

1. Un pilote NVIDIA sans son module : tout le reste attend la réparation.
2. Ce que l'utilisateur ajoute passe avant tout choix d'office. Ce qu'il refuse ne vient jamais ; si un ajout en a besoin, le plan est refusé.
3. Un pilote déjà en place n'est jamais remplacé sans demande, sauf s'il ne convient plus au matériel : carte changée, ou firmware sans Secure Boot, BIOS ancien compris.
4. Secure Boot actif, ou Setup Mode : « Protected Games ». Sinon : « Performance ». Avec une clé MOK inconnue ou la clé locale et Secure Boot, c'est à l'utilisateur de choisir.
5. **La clé d'abord** : ce que la clé demandée doit signer attend le passage suivant, sauf un pilote que Secure Boot refuse déjà sûrement, remplacé en une fois.
6. Le pilote NVIDIA est choisi d'abord : il peut écarter le noyau CachyOS et l'entrée EAC.
7. Après coup : si Secure Boot refuse un noyau CachyOS installé, retour au noyau Fedora.

## Un ordinateur neuf, sans demande

Processeur x86-64-v3, TPM 2.0 et IOMMU présents. Intel suit la colonne AMD.

| Firmware | Clé MOK | AMD | NVIDIA actuelle (GTX 16, RTX) | NVIDIA série 580 (GTX 750 à 10) |
| --- | --- | --- | --- | --- |
| BIOS ancien, ou UEFI sans Secure Boot | — | noyau Fedora<br>pas d'entrée EAC | « Performance »<br>noyau Fedora<br>pas d'entrée EAC | « Performance »<br>noyau Fedora<br>pas d'entrée EAC |
| Secure Boot inactif<br>Ancienne clé personnelle, Secure Boot inactif | une inconnue, ou la clé locale | noyau Fedora<br>pas d'entrée EAC | « Performance »<br>noyau Fedora<br>pas d'entrée EAC | « Performance »<br>noyau Fedora<br>pas d'entrée EAC |
| Secure Boot inactif<br>Ancienne clé personnelle, Secure Boot inactif | aucune | noyau Fedora<br>entrée EAC | « Performance »<br>noyau Fedora<br>pas d'entrée EAC | « Performance »<br>noyau Fedora<br>pas d'entrée EAC |
| Secure Boot actif<br>Setup Mode<br>Ancienne clé personnelle, Secure Boot actif | aucune | noyau Fedora<br>entrée EAC | « Protected Games »<br>clé d'Universal Blue<br>noyau Fedora<br>entrée EAC | « Protected Games »<br>clé d'Universal Blue<br>noyau Fedora<br>entrée EAC |
| Secure Boot actif<br>Setup Mode<br>Ancienne clé personnelle, Secure Boot actif | une inconnue, ou la clé locale | noyau Fedora<br>pas d'entrée EAC | nouveau, tant que l'utilisateur ne choisit pas un pilote<br>noyau Fedora<br>pas d'entrée EAC | nouveau, tant que l'utilisateur ne choisit pas un pilote<br>noyau Fedora<br>pas d'entrée EAC |
| Illisible | aucune | noyau Fedora<br>pas d'entrée EAC | aucun pilote proposé : réponse illisible<br>noyau Fedora<br>pas d'entrée EAC | aucun pilote proposé : réponse illisible<br>noyau Fedora<br>pas d'entrée EAC |

## Les questions, une par une

Chaque arbre donne toujours la même réponse que le moteur ; une question qui ne change rien n'y est pas. Il concerne un ordinateur neuf, sans demande.

### Quel pilote ?

```mermaid
flowchart LR
  n0{{"Quelle carte ?"}}
  n1(["aucun pilote à ajouter : il est dans Fedora"])
  n2{{"Quel firmware ?"}}
  n3(["« Performance »"])
  n4{{"Quelle clé MOK est déjà là ?"}}
  n5(["« Protected Games »"])
  n6(["nouveau, tant que l'utilisateur ne choisit pas un pilote"])
  n7(["nouveau : carte trop ancienne"])
  n8(["rien de proposé : carte non reconnue"])
  n0 -->|"AMD ou Intel"| n1
  n2 -->|"Secure Boot absent ou inactif<br>Ancienne clé personnelle, Secure Boot inactif"| n3
  n4 -->|"aucune"| n5
  n4 -->|"une inconnue, ou la clé locale"| n6
  n2 -->|"Secure Boot actif<br>Setup Mode<br>Ancienne clé personnelle, Secure Boot actif"| n4
  n0 -->|"NVIDIA actuelle ou série 580"| n2
  n0 -->|"NVIDIA trop ancienne"| n7
  n0 -->|"NVIDIA absente des listes"| n8
```

### Quelle clé ?

```mermaid
flowchart LR
  n0{{"Quelle carte ?"}}
  n1(["aucune clé à ajouter"])
  n2{{"Quel firmware ?"}}
  n3{{"Quelle clé MOK est déjà là ?"}}
  n4(["clé d'Universal Blue"])
  n0 -->|"AMD, Intel ou NVIDIA trop ancienne<br>NVIDIA absente des listes"| n1
  n2 -->|"Secure Boot absent ou inactif<br>Ancienne clé personnelle, Secure Boot inactif"| n1
  n3 -->|"aucune"| n4
  n3 -->|"une inconnue, ou la clé locale"| n1
  n2 -->|"Secure Boot actif<br>Setup Mode<br>Ancienne clé personnelle, Secure Boot actif"| n3
  n0 -->|"NVIDIA actuelle ou série 580"| n2
```

### CachyOS est demandé : quand vient-il ?

Sans demande, un ordinateur neuf garde toujours le noyau Fedora.

```mermaid
flowchart LR
  n0{{"Quel firmware ?"}}
  n1{{"Quelle carte ?"}}
  n2{{"Quel processeur ?"}}
  n3(["CachyOS LTO"])
  n4(["CachyOS LTS"])
  n5{{"Quel processeur ?"}}
  n6(["CachyOS GCC"])
  n7(["noyau Fedora"])
  n8{{"Quelle clé MOK est déjà là ?"}}
  n9{{"Quelle carte ?"}}
  n10(["CachyOS au passage suivant"])
  n2 -->|"x86-64-v3 (depuis 2013-2015)"| n3
  n2 -->|"x86-64-v2 seulement"| n4
  n1 -->|"AMD, Intel ou NVIDIA trop ancienne"| n2
  n5 -->|"x86-64-v3 (depuis 2013-2015)"| n6
  n5 -->|"x86-64-v2 seulement"| n4
  n1 -->|"NVIDIA actuelle"| n5
  n1 -->|"NVIDIA série 580"| n4
  n1 -->|"NVIDIA absente des listes"| n7
  n0 -->|"Secure Boot absent ou inactif<br>Ancienne clé personnelle, Secure Boot inactif"| n1
  n9 -->|"AMD, Intel ou NVIDIA trop ancienne<br>NVIDIA actuelle ou série 580"| n10
  n9 -->|"NVIDIA absente des listes"| n7
  n8 -->|"aucune<br>une inconnue"| n9
  n8 -->|"la clé locale"| n1
  n0 -->|"Secure Boot actif<br>Setup Mode<br>Ancienne clé personnelle, Secure Boot actif"| n8
```

### Une entrée pour les jeux protégés ?

```mermaid
flowchart LR
  n0{{"Quelle carte ?"}}
  n1{{"Quel firmware ?"}}
  n2(["pas d'entrée EAC"])
  n3{{"Quelle clé MOK est déjà là ?"}}
  n4{{"TPM 2.0 et IOMMU ?"}}
  n5(["entrée EAC"])
  n6{{"Quel firmware ?"}}
  n1 -->|"BIOS ancien, ou UEFI sans Secure Boot"| n2
  n4 -->|"présents"| n5
  n4 -->|"absents"| n2
  n3 -->|"aucune"| n4
  n3 -->|"une inconnue, ou la clé locale"| n2
  n1 -->|"Ancienne clé personnelle<br>Secure Boot inactif<br>Secure Boot actif<br>Setup Mode"| n3
  n0 -->|"AMD, Intel ou NVIDIA trop ancienne<br>NVIDIA absente des listes"| n1
  n6 -->|"Secure Boot absent ou inactif<br>Ancienne clé personnelle, Secure Boot inactif"| n2
  n6 -->|"Secure Boot actif<br>Setup Mode<br>Ancienne clé personnelle, Secure Boot actif"| n3
  n0 -->|"NVIDIA actuelle ou série 580"| n6
```

### OBS Studio est demandé : sa caméra virtuelle vient-elle ?

C'est un module ([`recherche-logiciels.md`](../documentations/recherche-logiciels.md)). Un noyau CachyOS l'a déjà. Pour celui de Fedora, il est compilé sur l'ordinateur, et la clé locale le signe si Secure Boot l'accepte déjà : la caméra ne la demande jamais. Avec le même pilote ou le même noyau demandé au lieu d'être déjà là, la réponse est la même.

```mermaid
flowchart LR
  n0{{"Quel firmware ?"}}
  n1{{"Quel pilote est déjà là ?"}}
  n2(["OBS Studio et sa caméra virtuelle"])
  n3(["OBS Studio seul"])
  n4{{"Quel pilote est déjà là ?"}}
  n5{{"Quel pilote est déjà là ?"}}
  n6{{"Quelle clé MOK est déjà là ?"}}
  n7{{"Quel noyau est déjà là ?"}}
  n8{{"Quelle clé MOK est déjà là ?"}}
  n9(["OBS Studio, et sa caméra virtuelle au passage suivant"])
  n10{{"Quel pilote est déjà là ?"}}
  n11{{"Quel noyau est déjà là ?"}}
  n12{{"Quelle carte ?"}}
  n1 -->|"aucun<br>« Performance », avec son module<br>« Protected Games »<br>celui de RPM Fusion"| n2
  n1 -->|"« Performance » sans son module"| n3
  n0 -->|"BIOS ancien, ou UEFI sans Secure Boot"| n1
  n4 -->|"aucun<br>« Performance », avec son module<br>celui de RPM Fusion"| n2
  n4 -->|"« Performance » sans son module<br>« Protected Games »<br>« Protected Games », clé pas encore acceptée"| n3
  n0 -->|"Secure Boot inactif<br>Ancienne clé personnelle, Secure Boot inactif"| n4
  n6 -->|"aucune<br>une inconnue"| n3
  n6 -->|"la clé locale"| n2
  n5 -->|"aucun<br>celui de RPM Fusion"| n6
  n7 -->|"Fedora seul<br>un noyau Fedora gardé, plus ancien<br>CachyOS, celui du catalogue<br>autre variante de CachyOS"| n6
  n8 -->|"aucune"| n3
  n8 -->|"une inconnue"| n9
  n8 -->|"la clé locale"| n2
  n7 -->|"un noyau plus récent attend, son module NVIDIA est inachevé"| n8
  n5 -->|"« Performance », avec son module"| n7
  n5 -->|"« Performance » sans son module<br>« Protected Games »<br>« Protected Games », clé pas encore acceptée"| n3
  n0 -->|"Secure Boot actif<br>Setup Mode"| n5
  n11 -->|"Fedora seul<br>autre variante de CachyOS"| n6
  n12 -->|"AMD, Intel ou NVIDIA trop ancienne"| n2
  n12 -->|"NVIDIA série 580<br>NVIDIA actuelle (GTX 16, RTX)<br>NVIDIA absente des listes"| n6
  n11 -->|"CachyOS, celui du catalogue"| n12
  n10 -->|"aucun"| n11
  n10 -->|"« Performance », avec son module<br>celui de RPM Fusion"| n6
  n10 -->|"« Performance » sans son module<br>« Protected Games »<br>« Protected Games », clé pas encore acceptée"| n3
  n0 -->|"Ancienne clé personnelle, Secure Boot actif"| n10
```

## Ce qui est déjà là change la réponse

### Un pilote NVIDIA est en place

Carte de la série actuelle, noyau Fedora, sans demande.

```mermaid
flowchart LR
  n0{{"Quel pilote est déjà là ?"}}
  n1{{"Quel firmware ?"}}
  n2(["« Performance »"])
  n3{{"Quelle clé MOK est déjà là ?"}}
  n4(["« Protected Games »"])
  n5(["nouveau, tant que l'utilisateur ne choisit pas un pilote"])
  n6{{"Quel firmware ?"}}
  n7(["« Performance » reste"])
  n8{{"Quelle clé MOK est déjà là ?"}}
  n9(["le pilote en place reste, sans être retenu"])
  n10{{"Quel firmware ?"}}
  n11(["réparation du pilote d'abord"])
  n12{{"Quelle clé MOK est déjà là ?"}}
  n13(["pilote à réparer d'abord, sur demande : il lui faut la clé locale"])
  n14{{"Quel firmware ?"}}
  n15{{"Quelle clé MOK est déjà là ?"}}
  n16(["« Protected Games » reste"])
  n17(["le pilote de RPM Fusion reste"])
  n1 -->|"Secure Boot absent ou inactif<br>Ancienne clé personnelle, Secure Boot inactif"| n2
  n3 -->|"aucune"| n4
  n3 -->|"une inconnue, ou la clé locale"| n5
  n1 -->|"Secure Boot actif<br>Setup Mode<br>Ancienne clé personnelle, Secure Boot actif"| n3
  n0 -->|"aucun"| n1
  n6 -->|"Secure Boot absent ou inactif<br>Ancienne clé personnelle"| n7
  n8 -->|"aucune"| n9
  n8 -->|"une inconnue, ou la clé locale"| n7
  n6 -->|"Secure Boot actif<br>Setup Mode"| n8
  n0 -->|"« Performance », avec son module"| n6
  n10 -->|"Secure Boot absent ou inactif<br>Ancienne clé personnelle, Secure Boot inactif"| n11
  n12 -->|"aucune<br>une inconnue"| n13
  n12 -->|"la clé locale"| n11
  n10 -->|"Secure Boot actif<br>Setup Mode<br>Ancienne clé personnelle, Secure Boot actif"| n12
  n0 -->|"« Performance » sans son module"| n10
  n14 -->|"BIOS ancien, ou UEFI sans Secure Boot"| n2
  n15 -->|"aucune"| n16
  n15 -->|"une inconnue, ou la clé locale"| n9
  n14 -->|"Ancienne clé personnelle<br>Secure Boot inactif<br>Secure Boot actif<br>Setup Mode"| n15
  n0 -->|"« Protected Games »"| n14
  n0 -->|"celui de RPM Fusion"| n17
  n0 -->|"« Protected Games », clé pas encore acceptée"| n15
```

### Un noyau CachyOS est en place

« Reste, sans être retenu » : il est toujours installé et par défaut. Sans clé pour le signer, un avertissement dit qu'il serait refusé si Secure Boot était activé.

Le noyau Fedora gardé n'est pas dans cet arbre : [« Performance » ne se compile pas](#-performance--ne-se-compile-pas-pour-le-dernier-noyau).

```mermaid
flowchart LR
  n0{{"Quelle carte ?"}}
  n1{{"Quel firmware ?"}}
  n2{{"Quel noyau est déjà là ?"}}
  n3(["CachyOS LTO"])
  n4(["le noyau CachyOS reste, sans être retenu"])
  n5{{"Quel noyau est déjà là ?"}}
  n6{{"Quelle clé MOK est déjà là ?"}}
  n7(["noyau Fedora remis par défaut"])
  n8{{"Quelle clé MOK est déjà là ?"}}
  n9{{"Quel firmware ?"}}
  n10{{"Quel noyau est déjà là ?"}}
  n11(["CachyOS GCC"])
  n12{{"Quel noyau est déjà là ?"}}
  n13{{"Quelle clé MOK est déjà là ?"}}
  n2 -->|"CachyOS, celui du catalogue"| n3
  n2 -->|"autre variante de CachyOS"| n4
  n1 -->|"Secure Boot absent ou inactif<br>Ancienne clé personnelle"| n2
  n6 -->|"aucune<br>une inconnue"| n7
  n6 -->|"la clé locale"| n3
  n5 -->|"CachyOS, celui du catalogue"| n6
  n8 -->|"aucune<br>une inconnue"| n7
  n8 -->|"la clé locale"| n4
  n5 -->|"autre variante de CachyOS"| n8
  n1 -->|"Secure Boot actif<br>Setup Mode"| n5
  n0 -->|"AMD"| n1
  n10 -->|"CachyOS, celui du catalogue"| n11
  n10 -->|"autre variante de CachyOS"| n4
  n9 -->|"Secure Boot absent ou inactif<br>Ancienne clé personnelle, Secure Boot inactif"| n10
  n13 -->|"aucune<br>une inconnue"| n7
  n13 -->|"la clé locale"| n11
  n12 -->|"CachyOS, celui du catalogue"| n13
  n12 -->|"autre variante de CachyOS"| n8
  n9 -->|"Secure Boot actif<br>Setup Mode<br>Ancienne clé personnelle, Secure Boot actif"| n12
  n0 -->|"NVIDIA actuelle (GTX 16, RTX)"| n9
```

## Ce que l'utilisateur peut demander

### Avec une carte NVIDIA actuelle

| Firmware | Clé MOK | rien | jouer aux jeux protégés | utiliser CachyOS | pilote « Performance » | « Performance » avec la clé locale | CachyOS et « Performance » |
| --- | --- | --- | --- | --- | --- | --- | --- |
| BIOS ancien, ou UEFI sans Secure Boot | — | « Performance »<br>noyau Fedora<br>pas d'entrée EAC | « Performance »<br>noyau Fedora<br>pas d'entrée EAC | « Performance »<br>CachyOS GCC<br>pas d'entrée EAC | « Performance »<br>noyau Fedora<br>pas d'entrée EAC | « Performance »<br>noyau Fedora<br>pas d'entrée EAC | « Performance »<br>CachyOS GCC<br>pas d'entrée EAC |
| Secure Boot inactif<br>Ancienne clé personnelle, Secure Boot inactif | aucune | « Performance »<br>noyau Fedora<br>pas d'entrée EAC | « Protected Games »<br>noyau Fedora<br>entrée EAC | « Performance »<br>CachyOS GCC<br>pas d'entrée EAC | « Performance »<br>noyau Fedora<br>pas d'entrée EAC | « Performance »<br>noyau Fedora<br>pas d'entrée EAC | « Performance »<br>CachyOS GCC<br>pas d'entrée EAC |
| Secure Boot inactif<br>Ancienne clé personnelle, Secure Boot inactif | une inconnue, ou la clé locale | « Performance »<br>noyau Fedora<br>pas d'entrée EAC | « Protected Games »<br>suppression de la clé locale<br>noyau Fedora remis par défaut<br>pas d'entrée EAC | « Performance »<br>CachyOS GCC<br>pas d'entrée EAC | « Performance »<br>noyau Fedora<br>pas d'entrée EAC | « Performance »<br>noyau Fedora<br>pas d'entrée EAC | « Performance »<br>CachyOS GCC<br>pas d'entrée EAC |
| Secure Boot actif<br>Setup Mode<br>Ancienne clé personnelle, Secure Boot actif | aucune | « Protected Games »<br>clé d'Universal Blue<br>noyau Fedora<br>entrée EAC | « Protected Games »<br>clé d'Universal Blue<br>noyau Fedora<br>entrée EAC | « Performance »<br>clé locale<br>CachyOS au passage suivant<br>pas d'entrée EAC | « Performance »<br>clé locale<br>noyau Fedora<br>pas d'entrée EAC | « Performance »<br>clé locale<br>noyau Fedora<br>pas d'entrée EAC | « Performance »<br>clé locale<br>CachyOS au passage suivant<br>pas d'entrée EAC |
| Secure Boot actif<br>Setup Mode<br>Ancienne clé personnelle, Secure Boot actif | une inconnue | nouveau, tant que l'utilisateur ne choisit pas un pilote<br>noyau Fedora<br>pas d'entrée EAC | « Protected Games »<br>clé d'Universal Blue + suppression de la clé locale<br>noyau Fedora remis par défaut<br>entrée EAC au passage suivant | « Performance »<br>clé locale<br>CachyOS au passage suivant<br>pas d'entrée EAC | « Performance »<br>clé locale<br>noyau Fedora<br>pas d'entrée EAC | « Performance »<br>clé locale<br>noyau Fedora<br>pas d'entrée EAC | « Performance »<br>clé locale<br>CachyOS au passage suivant<br>pas d'entrée EAC |
| Secure Boot actif<br>Setup Mode<br>Ancienne clé personnelle, Secure Boot actif | la clé locale | nouveau, tant que l'utilisateur ne choisit pas un pilote<br>noyau Fedora<br>pas d'entrée EAC | « Protected Games »<br>clé d'Universal Blue + suppression de la clé locale<br>noyau Fedora remis par défaut<br>entrée EAC au passage suivant | « Performance »<br>CachyOS GCC<br>pas d'entrée EAC | « Performance »<br>noyau Fedora<br>pas d'entrée EAC | « Performance »<br>noyau Fedora<br>pas d'entrée EAC | « Performance »<br>CachyOS GCC<br>pas d'entrée EAC |
| Illisible | aucune | aucun pilote proposé : réponse illisible<br>noyau Fedora<br>pas d'entrée EAC | aucun pilote proposé : réponse illisible<br>noyau Fedora<br>pas d'entrée EAC | aucun pilote proposé : réponse illisible<br>noyau Fedora<br>pas d'entrée EAC | aucun pilote proposé : réponse illisible<br>noyau Fedora<br>pas d'entrée EAC | aucun pilote proposé : réponse illisible<br>noyau Fedora<br>pas d'entrée EAC | aucun pilote proposé : réponse illisible<br>noyau Fedora<br>pas d'entrée EAC |

- « Au passage suivant » : ce passage demande seulement la clé, et l'ancien pilote ou le noyau Fedora sert d'ici là.
- Secure Boot inactif, « Protected Games » demande lui-même la clé d'Universal Blue à l'écran MOK.

### Avec une carte AMD

| Firmware | Clé MOK | rien | jouer aux jeux protégés | utiliser CachyOS |
| --- | --- | --- | --- | --- |
| BIOS ancien, ou UEFI sans Secure Boot | — | noyau Fedora<br>pas d'entrée EAC | noyau Fedora<br>pas d'entrée EAC | CachyOS LTO<br>pas d'entrée EAC |
| Secure Boot inactif<br>Ancienne clé personnelle, Secure Boot inactif | une inconnue, ou la clé locale | noyau Fedora<br>pas d'entrée EAC | noyau Fedora<br>pas d'entrée EAC | CachyOS LTO<br>pas d'entrée EAC |
| Secure Boot inactif<br>Ancienne clé personnelle, Secure Boot inactif | aucune | noyau Fedora<br>entrée EAC | noyau Fedora<br>entrée EAC | CachyOS LTO<br>entrée EAC |
| Secure Boot actif<br>Setup Mode<br>Ancienne clé personnelle, Secure Boot actif | aucune | noyau Fedora<br>entrée EAC | noyau Fedora<br>entrée EAC | CachyOS au passage suivant<br>clé locale<br>pas d'entrée EAC |
| Secure Boot actif<br>Setup Mode<br>Ancienne clé personnelle, Secure Boot actif | une inconnue | noyau Fedora<br>pas d'entrée EAC | noyau Fedora<br>pas d'entrée EAC | CachyOS au passage suivant<br>clé locale<br>pas d'entrée EAC |
| Secure Boot actif<br>Setup Mode<br>Ancienne clé personnelle, Secure Boot actif | la clé locale | noyau Fedora<br>pas d'entrée EAC | noyau Fedora remis par défaut<br>suppression de la clé locale<br>entrée EAC au passage suivant | CachyOS LTO<br>pas d'entrée EAC |
| Illisible | aucune | noyau Fedora<br>pas d'entrée EAC | noyau Fedora<br>pas d'entrée EAC | noyau Fedora<br>pas d'entrée EAC |

## Après la décision

Ces schémas sont relus à la main dans les scripts de `system/` : le moteur ne les connaît pas. L'outil vérifie seulement que chaque script cité existe.

### « Performance »

```mermaid
flowchart TD
  start["« Performance » est retenu"]
  key["Clé locale demandée ; l'ancien pilote ne change pas, même si l'écran MOK est manqué"]
  build["Module compilé d'avance, rien n'est encore remplacé"]
  swap["Une seule transaction DNF : ancien pilote retiré, nouveau posé"]
  kept(["S'il y avait un pilote, il reste, l'image aussi"])
  pick["Choix du noyau : celui en cours, un autre, sinon un plus ancien de l'archive de Fedora"]
  none["Aucun redémarrage proposé"]
  wait["Module vérifié, redémarrage proposé"]
  mok["Écran MOK au redémarrage : taper le code"]
  works(["Le pilote NVIDIA affiche l'image"])
  stale["Le noyau qui a son module garde la place"]
  nouveau["nouveau affiche l'image, sans performances"]
  start -->|"Secure Boot actif sans la clé locale, et un autre pilote marche"| key
  key -->|"clé confirmée : relancer Pixodrome"| start
  start -->|"clé en ordre, et un autre pilote marche"| build
  start -->|"aucun autre pilote ne marche"| swap
  build -->|"compilé"| swap
  build -->|"échec sur tous les noyaux"| kept
  swap -->|"réussie"| pick
  swap -->|"échec"| kept
  pick -->|"un noyau a son module"| wait
  pick -->|"aucun noyau ne convient"| none
  wait -->|"redémarrage"| works
  wait -->|"clé locale demandée dans ce passage"| mok
  mok -->|"clé acceptée"| works
  mok -->|"demande perdue"| nouveau
  works -->|"nouveau noyau ou nouveau pilote"| stale
  stale -->|"compilé en arrière-plan ou au démarrage"| works
  stale -->|"échec, et aucun autre noyau n'a le module"| nouveau
  stale -->|"inachevé faute de place, et un autre noyau a le module : relancer Pixodrome"| start
  none -->|"redémarrage"| nouveau
  nouveau -->|"relancer Pixodrome : réparation"| start
```

### « Performance » ne se compile pas pour le dernier noyau

```mermaid
flowchart TD
  fails["Le module ne se compile pas pour le noyau en cours"]
  archive["Archive de Fedora : dernière version des branches précédentes, deux essais au plus"]
  kept["Noyau gardé, par défaut, sans correctifs de sécurité"]
  stop["Un pilote qui marchait reste ; sinon, nouveau affiche"]
  again["Nouvel essai avec le dernier noyau"]
  newest(["Le dernier noyau reprend la place"])
  signed(["Noyau d'Universal Blue, encore suivi"])
  fails -->|"un noyau installé convient"| kept
  fails -->|"aucun noyau installé, ni le dernier de Fedora"| archive
  archive -->|"compilé"| kept
  archive -->|"échec, ou archive injoignable"| stop
  kept -->|"chaque mise à jour faite par Pixodrome"| again
  again -->|"échec"| kept
  again -->|"compilé"| newest
  kept -->|"l'utilisateur choisit « Protected Games »"| signed
```

### « Protected Games »

```mermaid
flowchart TD
  start["Contrôle des clés MOK"]
  refused(["Rien n'est téléchargé"])
  key["Clé d'Universal Blue demandée ; l'ancien pilote ne change pas"]
  image["Téléchargement et contrôle de la signature"]
  kept(["S'il y avait un pilote, il reste"])
  swap["Noyau Fedora, module et pilote installés ensemble"]
  locked["DNF ne touche plus à ce noyau ni à ce pilote"]
  mok["Écran MOK au redémarrage : taper le code"]
  works(["Pilote NVIDIA en service ; entrée EAC si le matériel et les clés le permettent"])
  nouveau["Module refusé : nouveau affiche l'image"]
  late["Noyau ancien, sans les derniers correctifs"]
  left(["Verrous retirés"])
  start -->|"clé MOK inconnue, autre que la clé locale"| refused
  start -->|"Secure Boot actif sans la clé d'Universal Blue, et un autre pilote marche"| key
  key -->|"clé confirmée : relancer Pixodrome"| start
  start -->|"clés en ordre, ou aucun pilote à perdre"| image
  image -->|"signature fausse, ou pas de réseau"| kept
  image -->|"signature vérifiée"| swap
  swap -->|"module signé présent"| locked
  swap -->|"échec de la transaction"| kept
  locked -->|"une clé à ajouter, ou la clé locale à supprimer"| mok
  locked -->|"rien à demander : redémarrage"| works
  mok -->|"demandes confirmées"| works
  mok -->|"clé d'Universal Blue perdue, Secure Boot actif"| nouveau
  nouveau -->|"relancer Pixodrome"| mok
  works -->|"Fedora publie un nouveau noyau"| late
  late -->|"Universal Blue le publie : relancer Pixodrome, que rien n'annonce encore"| image
  works -->|"l'utilisateur choisit « Performance »"| left
```

### CachyOS et la clé locale

```mermaid
flowchart TD
  ask["L'utilisateur demande CachyOS"]
  key["Clé locale demandée ; le noyau n'est pas encore installé"]
  missed["Le noyau Fedora démarre, rien n'est perdu"]
  install["Noyau installé, déjà signé si la clé locale est là"]
  works(["CachyOS par défaut"])
  update["Le crochet signe la nouvelle version"]
  waits(["Un noyau qui convient garde la place"])
  refused["Le noyau est refusé : choisir Fedora au menu"]
  fedora(["Noyau Fedora par défaut ; CachyOS reste, et ses mises à jour n'y changent rien"])
  back(["Noyau Fedora par défaut, puis clé locale supprimée ; CachyOS reste, mais Secure Boot le refuse"])
  ask -->|"Secure Boot actif, ou Setup Mode, sans la clé locale"| key
  ask -->|"Secure Boot inactif, ou clé locale enrôlée"| install
  key -->|"clé confirmée : relancer Pixodrome"| ask
  key -->|"écran MOK manqué"| missed
  missed -->|"relancer Pixodrome : nouveau code"| key
  install -->|"redémarrage"| works
  works -->|"nouvelle version, même par DNF seul"| update
  update -->|"signée si la clé est là, module NVIDIA prêt"| works
  update -->|"signature ou module en échec"| waits
  works -->|"Secure Boot activé sans Pixodrome, noyau non signé"| refused
  works -->|"l'utilisateur demande les jeux protégés"| back
  works -->|"l'utilisateur choisit le noyau Fedora"| fedora
  fedora -->|"seulement s'il redemande CachyOS"| works
```

### À chaque démarrage

```mermaid
flowchart TD
  boot["Le firmware lance shim, GRUB, puis le noyau par défaut"]
  refused["Le noyau est refusé : retour au menu"]
  loaded["Le noyau cherche son module NVIDIA"]
  akmods["akmods le compile avant l'écran de connexion"]
  nvidia(["Pilote NVIDIA"])
  nouveau["nouveau, lancé par Pixodrome"]
  repair(["Le plan ne répare que le pilote, si le module manque"])
  boot -->|"Secure Boot actif, noyau non signé"| refused
  boot -->|"noyau accepté"| loaded
  loaded -->|"module présent et accepté"| nvidia
  loaded -->|"« Performance » : module absent"| akmods
  loaded -->|"« Protected Games » : autre noyau que le sien"| nouveau
  loaded -->|"module présent, clé inconnue de Secure Boot"| nouveau
  akmods -->|"compilé"| nvidia
  akmods -->|"échec"| nouveau
  nouveau -->|"relancer Pixodrome"| repair
  refused -->|"menu de démarrage : noyau Fedora"| loaded
```

### Une mise à jour du noyau

```mermaid
flowchart TD
  new["Un nouveau noyau Fedora est publié"]
  normal(["Il s'installe, rien à faire"])
  locked(["Rien ne change : le noyau est verrouillé"])
  ahead["Le module est compilé avant l'installation"]
  behind["Le noyau est installé, l'ancien reste par défaut, akmods compile"]
  alone["Fedora démarre le nouveau noyau, peut-être sans module"]
  held(["Le noyau attend, l'ancien reste"])
  kept(["L'ancien noyau est gardé"])
  ready(["Nouveau noyau, pilote NVIDIA"])
  nouveau["nouveau affiche l'image"]
  new -->|"AMD ou Intel"| normal
  new -->|"« Protected Games »"| locked
  new -->|"« Performance », par Pixodrome"| ahead
  new -->|"« Performance », par DNF, Logiciels ou Discover"| behind
  new -->|"pilote de RPM Fusion, sans choix de noyau"| alone
  ahead -->|"compilé"| ready
  ahead -->|"échec"| held
  behind -->|"une fois compilé, redémarrage suivant"| ready
  behind -->|"échec"| kept
  alone -->|"compilé avant la connexion"| ready
  alone -->|"échec"| nouveau
```

### Secure Boot

```mermaid
flowchart TD
  off(["Inactif : tout démarre"])
  on(["Actif, clés d'usine : Fedora démarre, CachyOS non"])
  local(["Actif, avec la clé locale : CachyOS signé et « Performance » marchent, pas les jeux protégés"])
  setup["Setup Mode : clé maîtresse effacée, Secure Boot inactif"]
  former["Actif, avec une ancienne clé personnelle : ce qu'elle a signé démarre encore"]
  off -->|"utilisateur, une fois tout préparé"| on
  on -->|"utilisateur"| off
  on -->|"clé locale confirmée à l'écran MOK"| local
  local -->|"clé locale supprimée, confirmé à l'écran MOK"| on
  on -->|"utilisateur seul : Pixodrome n'y conduit jamais"| setup
  off -->|"utilisateur seul"| setup
  setup -->|"utilisateur : clés d'usine restaurées, une fois l'ordinateur prêt"| on
  former -->|"clé locale confirmée, puis tout signé de nouveau"| local
```

## Où est la complexité

| Mesure | 28/12/2026, avant | Simulé ce jour-là, à ne pas dépasser | Aujourd'hui |
| --- | --- | --- | --- |
| Décisions possibles pour un ordinateur neuf, sans demande | 21 | 8 | 8 |
| Combinaisons d'avertissements, mêmes situations que ce jour-là | 230 | 106 | 99 |
| Combinaisons d'avertissements, avec les situations ajoutées depuis | — | — | 180 |

- **Décision** : les pilotes, clés, noyaux et entrée EAC à appliquer. Une ancienne clé personnelle ne compte pas : elle n'est pas sur un ordinateur neuf.
- **Les mêmes situations que ce jour-là** : sans la clé locale reconnue, le noyau gardé, ni CachyOS et « Performance » demandés ensemble. Celles qui ne changeaient aucun nombre, comme la marque de l'ordinateur, ne sont plus simulées. La troisième ligne les ajoute : elle n'a pas de mesure d'avant à laquelle se comparer.
- La limite vient de la spec [nº 135](https://github.com/Chevek/pixodrome/issues/135) : ce qu'une simulation avait donné avant d'écrire le code. Aucun contrôle ne la fait respecter : la relire quand ces nombres changent.

Nombre de résultats différents selon la carte, toutes situations comprises :

| Carte | Listes de modifications possibles | Combinaisons d'avertissements |
| --- | --- | --- |
| AMD | 35 | 19 |
| Intel depuis 2020 (Tiger Lake, Arc) | 35 | 19 |
| NVIDIA série 580 (GTX 750 à 10) | 90 | 114 |
| NVIDIA actuelle (GTX 16, RTX) | 94 | 114 |

## Tous les paramètres

### Les mots à connaître

| Mot | Sens |
| --- | --- |
| `Firmware (UEFI)` | le programme de la carte mère, qui démarre l'ordinateur avant Fedora |
| `Secure Boot` | le firmware, puis le noyau, refusent ce qui n'est pas signé par une clé connue |
| `Setup Mode` | la clé maîtresse du firmware est effacée : il en accepte de nouvelles ; Secure Boot est alors inactif |
| `Clés d'usine` | celles que le fabricant a mises ; les restaurer met fin au Setup Mode, et efface une ancienne clé personnelle |
| `db` | la liste de clés rangée dans le firmware lui-même |
| `MOK` | une clé que l'utilisateur ajoute à côté du firmware, en la confirmant sur un écran bleu au démarrage |
| `shim` | le petit programme signé par Microsoft que le firmware lance d'abord ; il connaît la clé de Fedora et les MOK |
| `Noyau` | le cœur du système : il parle au matériel |
| `Module` | un morceau ajouté au noyau ; le pilote NVIDIA en est un, à refaire pour chaque version du noyau |
| `akmods` | l'outil de Fedora qui compile et signe ce module sur l'ordinateur |
| `Clé locale` | la clé qu'akmods crée sur l'ordinateur, enrôlée comme clé MOK : elle signe tout ce qui est fabriqué ici, le module NVIDIA et le noyau CachyOS |
| `Passage` | une application de Pixodrome. Ce qu'une clé signe attend souvent le passage qui suit sa confirmation : un écran MOK manqué ne fait alors rien perdre |
| `Noyau gardé` | un noyau Fedora plus ancien que le dernier, qui reste celui par défaut parce que « Performance » ne se compile pas pour le dernier |
| `nouveau` | le pilote libre des cartes NVIDIA, déjà dans Fedora : il affiche l'image, sans les performances |
| `Série 580, série actuelle` | deux générations du pilote NVIDIA ; les GTX 750 à 10 s'arrêtent à la 580 |
| `Terra` | le dépôt de logiciels d'où viennent « Performance » et Mesa |
| `Universal Blue` | le projet qui publie un module NVIDIA déjà compilé et signé, pour un noyau Fedora précis |
| `Verrou` | DNF laisse de côté les nouvelles versions du noyau et du pilote : elles doivent avancer ensemble |
| `Easy Anti-Cheat v2` | l'anti-triche qui demande un démarrage entièrement signé ; Fortnite est le seul jeu connu qui l'exige sous Linux (28/12/2026) |
| `Entrée EAC` | une ligne en plus dans le menu de démarrage, avec les options que cet anti-triche exige |
| `TPM 2.0` | une puce qui retient ce qui a démarré, pour le prouver ensuite |
| `IOMMU` | une protection qui empêche une carte de lire toute la mémoire |
| `Signatures nécessaires` | Secure Boot est actif, **ou** le firmware est en Setup Mode : Secure Boot est alors à réactiver, et le plan est le même |
| `Prêt` | plus rien de ce qui démarre ne serait refusé par Secure Boot : en Setup Mode, le plan dit alors de restaurer les clés d'usine |
| `Reste` | quelque chose de déjà installé, que Pixodrome n'installerait pas sous cette forme, comme le pilote de RPM Fusion |
| `Noyau refusé` | un noyau installé qui ne convient pas avec Secure Boot actif : il ne démarre pas, ou il refuse le pilote NVIDIA |

### Les clés

| Clé | Où elle est | Qui l'y met | Ce qu'elle signe | Easy Anti-Cheat v2 |
| --- | --- | --- | --- | --- |
| `Clés de Microsoft` | firmware (« db ») | le fabricant | shim | acceptée |
| `Clé de Fedora` | dans shim | Fedora | GRUB, le noyau Fedora | acceptée |
| `Clé d'Universal Blue` | MOK | l'utilisateur, à l'écran MOK, sur demande de Pixodrome | le module de « Protected Games », le noyau OGC | acceptée |
| `Clé locale` | MOK | l'utilisateur, à l'écran MOK, sur demande de Pixodrome ou d'un autre outil | le module compilé sur l'ordinateur, les noyaux CachyOS | **refusée**, même inutilisée |
| `Ancienne clé personnelle` | firmware (« db ») | une version de Pixodrome d'avant le 29/12/2026 ; plus rien ne la crée | ce qu'elle a déjà signé, rien de nouveau | Epic se contredit ; pas essayé en jeu sur Fedora |

### Les noyaux

| Noyau | Ce qui le distingue | Quand | Avec Secure Boot actif | Easy Anti-Cheat v2 |
| --- | --- | --- | --- | --- |
| `Fedora` | celui du système, toujours gardé | toujours | démarre | accepté |
| `Fedora, gardé` | un noyau Fedora plus ancien, déjà installé ou repris dans l'archive de Fedora ; sans correctifs de sécurité | « Performance » ne se compile pas pour le dernier | démarre : même signature | refusé avec « Performance » |
| `CachyOS LTO` | ordonnanceur BORE, compilé par Clang | sur demande : AMD ou Intel, processeur v3 | refusé sans la clé locale | refusé |
| `CachyOS GCC` | le même, compilé par GCC comme le module NVIDIA | sur demande : NVIDIA actuelle, processeur v3 | refusé sans la clé locale, qui signe aussi « Performance » | refusé |
| `CachyOS LTS` | version à maintenance longue, plus ancienne | sur demande : NVIDIA série 580, ou processeur v2 | refusé sans la clé locale, qui signe aussi « Performance » | refusé |
| `Autres variantes de CachyOS` | serveur, temps réel… déjà installées | jamais ; signalées comme un reste | comme les précédents | refusé |
| `OGC (Bazzite)` | noyau de jeu signé par Universal Blue, pour du matériel que Fedora ne gère pas encore | **décidé (ADR 0009), pas encore dans le code** | démarre avec la clé d'Universal Blue | accepté |
| `CachyOS EAC` | noyau de CachyOS reconnu en pratique par l'anti-triche | jamais : écarté (ADR 0009), sans SELinux d'office | demande sa propre clé dans le firmware | accepté en pratique |

### Ce qui est détecté

| Détection | Oui si | Ce qu'elle change |
| --- | --- | --- |
| `gpu-amd` | une carte AMD est là, quel que soit son âge | Mesa de Terra, LACT. Aucune règle de noyau ni de clé |
| `gpu-amd-rocm` | le moteur de calcul d'AMD accepte sa puce (depuis 2014 environ) : c'est son pilote qui le dit, une fois chargé | ROCm, dont DaVinci Resolve a besoin |
| `gpu-intel` | une carte Intel est là, quel que soit son âge | garde les pilotes vidéo Intel déjà installés, retirés sans carte Intel |
| `gpu-intel-recent` | le pilote vidéo d'Intel la connaît (depuis 2014 environ) | décodage vidéo |
| `gpu-intel-opencl` | le moteur de calcul d'Intel la connaît (depuis 2020 environ) | calcul OpenCL |
| `gpu-nvidia-current` | une carte de la série actuelle : GTX 16, RTX | deux pilotes au choix ; noyau CachyOS GCC au lieu de LTO |
| `gpu-nvidia-580xx` | une carte que seul le pilote 580 connaît : GTX 750, 900, 10, Volta | deux pilotes à part ; noyau CachyOS LTS seulement |
| `gpu-nvidia-too-old` | une carte trop ancienne pour ces pilotes | aucun pilote : nouveau, le pilote libre, reste |
| `cpu-x86-64-v3` | le processeur a les instructions de 2013-2015 (AVX2) | CachyOS LTO ou GCC possible |
| `cpu-x86-64-v2` | le processeur a les instructions de 2009 (SSE4.2), avec ou sans v3 | CachyOS LTS possible |
| `cpu-x86-64-v2-only` | v2 sans v3 | CachyOS LTS au lieu de LTO |
| `uefi` | l'ordinateur a démarré en UEFI, et non avec un BIOS ancien | nécessaire à Secure Boot |
| `secure-boot-available` | le firmware a Secure Boot, actif ou non ; jamais avec un BIOS ancien | nécessaire aux clés, au pilote signé et à l'entrée EAC |
| `secure-boot` | Secure Boot est actif, ou le firmware est en Setup Mode et Secure Boot est à réactiver | tout noyau et tout module doit être signé par une clé connue ; « Protected Games » passe avant « Performance » |
| `setup-mode` | la clé maîtresse du firmware est effacée : il en accepte de nouvelles | même plan qu'avec Secure Boot actif ; le plan dit quand restaurer les clés d'usine |
| `personal-key` | l'ancienne clé personnelle est dans « db », la base de clés du firmware. Non en Setup Mode : les clés d'usine l'effaceront | ce qu'elle a signé convient encore ; le plan la montre comme un reste, avec l'étape suivante |
| `tpm2` | une puce TPM 2.0 est là : elle retient ce qui a démarré | nécessaire à l'entrée EAC |
| `iommu` | une unité IOMMU est là : elle empêche une carte de lire toute la mémoire | nécessaire à l'entrée EAC |
| `btrfs` | le disque du système est en Btrfs | rien ici : elle sert à d'autres modifications |
| `unknown-mok` | une clé MOK enrôlée n'est ni celle de Fedora ni celle d'Universal Blue. La clé locale compte aussi | Easy Anti-Cheat v2 la refuse : l'entrée EAC attend son retrait, et aucun pilote ne vient d'office avec Secure Boot actif |
| `default-kernel-followed` | le menu de démarrage suit le noyau par défaut (`GRUB_DEFAULT=saved`) | sinon, un avertissement dit qu'aucun choix de noyau n'aura d'effet |
| `cachyos-with-local-key` | un noyau CachyOS est là, et la clé locale est enrôlée | la clé locale signe ce noyau, même si Secure Boot est inactif |
| `removable-mok` | la clé locale, ou celle qu'akmods avait avant, est enrôlée, ou peut-être | l'utilisateur peut demander sa suppression, pour les jeux protégés |
| `pixodrome-repository` | DNF utilise un dépôt de Pixodrome | rien ici : il sert au convertisseur de vidéos |

### Ce qui peut être appliqué

| Modification | Ce que c'est | Quand elle vient | Ce qui l'empêche |
| --- | --- | --- | --- |
| `terra` | dépôt de logiciels Terra | toujours | rien |
| `nvidia-driver` | pilote « Performance » : module compilé et signé sur l'ordinateur | d'office si Secure Boot est inactif ; sinon sur demande, avec la clé locale | un autre pilote déjà là ; « Protected Games » |
| `nvidia-driver-580xx` | le même, pour la série 580 | comme le précédent | comme le précédent |
| `nvidia-signed` | pilote « Protected Games » : module compilé et signé par Universal Blue, avec son noyau Fedora | d'office avec Secure Boot actif ou en Setup Mode, si aucune clé MOK inconnue n'est là ; sinon sur demande | firmware sans Secure Boot, ou BIOS ancien ; noyau CachyOS demandé ; une clé MOK inconnue qui n'est pas la clé locale ; un autre pilote déjà là |
| `nvidia-signed-580xx` | le même, pour la série 580 | comme le précédent | comme le précédent |
| `universal-blue-key` | clé MOK d'Universal Blue, reconnue par Easy Anti-Cheat v2 | avec « Protected Games », si les signatures sont nécessaires ; sinon, ce pilote la demande lui-même | — |
| `akmods-key-removal` | retire la clé locale, qu'Easy Anti-Cheat v2 refuse | si l'utilisateur demande les jeux protégés alors qu'elle est enrôlée, ou peut-être | sans le noyau Fedora par défaut ni, avec NVIDIA, le pilote signé, elle ne vient pas |
| `secure-boot-mok` | la clé locale : créée par akmods, enrôlée par l'écran MOK | Secure Boot actif ou à réactiver, et « Performance » ou CachyOS demandé ; gardée si elle est déjà là | « Protected Games », entrée EAC, suppression de cette clé |
| `obs-studio` | OBS Studio, pour filmer ou diffuser l'écran | seulement sur demande | rien |
| `obs-virtual-camera` | caméra virtuelle d'OBS Studio : un module du noyau, que CachyOS a déjà ; pour Fedora, compilé sur l'ordinateur et signé par la clé locale si elle est là | avec OBS Studio, sauf refus | « Protected Games » en place ou demandé ; avec le noyau de Fedora, Secure Boot actif, en Setup Mode ou inconnu, sans la clé locale. OBS Studio vient quand même |
| `cuda` | calcul sur carte NVIDIA (OpenCL, outils CUDA) | avec « Performance » | « Protected Games », qui l'inclut déjà |
| `cuda-580xx` | le même, pour la série 580 | avec « Performance » | « Protected Games », qui l'inclut déjà |
| `amd-codecs` | Mesa de Terra : décodage vidéo complet et Vulkan | avec une carte AMD | — |
| `rocm` | calcul sur carte AMD (ROCm, HIP, OpenCL) | avec une carte AMD que ROCm accepte | — |
| `intel-codecs` | décodage vidéo sur carte Intel | avec une carte Intel depuis 2014 | — |
| `intel-opencl` | calcul sur carte Intel (OpenCL) | avec une carte Intel depuis 2020 | — |
| `lact` | réglage des ventilateurs et de la puissance | avec une carte AMD ou NVIDIA | — |
| `kernel-cachyos-lto` | noyau CachyOS optimisé par Clang (ThinLTO) | sur demande, sans NVIDIA, processeur v3 ; avec les signatures nécessaires, une fois la clé locale confirmée | carte NVIDIA prise en charge |
| `kernel-cachyos-gcc` | noyau CachyOS compilé par GCC, comme le module NVIDIA | sur demande, avec NVIDIA actuelle, processeur v3 et « Performance » ; de même pour la clé | « Protected Games » |
| `kernel-cachyos-lts` | noyau CachyOS à maintenance longue | sur demande, avec la série 580 et « Performance », ou un processeur v2 ; de même pour la clé | « Protected Games » |
| `kernel-cachyos-local-signing` | signe les noyaux CachyOS avec la clé locale, à chaque mise à jour | d'office, si un noyau CachyOS est là et la clé locale enrôlée | suppression de la clé locale |
| `kernel-cachyos-default` | démarre sur CachyOS | avec un noyau CachyOS | retour au noyau Fedora |
| `kernel-fedora-default` | démarre sur le noyau Fedora | d'office si Secure Boot refuse le noyau CachyOS installé ; avant de supprimer la clé locale ; sinon sur demande, et ce choix tient aux passages suivants | CachyOS par défaut |
| `cachyos-settings` | réglages système de CachyOS | avec un noyau CachyOS | — |
| `ananicy-cpp` | priorités automatiques des programmes | avec un noyau CachyOS | — |
| `sched-ext` | autres façons de partager le processeur | avec un noyau CachyOS et un processeur v3 | — |
| `ksm` | mise en commun de la mémoire identique | sur demande, avec un noyau CachyOS | — |
| `eac-boot-entry` | entrée du menu de démarrage conforme à Easy Anti-Cheat v2 | d'office avec un firmware qui a Secure Boot, TPM 2.0 et IOMMU | clé MOK inconnue, clé locale comprise ; « Performance » ou pilote de RPM Fusion |
| `ntsync` | synchronisation des jeux Windows par le noyau | toujours | rien |

### Les champs du catalogue

« reste » : champ propre à ce qui est déjà installé (`[[leftover]]`).

| Champ | Sens |
| --- | --- |
| `id` | nom stable, employé par `--add` et `--refuse` |
| `title` | nom lu par l'utilisateur |
| `summary` | ce que font les commandes, en une phrase |
| `category` | groupe à l'écran |
| `source` | page officielle qui documente ce qui est fait |
| `windows` | équivalent dans Windows |
| `notice` | avertissement affiché avant le choix |
| `notice_if_only` | un second avertissement, si le plan ne retient que celle-ci de `requires_any` |
| `mode` | `essential` : toujours ; `auto` : d'office, refusable ; `optional` : au choix |
| `default` | si elle est optionnelle : cochée au départ ou non |
| `desktops` | bureaux concernés |
| `when` | détections toutes nécessaires |
| `when_any` | détections dont une suffit |
| `when_none` | détections qui l'excluent |
| `requires` | modifications à appliquer avant |
| `requires_any` | modifications dont une au moins doit être retenue |
| `requires_if_nvidia` | de même, seulement avec une carte NVIDIA prise en charge ou non reconnue |
| `role` | l'étape de la décision que cette entrée réalise : installer ce pilote, enrôler cette clé… Il dit aussi ce qui la signe et ce qu'elle annule |
| `conflicts` | modifications incompatibles |
| `choice` | groupe dont une seule peut être retenue : les pilotes NVIDIA |
| `on_demand` | ne vient que si une autre en a besoin |
| `needs_module` | logiciel qui ne sert à rien sans un module du noyau, que Secure Boot peut refuser |
| `selected_with` | vient d'office avec ce logiciel, sauf refus |
| `accompanies` | vient et part avec ce logiciel, sans en avoir besoin pour s'installer |
| `needed_to_start` | si elle échoue, aucun redémarrage n'est proposé |
| `takes_effect` | effet au redémarrage, ou à la prochaine session |
| `guided` | ce que seul l'utilisateur peut faire : confirmer une clé à l'écran MOK, ou télécharger un fichier |
| `file_page` | page officielle du fichier que seul l'utilisateur peut télécharger |
| `file_names` | noms que ce fichier peut avoir |
| `check_file` | réussit si le fichier donné est le bon, sans le lancer |
| `space_needed` | place que prennent ce fichier, une fois préparé, et le logiciel installé |
| `prepare_file` | sort de ce fichier ce qu'il faut pour l'installer, et le texte de sa licence |
| `accepted_license` | où est gardé le texte de la licence déjà acceptée |
| `commands` | commandes exécutées en root |
| `check_lost` | réussit si ces parties manquent parce que le noyau ou la clé a changé : elle revient alors sans être demandée |
| `check_parts` | nomme les parties qui manquent, comme un greffon, à ce qui est installé |
| `afterwards` | une ligne à coller ailleurs, montrée après le bilan, et ce qu'elle fait |
| `notice_once_there` | ce qui l'empêche de bien marcher sur cet ordinateur, dit si elle est là : dans le plan, et après le bilan |
| `applied_notices` | ce que l'utilisateur doit savoir de plus, dit après le bilan si cette application vient de la faire |
| `user_commands` | commandes exécutées dans la session |
| `removes` | paquets que ses commandes peuvent retirer ; tout autre retrait bloque |
| `mok_request` | dit si elle fera une demande à l'écran MOK |
| `check` | réussit si elle est déjà faite |
| `check_needs_root` | cette vérification demande root |
| `check_without_root` | ce qui répond à sa place pour le plan, avec ce que root a laissé lisible |
| `check_reports_updates` | elle sait aussi dire si une mise à jour existe |
| `check_pending` | réussit si la demande n'attend plus que le redémarrage |
| `check_signer` | échoue si le firmware refuse la clé qui l'a signée |
| `check_in_place` | réussit si elle est là, mais incomplète : un pilote sans son module, un logiciel sans son entrée de menu |
| `check_older_kernel` | dit si elle apporte un noyau plus ancien que ceux de l'ordinateur |
| `check_extensions_off` | réussit si l'utilisateur a désactivé les extensions de GNOME |
| `uninstall_summary` | logiciel : ce que fait sa désinstallation |
| `uninstall_commands` | logiciel : commandes de sa désinstallation, exécutées en root |
| `uninstall_user_commands` | logiciel : commandes de sa désinstallation, exécutées dans la session |
| `uninstall_removes` | logiciel : paquets qui partent avec lui ; tout autre retrait bloque |
| `uninstall_erases` | logiciel : ce que ces commandes effacent elles-mêmes ; refusées si une donnée de l'utilisateur s'y trouve |
| `uninstall_notices` | logiciel : ce que l'utilisateur doit savoir de plus, dit avant la question et au bilan |
| `check_open` | logiciel : réussit s'il est ouvert, et il n'est alors pas désinstallé |
| `user_data` | logiciel : où sont les données de l'utilisateur, qui restent |
| `explanation` | reste : ce que c'est |
| `action` | reste : ce que font ses commandes, remplacer ou retirer |
| `replaced_by` | reste : la modification qui le remplace d'office |
| `replaced_on_request_by` | reste : celles qui le remplacent, mais seulement sur demande |
| `counts_as` | reste : le logiciel qu'il est déjà, sous une forme que rien ne remplace ; ce logiciel compte comme installé |
| `uninstalled_as` | reste : le logiciel dont la désinstallation retire aussi cette autre forme |
| `removed_with` | reste : la commande que l'utilisateur lance lui-même pour retirer cette autre forme d'un logiciel |
| `keeps_whole` | reste : le dépôt qui le met à jour, et que Pixodrome ne limite donc pas |
| `filtered_by` | reste : la modification qui limiterait ce dépôt |

### Pourquoi une modification est retenue

| Code | Retenue parce que |
| --- | --- |
| `essential` | elle est indispensable |
| `useful-to-everyone` | elle vient sans condition de matériel |
| `made-for-desktop` | elle est faite pour ce bureau |
| `detected` | ce qui a été trouvé la rend utile |
| `selected-by-default` | elle est cochée au départ |
| `already-applied` | elle est déjà là, et reste celle de son groupe |
| `preferred-with` | elle passe en premier à cause de ce qui a été trouvé |
| `first-of-group` | elle est la première possible de son groupe |
| `chosen` | l'utilisateur l'a demandée |
| `update-offered` | déjà là, et l'utilisateur a téléchargé une version plus récente |
| `required-by` | une demande de l'utilisateur en a besoin |
| `needed-by` | une modification retenue en a besoin |
| `selected-with` | un logiciel retenu l'apporte, tant que l'utilisateur ne la refuse pas |
| `refused-kernels` | Secure Boot refuse le noyau CachyOS installé |

### Pourquoi une modification est écartée

| Code | Écartée parce que |
| --- | --- |
| `other-desktop` | elle est faite pour un bureau, et le plan est pour un autre ou pour aucun |
| `not-detected` | il manque un matériel ou un réglage nécessaire |
| `none-detected` | rien de ce qui la rendrait utile n'a été trouvé |
| `ruled-out` | quelque chose sur l'ordinateur l'exclut |
| `undetermined` | une détection nécessaire est sans réponse |
| `not-selected` | elle n'est pas cochée au départ |
| `not-required` | rien n'en a besoin |
| `awaiting-local-key` | elle attend que la clé demandée par ce plan soit confirmée à l'écran MOK, puis un nouveau passage |
| `awaiting-key-removal` | l'entrée EAC attend que la clé locale soit partie |
| `key-on-request` | il lui faut la clé locale, qui ne vient que sur demande |
| `undoes-before-restart` | elle annulerait ce qui vient d'être fait et attend le redémarrage |
| `driver-module-missing` | le pilote NVIDIA doit d'abord être réparé |
| `refused` | l'utilisateur l'a refusée |
| `other-choice` | une autre de son groupe est retenue |
| `no-substitute` | l'utilisateur a refusé celle de son groupe : aucune autre ne la remplace d'office |
| `other-applied` | une autre de son groupe est déjà en place |
| `leftover-in-place` | le pilote de RPM Fusion tient sa place |
| `unsupported-replacement` | elle ne sait pas remplacer ce qui est en place |
| `incompatible` | elle est incompatible avec une modification retenue |
| `leftover-incompatible` | elle est incompatible avec quelque chose de déjà installé |
| `missing-prerequisites` | ce dont elle a besoin n'est pas retenu |
| `no-alternative-prerequisite` | il lui en faut une parmi plusieurs (une clé, un noyau CachyOS), et aucune n'est retenue |

### Les avertissements

Champs et conduite à tenir : [`plan-json.md`](plan-json.md).

| Code | Ce que l'utilisateur apprend |
| --- | --- |
| `driver-module-missing` | le noyau en cours n'a pas son module NVIDIA : réparer d'abord |
| `restart-expected` | une application précédente attend un redémarrage |
| `end-of-life` | la fin de vie de cette version de Fedora est proche ou passée : la date, et le dernier jour où Pixodrome agit |
| `untested-desktop` | la session est celle d'un autre bureau que GNOME et KDE : rien de ce qui leur est propre n'est proposé |
| `no-desktop` | une console ou SSH, sans bureau installé, ou avec les deux : rien de ce qui leur est propre n'est proposé |
| `kernel-of-former-fedora` | après une montée de version, « Protected Games » garde le noyau de l'ancienne version de Fedora : lequel, et si ce plan le remplace, s'il faut revenir plus tard, ou si la recherche a échoué |
| `default-kernel-ignored` | le menu de démarrage ne suit pas le noyau par défaut : la commande à lancer d'abord |
| `default-kernel-unknown` | impossible de savoir si ce menu le suit |
| `refused-kernels` | un noyau installé ne convient pas avec Secure Boot actif : il ne démarre pas, ou refuse le pilote NVIDIA ; voici les issues |
| `kernels-unknown` | rien ne dit si Secure Boot accepte un noyau installé : comment choisir celui de Fedora au démarrage |
| `local-key-first` | la clé d'abord : ce qui en dépend vient au passage suivant, et rien n'est remplacé d'ici là |
| `eac-entry-later` | l'entrée EAC viendra au passage suivant, une fois la clé inconnue retirée |
| `protected-games-on-request` | la clé locale empêche les jeux protégés : comment y revenir |
| `other-unknown-key` | une clé MOK inconnue n'est pas la clé locale : Pixodrome ne la retire jamais, et l'entrée EAC reste écartée |
| `not-ready-for-secure-boot` | Setup Mode : ne pas restaurer les clés d'usine maintenant, et pourquoi |
| `turn-secure-boot-back-on` | Setup Mode, et l'ordinateur est prêt : restaurer les clés d'usine, puis activer Secure Boot |
| `former-personal-key` | une ancienne clé personnelle est dans le firmware : ce qu'elle a signé, et l'étape suivante pour la quitter |
| `unsigned-kernels` | ce noyau ne démarrera plus si Secure Boot est activé sans repasser par Pixodrome |
| `superseded-kernel` | série 580 : le noyau CachyOS installé ne convient plus au pilote ; le LTS vient à côté, l'autre reste |
| `kernel-without-driver` | un noyau CachyOS est là, mais « Protected Games » ne va qu'avec celui de Fedora |
| `kernel-needs-driver` | CachyOS est demandé, mais « Protected Games » est en place : il lui faut « Performance », à ajouter avec lui |
| `eac-entry-blocked` | une option de démarrage empêche l'entrée EAC |
| `older-kernel` | « Protected Games » apporte un noyau plus ancien |
| `unknown-kernel` | impossible de savoir quel noyau « Protected Games » apporte |
| `older-kernel-possible` | un noyau Fedora plus ancien sera peut-être téléchargé, si « Performance » ne se compile pas pour les récents ; sa taille maximale |
| `kernel-kept` | un noyau plus ancien est gardé, pourquoi, et qu'il ne reçoit plus de correctifs de sécurité |
| `driver-unfinished` | le module NVIDIA du dernier noyau est inachevé, pourquoi si c'est prouvé, quel noyau démarre en attendant, et ce qui le répare |
| `nvidia-too-old` | carte trop ancienne : nouveau reste |
| `nvidia-two-series` | deux cartes NVIDIA de séries différentes : une seule aura son pilote |
| `nvidia-free-driver` | la carte NVIDIA reste sur nouveau, le pilote libre |
| `nvidia-key-missing` | Secure Boot refuse le pilote en place ; voici les solutions |
| `applied-incompatible` | une modification déjà là est incompatible avec le plan, et reste. Jamais pour un noyau, un pilote ou une clé |
| `applied-kept` | une modification déjà là ne convient plus, et reste. Même exception |
| `software-lost` | un logiciel installé part avec un pilote demandé, ou ne sert plus avec Secure Boot, ou sans la clé locale |
| `applied-refused` | l'utilisateur refuse une modification déjà là : elle reste |
| `installed-software-refused` | l'utilisateur refuse un logiciel déjà là : il reste, et se désinstalle à part |
| `leftover-incompatible` | une demande est incompatible avec quelque chose de déjà installé |
| `unsupported-replacement` | ce remplacement n'est pas encore pris en charge |
| `applied-incompatible-leftover` | une modification déjà là est incompatible avec quelque chose d'installé |

### Les états

| État | Sens |
| --- | --- |
| `to-do` | à faire |
| `done` | déjà faite |
| `update-available` | faite, une version plus récente existe |
| `parts-missing` | faite, mais des parties manquent, comme un greffon |
| `undetermined` | sans réponse : ni oui ni non |

### Les scripts

| Script | Rôle | Qui l'appelle |
| --- | --- | --- |
| `pixodrome-driver-module` | dit si un noyau a son module NVIDIA, et lequel ; le compile | le moteur, et les scripts qui choisissent un noyau ou un pilote |
| `pixodrome-driver-kernel` | choisit le noyau qui reçoit « Performance », au besoin un plus ancien, et remplace l'ancien pilote en une fois | le catalogue |
| `pixodrome-module-build` | compile le module d'avance, avant une mise à jour ; fait attendre ce qui échoue | la mise à jour préalable, `pixodrome-driver-kernel`, `pixodrome-check-updates`, `pixodrome-update-needs` |
| `pixodrome-nvidia-signed` | télécharge, vérifie, installe, verrouille et quitte « Protected Games » | le catalogue |
| `pixodrome-default-kernel` | met par défaut un noyau qui a son module et que Secure Boot accepte | DNF, l'installation de chaque noyau, le catalogue, `pixodrome-driver-kernel`, `pixodrome-nvidia-signed` |
| `pixodrome-camera` | installe la caméra virtuelle d'OBS Studio, compile son module et le fait signer, ou règle celui de CachyOS, dit ce qui lui manque, et la retire | le catalogue, `pixodrome-nvidia-signed` |
| `pixodrome-nouveau` | au démarrage, lance nouveau si le module NVIDIA n'est pas chargé | le démarrage de l'ordinateur |
| `pixodrome-driver-key` | dit si Secure Boot accepte la clé du module, ou si la clé locale l'a signé ; `rebuild` le recompile | le catalogue, le moteur ; `rebuild`, l'utilisateur |
| `pixodrome-akmods-key` | crée la clé qui signe les modules compilés ici | le catalogue, `pixodrome-module-build` |
| `pixodrome-mok` | fait les demandes de l'écran MOK, avec un seul code | le catalogue |
| `pixodrome-personal-key` | dit si l'ancienne clé personnelle est encore dans le firmware | le catalogue, pour le reste `former-personal-key` |
| `pixodrome-check-updates` | dit s'il y a des mises à jour | Pixodrome, avant d'appliquer |
| `pixodrome-update-needs` | calcule le téléchargement et la place nécessaires | la mise à jour préalable |
| `pixodrome-dnf-plan` | lit ce que DNF changerait | `pixodrome-module-build` et `pixodrome-update-needs` |
| `96-pixodrome-nvidia-titles.install` | avec « Protected Games », écrit « no NVIDIA driver » dans le menu, à côté d'un noyau sans module | chaque installation de noyau |
| `96-pixodrome-sign.install` | signe chaque noyau CachyOS avec la clé locale, si elle est enrôlée | chaque installation de noyau, et le catalogue |
| `97-pixodrome-eac.install` | refait l'entrée EAC pour le noyau le plus récent qui convient | chaque installation ou retrait de noyau, et le catalogue |
| `98-pixodrome-fedora-default.install` | garde le noyau Fedora par défaut | chaque installation ou retrait de noyau, et le catalogue |
| `98-pixodrome-driver-default.install` | avec un pilote NVIDIA de Pixodrome, fait attendre un nouveau noyau tant qu'il n'a pas son module ; avec toutes les cartes, retire la place par défaut à un noyau que Secure Boot refuse | chaque installation ou retrait de noyau |
| `pixodrome-signatures` | dit si Secure Boot accepte un noyau et son module NVIDIA, et si une clé est enrôlée | le moteur, le catalogue, et les scripts qui choisissent un noyau ou signent |
| `pixodrome-kept-kernel` | dit quel noyau est gardé, et pourquoi | le moteur |
| `pixodrome-unfinished-driver` | dit pour quel noyau `akmods` seul a laissé le module inachevé, et ce qui prouve qu'il manquait de place | le moteur, `pixodrome-driver-kernel`, `pixodrome-driver-module`, `pixodrome-kept-kernel` |
| `pixodrome-fedora-kernel` | trouve un noyau Fedora qui n'est pas installé, au besoin dans l'archive, et dit si `/boot` a la place pour lui | `pixodrome-driver-kernel`, `pixodrome-module-build` |
| `pixodrome-build-place` | dit où compiler le module, et la place qu'il faut | `pixodrome-driver-kernel`, `pixodrome-driver-module`, `pixodrome-module-build` |
| `pixodrome-local-key` | laisse à tous une copie du certificat de la clé locale, jamais de sa partie secrète | l'assistant root, le catalogue |
| `pixodrome-local-key-removal` | demande la suppression de la clé locale, une fois que rien n'a plus besoin d'elle | le catalogue |
| `pixodrome-downloaded-file` | cherche dans le dossier Téléchargements le fichier que seul l'utilisateur peut télécharger, sans jamais le lancer | le parcours, juste avant « Appliquer » |
| `pixodrome-appimage` | dit où commencent les fichiers que contient une AppImage, sans la lancer, et si elle est entière | `pixodrome-epic-games`, `pixodrome-davinci-resolve` |
| `pixodrome-davinci-resolve` | reconnaît le fichier de DaVinci Resolve sans le lancer, en sort la licence, le déplie dans le dossier personnel, avec son entrée de menu, le met à jour une fois les projets copiés, et le retire sans toucher aux projets ; jamais en root | le catalogue |
| `pixodrome-davinci-resolve-launcher` | ouvre DaVinci Resolve sur la carte graphique la plus puissante, pour l'affichage et pour le calcul ; copié à côté de lui, il marche sans Pixodrome ; jamais en root | l'entrée de menu de DaVinci Resolve |
| `pixodrome-epic-games` | reconnaît le lanceur d'Epic Games sans le lancer, le range dans le dossier personnel, avec son entrée de menu, et le retire ; jamais en root | le catalogue |
| `pixodrome-flatpak-from` | dit si un Flatpak est installé pour tous les utilisateurs, et vient de ce dépôt | les vérifications et les commandes d'OBS Studio et de ses greffons |
| `pixodrome-user-data` | dit où sont les données de l'utilisateur pour un logiciel, et leur taille | le moteur, avant une désinstallation |

## Ce que cette carte ne montre pas

- **Non simulé** : les refus de l'utilisateur, un redémarrage attendu, une mise à jour disponible, un pilote ou un noyau signé par une autre clé (sauf une clé que Secure Boot refuse), un noyau d'un autre programme, une carte changée, un menu de démarrage qui ne suit pas le noyau par défaut, l'entrée EAC ou le noyau Fedora par défaut déjà en place, la validation de shim coupée, la caméra virtuelle d'OBS Studio déjà là, les autres restes, une panne du réseau.
- **Sans effet ici** : la version de Fedora, le bureau et la marque de l'ordinateur. Une carte AMD ou Intel à côté d'une NVIDIA n'ajoute que ses codecs : simulée seulement sans pilote ni noyau CachyOS déjà là.
- **Illisible** : une réponse sans valeur est simulée, une à la fois. Les tableaux ne montrent que le firmware illisible. Le reste compte dans l'empreinte et les mesures, sans être dessiné.
- **Rien n'est vérifié sur une vraie carte NVIDIA** : [`reste-a-verifier.md`](../documentations/reste-a-verifier.md).
