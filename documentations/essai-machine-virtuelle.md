# Essais en machine virtuelle

Guide du ticket #39 : l'application complète, du mot de passe au redémarrage, sur de vraies sessions. À faire **avant** tout essai sur un vrai PC. Les machines ne touchent pas à l'ordinateur : `tests/vm/machine.sh` les crée sans root et n'y installe rien.

## Préparer

Il faut QEMU, le firmware `edk2-ovmf`, `swtpm`, `xorriso` et KVM.

```bash
packaging/build-rpm.sh                      # le RPM du code actuel
tests/vm/machine.sh install 45 gnome        # et 45 kde, 44 gnome, 44 kde
tests/vm/machine.sh list
```

L'installation est automatique et dure quelques minutes. Prévoir environ 10 Go par Fedora neuve, autant par machine essayée, et 6 Go de mémoire par machine ouverte.

Chaque machine a un TPM 2.0 (`swtpm`) et une IOMMU, comme un PC récent. `start MACHINE --no-tpm` ou `--no-iommu` la démarre sans l'un ou l'autre. Vérifié le 27/12/2026 sur un PC AMD, avec Fedora 44 et 45 ; l'IOMMU d'Intel, choisie sur un PC Intel, n'est pas essayée.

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

**Une machine à la fois**, éteinte puis remise à neuf avant la suivante : cela suffit pour la mémoire et le disque. Deux ensemble vont aussi. `start` refuse d'ouvrir une machine s'il reste moins de 8 Go de mémoire disponibles, une fois compté ce que les machines ouvertes peuvent encore prendre ; `--low-memory` l'ouvre quand même. `reset MACHINE` remet une machine à neuf. `delete` supprime tout à la fin.

## Les essais

Le ticket demande quatre applications complètes. Les six premiers essais couvrent chaque critère une fois. Les essais G, H et I viennent du ticket #54 : le changement de Secure Boot, dans les deux sens. L'essai J vient du ticket #55 : Secure Boot activé sans Pixodrome. Les essais K, L, M et N viennent du ticket #81 : l'entrée EAC et son contrôle. L'essai O vient de la relecture finale de la spec #74. L'essai P vient du ticket #93, l'essai Q du ticket #100, les essais R à U du ticket #105.

### A. `45-gnome-secure-boot` : clé personnelle, noyau signé, extensions

Depuis l'ADR 0008, CachyOS ne vient plus d'office avec Secure Boot actif : il faut l'ajouter. À « Keep Secure Boot on, or turn it off? », répondre Entrée.

Depuis le 27/12/2026 aussi, s'il reste quelque chose à faire ou à confirmer, `apply` demande « Remember your choices, to resume them after the restart? » juste avant de proposer le redémarrage. Les étapes ci-dessous ne la citent pas : répondre `n` pour les suivre telles quelles.

Depuis le 27/12/2026, CachyOS ne vient plus d'office en Setup Mode non plus : `pixodrome-cli apply` demande l'usage avant le plan, sauf si `--add` y répond déjà. Ce que cela change dans A, B et J a été essayé le même jour.

1. `pixodrome-cli plan` :
   - [x] il commence par « Secure Boot is on », et ne retient ni le noyau CachyOS, ni `secure-boot-key`.

   Puis `pixodrome-cli apply --add kernel-cachyos-lto`. Avant de répondre `y` :
   - [x] les commandes et les phrases sont claires ;
   - [x] `secure-boot-key` et le noyau CachyOS sont dans « To come later », et non dans « Would not be applied » ; un avertissement explique pourquoi.
2. - [x] La fenêtre de mot de passe de GNOME apparaît, une seule fois.
3. - [x] Bilan : aucun échec. Le redémarrage est proposé, pas imposé.
4. - [x] Les étapes disent de relancer la même commande, ou de choisir « CachyOS » au retour, et que ce passage enregistrera la clé, puis appliquera le noyau CachyOS.

   Elles s'affichent juste avant la question, « Restart now into the firmware settings? ». Répondre `y`, puis les suivre, voir « Le firmware virtuel ». Si la question propose aussi un redémarrage normal, c'est `f` qui ouvre les réglages du firmware.
5. De retour dans la session :
   - [x] les extensions GSConnect et AppIndicator sont actives ;
   - [x] `mokutil --sb-state` parle du Setup Mode.
6. `pixodrome-cli apply`, sans option :
   - [x] avant le plan, « What do you want to do with this computer? » propose `p`, `c` ou Entrée. Répondre `c`.
   - [x] La clé, le noyau CachyOS et sa signature sont retenus. Bilan sans échec.
   - [x] Il dit qu'il n'y a rien à faire dans le firmware pour l'instant, et de relancer Pixodrome après le redémarrage. Seul le redémarrage normal est proposé, sans réponse `f`. Répondre `y`.
7. - [x] `mokutil --sb-state` : « SecureBoot enabled ».
   - [x] `uname -r` contient `cachyos`.
8. - [x] `pixodrome-cli plan` : plus rien à faire.
   - [x] `pixodrome-cli apply` : à « Keep Secure Boot on, or turn it off? », Entrée. « Nothing to apply », sans étape dans le firmware.
9. Secure Boot resté inactif : dans le firmware virtuel, « Device Manager », « Secure Boot Configuration », décocher « Attempt Secure Boot », puis démarrer Fedora et lancer `pixodrome-cli apply`.
   - [x] « Nothing to apply », puis les étapes pour réactiver Secure Boot, sans parler d'échec. Répondre `y`, et recocher « Attempt Secure Boot ».
   - [x] De retour dans Fedora, `pixodrome-cli apply`, Entrée à la même question : plus rien à faire.

### B. `45-kde-setup-mode` : KDE, clé dès le premier passage

1. `pixodrome-cli apply`, Entrée à la question sur l'usage :
   - [x] le plan ne retient ni `secure-boot-key`, ni le noyau CachyOS. Répondre `n`.
2. Relancer `pixodrome-cli apply`, répondre `c`.
   - [x] La fenêtre de mot de passe de KDE apparaît, bilan sans échec.
   - [x] Seul le redémarrage normal est proposé, sans réponse `f`. Répondre `y`.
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
   - [x] La question sur l'usage n'est pas posée : `--add` y répond.
   - [x] Le noyau CachyOS démarre seul, et `mokutil --sb-state` répond « SecureBoot enabled ».

### K. `45-gnome-secure-boot` : jeux protégés, du Setup Mode à l'entrée EAC

1. Copier le certificat PK, puis passer en Setup Mode (voir « Le firmware virtuel »).
2. `pixodrome-cli apply`, répondre `p`.
   - [x] Bilan sans échec, `eac-boot-entry` appliqué. Ni clé personnelle, ni `sbctl`, ni noyau CachyOS.
   - [x] Le texte dit de restaurer les clés d'usine. Répondre `f` : les réglages du firmware s'ouvrent.
3. Remettre la clé PK, puis démarrer sans rien toucher.
   - [x] L'entrée habituelle démarre, `mokutil --sb-state` : « SecureBoot enabled ».
   - [x] `pixodrome-cli eac` dit que ce n'est pas l'entrée EAC, 5 conditions manquent, code 9.
4. Redémarrer et choisir « Fedora (Easy Anti-Cheat) », la dernière ligne avant « UEFI Firmware Settings ».
   - [x] Elle démarre. `pixodrome-cli eac` : les 15 conditions sont remplies, code 0.
5. Comparer chaque ligne du contrôle avec l'état réel, lu séparément en root : `mokutil`, `pesign -S`, `tpm2` dans `/sys/class/tpm`, `/proc/cmdline`, `/sys/kernel/security`, `/sys/class/iommu`, `modinfo -F signer`.
   - [x] Tout concorde, sur les deux entrées.
6. Éteindre, puis `start` avec `--no-tpm`, et de même avec `--no-iommu`.
   - [x] Le contrôle nomme ce qui manque, code 9, et le plan écarte `eac-boot-entry` pour cette raison.

### L. La même machine : options contraires

1. `sudo grubby --update-kernel=ALL --args=iommu=pt`, puis redémarrer sur l'entrée EAC.
   - [x] `grubby` a modifié cette entrée aussi. Le contrôle nomme `iommu=pt` et la commande qui refait l'entrée.
2. Lancer cette commande, puis redémarrer sur l'entrée EAC.
   - [x] Les 15 conditions sont remplies. Les entrées habituelles gardent `iommu=pt`.
3. Même départ, mais retirer puis réinstaller un noyau avec DNF au lieu de lancer la commande.
   - [x] L'entrée EAC est refaite sans `iommu=pt`.
4. `sudo grubby --update-kernel=ALL --args=amd_iommu=off`, puis retirer et réinstaller un noyau avec DNF.
   - [x] DNF réussit, l'entrée EAC est retirée, et le message nomme l'option.
5. **Éteindre** la machine, puis la démarrer. Un redémarrage à chaud s'est arrêté une fois sur un écran noir, sans cause établie.
   - [x] L'IOMMU est inactive. Le contrôle nomme `amd_iommu=off` et dit que l'ordinateur a une IOMMU, code 9.
   - [x] `pixodrome-cli apply` échoue sur `eac-boot-entry`, en nommant l'option.
6. Lancer la commande `grubby --remove-args` conseillée, puis `pixodrome-cli apply`, et redémarrer sur l'entrée EAC.
   - [x] Les 15 conditions sont remplies.

### M. `44-gnome-secure-boot` : l'entrée EAC sur Fedora 44

1. `pixodrome-cli apply`, Entrée, `y`, puis `pixodrome-cli eac` sur l'entrée habituelle et sur l'entrée EAC.
   - [x] 5 conditions manquent, code 9 ; puis les 15 sont remplies, code 0. Tout concorde avec l'état réel, lu comme dans l'essai K.

### N. `45-gnome-secure-boot` : NVIDIA et une clé MOK inconnue, en Setup Mode

La fausse carte ne dure que jusqu'au redémarrage : relancer `card` après chacun.

1. Installer `akmods`, créer sa clé (`kmodgenca -a`), l'enrôler (`mokutil --import`, puis l'écran MOK). Copier le certificat PK, passer en Setup Mode, puis lancer `card … nvidia`.
2. `pixodrome-cli apply`, répondre `p`.
   - [x] La question annonce les deux passages. Le plan retient « Protected Games », la clé d'Universal Blue et le retrait de celle d'`akmods`, pas encore l'entrée EAC.
   - [x] Bilan sans échec, un code, les gestes à faire à l'écran MOK, et le redémarrage normal seulement.
3. Suivre ces gestes à la lettre : « Enroll MOK », puis « Delete MOK », puis « Reboot ».
   - [x] L'écran MOK s'ouvre en Setup Mode et suit les étapes affichées. La clé d'`akmods` n'est plus là, celle d'Universal Blue y est.
4. Relancer `card`, puis `pixodrome-cli apply` et `p`.
   - [x] Seule l'entrée EAC est retenue. Ensuite, les clés d'usine à restaurer.
5. Remettre la clé PK et redémarrer.
   - [x] Secure Boot est actif, la clé d'Universal Blue est toujours enrôlée, et le noyau accepte de charger le module `nvidia`, qui s'arrête faute de vraie carte.
   - [ ] L'entrée EAC de cette machine démarre avec ce pilote. Essayé seulement sans le pilote, sur une machine neuve où la clé d'Universal Blue était enrôlée à la main : les 15 conditions sont remplies.

### O. `44-gnome-secure-boot` et `45-gnome-secure-boot` : options de TuneD, entrée abîmée par `grubby`

1. Créer un profil dans `/etc/tuned/profiles/`, avec `include=balanced` et `cmdline=+skew_tick=1`, le mettre en face de `balanced` dans `/etc/tuned/ppd.conf`, puis `sudo tuned-adm profile` et son nom. Appliquer `eac-boot-entry`.
2. Ajouter `iommu=pt` au profil, l'appliquer de nouveau, et démarrer sur l'entrée EAC.
   - [x] Le contrôle nomme `iommu=pt`, dit qu'il vient de TuneD, et donne la commande qui refait l'entrée.
3. Lancer cette commande, puis redémarrer sur l'entrée EAC.
   - [x] Elle démarre, avec `skew_tick=1` et sans `iommu=pt`. Les 15 conditions sont remplies.
4. Remplacer `iommu=pt` par `intel_iommu=off` dans le profil, l'appliquer, et redémarrer sur l'entrée habituelle.
   - [x] Le contrôle ne parle pas de `grubby` pour cette option. Refaire l'entrée échoue, avec le même conseil, et le plan aussi le donne.
5. Suivre ce conseil, refaire l'entrée, puis démarrer dessus.
   - [x] Les 15 conditions sont remplies.
6. `sudo grubby --update-kernel=ALL --args=intel_iommu=off`, puis démarrer sur l'entrée EAC.
   - [x] `intel_iommu=on` n'y est plus. Le contrôle dit que c'est peut-être l'entrée EAC, et donne les deux commandes, dans l'ordre.
7. Lancer la première seulement, et redémarrer sur l'entrée ; puis la seconde, et redémarrer.
   - [x] Une condition manque encore et le contrôle redonne la seconde commande, puis les 15 sont remplies.

### P. `45-gnome-secure-boot`, `45-kde-secure-boot` et `44-gnome-secure-boot` : redémarrer par le bureau

Pour aller vite, remplacer dans la machine `/usr/share/pixodrome/modifications.toml` par un catalogue d'une seule modification sans danger, avec `takes_effect = "restart"`. Ouvrir LibreOffice Writer (GNOME) ou KWrite (KDE), y taper un texte et ne pas l'enregistrer.

1. `pixodrome-cli apply`, `c`, puis accepter de redémarrer dans le firmware :
   - [x] GNOME nomme LibreOffice et son document non enregistré ; KWrite demande d'enregistrer.
   - [x] Annuler, dans la fenêtre de GNOME ou dans la **notification** de KDE : « Not restarted: it was cancelled in… », sans parler d'échec.
   - [x] `busctl get-property org.freedesktop.login1 /org/freedesktop/login1 org.freedesktop.login1.Manager RebootToFirmwareSetup` : `b false`.
2. - [x] Appliquer, puis accepter le redémarrage normal et ne plus répondre : GNOME redémarre après une minute, KDE après deux.
3. - [x] De nouveau vers le firmware, en acceptant. Sous KDE, enregistrer le document dans KWrite, puis fermer Konsole : le document est sur le disque, et le menu du firmware s'ouvre.
4. - [x] Avec des mises à jour en attente, les installer d'abord. Annuler dans GNOME : le texte dit qu'elles restent prêtes, et `/system-update` est toujours là. Accepter dans KDE : elles sont installées au redémarrage.
5. - [x] `DBUS_SESSION_BUS_ADDRESS=unix:path=/nope pixodrome-cli apply`, vers le firmware : `systemctl` prend le relais.

### Q. `44-kde-off` et `45-kde-off` : Discover a déjà programmé sa mise à jour

Même catalogue réduit que pour l'essai P. Pour avoir des mises à jour à volonté : un dépôt local dans la machine, avec deux petits paquets installés, puis une version plus récente du premier.

1. Dans Discover, « Tout mettre à jour ». Publier ensuite la nouvelle version du second paquet. `pixodrome-cli apply` :
   - [x] avant toute recherche et tout mot de passe, il dit que Discover a déjà programmé une mise à jour, et propose de redémarrer pour elle.
   - [x] Répondre `n` : rien n'est changé, l'application est bloquée avec l'explication, et `/system-update` désigne toujours PackageKit.
   - [x] Avec `--yes` : code 10, sans question.
2. Relancer, accepter, garder les choix, fermer Konsole.
   - [x] La mise à jour de Discover est installée au redémarrage.
3. `pixodrome-cli apply --resume` :
   - [x] il trouve ce que Discover n'avait pas, même si c'est la première recherche de cet utilisateur, et le prépare.
   - [x] Accepter : notre mise à jour est installée au redémarrage, puis l'application se fait.
4. À la question « Restart now to install them? », ouvrir Discover, « Tout mettre à jour », puis répondre `y`.
   - [x] « The updates failed: the next restart would not install them. » La mise à jour de Discover reste programmée, et rien de la nôtre ne reste.

### R. `44-gnome-off`, `44-kde-off`, `45-gnome-off` et `45-kde-off` : mise à jour, redémarrage, reprise

Une Fedora neuve est à jour : la vieillir d'abord. En root, démarrer sur le noyau du dépôt `fedora` (`grubby --set-default`), retirer le plus récent (`dnf remove --no-autoremove`), puis `dnf --repo=fedora downgrade` de quelques paquets, dont Firefox. Un dépôt local, avec un petit paquet dont `%pre` échoue tant que `/fails` existe, donne l'échec de l'étape 4. GNOME verrouille l'écran après cinq minutes : `gsettings set org.gnome.desktop.session idle-delay 0`.

1. `pixodrome-cli apply --refuse coding-fonts --refuse warehouse`, avec le vrai catalogue :
   - [x] les mises à jour sont exigées avant l'application, avec leur taille. Répondre `y`, puis le mot de passe.
   - [x] À la fin, `y`, garder les choix, puis confirmer dans la fenêtre du bureau.
2. - [x] La mise à jour s'installe, l'ordinateur redémarre seul une seconde fois, avec le nouveau noyau.
3. Ouvrir Ptyxis ou Konsole.
   - [x] « Pixodrome can continue: pixodrome-cli apply --resume (or --forget to give up) ».
   - [x] `pixodrome-cli apply --resume` dit que les mises à jour sont installées, garde les deux refus, puis applique tout sans échec.
   - [x] Après le redémarrage, le noyau CachyOS démarre et le rappel ne s'affiche plus.
4. Échec au redémarrage : `touch /fails` avant de redémarrer.
   - [x] `--resume` dit que la mise à jour a échoué **pendant le redémarrage**, nomme le paquet en cause, et exige de recommencer.
   - [x] Retirer `/fails`, accepter : la mise à jour réussit, puis l'application se fait.

### S. `45-kde-off` : Discover d'abord, puis la nôtre, jusqu'au bout

Machine vieillie comme pour l'essai R. Avec le vrai catalogue et de vraies mises à jour, noyau compris.

1. Dans Discover, « Tout mettre à jour », puis publier une version plus récente du petit paquet. `pixodrome-cli apply` :
   - [x] il laisse passer d'abord la mise à jour de Discover, qui s'installe au redémarrage. Le rappel s'affiche.
2. - [x] `--resume` prépare ce qui reste. Échec provoqué, puis nouvel essai réussi, comme à l'étape 4 de R.
3. - [x] `--resume` applique tout, sans échec.

### T. `45-gnome-off` : pilote NVIDIA de Terra, module construit d'avance

Avec la fausse carte (`card … nvidia`, à relancer après chaque redémarrage). Machine vieillie comme pour R, puis pilote de Terra plus ancien, fait comme dans `tests/containers/nvidia-update.sh`.

1. `pixodrome-cli apply`, et `Ctrl+C` pendant la compilation :
   - [x] elle s'arrête en quelques secondes, avec ses compilateurs. `/tmp` est vide (`PrivateTmp`), les en-têtes du noyau à venir sont retirés, rien n'est programmé.
2. Relancer, aller au bout, redémarrer.
   - [x] Le module du nouveau pilote est là pour les deux noyaux dès le premier démarrage. `akmods` ne construit rien : moins d'une seconde.
   - [x] `--resume` applique le reste, dont le noyau CachyOS, qui démarre avec son module.
3. Retirer le module du noyau en cours : `sudo dnf remove "kmod-nvidia-$(uname -r)*"`, sans redémarrer, car `akmods` le referait au démarrage. `pixodrome-cli apply` :
   - [x] il dit que le module manque, nomme les noyaux qui l'ont, et ne retient que la réparation, sans exiger de mise à jour.
   - [x] Le module est refait. Après le redémarrage, le reste du plan est de nouveau proposé.

### U. `44-gnome-off` : noyau retenu, Flatpak, connexion limitée, batterie

1. Même départ que T, avec les en-têtes du nouveau noyau abîmés exprès, comme dans le cas `current-held` du même script. `pixodrome-cli apply` :
   - [x] la compilation échoue pour le nouveau noyau : il est retenu, le texte dit pourquoi, et le reste se met à jour avec le nouveau pilote.
   - [x] L'ordinateur redémarre sur le noyau qui reste, avec son module.
   - [x] `--resume` rappelle ce qui est retenu, n'exige aucune mise à jour, et applique tout. Le noyau retenu n'arrive pas pendant l'application.
2. Réparer la cause et publier une autre mise à jour. Revenir à un ancien commit d'une application Flatpak du système et d'une autre de l'utilisateur, `nmcli connection modify … connection.metered yes`, puis `modprobe test_power` avec `ac_online` et `usb_online` à `off`. Pour ne pas attendre 24 heures, déplacer `/var/lib/pixodrome/update.json`.
   - [x] Il annonce les Flatpak, puis demande une seconde fois à cause de la connexion limitée.
   - [x] Les deux Flatpak sont mis à jour, le noyau retenu est construit cette fois, et la batterie est signalée avant le redémarrage.
   - [x] Le nouveau noyau est là au redémarrage, avec son module.

## Le firmware virtuel

Activer ou désactiver Secure Boot (essais G, H, I et J) : « Device Manager », « Secure Boot Configuration », « Attempt Secure Boot », sans toucher aux clés. Vérifié le 26/12/2026 (essais G et H).

Passer en Setup Mode, vérifié le 25/12/2026 avec OVMF (`edk2-ovmf` 20261117-3), au clavier :

1. Dans le menu bleu « Please select boot device » : « EFI Firmware Setup ». S'il n'apparaît pas : `systemctl reboot --firmware-setup`.
2. « Device Manager », « Secure Boot Configuration ».
3. « Secure Boot Mode » : choisir « Custom Mode ».
4. « Custom Secure Boot Options », « PK Options », « Delete Pk », puis `Y`.
5. `Échap` jusqu'au premier écran, puis « Reset ».

Revenir aux clés d'usine, vérifié le 27/12/2026. **Ne pas utiliser « Reset Secure Boot Keys »** : ce firmware n'a pas de clés d'usine en réserve, et cette commande efface PK, KEK, db et dbx sans rien remettre. Il faut donc copier le certificat PK **avant** de l'effacer, en root dans la machine :

```bash
tail -c +49 /sys/firmware/efi/efivars/PK-8be4df61-93ca-11d2-aa0d-00e098032b8c > /boot/efi/PK.cer
```

Puis, dans « Secure Boot Configuration » : « Custom Mode », « Custom Secure Boot Options », « PK Options », « Enroll PK », « Enroll PK Using File », le volume, `PK.cer`, « Commit Changes and Exit ». `Échap` jusqu'au premier écran, puis « Reset ». Secure Boot est de nouveau actif, avec les mêmes certificats. Seul l'identifiant du propriétaire de PK diffère, donc le PCR 7 aussi.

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

### Démarrages figés, corrigés le 28/12/2026 (ticket #109)

Jusqu'au 28/12/2026, ces machines se figeaient parfois au démarrage. Cause établie sur une machine figée, avec un accès par une autre console :

1. `systemd` interroge le terminal du démarrage, par exemple sur sa taille, et le terminal répond.
2. Plymouth, prévenu que des caractères arrivent, les lit sans délai limite. Si `systemd` les a déjà lus, il attend sans fin.
3. Plymouth détourne `/dev/console` vers lui. Il ne la vide plus : `systemd` se bloque en y écrivant, et tout s'arrête.

Preuve : `plymouthd` est arrêté dans `n_tty_read` sur `/dev/ttyS0`, le processus 1 dans `n_tty_write`, et un seul caractère envoyé à ce terminal réveille la machine, dix minutes après. Le défaut est connu de Plymouth, et sa correction n'était pas encore acceptée à cette date ([MR 523](https://gitlab.freedesktop.org/plymouth/plymouth/-/merge_requests/523)). Pixodrome n'y est pour rien : ces machines étaient des Fedora neuves.

L'installateur en était la cause ici : il recopie son `console=ttyS0` dans le système installé, règle GRUB de même, et n'ajoute pas `rhgb quiet`. QEMU répond sur ce port comme un vrai terminal. `machine.sh update`, appelé par `install`, donne maintenant à ces machines le démarrage d'une Fedora installée normalement. Pour une machine de base plus ancienne : la remettre à neuf, puis `tests/vm/machine.sh update 45 kde`.

Démarrages comptés le 28/12/2026, `machine.sh start --hidden` avec 3 Go par machine, Fedora 44 et 45, noyaux 7.3.11-200 et 7.3.11-300 :

| Démarrage | Démarrages | Figés |
|---|---|---|
| Ancien : `console=ttyS0`, sans `rhgb quiet` | 67 | 5 |
| Ancien, avec `-serial null` : QEMU ne répond plus | 40 | 0 |
| Sans `console=ttyS0`, ni `rhgb quiet` | 84 | 0 |
| Corrigé : `rhgb quiet`, sans `console=ttyS0` | 278 | 0 |

Les 278 comptent 196 démarrages des quatre machines de base refaites par `machine.sh update`. Sans `console=ttyS0` ni `rhgb quiet`, mais avec une console de secours sur `hvc0`, trois blocages de plus sont venus sur Fedora 44 ; pour celui qui a été examiné, Plymouth attendait sur `/dev/tty1`. Cette console peut en être la cause.

- L'écran figé sur « Booting » ne disait rien : avec `console=ttyS0`, il reste ainsi pendant tout démarrage, réussi ou non.
- Machine figée au démarrage malgré cela : appuyer sur une touche dans sa fenêtre (`machine.sh key MACHINE a`). Si elle repart, c'est ce défaut.
- Sur un vrai PC, avec `rhgb quiet` et sans port série, Plymouth ne lit pas ce terminal [lu dans les sources, 24.004.60 et 26.134.222] : le risque semble très faible, mais il n'est pas exclu.
- Le premier démarrage arrêté **avant** le noyau, noté à l'essai O, n'est pas expliqué. Il n'est pas revenu.

## Ce que ces essais ne prouvent pas

- Qu'un jeu protégé démarre : seules les conditions connues sont contrôlées.
- Une vraie carte graphique : la fausse carte n'existe que dans `/sys`, sans pilote.
- Un vrai firmware et un vrai clavier : ceux-ci sont OVMF et QEMU.
- Les pilotes NVIDIA et Intel, qui restent « non vérifiés ».

**Non vérifié, demande une vraie carte NVIDIA** (essais T et U) :

- le module construit avant le redémarrage se charge, et la carte affiche une image dès le premier démarrage ;
- sans module, l'affichage se rabat sur nouveau et la session s'ouvre, pour lancer la réparation ;
- après la réparation, ou avec un noyau retenu, la carte fonctionne avec le nouveau pilote ;
- le pilote 580 : essayé en conteneur seulement, pas en machine virtuelle ;
- tout cela avec Secure Boot actif, où la clé d'`akmods` signe ces modules.

Non essayé non plus : une vraie batterie et un vrai partage de connexion (simulés dans U), une mise à jour de firmware sur un vrai appareil.

Ensuite seulement : l'essai sur le PC AMD du mainteneur, avec son accord ce jour-là.

## Résultats

Essais du mainteneur, sauf mention « par Claude » : touches envoyées à la fenêtre de la machine, dans une vraie session, et captures de son écran. La version de Fedora est le premier nombre du nom de la machine.

Pour les lignes du commit 83a4ca8, le RPM essayé est `pixodrome-0.1.0-0.20261225031957` : le commit indiqué, plus la correction de l'enrôlement de la clé personnelle, validée dans git après les essais. Son catalogue est identique à celui validé.

**Tous les essais, de A à J, ont été faits et réussis** depuis les changements des tickets #54 et #55, au 27/12/2026. La question sur l'usage en Setup Mode (ticket #80) est venue ensuite : ce qu'elle change dans A, B et J a été essayé le 27/12/2026. Les essais K à N aussi, sauf la case vide de N. « OK » ne vaut que pour le commit indiqué : aucun essai n'a été refait en entier après les petites corrections qui l'ont suivi. Un changement d'une étape vide ses cases, à essayer de nouveau.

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
| A | 27/12/2026 |commit a6ded5c |Étapes 4, 6 et 7 OK, par Claude : clé, noyau CachyOS 7.4.0-5 et signature en un passage, aucun échec. L'entrée EAC remplit aussi les 15 conditions avec la clé personnelle dans « db », et le contrôle le signale |
| B | 27/12/2026 |commit a6ded5c |Étapes 1 à 3 OK, par Claude : 30 modifications avec `c`, aucun échec, noyau CachyOS démarré avec Secure Boot actif |
| K | 27/12/2026 |commit d890391 |Échec, par Claude : l'entrée EAC ne démarrait pas. GRUB s'arrête à la première ligne vide d'une entrée, et les options venaient après. Elle était aussi en tête du menu. Corrigés depuis |
| K | 27/12/2026 |commit a6ded5c |OK, par Claude, noyau 7.3.11-300 : 28 modifications sans échec, puis l'entrée refaite par le RPM corrigé |
| L | 27/12/2026 |commit a6ded5c |OK, par Claude, étapes 3 à 6. À l'étape 1, le contrôle disait que l'entrée EAC laissait l'option de côté, sans issue. Corrigé depuis |
| L | 27/12/2026 |commit 01c2ecd |Étapes 1 et 2 OK, par Claude |
| M | 27/12/2026 |commit a6ded5c |OK, par Claude, noyau 7.3.11-200 : 28 modifications sans échec |
| J | 27/12/2026 |commit d5749da |Étapes 1 à 3 et 7 OK avec `45-gnome-secure-boot`, par Claude. À l'étape 1, sans `dnf upgrade` |
| N | 27/12/2026 |commit d5749da |OK, par Claude, sauf la case vide : pilote 620.85.02 signé « ublue kernel » |
| O | 27/12/2026 |branche `review-fixes`, avant son premier commit |OK sur Fedora 44 et 45, par Claude, noyaux 7.3.11-200 et 7.3.11-300, `tuned` 2.29.0-1. L'entrée est posée avec le script du RPM, pas avec `apply`. Sur Fedora 45, un redémarrage à chaud sur l'entrée habituelle s'est arrêté une fois sur « Booting », avant le noyau, sans cause établie ; elle a démarré après extinction |
| P | 27/12/2026 |branche `spec-89-ticket-93`, avant sa fusion |OK, par Claude. Étapes 1 à 3 sur Fedora 45, GNOME et KDE ; étape 4 en annulant dans GNOME et en acceptant dans KDE ; étape 5 sous GNOME seulement. Sur Fedora 44, GNOME seulement, sans document ouvert : annulation, puis firmware. KDE sur Fedora 44 essayé ensuite, le 28/12/2026. Un premier démarrage de `45-kde-secure-boot` arrêté sur « Booting », réussi en relançant la machine |
| Q | 28/12/2026 |branche `spec-89-ticket-100`, avant sa fusion |OK, par Claude. Étapes 1 et 2 sur Fedora 44 et 45, étape 3 jusqu'à la préparation sur les deux et jusqu'à l'application sur Fedora 45, étape 4 sur Fedora 44. À l'étape 3, la première recherche croyait d'abord le système à jour, à cause des listes de root. Corrigé, puis refait |
| P | 28/12/2026 |branche `spec-89-ticket-105`, avant sa fusion |OK sur Fedora 44 avec KDE, qui manquait, par Claude : étape 1 et 3 avec `44-kde-secure-boot`, étape 2 avec `44-kde-off`. `Ctrl+C` pendant l'attente, puis annulation : `RebootToFirmwareSetup` reste à `b true`. Corrigé depuis, ligne suivante |
| P | 28/12/2026 |branche `spec-89-review-fixes`, avant sa fusion |OK avec `45-kde-secure-boot`, par Claude, pour cette correction seulement. `Ctrl+C` pendant l'attente : `RebootToFirmwareSetup` repasse à `b false`, le texte dit que le bureau peut encore redémarrer, et KDE redémarre en effet après deux minutes, sans ouvrir le firmware. Puis Konsole fermée pendant l'attente : le menu du firmware s'ouvre. Le retour à la ligne du texte est corrigé après cet essai |
| R | 28/12/2026 |branche `spec-89-ticket-105`, avant sa fusion |OK, par Claude, sur les quatre machines, `dnf5` 5.4.10.0-1 : 31 modifications avec GNOME, 26 avec KDE, aucun échec. Noyaux 6.19.10-300 vers 7.3.11-200 (Fedora 44), 7.2.11-300 vers 7.3.11-300 (Fedora 45), puis CachyOS 7.4.0-5. Sur `45-gnome-off`, faite avec T ; sur `45-kde-off`, avec S. Étape 4 sur `44-gnome-off` et `45-kde-off`. Défaut trouvé : le texte ne montrait que la fin du journal, et pas le paquet en cause. Corrigé, puis revu sur `45-kde-off`, dont le journal est en français ; simplifié ensuite, et essayé en conteneur |
| S | 28/12/2026 |branche `spec-89-ticket-105`, avant sa fusion |OK, par Claude |
| T | 28/12/2026 |branche `spec-89-ticket-105`, avant sa fusion |OK, par Claude : pilote 620.73.04 vers 620.85.02. Arrêt en huit secondes au plus, 279 Mo dans `/tmp` avant, 8 Ko après. `akmods.service` : 477 ms au premier démarrage |
| U | 28/12/2026 |branche `spec-89-ticket-105`, avant sa fusion |OK, par Claude : noyau 7.3.11-200 retenu, puis construit et installé à la mise à jour suivante. 33 modifications appliquées avec le noyau retenu, aucun échec |
