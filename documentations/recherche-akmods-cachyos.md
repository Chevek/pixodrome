# `akmods` : paquet de Fedora et paquet du COPR `bieszczaders/kernel-cachyos-lto`

Relevé et essais du 28/12/2026, Fedora 44 et 45, conteneurs podman sans root. Résultats identiques sur les deux versions, sauf mention.
Suite du [ticket nº 108](https://github.com/Chevek/pixodrome/issues/108).

« Essayé » = exécuté ce jour-là. « Lu » = vu dans une source. « Déduit » = ni l'un ni l'autre.

## Conclusion

**L'`akmods` de Fedora ne suffit pas pour le noyau LTO.** Il ne choisit ni Clang ni `ld.lld`, que ce noyau exige : 3 modules sur 3 échouent
(essayé). Celui du COPR les compile tous. Mais ce dernier part d'une base d'octobre 2025 et n'a pas les corrections de Fedora faites depuis.

Exclure `akmods` du COPR corrige la clé MOK, mais empêche tout module akmod de se compiler pour le noyau LTO, sans erreur visible :
`akmods` rend 0 même quand la compilation échoue.

Une machine qui n'a que le noyau LTO et aucun paquet `akmod-*` n'y perd rien (déduit). Le noyau lui-même n'a pas besoin d'`akmods` (lu dans son spec).

## Versions

| | Fedora | COPR |
|---|---|---|
| Version | 0.6.2-14 (F44 : `updates`, F45 : `fedora`) | 0.6.2-22 (aussi -20 et -21, plus anciennes) |
| Construit le | 29/07/2026 | 08/12/2026 |
| Vendeur | Fedora Project | Fedora Copr - user bieszczaders |
| Clé de signature du RPM | F44 `36f612dc…6d9f90a6`, F45 `4f50a611…f577861e` | `b5fd1da2…c0fb12ac` (RSA 2048, expire le 06/01/2029) |
| Signature vérifiée | oui | oui, après import de la clé du COPR |
| Base des scripts | dist-git `3979c17`, 29/07/2026 | dist-git `b68a5b8`, 01/10/2025, plus un patch |
| Changelog | complet | « John Doe, local build » |

Le numéro 22 > 14 ne veut pas dire « plus récent » : le numéro élevé est choisi pour passer devant Fedora
(commit CachyOS `3119522` : « Revert versioning to previous high %release »).

## Différences

Même liste de fichiers, mêmes droits, mêmes propriétaires. Unités systemd, `akmodsbuild`, `akmods-shutdown`, configuration, tmpfiles et
sysusers identiques. Diffèrent : `akmods`, `akmods-ostree-post`, `kmodgenca`, `95-akmodsposttrans.install`, et les pages de manuel
(date, options `--quiet` et `--verbose`).

### Ce que le COPR a en plus

| Changement | Effet |
|---|---|
| `akmods` : si `CONFIG_CC_IS_CLANG=y` dans `/lib/modules/K/build/.config`, exporte `CC=clang CXX=clang++ LD=ld.lld LLVM=1 LLVM_IAS=1` ; sinon les efface | Compile avec Clang pour un noyau Clang, avec GCC pour les autres |
| `akmods-ostree-post` : même détection | Même chose pour Silverblue (non essayé) |

### Ce que Fedora a en plus

| Commit Fedora | Changement | Sans lui (COPR) |
|---|---|---|
| `ebb52e0`, 08/01/2026, rhbz#2416536 | `kmodgenca` met `US` si le pays est vide | `kmodgenca -a` échoue (code 7) avec `C.UTF-8` ou sans langue. Il laisse un fichier `.priv` seul, sans certificat (essayé) |
| `6b27509`, 06/11/2025, PR 26 | Le crochet du noyau teste aussi `system-update-pre.target` | **`akmods@K` est lancé pendant une mise à jour hors ligne**, depuis Fedora 43 |
| `83b5a85`, 04/02/2026, rhbz#2397307 | `rpm -q --nosignature`, entrée `/dev/null` | Risque de « can't create transaction lock » avec rpm 6 (F44 et F45 ont rpm 6). Pas vu pendant ces essais |
| `ec65894`, 08/01/2026 | Nettoyage du cache avec `-mindepth 2` | Le `find` du COPR (`-mindepth 3`) ne trouve jamais les fichiers : `/var/cache/akmods` ne se vide pas |
| `80ff254`, `6615937`, 07/2026, rhbz#2501572 | `bootctl` avant `grubby`, plus de contrôle de `/boot/vmlinuz-*` | Noyau par défaut mal trouvé avec systemd-boot. Avec GRUB : pas d'effet attendu (déduit) |
| `3979c17`, 29/07/2026 | `Requires: (jq if sdubby)` | Dépendance absente, systemd-boot seulement |
| `c95fc6d`, 29/01/2026 | Aide de `--quiet` et `--verbose` | Aide incomplète |

Autres écarts de métadonnées : versions, et un `%pre` vide côté Fedora. Scriptlets `%post`, `%preun`, `%postun` identiques.

Mise à jour hors ligne : la logique du crochet a été essayée avec un faux `systemctl` (`system-update-pre.target` actif, `system-update.target`
inactif). Fedora s'arrête, le COPR lance `restart akmods@K.service --no-block`. Que cet état soit bien celui d'une vraie mise à jour hors
ligne est lu, non essayé : `dnf5-offline-transaction.service` est `After=system-update-pre.target` et `Before=system-update.target`, et
l'auteur de la PR 26 l'a constaté en machine virtuelle. Cela touche la spec #89, qui utilise les transactions hors ligne.

## Origine et raison d'être

Documenté :
- Le spec est `sources/akmods` du dépôt CachyOS/copr-linux-cachyos. Le COPR le construit depuis `master`. Le spec et le patch du RPM source de la
  -22 sont identiques à ceux du dépôt au 27/12/2026.
- But, commit `09dbc9f` (12/01/2025) : « Based on upstream. This package adds support for compiling kernel modules with clang
  via detection through the kernel config ».
- L'archive vient de `github.com/1Naim/akmods`, « akmods source mirror », le dépôt personnel d'un développeur de CachyOS (`f1156ae`). Une version « clang » existait déjà
  dans le COPR le 09/01/2024 (0.5.8-10.clang).
- La -22 (08/12/2026) ajoute `sysusers.d/akmods.conf`, dont l'absence rendait la -21 impossible à installer sur F45 (ticket CachyOS 131).
  Son commentaire dit avoir repris les changements du spec amont. Le spec, oui en partie ; les scripts, non : ils viennent toujours de l'archive 0.6.2.
- La page du COPR avertit que l'activer « may disrupt AKMODs functionality on kernels compiled with GCC ». Avec la -22, un module se compile bien pour
  le noyau GCC de Fedora (essayé avec `xone`).

Vérifié : le contenu de l'archive est identique, fichier par fichier, au commit `b68a5b8` du dist-git de Fedora.
Donc : amont plus ancien, plus un seul patch. Ce n'est pas un fork avec sa propre évolution.

Aucune demande de prise en charge de Clang trouvée parmi les tickets Bugzilla du composant (recherche « clang ») ni dans les titres des 35 PR du dist-git.

Le patch `dkms-clang.patch` du noyau LTO ne choisit pas Clang : il retire seulement des avertissements bloquants.

## Essai réel

Noyau `kernel-cachyos-lto` 7.4.0-5.cachyos1.lto (Clang 22.1.8 sur F44, 23.1.8 sur F45), GCC 16.2.1.
Noyau GCC de contrôle : 7.3.11 de Fedora. Commande : `akmods --force --kernels K --akmod NOM`.

| `akmods` | Noyau | v4l2loopback 0.15.4 | xone 0.6.2 | nvidia 620.85.02 (Terra) |
|---|---|---|---|---|
| Fedora -14 | LTO | échec | échec | échec |
| COPR -22 | LTO | réussi | réussi | réussi |
| Fedora -14 | GCC | – | réussi | – |
| COPR -22 | GCC | – | réussi | – |
| Fedora -14 avec les 5 variables exportées | LTO | – | réussi | – |
| Fedora -14 avec les 5 variables exportées | GCC | – | échec | – |

- `akmods` rend 0 dans **tous** ces cas, échecs compris. Seuls le module absent et le journal `*.failed.log` montrent l'échec.
- Erreurs de v4l2loopback et xone : `gcc: error: unrecognized command-line option '-mretpoline-external-thunk'`, `'-fsplit-lto-unit'`,
  `'-mstack-alignment=8'`, etc., avec `warning: the compiler differs from the one used to build the kernel`.
- nvidia échoue autrement : ses sources passent la compilation avec des messages au format de Clang, puis le `ld` de GNU s'arrête sur
  `nvidia/nv-platform.o: file not recognized: file format not recognized`. Déduit : le module choisit Clang de lui-même, mais pas `ld.lld`,
  et `ld` ne lit pas les objets LTO de Clang.
- Modules du COPR : section `.comment` = Clang de la même version que le noyau ; `vermagic` = `7.4.0-5.cachyos1.lto.fcNN.x86_64 SMP preempt mod_unload`,
  égal à celui d'un module du noyau ; `.gnu.linkonce.this_module` de 0x540 octets, comme lui ; signés en sha256 par la clé d'akmods.
- `xone_gip` compilé par Fedora avec les variables et par le COPR : `.text`, `.init.text`, `.modinfo` et `this_module` identiques. Les variables
  sont donc la seule chose qui manque à Fedora pour ce module.
- Aucun module n'a été chargé : un conteneur ne le permet pas. Le chargement et Secure Boot restent à essayer en machine virtuelle.

Conditions : noyaux installés sans leurs scriptlets, `depmod` lancé à la main, conteneur sans systemd.

### Clé (`kmodgenca -a`)

| Langue | Fedora | COPR |
|---|---|---|
| `LC_ALL=C.UTF-8` | réussi, `C=US` | échec, code 7 |
| aucune | non essayé | échec, code 7 |
| `LC_ALL=en_US.UTF-8`, `glibc-langpack-en` installé | non essayé | réussi, `C=US` |
| `LANG=C.UTF-8 LC_ADDRESS=en_US.UTF-8`, même paquet | non essayé | réussi ; échec sans le paquet |
| `LANG=fr_FR.UTF-8`, `glibc-langpack-fr` | non essayé | réussi, `C=FR` |

`LC_ALL` l'emporte sur `LC_ADDRESS` : il faut le retirer ou le changer. Une clé déjà créée est gardée dans les deux sens du remplacement (essayé).

Pixodrome crée la clé avec les deux paquets, sans installer de langue : `kmodgenca`, un script bash dans les deux cas, demande le pays à `locale`, que `system/pixodrome-akmods-key` remplace par une fonction exportée (`US`, la valeur de secours de Fedora). Vérifié le 28/12/2026 en conteneur, Fedora 44 et 45, avec `LC_ALL=C.UTF-8`, aussi après une création échouée qui a laissé une clé privée seule. La clé signe ensuite un module (v4l2loopback) pour le noyau LTO et un pour celui de Fedora, avec l'`akmods` du COPR (`tests/containers/leftovers.sh`, cas `akmods_cachyos`).

Au démarrage, le service `akmods-keygen@` lance la même commande avec la langue du système. Avec l'`akmods` du COPR, essayé le 28/12/2026 avec un vrai systemd en conteneur (44 et 45) : clé créée avec `en_US.UTF-8` (`C=US`) et `fr_FR.UTF-8` (`C=FR`), `glibc-all-langpacks` installé ; aucune clé avec `C.UTF-8`. Pixodrome ne corrige pas ce dernier cas, rare : il crée la clé lui-même quand il en a besoin.

### Revenir au paquet de Fedora

Avec `excludepkgs=akmods` sur le COPR :
- `dnf upgrade` ne propose plus celui du COPR ;
- `dnf downgrade -y akmods` remet la 0.6.2-14, et `rpm -V` ne signale rien (essayé) ;
- `dnf distro-sync` sans nom et `dnf distro-sync --from-repo=fedora,updates akmods` le proposent aussi (`--assumeno`) ;
- **piège** : `dnf distro-sync akmods` répond « Nothing to do », et `dnf install --allow-downgrade --from-repo=…` dit qu'il est déjà installé.

## Choix possibles (déduit)

Retenu le 28/12/2026 pour le ticket nº 108 : le choix 1. Le choix 2, première piste du ticket, est écarté : il empêche sans message de compiler un module pour ce noyau.

1. Garder celui du COPR et créer la clé avec une langue qui a un pays. Les modules se compilent, mais le lancement pendant une mise à jour hors ligne reste.
2. Exclure celui du COPR. Clé et mises à jour hors ligne corrigées, mais aucun module akmod pour le noyau LTO, sans message.
3. Exclure celui du COPR et fournir les variables à celui de Fedora **par noyau**. Les exporter pour tout le service casse les noyaux GCC (essayé). Mécanisme
   à concevoir : rien de tel n'a été essayé.
4. Demander à CachyOS de repartir du dist-git actuel, ou à Fedora de reprendre la détection de Clang (quelques lignes). C'est la correction de fond.

### Effet sur la mise à jour préalable

Le lancement pendant une mise à jour hors ligne est accepté, et seulement documenté (28/12/2026). [déduit] :

- le module NVIDIA de Terra entre dans la même transaction que son noyau : `akmods` le trouve et n'a rien à compiler ;
- la compilation d'un autre module akmod peut être coupée par le redémarrage qui suit. Il est alors compilé au démarrage suivant, comme avec `akmods` de Fedora ;
- le noyau LTO, seul à venir de ce COPR, n'est pas proposé avec une carte NVIDIA que Pixodrome prend en charge.

Signalé à CachyOS le 28/12/2026 ([leur ticket nº 137](https://github.com/CachyOS/copr-linux-cachyos/issues/137)) : le test de `system-update-pre.target`, corrigé dans Fedora 43, manque dans leur crochet.

`bieszczaders/kernel-cachyos-addons` contient aussi `dwarves` et `libdwarves`, 1.31-1 contre 1.32-1 dans Fedora 44 et 45 (dépôts lus le 28/12/2026). Ils ne remplaceraient ceux de Fedora que s'ils devenaient plus récents. Ils ne sont pas exclus : quatre modifications activent ce dépôt, et chacune devrait le faire.

## Sécurité, faits seulement

- Rien de suspect trouvé : la seule différence avec du code publié par Fedora est le patch Clang, lu en entier.
- Mêmes droits que celui de Fedora : `akmods` tourne en root, la compilation sous l'utilisateur `akmods`, puis `dnf --nogpgcheck` installe le résultat.
- L'archive est téléchargée pendant la construction (`_disable_source_fetch 0`), depuis le compte GitHub personnel d'un développeur, sans empreinte
  dans le spec. Une étiquette git peut être déplacée. L'archive actuelle est saine (comparaison ci-dessus).
- Le COPR se reconstruit depuis `master` (`auto_rebuild`), réseau permis (`enable_net`).
- Dépôt : `gpgcheck=1`, `repo_gpgcheck=0`, comme tout COPR. La clé est celle du projet COPR.
- Le paquet remplace celui de Fedora sans autre avertissement que la ligne « replacing akmods » de DNF.
- Plus faible : 14 mois sans les corrections de scripts de Fedora. Celles relevées ci-dessus sont des corrections de fonctionnement ; aucune n'est présentée comme une faille.

## Sources (lues le 28/12/2026)

- https://copr.fedorainfracloud.org/coprs/bieszczaders/kernel-cachyos-lto/ et son API (`package/list`, `build/list`)
- https://github.com/CachyOS/copr-linux-cachyos, `sources/akmods` et `sources/kernel-cachyos-bore/kernel-cachyos-lto.spec`, au commit `b29d451` ; ticket 131
- https://github.com/1Naim/akmods, étiquette 0.6.2
- https://src.fedoraproject.org/rpms/akmods, branches f44 et f45 (même commit `3979c17`), PR 26
- https://github.com/CachyOS/kernel-patches, `7.4/misc/dkms-clang.patch`
- https://bugzilla.redhat.com/2416536 et 2397307

## Diff réel des scripts (`-` Fedora 0.6.2-14, `+` COPR 0.6.2-22)

```diff
--- fed/usr/bin/akmods
+++ cop/usr/bin/akmods
@@ -167,25 +167,15 @@
 	fi
 }
 
-rpm_query ()
-{
-	# Wrapper to "rpm -q":
-	#  - prevents rpm to take a read lock of its database: messages: "error: can't create transaction lock ..."
-	#  - redirects stdin to /dev/null: to be sure to have the same behavior being on a tty or not
-	# See rhbz#2397307
-	akmods_echo 1 4 "${FUNCNAME[0]} $*"
-	rpm -q --nosignature "$@" < /dev/null
-}
-
 cleanup_cachedir ()
 {
 	local excluded
 	excluded=$(find /boot -name 'vmlinuz-*' '!' -name '*rescue*' 2>/dev/null | sed 's/.*vmlinuz-//')
 	local -a file_list
-	mapfile -t file_list < <(find /var/cache/akmods -mindepth 2 -type f -not -name .last.log 2>/dev/null | grep -Fv -f <(echo "${excluded}"))
+	mapfile -t file_list < <(find /var/cache/akmods -mindepth 3 2>/dev/null | grep -Fv -f <(echo "${excluded}"))
 	for one_file in "${file_list[@]}"; do
 		if grep -q ".*\.rpm$" <<< "${one_file}" ; then
-			if ! rpm_query "$(basename "${one_file%.rpm}")" >/dev/null ; then
+			if ! rpm -q "$(basename "${one_file%.rpm}")" >/dev/null ; then
 				rm -f "${one_file}"
 			fi
 		else
@@ -295,13 +285,17 @@
 	# IMPORTANT: "bootctl is-installed" check that systemd-boot is installed only.
 	# It doesn't check if systemd-boot is the default loader.
 	# So we assume grubby results if available
-	if bootctl is-installed >/dev/null 2>&1 ; then
+	if command -v grubby >/dev/null 2>&1 ; then
+		default_kernel=$(grubby --default-kernel | sed -e 's/^.*vmlinuz-//')
+	elif bootctl is-installed >/dev/null 2>&1 ; then
 		# Leave jq as optional - isDefault requires systemd 253
 		if command -v jq >/dev/null ; then
-			default_kernel="$(bootctl list  --json=short 2>/dev/null |jq -r '.[] | select(.isDefault).version')"
+			default_kernel="$(bootctl list  --json=short | jq -r '.[] | select(.isDefault).version')"
+			# Validate the result or discard - rhbz#2270414
+			if [[ ! -f /boot/vmlinuz-"${default_kernel}" ]] ; then
+				default_kernel=""
+			fi
 		fi
-	elif command -v grubby >/dev/null 2>&1 ; then
-		default_kernel=$(grubby --default-kernel | sed -e 's/^.*vmlinuz-//')
 	else # They use neither systemd-boot nor grub2
 		echo -n "Unable to figure out the default kernel" >&2
 		echo_warning ; echo
@@ -329,6 +323,7 @@
 	local this_kmodname=${2}
 	local this_kmodsrpm=${3}
 	local this_kmodverrel=${4}
+	unset CC CXX LD LLVM LLVM_IAS
 
 	if [[ ! -r "${this_kmodsrpm}" ]] ; then
 		akmods_echo 2 1 "ERROR: ${this_kmodsrpm} not found."
@@ -360,6 +355,16 @@
 		return 1
 	fi
 
+	if [ -e "/lib/modules/${this_kernelver}/build/.config" ]; then
+		if grep -q CONFIG_CC_IS_CLANG=y "/lib/modules/${this_kernelver}/build/.config"; then
+			export CC=clang
+			export CXX=clang++
+			export LD=ld.lld
+			export LLVM=1
+			export LLVM_IAS=1
+		fi
+	fi
+
 	# akmods_echo will log to this file from now on as well
 	kmodlogfile="/var/cache/akmods/${this_kmodname}/.last.log"
 
@@ -472,10 +477,10 @@
 	local kmodpackage
 	# Weak module symlink case
 	if [ -n "${kmodpackage_file}" ] && [ -h "${kmodpackage_file}" ] && echo "${kmodpackage_file}" | grep -q "weak-updates" ; then
-		kmodpackage="$(rpm_query -f "$(readlink -e "${kmodpackage_file}")" 2> /dev/null)"
+		kmodpackage="$(rpm -qf "$(readlink -e "${kmodpackage_file}")" 2> /dev/null)"
 	# Regular module file case
 	else
-		kmodpackage="$(rpm_query -f "/lib/modules/${this_kernelver}/extra/${this_kmodname}/" 2> /dev/null)"
+		kmodpackage="$(rpm -qf "/lib/modules/${this_kernelver}/extra/${this_kmodname}/" 2> /dev/null)"
 	fi
 	if [[ ! -n "${kmodpackage}" ]] ; then
 		# seems we didn't get what we wanted
@@ -484,9 +489,9 @@
 		return 0
 	fi
 	local kmodver
-	kmodver=$(rpm_query --qf '%{EPOCH}:%{VERSION}-%{RELEASE}\n' "${kmodpackage}" | sed 's|(none)|0|; s!\.\(fc\|el\|lvn\)[0-9]*!!g')
+	kmodver=$(rpm -q --qf '%{EPOCH}:%{VERSION}-%{RELEASE}\n' "${kmodpackage}" | sed 's|(none)|0|; s!\.\(fc\|el\|lvn\)[0-9]*!!g')
 	local akmodver
-	akmodver=$(rpm_query -p --qf '%{EPOCH}:%{VERSION}-%{RELEASE}\n' /usr/src/akmods/"${this_kmodname}"-kmod.latest | sed 's|(none)|0|; s!\.\(fc\|el\|lvn\)[0-9]*!!g')
+	akmodver=$(rpm -qp --qf '%{EPOCH}:%{VERSION}-%{RELEASE}\n' /usr/src/akmods/"${this_kmodname}"-kmod.latest | sed 's|(none)|0|; s!\.\(fc\|el\|lvn\)[0-9]*!!g')
 
 	rpmdev-vercmp "${kmodver}" "${akmodver}" &>/dev/null
 	local retvalue=$?
@@ -546,7 +551,7 @@
 			fi
 
 			local this_kmodverrel
-			this_kmodverrel="$(rpm_query -p --qf '%{VERSION}-%{RELEASE}' "${akmods_kmodfile}" | sed 's!\.\(fc\|el\|lvn\)[0-9]*!!g' )"
+			this_kmodverrel="$(rpm -qp --qf '%{VERSION}-%{RELEASE}' "${akmods_kmodfile}" | sed 's!\.\(fc\|el\|lvn\)[0-9]*!!g' )"
 			if [[ ! -n "${alwaystry}" ]] && [[ -e "/var/cache/akmods/${this_kmodname}/${this_kmodverrel}-for-${this_kernelver}".failed.log ]] ; then
 				akmods_echo 1 2 -n "Ignoring ${this_kmodname}-kmod as it failed earlier"
 				akmods_echo 1 2 --warning
@@ -598,8 +603,6 @@
 	echo "                        (formatted the same as 'uname -r' would produce)"
 	echo " --rebuild           -- rebuild all, even if they are up to date"
 	echo " --akmod <akmod>     -- build and install only akmod <akmod>"
-	echo " --quiet"
-	echo " --verbose"
 }
 
 
--- fed/usr/bin/akmods-ostree-post
+++ cop/usr/bin/akmods-ostree-post
@@ -76,10 +76,19 @@
 create_tmpdir
 
 for kernel in ${kernels} ; do
+	kernel_config=/lib/modules/$kernel/build/.config
 	echo "Building ${srpm} for kernel ${kernel}"
 	# Note: This builds as root, but this is pretty safe because its happening in the ostree %post sandbox.
 	#       In fact, given that /usr is a rofiles-fuse mount no other user can access /usr in this sandbox anyway.
-	akmodsbuild --quiet --kernels "${kernel}" --outputdir "${tmpdir}results" --logfile "${tmpdir}/akmodsbuild.log" "${srpm}"  2>&1
+	if [ -e "$kernel_config" ]; then
+		if grep -q CONFIG_CC_IS_CLANG=y "$kernel_config"; then
+			env CC=clang CXX=clang++ LD=ld.lld LLVM=1 LLVM_IAS=1 akmodsbuild --quiet --kernels "${kernel}" --outputdir "${tmpdir}results" --logfile "${tmpdir}/akmodsbuild.log" "${srpm}" 2>&1
+		else
+			akmodsbuild --quiet --kernels "${kernel}" --outputdir "${tmpdir}results" --logfile "${tmpdir}/akmodsbuild.log" "${srpm}" 2>&1
+		fi
+	else
+		akmodsbuild --quiet --kernels "${kernel}" --outputdir "${tmpdir}results" --logfile "${tmpdir}/akmodsbuild.log" "${srpm}" 2>&1
+	fi
 	returncode=$?
 	if (( returncode != 0 )); then
 		finally 1
--- fed/usr/bin/kmodgenca
+++ cop/usr/bin/kmodgenca
@@ -433,12 +433,6 @@
             # Set '-batch' argument.
             AUTOMATIC_BUILD_OPTION="-batch"
 
-            local cert_country_code=$(locale country_ab2)
-            if [[ -z ${cert_country_code} ]]; then
-                echo -e "${BOLD_YELLOW_TEXT}WARNING:${CLEAR_TEXT} COULD NOT DETECT COUNTRY CODE FROM LOCALE; USING FALLBACK VALUE: US" >&2
-                cert_country_code=US
-            fi
-
             # Utilise default values if 'AUTOMATIC_BUILD' is equal to '1'.
             # - Set OpenSSL field values.
             # - Comment default and min/max values.
@@ -447,7 +441,7 @@
                 -e "s#\(emailAddress *= \).*#\1akmods@${cert_hostname}#" \
                 -e "s#\(localityName *= \).*#\1None#" \
                 -e "s#\(stateOrProvinceName *= \).*#\1None#" \
-                -e "s#\(countryName *= \).*#\1${cert_country_code}#" \
+                -e "s#\(countryName *= \).*#\1$(locale country_ab2)#" \
                 -e "s#\(commonName *= \).*#\1${KEYNAME}#" \
                 -e "s/^[^#]*_default *= /#&/" \
                 -e "s/^[^#]*_min/#&/" \
--- fed/usr/lib/kernel/install.d/95-akmodsposttrans.install
+++ cop/usr/lib/kernel/install.d/95-akmodsposttrans.install
@@ -42,7 +42,7 @@
 case "${COMMAND}" in
 	add)
 		# Exit early if system-update.target is active - rhbz#1518401
-		/usr/bin/systemctl -q is-active system-update-pre.target system-update.target
+		/bin/systemctl is-active system-update.target &>/dev/null
 		RET=$?
 
 		[[ $RET == 0 ]] && exit 0
```
