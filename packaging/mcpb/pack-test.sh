#!/usr/bin/env bash
# The cases of pack.sh's hold on its inputs (AK8-15 of the eighth audit, #566): the bundle is made of the
# binary's commit with nothing uncommitted, this folder's files included, at the start and again before
# packing; and what it puts beside the binary, owner-core's NOTICE among it (#597). On a scratch
# repository with a copy of this folder, a stand-in binary that names the scratch
# commit, and stand-ins for cargo-about and the mcpb tool: no build, no network. macOS arm64 only, as
# pack.sh takes no other binary; the workflow mcpb runs it there.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
[ "$(uname -sm)" = "Darwin arm64" ] || { echo "pack-test: skipped: pack.sh takes a macOS arm64 binary, and this is $(uname -sm)"; exit 0; }
T=$(mktemp -d); trap 'rm -rf "${T:?}"' EXIT
R=$T/r; M=$R/packaging/mcpb; mkdir "$T/bin"
ok() { echo "  PASS $1"; }; bad() { echo "  FAIL $1"; cat "$T/out"; exit 1; }
about=$(sed -n 's/^about_version=//p' "$here/pack.sh")

# the scratch repository: this folder's tracked files, and the files of signer/ that pack.sh reads
fresh() {
  rm -rf "${R:?}"; mkdir -p "$M" "$R/signer/crates/agent-signer" "$R/mobile/owner-core"
  cp "$here"/pack.sh "$here"/launcher.sh "$here"/manifest.template.json "$here"/about.toml "$here"/about.hbs "$M/"
  echo licence > "$R/signer/LICENSE"; echo notice > "$R/signer/NOTICE"; echo "[package]" > "$R/signer/crates/agent-signer/Cargo.toml"
  echo "[package]" > "$R/mobile/owner-core/Cargo.toml"; echo "notice of owner-core" > "$R/mobile/owner-core/NOTICE"
  echo node_modules/ > "$R/.gitignore"
  git -C "$R" init -q; git -C "$R" add -A
  git -C "$R" -c user.name=test -c user.email=test@example.invalid commit -q -m "the release"
  commit=$(git -C "$R" rev-parse HEAD)
  # the mcpb tool, as `npm ci` would leave it: untracked
  mkdir -p "$M/node_modules/@anthropic-ai/mcpb" "$M/node_modules/.bin"
  # packing, it keeps a copy of what it was given, for the case below that reads it
  printf '#!/usr/bin/env bash\n[ "$1" = pack ] && { echo bundle > "$3"; rm -rf "%s"; cp -R "$2" "%s"; }\nexit 0\n' "$T/packed" "$T/packed" > "$M/node_modules/.bin/mcpb"; chmod +x "$M/node_modules/.bin/mcpb"
  printf '#include <stdio.h>\nint main(void) { puts("agent-signer 0.1.0 (commit %s)"); return 0; }\n' "$commit" > "$T/bin.c"
  cc -o "$T/agent-signer" "$T/bin.c"
}
# cargo-about: its version, and a list written where pack.sh asks; with CHANGES set it also changes that file, as a
# dependency's build script could
cat > "$T/bin/cargo" <<STUB
#!/usr/bin/env bash
[ "\$2" = --version ] && { echo "cargo-about $about"; exit 0; }
out=; while [ \$# -gt 0 ]; do [ "\$1" = -o ] && out=\$2; shift; done
echo licences > "\$out"
[ -z "\${CHANGES:-}" ] || echo "# changed under the build" >> "\$CHANGES"
STUB
chmod +x "$T/bin/cargo"; export PATH="$T/bin:$PATH"
pack() { "$M/pack.sh" "$T/agent-signer" 0.1.0 "$T/out-dir" > "$T/out" 2>&1; }
packs() { if pack; then grep -q '^bundle: ' "$T/out" && ok "$1" || bad "$1 (no bundle)"; else bad "$1 (refused)"; fi; }
refuses() { if pack; then bad "$1 (packed)"; fi; grep -qF -- "$2" "$T/out" && ok "$1" || bad "$1 (wrong reason)"; }
uncommitted="with nothing uncommitted under signer mobile/owner-core packaging/mcpb"

fresh; packs "the binary's commit, nothing uncommitted"
# what was packed: the seven files smoke.sh expects of a bundle, each notice its own crate's
holds=$(cd "$T/packed" && find . -type f | sed 's|^\./||' | LC_ALL=C sort | tr '\n' ' ')
[ "$holds" = "LICENSE NOTICE NOTICE-owner-core THIRD-PARTY-LICENSES.txt manifest.json server/agent-signer server/launcher.sh " ] \
  && cmp -s "$T/packed/NOTICE" "$R/signer/NOTICE" && cmp -s "$T/packed/NOTICE-owner-core" "$R/mobile/owner-core/NOTICE" \
  && ok "the bundle holds the seven files, owner-core's NOTICE beside the signer's" || { echo "  FAIL the packed files: $holds"; exit 1; }
for f in launcher.sh manifest.template.json about.toml about.hbs pack.sh; do
  fresh; echo "# changed" >> "$M/$f"; refuses "a changed $f" "$uncommitted"
done
fresh; echo changed >> "$R/signer/LICENSE"; refuses "a changed file under signer/" "$uncommitted"
fresh; echo changed >> "$R/mobile/owner-core/NOTICE"; refuses "a changed NOTICE of owner-core" "$uncommitted"
fresh; git -C "$R" -c user.name=test -c user.email=test@example.invalid commit -q --allow-empty -m "after the build"
refuses "a checkout that moved on from the binary's commit" "must be the binary's commit $commit"
fresh; CHANGES="$M/launcher.sh" refuses "a launcher changed while the bundle was made" "a file changed while the bundle was made"
fresh; CHANGES="$R/signer/NOTICE" refuses "a file of signer/ changed while the bundle was made" "a file changed while the bundle was made"
echo "pack-test: ALL PASS"
