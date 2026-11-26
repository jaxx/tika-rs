#!/usr/bin/env bash
# Generate golden outputs from the Java build (run build-tika.sh first).
#
#   tools/golden/gen.sh detect              # golden/<corpus>/detect.tsv for every corpus
#   tools/golden/gen.sh rmeta <corpus>...   # golden/<corpus>/rmeta/<file>.json
#   tools/golden/gen.sh list                # corpus ids
#
# A corpus is a `src/test/resources/test-documents` directory in the Java
# checkout; its id is the owning module's directory name.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$here/../.." && pwd)"
src="${TIKA_SRC:-C:/projects/claude/tika}"

# See build-tika.sh: the engine lives in WSL, so mounts use /mnt/<drive>.
win() { if command -v cygpath >/dev/null; then echo "${DOCKER_MOUNT_PREFIX-/mnt}$(cygpath -u "$1")"; else echo "$1"; fi; }

# id<TAB>path-relative-to-src, sorted, excluding build output
corpora() {
  (cd "$src" && find . -path '*/target' -prune -o -type d -path '*/src/test/resources/test-documents' -print) \
    | sed 's#^\./##' | while read -r p; do
        id="${p%/src/test/resources/test-documents}"; id="${id##*/}"
        printf '%s\t%s\n' "$id" "$p"
      done | sort
}

mode="${1:-}"; shift || true
jobs=()
case "$mode" in
  list) corpora | cut -f1; exit 0 ;;
  detect)
    while IFS=$'\t' read -r id p; do
      jobs+=("detect /src/$p /golden/$id/detect.tsv")
    done < <(corpora) ;;
  rmeta)
    [ $# -gt 0 ] || { echo "rmeta needs corpus ids (see: gen.sh list)" >&2; exit 2; }
    for want in "$@"; do
      p="$(corpora | awk -F'\t' -v id="$want" '$1==id {print $2}')"
      [ -n "$p" ] || { echo "unknown corpus: $want" >&2; exit 2; }
      rm -rf "$root/golden/$want/rmeta"
      jobs+=("rmeta /src/$p /golden/$want/rmeta")
    done ;;
  *) sed -n '2,9p' "$0"; exit 2 ;;
esac

[ -f "$here/dist/tika-app.jar" ] || { echo "missing dist/tika-app.jar: run build-tika.sh" >&2; exit 1; }
mkdir -p "$root/golden"
cp "$here/dist/VERSION" "$root/golden/TIKA_COMMIT"
{ printf 'id\tpath\n'; corpora; } > "$root/golden/corpora.tsv"
printf '%s\n' "${jobs[@]}" > "$here/dist/jobs.txt"

MSYS_NO_PATHCONV=1 docker run --rm \
  -v "$(win "$src"):/src:ro" \
  -v "$(win "$here"):/gen:ro" \
  -v "$(win "$root/golden"):/golden" \
  eclipse-temurin:21-jdk bash -euc '
    cp /gen/GoldenGen.java /tmp/
    cd /tmp && javac -cp "/gen/dist/tika-app.jar:/gen/dist/lib/*" -d /tmp/cls GoldenGen.java
    tr -d "\r" < /gen/dist/jobs.txt | while read -r job; do
      java -cp "/tmp/cls:/gen/dist/tika-app.jar:/gen/dist/lib/*" GoldenGen $job 2>>/golden/gen.log \
        || echo "FAILED: $job" | tee -a /golden/gen.log
    done
    grep -E "^(detect|rmeta|FAILED)" /golden/gen.log || true
  '
mv -f "$root/golden/gen.log" "$here/dist/gen.log"  # full Java log, kept out of golden/
