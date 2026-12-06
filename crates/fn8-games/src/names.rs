//! Game names that are safe for a Windows folder (`docs/games.md`, section "Names").

/// The longest name, in characters.
pub const MAX_NAME_CHARS: usize = 80;

/// Cleans `raw` for a Windows folder: no `< > : " / \ | ? *`, no control character, no `®`,
/// `™` or `©`, single spaces, no dot or space at the end, at most [`MAX_NAME_CHARS`]
/// characters. `None` for an empty result or a reserved name (`CON`, `NUL`, `COM1`, ...).
///
/// `F.E.A.R.` gives `F.E.A.R`, and `The Elder Scrolls V: Skyrim` gives
/// `The Elder Scrolls V Skyrim`.
pub fn safe_name(raw: &str) -> Option<String> {
    let mut out = String::with_capacity(raw.len());
    let mut after_space = true;
    for ch in raw.chars() {
        if matches!(ch, '®' | '™' | '©') {
            continue;
        }
        let space = ch.is_whitespace()
            || ch.is_control()
            || matches!(ch, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*');
        if space {
            if !after_space {
                out.push(' ');
            }
            after_space = true;
        } else {
            out.push(ch);
            after_space = false;
        }
    }
    let cut: String = out.chars().take(MAX_NAME_CHARS).collect();
    let name = cut.trim_end_matches(['.', ' ']);
    (!name.is_empty() && !is_reserved(name)).then(|| name.to_owned())
}

/// The file name of a program without `.exe`: `VALORANT-Win64-Shipping.exe` gives
/// `VALORANT-Win64-Shipping`. Cleaned with [`safe_name`] when that gives a name.
pub fn exe_stem(exe: &str) -> String {
    let exe = exe.trim();
    let stem = match exe.len().checked_sub(4) {
        Some(at)
            if at > 0
                && exe
                    .get(at..)
                    .is_some_and(|ext| ext.eq_ignore_ascii_case(".exe")) =>
        {
            &exe[..at]
        }
        _ => exe,
    };
    safe_name(stem).unwrap_or_else(|| stem.to_owned())
}

/// True for a name that Windows reserves for a device, also with an extension (`CON.txt`).
fn is_reserved(name: &str) -> bool {
    let base = name
        .split('.')
        .next()
        .unwrap_or("")
        .trim_end()
        .to_ascii_uppercase();
    match base.as_str() {
        "CON" | "PRN" | "AUX" | "NUL" => true,
        _ => {
            let bytes = base.as_bytes();
            bytes.len() == 4
                && (base.starts_with("COM") || base.starts_with("LPT"))
                && (b'1'..=b'9').contains(&bytes[3])
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_follow_the_folder_rules() {
        let long = "A".repeat(120);
        let cases: [(&str, Option<&str>); 14] = [
            ("F.E.A.R.", Some("F.E.A.R")),
            (
                "The Elder Scrolls V: Skyrim",
                Some("The Elder Scrolls V Skyrim"),
            ),
            ("Who Wants to Play?", Some("Who Wants to Play")),
            (
                "Tom Clancy's Rainbow Six® Siege",
                Some("Tom Clancy's Rainbow Six Siege"),
            ),
            ("Game™ Edition ©2026", Some("Game Edition 2026")),
            ("CON", None),
            ("nul.txt", None),
            ("com1", None),
            ("COM10", Some("COM10")),
            ("", None),
            ("  ?*  ", None),
            ("a  \t b <c>|d", Some("a b c d")),
            ("Half-Life 2 / Episode One", Some("Half-Life 2 Episode One")),
            (" Celeste. ", Some("Celeste")),
        ];
        for (raw, want) in cases {
            assert_eq!(safe_name(raw).as_deref(), want, "{raw:?}");
        }
        let cut = safe_name(&long).unwrap();
        assert_eq!(cut.chars().count(), MAX_NAME_CHARS);
        // A cut that ends in a space or a dot loses it.
        let spaced = format!("{} B", "A".repeat(MAX_NAME_CHARS - 1));
        assert_eq!(safe_name(&spaced).unwrap(), "A".repeat(MAX_NAME_CHARS - 1));
    }

    #[test]
    fn exe_stem_strips_only_the_extension() {
        assert_eq!(
            exe_stem("VALORANT-Win64-Shipping.exe"),
            "VALORANT-Win64-Shipping"
        );
        assert_eq!(exe_stem("cs2.EXE"), "cs2");
        assert_eq!(exe_stem("game"), "game");
        assert_eq!(exe_stem(".exe"), ".exe");
        assert_eq!(exe_stem("CON.exe"), "CON");
    }
}
