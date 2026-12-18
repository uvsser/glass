//! Optional interactive shell hooks, printed on demand. Never edit startup files.
pub fn script(shell: &str) -> Option<&'static str> {
    Some(match shell {
        "bash" => {
            r#"
__glass_prompt() {
    local code=$?
    printf '\033]133;D;%s\007\033]7;file://localhost%s\007\033]133;A\007' "$code" "$PWD"
    return "$code"
}
if [[ ${PROMPT_COMMAND[*]} != *__glass_prompt* ]]; then
    PROMPT_COMMAND=(__glass_prompt "${PROMPT_COMMAND[@]}")
fi
"#
        }
        "zsh" => {
            r#"
autoload -Uz add-zsh-hook
__glass_prompt() {
    local code=$?
    printf '\033]133;D;%s\007\033]7;file://localhost%s\007\033]133;A\007' "$code" "$PWD"
    return "$code"
}
add-zsh-hook precmd __glass_prompt
"#
        }
        "fish" => {
            r#"
function __glass_prompt --on-event fish_prompt
    printf '\033]133;D;%s\007\033]7;file://localhost%s\007\033]133;A\007' $status "$PWD"
end
"#
        }
        "nu" | "nushell" => {
            r#"
$env.config.hooks.pre_prompt = ($env.config.hooks.pre_prompt | append {||
    print -n $"(char esc)]133;D;($env.LAST_EXIT_CODE? | default 0)(char bel)(char esc)]7;file://localhost($env.PWD)(char bel)(char esc)]133;A(char bel)"
})
"#
        }
        _ => return None,
    })
}

/// Recognize OSC 133 prompt boundaries across arbitrary PTY read boundaries.
/// Leave all bytes, including unrecognized controls, intact for the VTE parser.
#[derive(Default)]
pub struct PromptScanner {
    matched: usize,
    suffix: Vec<u8>,
    pending_status: Option<i32>,
    pub status: Option<i32>,
}

impl PromptScanner {
    pub fn next(&mut self, bytes: &[u8]) -> Option<usize> {
        const PREFIX: &[u8] = b"\x1b]133;";
        if self.matched == 0 && !bytes.contains(&27) {
            return None;
        }
        for (i, &b) in bytes.iter().enumerate() {
            // An ST terminator can straddle reads. Consume both bytes before
            // recording the boundary, including when the escape starts a new OSC.
            if self.matched == PREFIX.len() && b == 27 {
                self.matched += 1;
                continue;
            }
            let awaiting_st = self.matched == PREFIX.len() + 1;
            if awaiting_st && b != b'\\' {
                self.suffix.clear();
                self.matched = 1;
            }
            if (self.matched == PREFIX.len() && b == 7) || (awaiting_st && b == b'\\') {
                self.matched = 0;
                let mark = self.suffix.split(|&b| b == b';').next();
                if mark == Some(b"D") {
                    self.pending_status = self
                        .suffix
                        .split(|&b| b == b';')
                        .nth(1)
                        .and_then(|s| std::str::from_utf8(s).ok())
                        .and_then(|v| v.parse().ok());
                }
                let prompt = mark == Some(b"A");
                self.suffix.clear();
                if prompt {
                    self.status = self.pending_status.take();
                    return Some(i + 1);
                }
            } else if self.matched == PREFIX.len() {
                if self.suffix.len() < 128 {
                    self.suffix.push(b);
                } else {
                    self.suffix.clear();
                    self.matched = 0;
                }
            } else if PREFIX.get(self.matched) == Some(&b) {
                self.matched += 1;
            } else {
                self.matched = usize::from(b == 27);
            }
        }
        None
    }
}
