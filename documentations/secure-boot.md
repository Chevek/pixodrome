# Secure Boot : clés, Setup Mode, changement d'état, écran MOK

Comment Pixodrome lit Secure Boot, demande une clé, et accompagne l'utilisateur dans son firmware et à l'écran MOK. À lire avant de toucher à `secure-boot-mok`, `universal-blue-key`, aux menus par marque, à `precautions`, ou pour une clé qui n'est pas reconnue.

Ailleurs :

- exigences d'Easy Anti-Cheat : [`eac.md`](eac.md) ;
- noyau CachyOS, noyau refusé par Secure Boot : [`noyaux.md`](noyaux.md) ;
- pilotes NVIDIA et leurs clés, passage à « Protected Games » : [`nvidia.md`](nvidia.md) ;
- quand poser quelle question, et sa réponse par défaut : [`interface-parcours.md`](interface-parcours.md) ; codes du plan : [`docs/plan-json.md`](../docs/plan-json.md) ;
- décisions : ADR [0011](../docs/adr/0011-une-seule-cle-locale-enrolee-en-mok.md), [0006](../docs/adr/0006-deux-choix-pour-nvidia.md) et [0008](../docs/adr/0008-cachyos-sur-demande-avec-secure-boot.md) ;
- le firmware des machines virtuelles : [`tests/vm/README.md`](../tests/vm/README.md) ; ce qui n'est pas essayé : [`reste-a-verifier.md`](reste-a-verifier.md).

« Essai A » : essai en machine virtuelle, daté dans [`resultats-machine-virtuelle.md`](resultats-machine-virtuelle.md).

| Question | Code | Tests |
|---|---|---|
| État, Setup Mode, ancienne clé personnelle | `crates/engine/src/detections/firmware.rs` | `crates/engine/tests/detections.rs` |
| Clés MOK inconnues | `crates/engine/src/detections/mok.rs` | le même |
| Clé locale | `crates/engine/src/detections/local_key.rs`, `system/pixodrome-local-key` | le même, `tests/local-key.sh`, `crates/application/tests/local_key.rs` |
| Marque | `crates/engine/src/detections/brand.rs` | le même |
| Ancienne clé personnelle reconnue, en shell | `system/pixodrome-personal-key` | `tests/personal-key.sh` |
| Étapes dans le firmware | `crates/cli/src/firmware.rs` | `crates/cli/tests/secure_boot.rs` |
| Changer d'état : ce qui vient avant | `crates/engine/src/precautions.rs`, `crates/cli/src/change.rs` | `crates/engine/tests/real_catalogue.rs`, `crates/cli/tests/secure_boot.rs` |
| Setup Mode : quand restaurer les clés d'usine | `crates/engine/src/decided/readiness.rs`, `crates/engine/src/setup_mode.rs` | `crates/engine/tests/setup_mode.rs`, `crates/engine/tests/real_catalogue.rs`, `crates/cli/tests/secure_boot.rs` |
| Ancienne clé personnelle : ce qu'elle a signé, marche à suivre | `crates/engine/src/former_key.rs`, `system/pixodrome-signatures cachyos`, `system/pixodrome-akmods-key`, `system/pixodrome-driver-key` | `crates/engine/tests/former_personal_key.rs`, `crates/cli/tests/former_personal_key.rs`, `tests/driver-key.sh`, `tests/mok.sh` |
| Demandes MOK, code | `system/pixodrome-mok`, `crates/application/src/mok.rs` | `tests/mok.sh`, `tests/containers/apply.sh` |

La règle de la clé personnelle est écrite deux fois, dans `firmware.rs` et dans `pixodrome-personal-key` : les changer ensemble. De même, l'état de Secure Boot est lu dans `firmware.rs` et dans `system/pixodrome-signatures`, qui dit si un noyau ou un module est accepté ([`noyaux.md`](noyaux.md#jamais-un-noyau-ni-un-pilote-que-secure-boot-refuse)).

## Que lit Pixodrome sans root ?

Vérifié le 24/12/2026 sur un PC AMD, Fedora 45, puis en machine virtuelle Fedora 44 et 45. Pas sur Intel.

| Détection | Source |
|---|---|
| UEFI | `/sys/firmware/efi` |
| Secure Boot | `SecureBoot`, `SetupMode` et `MokSBStateRT` dans `/sys/firmware/efi/efivars`, avec la règle du noyau (`efi_get_secureboot`) |
| Firmware sans Secure Boot | ni `SecureBoot` ni `SetupMode` dans ce dossier, qui contient d'autres variables. `mokutil --sb-state` répond alors « This system doesn't support Secure Boot » (machine virtuelle Fedora 44, 27/12/2026), et refuse toute demande de clé (même machine, 30/12/2026). Pixodrome le traite donc comme un BIOS ancien (`secure-boot-available` : `no`) |
| Setup Mode | `SetupMode` : 1 pour oui. Absente avec `SecureBoot` : non. Absente seule : indéterminé |
| Clé personnelle | voir [« Comment l'ancienne clé personnelle est-elle reconnue ? »](#comment-lancienne-clé-personnelle-est-elle-reconnue-) |
| Clés MOK | `MokListRT`, `MokListRT1`… dans le même dossier : shim découpe une liste trop longue, toutes sont lues. La copie de `/sys/firmware/efi/mok-variables` est réservée à root |
| Marque | `board_vendor`, `sys_vendor`, `chassis_type` et `product_version` dans `/sys/class/dmi/id`. Le numéro de série n'est jamais lu |

En Setup Mode, le noyau considère Secure Boot comme inactif. L'analyse, elle, le compte comme actif : voir [« Le Setup Mode »](#le-setup-mode).

**Clé MOK inconnue** : toute clé de cette liste dont l'empreinte n'est pas ci-dessous. Une empreinte de programme enrôlée, sans certificat, compte aussi comme inconnue, par prudence. Shim ajoute lui-même la clé de Fedora à `MokListRT` : elle y est même si l'utilisateur n'a rien enrôlé.

| Clé reconnue | SHA-256 du certificat DER | Source |
|---|---|---|
| Fedora Secure Boot CA 20200709 | `a3b384810d48f1666d5df01c0684c5f5325b57ef5dee5223d9bf66aeefef332e` | Extraite le 24/12/2026 de `shimx64.efi`, `shim-x64` 16.1-5 (Fedora 44) et 16.1-7 (44 et 45). `openssl verify` confirme qu'elle a émis le certificat qui signe le noyau 7.3.9-300.fc45 |
| Universal Blue, `KSIGN_20240711` | `4e5c68474cb133fd8984d9599762cece9100c3e6cd8a9709aeaabd85dd9e70d1` | `system/keys/ublue-secure-boot.der` |

### La clé locale

`/etc/pki/akmods/certs` est réservé à root et à `akmods`. `pixodrome-local-key publish` en laisse le certificat dans `/var/lib/pixodrome`, lisible par tous : `local-key.der`, ce avec quoi `akmods` signe maintenant, et `former-local-key.der`, ce avec quoi il signait avant, tant que cette clé est enrôlée ou attend l'écran MOK. `openssl` réécrit le certificat : une clé secrète mise là par erreur n'est pas copiée. Quand `akmods` signe avec une ancienne clé personnelle, elle n'est pas publiée comme clé locale. S'il n'y a aucune clé locale, un fichier vide le dit : `no-local-key`. Il disparaît dès qu'il y en a une, et rien n'est affirmé d'un certificat illisible.

Il est lancé par `secure-boot-mok`, et par l'assistant root avant de juger chaque demande, mise à jour préalable comprise. Le plan ne peut donc pas encore savoir ce que root découvre à cet instant : une clé inconnue qui n'est pas la clé locale, ou une clé qu'`akmods` a recréée. L'assistant refuse alors la liste avant de commencer, et dit de relancer Pixodrome (`run-again`) : le plan suivant le sait, même sans aucun choix. Testé sur machine simulée (29/12/2026).

| L'analyse trouve | `secure_boot.local_key` | Effet |
|---|---|---|
| la copie dans la liste de `shim` | `enrolled` | `secure-boot-mok` est déjà faite. « Performance » et le noyau CachyOS l'utilisent. Elle [signe les noyaux CachyOS](noyaux.md#comment-le-noyau-cachyos-est-il-signé-) |
| une clé inconnue, sans copie ni `no-local-key` | `unverified` | « peut-être celle d'`akmods` » ; `secure-boot-mok` reste `needs-root` |
| l'ancienne copie, et la nouvelle absente ou non enrôlée | `replaced` | la clé du moment est à enrôler. Un pilote signé par l'ancienne marche encore |
| l'une des deux copies dans la liste, et une suppression en attente (`MokDel`) | `leaving` | rien n'est plus signé avec elle, ni demandé pour elle. Sans root, `MokDel` est illisible : toute suppression compte, jusqu'au redémarrage |
| rien de tout cela | `absent` | l'inconnue, s'il y en a une, est une autre clé |

La clé locale compte aussi comme une clé MOK inconnue (`unknown-mok`) : sans pilote, l'utilisateur le choisit, et Easy Anti-Cheat la refuse.

Le script retire d'abord une copie qui n'est pas la clé du moment, sans rien écrire de nouveau : disque plein ou certificat illisible, aucune copie périmée ne reste. Seul un disque en lecture seule la garde, et le plan peut alors dire `enrolled` à tort. L'assistant root ne juge jamais sur la copie : il interroge la clé d'`akmods`, et sans réponse il refuse ce qui en dépend.

Piège : `mokutil --test-key`, donc `pixodrome-mok --trusted`, accepte aussi une clé qui n'est que dans « db ». `secure_boot.local_key` ne la compte pas comme enrôlée, et `pixodrome-signatures module` la refuse pour un noyau CachyOS seulement. Pour savoir si une clé est vraiment enrôlée : `pixodrome-signatures enrolled CERTIFICAT.der`, ce que fait la vérification de `secure-boot-mok`. Quand une clé est dans « db » et dans la liste de `shim` à la fois, `mokutil` ne nomme que « db » : `pixodrome-mok --enrolled CERTIFICAT.der` cherche alors son empreinte dans la liste, et `--delete` aussi (essai Z, 29/12/2026).

**Une clé qui n'est que dans « db » reste donc à enrôler**, car le noyau CachyOS a besoin d'elle dans la liste de `shim`. Or `mokutil` refuse d'enrôler un certificat que « db » contient déjà. `pixodrome-akmods-key mok` donne alors un nouveau certificat à la même clé, avec le même nom et le même numéro : Linux retrouve par eux la clé d'un module, et ceux déjà compilés restent acceptés. Une signature de noyau, elle, contient le certificat entier : `sbverify` refuse avec le nouveau ce que l'ancien a signé. Rien ne l'exige, car aucun noyau n'est signé avant que la clé soit dans la liste de `shim`. Vérifié le 29/12/2026, vrai `mokutil` 0.7.2 sur de fausses variables, conteneurs Fedora 44 et 45 : l'ancien certificat est refusé, le nouveau est demandé.

Si le firmware n'a pas de place pour la liste de `shim`, seul root lit la copie du noyau (`mok-variables`), et `mokutil` répond « not enrolled » à un utilisateur ordinaire (`mokutil` 0.7.2 essayé sur de fausses variables, 28/12/2026). `pixodrome-mok --trusted` et `pixodrome-signatures` rendent alors 126, sans réponse.

### La clé locale d'abord

Un écran MOK manqué perd la demande. Ce que la clé signe ne doit donc pas être nécessaire au prochain démarrage. La règle vaut pour deux choses, avec Secure Boot actif ou à réactiver : un pilote NVIDIA à remplacer, et le noyau CachyOS.

**Le noyau CachyOS** vient toujours en deux passages si la clé n'est pas enrôlée :

1. la clé est demandée, et tout le reste du plan est appliqué. Ni ce noyau, ni le choix qui le met par défaut : quoi qu'il arrive à l'écran MOK, le noyau de Fedora démarre. Un noyau CachyOS déjà là, que Secure Boot accepte et qui est par défaut, démarre comme avant : le texte nomme celui des deux qui démarrera (`starts_on`) ;
2. relancer Pixodrome avec les mêmes choix, ou `apply --resume` : le noyau est installé, déjà signé, puis mis par défaut. Si l'écran a été manqué, la clé est redemandée avec un nouveau code.

Clé déjà enrôlée : un seul passage. L'assistant root refuse le noyau sans la clé (`missing-prerequisite`), et la clé et le noyau dans une même liste (`awaiting-local-key`). Les commandes de la clé excluent `kernel-cachyos*` de DNF : si le dépôt de ce noyau est encore là, par exemple après son retrait, `akmods` l'installe pour ses en-têtes, sans signature et par défaut (constaté le 29/12/2026, Fedora 44).

Avec cette clé, les jeux protégés ne démarrent pas. Le plan le dit avant la confirmation, écarte `eac-boot-entry`, et refuse une demande qui voudrait les deux.

Avec une carte NVIDIA, « Performance » vient avec ce noyau : l'ordre est dans [`noyaux.md`](noyaux.md#cachyos-avec-nvidia-et-secure-boot-actif).

Testé sur ordinateur simulé, AMD, Intel et NVIDIA, en texte et en JSON, écran confirmé et écran manqué. En conteneurs Fedora 44 et 45 : vrais paquets, vraies signatures, vrai `grubby`, faux `mokutil` et firmware simulé (cas `cachyos_local_key`, 29/12/2026). En machine virtuelle, vrai `shim` et vrai écran MOK, 29/12/2026 (essais V à Z) : écran manqué puis confirmé, variantes LTO et GCC sur Fedora 45, LTO et LTS sur Fedora 44.

**Le pilote.** Si le pilote avait déjà été remplacé par un autre que cette clé signe, Secure Boot refuserait le nouveau, et l'ancien ne serait plus là. Avec Secure Boot actif, « Performance » vient donc en deux passages quand un autre pilote NVIDIA est en place :

1. tout le plan sauf « Performance » et ce qui en dépend : la clé est demandée, le pilote en place ne change pas. Redémarrer et confirmer la clé ;
2. relancer Pixodrome avec les mêmes choix, ou `apply --resume` : le pilote est remplacé. Si l'écran a été manqué, c'est encore le premier passage.

**Vers « Protected Games », la même règle** (décision du mainteneur, 29/12/2026) : la clé d'Universal Blue d'abord, seule. Le pilote signé, le noyau de Fedora par défaut et la suppression de la clé locale viennent au second passage. L'entrée EAC vient aussitôt s'il n'y avait pas de clé à supprimer, et sinon à un troisième. Testé sur machine simulée, et en conteneurs Fedora 44 et 45 avec de vrais pilotes et un faux `mokutil` (cas `signed_terra`, `signed_terra_580xx` et `signed_rpmfusion`, 29/12/2026).

| Cas | Passages |
|---|---|
| un autre pilote est en place, ou l'état d'un autre est indéterminé | deux |
| aucun pilote, ou seulement celui d'une carte retirée | un |
| la clé du nouveau pilote est déjà enrôlée, ou Secure Boot est inactif | un |
| « Performance » est déjà en place, et sa mise à jour ou la fin de son installation attend la clé locale | deux : son nouveau module serait signé par une clé que Secure Boot n'a pas encore. Ce pilote reste tel quel d'ici là. Avec une clé inconnue ou une ancienne clé d'`akmods`, le plan retient de lui-même la clé locale pour cela : sans copie, l'assistant root dit si elle est déjà acceptée, et le second passage suit sans écran MOK |
| « Protected Games » est déjà en place, même à mettre à jour | un : la même clé signe le nouveau |
| le module du pilote en place manque : le remplacer est la réparation | un |
| Secure Boot refuse à coup sûr le pilote en place, avec tous les noyaux installés (`pixodrome-signatures module`, puis `driver`, rendent 1) | un : la clé et le nouveau pilote ensemble |
| seul le noyau en cours le refuse, comme CachyOS avec une clé de « db » | deux |
| la clé du pilote en place attend l'écran MOK (code 10), ou rien ne répond (126) | deux |
| une clé inconnue est enrôlée, sans copie à comparer (`unverified`) | deux. Si l'assistant root reconnaît la clé locale, le second peut suivre tout de suite, sans redémarrer |
| une ancienne clé d'`akmods` est enrôlée (`replaced`), ou la suppression de la clé locale attend l'écran MOK | deux |

Un pilote que Secure Boot refuse ne marche déjà pas : un écran MOK manqué ne fait rien perdre (décision du mainteneur, 29/12/2026). L'assistant root pose lui-même ces questions, sans croire l'interface. Le plan le dit avec [`nvidia-key-missing`](../docs/plan-json.md#pilote-nvidia-refusé), dont `replaced_by` nomme le nouveau pilote. Un pilote appliqué depuis le démarrage n'est pas jugé : il attend, comme sans réponse.

Le plan et l'assistant root suivent la même règle. L'assistant refuse une liste qui ferait les deux à la fois, et demande à root si la clé est déjà acceptée, sans croire la copie. Une clé qui n'est que dans « db » ne compte pas : voir plus haut.

Testé sur machine simulée, série actuelle et série 580, depuis « Protected Games » et depuis RPM Fusion, écran manqué compris (28/12/2026). En conteneurs Fedora 44 et 45, avec un faux `mokutil`, depuis le vrai pilote de RPM Fusion des deux séries : la demande de clé ne change pas ce pilote, et il est remplacé une fois la clé dans la liste de `shim` (cas `nvidia_rpmfusion` et `nvidia_rpmfusion_580xx`, 28/12/2026). Le passage unique, quand Secure Boot refuse le pilote en place, est aussi essayé en conteneurs, Fedora 44 et 45, série actuelle, avec les mêmes faux outils (cas `nvidia_rpmfusion`, 29/12/2026) : le vrai pilote de Terra remplace celui de RPM Fusion, et sa clé est demandée. Pas encore essayé avec un vrai écran MOK, ni avec une vraie carte.

**La caméra virtuelle d'OBS Studio** suit une règle plus simple : elle ne demande jamais la clé, et attend le passage suivant si le même plan la demande pour autre chose. Détails et pièges : [`recherche-logiciels.md`](recherche-logiciels.md).

### Revenir aux jeux protégés

La clé locale n'est pas un choix définitif. Dès qu'elle est enrôlée, avec Secure Boot actif, le plan dit comment revenir aux jeux protégés, avec toutes les cartes (`protected-games-on-request`). Rien ne change sans demande.

L'ordre est fixe, pour que l'ordinateur démarre à chaque étape :

1. le noyau de Fedora par défaut ;
2. avec une carte NVIDIA, la clé d'Universal Blue, puis « Protected Games », en deux passages si un pilote marche ([règle](#la-clé-locale-dabord)) ;
3. la demande de suppression (`akmods-key-removal`), à confirmer à l'écran MOK. Une étape qui échoue avant elle l'annule ;
4. au passage suivant, sans clé inconnue : l'entrée EAC.

L'assistant root refuse toute liste dans un autre ordre. `pixodrome-local-key-removal ask` regarde encore lui-même, en root : le noyau de Fedora est vraiment celui par défaut (`pixodrome-default-kernel fedora is-default`, donc aussi `GRUB_DEFAULT=saved`), et le pilote NVIDIA n'est pas un pilote que cette clé signe. Sinon, il ne demande rien.

**Quelle clé part** : celle d'`akmods` qui est enrôlée, celle d'aujourd'hui ou l'ancienne (`former-local-key.der`), jamais une autre. Une autre clé inconnue reste, qu'il y ait ou non une clé locale, et l'entrée EAC reste écartée : le plan le dit (`other-unknown-key`). Avec une carte NVIDIA, « Protected Games » est alors écarté aussi (ADR 0006).

Avec deux cartes NVIDIA de séries différentes, refuser l'un des deux pilotes signés n'amène jamais l'autre : la suppression est alors impossible, sauf si l'utilisateur ajoute lui-même cet autre pilote.

**CachyOS** reste installé. Dès la demande, le plan l'annonce comme refusé (`loses-key`) et montre la commande qui le retire. L'ajouter de nouveau aux choix avant le redémarrage annule la suppression.

**La caméra virtuelle d'OBS Studio** reste installée aussi, mais Secure Boot refuse ensuite son module : le plan le dit avant l'accord (`software-lost`, `key-removed`), même avec Secure Boot inactif. Avec une carte NVIDIA, « Protected Games » la retire.

**CachyOS et « Performance »**, tous deux signés par cette clé : le même chemin, dans le même ordre. Réactiver Secure Boot ne les retire pas et ne supprime pas la clé : seul l'utilisateur demande ce retour.

**Une ancienne clé personnelle** n'est pas touchée : seule la clé locale part. Le plan continue de la montrer, et dit de la laisser (`keep-it`) si un noyau CachyOS est là, car elle est alors la seule à le signer. Elle n'écarte pas l'entrée EAC, qui vient une fois la clé locale partie ; son effet sur les jeux n'est [pas connu](eac.md#une-ancienne-clé-personnelle-dans--db--gêne-t-elle-).

**Écran manqué** : la clé reste enrôlée, et le noyau de Fedora démarre. Refaire la demande donne un nouveau code. Un plan sans choix remet plutôt CachyOS par défaut, car la clé le signe encore.

Testé sur ordinateur simulé, cartes AMD, Intel et NVIDIA des deux séries, avec et sans noyau CachyOS, écran confirmé et manqué (`crates/cli/tests/local_key_removal.rs`, 29/12/2026). En conteneurs Fedora 44 et 45, le même jour, carte AMD, vrais noyaux, vraies signatures, vrai `grubby`, faux `mokutil` et firmware simulé (cas `cachyos_local_key`) : la commande refuse tant que CachyOS démarre par défaut ; après une nouvelle clé d'`akmods` et à côté d'une autre clé inconnue, seule l'ancienne est demandée ; écran manqué, puis confirmé. Avec une carte NVIDIA (cas `signed_terra`) : la commande refuse avant le pilote signé, puis tant que le menu de démarrage ne suit pas le noyau par défaut. En machine virtuelle, vrai `shim` et vrai écran MOK, 29/12/2026, Fedora 45, avec et sans fausse carte (essai Y) : la clé quitte vraiment la liste de `shim`, et l'ordinateur démarre à chaque étape.

## Une ancienne clé personnelle : quitter cette clé

Des versions d'avant le 29/12/2026 créaient cette clé avec `sbctl` et l'enrôlaient dans « db », en Setup Mode. Plus rien ne la crée ni ne signe avec elle ([ticket nº 152](https://github.com/Chevek/pixodrome/issues/152)). Restent : la reconnaître, la montrer comme un reste, et accepter ce qu'elle a déjà signé.

| Ce qui est là | Ce que le plan en fait, Secure Boot actif |
|---|---|
| noyau CachyOS qu'elle a signé, sans carte NVIDIA | il convient, et garde sa place par défaut. La clé locale n'est pas exigée |
| le même, avec une carte NVIDIA | il démarre, mais [refuse le pilote](noyaux.md#cachyos-avec-nvidia-et-secure-boot-actif) : le noyau de Fedora par défaut |
| pilote en place qu'elle a signé | il convient, et reste |
| un nouveau noyau, un nouveau pilote | la clé locale d'abord, comme partout |

Le crochet laissé par l'ancienne version dans `/etc/kernel/install.d` signe encore les mises à jour du noyau avec elle, jusqu'à ce que la clé locale soit enrôlée et le remplace. Sans lui, un noyau mis à jour n'est pas signé : il ne devient pas celui par défaut.

Le plan la montre comme un reste (`former-personal-key`), tant qu'elle est dans « db » et que sa clé privée est là. Rien n'est converti d'office, et rien n'est urgent : ce qu'elle a signé démarre tant qu'elle est dans le firmware. L'avertissement `former-personal-key` donne l'étape suivante, une seule à la fois ([codes](../docs/plan-json.md#secure-boot-et-clés)) :

1. activer Secure Boot, s'il ne l'est pas, **sans restaurer les clés d'usine** : la question « garder ou changer » de `pixodrome-cli apply` vérifie que l'ordinateur est prêt, puis montre les étapes ;
2. demander la clé locale (`--add secure-boot-mok`), puis la confirmer à l'écran MOK. Écran manqué : la même clé est redemandée ;
3. relancer Pixodrome : `kernel-cachyos-local-signing` signe les noyaux CachyOS. L'ancienne signature reste à côté ;
4. recompiler le pilote « Performance » ou celui de RPM Fusion : `sudo /usr/libexec/pixodrome/pixodrome-driver-key rebuild-local`. Le plan donne la commande, l'utilisateur la lance ;
5. les autres modules d'`akmods`, comme VirtualBox, que Pixodrome ne connaît pas (celui de la caméra virtuelle d'OBS Studio est signé de nouveau au passage suivant) : l'avertissement donne la commande, une boucle sur tous les noyaux. Seul, `akmods --force --rebuild` ne prend que le noyau par défaut et celui en cours (0.6.2-14, conteneur Fedora 44, 29/12/2026) : les modules des autres seraient perdus ;
6. seulement alors, et si on le veut, restaurer les clés d'usine. Elles effacent la clé personnelle, et le reste disparaît du plan.

Pièges :

- **Restaurer les clés d'usine trop tôt** : Secure Boot refuse alors tout ce que cette clé seule a signé.
- **`akmods` signe avec elle** : `mokutil` refuse d'enrôler un certificat déjà dans « db ». `pixodrome-akmods-key mok` crée donc une nouvelle clé (`kmodgenca -a -f`), et ne la remplace pas par un nouveau certificat de l'ancienne. Les liens d'`akmods` ne changent qu'à la fin : si la création échoue, il signe comme avant. L'ancienne paire reste sur le disque.
- **Entre la demande et l'écran MOK**, `akmods` signe déjà avec la nouvelle clé, pas encore acceptée. Un noyau CachyOS mis à jour est encore signé par l'ancien crochet, avec la clé personnelle, et démarre. Mais un module compilé à ce moment, pour un nouveau noyau ou un nouveau pilote, ne se charge qu'une fois la clé confirmée. Redémarrer donc sans attendre.
- **Le noyau par défaut** ne change pas pendant ces étapes, même si les fichiers de Pixodrome sont à mettre à jour. En Setup Mode, elle ne compte plus : voir [« Le Setup Mode »](#le-setup-mode). Si la clé n'est plus dans le firmware, sa signature ne compte plus, même si le crochet est encore là.
- **Module NVIDIA d'un noyau CachyOS** : ce noyau refuse la clé personnelle, qui n'est que dans « db », même si la clé locale l'a signé lui. Sa mise par défaut (`pixodrome-default-kernel cachyos refresh`) recompile donc ce module si la clé du jour serait acceptée. Une simple mise à jour ne le fait pas. Le module du noyau Fedora attend l'étape 4.
- La clé locale empêche les jeux à EAC v2, ce que la clé personnelle ne fait peut-être pas ([`eac.md`](eac.md#une-ancienne-clé-personnelle-dans--db--gêne-t-elle-)) : le texte le dit avant.

Vérifié le 29/12/2026 en conteneur, Fedora 44 et 45, vrais paquets, vraies clés et signatures, faux `mokutil` et firmware simulé. Cas `former_personal_key` : noyau LTO et module v4l2loopback signés par la clé personnelle, inchangés après la demande, écran manqué, mise à jour du noyau entre-temps, double signature, puis clés d'usine. Cas `former_personal_key_driver` : pilote de Terra, série actuelle, noyau de Fedora et noyau CachyOS. En machine virtuelle, vrai `shim` et vrai écran MOK, 29/12/2026, Fedora 45 (essai Z) : CachyOS démarre à chaque étape, jusqu'au retrait de la clé personnelle dans le firmware. Pas sur un vrai firmware.

## Le Setup Mode

Secure Boot est inactif, mais à réactiver. Tout démarre encore, même ce que Secure Boot refusera une fois les clés d'usine restaurées. Pixodrome fait donc **le même plan que si Secure Boot était actif**, puis dit quand restaurer ces clés. Il ne demande plus à quoi sert l'ordinateur, et ne propose jamais d'effacer des clés ([ticket nº 151](https://github.com/Chevek/pixodrome/issues/151)).

| Ce que le plan compte | En Setup Mode |
|---|---|
| Secure Boot (`secure-boot`) | actif, sauf si les contrôles de `shim` sont désactivés. L'état affiché reste le vrai, et `pixodrome-cli eac` aussi |
| Ancienne clé personnelle (`personal-key`) | absente, même si elle est encore dans « db » : les clés d'usine l'effacent. Ce qu'elle seule a signé ne compte donc plus |
| Clé locale | comme ailleurs : la liste de `shim` ne dépend pas des clés du firmware. Elle se demande et se confirme à l'écran MOK, puis reste après le retour des clés d'usine |
| Noyau par défaut | un noyau CachyOS que la clé locale n'a pas signé laisse sa place à celui de Fedora, y compris dans le crochet (`pixodrome-default-kernel`) |
| Pilote NVIDIA | « Protected Games » d'office si aucun autre n'est là, comme avec Secure Boot actif |

**Quand restaurer les clés d'usine ?** Seulement quand l'ordinateur est **prêt**. Le plan le dit alors (`turn-secure-boot-back-on`), sinon il dit de ne pas le faire, et pourquoi (`not-ready-for-secure-boot`). Il est prêt si tout ceci est **déjà vrai**, pas seulement prévu par le plan :

1. la clé locale a signé tous les noyaux CachyOS de `/boot`, ou celui de Fedora est par défaut et le menu de démarrage en tient compte ;
2. Secure Boot accepterait le pilote NVIDIA en place, s'il y en a un ;
3. rien de ce dont le démarrage a besoin n'attend un redémarrage ou l'écran MOK, ni ne reste à appliquer dans ce plan : la mise à jour ou la réparation d'un pilote déjà accepté fait donc attendre aussi (31/12/2026). Ce que l'utilisateur refuse ne compte pas, ni une mise à jour dont la recherche est restée sans réponse ;
4. Secure Boot accepterait le noyau en cours (`pixodrome-signatures kernel`), donc l'ordinateur vient de démarrer sur un noyau accepté ;
5. aucun noyau d'un autre programme ne serait refusé (`pixodrome-signatures others`), ou celui de Fedora est par défaut, comme au point 1. Sans root, rien ne dit lequel démarre : celui de Fedora en cours ne suffit pas (29/12/2026).

Une réponse inconnue compte comme un non. Quand une application vient de changer quelque chose, seul le redémarrage normal est proposé : le passage suivant juge.

**Restaurer ces clés efface une ancienne clé personnelle.** Le plan ne le conseille donc que si la clé locale a tout signé de nouveau, et il le dit (`erases`).

**Pourquoi ne plus jamais effacer de clés ?** C'était l'étape la plus délicate de Pixodrome, avec un chemin différent par marque, jamais essayé sur un vrai PC. Certains ordinateurs Dell ne démarrent plus ensuite, et rien ne dit lesquels. Pages lues par le mainteneur le 25/12/2026, utiles si un utilisateur est déjà dans ce cas :

| Page de Dell | Ce qu'elle dit |
|---|---|
| [258764](https://www.dell.com/support/kbdoc/en-us/000258764/) (version 4, 23/10/2026) : XPS 8950 et 8960 | Écran noir et voyant « 3 jaunes, 2 blancs » une fois les clés effacées. Réparation : brancher l'écran à la sortie vidéo intégrée, puis « Reset All Keys » dans le BIOS |
| [401256](https://www.dell.com/support/kbdoc/en-us/000401256/) (version 7, 08/06/2026) : plusieurs Dell, Inspiron et Vostro | « No Bootable Device ». Réparation : désactiver Secure Boot, « Expert Key Management », « Reset All Keys », réactiver |
| [368610](https://www.dell.com/support/kbdoc/en-us/000368610/) (version 2, 23/05/2026) : toutes depuis 2012 | « Reset All Keys » remet « db » depuis celle d'usine. Désactiver BitLocker avant |

Le nom du choix change selon la marque. Le texte donne les cinq noms connus, lus dans ces sources le 25/12/2026 et jamais essayés sur un vrai PC :

| Nom | Vu chez |
|---|---|
| « Restore Factory Keys » | ASUS portables, Gigabyte, ThinkPad |
| « Reset All Keys » | Dell |
| « Install Default Secure Boot Keys » | [ASUS](https://www.asus.com/support/faq/1050047/), cartes mères |
| « Enroll all Factory Default keys » | [MSI](https://download-2.msi.com/archive/mnu_exe/mb/AMDAM5BIOS.pdf), cartes mères |
| « Restore Secure Boot to Factory Settings » | Framework |

**Vérifié le 29/12/2026**, machine virtuelle Fedora 45 GNOME, sans carte NVIDIA (essai AA) : les deux passages complets, avec le noyau de Fedora puis avec un noyau CachyOS signé, jusqu'au démarrage avec Secure Boot actif. L'écran MOK s'ouvre en Setup Mode, et la liste de `shim` survit au retour de PK. Remettre PK rend les clés de ce firmware : un vrai PC a un choix pour cela, pas encore essayé. En conteneurs Fedora 44 et 45, firmware simulé : noyau non signé (cas `refused_kernel`, `signed_default`), ancienne clé personnelle (`former_personal_key`), pilote de RPM Fusion (`signed_rpmfusion`).

## Comment l'ancienne clé personnelle est-elle reconnue ?

`sbctl` donne le même nom, « Database Key », à toutes ses clés. Celle d'une autre installation de Linux passerait donc pour la nôtre, et chaque signature échouerait. Deux conditions, lisibles sans root :

1. la clé privée existe : `/var/lib/sbctl/keys/db/db.key`. Le dossier est lisible par tous, pas le fichier (mode 0400), et son existence suffit ;
2. le certificat de `/var/lib/pixodrome/personal-key.pem` est dans la variable `db` du firmware.

**Clé créée par l'utilisateur avec `sbctl`, sans Pixodrome**, par exemple pour démarrer un noyau CachyOS : elle est reconnue de la même façon que celle de la première version, par son nom. Les textes ne disent donc pas qui l'a faite, et ce code ne sert pas seulement à quitter une ancienne version (précision du mainteneur, 30/12/2026). Une clé secrète rangée ailleurs que chez `sbctl` n'est pas reconnue.

**Machine préparée par la première version**, sans copie publique : seul le nom est comparé, et la clé d'une autre installation peut passer pour la nôtre. Sans danger : elle ne signe plus rien, et ce qu'elle a signé est jugé avec les clés du firmware elles-mêmes.

**Piège : pas de `mokutil --db` en root après un changement de « db ».** `mokutil` 0.7.2 lit d'abord `/sys/firmware/efi/mok-variables/db`, la copie faite au démarrage et réservée à root, et seulement à défaut `efivars`. Root ne voit donc la nouvelle clé qu'au démarrage suivant, alors qu'un utilisateur ordinaire la voit tout de suite : 5 clés contre 6 au même moment, le 25/12/2026 en machine virtuelle Fedora 45, PK seule effacée. Source : `mok_get_variable` et `list_keys_in_var`, dans `src/util.c` et `src/mokutil.c`. Sans aucune clé au démarrage, il n'y a pas de copie, donc pas d'erreur.

Vérifié en conteneurs Fedora 44 et 45, firmware simulé, clé créée par le vrai `sbctl` : autre clé du même nom et clé privée absente (cas `former_personal_key`, 29/12/2026).

## Diagnostiquer : l'ancienne clé personnelle n'est pas reconnue

Commencer ici, **sans root**, car root peut voir les clés du démarrage précédent :

```bash
/usr/libexec/pixodrome/pixodrome-personal-key; echo $?
pixodrome-cli plan --json | jq '.detections."personal-key"'
```

Code 0 : reconnue. 1 : non, avec la raison. 126 : pas de réponse, sans message. Les deux commandes doivent concorder, sauf dans trois cas : en Setup Mode, le plan dit `no` même si la clé est encore dans « db » ; sans UEFI et avec la clé privée, le script rend 126 et le plan `no` ; si les variables du firmware sont illisibles et la clé privée absente, le script rend 1 et le plan `undetermined`. Tout autre écart : la règle a changé dans un seul des deux programmes.

| Message ou code | Fichier | Cause |
|---|---|---|
| `this installation has no private key` | `/var/lib/sbctl/keys/db/db.key` absent | Clé créée par un autre Linux, ou dossier effacé. Voir aussi `/var/lib/sbctl/keys-before-*` |
| 126, sans message | `/sys/firmware/efi/efivars` vide, ou `db` ou `personal-key.pem` illisible | Pas de démarrage UEFI, système de fichiers non monté, droits changés |
| `the firmware has no key` | `efivars/db-d719b2cb-3d3a-4596-a3bc-dad00e67656f` absent | Toutes les clés effacées, et rien d'enrôlé depuis |
| `the firmware does not have the key of this installation` | le certificat n'est pas dans `db` | Clés d'usine restaurées ; clé d'une autre installation, qui a le même nom ; clé recréée après l'enrôlement |
| `the certificate of this installation is damaged` | `/var/lib/pixodrome/personal-key.pem` | Fichier vide ou coupé |
| `the firmware has no personal key` | `personal-key.pem` absent | Première version de Pixodrome, et aucun « Database Key » dans `db` |

Comparer à la main, toujours sans root. Seules les majuscules diffèrent entre les deux affichages :

```bash
openssl x509 -in /var/lib/pixodrome/personal-key.pem -noout -subject -fingerprint -sha1
mokutil --db | grep -E 'SHA1 Fingerprint|Subject:'
```

`openssl` n'est pas dans une Fedora ordinaire.

L'ancienne clé est reconnue, mais autre chose est refusé :

- un pilote NVIDIA : une autre clé l'a signé, voir [« Le pilote a été compilé avec une autre clé »](nvidia.md#le-pilote-a-été-compilé-avec-une-autre-clé) ;
- un noyau CachyOS : `sbverify --cert /var/lib/pixodrome/personal-key.pem /boot/vmlinuz-VERSION`, voir [`noyaux.md`](noyaux.md#comment-le-noyau-cachyos-est-il-signé-).

## Les réglages du firmware, par marque

`pixodrome-cli apply` les montre quand l'utilisateur veut activer ou désactiver Secure Boot. Avec une ancienne clé personnelle, le texte dit aussi de ne pas restaurer les clés d'usine, qui l'effaceraient, et de laisser le mode « Custom » : la partie après le point-virgule, dans ce tableau.

| Code | Activer Secure Boot | Source, lue le 25/12/2026 |
|---|---|---|
| `asus-desktop` | `F7`, Boot, Secure Boot, « OS Type » = « Windows UEFI mode » (« Other OS » désactive) ; laisser « Secure Boot Mode » sur Custom | [ASUS](https://www.asus.com/support/faq/1049829/), [ASUS](https://www.asus.com/support/faq/1050047/) et [wiki CachyOS](https://wiki.cachyos.org/configuration/secure_boot_setup/) |
| `asus-laptop` | `F7`, Security, Secure Boot, « Secure Boot Control » = Enabled | [ASUS](https://www.asus.com/support/faq/1050047/) |
| `msi-desktop` | `F7`, Settings, Security, Secure Boot, « Secure Boot » ; laisser « Secure Boot Mode » sur Custom, car Standard charge les clés d'usine | [Manuel MSI](https://download-2.msi.com/archive/mnu_exe/mb/AMDAM5BIOS.pdf) |
| `thinkpad` | Security, Secure Boot, « Secure Boot » | [Lanzaboote](https://nix-community.github.io/lanzaboote/getting-started/enable-secure-boot.html) |
| `framework-laptop` | « Administer Secure Boot », « Enforce Secure Boot » | Lanzaboote, même page |
| `gigabyte-desktop`, `null` | Consigne générale : aucune source ne nomme ce réglage | |

Aucun de ces chemins n'est essayé sur un vrai PC. Pour désactiver, seule la valeur « Other OS » d'ASUS est nommée par une source : ailleurs, le texte ne l'invente pas. Sans ancienne clé personnelle, il ne parle pas du mode « Custom ».

## Garder ou changer l'état de Secure Boot

C'est un choix d'usage. Pixodrome part de l'état qu'il trouve, dit ce qu'il permet, et n'en recommande aucun (ADR 0008).

| | Secure Boot actif | Secure Boot inactif |
|---|---|---|
| NVIDIA | noyau Fedora, « Protected Games », jeux EAC v2 ; ou, sur demande, « Performance » et CachyOS avec la clé locale, sans ces jeux | noyau Fedora, « Performance », pas de jeux EAC v2 ; CachyOS en plus, sur demande |
| AMD, Intel | noyau Fedora, jeux EAC v2 ; CachyOS en plus, sur demande, avec la clé locale et sans ces jeux | noyau Fedora, pas de jeux EAC v2 ; CachyOS en plus, sur demande |

Sources des phrases affichées, lues le 25/12/2026 :

| Affirmation | Source |
|---|---|
| Fortnite sous Linux exige Secure Boot (EAC v2) | [Epic, Fortnite](https://onlineservices.epicgames.com/news/eac-linux-v2-brings-fortnite-to-linux-in-beta), [Epic, EAC v2](https://onlineservices.epicgames.com/news/introducing-easy-anti-cheat-linux-v2) |
| Battlefield 6 l'exige sous Windows | [EA](https://www.ea.com/games/battlefield/battlefield-6/news/secure-boot-information) |
| Secure Boot contrôle ce qui démarre ; sans lui, une protection manque | [Microsoft](https://support.microsoft.com/en-us/windows/secure-boot-overview-a8ff1202-c0d9-42f5-940f-843abef64fad) |
| Avoir la clé de récupération BitLocker et suspendre BitLocker avant de changer | [Microsoft](https://learn.microsoft.com/en-us/windows/security/operating-system-security/data-protection/bitlocker/faq) |
| CachyOS peut améliorer la réactivité quand le processeur est très occupé ; aucun gain d'images par seconde n'est démontré | [margine.dev](https://margine.dev/docs/kernel-performance/), dont l'auteur teste son propre produit |

### Que faut-il préparer avant de l'activer ?

Pour désactiver, rien. Pour activer, `precautions` cherche ce que Secure Boot refuserait :

1. **Un noyau refusé est installé** : `kernel-fedora-default` d'abord, puis les étapes dans le firmware aussitôt.
2. **Un pilote NVIDIA autre que « Protected Games »**, ou celui de RPM Fusion : la clé d'Universal Blue et « Protected Games » d'abord, avec le retrait de la clé d'`akmods` si une clé inconnue est enrôlée. Il faut alors **redémarrer normalement, accepter la clé à l'écran MOK, puis relancer Pixodrome** : le firmware n'est proposé qu'à ce second passage.
3. **Une ancienne clé personnelle est dans le firmware** : ce qu'elle a signé convient, noyau CachyOS sans carte NVIDIA ou pilote en place. Pour le reste, les points 1 et 2 valent, y compris pour un pilote incomplet : sans module compilé, `pixodrome-driver-key check` ne trouve rien à refuser, ce qui n'est pas une signature, et sa réparation signe avec la clé locale (31/12/2026).
4. **La clé locale est enrôlée** : elle a signé « Performance » et les noyaux CachyOS, qui restent. Rien n'est à préparer. Si une autre clé a signé ce pilote, le point 2 vaut, avec le noyau Fedora par défaut s'il y a un noyau CachyOS : « Protected Games » ne va pas avec lui.

Dans chacun de ces cas, le redémarrage dans le firmware **n'est pas** proposé :

- une réponse manque sur la présence d'un noyau, d'un pilote ou sur sa signature ;
- une précaution échoue, est refusée ou ne peut pas être établie ;
- un pilote est en cours de compilation ;
- un redémarrage normal doit venir d'abord : demande à l'écran MOK, même si rien n'est à préparer (02/01/2027), pilote qui vient d'être remplacé, ou toute autre modification en attente que le noyau par défaut ;
- une application précédente n'a pas abouti, et ce qui manque n'est pas une précaution : appliquer d'abord le plan habituel.

Relancer Pixodrome et répondre de nouveau « changer » ne refait que ce qui manque. Le rappel de réactiver Secure Boot suit les mêmes règles (`not-ready-for-secure-boot`). Un pilote que le plan remplace ne compte plus, même signé par une autre clé ; si son remplacement échoue, aucun redémarrage n'est proposé.

**Avant ce redémarrage, le plan n'annule pas ce qui vient d'être appliqué** : `kernel-cachyos-default` est écarté (`undoes-before-restart`) tant que `kernel-fedora-default` attend, sauf demandé par `--add`. Sinon, relancer Pixodrome sans redémarrer remettait CachyOS par défaut (vu le 26/12/2026, essai I ; correction testée sur machine simulée).

Vérifié en machine virtuelle Fedora 44 et 45, sans carte NVIDIA : les deux sens du changement, et Secure Boot activé sans Pixodrome (essais G, H et J, 26 et 27/12/2026). Avec une fausse carte NVIDIA, Fedora 45 KDE : l'ordre des étapes, une clé redemandée puis acceptée (essai I, 26 et 27/12/2026).

### Quand l'entrée EAC demande-t-elle deux passages ?

Avec NVIDIA et une clé MOK inconnue, l'entrée EAC ne vient qu'une fois cette clé partie, donc après l'écran MOK.

**Secure Boot actif** : ajouter « Protected Games ». Si un pilote marche, la clé d'Universal Blue vient d'abord, seule : redémarrer, la confirmer, relancer. Puis redémarrer, confirmer la suppression, relancer Pixodrome, qui retient l'entrée EAC. Le plan l'annonce, sans parler du firmware. Rien n'est annoncé si l'entrée ne viendrait pas de toute façon : TPM 2.0 ou IOMMU absents, entrée refusée. Testé sur machine simulée (29/12/2026), écrans manqués compris.

**En Setup Mode**, les mêmes passages, puis les clés d'usine : la présence de la clé inconnue n'empêche pas d'être prêt, mais les demandes à l'écran MOK, si. Pour un code perdu avant le redémarrage, relancer avec l'option `--add` que le texte nomme.

Les demandes MOK marchent aussi quand Secure Boot est inactif : shim ouvre l'écran dès qu'une demande existe (`check_mok_request`, shim 16.1, lu le 27/12/2026). La clé MOK est gardée à part de celles du firmware, et reste après le retour aux clés d'usine. Vérifié le 27/12/2026 en machine virtuelle Fedora 45, avec une fausse carte et une vraie clé d'`akmods` (essai N), jusqu'au module `nvidia` accepté par le noyau. En conteneurs Fedora 44 et 45, avec un faux `mokutil` (cas `signed_rpmfusion`) : le pilote de RPM Fusion est vraiment remplacé, chaque demande est faite à son passage, et une clé inconnue arrête tout avant le téléchargement si celle d'`akmods` n'est pas enrôlée, ou s'il en reste une autre à côté d'elle ([`nvidia.md`](nvidia.md#passer-à--protected-games--avec-une-clé-mok-inconnue)).

## Que voit l'utilisateur à l'écran MOK ?

`mokutil --delete` et `mokutil --import` enregistrent deux demandes indépendantes : **un seul redémarrage suffit**. Le texte est en anglais, et rien ne s'affiche pendant la frappe, pas même des étoiles.

1. « Press any key to perform MOK management », dans les 10 secondes. Cette étape disparaît avec `mokutil --timeout -1`, que Pixodrome lance après chaque demande.
2. « Enroll MOK », « Continue », « Yes », code MOK.
3. Le menu revient, avec « Reboot » présélectionné : **ne pas valider**, descendre sur « Delete MOK ».
4. « Continue », « Yes », code MOK.
5. « Reboot ».

| Confirmé | Clés enrôlées ensuite, en plus de celle de Fedora | Clé inconnue détectée |
|---|---|---|
| Rien (avant l'essai) | `akmods` | Oui |
| Les deux | Universal Blue | Non |
| L'enrôlement seul | `akmods` et Universal Blue | Oui |
| La suppression seule | Aucune | Non |
| Rien, compte à rebours écoulé | `akmods` | Oui |

- **Une demande non confirmée est perdue** : il faut la refaire.
- La suppression seule est le cas à craindre : plus aucune clé n'accepte le module d'Universal Blue (déduit). D'où l'enrôlement en premier.
- **Code faux** : « Password doesn't match », valider « OK » et retaper ; ce message reste affiché au-dessus du nouvel essai. Après trois erreurs, « Failed to enroll keys », puis le menu revient. Avec « Continue boot », Fedora démarre et la demande est perdue.
- **Clavier presque toujours en QWERTY américain**, quelle que soit la langue de Fedora : shim 16.1 reprend les caractères du firmware, et celui d'EDK2 utilise cette disposition. Certains firmwares ont leur propre réglage (Lenovo). Lu dans le code le 24/12/2026, pas essayé sur un vrai clavier AZERTY. RPM Fusion et le README d'`akmods` en avertissent aussi.
- **Lettres sûres**, les seules du code de Pixodrome : `b c d e f g h j k l n o p r s t u v x`, à la même place sur les dispositions par défaut de nos langues (calculé avec xkeyboard-config 2.48 ; ni bépo, ni Dvorak, ni turc F). À éviter : `a q z w m` (français), `y z` (allemand), `i` (turc), les chiffres (Maj en français), le pavé numérique (souvent inactif).
- En russe, passer d'abord à une disposition latine : shim réduit chaque caractère à un octet, un code en cyrillique n'est jamais accepté.

Vérifié le 24/12/2026 en machine virtuelle : Fedora 45, noyau 7.2.11-300.fc45, `shim-x64` 16.1-7, `mokutil` 0.7.2-7, OVMF, Secure Boot actif. Mêmes étapes sur Fedora 44 le 25/12/2026. Avec les demandes de Pixodrome : essais E, I et N, 26 et 27/12/2026.

## Comment parler à `mokutil` dans un script ?

`system/pixodrome-mok` est le seul à faire des demandes. Ces faits expliquent son code. Vérifié le 25/12/2026 en machine virtuelle, OVMF `edk2-ovmf` 20261117-3, Secure Boot actif, session sans terminal, sur Fedora 45 (noyau 7.2.11-300.fc45, `mokutil` 0.7.2-7, `shim-x64` 16.1-7) et 44 (6.19.10-300.fc44, 0.7.2-3, 16.1-5).

`mokutil --import` et `--delete` lisent sur l'entrée standard le code **deux fois, avec un retour à la ligne après chacune** : `printf '%s\n%s\n' "$code" "$code" | mokutil --import clé.der`. Avec le `printf` interne de bash, le code n'est ni dans les arguments, ni dans l'environnement, ni dans la sortie. **Une entrée par appel** : le premier `mokutil` lit tout le tube, le second échoue. Un script qui en lance plusieurs lit d'abord le code avec `read -r`, puis le redonne à chacun.

| Entrée ou situation | Code de retour | Message | Demande enregistrée |
|---|---|---|---|
| Vide, `/dev/null`, fermée, ou lignes vides | 255 | « password should be 1~256 characters », puis « Abort » | Non |
| Une seule ligne, ou pas de retour à la ligne final | 255 | « password doesn't match », puis « Abort » | Non |
| Deux codes différents, puis le bon sur la 3e ligne | 0 | « password doesn't match » | Oui |
| Fichier introuvable | 255 | « Failed to get file status » | Non |
| Fichier qui n'est pas un certificat DER | 255 | « Abort!!! … is not a valid x509 certificate in DER format » | Non |
| Demande identique déjà en attente | **0** | « SKIP: … is already in the enrollment request » ou « deletion request » | Inchangée, **avec l'ancien code** |
| Demande contraire en attente pour la même clé | 0 | « Removed … from MokDel » ou « MokNew » | L'ancienne est annulée, la nouvelle **n'est pas** enregistrée |
| `--delete` d'une clé non enrôlée | 0 | « SKIP » | Non |

- **Le code de retour 0 ne prouve rien** : lire aussi « SKIP » et « Removed ». Un échec ne touche pas aux demandes déjà en attente.
- **`--test-key` rend 1 si la clé est enrôlée, 0 sinon** : lire son texte, pas son code.
- **Un seul code par type de demande** : enrôler une autre clé change le code de toutes celles déjà en attente d'enrôlement. La suppression garde le sien.
- **Code perdu** : refaire la demande ne suffit pas. Il faut `--revoke-import` et `--revoke-delete`, qui réussissent même sans rien à annuler, puis refaire les demandes. Vérifié jusqu'à l'écran MOK : l'ancien code y est refusé. Ces commandes annulent aussi les demandes d'autres programmes.
- **`--timeout -1` se lance après la demande** et ne vaut que pour un démarrage : la variable a disparu ensuite. S'il échoue, la demande reste valable.
- **Les demandes en attente ne se lisent qu'en root** : `MokNew` et `MokDel` sont en mode 0600. Sans root, `--test-key` répond « is not enrolled » pour une clé demandée, et `--list-new` ou `--list-delete` ne listent rien, avec le code 0 et sans le dire. Constaté le 26/12/2026 (essai I) pour `MokNew`, déduit de la source (`update_request`, `src/mokutil.c`) pour `MokDel`.
- **Essayer le vrai `mokutil` sans firmware** : `EFIVARFS_PATH=/DOSSIER/`, avec la barre finale, et dans ce dossier des fichiers `NOM-GUID` comme ceux d'`efivars` (0.7.2, 28/12/2026).
- **Avant le redémarrage, rien ne peut dire « enrôlée »**. `check_pending` lit donc la demande après les commandes, toujours en root, et le bilan dit « demandée », jamais « appliquée ». Un `mokutil` qui réussit sans rien enregistrer est un échec.

### Le code tiré par Pixodrome

L'assistant root tire six lettres et les donne sur l'entrée des commandes, qui les passent à `pixodrome-mok`. À chaque appel, ce script :

1. ignore une clé déjà enrôlée ; s'il ne reste rien à demander, il n'annule rien. Exception : si cette clé attend d'être supprimée, il annule les suppressions en attente, sans code. `--test-key` répond en effet encore « already enrolled » : `pixodrome-mok --trusted` lit donc aussi `--list-delete`, compte une telle clé comme « à faire », et répond « indéterminé » si seul root peut lire `MokDel` ;
2. annule toutes les demandes en attente, puis refait les siennes. Sinon une demande ancienne garderait son code, et l'écran MOK en demanderait deux. Celles d'autres programmes partent aussi : le catalogue en avertit, et le script l'écrit ;
3. vérifie dans `mokutil` que la demande est enregistrée ;
4. supprime le compte à rebours.

**Code perdu** : relancer la même commande avant de redémarrer. Une demande en attente compte comme « à faire », donc elle est refaite avec un nouveau code. Même remède si l'interface s'est fermée avant de montrer le code. Exception : Secure Boot inactif, le pilote signé demande lui-même sa clé, et rien n'est à refaire une fois qu'il est là. Choisir alors « Continue boot » : le pilote se charge sans la clé, et le plan la propose une fois Secure Boot actif.

Essayé le 25/12/2026 en conteneurs Fedora 44 et 45 (`tests/containers/apply.sh`), avec le RPM, le vrai assistant, `pkexec` et un faux `mokutil` : le code montré est celui que `mokutil` reçoit, un nouveau à chaque application, absent des journaux, des arguments et de l'environnement de tous les processus. Avec le vrai `mokutil` et l'écran MOK : essais I et N.

## Sources

- Variables de shim : https://github.com/rhboot/shim/blob/main/mok.c
- Lecture du code par `mokutil` : `get_password` et `issue_mok_request` dans https://github.com/lcp/mokutil/blob/0.7.2/src/mokutil.c, `read_hidden_line` dans `src/util.c`
- Clavier de l'écran MOK : https://github.com/rhboot/shim/blob/16.1/MokManager.c, https://github.com/tianocore/edk2/blob/edk2-stable202411/MdeModulePkg/Bus/Usb/UsbKbDxe/KeyBoard.c et https://rpmfusion.org/Howto/Secure%20Boot
- Secure Boot vu par le noyau : `drivers/firmware/efi/libstub/secureboot.c`
- https://onlineservices.epicgames.com/news/introducing-easy-anti-cheat-linux-v2
- https://github.com/ublue-os/akmods
