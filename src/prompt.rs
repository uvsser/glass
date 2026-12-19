//! Launch interactive shells with Glass styling, keeping user files intact.
use portable_pty::CommandBuilder;
use std::{fs, io, path::Path};
use tempfile::TempDir;

pub fn setup(cmd: &mut CommandBuilder, program: &str) -> io::Result<Option<TempDir>> {
    let shell = Path::new(program).file_name().and_then(|n| n.to_str());
    if !matches!(shell, Some("bash" | "zsh")) {
        return Ok(None);
    }
    let dir = tempfile::Builder::new().prefix("glass-shell-").tempdir()?;
    let rc = dir.path().join(".zshrc");
    if shell == Some("bash") {
        let path = dir.path().join("bashrc");
        fs::write(
            &path,
            r#"
[[ ! -r ~/.bashrc ]] || source ~/.bashrc
__glass_line() {
    local code=$?
    printf '\033]133;D;%s\007\033]133;A\007' "$code"
    local mark=80
    (( code == 0 )) || mark=203
    PS1='\[\e[38;5;'${mark}'m\]◇\[\e[0m\] \[\e[1;38;5;111m\]\u\[\e[0;38;5;245m\]@\[\e[38;5;117m\]\h \[\e[38;5;245m\]· \[\e[38;5;147m\]\w \[\e[38;5;'${mark}'m\]\$\[\e[0m\] '
    return "$code"
}
PROMPT_COMMAND=(__glass_line "${PROMPT_COMMAND[@]}")
"#,
        )?;
        cmd.arg("--rcfile");
        cmd.arg(path);
    } else {
        // Let .zshenv choose the real dotfile directory before sourcing .zshrc.
        let real = cmd
            .get_env("ZDOTDIR")
            .or_else(|| cmd.get_env("HOME"))
            .unwrap_or_default()
            .to_owned();
        cmd.env("GLASS_REAL_ZDOTDIR", real);
        cmd.env("ZDOTDIR", dir.path());
        fs::write(
            dir.path().join(".zshenv"),
            r#"
_glass_rc=$ZDOTDIR
export ZDOTDIR=$GLASS_REAL_ZDOTDIR
unset GLASS_REAL_ZDOTDIR
[[ ! -r $ZDOTDIR/.zshenv ]] || source "$ZDOTDIR/.zshenv"
_glass_home=${ZDOTDIR:-$HOME}
ZDOTDIR=$_glass_rc
"#,
        )?;
        fs::write(
            rc,
            r#"
export ZDOTDIR=$_glass_home
unset _glass_home _glass_rc
[[ ! -r $ZDOTDIR/.zshrc ]] || source "$ZDOTDIR/.zshrc"
__glass_line() {
    local code=$?
    printf '\033]133;D;%s\007\033]133;A\007' "$code"
    PROMPT='%(?.%F{80}.%F{203})◇%f %B%F{111}%n%b%F{245}@%F{117}%m %F{245}· %F{147}%~ %(?.%F{80}.%F{203})%(!.#.$)%f '
    return 0
}
precmd_functions=(__glass_line ${precmd_functions:#__glass_line})
"#,
        )?;
    }
    Ok(Some(dir))
}
