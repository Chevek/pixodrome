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

**Une machine à la fois**, éteinte puis remise à neuf avant la suivante : cela suffit pour la mémoire et le disque. `reset MACHINE` remet une machine à neuf. `delete` supprime tout à la fin.

## Les essais

Le ticket demande quatre applications complètes. Les six machines ci-dessous couvrent chaque critère une fois.

### A. `45-gnome-secure-boot` : clé personnelle, noyau signé, extensions

1. `pixodrome-cli apply`. Avant de répondre `y` :
   - [x] les commandes et les phrases sont claires ;
   - [x] un avertissement explique que `secure-boot-key` et le noyau CachyOS sont mis de côté.
2. - [x] La fenêtre de mot de passe de GNOME apparaît, une seule fois.
3. - [x] Bilan : aucun échec. Le redémarrage est proposé, pas imposé.
4. Les étapes numérées vers le Setup Mode s'affichent juste avant la question, « Restart now into the firmware settings? ». Répondre `y`, puis les suivre, voir « Le firmware virtuel ». Si la question propose aussi un redémarrage normal, c'est `f` qui ouvre les réglages du firmware.
5. De retour dans la session :
   - [x] les extensions GSConnect et AppIndicator sont actives ;
   - [x] `mokutil --sb-state` parle du Setup Mode.
6. `pixodrome-cli apply` : la clé, le noyau CachyOS et sa signature sont retenus.
   - [x] Bilan sans échec.
   - [ ] Il dit qu'il n'y a rien à faire dans le firmware pour l'instant, et de relancer Pixodrome après le redémarrage. Seul le redémarrage normal est proposé, sans réponse `f`. Répondre `y`.
7. - [x] `mokutil --sb-state` : « SecureBoot enabled ».
   - [x] `uname -r` contient `cachyos`.
8. - [x] `pixodrome-cli plan` : plus rien à faire.
   - [ ] `pixodrome-cli apply` ne demande rien sur Secure Boot.
9. Secure Boot resté inactif : dans le firmware virtuel, « Device Manager », « Secure Boot Configuration », décocher « Attempt Secure Boot », puis démarrer Fedora et lancer `pixodrome-cli apply`.
   - [ ] « Nothing to apply », puis les étapes pour réactiver Secure Boot, sans parler d'échec. Répondre `y`, et recocher « Attempt Secure Boot ».
   - [ ] De retour dans Fedora, `pixodrome-cli apply` ne demande plus rien.

### B. `45-kde-setup-mode` : KDE, clé dès le premier passage

1. - [x] `pixodrome-cli apply` : la fenêtre de mot de passe de KDE apparaît, bilan sans échec.
   - [ ] Seul le redémarrage normal est proposé, sans réponse `f`. Répondre `y`.
2. - [x] Secure Boot actif, noyau `cachyos`, `pixodrome-cli plan` n'a plus rien à faire.
3. - [x] Relire le plan et le bilan sur fond clair, puis sur fond sombre.

### C. `44-gnome-off` : Fedora 44, sans Secure Boot

1. - [x] `pixodrome-cli apply`, bilan sans échec. Redémarrer.
2. - [x] Noyau `cachyos`, extensions actives, plus rien à faire.
3. - [x] Relire le plan et le bilan sur fond clair, puis sur fond sombre.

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
   - [ ] Les deux rappellent le redémarrage attendu, et `apply` le propose de nouveau. Redémarrer.
   - [x] Plus rien à faire.
   - [ ] Plus aucun rappel.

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

## Le firmware virtuel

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

Essais du mainteneur. La version de Fedora est le premier nombre du nom de la machine.

Le RPM essayé est `pixodrome-0.1.0-0.20261225031957` : le commit indiqué, plus la correction de l'enrôlement de la clé personnelle, validée dans git après les essais. Son catalogue est identique à celui validé.

Les cases encore vides viennent de textes changés depuis : elles restent à essayer.

| Essai | Date | Commit | Résultat |
|---|---|---|---|
| A | 25/12/2026 |commit 83a4ca82bcb3b0c8a74cd546c957c0357acd9a9e |OK |
| B |25/12/2026 |commit 83a4ca82bcb3b0c8a74cd546c957c0357acd9a9e |OK |
| C |25/12/2026 |commit 83a4ca82bcb3b0c8a74cd546c957c0357acd9a9e |OK |
| D |25/12/2026 |commit 83a4ca82bcb3b0c8a74cd546c957c0357acd9a9e |OK |
| E |25/12/2026 |commit 83a4ca82bcb3b0c8a74cd546c957c0357acd9a9e |OK |
| F |25/12/2026 |commit 83a4ca82bcb3b0c8a74cd546c957c0357acd9a9e |OK |
