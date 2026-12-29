# Fuzzy completion for vmcode: one match is inserted, more open an fzf menu.
_vmcode() {
    local cur=${COMP_WORDS[COMP_CWORD]} first=1 candidates choice
    COMPREPLY=()
    while ((first < COMP_CWORD)) && [[ ${COMP_WORDS[first]} == -* ]]; do ((first++)); done

    if [[ $cur == -* ]]; then
        COMPREPLY=($(compgen -W '--print --tree --help' -- "$cur"))
        return
    elif ((COMP_CWORD == first)); then
        candidates=$(vmcode --complete-projects 2>/dev/null)
    elif ((COMP_CWORD == first + 1)); then
        candidates=$(vmcode --complete-worktrees "${COMP_WORDS[first]}" 2>/dev/null)
    fi
    [[ -n $candidates ]] || return

    choice=$(fzf --query="$cur" --select-1 --exit-0 --height=40% --layout=reverse \
        --bind=tab:down,btab:up <<<"$candidates")
    [[ -n $choice ]] && COMPREPLY=("$choice")
    # fzf drew over the prompt: ask the terminal for a reply that redraws it.
    printf '\e[5n'
}
bind '"\e[0n": redraw-current-line' 2>/dev/null
complete -F _vmcode vmcode
