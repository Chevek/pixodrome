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
# - The packages that rpm builds, the module among them, are compressed less: 17 s for the series 580.
set -euo pipefail
[[ -e /run/.containerenv && ! -e /etc/ccache.conf ]] || { echo "only once, in a container" >&2; exit 1; }

dnf install -y --setopt=install_weak_deps=False ccache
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

printf '%s\n' '%_binary_payload w1.zstdio' '%_source_payload w1.zstdio' > /etc/rpm/macros.trials
