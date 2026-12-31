# Essais en machine virtuelle

Quel essai faire après un changement, et ses étapes : l'application complète, du mot de passe au redémarrage, sur de vraies sessions. À lire dans cet ordre : [`tests/vm/README.md`](../tests/vm/README.md) pour lancer et piloter une machine, puis « Règles communes » ici, puis **un seul** essai.

Ailleurs : [les résultats déjà obtenus](resultats-machine-virtuelle.md), [ce qui reste à vérifier](reste-a-verifier.md), et les essais plus rapides, sans session ni démarrage réel, dans [`tests/containers/README.md`](../tests/containers/README.md).

## Choisir l'essai

| Ce qui change | Essai |
|---|---|
| Parcours général : question, mot de passe, bilan, redémarrage | C (le plus court), ou V avec Secure Boot |
| Setup Mode : préparation, puis clés d'usine | AA, K (jeux protégés), N (NVIDIA) |
| Extensions GNOME | C |
| Échec, `Ctrl+C`, journal, relance | D |
| Code et écran MOK | E |
| Remplacement d'un paquet : LACT | F |
| Changer l'état de Secure Boot | G (désactiver), H (activer) |
| Précautions NVIDIA avant d'activer Secure Boot, « Protected Games » | I |
| Noyau refusé par Secure Boot, noyau par défaut | J, H |
| Entrée EAC et `pixodrome-cli eac` | K ; Fedora 44 : M |
| Options de démarrage contraires, `grubby`, TuneD | L, O |
| Clé MOK inconnue, clé d'`akmods` | N |
| Redémarrage demandé au bureau, ou vers le firmware | P |
| Console, SSH, autre bureau, session fermée de force | AE |
| Logiciels : OBS Studio, caméra virtuelle, lanceur d'Epic Games, désinstallation | AF |
| DaVinci Resolve : fichier, licence, menu, mise à jour, désinstallation, SELinux | AG |
| Mise à jour déjà programmée par Discover | Q, S |
| Mise à jour préalable, `--resume`, rappel dans le terminal | R |
| Module NVIDIA compilé avant le redémarrage, réparation du module | T |
| Noyau retenu, Flatpak, connexion limitée, batterie | U |
| Clé locale et noyau CachyOS, en deux passages | V |
| Mise à jour du noyau CachyOS par DNF seul, `/boot` plein | W |
| CachyOS et « Performance » avec Secure Boot, module chargé, noyau de l'archive | X |
| Retour aux jeux protégés depuis la clé locale | Y |
| Noyau gardé, puis retour au plus récent | AB |
| **Nouvelle version de Fedora**, ou ce que fait Pixodrome avant et après une montée de version | AC (GNOME Software), AD (Discover) |
| Clé locale venue d'ailleurs, recréée ou seulement dans « db », ancienne clé personnelle, Secure Boot activé après coup | Z |

## Règles communes

- **Avant l'essai**, mettre à jour la Fedora neuve : `tests/vm/machine.sh update 45 gnome`. Les essais A à O datent d'avant la mise à jour préalable : s'il en reste une à installer, `pixodrome-cli apply` demande « Install the system updates first? » et n'applique rien avant elle. Répondre `y`, aller jusqu'au redémarrage, puis reprendre l'étape.
- **Une machine neuve par essai** (`reset`), sauf « la même machine ». Une à la fois suffit ; deux ensemble vont aussi si la mémoire le permet.
- **« Keep Secure Boot on, or turn it off? »** : Entrée garde l'état, sauf si l'étape dit `c`.
- **« Your choices are saved for 30 days »** s'affiche avant un redémarrage s'il reste quelque chose à faire ou à confirmer. Les essais A à O ne citent ni cette phrase, ni le rappel qui suit dans un nouveau terminal : les ignorer.
- **« Appliquer »** veut dire : `pixodrome-cli apply`, Entrée aux questions, `y` au plan, le mot de passe, et un bilan sans échec.
- **La fausse carte** (`machine.sh card`) disparaît à chaque redémarrage : la relancer.
- Les réglages du firmware virtuel, l'écran MOK et la copie de PK sont décrits dans `tests/vm/README.md`.
- **Après l'essai**, ajouter une ligne aux [résultats](resultats-machine-virtuelle.md), avec la date et le commit. Une étape changée et pas encore refaite s'ajoute à [`reste-a-verifier.md`](reste-a-verifier.md).

Dans chaque essai, les lignes à puce sont ce qu'on doit voir.

## A et B. Clé personnelle

Retirés le 29/12/2026 : Pixodrome n'enrôle plus cette clé, et ne signe plus avec elle ([ticket nº 152](https://github.com/Chevek/pixodrome/issues/152)). Pour ce que devient une clé déjà là, voir Z.

## C. Fedora sans Secure Boot

Machine : `44-gnome-off`.

1. `pixodrome-cli apply --add kernel-cachyos-lto` :
   - le plan dit que ce firmware n'a pas Secure Boot, et la question « garder ou changer » n'est pas posée ;
   - bilan sans échec. Redémarrer.
2. Après le redémarrage :
   - noyau `cachyos`, extensions actives, plus rien à faire.
3. Relire le plan et le bilan sur fond clair, puis sur fond sombre.

## D. Échec, arrêt et reprise

Machine : `44-kde-off`.

1. Provoquer un échec : `echo "127.0.0.1 github.com" | sudo tee -a /etc/hosts`.
2. `pixodrome-cli apply`. Pendant une installation de paquets, `Ctrl+C` :
   - la modification en cours se finit, la suivante ne démarre pas, le bilan le dit.
3. Relancer :
   - ce qui est fait n'est pas refait ;
   - `selawik-fonts` échoue, le bilan montre les derniers messages, et le reste continue ;
   - le dernier fichier de `/var/log/pixodrome/` l'a aussi (`sudo less`).
4. Réparer : `sudo sed -i '/github.com/d' /etc/hosts`, puis `pixodrome-cli apply`. Refuser le redémarrage.
5. `pixodrome-cli plan`, puis `pixodrome-cli apply` :
   - les deux rappellent le redémarrage attendu, et `apply` le propose de nouveau. Redémarrer.
   - Plus rien à faire, plus aucun rappel.

## E. Le code à l'écran MOK

Machine : `45-kde-secure-boot`, avec `card … nvidia`. Le pilote est refusé, car il ne peut rien piloter ici.

1. `pixodrome-cli apply --add secure-boot-mok --refuse nvidia-driver` :
   - le code s'affiche au moment de la demande et à la fin. Le noter.
   - Le bilan dit que la clé attend le redémarrage, pas qu'elle est appliquée. Redémarrer.
2. À l'écran MOK, enrôler la clé avec ce code :
   - le code est accepté ;
   - ensuite, `mokutil --list-enrolled | grep Subject` montre la nouvelle clé.

## F. Remplacement de l'ancien LACT

Machine : `45-gnome-off`, avec `card … amd`.

1. Dans la machine :

   ```bash
   sudo dnf install -y https://github.com/ilya-zlobintsev/LACT/releases/download/v0.6.0/lact-libadwaita-0.6.0-0.x86_64.fedora-41.rpm
   sudo systemctl enable lactd
   pixodrome-cli apply
   ```

   - Le plan annonce le remplacement de `lact-libadwaita` par `lact`.
2. Après l'application, puis de nouveau après le redémarrage :
   - `rpm -q lact lact-libadwaita` : seul `lact` reste. `systemctl is-active lactd` : `active`.

## G. Secure Boot : de « actif » à « inactif »

Machine : `45-gnome-secure-boot` ou `44-kde-secure-boot`. Une machine `off` ne convient pas : son firmware n'a pas Secure Boot.

1. `pixodrome-cli apply`, répondre `c` :
   - le plan commence par « Secure Boot is on » et dit ce que changerait l'autre état, sans conseiller ;
   - il n'est pas appliqué, et aucun mot de passe n'est demandé. Le texte parle de BitLocker, puis donne les étapes numérées. Répondre `y`.
2. Décocher « Attempt Secure Boot », puis démarrer :
   - `mokutil --sb-state` : « SecureBoot disabled » ;
   - `pixodrome-cli plan` commence par « Secure Boot is off » et ne retient pas le noyau CachyOS : il est possible sur demande, sans étape dans le firmware.

## H. Secure Boot : de « inactif » à « actif », avec le noyau CachyOS

La même machine, après G.

1. `pixodrome-cli apply --add kernel-cachyos-lto` :
   - le plan **et** le bilan disent que rien ne signe le noyau CachyOS, et quoi faire. Redémarrer.
2. `uname -r` contient `cachyos`. `pixodrome-cli apply`, répondre `c` :
   - il avertit que ce noyau ne démarrerait pas, et propose de remettre d'abord le noyau Fedora par défaut. Répondre `n`.
   - Rien n'est changé, le firmware n'est pas proposé, et le texte dit pourquoi.
3. Recommencer, `c` puis `y` :
   - bilan sans échec, puis les étapes et « Restart now into the firmware settings? » ;
   - avant de répondre, dans un autre terminal, `sudo grubby --default-kernel` donne un noyau de Fedora.
4. Répondre `y`, cocher « Attempt Secure Boot » :
   - Fedora démarre, « SecureBoot enabled », `uname -r` sans `cachyos` ;
   - le plan cite le noyau CachyOS, qui ne peut pas démarrer.
5. `sudo dnf reinstall -y kernel-cachyos-lto-core`, comme le ferait une mise à jour, puis redémarrer :
   - c'est encore le noyau Fedora qui démarre.

## I. L'ordre des clés NVIDIA

Machine : `45-kde-secure-boot`, avec Secure Boot désactivé comme dans G, et `card … nvidia` avant chaque commande. L'essai montre l'ordre des étapes et l'écran MOK, pas que le pilote affiche une image.

1. `pixodrome-cli apply --add kernel-cachyos-gcc` : « Performance » et ce noyau sont installés. Redémarrer.
2. `pixodrome-cli apply`, répondre `c` :
   - il propose, dans cet ordre, la clé d'Universal Blue, « Protected Games » et le noyau Fedora par défaut, puis annonce la suite : redémarrer, accepter la clé, relancer. Répondre `y`.
   - Le code s'affiche. À la fin, seul le redémarrage **normal** est proposé. Noter le code, confirmer qu'il est noté, puis redémarrer.
3. À l'écran MOK, « Continue boot » : la clé est perdue exprès. `pixodrome-cli apply` et `c` :
   - seule la clé est redemandée, avec un nouveau code. Redémarrer.
4. À l'écran MOK, enrôler la clé. `pixodrome-cli apply` et `c` :
   - plus rien n'est à appliquer : les étapes vers le firmware s'affichent aussitôt. Répondre `y` et cocher « Attempt Secure Boot ».
   - Fedora démarre avec Secure Boot actif, et `modinfo -F signer nvidia` répond « ublue kernel ».

## J. Secure Boot activé à la main après CachyOS

Machine : `45-gnome-secure-boot` ou `44-kde-secure-boot`, avec Secure Boot désactivé.

1. `pixodrome-cli apply --add kernel-cachyos-lto`, redémarrer :
   - `uname -r` contient `cachyos`.
2. Sans Pixodrome : `systemctl reboot --firmware-setup`, cocher « Attempt Secure Boot », puis ne rien toucher :
   - l'écran affiche « bad shim signature », puis « you need to load the kernel first » ;
   - le menu de démarrage apparaît seul, en moins de trente secondes.
3. Avec les flèches, choisir une ligne sans `cachyos` :
   - Fedora démarre, « SecureBoot enabled ».
4. `pixodrome-cli plan` :
   - il dit que Secure Boot refuse le noyau CachyOS, décrit cet écran et ce menu, et donne trois issues : rester sur Fedora, signer CachyOS, désactiver Secure Boot. Il dit comment retirer CachyOS.
   - « Start on the Fedora Kernel by Default » est retenu. Avec `--refuse kernel-fedora-default`, il ne l'est plus.
   - Rien n'invite à passer en Setup Mode sans l'avoir demandé.
5. Appliquer, redémarrer :
   - Fedora démarre seul, sans message d'erreur.
6. `sudo dnf reinstall -y kernel-cachyos-lto-core`, redémarrer :
   - c'est encore le noyau Fedora qui démarre.

## K. Jeux protégés, du Setup Mode à l'entrée EAC

Machine : `45-gnome-secure-boot`.

1. Copier PK, puis passer en Setup Mode.
2. `pixodrome-cli apply`, puis `y` :
   - le plan est celui d'un Secure Boot actif, sans question sur l'usage. Bilan sans échec, `eac-boot-entry` appliqué. Ni clé personnelle, ni `sbctl`, ni noyau CachyOS.
   - Seul le redémarrage normal est proposé. Redémarrer, puis `pixodrome-cli apply` : « Nothing to apply », et le texte dit de restaurer les clés d'usine. Répondre `y` : les réglages du firmware s'ouvrent.
3. Remettre PK, puis démarrer sans rien toucher :
   - l'entrée habituelle démarre, « SecureBoot enabled » ;
   - `pixodrome-cli eac` dit que ce n'est pas l'entrée EAC : 5 conditions manquent sur 15, code 9.
4. Redémarrer et choisir « Fedora (Easy Anti-Cheat) », la dernière ligne avant « UEFI Firmware Settings » :
   - les 15 conditions sont remplies, code 0.
5. Comparer chaque ligne avec l'état lu séparément en root (`mokutil`, `pesign -S`, `/sys/class/tpm`, `/proc/cmdline`, `/sys/kernel/security`, `/sys/class/iommu`, `modinfo -F signer`) :
   - tout concorde, sur les deux entrées.
6. Éteindre, puis `start` avec `--no-tpm`, et de même avec `--no-iommu` :
   - le contrôle nomme ce qui manque, code 9, et le plan écarte `eac-boot-entry` pour cette raison.

## L. Entrée EAC : options contraires

La même machine, après K.

1. `sudo grubby --update-kernel=ALL --args=iommu=pt`, puis redémarrer sur l'entrée EAC :
   - `grubby` l'a modifiée aussi. Le contrôle nomme `iommu=pt` et la commande qui refait l'entrée.
2. Lancer cette commande, puis redémarrer sur l'entrée EAC :
   - les 15 conditions sont remplies. Les entrées habituelles gardent `iommu=pt`.
3. Même départ, mais retirer puis réinstaller un noyau avec DNF au lieu de lancer la commande :
   - l'entrée EAC est refaite sans `iommu=pt`.
4. `sudo grubby --update-kernel=ALL --args=amd_iommu=off`, puis retirer et réinstaller un noyau avec DNF :
   - DNF réussit, l'entrée EAC est retirée, et le message nomme l'option.
5. **Éteindre** la machine, puis la démarrer :
   - l'IOMMU est inactive. Le contrôle nomme `amd_iommu=off` et dit que l'ordinateur a une IOMMU, code 9.
   - `pixodrome-cli apply` échoue sur `eac-boot-entry`, en nommant l'option.
6. Lancer la commande `grubby --remove-args` conseillée, puis `pixodrome-cli apply`, et redémarrer sur l'entrée EAC :
   - les 15 conditions sont remplies.

## M. L'entrée EAC sur Fedora 44

Machine : `44-gnome-secure-boot`.

1. Appliquer, puis `pixodrome-cli eac` sur l'entrée habituelle et sur l'entrée EAC :
   - 5 conditions manquent, code 9 ; puis les 15 sont remplies, code 0. Tout concorde avec l'état lu comme dans K.

## N. NVIDIA et une clé MOK inconnue, en Setup Mode

Machine : `45-gnome-secure-boot`, avec `card … nvidia` avant chaque commande.

1. Installer `akmods`, créer sa clé (`kmodgenca -a`), l'enrôler (`mokutil --import`, puis l'écran MOK). Copier PK, passer en Setup Mode.
2. `pixodrome-cli apply --add nvidia-signed` :
   - le plan retient « Protected Games », la clé d'Universal Blue et le retrait de celle d'`akmods`, pas encore l'entrée EAC, qu'il annonce pour le passage suivant. Il dit de ne pas restaurer les clés d'usine.
   - Bilan sans échec, un code, les gestes à faire à l'écran MOK, et le redémarrage normal seulement.
3. Suivre ces gestes à la lettre : « Enroll MOK », puis « Delete MOK », puis « Reboot » :
   - l'écran MOK s'ouvre en Setup Mode et suit les étapes affichées. La clé d'`akmods` n'est plus là, celle d'Universal Blue y est.
4. `pixodrome-cli apply`, redémarrer normalement, puis `pixodrome-cli apply` de nouveau :
   - la première fois, seule l'entrée EAC est retenue. La seconde, les clés d'usine sont à restaurer, si Secure Boot accepterait le pilote.
5. Remettre PK et redémarrer :
   - Secure Boot est actif, la clé d'Universal Blue est toujours enrôlée, et le noyau accepte de charger le module `nvidia`, qui s'arrête faute de vraie carte.
6. Redémarrer sur l'entrée EAC (`grub2-reboot Fedora-pixodrome-eac`), remettre la carte, `modprobe nvidia`, puis `pixodrome-cli eac` dans la session :
   - le module est accepté, et les 15 conditions sont remplies.

## O. Entrée EAC : options de TuneD, entrée abîmée par `grubby`

Machines : `44-gnome-secure-boot` et `45-gnome-secure-boot`.

1. Créer un profil dans `/etc/tuned/profiles/`, avec `include=balanced` et `cmdline=+skew_tick=1`, le mettre en face de `balanced` dans `/etc/tuned/ppd.conf`, puis `sudo tuned-adm profile` et son nom. Appliquer `eac-boot-entry`.
2. Ajouter `iommu=pt` au profil, l'appliquer de nouveau, et démarrer sur l'entrée EAC :
   - le contrôle nomme `iommu=pt`, dit qu'il vient de TuneD, et donne la commande qui refait l'entrée.
3. Lancer cette commande, puis redémarrer sur l'entrée EAC :
   - elle démarre, avec `skew_tick=1` et sans `iommu=pt`. Les 15 conditions sont remplies.
4. Remplacer `iommu=pt` par `intel_iommu=off` dans le profil, l'appliquer, et redémarrer sur l'entrée habituelle :
   - le contrôle ne parle pas de `grubby` pour cette option. Refaire l'entrée échoue, avec le même conseil que le contrôle et le plan.
5. Suivre ce conseil, refaire l'entrée, puis démarrer dessus :
   - les 15 conditions sont remplies.
6. `sudo grubby --update-kernel=ALL --args=intel_iommu=off`, puis démarrer sur l'entrée EAC :
   - `intel_iommu=on` n'y est plus. Le contrôle dit que c'est peut-être l'entrée EAC, et donne les deux commandes, dans l'ordre.
7. Lancer la première seulement, et redémarrer sur l'entrée ; puis la seconde, et redémarrer :
   - une condition manque encore et le contrôle redonne la seconde commande, puis les 15 sont remplies.

## P. Redémarrer par le bureau

Machines : `45-gnome-secure-boot`, `45-kde-secure-boot`, `44-gnome-secure-boot`, `44-kde-secure-boot`. Avec un catalogue réduit à une modification sans danger. Ouvrir LibreOffice Writer (GNOME) ou KWrite (KDE), y taper un texte et ne pas l'enregistrer.

1. `pixodrome-cli apply`, `c`, puis accepter de redémarrer dans le firmware :
   - GNOME nomme LibreOffice et son document non enregistré ; KWrite demande d'enregistrer.
   - Annuler, dans la fenêtre de GNOME ou dans la **notification** de KDE : « Not restarted: it was cancelled in… », sans parler d'échec.
   - `busctl get-property org.freedesktop.login1 /org/freedesktop/login1 org.freedesktop.login1.Manager RebootToFirmwareSetup` : `b false`. De même après `Ctrl+C` pendant l'attente.
2. Appliquer, accepter le redémarrage normal et ne plus répondre :
   - GNOME redémarre après une minute, KDE après deux.
3. De nouveau vers le firmware, en acceptant. Sous KDE, enregistrer le document dans KWrite, puis fermer Konsole :
   - le document est sur le disque, et le menu du firmware s'ouvre.
4. Avec des mises à jour en attente, les installer d'abord :
   - annuler dans GNOME : le texte dit qu'elles restent prêtes, et `/system-update` est toujours là ;
   - accepter dans KDE : elles sont installées au redémarrage.
5. `DBUS_SESSION_BUS_ADDRESS=unix:path=/nope pixodrome-cli apply`, vers le firmware :
   - `systemctl` prend le relais.

## Q. Discover a déjà programmé sa mise à jour

Machines : `44-kde-off` et `45-kde-off`. Avec le catalogue réduit de P, et un dépôt local de deux petits paquets installés, dont le premier a une version plus récente.

1. Dans Discover, « Tout mettre à jour ». Publier ensuite la nouvelle version du second paquet. `pixodrome-cli apply` :
   - avant toute recherche et tout mot de passe, il dit que Discover a déjà programmé une mise à jour, et propose de redémarrer pour elle.
   - Répondre `n` : rien n'est changé, l'application est bloquée avec l'explication, et `/system-update` désigne toujours PackageKit.
   - Avec `--yes` : code 10, sans question.
2. Relancer, accepter, fermer Konsole :
   - la mise à jour de Discover est installée au redémarrage.
3. `pixodrome-cli apply --resume` :
   - il trouve ce que Discover n'avait pas, même si c'est la première recherche de cet utilisateur, et le prépare.
   - Accepter : notre mise à jour est installée au redémarrage, puis l'application se fait.
4. À la question « Restart now to install them? », ouvrir Discover, « Tout mettre à jour », puis répondre `y` :
   - « The updates failed: the next restart would not install them. » La mise à jour de Discover reste programmée, et rien de la nôtre ne reste.

## R. Mise à jour préalable, redémarrage, reprise

Machines : `44-gnome-off`, `44-kde-off`, `45-gnome-off`, `45-kde-off`. Avec le vrai catalogue, une machine vieillie, Firefox compris, et un dépôt local pour l'étape 4 (« Préparer une situation » dans `tests/vm/README.md`).

1. `pixodrome-cli apply --add kernel-cachyos-lto --refuse coding-fonts --refuse warehouse` :
   - les mises à jour sont exigées avant l'application, avec leur taille. Répondre `y`, puis le mot de passe.
   - À la fin, `y`, puis confirmer dans la fenêtre du bureau. Les choix sont retenus sans question.
2. Ne rien faire :
   - la mise à jour s'installe, l'ordinateur redémarre seul une seconde fois, avec le nouveau noyau.
3. Ouvrir Ptyxis ou Konsole :
   - « Pixodrome can continue: pixodrome-cli apply --resume (or --forget to give up) ».
   - `pixodrome-cli apply --resume` dit que les mises à jour sont installées, garde les choix, puis applique tout sans échec.
   - Après le redémarrage, le noyau CachyOS démarre et le rappel ne s'affiche plus.
4. Échec au redémarrage : `touch /fails` avant de redémarrer :
   - `--resume` dit que la mise à jour a échoué **pendant le redémarrage**, nomme le paquet en cause, et exige de recommencer.
   - Retirer `/fails`, accepter : la mise à jour réussit, puis l'application se fait.

## S. Discover d'abord, puis la nôtre, jusqu'au bout

Machine : `45-kde-off`, préparée comme pour R. Q avec le vrai catalogue et de vraies mises à jour, noyau compris.

1. Dans Discover, « Tout mettre à jour », puis publier une version plus récente du petit paquet. `pixodrome-cli apply` :
   - il laisse passer d'abord la mise à jour de Discover, qui s'installe au redémarrage. Le rappel s'affiche.
2. `--resume`, avec l'échec provoqué, puis sans :
   - il prépare ce qui reste, dit l'échec, puis réussit au nouvel essai.
3. `--resume` :
   - il applique tout, sans échec.

## T. Pilote NVIDIA de Terra, module compilé d'avance

Machine : `45-gnome-off`, vieillie comme pour R, avec `card … nvidia` avant chaque commande et un pilote de Terra plus ancien.

1. `pixodrome-cli apply --add kernel-cachyos-gcc`, et `Ctrl+C` pendant la compilation :
   - elle s'arrête en quelques secondes, avec ses compilateurs. `/tmp` est vide (`PrivateTmp`), les en-têtes du noyau à venir sont retirés, rien n'est programmé.
2. Relancer la même commande, aller au bout, redémarrer :
   - le module du nouveau pilote est là pour les deux noyaux dès le premier démarrage. `akmods` ne compile rien : moins d'une seconde.
   - `--resume` applique le reste, dont le noyau CachyOS, qui démarre avec son module.
3. Retirer le module du noyau en cours, sans redémarrer, car `akmods` le referait au démarrage : `sudo dnf remove "kmod-nvidia-$(uname -r)*"`. `pixodrome-cli apply` :
   - il dit que le module manque, nomme les noyaux qui l'ont, et ne retient que la réparation, sans exiger de mise à jour.
   - Le module est refait. Après le redémarrage, le reste du plan est de nouveau proposé.

## U. Noyau retenu, Flatpak, connexion limitée, batterie

Machine : `44-gnome-off`, préparée comme pour T, avec les en-têtes du nouveau noyau abîmés exprès.

1. `pixodrome-cli apply` :
   - la compilation échoue pour le nouveau noyau : il est retenu, le texte dit pourquoi, et le reste se met à jour avec le nouveau pilote.
   - L'ordinateur redémarre sur le noyau qui reste, avec son module.
   - `--resume` rappelle ce qui est retenu, n'exige aucune mise à jour, et applique tout. Le noyau retenu n'arrive pas pendant l'application.
2. Réparer la cause, publier une autre mise à jour, revenir à un ancien commit d'une application Flatpak du système et d'une autre de l'utilisateur, puis simuler la connexion limitée et la batterie. Déplacer `/var/lib/pixodrome/update.json`. `pixodrome-cli apply` :
   - il annonce les Flatpak, puis demande une seconde fois à cause de la connexion limitée ;
   - les deux Flatpak sont mis à jour, le noyau retenu est compilé cette fois, et la batterie est signalée avant le redémarrage ;
   - le nouveau noyau est là au redémarrage, avec son module.

## V. Clé locale et noyau CachyOS, en deux passages

Machine : `45-gnome-secure-boot` ou `44-kde-secure-boot`. Pour V à Z, relever après chaque démarrage `uname -r`, `mokutil --sb-state` et `cat /sys/kernel/security/lockdown`.

1. `pixodrome-cli apply --add kernel-cachyos-lto` :
   - seule la clé est demandée (`secure-boot-mok`) ; le noyau attend le passage suivant, et le noyau de Fedora reste par défaut.
2. Redémarrer et choisir « Continue boot » à l'écran MOK :
   - Fedora démarre, aucune clé n'est enrôlée. `pixodrome-cli apply --resume` donne un nouveau code.
3. Redémarrer, confirmer la clé, puis `pixodrome-cli apply --resume` :
   - le noyau CachyOS est installé, signé et mis par défaut. Il démarre, « SecureBoot enabled ».

## W. Mise à jour du noyau CachyOS

La machine de V.

1. Installer par `dnf install` une version plus ancienne, si le dépôt en a encore une (`dnf repoquery kernel-cachyos-lto` ; `--showduplicates` n'existe pas dans DNF 5), démarrer dessus, puis `dnf upgrade`, sans Pixodrome :
   - le nouveau noyau est signé (`sbverify --list`), par défaut, et démarre.
2. Remplir `/boot`, puis recommencer :
   - plein avant la transaction, RPM la refuse en entier ;
   - plein au moment de signer, DNF réussit, le nouveau noyau reste sans signature et l'ancien reste par défaut. Une fois la place libérée, `apply` le signe. Pour le remplir à ce moment, un crochet d'essai `/etc/kernel/install.d/95-fill.install` qui crée un gros fichier dans `/boot` ;
   - le refaire avec l'entrée EAC installée et Fedora par défaut : le noyau non signé ne prend pas la place, et Fedora démarre.
3. Les deux noyaux signés, `pixodrome-cli apply --add kernel-fedora-default`, redémarrer, puis `apply`, puis `dnf upgrade` d'un noyau CachyOS plus ancien :
   - Fedora démarre, il n'y a rien à appliquer, et la mise à jour ne change pas le noyau par défaut.

## X. CachyOS et « Performance » avec Secure Boot

Machine : celle de V avec `card … nvidia`, ou `44-kde-secure-boot` avec `card … nvidia-580`. Pour la série 580, une machine de 6 Go n'a pas assez de place dans `/tmp` : la compilation doit se faire sur le disque, sans rien régler.

1. `--add nvidia-driver` (ou `nvidia-driver-580xx` et `kernel-cachyos-lts`), redémarrer, remettre la carte, puis en root `modprobe nvidia` :
   - il échoue avec « No such device », et `dmesg` ne parle pas de clé : le noyau accepte la signature, aucune carte ne répond.
   - Témoins, avec `insmod` : le même module sans signature (`strip --strip-debug`), puis signé par une autre clé (`sign-file`), sont refusés, « Key was rejected by service ».
2. Avec la série 580, si le pilote ne se compile pas pour le dernier noyau de Fedora :
   - un noyau de l'archive arrive avec son module et démarre avec Secure Boot, verrouillage `integrity`.

## Y. Retour aux jeux protégés depuis la clé locale

La machine de X, puis celle de V sans carte.

1. Avec la carte, `--add nvidia-signed` ; sans carte, `--add akmods-key-removal` :
   - le noyau de Fedora est mis par défaut avant la demande de suppression.
2. Redémarrer sans rien confirmer :
   - Fedora démarre, la clé est toujours dans la liste. Avec la carte, le pilote signé attend la clé d'Universal Blue.
3. Reprendre et confirmer ce qui est demandé. Si « Performance » marche, il y a deux passages : « Enroll MOK » pour la clé d'Universal Blue, puis `--resume` et « Delete MOK ». Sans pilote en place, les deux demandes viennent ensemble, avec le même code :
   - `mokutil --list-enrolled` ne montre plus la clé, Fedora démarre, GRUB refuse le noyau CachyOS, et l'entrée EAC est proposée, ou déjà là. Avec la carte, démarrer dessus : le module est accepté, les 15 conditions sont remplies.
4. Les deux demandes ensemble (clé locale enrôlée, carte, aucun pilote), n'en confirmer qu'une, sur une copie de la machine pour chaque cas :
   - Fedora démarre, et `--resume` ne redemande que l'autre. Si seule la suppression est confirmée, le module est refusé jusque-là.

## Z. Clés locales hors du parcours ordinaire

Chaque point part d'une machine neuve, ou d'une copie (`qemu-img snapshot`, machine éteinte, avec ses clés et son TPM).

1. **Enrôlée hors de Pixodrome** : `kmodgenca -a`, `mokutil --import`, confirmer, puis demander CachyOS :
   - aucun écran MOK. Le second passage se fait sans redémarrer.
2. **Recréée** : `kmodgenca -a -f`, puis `dnf reinstall` du noyau CachyOS :
   - le noyau réinstallé reste sans signature, et l'ancien démarre par défaut. Le plan dit `replaced`, demande la nouvelle clé, puis signe.
3. **Seulement dans « db »**, puis dans « db » et dans la liste de `shim` :
   - dans « db » seule, CachyOS démarre et refuse son module ; `--add secure-boot-mok` renouvelle le certificat, puis le module se charge.
   - Dans les deux, `akmods-key-removal` demande bien la suppression.
4. **Ancienne clé personnelle** : clé enrôlée par une version de Pixodrome d'avant le 29/12/2026 (essai A de son dépôt), puis `--add secure-boot-mok`, écran manqué puis confirmé, puis retirer la clé personnelle de « db » (« DB Options », « Delete Signature ») :
   - CachyOS démarre à chaque étape, et c'est lui que le plan et le bilan annoncent, pas le noyau de Fedora.
5. **Secure Boot activé après coup** : J, étapes 1 à 4, puis `--add kernel-cachyos-lto`, confirmer la clé, `--resume` :
   - Fedora est par défaut tant que la clé n'est pas confirmée ; ensuite, le noyau déjà là est signé et démarre.
   - Avec la réponse `c` à la place de l'activation à la main, Fedora est mis par défaut avant le redémarrage.

## AA. Du Setup Mode aux clés d'usine, avec un noyau CachyOS

Machine : `45-gnome-secure-boot`.

1. Copier PK, puis passer en Setup Mode. Installer un noyau CachyOS à la main (`dnf copr enable bieszczaders/kernel-cachyos-lto`, puis `dnf install kernel-cachyos-lto`), le mettre par défaut avec `grubby`, et démarrer dessus :
   - il démarre, car Secure Boot est inactif.
2. `pixodrome-cli apply` :
   - aucune question sur l'usage. Le plan annonce que Secure Boot refusera ce noyau, retient `kernel-fedora-default`, et dit de ne pas encore restaurer les clés d'usine.
   - Bilan sans échec. Seul le redémarrage normal est proposé.
3. Après ce redémarrage, sur le noyau Fedora, `pixodrome-cli apply` :
   - « Nothing to apply », puis les clés d'usine à restaurer. Facultatif : remettre PK et démarrer, Fedora démarre seule ; puis revenir en Setup Mode.
4. `pixodrome-cli apply --add secure-boot-mok`, redémarrer, confirmer la clé à l'écran MOK, puis `pixodrome-cli apply` :
   - la clé est enrôlée en Setup Mode. Le noyau CachyOS est signé, et revient par défaut.
   - À chaque passage, les clés d'usine ne sont pas encore conseillées.
5. Redémarrer normalement, puis `pixodrome-cli apply` :
   - `uname -r` contient `cachyos`, et l'ordinateur est prêt : les clés d'usine sont à restaurer.
6. Remettre PK, vérifier que « Attempt Secure Boot » est coché, démarrer sans rien toucher :
   - « SecureBoot enabled », et le noyau CachyOS signé démarre seul.

## AB. Le noyau gardé, puis le retour au plus récent

Machine : `44-gnome-secure-boot`, avec `card … nvidia-580` avant chaque commande.

1. Abîmer les en-têtes de tous les noyaux sauf 7.2.x, comme `break_headers` dans `tests/containers/leftovers/nvidia.sh`, puis `pixodrome-cli apply --add nvidia-driver-580xx` :
   - le module ne se compile pas pour le dernier noyau. Un noyau de l'archive arrive avec son module, par défaut, et le bilan dit lequel et pourquoi.
2. Redémarrer et confirmer la clé :
   - `uname -r` donne ce noyau, qui accepte le module (étape 1 de X). `apply` ne change rien au noyau.
3. Réparer les en-têtes, puis `dnf reinstall` du dernier noyau, comme une mise à jour, et attendre la fin d'`akmods`. Avec 6 Go de mémoire, agrandir d'abord `/tmp` (`mount -o remount,size=7G /tmp`), sinon le module reste [inachevé](nvidia.md#le-module-inachevé--akmods-seul-et-un-tmp-trop-petit), et le plan doit le dire et le réparer (pas encore essayé en machine virtuelle) :
   - le module est compilé, et ce noyau redevient celui par défaut, sans Pixodrome.
4. Redémarrer :
   - le dernier noyau démarre et accepte le module. `pixodrome-kept-kernel` n'écrit rien, et `apply` répond « Nothing to apply ».

## AC. Montée de version par GNOME Software

À refaire à chaque nouvelle version de Fedora, avec AD. Machine : `44-gnome-secure-boot`, ou l'avant-dernière version acceptée. Ce que l'on sait déjà : [`recherche-montee-de-version.md`](recherche-montee-de-version.md).

1. Appliquer, avec l'entrée EAC, puis redémarrer. `pixodrome-cli apply` : « Nothing to apply ». Garder ce plan, `rpm -qa` et `grubby --info=ALL`.
2. Dans Logiciels, « Mises à jour », « Télécharger » sous « Fedora Linux 45 disponible », puis le mot de passe :
   - noter si les paquets à retirer sont montrés, à chaque fenêtre jusqu'au redémarrage. Les vrais retraits sont dans `/usr/lib/sysimage/libdnf5/offline/transaction.json`, action `Remove`.
3. La montée prête, sans redémarrer, `pixodrome-cli apply --add caffeine`, réponse `n`, puis la même avec `--yes` :
   - il dit qu'un changement de version de Fedora est déjà programmé, et n'applique rien. Avec `--yes` : code 10.
   - `readlink /system-update` désigne toujours `/usr/lib/sysimage/libdnf5/offline`.
4. « Redémarrer et mettre à jour », et ne plus rien faire :
   - la session s'ouvre, `/etc/os-release` et `uname -r` disent la nouvelle version, « SecureBoot enabled ».
   - Aucun paquet de l'étape 1 ne manque sans raison ; dépôts et réglages sont les mêmes (`dnf repo list`, `/etc/dnf/repos.override.d/`).
   - `pixodrome-cli apply` : « Nothing to apply », et le plan ne diffère que par la version.
5. Redémarrer sur l'entrée EAC (`grub2-reboot Fedora-pixodrome-eac`), puis `pixodrome-cli eac` :
   - l'entrée a le nouveau noyau, et les 15 conditions sont remplies.

## AD. Montée de version par Discover

Machine : `44-kde-secure-boot`, ou l'avant-dernière version acceptée.

1. V, pour avoir un noyau CachyOS signé par la clé locale. Garder les mêmes relevés que pour AC.
2. Dans Discover, « Mises à jour » : installer d'abord celles du système et redémarrer, s'il le demande. Puis « Mettre à niveau maintenant », et « Tout mettre à jour » :
   - noter si les paquets à retirer sont montrés avant l'accord.
3. La montée prête, sans redémarrer, `pixodrome-cli apply --add fastfetch`, réponse `n`, puis avec `--yes` :
   - il dit qu'une mise à jour est déjà programmée par Discover, et n'applique rien. Avec `--yes` : code 10. Noter la phrase exacte : elle ne parle pas de changement de version.
   - `readlink /system-update` désigne toujours `/var/lib/PackageKit/prepared-upgrade`.
4. « Re-démarrer et installer les mises à jour », et ne plus rien faire :
   - comme à l'étape 4 d'AC, et `uname -r` contient `cachyos` et la nouvelle version, dès le premier démarrage. `sbverify --list` montre la signature de la clé locale.
5. Facultatif, sur une machine neuve ou une copie, avec `card … nvidia` : « Protected Games » et `akmod-v4l2loopback` de RPM Fusion (à ajouter à `includepkgs` des deux dépôts), puis la montée par Discover ou par Logiciels. Remettre la carte après chaque démarrage :
   - DNF refuse la montée. Discover et Logiciels retirent le module, `akmods` et `kernel-devel-matched`, mais ni le noyau verrouillé ni le pilote.
   - L'ordinateur démarre sur le noyau verrouillé. Le plan prévient qu'il est resté sur l'ancienne version ; `apply`, puis un redémarrage, et l'avertissement a disparu.

## AE. Console, SSH et Xfce

Machines : `44-gnome-secure-boot` et `45-gnome-secure-boot`, puis `44-kde-secure-boot` et `45-kde-off`. Ouvrir une console ou un terminal SSH : [`tests/vm/README.md`](../tests/vm/README.md#par-ssh-ou-depuis-une-console). Aux étapes 1 à 3, le vrai catalogue ; ensuite, un catalogue réduit à trois modifications : une pour tous avec `takes_effect = "restart"`, une avec `desktops = ["gnome"]`, une avec `desktops = ["kde"]`. Après chaque étape, aucun refus de SELinux.

1. **SSH, sans ouvrir de session graphique**, machines GNOME. `pixodrome-cli plan`, puis `apply --add kernel-cachyos-lto` :
   - les modifications GNOME (`gsconnect`, `appindicator`) sont dans le plan, sans avertissement sur le bureau ;
   - avant « Apply », il prévient que l'ordinateur s'arrêtera sur l'écran bleu ;
   - le mot de passe est demandé dans le terminal. Pendant l'application, `/proc/PID/cgroup` de `pixodrome-helper` nomme `system.slice/pixodrome-helper-PID.scope`.
   - « Will you be in front of this computer when it restarts? » : `n` ne redémarre pas. Relancer, `y`, puis `y` : `systemctl` demande un second mot de passe, et l'ordinateur redémarre.
2. Confirmer la clé à l'écran MOK, dans la fenêtre de la machine. Puis `apply --resume`, par SSH sur l'une, depuis la **console** sur l'autre :
   - en console, ni avertissement à distance, ni second mot de passe pour redémarrer.
   - Le noyau CachyOS démarre.
3. Ouvrir la session GNOME :
   - `gnome-extensions info` dit que les deux extensions sont actives.
4. **GNOME ouvert**, `apply` par SSH, puis redémarrer :
   - la demande s'affiche dans GNOME, et le terminal le dit. L'annuler : « cancelled in GNOME ».
   - `Ctrl+C` dans le terminal pendant l'attente : il dit que GNOME peut encore redémarrer, et GNOME le fait après une minute.
   - Écran verrouillé (`loginctl lock-session`) : la demande s'affiche par-dessus. Échap l'annule, même pour rallumer l'écran.
5. La même chose depuis la console `tty3`, GNOME ouvert sur `tty2` :
   - aucun mot de passe pour redémarrer. Sans réponse, une minute.
6. **Session GNOME ordinaire** : `apply` avec `terminal`, puis redémarrer :
   - fenêtre de mot de passe, textes et redémarrage comme dans l'essai P, sans rien sur une autre console ni un autre ordinateur.
7. **Fin forcée pendant DNF.** Catalogue de deux modifications : la première installe un petit paquet dont `%pre` attend 15 secondes, la seconde crée un fichier. Pendant ces 15 secondes, `loginctl terminate-user test`, en root. Depuis la console, SSH et un terminal du bureau :
   - DNF finit, `rpm -V` ne dit rien, et le journal donne la seconde comme `not-started`.
8. **Xfce** : `dnf install @xfce-desktop`, puis « Session Xfce » dans le menu de l'écran de connexion. `plan` avec le vrai catalogue, puis `apply` avec le réduit :
   - l'avertissement dit que Xfce n'est pas testé, et nomme GNOME. Aucune modification GNOME.
   - La question dit que les applications seront fermées sans rien demander, et `systemctl` redémarre sans mot de passe.
9. **Machines KDE** : étapes 1 (sans la clé), 4, 5, 6 et 7. Pour 4 et 5, un texte non enregistré dans KWrite (`kwrite FICHIER`), sinon KDE redémarre aussitôt :
   - KWrite et la notification de KDE s'affichent. Seule la notification annule. Sans réponse, deux minutes.
   - Écran verrouillé : rien ne s'y voit avant de le déverrouiller, et le terminal en prévient par SSH.
10. **Clé et mises à jour, par SSH** : demander une clé, répondre `n` à « Will you be in front… », vieillir `less` et `vim-minimal` (`dnf --repo=fedora downgrade`), déplacer `/var/lib/pixodrome/update.json`, puis `apply --resume` :
   - les étapes de l'écran MOK, le code et la présence sont demandés avant tout téléchargement ; un rappel précède le redémarrage.
   - L'écran MOK vient d'abord, puis les mises à jour s'installent.

## AF. Logiciels

Machines `off`, une GNOME et une KDE ; `secure-boot` pour l'étape 7. Refuser les autres modifications (`--refuse ID`), sauf `terra`, obligatoire. Si l'essai comprend un nouveau noyau : installer d'abord l'avant-dernier depuis [Koji](https://koji.fedoraproject.org/koji/packageinfo?packageID=8), avec `kernel-devel` et `kernel-devel-matched`, retirer le plus récent (`rpm -e`), et écrire `excludepkgs=kernel,kernel-core,kernel-modules*,kernel-devel*` dans `/etc/dnf/dnf.conf`.

1. **OBS** : `apply --add obs-studio`, redémarrer, l'ouvrir depuis le menu :
   - la caméra vient avec lui ; `lsmod` montre `v4l2loopback`, `/dev/video0` existe.
   - « Loaded Modules », dans `~/.var/app/com.obsproject.Studio/config/obs-studio/logs`, nomme les huit greffons.
   - Donner une touche à « Activer le mode studio » dans la fenêtre du bureau, ouvrir un terminal par-dessus, appuyer : OBS change de mode.
2. **Caméra** : la démarrer dans OBS, puis ouvrir dans un navigateur une page servie par `http://localhost` qui appelle `getUserMedia` :
   - aucun mot de passe ; l'image d'OBS dans Chromium. Dans Firefox, seulement après la commande que le bilan donne, `systemctl --user restart wireplumber`.
   - Retirer `excludepkgs`, mettre à jour (`dnf upgrade` sur l'une, `dnf upgrade --offline` puis `dnf offline reboot` sur l'autre) : la caméra est là avec le nouveau noyau.
   - `uninstall obs-virtual-camera` pendant que le navigateur la montre : rien ne se ferme, et elle part au redémarrage. Sans application : elle quitte `lsmod` aussitôt.
3. **Désinstaller OBS** : refusé tant qu'il est ouvert. Ensuite, plus rien dans le menu ; `apply --add obs-studio` rend les scènes.
4. **OBS de Fedora** : `flatpak install --system fedora com.obsproject.Studio`, y créer une scène, puis `apply --add obs-studio` :
   - échec sans rien changer tant qu'il est ouvert ; ensuite, celui de Flathub a la scène.
5. **Lanceur d'Epic Games**, avec `tests/fake-appimage` ou le vrai, une fois `terra` appliqué : `apply --add epic-games`, sans fichier dans Téléchargements :
   - la page officielle s'ouvre. Y mettre le fichier, `l`, `y`, `y` : aucun mot de passe.
   - Menu, icône, fenêtre rattachée ; un lien `com.epicgames.launcher://` cliqué dans Firefox. `xdg-open` lancé par `systemd-run` sous GNOME ne prouve rien : ce qu'il ouvre est arrêté avec lui.
   - Désinstallation refusée tant qu'il est ouvert, même par sa seule icône sous KDE. Puis plus rien dans le menu ; réinstallé, il garde ses réglages.
   - Le vrai : s'arrêter à l'écran de connexion. Seul le mainteneur accepte des conditions ou se connecte.
6. **Steam, OpenRGB, Fastfetch** : les appliquer, puis `uninstall` de chacun :
   - fenêtre du mot de passe, un seul paquet retiré, plus rien dans le menu, données gardées et nommées.
7. **Caméra avec Secure Boot actif**. Ne pas refuser `obs-virtual-camera` ni `secure-boot-mok`. Avant chaque redémarrage, quitter OBS : sinon il pose une question au démarrage suivant, sans rien ouvrir. À chaque fois, comparer `lsmod`, `modinfo -F signer v4l2loopback` et l'image dans Chromium :
   - `apply --add obs-studio` : OBS vient, la caméra non, et aucune clé n'est demandée (`mokutil --list-new` vide).
   - `apply --add secure-boot-mok --add obs-studio`, écran MOK quitté par « Continue boot » : la caméra attend, et le passage suivant redemande la clé avec un autre code. Écran confirmé : le passage suivant l'apporte, signée par la clé locale.
   - Secure Boot éteint dans le firmware, caméra installée, puis Secure Boot rallumé : module refusé, le plan le dit. Clé confirmée : le passage suivant recompile et signe.
   - `apply --add kernel-cachyos-lto`, puis `--add kernel-fedora-default`, puis de nouveau `--add kernel-cachyos-lto` : la caméra revient à chaque fois, en un passage au plus après le redémarrage.
   - `uninstall obs-virtual-camera` : la clé et le noyau restent. `apply --add akmods-key-removal`, « Delete MOK » confirmé : le module est refusé, l'ordinateur et OBS s'ouvrent.
8. **Désinstaller l'OBS de Fedora** : `dnf install obs-studio` sur une machine, `flatpak install --system fedora com.obsproject.Studio` sur l'autre, une scène dans chacun, puis `uninstall obs-studio` :
   - refusé tant qu'il est ouvert ; ensuite tout part, même si les deux formes sont là, et la question comme le bilan nomment les dossiers de réglages, qui restent.
9. **SELinux**, à la fin, sur chaque machine, en root :
   - `getenforce` : « Enforcing ». Refus : `ausearch -m AVC,USER_AVC`, et `journalctl | grep 'avc:  denied'`, sans `-b`, pour tous les démarrages. Le journal seul montre ceux d'une mise à jour hors ligne, où `auditd` ne tourne pas.
   - Étiquettes : `restorecon -Rnv` sur `/etc/modules-load.d`, `/etc/modprobe.d`, `/etc/kernel/install.d`, `/etc/dnf/libdnf5-plugins/actions.d`, `/var/lib/pixodrome`, `/var/log/pixodrome`, `/lib/modules/*/extra` et `~/.local/share/pixodrome` n'affiche rien.
   - Résultat du 31/12/2026, sur les six machines de cet essai : Enforcing partout, aucune étiquette à changer, aucun refus lié à OBS, à sa caméra, au lanceur d'Epic, à une désinstallation ou à l'assistant root. Les seuls refus viennent de services de Fedora, sous GNOME : `systemd-hostnamed` pendant une mise à jour hors ligne (Fedora 45), `systemd-resolved` une fois (Fedora 44).

## AG. DaVinci Resolve

Machines `off`, une GNOME et une KDE. Une machine virtuelle n'a pas de carte qui calcule : Resolve s'arrête à « Unsupported GPU Processing Mode », avant tout projet. L'essai prouve ce qui l'entoure. Le montage et l'export s'essaient avec [`tools/resolve.sh`](../tools/resolve/README.md), en conteneur.

**Le faire proposer sans vraie carte** : `machine.sh card MACHINE intel`. Le catalogue installé reste le vrai : Pixodrome voit une carte Intel, et `intel-opencl` suffit à Resolve. La fausse carte d'AMD ne convient pas, car `rocm` dépend de ce que dit son pilote. Refuser le reste : `pixodrome-cli plan --add davinci-resolve --json` dans la machine, lu par `python3 -I tools/resolve/others.py`, donne les `--refuse`.

Avec les vrais `.zip` de la 21.0.4 et de la 21.2.2 : SELinux et l'ouverture en dépendent. Les envoyer par `machine.sh ssh MACHINE 'cat > Téléchargements/NOM' < NOM`.

1. `apply --add davinci-resolve`, sans fichier dans Téléchargements :
   - la page officielle s'ouvre dans le navigateur, et le plan avertit du cas « Intel seule ».
   - Y mettre la 21.0.4, `l`, `y` : la licence s'affiche page par page. Entrée à la question : Resolve et ses paquets sont laissés de côté, le reste continue, `~/.local/share/pixodrome` n'existe pas.
2. La même commande, licence acceptée :
   - une seule fenêtre de mot de passe pour toute l'application (`journalctl | grep 'pkexec.*Executing'`).
   - Aussitôt, sans rouvrir la session : entrée et icône dans le menu.
   - Ouvert par le menu : accueil, puis « Unsupported GPU Processing Mode ». Sous KDE, son icône dans la barre des tâches.
3. Laisser cette fenêtre ouverte. Poser à la main ce que Resolve n'a pas pu créer, et noter les sommes : un faux `Project.db` dans sa bibliothèque, un autre dans une bibliothèque ajoutée à `.dblist` (sur une machine, un disque exFAT dans un fichier, `mount -o loop`), une table dans `resolve/LUT/Mes LUT`. Y mettre la 21.2.2, puis `apply` sans `--add` :
   - la mise à jour est proposée ; `y` : refusée, Resolve est ouvert. La désinstallation aussi.
   - Le fermer et attendre 10 secondes, débrancher le disque, `y` : refusée, la bibliothèque est nommée. Le rebrancher, `y` : la licence, qui a changé, est redemandée.
   - Aucun mot de passe. Projets, copie et table ont les mêmes sommes.
4. Rouvrir la 21.2.2 par le menu, tenter `uninstall davinci-resolve`, fermer, puis recommencer :
   - refusée, puis réussie sans mot de passe ; plus rien dans le menu.
   - Projets, copie, et table dans `Added LUTs`, tous nommés par le bilan. Réinstallé, sans mot de passe, il retrouve la table.
5. **SELinux** : `machine.sh selinux MACHINE` après chaque étape, et `journalctl | grep 'avc:  denied'` à la fin : aucun refus. Étiquettes : `restorecon -Rnv ~/.local/share/pixodrome` ne nomme que la copie des bibliothèques venues d'ailleurs, qui garde l'étiquette d'origine, sans effet sur l'utilisateur.
