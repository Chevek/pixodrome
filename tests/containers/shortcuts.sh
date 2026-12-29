#!/usr/bin/bash
# Makes the preparation of a trial and the builds of modules faster, without deciding a result: the
# same commands of the same packages run afterwards, with less to do. To run once, as root, in a new
# container of leftovers.sh or nvidia-update.sh, where /var/cache/compiled is $cache/compiled.
# GitHub never uses it: every night, everything is made again there (has_shortcuts, in common.sh).
#
# - gcc and clang give back, by ccache, what they made from the same options and the same content of
#   the source and of all its headers, with the same compiler and assembler: a new driver, a new
#   kernel or a broken header is compiled. A failure is never kept. make, the links, the signature,
#   the package and its installation stay real.
# - depmod gives back what it made from the same content of the same modules. The packages of one
#   kernel run it four times, 3 s each.
# - The packages that rpm builds, the module among them, are compressed less: 17 s for the series 580.
# - dracut makes the same startup image, compressed less, and does not list its files in the log.
# - akmods does not leave its failure for 7 s on the screen of the startup.
set -euo pipefail
[[ -e /run/.containerenv && ! -e /etc/ccache.conf ]] || { echo "only once, in a container" >&2; exit 1; }
mkdir -p /var/cache/depmod /etc/dracut.conf.d

dnf install -y --setopt=install_weak_deps=False ccache kmod
for compiler in gcc g++ cc c++ clang clang++; do ln -s /usr/bin/ccache "/usr/local/bin/$compiler"; done
# akmods builds in a directory of /tmp whose name changes. The time of the headers does not matter, as
# their content does.
cat > /etc/ccache.conf <<'END'
cache_dir = /var/cache/compiled/ccache
umask = 000
max_size = 5G
base_dir = /tmp
hash_dir = false
sloppiness = include_file_mtime,include_file_ctime
extra_files_to_hash = /usr/bin/as
END

# In place of the link to kmod. An update of kmod puts the link back.
rm /usr/sbin/depmod
cat > /usr/sbin/depmod <<'END'
#!/usr/bin/bash
real() { (exec -a depmod /usr/bin/kmod "$@"); }
map=/dev/null
case "$#$1" in
    2-a) kernel="$2" ;;
    3-aeF) map="$2" kernel="$3" ;;
    *) real "$@"; exit ;;
esac
modules=(-name '*.ko' -o -name '*.ko.*' -o -name modules.order -o -name modules.builtin -o -name modules.builtin.modinfo)
made=(modules.{alias,alias.bin,builtin.alias.bin,builtin.bin,dep,dep.bin,devname,softdep,symbols,symbols.bin,weakdep})
cd "/lib/modules/$kernel" 2> /dev/null || { real "$@"; exit; }
key="$({
    echo "$1"
    cat "$map" /usr/bin/kmod /usr/lib64/libkmod.so.2 /etc/depmod.d/* /usr/lib/depmod.d/* /run/depmod.d/* 2> /dev/null
    find -L . \( -name build -o -name source \) -prune -o \( "${modules[@]}" \) -type f -print0 | sort -z | xargs -0r sha256sum
} | sha256sum | cut -d ' ' -f 1)"
# Those of a module that was built here are only for this container: each one has another signature.
kept=/var/cache/compiled/depmod
[[ -z $(find -L extra updates weak-updates -name '*.ko*' -print -quit 2> /dev/null) ]] || kept=/var/cache/depmod
if [[ -d $kept/$key ]]; then cp "$kept/$key"/modules.* .; exit; fi
messages="$(real "$@" 2>&1)" || { code=$?; printf '%s\n' "$messages" >&2; exit "$code"; }
if [[ -n $messages ]]; then printf '%s\n' "$messages" >&2; exit; fi
new="$(mktemp -d "$kept/new.XXXXXXXX")" && chmod 755 "$new" && cp "${made[@]}" "$new" 2> /dev/null && mv -T "$new" "$kept/$key" 2> /dev/null ||
    rm -rf "$new"
exit 0
END
chmod +x /usr/sbin/depmod

printf '%s\n' '%_binary_payload w1.zstdio' '%_source_payload w1.zstdio' > /etc/rpm/macros.trials
printf '%s\n' 'compress="zstd -1 -T0"' 'sysloglvl="4"' > /etc/dracut.conf.d/90-trials.conf

# The services of systemd do not have the environment of the container.
mkdir -p /etc/systemd/system.conf.d
printf '%s\n' '[Manager]' DefaultEnvironment=HARDLINK=no > /etc/systemd/system.conf.d/90-trials.conf

cat > /usr/local/bin/sleep <<'END'
#!/usr/bin/bash
{ read -r parent < "/proc/$PPID/comm"; } 2> /dev/null
[[ $parent != akmods ]] || exit 0
exec /usr/bin/sleep "$@"
END
chmod +x /usr/local/bin/sleep
