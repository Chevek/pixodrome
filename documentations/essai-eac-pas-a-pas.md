# Essayer un jeu protégé par Easy Anti-Cheat : pas à pas

**Le but :** savoir si un jeu comme Fortnite démarre sur un PC 100 % AMD, avec Fedora 45 GNOME fraîchement installé et Pixodrome.

**L'idée :** le jeu exige un démarrage plus strict que d'habitude. Pixodrome ajoute donc un deuxième choix au menu de démarrage, « Fedora (Easy Anti-Cheat) ». On démarre dessus pour jouer, et sur le choix habituel le reste du temps. Le choix habituel ne change jamais.

**Le chemin :**

1. Préparer le PC
2. Régler le BIOS
3. Installer Fedora
4. Installer Pixodrome
5. Ajouter le choix pour les jeux
6. Démarrer dessus et vérifier
7. Jouer

À chaque étape : ce qu'il faut faire, puis ce qu'on doit voir. **Si on voit autre chose, s'arrêter et le noter.** Ne pas passer à la suite.

## Les mots à connaître

| Mot | Ce que c'est |
|---|---|
| **BIOS** | Les réglages du PC, avant Windows ou Fedora. On y entre en appuyant sur une touche à l'allumage, souvent `Suppr`, `F2` ou `F12`. |
| **Secure Boot** | Une protection du BIOS : le PC ne démarre que des systèmes signés. Le jeu l'exige. |
| **Clés d'usine** | Les clés que Secure Boot utilise pour reconnaître ces signatures, telles que le fabricant les a mises. |
| **TPM** (ou **fTPM**) | Une puce de sécurité. Le jeu l'exige aussi. |
| **IOMMU** | Une protection de la mémoire. Le jeu l'exige aussi. |
| **BitLocker** | Le chiffrement du disque de Windows. |
| **LUKS** | Le chiffrement du disque de Fedora. |

## 1. Préparer le PC

1. Copier ses données sur un autre disque. Ouvrir quelques fichiers de la copie pour vérifier.
2. Préparer une clé USB d'installation de Fedora 45.

**S'il n'y a pas de Windows à garder, passer à l'étape 2.**

S'il y a un Windows à garder, même sur un autre disque :

1. **Récupérer la clé de secours BitLocker** sur [aka.ms/myrecoverykey](https://aka.ms/myrecoverykey), et la noter sur papier. BitLocker peut être actif sans qu'on l'ait demandé. Sans cette clé, les données de Windows peuvent être perdues : Microsoft ne peut pas la redonner.
2. **Mettre BitLocker en pause.** Dans Windows, clic droit sur le menu Démarrer, ouvrir le terminal **administrateur**, puis taper :

   ```text
   manage-bde -protectors -disable C: -rc 0
   ```

3. Si Fedora va sur le même disque que Windows, réduire la partition de Windows **depuis Windows**. L'installateur de Fedora ne sait pas le faire avec BitLocker.

## 2. Régler le BIOS

Les noms changent d'une carte mère à l'autre : garder la notice sous la main.

1. Entrer dans le BIOS et **photographier les réglages** avant de changer quoi que ce soit.
2. Dans la partie Secure Boot, **remettre les clés d'usine** (« Restore Factory Keys », « Install Default Keys »…).
3. **Activer** Secure Boot.
4. Activer le TPM (« fTPM »). **Ne jamais choisir « Clear TPM »** : cela efface ses clés.
5. Mettre IOMMU sur « Enabled », même s'il est sur « Auto ».
6. Désactiver CSM, s'il existe.
7. Enregistrer et quitter.

**L'écran reste noir ?** Brancher l'écran sur la carte mère au lieu de la carte graphique, si le processeur a un circuit graphique. Retourner dans le BIOS et désactiver Secure Boot. En dernier recours, la notice explique comment remettre le BIOS à zéro (« Clear CMOS »).

## 3. Installer Fedora

1. Démarrer sur la clé USB et installer Fedora 45.

   L'installateur propose de chiffrer le disque (LUKS). **Pour cet essai, le plus simple est de ne pas chiffrer**, s'il n'y a rien de sensible : le choix pour les jeux n'a pas encore été essayé sur un disque chiffré. Si on chiffre, bien garder la phrase de passe : la perdre, c'est perdre les données.
2. Ouvrir Logiciels, installer toutes les mises à jour, puis redémarrer.
3. Ouvrir un terminal et taper :

   ```bash
   mokutil --sb-state
   ```

**On doit voir :** `SecureBoot enabled`. Sinon, retourner à l'étape 2.

## 4. Installer Pixodrome

1. Copier cette ligne dans le terminal :

   ```bash
   sudo dnf install https://github.com/Chevek/pixodrome/releases/download/v0.1.0-test.1/pixodrome-0.1.0-0.20261227162810.x86_64.rpm
   ```

2. Lancer un premier contrôle. Cette commande ne change rien ; elle affiche le résultat et le garde dans un fichier :

   ```bash
   pixodrome-cli eac | tee ~/controle-1.txt
   ```

**On doit voir :** une liste de conditions, dont plusieurs « not met » (non remplies). C'est normal : le choix pour les jeux n'existe pas encore.

## 5. Ajouter le choix pour les jeux

Pixodrome propose d'habitude beaucoup de changements. Pour cet essai, on n'en veut qu'un.

1. Copier ces deux lignes. La première dresse la liste de tout ce qu'on refuse, la seconde lance Pixodrome :

   ```bash
   R=$(pixodrome-cli plan --json | python3 -c 'import json,sys; print(*("--refuse "+m["id"] for m in json.load(sys.stdin)["retained"] if m["mode"]!="essential" and m["id"]!="eac-boot-entry"))')
   pixodrome-cli apply --add eac-boot-entry $R
   ```

2. À la question « Keep Secure Boot on, or turn it off? », appuyer sur **Entrée**.
3. Lire la liste « Would be applied ». Elle ne doit contenir que **deux** choses : `terra` (un dépôt de logiciels dont Pixodrome a toujours besoin) et `eac-boot-entry` (le choix pour les jeux). **S'il y a autre chose, appuyer sur Entrée pour tout annuler.**
4. À la question « Apply … to this machine? », taper `y`, puis Entrée, puis son mot de passe.
5. Quand Pixodrome propose de redémarrer, accepter. Laisser le menu démarrer Fedora **comme d'habitude**.

**On doit voir :** Fedora marche exactement comme avant.

## 6. Démarrer sur le choix pour les jeux

1. Redémarrer. Dans le menu, choisir « **Fedora (Easy Anti-Cheat)** », tout en bas. Si le menu n'apparaît pas, appuyer sur `Échap` pendant l'allumage.
2. Dans un terminal :

   ```bash
   pixodrome-cli eac | tee ~/controle-2.txt
   ```

**On doit voir**, à la dernière ligne : `Result: the known conditions are met.` Tout est prêt.

**Il reste un « not met » ?** Pixodrome écrit juste en dessous comme le corriger. Le faire, puis recommencer cette étape.

3. Vérifier que l'écran, le son, Internet, le Bluetooth et la mise en veille marchent. L'hibernation ne marche pas ici : c'est normal.

**Fedora ne démarre pas ?** Redémarrer et prendre le choix habituel.

## 7. Jouer

1. Installer le lanceur d'Epic Games pour Linux (un fichier AppImage, sur leur site), sans jamais utiliser `sudo`.
2. Accepter quand il propose d'installer le service Easy Anti-Cheat.
3. Installer le jeu et jouer **une partie entière**. Arriver au salon ne suffit pas : la protection peut bloquer plus tard.

**Noter :** la date, si la partie est allée au bout, et sinon le message d'erreur exact (une photo suffit).

**C'est l'essai le plus important.** On peut s'arrêter ici.

## 8. Pour aller plus loin

**Seulement si le jeu a marché à l'étape 7.** Ces essais disent ce que Pixodrome peut simplifier. Chacun se fait en une partie entière.

**Le jeu marche-t-il avec le démarrage habituel ?** Redémarrer sur le choix habituel et lancer le jeu. Il devrait refuser : noter le message exact.

**Un réglage est-il vraiment utile ?** Essayé le 27/12/2026 sur un PC AMD : `intel_iommu=on` est exigé, `module.sig_enforce=1` est inutile. Pour essayer un autre réglage :

1. Redémarrer. Dans le menu, aller sur « Fedora (Easy Anti-Cheat) » avec les flèches, **sans appuyer sur Entrée**.
2. Appuyer sur `e`. Un texte s'affiche.
3. Trouver la ligne qui commence par `linux`. Y effacer seulement le réglage essayé.
4. Appuyer sur `Ctrl` + `X` pour démarrer, puis lancer le jeu.

Ce changement disparaît au démarrage suivant : aucun risque de l'oublier.

**Le choix suit-il les mises à jour ?** Quand Fedora installe un nouveau noyau, redémarrer sur « Fedora (Easy Anti-Cheat) », refaire le contrôle de l'étape 6, puis jouer.

## 9. Quand c'est fini

- **Windows :** le démarrer depuis le menu de démarrage du BIOS, pas depuis celui de Fedora, qui pourrait faire demander la clé de secours. Puis remettre BitLocker en marche, dans le terminal administrateur :

  ```text
  manage-bde -protectors -enable C:
  ```

- **Retirer le choix pour les jeux**, si on n'en veut plus. Démarrer d'abord sur le choix habituel :

  ```bash
  sudo rm /etc/kernel/install.d/97-pixodrome-eac.install /boot/loader/entries/Fedora-pixodrome-eac.conf /var/lib/pixodrome/eac-boot-entry
  ```

- **Ne pas publier** les fichiers `controle-1.txt` et `controle-2.txt` : ils décrivent le PC.

---

Écrit le 27/12/2026. Déjà vérifié : l'installation du RPM en conteneur, et le choix pour les jeux en machine virtuelle, sur Fedora 44 et 45. Le même jour, les étapes 1 à 7 ont réussi sur un vrai PC AMD, Fedora 45 KDE Plasma : trois parties entières de Fortnite. **Pas encore essayé :** un disque chiffré, et le jeu après une mise à jour du noyau. Les raisons et les sources sont dans `recherche-eac-v2.md`.
