//! The Keys list of the editor (`design/v2/spec.md` sections 6, 15.10, 16.12, 18.15, 20.11 and
//! 24): one row for each key and what it does. The keys of the subtitles follow the row of T.
//! B and Shift+B (the marks of the mark key, WP-MD6) follow N and Shift+N: M is Mute player.
//! The Rust form of `ui/src/lib/editor_keys.ts`.

/// The rows of the Keys list of the editor, in their order: the key and what it does.
pub const EDITOR_KEYS: [(&str, &str); 30] = [
    ("Space", "Play"),
    ("Left/Right", "1 s"),
    (",/.", "1 frame"),
    ("I/O", "Start/End"),
    ("S", "Split"),
    ("X", "Remove"),
    ("[/]", "Speed"),
    ("C", "Crop"),
    ("T", "Text"),
    ("U", "Subtitles"),
    ("Up/Down", "Line"),
    ("Enter", "Edit line"),
    ("Shift+Enter", "Split line"),
    ("J", "Join lines"),
    ("Shift+1-3", "Mute track"),
    ("M", "Mute player"),
    ("N", "Next highlight"),
    ("Shift+N", "Previous highlight"),
    ("B", "Next mark"),
    ("Shift+B", "Previous mark"),
    ("K", "Keep"),
    ("Ctrl+Z", "Undo"),
    ("Ctrl+Y", "Redo"),
    ("1-4", "Target"),
    ("Ctrl+S", "Save"),
    ("Ctrl+Shift+S", "Save as new"),
    ("Ctrl+C", "Copy"),
    ("Q", "Queue"),
    ("PageUp/PageDown", "Prev/Next"),
    ("Esc", "Back"),
];

/// The Keys list of the workspace `Subtitles` (`design/v2/spec.md` section 22.14): the row
/// `1-7` `Speaker` replaces the row `1-4` `Target`, and H and Shift+H follow the row of J.
pub fn workspace_keys() -> Vec<(&'static str, &'static str)> {
    let mut rows = Vec::with_capacity(EDITOR_KEYS.len() + 2);
    for (key, label) in EDITOR_KEYS {
        match key {
            "1-4" => rows.push(("1-7", "Speaker")),
            "J" => rows.extend([
                (key, label),
                ("H", "Hide speaker"),
                ("Shift+H", "Show only"),
            ]),
            _ => rows.push((key, label)),
        }
    }
    rows
}

/// The single keys of a row of the Keys list: `I/O` is I and O, `Shift+1-3` is Shift+1 to
/// Shift+3, `[/]` is [ and ], `Left/Right` is Left and Right. Letters are lower case.
pub fn keys_of(label: &str) -> Vec<String> {
    let (modifiers, rest) = match label.rfind('+') {
        Some(plus) if plus > 0 => label.split_at(plus + 1),
        _ => ("", label),
    };
    let bytes = rest.as_bytes();
    let parts: Vec<String> = match bytes {
        [low @ b'0'..=b'9', b'-', high @ b'0'..=b'9'] => {
            (*low..=*high).map(|d| char::from(d).to_string()).collect()
        }
        _ if rest.len() > 1 && rest.contains('/') => rest.split('/').map(str::to_string).collect(),
        _ => vec![rest.to_string()],
    };
    parts
        .into_iter()
        .map(|part| {
            if part.chars().count() == 1 {
                format!("{modifiers}{}", part.to_lowercase())
            } else {
                format!("{modifiers}{part}")
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;

    /// The keys of the window that work on each screen: they must not get a second meaning in
    /// the editor.
    const WINDOW_KEYS: [(&str, &str); 3] =
        [("Ctrl+1", "Library"), ("Ctrl+,", "Settings"), ("?", "Keys")];

    /// The action of each single key of `rows` and the window keys. Fails on a key with 2
    /// meanings.
    fn owners(rows: &[(&'static str, &'static str)]) -> HashMap<String, &'static str> {
        let mut owner: HashMap<String, &'static str> = HashMap::new();
        for &(label, action) in rows.iter().chain(WINDOW_KEYS.iter()) {
            for key in keys_of(label) {
                let known = *owner.entry(key.clone()).or_insert(action);
                assert_eq!(known, action, "the key {key} has 2 meanings");
            }
        }
        owner
    }

    #[test]
    fn a_row_splits_into_its_single_keys() {
        assert_eq!(keys_of("I/O"), ["i", "o"]);
        assert_eq!(keys_of("Shift+1-3"), ["Shift+1", "Shift+2", "Shift+3"]);
        assert_eq!(keys_of(",/."), [",", "."]);
        assert_eq!(keys_of("[/]"), ["[", "]"]);
        assert_eq!(keys_of("Ctrl+Shift+S"), ["Ctrl+Shift+s"]);
        assert_eq!(keys_of("Shift+Enter"), ["Shift+Enter"]);
    }

    #[test]
    fn no_key_has_2_meanings() {
        let owner = owners(&EDITOR_KEYS);
        // The keys of the subtitles (spec section 18.15), Prev/Next (section 24) and the keys
        // that they must not take.
        for key in [
            "u",
            "Up",
            "Down",
            "Enter",
            "Shift+Enter",
            "j",
            "x",
            "s",
            "i",
            "o",
            "PageUp",
            "PageDown",
        ] {
            assert!(owner.contains_key(key), "{key}");
        }
        assert!(!owner.contains_key("Ctrl+Enter"));
        assert_eq!(owner["x"], "Remove");
        assert_eq!(owner["s"], "Split");
        assert_eq!(owner["PageUp"], "Prev/Next");
        assert_eq!(owner["PageDown"], "Prev/Next");
        // The marks of the mark key (WP-MD6): B, because M is Mute player.
        assert_eq!(owner["b"], "Next mark");
        assert_eq!(owner["Shift+b"], "Previous mark");
    }

    #[test]
    fn the_5_rows_of_the_subtitles_follow_the_row_of_t() {
        let t = EDITOR_KEYS
            .iter()
            .position(|&(label, _)| label == "T")
            .unwrap();
        assert_eq!(
            EDITOR_KEYS[t + 1..t + 6],
            [
                ("U", "Subtitles"),
                ("Up/Down", "Line"),
                ("Enter", "Edit line"),
                ("Shift+Enter", "Split line"),
                ("J", "Join lines"),
            ]
        );
    }

    #[test]
    fn the_workspace_subtitles_keys_1_to_7_are_the_speakers_and_h_follows_j() {
        let rows = workspace_keys();
        let owner = owners(&rows);
        for key in ["1", "4", "7"] {
            assert_eq!(owner[key], "Speaker");
        }
        assert!(!rows.iter().any(|&(label, _)| label == "1-4"));
        let j = rows.iter().position(|&(label, _)| label == "J").unwrap();
        assert_eq!(
            rows[j + 1..j + 3],
            [("H", "Hide speaker"), ("Shift+H", "Show only")]
        );
    }
}
