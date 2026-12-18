#!/usr/bin/env bash

set -euo pipefail

cd "$(git rev-parse --show-toplevel)"

revisions=scripts/fixture-revisions.txt
updated_revisions="$(mktemp "$revisions.XXXXXX")"
trap 'rm -f -- "$updated_revisions"' EXIT

remote_revision() {
    local repo="$1"
    local remote_head latest
    remote_head="$(git ls-remote --exit-code "https://github.com/$repo.git" HEAD)" || return 1
    read -r latest _ <<< "$remote_head"
    if [[ ! "$latest" =~ ^[0-9a-f]{40}$ ]]; then
        echo "Invalid upstream HEAD for $repo: $remote_head" >&2
        return 1
    fi
    printf '%s\n' "$latest"
}

# Source offsets in the ESTree reference ASTs depend on these exact commits.
read -r _ estree_repo estree_ref estree_policy <<< "$(awk '$1 == "estree-conformance" { print; exit }' "$revisions")"
if [[ -z "$estree_repo" || ! "$estree_ref" =~ ^[0-9a-f]{40}$ ]]; then
    echo "Missing or invalid estree-conformance pin in $revisions" >&2
    exit 1
fi
estree_latest="$estree_ref"
if [[ "$estree_policy" != fixed ]]; then
    estree_latest="$(remote_revision "$estree_repo")"
fi
source_revisions="$(
    curl -fsSL --retry 3 "https://raw.githubusercontent.com/$estree_repo/$estree_latest/package.json" |
        node --input-type=module -e '
import { readFileSync } from "node:fs";

const manifest = readFileSync(process.argv[1], "utf8").trim().split("\n");
const repositories = new Map(manifest.map((line) => line.trim().split(/\s+/)));
const { scripts } = JSON.parse(readFileSync(0, "utf8"));
const revisions = ["test262", "typescript"].map((name) => {
    const scriptName = `clone-${name}`;
    const url = `https://github.com/${repositories.get(name)}.git`;
    const script = scripts?.[scriptName];
    const match = typeof script === "string" && script.match(/(?:^|\s)(\S+)\s+([a-f0-9]{40})\s*$/);
    if (match?.[1] !== url) {
        throw new Error(`Invalid ESTree source pin in scripts.${scriptName}: expected ${url} and a commit SHA`);
    }
    return match[2];
});
console.log(revisions.join("\n"));
' "$revisions"
)"
{
    read -r test262_latest
    read -r typescript_latest
} <<< "$source_revisions"

while read -r name repo ref policy; do
    case "$name" in
        estree-conformance) latest="$estree_latest" ;;
        test262) latest="$test262_latest" ;;
        typescript) latest="$typescript_latest" ;;
        *)
            latest="$ref"
            if [[ "$policy" != fixed ]]; then
                latest="$(remote_revision "$repo")"
            fi
            ;;
    esac
    if [[ "$policy" == fixed && "$latest" != "$ref" ]]; then
        echo "ESTree requires $name at $latest, but $name is fixed at $ref" >&2
        exit 1
    fi
    if [[ "$ref" != "$latest" ]]; then
        echo "Updating $name: $ref -> $latest" >&2
    fi
    printf '%s %s %s%s\n' "$name" "$repo" "$latest" "${policy:+ $policy}"
done < "$revisions" > "$updated_revisions"

if cmp -s "$revisions" "$updated_revisions"; then
    echo "Fixture revisions are up to date."
    exit 0
fi

chmod 644 "$updated_revisions"
mv -- "$updated_revisions" "$revisions"
