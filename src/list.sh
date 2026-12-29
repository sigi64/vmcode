# Runs on the remote host. The caller prepends ROOTS, FOLDERS, EXCLUDE, DEPTH.
# Prints: last use, project, worktree, branch, path (tab separated).
prune=(-name '.*')
for name in "${EXCLUDE[@]}"; do prune+=(-o -name "$name"); done

for root in "${ROOTS[@]}"; do
    [ -d "$root" ] || { echo "vmcode: no such remote root: $root" >&2; continue; }
    find "$root" -mindepth 1 -maxdepth "$DEPTH" -type d \
        \( -name .git -print -prune -o \( "${prune[@]}" \) -prune \) 2>/dev/null |
        while IFS= read -r git; do printf '%s\t%s\n' "${git%/.git}" "$root"; done
done | awk -F'\t' '!seen[$1]++' |
while IFS=$'\t' read -r repo root; do
    git -C "$repo" worktree list --porcelain 2>/dev/null </dev/null |
    awk -v OFS='\t' '
        /^worktree / { path = substr($0, 10); branch = "(detached)" }
        /^branch /   { branch = $2; sub("^refs/heads/", "", branch) }
        /^$/         { print path, branch }' |
    while IFS=$'\t' read -r path branch; do
        [ -d "$path" ] || continue
        name=${path##*/} dir=$path/.git
        if [ "$path" = "$repo" ]; then name=main; fi
        if [ -f "$dir" ]; then dir=$(sed -n 's/^gitdir: //p' "$dir"); fi
        used=$(stat -c %Y "$dir/index" 2>/dev/null || echo 0)
        printf '%s\t%s\t%s\t%s\t%s\n' "$used" "${repo#"${root%/}"/}" "$name" "$branch" "$path"
    done
done

for pattern in "${FOLDERS[@]}"; do
    compgen -G "$pattern" | while IFS= read -r path; do
        [ -d "$path" ] || continue
        printf '%s\t%s\tmain\t(folder)\t%s\n' "$(stat -c %Y "$path")" "${path#"$HOME"/}" "$path"
    done
done
exit 0
