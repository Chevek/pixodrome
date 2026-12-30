# Cartes graphiques, noyaux et Secure Boot : ce qu'il faut garder, ce qu'il faut remettre en question

**Question :** fin 2026, les décisions de Pixodrome sur NVIDIA, AMD, Intel, les noyaux et Secure Boot servent-elles bien le jeu et la création sur Fedora, ou coûtent-elles plus qu'elles n'apportent ?

**Réponse au 28/12/2026 :** la base est bonne, et rien trouvé ailleurs ne la remplace sur une Fedora ordinaire. Mais une grande part de la complexité vient d'un seul ajout, le noyau CachyOS, dont aucun gain en jeu ou en création n'est démontré, et de la clé personnelle qui le signe. Un essai du 28/12/2026 montre qu'une clé plus simple pourrait suffire, avec ses propres inconvénients. Le plan le plus simple et le mieux adapté est celui que Pixodrome donne déjà quand Secure Boot est actif.

À lire avant de changer une règle sur ce sujet. **C'est l'état du 28/12/2026, avant la simplification** : « aujourd'hui » y désigne ce jour-là, et la clé personnelle, le Setup Mode et le choix d'office de CachyOS décrits ici n'existent plus. Ce que le code décide maintenant : [`docs/decisions-materiel.md`](../docs/decisions-materiel.md).

**Force des preuves.** *Constaté* : lu dans le code, un paquet ou un dépôt, ou calculé par le moteur. *Rapporté* : presse, forum ou ticket. *Déduit* : raisonnement, à essayer. Rien n'a été essayé sur une vraie carte NVIDIA ou Intel.

## Ce qui a été décidé, et le résultat

Le mainteneur a choisi le 28/12/2026 **les options 1 et 2 ensemble**, et un noyau de l'archive de Fedora quand le pilote ne se compile pas pour les récents. Spec : ticket [nº 135](https://github.com/Chevek/pixodrome/issues/135) ; raisons de la clé : [ADR 0011](../docs/adr/0011-une-seule-cle-locale-enrolee-en-mok.md).

| Mesure | Avant, 28/12/2026 | Simulé avant de coder | Obtenu, 29/12/2026 |
|---|---|---|---|
| Décisions possibles, ordinateur neuf, sans demande | 21 | 8 | **8** |
| Combinaisons d'avertissements, mêmes situations | 230 | 106 | **99** |

- Avec les situations qui n'existaient pas encore (clé locale reconnue, noyau gardé, CachyOS et « Performance » demandés ensemble) : 154 combinaisons, à ne pas comparer aux 230. Les nombres à jour sont dans la carte.
- **Fait** : options 1 et 2 ; noyau par défaut protégé pour tout pilote NVIDIA de Pixodrome ; noyau gardé ; un noyau CachyOS n'arrive qu'une fois sa clé confirmée ; retour aux jeux protégés avec toutes les cartes.
- **Pas choisi ce jour-là** : les options 3 à 6. La 3 peut revenir une fois les mises à jour annoncées ; la 4 reste le repli si la clé locale échoue sur une vraie carte NVIDIA.
- **Pas encore fait** : l'annonce des mises à jour de « Protected Games », et tout essai sur une vraie carte NVIDIA.

## D'où vient la complexité

Trois faits portent presque toutes les règles :

1. **Le pilote NVIDIA n'est pas dans le noyau.** Il faut un module pour chaque noyau, signé par une clé que ce noyau accepte.
2. **Easy Anti-Cheat v2 refuse les clés locales.** Il faut donc deux pilotes au lieu d'un, et deux séries de cartes font quatre pilotes.
3. **Le noyau CachyOS n'est pas signé.** Avec Secure Boot, Pixodrome le signe avec une clé personnelle. D'où le Setup Mode, une question sur l'usage, une exception pour Dell et des menus par marque.

| Mesure (constaté) | AMD ou Intel | NVIDIA |
|---|---|---|
| Listes de modifications possibles, par carte | 16 | 35 ou 36 |
| Combinaisons d'avertissements, par carte | 12 | 108 |
| Scripts de `system/` propres à la carte | 0 | 8, soit 69 % des lignes de tous les scripts |

- **105 défauts recensés du 24 au 28/12** dans l'historique (classement fait pour cette recherche). 36 viennent du croisement de deux réglages, 26 du comportement inattendu d'un outil extérieur. Les premiers se trouvent surtout en simulant, les seconds surtout en essayant pour de vrai.
- **Le catalogue a peu grandi, ses croisements beaucoup** : de 14 à 20 entrées sur ce sujet, mais de 6 à 28 avertissements.
- **Ce n'est pas de la maladresse.** NV Guardian, qui ne traite qu'un cas (NVIDIA récente, Fedora 45 KDE, noyau Fedora), fait 5 578 lignes. Les autres projets simplifient surtout en refusant des cas.

## Ce qui est confirmé

| Choix | Pourquoi il tient | Force |
|---|---|---|
| Pilote de NVIDIA plutôt que nouveau | Le pilote libre fait environ la moitié des performances en jeu récent, sans calcul ni encodage vidéo | Rapporté, sur quelques cartes |
| « Protected Games » d'office avec Secure Boot actif | Même version que « Performance », avec CUDA, NVENC et OptiX : il sert au jeu **et** à la création | Constaté dans les images |
| Module signé d'Universal Blue | Seule source trouvée pour Fedora ; un jour de retard au plus sur le noyau 7.3.11 | Constaté |
| Vérifier le module avant de changer de noyau par défaut | Le 10/11/2026, le noyau 7.3.3 a laissé des utilisateurs de Fedora sans pilote | Rapporté |
| Secours vers nouveau | Le paquet de Terra bloque nouveau sans installer de secours | Constaté |
| Clé MOK inconnue refusée | Un essai publié sur Bazzite : Fortnite refuse, puis démarre une fois la clé retirée | Rapporté |
| Mesa de Terra, ROCm sans rusticl, FFmpeg complet | Il ne manque à une carte AMD que les codecs et le calcul | Constaté |
| Noyau Fedora gardé, OGC jamais coché d'office | OGC sert au matériel, pas à la vitesse | Rapporté |

## Ce qui est à remettre en question

Chaque option a été simulée avec le vrai moteur sur 82 346 situations (49 966 pour l'option 5 et 75 512 pour la 6, où certaines n'existent plus), en changeant une copie du catalogue. « Décisions » : combien de résultats différents sont possibles sur un ordinateur neuf, sans demande. « Avertissements » : combien de combinaisons différentes, toutes situations comprises.

| Option | Décisions | Avertissements |
|---|---|---|
| Aujourd'hui | 21 | 230 |
| 1. CachyOS proposé, plus coché d'office | 10 | 228 |
| 2. Une seule clé, la clé MOK, signe le noyau CachyOS et le module NVIDIA : ni clé personnelle, ni Setup Mode | 15 | 108 |
| **1 et 2 ensemble** | **8** | **106** |
| 3. « Protected Games » en premier, même sans Secure Boot | 25 | 230 |
| 1, 2 et 3 ensemble | 12 | 106 |
| 4. CachyOS seulement sans Secure Boot, et la clé MOK pour « Performance » | 15 | 106 |
| 5. Pas de CachyOS du tout | 10 | 174 |
| 6. Pas de pilote signé pour la série 580 | 19 | 230 |

### 1. Ne plus cocher CachyOS d'office

- **Constat** : aucun essai trouvé ne compare en jeu les deux noyaux sur la même Fedora. Entre distributions, l'écart est le plus souvent de 0 à 2 images par seconde, et le classement s'inverse d'un ordinateur à l'autre. En rendu 3D : rien. L'avis affiché par Pixodrome le dit déjà : « No gain in frames per second is demonstrated ».
- **Ce que Phoronix mesure n'est pas ce que Pixodrome installe** : le noyau d'Arch, sans BORE et avec AutoFDO, et non celui du COPR.
- **Le noyau Fedora a déjà** 1000 Hz, la préemption réglable, `sched_ext` et ntsync.
- **Preuves contraires** : un magazine mesure 6 à 11 % d'images en plus avec un autre noyau de jeu, Liquorix (PCGH, 21/12/2023). Rien de tel trouvé pour celui de CachyOS.
- **L'ADR 0008** a retiré CachyOS du choix d'office avec Secure Boot pour deux raisons : l'étape risquée dans le firmware, et un gain non démontré. Sans Secure Boot, seule la seconde vaut.
- **Gagné** : deux fois moins de décisions sur un ordinateur neuf, autant qu'en supprimant CachyOS, sans rien retirer à qui le veut. **Perdu** : un réglage que certains attendent d'office, et le noyau LTS qui protège aujourd'hui la série 580 (voir « Ce qui presse ») : protéger d'abord le noyau par défaut.
- **Avis : à faire.** Peu de code. `sched-ext` pourrait alors s'ouvrir au noyau Fedora : c'est le seul réglage avec un gain mesuré sur les saccades, par un seul particulier, sur le noyau CachyOS.

### 2. Une seule clé MOK, à la place de la clé personnelle

- **Constat** : la clé personnelle demande le Setup Mode, l'étape la plus risquée pour l'utilisateur, jamais essayée sur un vrai firmware. Estimation : environ 1 100 lignes de code et 2 000 lignes d'essais, dont une partie resterait.
- **Constat nouveau** : essayé le 28/12/2026 en machine virtuelle, un noyau CachyOS signé par une clé MOK démarre avec Secure Boot actif, et ne refuse plus la signature du module NVIDIA. Rien n'a été affiché : la machine n'a pas de carte. Le code l'interdit à cause du ticket 101, qui ne concerne que les clés de « db ». Détails et témoins : [`noyaux.md`](noyaux.md#cachyos-avec-nvidia-et-secure-boot-actif).
- **Ce que cela donne** : avec Secure Boot actif, deux choix clairs. Le premier, d'office : noyau Fedora, jeux protégés. Le second, sur demande, après un écran MOK : « Performance » avec CachyOS, ou CachyOS seul sans NVIDIA. Le moteur actuel fait déjà ce choix avec sept entrées du catalogue changées et une retirée ; les commandes, elles, restent à écrire.
- **Gagné** : plus de question sur l'usage, d'exception Dell, ni de menus pour effacer des clés ; plus de la moitié des combinaisons d'avertissements disparaît ; CachyOS avec NVIDIA et Secure Boot devrait devenir possible.
- **Perdu** : CachyOS signé et jeux protégés sur le même ordinateur AMD ou Intel. Les ADR 0005 et 0008 ont écarté cette clé parce qu'Easy Anti-Cheat la refuse, même inutilisée. **C'est toujours vrai** : l'essai lève seulement l'obstacle NVIDIA. Choisir cette option, c'est accepter cette perte et changer ces ADR et l'ADR 0006.

**Le piège le plus grave : l'écran MOK non confirmé.** La clé personnelle entre dans le firmware tout de suite ; une clé MOK attend un écran au redémarrage. S'il est manqué, un noyau CachyOS par défaut est refusé, et l'ordinateur ne démarre plus seul. La simulation simple tombe dans ce piège 3 880 fois. Règle à écrire : CachyOS ne devient le noyau par défaut qu'une fois la clé confirmée, au passage suivant.

Autres points à régler :

- **Clé personnelle déjà là** : `akmods` signe alors avec elle, et `pixodrome-mok` la dit de confiance car elle est dans « db ». Pixodrome croirait tout fait, et CachyOS refuserait le module. Il faut une autre clé.
- **Retour aux jeux protégés** : `akmods-key-removal` exige un pilote NVIDIA signé. AMD et Intel n'auraient aucune sortie.
- **Signature des mises à jour** : le crochet et le moteur ne connaissent que la clé personnelle. Avant de signer, vérifier aussi que la clé est enrôlée : `akmods` peut l'avoir recréée.
- **Setup Mode** : la modification actuelle demande Secure Boot actif, alors que l'écran MOK marche aussi sans ([`secure-boot.md`](secure-boot.md)). Un noyau CachyOS non signé, par défaut dans cet état, ne démarre plus une fois les clés d'usine restaurées : compter le Setup Mode comme Secure Boot actif.
- **Clé d'usine restaurée** : elle efface aussi une ancienne clé personnelle, donc la signature du noyau qu'elle signait.
- **Reconnaître la clé sans root** : seul root lit la clé d'`akmods`. Sans copie lisible de son certificat, l'analyse ne voit qu'une clé inconnue.
- **Protection moindre** : avec Secure Boot, le noyau CachyOS se verrouille moins que celui de Fedora. C'est déjà vrai sur AMD et Intel ; l'option l'étend à NVIDIA.

**L'autre voie** : attendre le correctif du ticket 101, qu'un responsable du COPR a dit le 22/12/2026 pouvoir ajouter. La clé personnelle marcherait alors avec NVIDIA, sans clé MOK, mais toujours avec le Setup Mode.

**Avis : la meilleure piste pour simplifier, à essayer sur du vrai matériel avant de décider.** La clé MOK pour « Performance » seul n'attend pas cet essai : Pixodrome l'utilise déjà sur un Dell. Elle demande de changer l'ADR 0006, et le retour à « Protected Games » prend ensuite deux passages.

### 3. Un seul pilote conseillé pour NVIDIA

- **Constat** : les deux pilotes ont la même version, 620.85.02. « Performance » n'est pas plus rapide, malgré son nom ; il permet surtout le noyau CachyOS. Sans Secure Boot, Fortnite refuse tous les pilotes. Pixodrome passe à « Protected Games » quand l'utilisateur l'active avec lui, au prix d'un changement de pilote que cette option éviterait.
- **Gagné** : un seul conseil, prêt pour tous les jeux, sans compilation ni noyau sans module. **Perdu** : CachyOS avec ce pilote ; environ 800 Mo à télécharger ; un seul fournisseur ; un noyau que DNF ne met plus à jour. Le nombre de décisions augmente un peu, car « Performance » reste nécessaire sans UEFI ou avec une clé inconnue.
- **Avis : oui, mais pas avant l'annonce des mises à jour** (voir plus bas). Sans elle, on élargirait le défaut le plus certain du projet. En attendant, renommer ou expliquer « Performance ».

### 4. CachyOS seulement sans Secure Boot

Même simplification que l'option 2, mais CachyOS disparaît pour qui garde Secure Boot. **Avis : seulement si l'option 2 échoue sur du vrai matériel.**

### 5. Pas de CachyOS du tout

**Avis : non.** L'option 1 donne le même nombre de décisions sur un ordinateur neuf, sans rien retirer.

### 6. La série 580

- **Pour** : corrigée par NVIDIA jusqu'à fin juin 2028 ; 12,6 % des cartes NVIDIA sous Linux dans l'enquête Steam de novembre 2026. Aucun autre outil trouvé n'offre les jeux protégés à ces cartes sur une Fedora ordinaire.
- **Contre** : environ 3 % des joueurs Linux ; sous le minimum conseillé pour DirectX 12 (595) ; plus visée par CUDA 13. Nobara, Aurora et Bluefin l'ont abandonnée ; Bazzite la garde, sur un noyau à maintenance longue. Elle est la moins essayée ici.
- **Avis : la garder, et dire ses limites à l'utilisateur.** Retirer son pilote signé simplifierait peu.

### Ce qui mérite d'attendre

- **Le noyau OGC** (étape 6 de la feuille de route) ajoutera des croisements : une clé MOK sans carte NVIDIA, le même nom de paquet que le noyau Fedora. À spécifier après avoir tranché 1 et 2.
- **Décrire la décision par un tableau complet** plutôt que par des règles deux à deux, comme Bazzite : la carte produite par `tools/decision-map.py` en tient lieu, et montre une case oubliée avant un utilisateur.

## Ce qui presse

| Quand | Quoi | Force |
|---|---|---|
| **Mi-janvier 2027** | Fedora devrait recevoir le noyau 7.4. Le pilote 580.196.11 ne s'y compile pas (essai du projet, avec le noyau CachyOS). Ni Terra ni RPM Fusion n'ont de correctif ; CachyOS en a un [depuis le 21/12](https://github.com/CachyOS/CachyOS-PKGBUILDS/pull/2311). Une carte qui a « Performance » sur le noyau Fedora tomberait sur nouveau. Le choix d'office l'évite : CachyOS LTS, ou un noyau verrouillé avec le pilote signé. Secours vérifié le 28/12/2026 : [un noyau de l'archive de Fedora](nvidia.md#aucun-noyau-récent-ne-convient--le-noyau-gardé) | Date déduite ; le reste constaté |
| Avant la première version publique | Pixodrome ne signale une mise à jour de « Protected Games » que si on l'ouvre, alors que son noyau est verrouillé. L'[ADR 0010](../docs/adr/0010-mises-a-jour-hors-depots-par-pixodrome.md) le prévoit, le code ne le fait pas | Constaté |
| À tout moment | Le [ticket 101](https://github.com/CachyOS/copr-linux-cachyos/issues/101) de CachyOS peut se fermer : la clé personnelle marcherait alors aussi avec NVIDIA. L'option 2 n'en a pas besoin | Constaté |
| Avant Fedora 46 | DNF refusera de changer un paquet de fournisseur ([accepté](https://fedoraproject.org/wiki/Changes/DisableVendorChangeByDefault)). Mesa de Terra à la place de celui de Fedora semble touché, et peut-être d'autres paquets de Terra, de RPM Fusion et des COPR. À essayer dès maintenant avec `--setopt=allow_vendor_change=0` | Effet déduit |

## Défauts trouvés en chemin

Tous plus anciens que ce document. « Probable » est un jugement. **Corrigés depuis par la spec nº 135** : les lignes marquées « Corrigé ». Les autres attendent l'accord du mainteneur.

| Défaut | Probable ? | Ce que l'utilisateur y perd | Coût |
|---|---|---|---|
| **Corrigé.** Avec « Performance » et le noyau par défaut laissé à Fedora, rien n'empêche un noyau sans module de démarrer | Oui, dès le noyau 7.4, pour une série 580 sans CachyOS | l'accélération, jusqu'à la réparation | faible : la règle existe pour le pilote signé |
| Le calcul (`cuda`) est dit « écarté » avec « Protected Games », alors que ce pilote le contient | Oui | un créateur peut quitter le bon pilote | très faible |
| Carte NVIDIA plus récente que les listes : rien n'est proposé, et aucun avertissement | Oui, à chaque sortie de cartes | il doit lire les lignes « undetermined » pour le comprendre | faible |
| `intel-codecs` n'apporte ni H.264 ni H.265 : le paquet de Fedora est construit sans eux, et déjà installé | Oui | une promesse trop large | à trancher : RPM Fusion *nonfree*, ou retrait |
| **Corrigé.** CachyOS demandé avec NVIDIA et Secure Boot actif : écarté sans avertissement ; la raison est écrite plus bas dans le plan | Moyen | il peut ne pas la voir | très faible |
| Pixodrome désinstallé, ou carte NVIDIA remplacée par une AMD : le noyau reste verrouillé | Moyen | les correctifs de sécurité du noyau | moyen |
| Clé MOK inconnue sans carte NVIDIA : l'entrée EAC est écartée, et le plan ne dit pas comment en sortir ; le contrôle EAC le dit | Moyen | les jeux protégés | faible |
| « Protected Games » n'installe pas `libva-nvidia-driver` | Moyen | la vidéo de Firefox passe par le processeur | très faible |
| Le contrôle EAC se contente d'un registre du TPM non nul. Un firmware mal réglé peut le remplir sans rien vérifier ([cas décrit chez CachyOS](https://github.com/CachyOS/CachyOS-Settings/issues/293), réglé dans le firmware) | Inconnu sur Fedora ; déduit | un « prêt » faux | moyen : la preuve demande root |
| Noyau CachyOS signé par une clé MOK de l'utilisateur : dit « non signé », et retour au noyau Fedora retenu d'office | Rare | un choix défait, qu'il peut refuser | faible |
| **Corrigé.** « Protected Games » en place, Secure Boot inactif, clé d'`akmods` jamais retirée : un noyau CachyOS est retenu, sans module pour lui | Rare | une étape en échec | faible |

Écarts avec la documentation : `nvidia.md` dit que `update` met à jour le pilote signé, alors que le catalogue appelle `install` ; le `README.md` promet CUDA sans dire que son nom change selon le pilote.

## Ce que le jeu et la création demandent vraiment

| Profil | Le plus simple qui marche | Ce que Pixodrome donne |
|---|---|---|
| Joueur, AMD | Fedora, Steam, codecs de Terra | les codecs et l'entrée EAC ; Steam est à cocher ; CachyOS en plus sans Secure Boot |
| Joueur de Fortnite, NVIDIA | Secure Boot actif, « Protected Games », entrée EAC | exactement cela si Secure Boot est actif ; sinon, il explique qu'il faut l'activer, et change alors le pilote |
| Monteur, DaVinci Resolve, NVIDIA | l'un ou l'autre pilote | le pilote ; rien ne dit que la version gratuite ne lit ni H.264 ni H.265 sous Linux |
| Créateur 3D, Blender | celui de blender.org : le paquet de Fedora n'a ni OptiX (NVIDIA) ni oneAPI (Intel) | le pilote, sans ce conseil |
| Portable Intel et NVIDIA | Fedora permet déjà de choisir la carte pour chaque application (déduit) | le pilote ; aucun essai sur ce matériel |
| GTX 900 ou 10 | série 580, noyau Fedora | la même avec Secure Boot ; sinon CachyOS LTS : plus ancien, mais le pilote s'y compile, ce qui ne sera pas le cas du noyau 7.4 |

- **Fortnite est le seul jeu trouvé qui exige Easy Anti-Cheat v2 sous Linux.** Pour ses joueurs, c'est tout ou rien ; pour les autres, l'entrée EAC ne change rien.
- **Valorant, Battlefield 6 ou Call of Duty restent bloqués** : ni le noyau ni Secure Boot n'y peuvent rien.
- **Avec NVIDIA, Windows reste 15 à 20 % plus rapide** (ComputerBase, 01/12/2026, une RTX 5070 Ti). Avec AMD, l'écart est presque nul, sauf en ray tracing (5 à 7 %). Aucun réglage de Pixodrome n'y change quelque chose.

## Ce qui se fait ailleurs

| Projet | Sa façon de simplifier |
|---|---|
| Bazzite | image complète : noyau, module et clé essayés ensemble ; il faut réinstaller |
| Ultramarine | aucun pilote NVIDIA si Secure Boot est actif sans clé |
| Pop!_OS | demande de couper Secure Boot |
| Ubuntu | signe elle-même les modules : aucune clé à enrôler. Rien de tel n'est prévu chez Fedora |
| Nobara | noyau à part pour l'anti-triche, sans la série 580 |
| CachyOS | paquets de noyau et de module liés : la mise à jour attend s'il en manque un |
| NV Guardian | un seul cas pris en charge |

**Ce que Pixodrome apporte seul**, parmi les projets lus : les jeux protégés pour la série 580 sur une Fedora ordinaire, une entrée à part avec le noyau Fedora d'origine, et une raison pour chaque refus.

**À dire honnêtement** : pour un ordinateur neuf avec NVIDIA, surtout pour Fortnite, Bazzite est aujourd'hui plus sûr. Pixodrome convient mieux à une Fedora déjà installée, à AMD ou Intel, et à la création avec des paquets RPM.

## Ordre conseillé

Les points 1, 2 et 5 sont repris par la spec [nº 135](https://github.com/Chevek/pixodrome/issues/135), qui choisit la clé MOK sans attendre l'essai du point 4. Si cet essai échoue, l'option 4 est le repli.

1. **Avant la mi-janvier** : protéger le noyau par défaut pour tout pilote NVIDIA. À faire avant l'étape 2, qui envoie la série 580 sur le noyau Fedora.
2. Ne plus cocher CachyOS d'office ; dire que « Protected Games » contient CUDA ; prévenir pour une carte inconnue.
3. Annoncer les mises à jour de « Protected Games ».
4. **La journée d'essais sur une vraie carte NVIDIA**, avec la clé MOK au programme. Aucun des 105 défauts n'a été trouvé sur une telle carte ; ceux qu'elle montrera sont inconnus.
5. Choisir entre la clé MOK et la clé personnelle, selon cet essai et le ticket 101. Puis seulement spécifier OGC.
6. Conseiller « Protected Games » à tous.

Recommandé aussi le 28/12/2026, pas décidé : réduire les scripts de `system/` qui relisent eux-mêmes l'état de Secure Boot et des clés, maintenant que la décision est à un seul endroit.

## Non établi

- Tout comportement sur une vraie carte NVIDIA ou Intel, et sur un portable à deux cartes.
- La part des utilisateurs dans chaque situation : aucune mesure n'existe.
- Une comparaison en jeu des deux noyaux sur la même Fedora. Elle se fait sur un seul ordinateur AMD, et trancherait l'option 1.
- L'effet d'une clé personnelle dans « db » sur Easy Anti-Cheat, avec Fedora.

## Sources

Relevées le 28/12/2026. Phoronix et Epic refusent la lecture automatique : leurs chiffres viennent de la presse ou d'extraits de recherche.

- Pilotes : [calendrier de NVIDIA](https://docs.nvidia.com/datacenter/tesla/drivers/supported-drivers-and-cuda-toolkit-versions.html), [Terra](https://docs.terrapkg.com/usage/installing), [modules d'Universal Blue](https://github.com/ublue-os/akmods), [NVK](https://docs.mesa3d.org/drivers/nvk.html), [VKD3D-Proton](https://github.com/HansKristian-Work/vkd3d-proton)
- Mesures : [Windows et Linux, ComputerBase](https://www.computerbase.de/artikel/grafikkarten/linux-windows-11-gaming-benchmarks-2026-q4.100283/seite-2), [variantes de CachyOS, Phoronix](https://www.phoronix.com/review/cachyos-linux-flavors), [Fedora 45 et CachyOS, Phoronix](https://www.phoronix.com/review/cachyos-ubuntu2610-fedora45), [ordonnanceurs, forum GamingOnLinux](https://www.gamingonlinux.com/forum/topic/6679/), [enquête Steam](https://store.steampowered.com/hwsurvey/?platform=linux)
- Anti-triche : [jeux concernés](https://www.gamingonlinux.com/anticheat/vendor/eac-v2/), [clé MOK refusée](https://github.com/ublue-os/bazzite/issues/6595), [firmwares qui ne vérifient rien](https://github.com/CachyOS/CachyOS-Settings/issues/293)
- Création : [codecs de DaVinci Resolve 21](https://documents.blackmagicdesign.com/SupportNotes/DaVinci_Resolve_21_Supported_Codec_List.pdf), [Blender dans Fedora](https://src.fedoraproject.org/rpms/blender/raw/f45/f/blender.spec), [codecs Intel dans Fedora](https://src.fedoraproject.org/rpms/intel-media-driver-free/raw/f45/f/intel-media-driver-free.spec)
- Ailleurs : [Bazzite](https://github.com/ublue-os/bazzite), [Ultramarine](https://github.com/Ultramarine-Linux/taidan), [`chwd` de CachyOS](https://github.com/CachyOS/chwd), [Nobara](https://github.com/Nobara-Project/rpm-sources)
