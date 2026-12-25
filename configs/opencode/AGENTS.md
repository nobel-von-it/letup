# Fast Rust CLI tools

Prefer these when running shell commands (unless a script or task explicitly
requires GNU/POSIX syntax):

- search file contents: `rg` instead of `grep` / `egrep` / `fgrep`
  (respects `.gitignore`; add `-uuu` to include hidden or ignored files)
- find files: `fd` instead of `find`
  (`fd -e rs` for `find -name '*.rs'`; add `--hidden --no-ignore` when needed)
- list directories: `eza` instead of `ls`, `eza --tree` instead of `tree`
- count lines: `rok` instead of `cloc`
- disk usage: `dust` instead of `du` (flags differ — check `dust --help`)
- jump to directory: `z <name>` (zoxide) instead of a long `cd`
- browse files interactively: `yazi`

Use plain POSIX tools when writing portable scripts or when exact GNU flags
are required.
