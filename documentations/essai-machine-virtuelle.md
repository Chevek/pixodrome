# Essais en machine virtuelle

Guide du ticket #39 : l'application complète, du mot de passe au redémarrage, sur de vraies sessions. À faire **avant** tout essai sur un vrai PC. Les machines ne touchent pas à l'ordinateur : `tests/vm/machine.sh` les crée sans root et n'y installe rien.

## Préparer

Il faut QEMU, le firmware `edk2-ovmf`, `xorriso` et KVM.

```bash
packaging/build-rpm.sh                      # le RPM du code actuel
tests/vm/machine.sh install 45 gnome        # et 45 kde, 44 gnome, 44 kde
tests/vm/machine.sh list
```

L'installation est automatique et dure quelques minutes. Prévoir environ 10 Go par Fedora neuve, autant par machine essayée, et 6 Go de mémoire par machine ouverte.

Pour chaque essai, la même entrée en matière :

```bash
tests/vm/machine.sh start 45-gnome-secure-boot        # ouvre la fenêtre
tests/vm/machine.sh pixodrome 45-gnome-secure-boot    # installe le RPM, une fois démarrée
```

Utilisateur `test`, mot de passe `pixodrome`. Ouvrir la session dans la fenêtre, puis **un terminal de cette session** : par SSH, Pixodrome ne verrait pas le même bureau et `pkexec` ne montrerait pas sa fenêtre. `Ctrl+Alt+G` rend la souris et le clavier à l'ordinateur.

Pour faire un essai sans toucher à la fenêtre, comme le fait Claude (ne rien y taper pendant ce temps) :

```bash
tests/vm/machine.sh type 45-kde-off $'pixodrome\n'     # le mot de passe, puis Entrée
tests/vm/machine.sh key 45-kde-off ctrl-alt-t          # un terminal, sous KDE
tests/vm/machine.sh screenshot 45-kde-off écran.png
```

Pour lire des écrans entiers, taper d'abord dans ce terminal `kscreen-doctor output.1.mode.1920x1080@60` (KDE) ou `gdctl set -LpM Virtual-1 -m 1920x1080@60.000` (GNOME).

**Une machine à la fois**, éteinte puis remise à neuf avant la suivante : cela suffit pour la mémoire et le disque. `reset MACHINE` remet une machine à neuf. `delete` supprime tout à la fin.

## Les essais

Le ticket demande quatre applications complètes. Les six premiers essais couvrent chaque critère une fois. Les essais G, H et I viennent du ticket #54 : le changement de Secure Boot, dans les deux sens. L'essai J vient du ticket #55 : Secure Boot activé sans Pixodrome.

### A. `45-gnome-secure-boot` : clé personnelle, noyau signé, extensions

Depuis l'ADR 0008, CachyOS ne vient plus d'office avec Secure Boot actif : il faut l'ajouter. À « Keep Secure Boot on, or turn it off? », répondre Entrée.

Depuis le 27/12/2026, CachyOS ne vient plus d'office en Setup Mode non plus : `pixodrome-cli apply` demande l'usage avant le plan, sauf si `--add` y répond déjà. Les essais A, B et J ont été faits avant : leurs cases vides sont à essayer.

1. `pixodrome-cli plan` :
   - [x] il commence par « Secure Boot is on », et ne retient ni le noyau CachyOS, ni `secure-boot-key`.

   Puis `pixodrome-cli apply --add kernel-cachyos-lto`. Avant de répondre `y` :
   - [x] les commandes et les phrases sont claires ;
   - [x] `secure-boot-key` et le noyau CachyOS sont dans « To come later », et non dans « Would not be applied » ; un avertissement explique pourquoi.
2. - [x] La fenêtre de mot de passe de GNOME apparaît, une seule fois.
3. - [x] Bilan : aucun échec. Le redémarrage est proposé, pas imposé.
4. - [ ] Les étapes disent de relancer la même commande, ou de choisir « CachyOS » au retour, et que ce passage enregistrera la clé, puis appliquera le noyau CachyOS.

   Elles s'affichent juste avant la question, « Restart now into the firmware settings? ». Répondre `y`, puis les suivre, voir « Le firmware virtuel ». Si la question propose aussi un redémarrage normal, c'est `f` qui ouvre les réglages du firmware.
5. De retour dans la session :
   - [x] les extensions GSConnect et AppIndicator sont actives ;
   - [x] `mokutil --sb-state` parle du Setup Mode.
6. `pixodrome-cli apply`, sans option :
   - [ ] avant le plan, « What do you want to do with this computer? » propose `c` ou Entrée. `p` manque ici : ces machines n'ont pas de TPM 2.0. Répondre `c`.
   - [ ] La clé, le noyau CachyOS et sa signature sont retenus. Bilan sans échec.
   - [ ] Il dit qu'il n'y a rien à faire dans le firmware pour l'instant, et de relancer Pixodrome après le redémarrage. Seul le redémarrage normal est proposé, sans réponse `f`. Répondre `y`.
7. - [x] `mokutil --sb-state` : « SecureBoot enabled ».
   - [x] `uname -r` contient `cachyos`.
8. - [x] `pixodrome-cli plan` : plus rien à faire.
   - [x] `pixodrome-cli apply` : à « Keep Secure Boot on, or turn it off? », Entrée. « Nothing to apply », sans étape dans le firmware.
9. Secure Boot resté inactif : dans le firmware virtuel, « Device Manager », « Secure Boot Configuration », décocher « Attempt Secure Boot », puis démarrer Fedora et lancer `pixodrome-cli apply`.
   - [x] « Nothing to apply », puis les étapes pour réactiver Secure Boot, sans parler d'échec. Répondre `y`, et recocher « Attempt Secure Boot ».
   - [x] De retour dans Fedora, `pixodrome-cli apply`, Entrée à la même question : plus rien à faire.

### B. `45-kde-setup-mode` : KDE, clé dès le premier passage

1. `pixodrome-cli apply`, Entrée à la question sur l'usage :
   - [ ] le plan ne retient ni `secure-boot-key`, ni le noyau CachyOS. Répondre `n`.
2. Relancer `pixodrome-cli apply`, répondre `c`.
   - [ ] La fenêtre de mot de passe de KDE apparaît, bilan sans échec.
   - [ ] Seul le redémarrage normal est proposé, sans réponse `f`. Répondre `y`.
3. - [x] Secure Boot actif, noyau `cachyos`, `pixodrome-cli plan` n'a plus rien à faire.
4. - [x] Relire le plan et le bilan sur fond clair, puis sur fond sombre.

### C. `44-gnome-off` : Fedora 44, sans Secure Boot

1. - [x] `pixodrome-cli apply`, bilan sans échec. Redémarrer.
2. - [x] Noyau `cachyos`, extensions actives, plus rien à faire.
3. - [x] Relire le plan et le bilan sur fond clair, puis sur fond sombre.
4. - [x] Le plan dit que ce firmware n'a pas Secure Boot, et la question « garder ou changer » n'est pas posée.

### D. `44-kde-off` : échec, arrêt et reprise

1. Provoquer un échec : dans la machine, `echo "127.0.0.1 github.com" | sudo tee -a /etc/hosts`.
2. `pixodrome-cli apply`. Pendant une installation de paquets, appuyer sur `Ctrl+C`.
   - [x] La modification en cours se finit, la suivante ne démarre pas, le bilan le dit.
3. Relancer `pixodrome-cli apply`.
   - [x] Ce qui est fait n'est pas refait.
   - [x] `selawik-fonts` échoue ; le bilan montre les derniers messages, et le reste continue.
   - [x] Le journal l'a aussi : `sudo less` sur le dernier fichier de `/var/log/pixodrome/`.
4. Réparer : `sudo sed -i '/github.com/d' /etc/hosts`, puis `pixodrome-cli apply`. Refuser le redémarrage.
5. `pixodrome-cli plan`, puis `pixodrome-cli apply`.
   - [x] Les deux rappellent le redémarrage attendu, et `apply` le propose de nouveau. Redémarrer.
   - [x] Plus rien à faire.
   - [x] Plus aucun rappel.

### E. `45-kde-secure-boot` : le code à l'écran MOK

Aucune carte NVIDIA n'est nécessaire : `card` en montre une fausse, jusqu'au redémarrage. Le pilote est laissé de côté, car il ne peut rien piloter ici.

1. Sur l'ordinateur : `tests/vm/machine.sh card 45-kde-secure-boot nvidia`.
2. Dans la machine : `pixodrome-cli apply --add secure-boot-mok --refuse nvidia-driver`.
   - [x] Le code s'affiche au moment de la demande et à la fin. Le noter.
   - [x] Le bilan dit que la clé attend le redémarrage, pas qu'elle est appliquée. Redémarrer.
3. À l'écran bleu : « Enroll MOK », « Continue », « Yes », le code, « Reboot ». Rien ne s'affiche pendant la frappe.
   - [x] Le code est accepté.
4. - [x] `mokutil --list-enrolled | grep Subject` montre la nouvelle clé.

### F. `45-gnome-off` : remplacement de l'ancien LACT

1. Sur l'ordinateur : `tests/vm/machine.sh card 45-gnome-off amd`.
2. Dans la machine :

   ```bash
   sudo dnf install -y https://github.com/ilya-zlobintsev/LACT/releases/download/v0.6.0/lact-libadwaita-0.6.0-0.x86_64.fedora-41.rpm
   sudo systemctl enable lactd
   pixodrome-cli apply
   ```

   - [x] Le plan annonce le remplacement de `lact-libadwaita` par `lact`.
3. - [x] `rpm -q lact lact-libadwaita` : seul `lact` reste. `systemctl is-active lactd` : `active`.
4. - [x] Après le redémarrage, `systemctl is-active lactd` répond encore `active`.

### G. `45-gnome-secure-boot` : de « actif » à « inactif »

Essayé aussi sur `44-kde-secure-boot`. Remettre d'abord la machine à neuf. Une machine `off` ne convient pas : son firmware n'a pas Secure Boot.

1. `pixodrome-cli apply`, répondre `c` à « Keep Secure Boot on, or turn it off? ».
   - [x] Le plan commence par « Secure Boot is on » et dit ce que changerait l'autre état, sans conseiller.
   - [x] Le plan n'est pas appliqué et aucun mot de passe n'est demandé. Le texte parle de BitLocker, puis donne les étapes numérées. Répondre `y`.
2. Décocher « Attempt Secure Boot » (voir « Le firmware virtuel »), puis « Reset ».
   - [x] `mokutil --sb-state` : « SecureBoot disabled ».
   - [x] `pixodrome-cli plan` commence par « Secure Boot is off » et retient le noyau CachyOS, sans étape dans le firmware.

### H. La même machine : de « inactif » à « actif », avec le noyau CachyOS

1. `pixodrome-cli apply`, Entrée à la question, puis `y`.
   - [x] Le plan **et** le bilan disent que rien ne signe le noyau CachyOS, et quoi faire. Redémarrer.
2. `uname -r` contient `cachyos`. Relancer `pixodrome-cli apply`, répondre `c`.
   - [x] Il avertit que ce noyau ne démarrerait pas, et propose de remettre d'abord le noyau Fedora par défaut. Répondre `n`.
   - [x] Rien n'est changé, le firmware n'est pas proposé, et le texte dit pourquoi.
3. Recommencer, répondre `c` puis `y`.
   - [x] Bilan sans échec, puis les étapes numérées et « Restart now into the firmware settings? ». Avant de répondre, dans un autre terminal, `sudo grubby --default-kernel` donne un noyau de Fedora (`fc45`).
4. Répondre `y`, cocher « Attempt Secure Boot », puis « Reset ».
   - [x] Fedora démarre. `mokutil --sb-state` : « SecureBoot enabled », `uname -r` sans `cachyos`.
   - [x] `pixodrome-cli plan` commence par « Secure Boot is on » et cite le noyau CachyOS, qui ne peut pas démarrer.
5. Réinstaller le noyau CachyOS, comme le ferait une mise à jour : `sudo dnf reinstall -y kernel-cachyos-lto-core`, puis redémarrer.
   - [x] C'est encore le noyau Fedora qui démarre.

### I. `45-kde-secure-boot` : l'ordre des clés NVIDIA

La fausse carte ne dure que jusqu'au redémarrage : relancer `card` après chacun. Cet essai montre l'ordre des étapes et l'écran MOK. **Le pilote reste « non vérifié »** : sans vraie carte, rien ne dit qu'il affiche une image.

1. Remettre la machine à neuf, puis désactiver Secure Boot comme dans l'essai G.
2. Sur l'ordinateur : `tests/vm/machine.sh card 45-kde-secure-boot nvidia`. Dans la machine : `pixodrome-cli apply`, Entrée, `y`. « Performance » et le noyau CachyOS sont installés. Redémarrer, puis relancer `card`.
3. `pixodrome-cli apply`, répondre `c`.
   - [x] Il propose, dans cet ordre, la clé d'Universal Blue, « Protected Games » et le noyau Fedora par défaut, puis annonce la suite : redémarrer, accepter la clé, relancer. Répondre `y`.
   - [x] Le code s'affiche. À la fin, seul le redémarrage **normal** est proposé. Noter le code, répondre `y` deux fois.
4. À l'écran bleu, choisir « Continue boot » : la clé est perdue exprès. Relancer `card`, puis `pixodrome-cli apply` et `c`.
   - [x] Seule la clé est redemandée, avec un nouveau code. Redémarrer.
5. À l'écran bleu : « Enroll MOK », « Continue », « Yes », le code, « Reboot ». Relancer `card`, puis `pixodrome-cli apply` et `c`.
   - [x] Plus rien n'est à appliquer : les étapes vers le firmware s'affichent aussitôt. Répondre `y` et cocher « Attempt Secure Boot ».
   - [x] Fedora démarre avec Secure Boot actif, et `modinfo -F signer nvidia` répond « ublue kernel ».

### J. `45-gnome-secure-boot` : Secure Boot activé à la main après CachyOS

Essayé aussi sur `44-kde-secure-boot`. Remettre d'abord la machine à neuf.

1. Désactiver Secure Boot (voir « Le firmware virtuel »). Dans la machine : `sudo dnf upgrade -y`, redémarrer, puis `pixodrome-cli apply`, Entrée, `y`. Redémarrer.
   - [x] `uname -r` contient `cachyos`.
2. Sans Pixodrome : `systemctl reboot --firmware-setup`, cocher « Attempt Secure Boot », puis « Reset ». Ne rien toucher.
   - [x] L'écran affiche « bad shim signature », puis « you need to load the kernel first ».
   - [x] Le menu de démarrage apparaît seul, en moins de trente secondes.
3. Avec les flèches, choisir une ligne sans `cachyos`, puis Entrée.
   - [x] Fedora démarre. `mokutil --sb-state` : « SecureBoot enabled ».
4. `pixodrome-cli plan`.
   - [x] Il dit que Secure Boot refuse le noyau CachyOS, décrit cet écran et ce menu, et donne trois issues : rester sur Fedora, signer CachyOS, désactiver Secure Boot. Il dit comment retirer CachyOS.
   - [x] « Start on the Fedora Kernel by Default » est retenu. Avec `--refuse kernel-fedora-default`, il ne l'est plus.
   - [x] Rien n'invite à passer en Setup Mode sans l'avoir demandé.
5. `pixodrome-cli apply`, Entrée, `y`, puis redémarrer.
   - [x] Fedora démarre seul, sans message d'erreur.
6. `sudo dnf reinstall -y kernel-cachyos-lto-core`, puis redémarrer.
   - [x] C'est encore le noyau Fedora qui démarre.
7. Suite facultative : `pixodrome-cli apply --add kernel-cachyos-lto`, passer en Setup Mode, puis relancer la même commande et redémarrer, comme dans l'essai A.
   - [ ] La question sur l'usage n'est pas posée : `--add` y répond.
   - [ ] Le noyau CachyOS démarre seul, et `mokutil --sb-state` répond « SecureBoot enabled ».

## Le firmware virtuel

Activer ou désactiver Secure Boot (essais G, H, I et J) : « Device Manager », « Secure Boot Configuration », « Attempt Secure Boot », sans toucher aux clés. Vérifié le 26/12/2026 (essais G et H).

Passer en Setup Mode, vérifié le 25/12/2026 avec OVMF (`edk2-ovmf` 20261117-3), au clavier :

1. Dans le menu bleu « Please select boot device » : « EFI Firmware Setup ». S'il n'apparaît pas : `systemctl reboot --firmware-setup`.
2. « Device Manager », « Secure Boot Configuration ».
3. « Secure Boot Mode » : choisir « Custom Mode ».
4. « Custom Secure Boot Options », « PK Options », « Delete Pk », puis `Y`.
5. `Échap` jusqu'au premier écran, puis « Reset ».

Ne pas décocher « Attempt Secure Boot » : Secure Boot se réactive alors seul au redémarrage qui suit l'enrôlement de la clé. Un vrai firmware peut demander de le réactiver à la main : Pixodrome le vérifie quand on le relance, voir l'étape 9 de l'essai A.

## Si quelque chose échoue

Avant `reset`, garder les preuves sur l'ordinateur :

```bash
M=45-gnome-secure-boot
tests/vm/machine.sh ssh root@$M 'cat "$(ls -t /var/log/pixodrome/*.log | head -1)"' > echec.log
tests/vm/machine.sh ssh root@$M 'ausearch -m avc -ts boot' > echec-selinux.log    # refus de SELinux
tests/vm/machine.sh screenshot $M echec.png
```

« unsupported-desktop » pour toute la liste veut dire que l'assistant n'a pas pu lire le bureau de la session : regarder d'abord les refus de SELinux.

## Ce que ces essais ne prouvent pas

- Une vraie carte graphique : la fausse carte n'existe que dans `/sys`, sans pilote.
- Un vrai firmware et un vrai clavier : ceux-ci sont OVMF et QEMU.
- Les pilotes NVIDIA et Intel, qui restent « non vérifiés ».

Ensuite seulement : l'essai sur le PC AMD du mainteneur, avec son accord ce jour-là.

## Résultats

Essais du mainteneur, sauf mention « par Claude » : touches envoyées à la fenêtre de la machine, dans une vraie session, et captures de son écran. La version de Fedora est le premier nombre du nom de la machine.

Pour les lignes du commit 83a4ca8, le RPM essayé est `pixodrome-0.1.0-0.20261225031957` : le commit indiqué, plus la correction de l'enrôlement de la clé personnelle, validée dans git après les essais. Son catalogue est identique à celui validé.

**Tous les essais, de A à J, ont été faits et réussis** depuis les changements des tickets #54 et #55, au 27/12/2026. La question sur l'usage en Setup Mode (ticket #80) est venue ensuite : ce qu'elle change dans A, B et J n'est pas essayé. « OK » ne vaut que pour le commit indiqué : aucun essai n'a été refait en entier après les petites corrections qui l'ont suivi. Un changement d'une étape vide ses cases, à essayer de nouveau.

| Essai | Date | Commit | Résultat |
|---|---|---|---|
| A | 25/12/2026 |commit 83a4ca82bcb3b0c8a74cd546c957c0357acd9a9e |OK, ancienne version |
| A | 25/12/2026 |commit 0a98986944c846259e8093231323e2a8ef04299a |OK dans l'ensemble. Deux échecs au second passage, `kernel-cachyos-signing` et `cachyos-settings`, réussis en relançant ; deux textes à revoir. Corrigés depuis |
| A | 25/12/2026 |commit 15c595c |`kernel-cachyos-signing` encore noté en échec au second passage, alors que le noyau était signé : `mokutil` montrait à root les clés du démarrage. Corrigé depuis |
| A | 25/12/2026 |commit 9d1e73370af4e19b3215b0e485b3591e91be1276 |OK, essai complet : aucun échec au second passage. Avant le redémarrage, `mokutil` ne montrait toujours pas la clé à root, et le nouveau contrôle la trouvait |
| B |25/12/2026 |commit 83a4ca82bcb3b0c8a74cd546c957c0357acd9a9e |OK, ancienne version |
| B | 25/12/2026 |commit 9d1e73370af4e19b3215b0e485b3591e91be1276 |29 modifications appliquées en un passage, aucun échec. Après le redémarrage : Secure Boot actif, noyau CachyOS signé et démarré |
| C |25/12/2026 |commit 83a4ca82bcb3b0c8a74cd546c957c0357acd9a9e |OK, ancienne version |
| C | 27/12/2026 |commit 3982813 |OK, par Claude : 32 modifications en un passage, aucun échec, noyau CachyOS démarré, extensions actives, plus rien à faire. Lisibilité sur fond clair et sombre confirmée par le mainteneur sur les captures. Deux défauts, corrigés depuis : Secure Boot proposé alors que ce firmware ne l'a pas, et lignes coupées au milieu des mots. Étape 4 essayée avec ces corrections |
| D |25/12/2026 |commit 83a4ca82bcb3b0c8a74cd546c957c0357acd9a9e |OK, ancienne version |
| D | 27/12/2026 |commit 5fcff08 |OK, par Claude. `Ctrl+C` pendant l'installation du noyau CachyOS : 5 modifications appliquées, 22 non commencées, redémarrage déconseillé. Reprise : les 22 seulement, `selawik-fonts` échoue comme prévu, puis réussit seule. Redémarrage refusé deux fois, rappelé par `plan` et `apply`, puis accepté : plus rien à faire, plus de rappel |
| E |25/12/2026 |commit 83a4ca82bcb3b0c8a74cd546c957c0357acd9a9e |OK, ancienne version |
| E | 27/12/2026 |commit 41db419 |OK, par Claude : 23 modifications appliquées et la clé en attente, code accepté, clé enrôlée. Demande perdue avec « Continue boot » : la même commande la refait, avec un nouveau code. À revoir : la création de la clé écrit des lignes de points et de « + », et des restes de codes couleur, comme « [1;34m ». Corrigé depuis, et vérifié dans la même machine remise à neuf |
| F |25/12/2026 |commit 83a4ca82bcb3b0c8a74cd546c957c0357acd9a9e |OK, ancienne version |
| F | 27/12/2026 |commit 41db419 |OK, par Claude, avec `--add extension-manager --add refine` : 36 modifications sans échec, `lact` 0.10.2 seul et actif, aussi après le redémarrage. Les 7 applications Flatpak s'installent avec une ligne par paquet |
| G | 26/12/2026 |commit 9d1e73370af4e19b3215b0e485b3591e91be1276 |OK avec `45-gnome-secure-boot` ; reste `44-kde-secure-boot` |
| G | 27/12/2026 |commit 103fa09 |OK avec `44-kde-secure-boot`, par Claude, firmware compris |
| H | 26/12/2026 |commit 9d1e73370af4e19b3215b0e485b3591e91be1276 |OK avec `45-gnome-secure-boot`. Après `dnf reinstall` du noyau CachyOS, le noyau Fedora démarre toujours, Secure Boot actif |
| H | 27/12/2026 |commit 103fa09 |OK avec `44-kde-secure-boot`, par Claude : 27 modifications sans échec, précaution refusée puis acceptée, Fedora démarre avec Secure Boot actif, même après `dnf reinstall` du noyau CachyOS. À revoir : la barre de progression de Flatpak remplissait l'écran, 96 lignes. Corrigé depuis |
| I | 26/12/2026 |commit 3c81c35 |Trois défauts, corrigés depuis : clé d'Universal Blue notée en échec alors que la demande était enregistrée ; noyau CachyOS remis par défaut en relançant sans redémarrer ; mise à jour de « Protected Games » notée « non vérifiable » |
| I | 26 et 27/12/2026 |commit e33148f |OK. Étape 3 essayée avec la première correction seulement, étapes 4 et 5 avec les trois. Seule la clé est redemandée, avec un nouveau code. Secure Boot actif, noyau Fedora 7.3.11-300 et module `nvidia` 620.85.02 signé « ublue kernel ». Les deux autres corrections n'ont pas été mises à l'épreuve ici : la situation ne s'est pas reproduite |
| J | 26/12/2026 |commit 9d1e73370af4e19b3215b0e485b3591e91be1276 |OK avec `45-gnome-secure-boot`, étape 7 comprise ; reste `44-kde-secure-boot`. Le noyau Fedora démarre seul, même après `dnf reinstall` du noyau CachyOS. Une fois CachyOS signé, il démarre seul, Secure Boot actif |
| J | 27/12/2026 |commit 103fa09, plus `flatpak install --noninteractive` |OK avec `44-kde-secure-boot`, par Claude, étape 7 comprise. Flatpak n'écrit plus qu'une ligne par paquet. Le menu de démarrage est venu seul entre 24 et 27 secondes après la sortie du firmware |
