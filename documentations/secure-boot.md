# Secure Boot : clés, Setup Mode, changement d'état, écran MOK

Comment Pixodrome lit Secure Boot, enrôle une clé, et accompagne l'utilisateur dans son firmware et à l'écran MOK. À lire avant de toucher à `secure-boot-key`, `secure-boot-mok`, `universal-blue-key`, aux menus par marque, à `precautions`, ou pour une clé qui n'est pas reconnue.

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
| État, Setup Mode, clé personnelle | `crates/engine/src/detections/firmware.rs` | `crates/engine/tests/detections.rs` |
| Clés MOK inconnues | `crates/engine/src/detections/mok.rs` | le même |
| Clé locale | `crates/engine/src/detections/local_key.rs`, `system/pixodrome-local-key` | le même, `tests/local-key.sh`, `crates/application/tests/local_key.rs` |
| Marque, Dell | `crates/engine/src/detections/brand.rs`, `is_setup_mode_risky` dans `crates/engine/src/analysis.rs` | le même |
| Clé personnelle reconnue, en shell | `system/pixodrome-personal-key` | `tests/personal-key.sh` |
| Étapes dans le firmware | `crates/cli/src/firmware.rs` | `crates/cli/tests/secure_boot.rs` |
| Changer d'état : ce qui vient avant | `crates/engine/src/precautions.rs`, `crates/cli/src/change.rs` | `crates/engine/tests/real_catalogue.rs`, `crates/cli/tests/secure_boot.rs` |
| Usage en Setup Mode | `crates/engine/src/usages.rs`, `crates/cli/src/usage.rs` | les mêmes |
| Ancienne clé personnelle : marche à suivre | `crates/engine/src/former_key.rs`, `system/pixodrome-akmods-key`, `system/pixodrome-driver-key` | `crates/engine/tests/former_personal_key.rs`, `crates/cli/tests/former_personal_key.rs`, `tests/driver-key.sh`, `tests/mok.sh` |
| Demandes MOK, code | `system/pixodrome-mok`, `crates/application/src/mok.rs` | `tests/mok.sh`, `tests/containers/apply.sh` |

La règle de la clé personnelle est écrite deux fois, dans `firmware.rs` et dans `pixodrome-personal-key` : les changer ensemble. De même, l'état de Secure Boot est lu dans `firmware.rs` et dans `system/pixodrome-signatures`, qui dit si un noyau ou un module est accepté ([`noyaux.md`](noyaux.md#jamais-un-noyau-ni-un-pilote-que-secure-boot-refuse)).

## Que lit Pixodrome sans root ?

Vérifié le 24/12/2026 sur un PC AMD, Fedora 45, puis en machine virtuelle Fedora 44 et 45. Pas sur Intel.

| Détection | Source |
|---|---|
| UEFI | `/sys/firmware/efi` |
| Secure Boot | `SecureBoot`, `SetupMode` et `MokSBStateRT` dans `/sys/firmware/efi/efivars`, avec la règle du noyau (`efi_get_secureboot`) |
| Firmware sans Secure Boot | ni `SecureBoot` ni `SetupMode` dans ce dossier, qui contient d'autres variables. `mokutil --sb-state` répond alors « This system doesn't support Secure Boot » (machine virtuelle Fedora 44, 27/12/2026) |
| Setup Mode | `SetupMode` : 1 pour oui. Absente avec `SecureBoot` : non. Absente seule : indéterminé |
| Clé personnelle | voir [« Comment la clé personnelle est-elle reconnue ? »](#comment-la-clé-personnelle-est-elle-reconnue-) |
| Clés MOK | `MokListRT`, `MokListRT1`… dans le même dossier : shim découpe une liste trop longue, toutes sont lues. La copie de `/sys/firmware/efi/mok-variables` est réservée à root |
| Marque | `board_vendor`, `sys_vendor`, `chassis_type` et `product_version` dans `/sys/class/dmi/id`. Le numéro de série n'est jamais lu |

En Setup Mode, le noyau considère Secure Boot comme inactif.

**Clé MOK inconnue** : toute clé de cette liste dont l'empreinte n'est pas ci-dessous. Une empreinte de programme enrôlée, sans certificat, compte aussi comme inconnue, par prudence. Shim ajoute lui-même la clé de Fedora à `MokListRT` : elle y est même si l'utilisateur n'a rien enrôlé.

| Clé reconnue | SHA-256 du certificat DER | Source |
|---|---|---|
| Fedora Secure Boot CA 20200709 | `a3b384810d48f1666d5df01c0684c5f5325b57ef5dee5223d9bf66aeefef332e` | Extraite le 24/12/2026 de `shimx64.efi`, `shim-x64` 16.1-5 (Fedora 44) et 16.1-7 (44 et 45). `openssl verify` confirme qu'elle a émis le certificat qui signe le noyau 7.3.9-300.fc45 |
| Universal Blue, `KSIGN_20240711` | `4e5c68474cb133fd8984d9599762cece9100c3e6cd8a9709aeaabd85dd9e70d1` | `system/keys/ublue-secure-boot.der` |

### La clé locale

`/etc/pki/akmods/certs` est réservé à root et à `akmods`. `pixodrome-local-key publish` en laisse le certificat dans `/var/lib/pixodrome`, lisible par tous : `local-key.der`, ce avec quoi `akmods` signe maintenant, et `former-local-key.der`, ce avec quoi il signait avant, tant que cette clé est enrôlée ou attend l'écran MOK. `openssl` réécrit le certificat : une clé secrète mise là par erreur n'est pas copiée. Quand `akmods` signe avec la clé personnelle, elle n'est pas publiée comme clé locale.

Il est lancé par `secure-boot-mok`, et par l'assistant root avant de juger chaque demande, mise à jour préalable comprise.

| L'analyse trouve | `secure_boot.local_key` | Effet |
|---|---|---|
| la copie dans la liste de `shim` | `enrolled` | `secure-boot-mok` est déjà faite. « Performance » et le noyau CachyOS l'utilisent, sans clé personnelle. Elle [signe les noyaux CachyOS](noyaux.md#comment-le-noyau-cachyos-est-il-signé-) |
| une clé inconnue, sans copie | `unverified` | « peut-être celle d'`akmods` » ; `secure-boot-mok` reste `needs-root` |
| l'ancienne copie, et la nouvelle absente ou non enrôlée | `replaced` | la clé du moment est à enrôler. Un pilote signé par l'ancienne marche encore |
| l'une des deux copies dans la liste, et une suppression en attente (`MokDel`) | `leaving` | rien n'est plus signé avec elle, ni demandé pour elle. Sans root, `MokDel` est illisible : toute suppression compte, jusqu'au redémarrage |
| rien de tout cela | `absent` | l'inconnue, s'il y en a une, est une autre clé |

La clé locale compte aussi comme une clé MOK inconnue (`unknown-mok`) : sans pilote, l'utilisateur le choisit, et Easy Anti-Cheat la refuse.

Le script retire d'abord une copie qui n'est pas la clé du moment, sans rien écrire de nouveau : disque plein ou certificat illisible, aucune copie périmée ne reste. Seul un disque en lecture seule la garde, et le plan peut alors dire `enrolled` à tort. L'assistant root ne juge jamais sur la copie : il interroge la clé d'`akmods`, et sans réponse il refuse ce qui en dépend.

Piège : `mokutil --test-key`, donc `pixodrome-mok --trusted`, accepte aussi une clé qui n'est que dans « db ». `secure_boot.local_key` ne la compte pas comme enrôlée, et `pixodrome-signatures module` la refuse pour un noyau CachyOS seulement. Pour savoir si une clé est vraiment enrôlée : `pixodrome-signatures enrolled CERTIFICAT.der`, ce que fait la vérification de `secure-boot-mok`. Quand une clé est dans « db » et dans la liste de `shim` à la fois, `mokutil` ne nomme que « db » : `pixodrome-mok --enrolled CERTIFICAT.der` cherche alors son empreinte dans la liste, et `--delete` aussi (essai Z, 29/12/2026).

**Une clé qui n'est que dans « db » reste donc à enrôler**, car le noyau CachyOS a besoin d'elle dans la liste de `shim`. Or `mokutil` refuse d'enrôler un certificat que « db » contient déjà. `pixodrome-akmods-key mok` donne alors un nouveau certificat à la même clé, avec le même nom et le même numéro : Linux retrouve par eux la clé d'un module, et ceux déjà compilés restent acceptés. Une signature de noyau, elle, contient le certificat entier : `sbverify` refuse avec le nouveau ce que l'ancien a signé. Rien ne l'exige, car aucun noyau n'est signé avant que la clé soit dans la liste de `shim`. Vérifié le 29/12/2026, vrai `mokutil` 0.7.2 sur de fausses variables, conteneurs Fedora 44 et 45 : l'ancien certificat est refusé, le nouveau est demandé.

Si le firmware n'a pas de place pour la liste de `shim`, seul root lit la copie du noyau (`mok-variables`), et `mokutil` répond « not enrolled » à un utilisateur ordinaire (`mokutil` 0.7.2 essayé sur de fausses variables, 28/12/2026). `pixodrome-mok --trusted` et `pixodrome-signatures` rendent alors 126, sans réponse.

### La clé locale d'abord

Un écran MOK manqué perd la demande. Ce que la clé signe ne doit donc pas être nécessaire au prochain démarrage. La règle vaut pour deux choses, avec Secure Boot actif : un pilote NVIDIA à remplacer, et le noyau CachyOS.

**Le noyau CachyOS** vient toujours en deux passages si la clé n'est pas enrôlée :

1. la clé est demandée, et tout le reste du plan est appliqué. Ni ce noyau, ni le choix qui le met par défaut : quoi qu'il arrive à l'écran MOK, le noyau de Fedora démarre ;
2. relancer Pixodrome avec les mêmes choix, ou `apply --resume` : le noyau est installé, déjà signé, puis mis par défaut. Si l'écran a été manqué, la clé est redemandée avec un nouveau code.

Clé déjà enrôlée, ou clé personnelle en place sans carte NVIDIA : un seul passage. L'assistant root refuse le noyau sans la clé (`missing-prerequisite`), et la clé et le noyau dans une même liste (`awaiting-local-key`). Les commandes de la clé excluent `kernel-cachyos*` de DNF : si le dépôt de ce noyau est encore là, par exemple après son retrait, `akmods` l'installe pour ses en-têtes, sans signature et par défaut (constaté le 29/12/2026, Fedora 44).

Avec cette clé, les jeux protégés ne démarrent pas. Le plan le dit avant la confirmation, écarte `eac-boot-entry`, et refuse une demande qui voudrait les deux.

Avec une carte NVIDIA, « Performance » vient avec ce noyau : l'ordre est dans [`noyaux.md`](noyaux.md#cachyos-avec-nvidia-et-secure-boot-actif).

Testé sur ordinateur simulé, AMD, Intel et NVIDIA, en texte et en JSON, écran confirmé et écran manqué. En conteneurs Fedora 44 et 45 : vrais paquets, vraies signatures, vrai `grubby`, faux `mokutil` et firmware simulé (cas `cachyos_local_key`, 29/12/2026). En machine virtuelle, vrai `shim` et vrai écran MOK, 29/12/2026 (essais V à Z) : écran manqué puis confirmé, variantes LTO et GCC sur Fedora 45, LTO et LTS sur Fedora 44.

**Le pilote.** Si le pilote avait déjà été remplacé par un autre que cette clé signe, Secure Boot refuserait le nouveau, et l'ancien ne serait plus là. Avec Secure Boot actif, « Performance » vient donc en deux passages quand un autre pilote NVIDIA est en place :

1. tout le plan sauf « Performance » et ce qui en dépend : la clé est demandée, le pilote en place ne change pas. Redémarrer et confirmer la clé ;
2. relancer Pixodrome avec les mêmes choix, ou `apply --resume` : le pilote est remplacé. Si l'écran a été manqué, c'est encore le premier passage.

| Cas | Passages |
|---|---|
| un autre pilote est en place, ou l'état d'un autre est indéterminé | deux |
| aucun pilote, ou seulement celui d'une carte retirée | un |
| `secure-boot-mok` est déjà faite, ou Secure Boot est inactif | un |
| « Performance » est déjà en place, même incomplète | un |
| le module du pilote en place manque : le remplacer est la réparation | un |
| Secure Boot refuse à coup sûr le pilote en place, avec tous les noyaux installés (`pixodrome-signatures module`, puis `driver`, rendent 1) | un : la clé et le nouveau pilote ensemble |
| seul le noyau en cours le refuse, comme CachyOS avec une clé de « db » | deux |
| la clé du pilote en place attend l'écran MOK (code 10), ou rien ne répond (126) | deux |
| une clé inconnue est enrôlée, sans copie à comparer (`unverified`) | deux. Si l'assistant root reconnaît la clé locale, le second peut suivre tout de suite, sans redémarrer |
| une ancienne clé d'`akmods` est enrôlée (`replaced`), ou la suppression de la clé locale attend l'écran MOK | deux |

Un pilote que Secure Boot refuse ne marche déjà pas : un écran MOK manqué ne fait rien perdre (décision du mainteneur, 29/12/2026). L'assistant root pose lui-même ces questions, sans croire l'interface. Le plan le dit avec [`nvidia-key-missing`](../docs/plan-json.md#pilote-nvidia-refusé), dont `replaced_by` nomme le nouveau pilote. Un pilote appliqué depuis le démarrage n'est pas jugé : il attend, comme sans réponse.

Le plan et l'assistant root suivent la même règle. L'assistant refuse une liste qui ferait les deux à la fois, et demande à root si la clé est déjà acceptée, sans croire la copie. Une clé qui n'est que dans « db » ne compte pas : voir plus haut.

Testé sur machine simulée, série actuelle et série 580, depuis « Protected Games » et depuis RPM Fusion, écran manqué compris (28/12/2026). En conteneurs Fedora 44 et 45, avec un faux `mokutil`, depuis le vrai pilote de RPM Fusion des deux séries : la demande de clé ne change pas ce pilote, et il est remplacé une fois la clé dans la liste de `shim` (cas `nvidia_rpmfusion` et `nvidia_rpmfusion_580xx`, 28/12/2026). Le passage unique, quand Secure Boot refuse le pilote en place, est aussi essayé en conteneurs, Fedora 44 et 45, série actuelle, avec les mêmes faux outils (cas `nvidia_rpmfusion`, 29/12/2026) : le vrai pilote de Terra remplace celui de RPM Fusion, et sa clé est demandée. Pas encore essayé avec un vrai écran MOK, ni avec une vraie carte.

### Revenir aux jeux protégés

La clé locale n'est pas un choix définitif. Dès qu'elle est enrôlée, avec Secure Boot actif, le plan dit comment revenir aux jeux protégés, avec toutes les cartes (`protected-games-on-request`). Rien ne change sans demande.

L'ordre est fixe, pour que l'ordinateur démarre à chaque étape :

1. le noyau de Fedora par défaut ;
2. avec une carte NVIDIA, « Protected Games » et la clé d'Universal Blue ;
3. la demande de suppression (`akmods-key-removal`), à confirmer à l'écran MOK. Une étape qui échoue avant elle l'annule ;
4. au passage suivant, sans clé inconnue : l'entrée EAC.

L'assistant root refuse toute liste dans un autre ordre. `pixodrome-local-key-removal ask` regarde encore lui-même, en root : le noyau de Fedora est vraiment celui par défaut (`pixodrome-default-kernel fedora is-default`, donc aussi `GRUB_DEFAULT=saved`), et le pilote NVIDIA n'est pas un pilote que cette clé signe. Sinon, il ne demande rien.

**Quelle clé part** : celle d'`akmods` qui est enrôlée, celle d'aujourd'hui ou l'ancienne (`former-local-key.der`), jamais une autre. Une autre clé inconnue reste, et l'entrée EAC reste écartée : le plan le dit (`other-unknown-key`). Avec une carte NVIDIA, « Protected Games » est alors écarté aussi (ADR 0006).

Avec deux cartes NVIDIA de séries différentes, refuser l'un des deux pilotes signés n'amène jamais l'autre : la suppression est alors impossible, sauf si l'utilisateur ajoute lui-même cet autre pilote.

**CachyOS** reste installé. Dès la demande, le plan l'annonce comme refusé (`loses-key`) et montre la commande qui le retire. L'ajouter de nouveau aux choix avant le redémarrage annule la suppression.

**CachyOS et « Performance »**, tous deux signés par cette clé : le même chemin, dans le même ordre. Réactiver Secure Boot ne les retire pas et ne supprime pas la clé : seul l'utilisateur demande ce retour.

**Une ancienne clé personnelle** n'est pas touchée : seule la clé locale part. Le plan continue de la montrer, et dit de la laisser (`keep-it`) si un noyau CachyOS est là, car elle est alors la seule à le signer. Elle n'écarte pas l'entrée EAC, qui vient une fois la clé locale partie ; son effet sur les jeux n'est [pas connu](eac.md#une-clé-personnelle-dans--db--gêne-t-elle-).

**Écran manqué** : la clé reste enrôlée, et le noyau de Fedora démarre. Refaire la demande donne un nouveau code. Un plan sans choix remet plutôt CachyOS par défaut, car la clé le signe encore.

Testé sur ordinateur simulé, cartes AMD, Intel et NVIDIA des deux séries, avec et sans noyau CachyOS, écran confirmé et manqué (`crates/cli/tests/local_key_removal.rs`, 29/12/2026). En conteneurs Fedora 44 et 45, le même jour, carte AMD, vrais noyaux, vraies signatures, vrai `grubby`, faux `mokutil` et firmware simulé (cas `cachyos_local_key`) : la commande refuse tant que CachyOS démarre par défaut ; après une nouvelle clé d'`akmods` et à côté d'une autre clé inconnue, seule l'ancienne est demandée ; écran manqué, puis confirmé. Avec une carte NVIDIA (cas `signed_terra`) : la commande refuse avant le pilote signé, puis tant que le menu de démarrage ne suit pas le noyau par défaut. En machine virtuelle, vrai `shim` et vrai écran MOK, 29/12/2026, Fedora 45, avec et sans fausse carte (essai Y) : la clé quitte vraiment la liste de `shim`, et l'ordinateur démarre à chaque étape.

## Une ancienne clé personnelle : quitter cette clé

Le plan la montre comme un reste (`former-personal-key`), tant qu'elle est dans « db » et que sa clé privée est là. Rien n'est converti d'office, et rien n'est urgent : ce qu'elle a signé démarre tant qu'elle est dans le firmware. L'avertissement `former-personal-key` donne l'étape suivante, une seule à la fois ([codes](../docs/plan-json.md#secure-boot-et-clés)) :

1. activer Secure Boot, s'il ne l'est pas, **sans restaurer les clés d'usine** ;
2. demander la clé locale (`--add secure-boot-mok`), puis la confirmer à l'écran MOK. Écran manqué : la même clé est redemandée ;
3. relancer Pixodrome : `kernel-cachyos-local-signing` signe les noyaux CachyOS. L'ancienne signature reste à côté ;
4. recompiler le pilote « Performance » ou celui de RPM Fusion : `sudo /usr/libexec/pixodrome/pixodrome-driver-key rebuild-local`. Le plan donne la commande, l'utilisateur la lance ;
5. les autres modules d'`akmods` (v4l2loopback, VirtualBox), que Pixodrome ne connaît pas : l'avertissement donne la commande, une boucle sur tous les noyaux. Seul, `akmods --force --rebuild` ne prend que le noyau par défaut et celui en cours (0.6.2-14, conteneur Fedora 44, 29/12/2026) : les modules des autres seraient perdus ;
6. seulement alors, et si on le veut, restaurer les clés d'usine. Elles effacent la clé personnelle, et le reste disparaît du plan.

Pièges :

- **Restaurer les clés d'usine trop tôt** : Secure Boot refuse alors tout ce que cette clé seule a signé.
- **`akmods` signe avec elle** : `mokutil` refuse d'enrôler un certificat déjà dans « db ». `pixodrome-akmods-key mok` crée donc une nouvelle clé (`kmodgenca -a -f`), et ne la remplace pas par un nouveau certificat de l'ancienne. Les liens d'`akmods` ne changent qu'à la fin : si la création échoue, il signe comme avant. L'ancienne paire reste sur le disque.
- **Entre la demande et l'écran MOK**, `akmods` signe déjà avec la nouvelle clé, pas encore acceptée. Un noyau CachyOS mis à jour garde la clé personnelle et démarre. Mais un module compilé à ce moment, pour un nouveau noyau ou un nouveau pilote, ne se charge qu'une fois la clé confirmée. Redémarrer donc sans attendre.
- **Le noyau par défaut** ne change pas pendant ces étapes, même si les fichiers de Pixodrome sont à mettre à jour. En Setup Mode, voir le [ticket nº 151](https://github.com/Chevek/pixodrome/issues/151). Si la clé n'est plus dans le firmware, sa signature ne compte plus, même si le crochet est encore là.
- **Module NVIDIA d'un noyau CachyOS** : ce noyau refuse la clé personnelle, qui n'est que dans « db », même si la clé locale l'a signé lui. Sa mise par défaut (`pixodrome-default-kernel cachyos refresh`) recompile donc ce module si la clé du jour serait acceptée. Une simple mise à jour ne le fait pas. Le module du noyau Fedora attend l'étape 4.
- La clé locale empêche les jeux à EAC v2, ce que la clé personnelle ne fait peut-être pas ([`eac.md`](eac.md#une-clé-personnelle-dans--db--gêne-t-elle-)) : le texte le dit avant.

Vérifié le 29/12/2026 en conteneur, Fedora 44 et 45, vrais paquets, vraies clés et signatures, faux `mokutil` et firmware simulé. Cas `former_personal_key` : noyau LTO et module v4l2loopback signés par la clé personnelle, inchangés après la demande, écran manqué, mise à jour du noyau entre-temps, double signature, puis clés d'usine. Cas `former_personal_key_driver` : pilote de Terra, série actuelle, noyau de Fedora et noyau CachyOS. En machine virtuelle, vrai `shim` et vrai écran MOK, 29/12/2026, Fedora 45 (essai Z) : CachyOS démarre à chaque étape, jusqu'au retrait de la clé personnelle dans le firmware. Pas sur un vrai firmware.

## Comment la clé personnelle est-elle enrôlée ?

`secure-boot-key` crée une clé avec `sbctl`, l'ajoute dans « db » à côté de celles de Microsoft, puis la donne à `akmods`. Les commandes exactes sont dans `modifications.toml`. Pourquoi elles sont ainsi :

- **Setup Mode obligatoire** pour `sbctl enroll-keys`. Hors de cet état, la modification est mise de côté, pas lancée. Une clé déjà dans « db » ne le redemande pas. Si sa vérification ne répond pas, elle est mise de côté aussi.
- **`chattr -i`** sur les fichiers KEK et db : si seule la clé PK est effacée, le noyau protège les fichiers des clés restantes, et `sbctl` s'arrête sur « File is immutable ».
- **`--firmware-builtin`** seulement si `KEKDefault` et `dbDefault` existent : sinon `sbctl` échoue. OVMF ne les a pas, donc le cas où elles existent n'est pas essayé.
- **Clé privée absente** : `sbctl create-keys` ne recrée rien tant que son dossier existe, et réussit pourtant. L'ancien dossier est donc déplacé en `/var/lib/sbctl/keys-before-DATE`, pas supprimé : il peut contenir d'autres clés de l'utilisateur.
- **`sbctl` est retiré ensuite**, sinon il ajouterait une signature au noyau Fedora (voir [`eac.md`](eac.md#quexige-epic-)).
- Tant que la clé est à enrôler, tout ce qu'elle signe est à signer de nouveau dans la même application.

Avec Secure Boot actif, CachyOS ne passe plus par cette clé mais par la [clé locale](#la-clé-locale-dabord). Elle ne sert plus qu'à qui l'a déjà, la demande par son nom, ou choisit CachyOS en Setup Mode. Son parcours tient en deux passages :

1. **Secure Boot actif** : la clé ne vient que sur demande. Ce qui dépend de la clé est mis de côté, le reste est appliqué, puis `pixodrome-cli apply` montre les étapes vers le Setup Mode.
2. **En Setup Mode** : la clé, le noyau et sa signature viennent si l'utilisateur choisit CachyOS. Après l'enrôlement, seul le redémarrage normal est proposé. Si le plan n'enrôle pas de clé, il faut restaurer les clés d'usine pour réactiver Secure Boot.

Setup Mode indéterminé : ce qui en dépend est écarté, sans rien deviner. Pixodrome ne désactive jamais Secure Boot.

**Preuves.** À la main le 25/12/2026 en machine virtuelle Fedora 45, noyau 7.3.10-300.fc45, `sbctl` 0.18-4, `edk2-ovmf` 20261117-3 : enrôlement avec PK seule effacée, et avec toutes les clés absentes ; Secure Boot se réactive seul, le noyau Fedora démarre. Application complète, clé et noyau CachyOS signé : essais A et B, 25 et 27/12/2026. **Jamais sur un vrai firmware.** Le wiki CachyOS signale des échecs de `--firmware-builtin` sur des cartes ASUS et Gigabyte.

## Comment atteindre le Setup Mode, selon la marque ?

En effaçant la clé PK, souvent dans un menu « Custom Mode », qui n'est pas cet état. **Aucun de ces chemins n'est essayé sur un vrai PC** : ils viennent de sources lues le 25/12/2026, et Pixodrome le dit à l'utilisateur. Un chemin faux serait pire qu'une consigne générale : seuls les ordinateurs décrits par une source ont le leur.

| Code | Chemin | À éviter | Source |
|---|---|---|---|
| `asus-desktop` | `F7`, Boot, Secure Boot, Secure Boot Mode = Custom, Key Management, « Clear Secure Boot Keys » | « Install Default Secure Boot Keys » | [ASUS](https://www.asus.com/support/faq/1050047/) |
| `asus-laptop` | `F7`, Security, Secure Boot, Key Management, « Reset To Setup Mode » | « Restore Factory Keys » | même page |
| `msi-desktop` | `F7`, Settings, Security, Secure Boot, Secure Boot Mode = Custom, Key Management, « Provision Factory Default keys » = Disabled, « Delete all Secure Boot variables » | « Enroll all Factory Default keys » | [Manuel MSI des cartes AM5](https://download-2.msi.com/archive/mnu_exe/mb/AMDAM5BIOS.pdf) ; « Provision » vient d'une photo du [wiki CachyOS](https://wiki.cachyos.org/configuration/secure_boot_setup/) |
| `gigabyte-desktop` | Boot, Secure Boot, Secure Boot Mode = Custom, « Reset To Setup Mode » ; refuser « reset without saving », puis Save & Exit, Boot Override | « Restore Factory Keys » | Texte et photo du wiki CachyOS seulement |
| `thinkpad` | Security, Secure Boot, « Reset to Setup Mode » | « Clear All Secure Boot Keys », qui efface aussi dbx ; « Restore Factory Keys » | [Lanzaboote](https://nix-community.github.io/lanzaboote/getting-started/enable-secure-boot.html) |
| `framework-laptop` | « Administer Secure Boot », effacer un par un les éléments de PK, KEK et DB, pas ceux de DBX | « Erase all Secure Boot Settings » ; « Restore Secure Boot to Factory Settings » | Lanzaboote, et [un utilisateur](https://community.frame.work/t/putting-secureboot-into-setup-mode-breaks-several-efi-tools/62033) : après « Erase all », Linux ne lit plus `SetupMode` |
| `null` | Consigne générale, avec les noms possibles | Les trois noms des clés d'usine | |

**Quelle marque ?** Celle de la carte mère (`board_vendor`). Si `sys_vendor` nomme un autre fabricant, il a pu changer le firmware : consigne générale. `chassis_type` sépare fixes et portables, et « ThinkPad » se lit dans `product_version`. Noms lus dans la base matérielle de systemd (Fedora 45) et dans le code du noyau ; que Framework se nomme aussi dans `board_vendor` reste à confirmer.

**Sans chemin, faute de source** : portables MSI et Gigabyte, autres Lenovo, Framework Desktop, mini-PC et tout-en-un. Les documents de Gigabyte et la page ht509044 de Lenovo refusent la lecture automatique : « Restore Factory Keys » des ThinkPad ne vient que de résumés de recherche.

**Conseils de tiers que Pixodrome ne répète pas** : couper le CSM chez Gigabyte (Secure Boot est déjà actif quand ces étapes s'affichent), et « maximum security » chez MSI (wiki CachyOS ; le manuel MSI n'en parle pas).

**La liste des programmes interdits (dbx)** peut partir aussi. Secure Boot ne refuse alors plus les programmes connus comme dangereux.

- MSI : certain, le manuel cite « PK, KEK, db, dbt, dbx ». ASUS : probable, la page annonce « the deletion of all Secure Boot key databases » sans nommer dbx.
- `sbctl enroll-keys --firmware-builtin` ne reprend que db et KEK ([manuel](https://github.com/Foxboron/sbctl/blob/master/docs/sbctl.8.txt)).
- LVFS distribue des mises à jour de dbx signées par la KEK de Microsoft, que Pixodrome enrôle ([`fwupd`](https://github.com/fwupd/fwupd/blob/main/docs/uefi-db.md)). Aucune source ne dit qu'elles rétablissent une liste effacée : l'application ne le promet pas.

## Dell : la clé personnelle seulement sur demande

Certains ordinateurs Dell ne démarrent plus une fois leurs clés effacées, et Pixodrome ne sait pas lesquels sont sûrs. Si `sys_vendor` **ou** `board_vendor` commence par « Dell » ou « Alienware », hors Setup Mode et sans clé déjà enrôlée, la clé et ce qui en dépend sont écartés, sans invitation au Setup Mode. Le noyau Fedora reste.

- **Demander la clé** : ajouter le noyau CachyOS **et** `secure-boot-key` rend le parcours habituel, avec un avertissement dans le plan et juste avant les étapes. L'un sans l'autre ne suffit pas : le noyau seul est écarté, et la clé seule ne vient pas, car rien n'en a besoin (`not-required`).
- **NVIDIA** : « Performance » ajouté sans la clé personnelle est signé par la clé MOK, qui ne demande pas d'effacer de clés.
- **« Reset All Keys »** est le nom Dell du choix à éviter pour garder le Setup Mode ou la clé personnelle. C'est aussi la réparation : il remet les clés d'usine. L'application le montre à qui demande la clé.
- Effacer la clé PK seule, si le firmware le permet : conseil déduit de la page 258764, écrit nulle part et pas essayé.

Pages lues en entier par le mainteneur le 25/12/2026, dans un navigateur, car le site refuse la lecture automatique :

| Page | Modèles | Ce qu'elle dit |
|---|---|---|
| [258764](https://www.dell.com/support/kbdoc/en-us/000258764/) (version 4, 23/10/2026) | XPS 8950 et 8960 | Écran noir et voyant « 3 jaunes, 2 blancs » si « Microsoft Corporation UEFI CA 2011 » ou toutes les clés sont effacées, avec l'écran sur la carte graphique. **Réparable** : brancher l'écran à la sortie vidéo intégrée ; BIOS, Security, « Secure Boot » et « Custom Mode » sur Enabled, « Reset All Keys », Yes, enregistrer, rebrancher l'écran |
| [401256](https://www.dell.com/support/kbdoc/en-us/000401256/) (version 7, 08/06/2026) | Dell 14 DC14255, 14 Plus DB04255 et DB14255, 16 Plus DB16255, Pro 14 Essential PV14255 ; Inspiron 14 5425, 5435, 5445, 7425, 7435 et 7445, 15 3515, 16 5625, 5635 et 7635, et 7415 ; Vostro 15 3515, 5415 et 5515 | Il faut le Custom Mode, toutes les clés effacées **et** certaines versions du BIOS, qui rechargent la PK. « No Bootable Device » ou « Windows Boot Manager has been blocked by the current security policy ». Corrigé par un BIOS plus récent. Réparation : désactiver Secure Boot, « Expert Key Management », « Reset All Keys », réactiver en Deployed Mode |
| [368610](https://www.dell.com/support/kbdoc/en-us/000368610/) (version 2, 23/05/2026) | Toutes depuis 2012, Alienware compris | Ne parle pas d'effacer les clés, mais de « Reset All Keys », qui réécrit « db » depuis celle d'usine. Risque de ne plus démarrer ; désactiver BitLocker avant |

Dans ces menus, PK, KEK, db et dbx sont des entrées séparées d'« Expert Key Management ». Les pages ne montrent « Delete » que pour db. Alienware est inclus par prudence : seule la page 368610 le nomme, et un utilisateur d'un [Alienware 15 R3](https://www.dell.com/community/Alienware/15-R3-erased-secure-boot-values-doesn-t-start/td-p/7616258) signale une panne semblable (lu dans un résumé de recherche). Testé sur machine simulée seulement.

## Comment la clé personnelle est-elle reconnue ?

`sbctl` donne le même nom, « Database Key », à toutes ses clés. Celle d'une autre installation de Linux passerait donc pour la nôtre, et chaque signature échouerait. Deux conditions, lisibles sans root :

1. la clé privée existe : `/var/lib/sbctl/keys/db/db.key`. Le dossier est lisible par tous, pas le fichier (mode 0400), et son existence suffit ;
2. le certificat de `/var/lib/pixodrome/personal-key.pem` est dans la variable `db` du firmware.

**Machine préparée par la première version**, sans copie publique : seul le nom est comparé. La première signature publie la copie, et échoue si le firmware a une autre clé ; l'analyse suivante demande alors d'enrôler la bonne. Un seul échec, jamais répété.

**Piège : pas de `mokutil --db` en root après un enrôlement.** `mokutil` 0.7.2 lit d'abord `/sys/firmware/efi/mok-variables/db`, la copie faite au démarrage et réservée à root, et seulement à défaut `efivars`. Root ne voit donc la nouvelle clé qu'au démarrage suivant, alors qu'un utilisateur ordinaire la voit tout de suite : 5 clés contre 6 au même moment, le 25/12/2026 en machine virtuelle Fedora 45, PK seule effacée. Source : `mok_get_variable` et `list_keys_in_var`, dans `src/util.c` et `src/mokutil.c`. Sans aucune clé au démarrage, il n'y a pas de copie, donc pas d'erreur.

Vérifié le 25/12/2026 en conteneurs Fedora 44 et 45, firmware simulé (cas `secure_boot_key` et `boot_states`) : autre clé du même nom, clé privée absente, clé recréée puis noyau CachyOS signé de nouveau.

## Diagnostiquer : une clé enrôlée n'est pas reconnue comme clé personnelle

Commencer ici, **sans root**, car root peut voir les clés du démarrage précédent :

```bash
/usr/libexec/pixodrome/pixodrome-personal-key; echo $?
pixodrome-cli plan --json | jq '.detections."personal-key"'
```

Code 0 : reconnue. 1 : non, avec la raison. 126 : pas de réponse, sans message. Les deux commandes doivent concorder, sauf dans deux cas : sans UEFI et avec la clé privée, le script rend 126 et le plan `no` ; si les variables du firmware sont illisibles et la clé privée absente, le script rend 1 et le plan `undetermined`. Tout autre écart : la règle a changé dans un seul des deux programmes.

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

`openssl` est installé par `secure-boot-key`, pas par une Fedora ordinaire.

La clé est reconnue, mais autre chose est refusé :

- un pilote NVIDIA : il a été signé avant elle, voir [« Le pilote a été compilé avant la clé »](nvidia.md#le-pilote-a-été-compilé-avant-la-clé-personnelle) ;
- un noyau CachyOS : `sbverify --cert /var/lib/pixodrome/personal-key.pem /boot/vmlinuz-VERSION`, voir [`noyaux.md`](noyaux.md#comment-le-noyau-cachyos-est-il-signé-).

## Après l'enrôlement : réactiver Secure Boot

En machine virtuelle, Secure Boot se réactive seul au redémarrage. Certains vrais firmwares demandent de le faire à la main : l'analyse suivante le vérifie, au lieu de le supposer.

- **Secure Boot actif** : rien n'est demandé.
- **Clé enrôlée, Secure Boot inactif, hors Setup Mode** : une information montre comment le réactiver et propose de redémarrer dans le firmware. Elle s'affiche aussi si l'utilisateur l'a désactivé exprès, ou seulement dans shim (`mokutil --disable-validation`) : il est alors déjà actif dans le firmware, et les étapes disent de ne rien changer.
- **Le plan laisse quelque chose que Secure Boot refuserait** : pas d'invitation. Dès que la clé est enrôlée ou va l'être, le redémarrage normal n'est pas proposé non plus, car il peut réactiver Secure Boot tout seul. Le plan dit quoi faire : appliquer la signature refusée, retirer un noyau CachyOS incompatible après avoir démarré sur Fedora, ou le garder et remettre celui de Fedora par défaut, signer de nouveau un pilote. Un noyau refusé ne compte plus si celui de Fedora est par défaut, ou va l'être.
- La clé enrôlée compte comme Secure Boot actif pour les règles du catalogue : la signature reste retenue, et avec une carte NVIDIA, cette clé n'apporte pas le noyau CachyOS : il lui faut la clé locale.

Ne pas restaurer les clés d'usine : cela effacerait la clé personnelle.

| Code | Réactiver Secure Boot | Source, lue le 25/12/2026 |
|---|---|---|
| `asus-desktop` | `F7`, Boot, Secure Boot, « OS Type » = « Windows UEFI mode » (« Other OS » désactive) ; laisser « Secure Boot Mode » sur Custom | [ASUS](https://www.asus.com/support/faq/1049829/), [ASUS](https://www.asus.com/support/faq/1050047/) et [wiki CachyOS](https://wiki.cachyos.org/configuration/secure_boot_setup/) |
| `asus-laptop` | `F7`, Security, Secure Boot, « Secure Boot Control » = Enabled | [ASUS](https://www.asus.com/support/faq/1050047/) |
| `msi-desktop` | `F7`, Settings, Security, Secure Boot, « Secure Boot » ; laisser « Secure Boot Mode » sur Custom, car Standard charge les clés d'usine | [Manuel MSI](https://download-2.msi.com/archive/mnu_exe/mb/AMDAM5BIOS.pdf) |
| `thinkpad` | Security, Secure Boot, « Secure Boot » | [Lanzaboote](https://nix-community.github.io/lanzaboote/getting-started/enable-secure-boot.html) |
| `framework-laptop` | « Administer Secure Boot », « Enforce Secure Boot » | Lanzaboote, même page |
| `gigabyte-desktop`, `null` | Consigne générale : aucune source ne nomme ce réglage | |

Aucun de ces chemins n'est essayé sur un vrai PC. Pour désactiver, seule la valeur « Other OS » d'ASUS est nommée par une source : ailleurs, le texte ne l'invente pas. Sans clé personnelle, il ne parle pas du mode « Custom ».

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
3. **La clé personnelle est déjà dans le firmware** : ce qu'elle n'a pas signé est un obstacle, et le plan dit quoi faire. Elle ne signe ni « Protected Games » ni le pilote de RPM Fusion : le point 2 vaut alors aussi. « Performance » reste s'il est signé par une clé acceptée.
4. **La clé locale est enrôlée** : elle a signé « Performance » et les noyaux CachyOS, qui restent. Rien n'est à préparer. Si une autre clé a signé ce pilote, le point 2 vaut, avec le noyau Fedora par défaut s'il y a un noyau CachyOS : « Protected Games » ne va pas avec lui.

Dans chacun de ces cas, le redémarrage dans le firmware **n'est pas** proposé :

- une réponse manque sur la présence d'un noyau, d'un pilote ou sur sa signature ;
- une précaution échoue, est refusée ou ne peut pas être établie ;
- un pilote est en cours de compilation ;
- un redémarrage normal doit venir d'abord : demande à l'écran MOK, pilote qui vient d'être remplacé, ou toute autre modification en attente que le noyau par défaut ;
- une application précédente n'a pas abouti, et ce qui manque n'est pas une précaution : appliquer d'abord le plan habituel.

Relancer Pixodrome et répondre de nouveau « changer » ne refait que ce qui manque. Le rappel de réactiver Secure Boot suit les mêmes règles (`not-ready-for-secure-boot`). Un pilote que le plan remplace ne compte plus, même signé par une autre clé ; si son remplacement échoue, aucun redémarrage n'est proposé.

**Avant ce redémarrage, le plan n'annule pas ce qui vient d'être appliqué** : `kernel-cachyos-default` est écarté (`undoes-before-restart`) tant que `kernel-fedora-default` attend, sauf demandé par `--add`. Sinon, relancer Pixodrome sans redémarrer remettait CachyOS par défaut (vu le 26/12/2026, essai I ; correction testée sur machine simulée).

Vérifié en machine virtuelle Fedora 44 et 45, sans carte NVIDIA : les deux sens du changement, et Secure Boot activé sans Pixodrome (essais G, H et J, 26 et 27/12/2026). Avec une fausse carte NVIDIA, Fedora 45 KDE : l'ordre des étapes, une clé redemandée puis acceptée (essai I, 26 et 27/12/2026).

### Quand l'entrée EAC demande-t-elle deux passages ?

Avec NVIDIA et une clé MOK inconnue, l'entrée EAC ne vient qu'une fois cette clé partie, donc après l'écran MOK.

**Secure Boot actif** : ajouter « Protected Games », redémarrer, confirmer les deux demandes, relancer Pixodrome, qui retient l'entrée EAC. Le plan l'annonce, sans parler du firmware. Rien n'est annoncé si l'entrée ne viendrait pas de toute façon : TPM 2.0 ou IOMMU absents, entrée refusée. Testé sur machine simulée (27/12/2026).

**En Setup Mode** :

1. répondre « jeux protégés » à la question sur l'usage : clé d'Universal Blue, « Protected Games », retrait de la clé d'`akmods`. Redémarrer normalement et confirmer les deux demandes. Le redémarrage dans le firmware n'est pas encore proposé ;
2. relancer Pixodrome, toujours en Setup Mode : il retient l'entrée EAC, quelle que soit la réponse, sauf « CachyOS ». Ensuite seulement, restaurer les clés d'usine et activer Secure Boot.

Si seule la suppression a été confirmée, le second passage redemande la clé d'Universal Blue. Si elle ne l'a pas été, l'usage est proposé de nouveau, en deux passages. Pour un code perdu avant le redémarrage, relancer avec l'option `--add` que le texte nomme.

La réponse à cette question ajoute les mêmes modifications que `--add`. Avec NVIDIA, « CachyOS » n'apporte que « Performance », et la question le dit. Un usage impossible n'est pas proposé.

Les demandes MOK marchent aussi quand Secure Boot est inactif : shim ouvre l'écran dès qu'une demande existe (`check_mok_request`, shim 16.1, lu le 27/12/2026). La clé MOK est gardée à part de celles du firmware, et reste après le retour aux clés d'usine. Vérifié le 27/12/2026 en machine virtuelle Fedora 45, avec une fausse carte et une vraie clé d'`akmods` (essai N), jusqu'au module `nvidia` accepté par le noyau. En conteneurs Fedora 44 et 45, avec un faux `mokutil` (cas `signed_rpmfusion`) : le pilote de RPM Fusion est vraiment remplacé, les deux demandes sont faites dans l'ordre, et une clé inconnue arrête tout avant le téléchargement si celle d'`akmods` n'est pas enrôlée, ou s'il en reste une autre à côté d'elle ([`nvidia.md`](nvidia.md#passer-à--protected-games--avec-une-clé-mok-inconnue)).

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
- **Avant le redémarrage, rien ne peut dire « enrôlée »**. `check_pending` lit donc la demande après les commandes, toujours en root, et le bilan dit « demandée », jamais « appliquée ». Un `mokutil` qui réussit sans rien enregistrer est un échec.

### Le code tiré par Pixodrome

L'assistant root tire six lettres et les donne sur l'entrée des commandes, qui les passent à `pixodrome-mok`. À chaque appel, ce script :

1. ignore une clé déjà enrôlée ; s'il ne reste rien à demander, il n'annule rien. Exception : si cette clé attend d'être supprimée, il annule les suppressions en attente, sans code. `--test-key` répond en effet encore « already enrolled » : `pixodrome-mok --trusted` lit donc aussi `--list-delete`, compte une telle clé comme « à faire », et répond « indéterminé » si seul root peut lire `MokDel` ;
2. annule toutes les demandes en attente, puis refait les siennes. Sinon une demande ancienne garderait son code, et l'écran MOK en demanderait deux. Celles d'autres programmes partent aussi : le catalogue en avertit, et le script l'écrit ;
3. vérifie dans `mokutil` que la demande est enregistrée ;
4. supprime le compte à rebours.

**Code perdu** : relancer la même commande avant de redémarrer. Une demande en attente compte comme « à faire », donc elle est refaite avec un nouveau code. Même remède si l'interface s'est fermée avant de montrer le code. Exception : sans Secure Boot, le pilote signé demande lui-même sa clé, et rien n'est à refaire une fois qu'il est là. Choisir alors « Continue boot » : le pilote se charge sans la clé, et le plan la propose une fois Secure Boot actif.

Essayé le 25/12/2026 en conteneurs Fedora 44 et 45 (`tests/containers/apply.sh`), avec le RPM, le vrai assistant, `pkexec` et un faux `mokutil` : le code montré est celui que `mokutil` reçoit, un nouveau à chaque application, absent des journaux, des arguments et de l'environnement de tous les processus. Avec le vrai `mokutil` et l'écran MOK : essais I et N.

## Sources

- Variables de shim : https://github.com/rhboot/shim/blob/main/mok.c
- Lecture du code par `mokutil` : `get_password` et `issue_mok_request` dans https://github.com/lcp/mokutil/blob/0.7.2/src/mokutil.c, `read_hidden_line` dans `src/util.c`
- Clavier de l'écran MOK : https://github.com/rhboot/shim/blob/16.1/MokManager.c, https://github.com/tianocore/edk2/blob/edk2-stable202411/MdeModulePkg/Bus/Usb/UsbKbDxe/KeyBoard.c et https://rpmfusion.org/Howto/Secure%20Boot
- Secure Boot vu par le noyau : `drivers/firmware/efi/libstub/secureboot.c`
- https://onlineservices.epicgames.com/news/introducing-easy-anti-cheat-linux-v2
- https://github.com/ublue-os/akmods
