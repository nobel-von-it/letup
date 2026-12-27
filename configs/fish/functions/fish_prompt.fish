function fish_prompt --description 'Write out the prompt'
    set -l laststatus $status
    set -l vcs_info

    # В jj-репозиториях показываем состояние jj, а не git
    if command -q jj
        and command jj --ignore-working-copy root >/dev/null 2>&1
        set -l parts (
            command jj log -r @ --no-graph -T '"|" ++ change_id.short(4) ++ "|" ++ bookmarks.join(",") ++ "|" ++ if(empty, "", "*")' 2>/dev/null | string split '|'
        )
        if test (count $parts) -ge 4
            set -l change_id $parts[2]
            set -l bookmarks $parts[3]
            set -l dirty $parts[4]
            set -l label $change_id
            if test -n "$bookmarks"
                set label "$bookmarks@$change_id"
            end
            set -l dirty_mark ''
            if test -n "$dirty"
                set dirty_mark (set_color green)'*'
            end
            set vcs_info "(jj$dirty_mark"(set_color blue)"$label"(set_color white)")"
        end
    end

    # Fallback для обычных git-репозиториев без jj
    if test -z "$vcs_info"
        if command git rev-parse 2>/dev/null
            set -l git_branch (
                command git symbolic-ref HEAD 2>/dev/null | string replace 'refs/heads/' ''
                or command git describe HEAD 2>/dev/null
                or echo unknown
            )
            set git_branch (set_color -o blue)"$git_branch"
            set -l git_status
            if command git rev-parse --quiet --verify HEAD >/dev/null
                and not command git diff-index --quiet HEAD --
                for i in (command git status --porcelain | string sub -l 2 | sort | uniq)
                    switch $i
                        case "."
                            set git_status "$git_status"(set_color green)✚
                        case " D"
                            set git_status "$git_status"(set_color red)✖
                        case "*M*"
                            set git_status "$git_status"(set_color green)✱
                        case "*R*"
                            set git_status "$git_status"(set_color purple)➜
                        case "*U*"
                            set git_status "$git_status"(set_color brown)═
                        case "??"
                            set git_status "$git_status"(set_color red)≠
                    end
                end
            else
                set git_status (set_color green):
            end
            set vcs_info "(git$git_status$git_branch"(set_color white)")"
        end
    end

    # Disable PWD shortening by default.
    set -q fish_prompt_pwd_dir_length
    or set -lx fish_prompt_pwd_dir_length 0

    set_color -b black
    printf '%s%s%s%s%s%s%s%s%s%s%s%s%s' (set_color -o white) '❰' (set_color green) $USER (set_color white) '❙' (set_color yellow) (prompt_pwd) (set_color white) $vcs_info (set_color white) '❱' (set_color white)
    if test $laststatus -eq 0
        printf "%s✔%s≻%s " (set_color -o green) (set_color white) (set_color normal)
    else
        printf "%s✘%s≻%s " (set_color -o red) (set_color white) (set_color normal)
    end
end
