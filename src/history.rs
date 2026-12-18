use crate::Shell;

pub fn entries(bytes: &[u8], shell: &Shell) -> Vec<String> {
    match shell {
        Shell::Zsh => zsh_entries(&String::from_utf8_lossy(&unmetafy(bytes))),
        Shell::Bash => bash_entries(&String::from_utf8_lossy(bytes)),
    }
}

// With timestamps, bash writes a multi-line command (a here-document) as several lines after
// one `#ts` line, so an entry runs to the next timestamp.
fn bash_entries(text: &str) -> Vec<String> {
    let mut entries = Vec::new();
    let mut current: Option<String> = None;
    for line in lines(text) {
        if is_timestamp(line) {
            entries.extend(current.replace(String::new()));
            continue;
        }
        match &mut current {
            Some(entry) => {
                if !entry.is_empty() {
                    entry.push('\n');
                }
                entry.push_str(line);
            }
            None => entries.push(line.to_string()),
        }
    }
    entries.extend(current);
    entries.retain(|entry| !entry.trim().is_empty());
    entries
}

fn zsh_entries(text: &str) -> Vec<String> {
    let mut entries = Vec::new();
    let mut current = String::new();
    for line in lines(text) {
        let line = if current.is_empty() {
            strip_extended(line)
        } else {
            line
        };
        if let Some(rest) = line.strip_suffix('\\') {
            current.push_str(rest);
            current.push('\n');
            continue;
        }
        current.push_str(line);
        let entry = std::mem::take(&mut current);
        if !entry.trim().is_empty() {
            entries.push(entry);
        }
    }
    let last = current.trim_end_matches('\n');
    if !last.trim().is_empty() {
        entries.push(last.to_string());
    }
    entries
}

// zsh writes a byte from 0x83 to 0x9f as 0x83 followed by the byte xor 0x20, and many UTF-8
// characters contain such bytes.
fn unmetafy(bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(bytes.len());
    let mut bytes = bytes.iter();
    while let Some(&byte) = bytes.next() {
        if byte == 0x83 {
            if let Some(&next) = bytes.next() {
                out.push(next ^ 0x20);
            }
        } else {
            out.push(byte);
        }
    }
    out
}

fn strip_extended(line: &str) -> &str {
    let Some((stamp, command)) = line
        .strip_prefix(": ")
        .and_then(|rest| rest.split_once(';'))
    else {
        return line;
    };
    let is_stamp = stamp
        .split_once(':')
        .is_some_and(|(start, elapsed)| is_number(start) && is_number(elapsed));
    if is_stamp { command } else { line }
}

// Unlike str::lines, keeps a carriage return the command itself ends with.
fn lines(text: &str) -> impl Iterator<Item = &str> {
    text.strip_suffix('\n').unwrap_or(text).split('\n')
}

fn is_timestamp(line: &str) -> bool {
    line.strip_prefix('#').is_some_and(is_number)
}

fn is_number(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_zsh_history() {
        let cases: Vec<(&[u8], Vec<&str>)> = vec![
            (b"ls\ngit status\n", vec!["ls", "git status"]),
            (
                b": 1700000000:0;ls -la\n: 1700000001:12;cat f | grep x\n",
                vec!["ls -la", "cat f | grep x"],
            ),
            (b": 1700000000:0;echo a\\\nb\nls\n", vec!["echo a\nb", "ls"]),
            (b"\n  \nls\n", vec!["ls"]),
            (b": not a stamp;ls\n", vec![": not a stamp;ls"]),
            (b": 1700000000:0;\n", vec![]),
            ("cd ~/папка\n".as_bytes(), vec!["cd ~/папка"]),
            (b"echo \xd1\x83\xa3\n", vec!["echo \u{443}"]),
            (b"tail\\", vec!["tail"]),
            (b"cat f | grep x\r\n", vec!["cat f | grep x\r"]),
        ];
        for (input, expected) in cases {
            assert_eq!(entries(input, &Shell::Zsh), expected, "input: {input:?}");
        }
    }

    #[test]
    fn reads_bash_history() {
        let cases: Vec<(&[u8], Vec<&str>)> = vec![
            (b"ls\ngit status\n", vec!["ls", "git status"]),
            (
                b"#1700000000\nls -la\n#1700000001\ncat f\n",
                vec!["ls -la", "cat f"],
            ),
            (b"# a comment\n", vec!["# a comment"]),
            ("echo \u{443}\n".as_bytes(), vec!["echo \u{443}"]),
            (b"echo a\\\n", vec!["echo a\\"]),
            (
                b"#1700000000\ncat <<EOF\ncat f | grep x\nEOF\n#1700000001\nls\n",
                vec!["cat <<EOF\ncat f | grep x\nEOF", "ls"],
            ),
            (b"old\n#1700000000\n\n#1700000001\nls\n", vec!["old", "ls"]),
            (b"cat f | grep x\r\n", vec!["cat f | grep x\r"]),
        ];
        for (input, expected) in cases {
            assert_eq!(entries(input, &Shell::Bash), expected, "input: {input:?}");
        }
    }
}
