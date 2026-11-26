#!/usr/bin/env bash
# Build tika-app from the local Java checkout inside Docker.
# Output: tools/golden/dist/tika-app.jar (+ dist/VERSION with the git commit).
# Usage: tools/golden/build-tika.sh [path-to-tika-checkout]
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
src="${1:-${TIKA_SRC:-C:/projects/claude/tika}}"
mkdir -p "$here/dist"
# Docker here is an engine inside WSL (context "ubuntu-wsl", ssh), so mounts
# need WSL paths: C:/x -> /mnt/c/x. Set DOCKER_MOUNT_PREFIX="" for Docker Desktop.
win() { if command -v cygpath >/dev/null; then echo "${DOCKER_MOUNT_PREFIX-/mnt}$(cygpath -u "$1")"; else echo "$1"; fi; }
commit="$(git -C "$src" rev-parse HEAD)"
# MSYS_NO_PATHCONV keeps Git Bash from mangling the /container paths.
MSYS_NO_PATHCONV=1 docker run --rm \
  -v "$(win "$src"):/src:ro" \
  -v tika-rs-m2:/root/.m2 \
  -v "$(win "$here/dist"):/out" \
  eclipse-temurin:21-jdk bash -euc '
    mkdir /build
    # Copy without .git; building on the Windows bind mount is very slow.
    tar -C /src --exclude=.git -cf - . | tar -C /build -xf -
    cd /build
    sed -i "s/\r$//" mvnw
    sh mvnw -B -q clean install -Pfast -pl tika-app -am
    rm -rf /out/lib && cp -r tika-app/target/lib /out/lib
    cp "$(ls tika-app/target/tika-app-*.jar | grep -v -e tests -e sources | head -1)" /out/tika-app.jar
  '
echo "$commit" > "$here/dist/VERSION"
echo "built tika-app.jar from $commit"
