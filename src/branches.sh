# Runs on the remote host. The caller prepends REPO and HIDDEN.
# First line: the trunk branch. Then one line for each other branch: name,
# commit, commits in total, commits missing from the trunk, trunk commits
# missing here, and all branches contained in it (tab separated).
cd "$REPO" || exit 1
trunk=$(git symbolic-ref -q --short refs/remotes/origin/HEAD)
if [ -z "$trunk" ]; then
    for name in main master; do
        git show-ref -q --verify "refs/heads/$name" && trunk=$name && break
    done
fi
[ -n "$trunk" ] || { echo "vmcode: no main branch in $REPO" >&2; exit 1; }
echo "${trunk#origin/}"

git for-each-ref --format='%(refname:lstrip=2)' refs/heads | while IFS= read -r branch; do
    [ "$branch" != "${trunk#origin/}" ] || continue
    for pattern in "${HIDDEN[@]}"; do
        # shellcheck disable=SC2053 # the pattern is a glob
        [[ $branch != $pattern ]] || continue 2
    done
    ref=refs/heads/$branch
    read -r behind ahead < <(git rev-list --left-right --count "$trunk...$ref")
    printf '%s\t%s\t%s\t%s\t%s\t%s\n' "$branch" "$(git rev-parse "$ref")" \
        "$(git rev-list --count "$ref")" "$ahead" "$behind" \
        "$(git for-each-ref --merged="$ref" --format='%(refname:lstrip=2)' refs/heads | tr '\n' ' ')"
done
