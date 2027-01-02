# Machines virtuelles

Comment créer, ouvrir et piloter une vraie session de Fedora 44 ou 45, GNOME ou KDE, pour y essayer Pixodrome. À lire avant tout essai en machine virtuelle. Quel essai faire, avec ses étapes : [`documentations/essai-machine-virtuelle.md`](../../documentations/essai-machine-virtuelle.md). Si un conteneur suffit : [`tests/containers/README.md`](../containers/README.md).

`tests/vm/machine.sh` fait tout, sans root et sans rien installer sur l'ordinateur. Son en-tête donne chaque commande et chaque option.

## Lancer une machine

Il faut KVM, QEMU, `edk2-ovmf`, `swtpm` et `xorriso`, et `tmux` pour le terminal par SSH.

```bash
packaging/build-rpm.sh                                # le RPM du code actuel, changements non validés compris
tests/vm/machine.sh list                              # ce qui existe déjà
tests/vm/machine.sh install 45 gnome                  # une seule fois par Fedora ; ensuite : update 45 gnome
tests/vm/machine.sh start 45-gnome-secure-boot        # ouvre la fenêtre ; --hidden : sans fenêtre
tests/vm/machine.sh pixodrome 45-gnome-secure-boot    # une fois démarrée : installe le dernier RPM construit
```

- **Nom d'une machine** : `VERSION-BUREAU-FIRMWARE`. Le firmware est `secure-boot` (actif, clés de Microsoft), `setup-mode` (aucune clé) ou `off` (sans Secure Boot du tout).
- **Mémoire** : 6 Go par machine ouverte. `start` refuse s'il resterait moins de 8 Go disponibles, une fois compté ce que les machines ouvertes peuvent encore prendre. Éteindre d'abord une autre machine ; `--low-memory` ouvre quand même.
- **Disque** : environ 10 Go par Fedora neuve, et autant par machine où Pixodrome est appliqué.
- **Mettre à jour la Fedora neuve avant un essai** : `update 45 gnome`. Sinon Pixodrome exige d'abord les mises à jour. La commande refuse tant qu'une machine en dépend : `reset` d'abord chacune.
- **Éteindre** : `tests/vm/machine.sh ssh root@MACHINE systemctl poweroff`. Puis `reset MACHINE` la remet à neuf, TPM compris. `delete` supprime tout, Fedora neuves comprises.
- **TPM 2.0 et IOMMU** : toujours là. `start` avec `--no-tpm` ou `--no-iommu` en retire un jusqu'à l'extinction.

## Piloter la session

Utilisateur `test`, mot de passe `pixodrome`. Pour essayer Pixodrome dans GNOME ou KDE, le lancer dans **un terminal de la session**, avec `terminal`. `ssh` prépare la machine et lit son état ; y lancer Pixodrome essaie autre chose : [ce que cela change](#par-ssh-ou-depuis-une-console).

```bash
m=45-kde-off
tests/vm/machine.sh login $m                                  # après start ou un redémarrage : attend, puis ouvre la session
tests/vm/machine.sh terminal $m 'pixodrome-cli plan'          # montre ici ce qu'il écrit, et finit avec son code
tests/vm/machine.sh terminal-open $m 'pixodrome-cli apply'    # une commande qui pose des questions : rend la main aussitôt
tests/vm/machine.sh terminal-read $m '\[y/N\] *$' 90          # attend la question, puis montre ce qui est nouveau
tests/vm/machine.sh type $m $'y\n'                            # la réponse, ou le mot de passe, puis Entrée
tests/vm/machine.sh terminal-read $m 'ended with code' 600    # attend la fin, avec son code
tests/vm/machine.sh screenshot $m écran.png
tests/vm/machine.sh click $m 640 387                          # aux coordonnées de la capture
```

- `terminal-read` ne cherche que dans ce qui est écrit depuis la lecture précédente : une ancienne réponse n'est jamais prise pour la nouvelle. Un texte qui ne vient pas n'est pas compté comme lu.
- Regarder une capture avant de taper un mot de passe, ou si une autre fenêtre a pu prendre le clavier : `terminal-read` ne voit que le terminal.
- La fenêtre du terminal reste ouverte après la commande. Un redémarrage de la machine la coupe : ce qui était écrit reste dans `~/.trial/output`.
- `wait` attend l'écran de connexion sans ouvrir la session.
- `key` nomme des **places** d'un clavier américain : sur un clavier français, `ctrl-q` donne Ctrl+A. `type` trouve seul les touches de chaque caractère.
- Ne rien taper dans la fenêtre pendant qu'un agent la pilote. `Ctrl+Alt+G` rend la souris et le clavier à l'ordinateur.
- Écran plus grand, à taper dans la session : `kscreen-doctor output.1.mode.1920x1080@60` (KDE), `gdctl set -LpM Virtual-1 -m 1920x1080@60.000` (GNOME).
- Ne pas cliquer par l'accessibilité (AT-SPI) : GNOME Software 50.4 s'est arrêté net.
- Sous GNOME, la vue d'ensemble s'affiche à l'ouverture de la session et reçoit les touches. `login` la ferme ; si vous ouvrez la session autrement, taper deux fois Échap.
- Après une réponse `y` au redémarrage sous GNOME, ne rien taper pendant une minute : Échap ou Entrée l'annulent.
- GNOME verrouille l'écran après cinq minutes : `gsettings set org.gnome.desktop.session idle-delay 0`.

## Par SSH, ou depuis une console

Pixodrome y fonctionne aussi. Essai complet : [AE](../../documentations/essai-machine-virtuelle.md#ae-console-ssh-et-xfce).

| | Dans un terminal de GNOME ou de KDE | Par `ssh`, ou dans une console |
|---|---|---|
| Modifications de bureau | celles de la session | celles du bureau installé ; aucune si les deux le sont |
| Mot de passe de `pkexec` | dans une fenêtre | dans le terminal |
| Redémarrage | par le bureau | par le bureau si `test` l'a ouvert sur la machine, sur l'écran de celle-ci ; sinon `systemctl reboot`, avec un second mot de passe par SSH |
| Écran MOK, réglages du firmware | rien de plus | par SSH : avertissement et question, et jamais de redémarrage vers le firmware |

- **SSH** : `machine.sh ssh MACHINE`, sans commande, dans un vrai terminal : `pkexec` y demande le mot de passe. Un agent se sert de `ssh-open`, qui garde ce terminal ouvert d'une commande à l'autre :

  ```bash
  m=45-gnome-secure-boot
  tests/vm/machine.sh ssh-open $m
  tests/vm/machine.sh ssh-type $m $'clear; pixodrome-cli apply\n'
  tests/vm/machine.sh ssh-read $m '\[y/N\]:? *$' 90           # attend cette question, puis montre l'écran
  start=$(tests/vm/machine.sh boot $m)                        # avant d'accepter le redémarrage
  tests/vm/machine.sh ssh-type $m $'y\n'
  tests/vm/machine.sh boot $m $start                          # attend que la machine ait redémarré
  ```

  Commencer par `clear` : sinon `ssh-read` peut trouver le texte attendu dans une réponse précédente. Un redémarrage ferme la connexion ; `ssh-read` montre encore ce qui était écrit, et `ssh-open` en ouvre une autre.
- **Console** : `key MACHINE ctrl-alt-f3`, puis `type` pour le nom et le mot de passe. GNOME ou KDE est sur `tty2`, ou sur la suivante si la session a déjà été fermée : `cat /sys/class/tty/tty0/active` le dit quand il est affiché. Fedora 44 : `/dev/vcs3` donne le texte à root. Fedora 45 utilise `kmscon` : seulement une capture.
- **Refus de SELinux** : `machine.sh selinux MACHINE`. `<no matches>` : aucun depuis le démarrage.

## Le firmware virtuel

**Ouvrir ses réglages** : `systemctl reboot --firmware-setup`, ou « EFI Firmware Setup » dans le menu bleu « Please select boot device ». Tout se fait au clavier, dans « Device Manager », « Secure Boot Configuration ». Pour finir : `Échap` jusqu'au premier écran, puis « Reset ».

**Activer ou désactiver Secure Boot** : `machine.sh secure-boot MACHINE on` ou `off`, une demi-minute, redémarrage et contrôle compris (vérifié le 02/01/2027, Fedora 44 KDE et 45 GNOME, `edk2-ovmf` 20261117-3). À la main : « Attempt Secure Boot », sans toucher aux clés (vérifié le 26/12/2026). Un message apparaît ensuite, parfois en retard : le fermer par une lettre, car Entrée ou Espace peut inverser la case de nouveau (vu le 29/12/2026). Relire la case avant de quitter.

**Passer en Setup Mode** (vérifié le 25/12/2026, `edk2-ovmf` 20261117-3) :

1. Si l'essai doit revenir aux clés d'usine, copier d'abord le certificat PK, en root dans la machine :

   ```bash
   tail -c +49 /sys/firmware/efi/efivars/PK-8be4df61-93ca-11d2-aa0d-00e098032b8c > /boot/efi/PK.cer
   ```

2. « Secure Boot Mode » : « Custom Mode ».
3. « Custom Secure Boot Options », « PK Options », « Delete Pk », puis `Y`.
4. Ne pas décocher « Attempt Secure Boot » : Secure Boot se réactive seul au redémarrage qui suit le retour de PK. Un vrai firmware peut demander de le réactiver à la main.

**Revenir aux clés d'usine** (vérifié le 27/12/2026) : « Custom Mode », « Custom Secure Boot Options », « PK Options », « Enroll PK », « Enroll PK Using File », le volume, `PK.cer` (cinq fois « bas », une capture avant Entrée), « Commit Changes and Exit ». Secure Boot est de nouveau actif, avec les mêmes certificats. Seul le propriétaire de PK diffère, donc le PCR 7 aussi.

**Ne jamais choisir « Reset Secure Boot Keys »** : ce firmware n'a pas de clés d'usine en réserve. La commande efface PK, KEK, db et dbx sans rien remettre.

**À l'écran MOK** (fond bleu, au démarrage) : une touche dans les 10 secondes, puis « Enroll MOK », « Continue », « Yes », le code, « Reboot ». Rien ne s'affiche pendant la frappe. `machine.sh mok MACHINE CODE` attend cet écran, puis fait ces gestes : la lancer juste après le redémarrage. Contrôler le résultat avec `mokutil --list-enrolled`.

## Préparer une situation

| Situation | Comment |
|---|---|
| Carte AMD, NVIDIA ou Intel | `machine.sh card MACHINE amd`, `nvidia` (série actuelle), `nvidia-580` ou `intel`. Fausse carte, sans pilote, perdue à chaque redémarrage : la relancer. Celle d'AMD ne fait pas venir ROCm, qui dépend de ce que dit son pilote. Celle d'Intel suffit pour que DaVinci Resolve soit proposé |
| Des mises à jour en attente, noyau compris | `machine.sh age MACHINE`, une minute : une Fedora neuve est à jour, donc elle reprend le noyau et quelques paquets du dépôt `fedora`, et redémarre |
| Des mises à jour à volonté | `machine.sh local-repository MACHINE`, puis en root dans la machine : `publish pixodrome-one`, ou `pixodrome-two` |
| Une mise à jour qui échoue au redémarrage | Dans ce dépôt : `touch /fails; publish pixodrome-three`. Ce paquet échoue tant que `/fails` existe |
| Un ancien pilote NVIDIA de Terra, ou un noyau pour lequel il ne se compile pas | Comme `tests/containers/nvidia-update.sh`, cas `current-fedora` et `current-held` |
| Un ancien Pixodrome, pour essayer le passage au nouveau | `dnf downgrade ./ANCIEN.rpm` ; `rpm -U` le refuse, car il n'est pas signé |
| Une application courte et sans danger | Remplacer `/usr/share/pixodrome/modifications.toml` par une seule modification, avec `takes_effect = "restart"` |
| Refaire chercher les mises à jour avant 24 heures | Déplacer `/var/lib/pixodrome/update.json` |
| Connexion limitée | `nmcli connection modify NOM connection.metered yes` |
| Sur batterie | `modprobe test_power`, puis ses paramètres `ac_online` et `usb_online` à `off` |
| Une panne de téléchargement | `echo "127.0.0.1 github.com" \| sudo tee -a /etc/hosts` : `selawik-fonts` échoue |

## Si quelque chose échoue

Garder les preuves sur l'ordinateur **avant** `reset` :

```bash
M=45-gnome-secure-boot
tests/vm/machine.sh ssh root@$M 'cat "$(ls -t /var/log/pixodrome/*.log | head -1)"' > echec.log
tests/vm/machine.sh selinux $M > echec-selinux.log
tests/vm/machine.sh screenshot $M echec.png
```

- **« is made only for GNOME, which is not installed »** (ou KDE Plasma), refus `other-desktop` de l'assistant, alors que ce bureau est installé : l'assistant n'a pas trouvé `gnome.desktop` ou `plasma.desktop` dans `/usr/share/wayland-sessions`. Regarder si le fichier y est, puis les refus de SELinux. Dans le plan, le même code est normal par SSH ou en console si les deux bureaux sont installés, ou aucun.
- **Écran noir ou figé au démarrage** : appuyer sur une touche, `machine.sh key MACHINE a`. Si la machine repart, c'est un défaut connu de Plymouth, qui attend un caractère du terminal série. Les Fedora faites avant le 28/12/2026 y sont exposées : les refaire avec `reset`, puis `update`. Cause et mesures : [démarrages figés](../../documentations/resultats-machine-virtuelle.md#démarrages-figés).
- **Écran noir après un redémarrage à chaud** : éteindre la machine, puis la démarrer. Vu deux fois, sans cause établie (essais L et O).
