//! The text format of Steam's `.vdf` and `.acf` files: quoted keys and values, `{ }` blocks,
//! `//` comments, and `\\` for a backslash.

/// One value: a text or a block of entries.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Node {
    /// A quoted text.
    Text(String),
    /// A `{ }` block.
    Block(Vec<(String, Node)>),
}

impl Node {
    /// The text, or `None` for a block.
    pub fn text(&self) -> Option<&str> {
        match self {
            Node::Text(text) => Some(text),
            Node::Block(_) => None,
        }
    }

    /// The entries of a block, or `None` for a text.
    pub fn entries(&self) -> Option<&[(String, Node)]> {
        match self {
            Node::Block(entries) => Some(entries),
            Node::Text(_) => None,
        }
    }

    /// The first entry with `key` (no case) in a block.
    pub fn get(&self, key: &str) -> Option<&Node> {
        self.entries()?
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(key))
            .map(|(_, node)| node)
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Token {
    Text(String),
    Open,
    Close,
}

/// Parses a whole file. The result is a block with the top entries.
pub fn parse(text: &str) -> Result<Node, String> {
    let mut tokens = Tokens {
        chars: text.trim_start_matches('\u{feff}').chars().peekable(),
    };
    let entries = parse_entries(&mut tokens, false)?;
    Ok(Node::Block(entries))
}

fn parse_entries(tokens: &mut Tokens<'_>, nested: bool) -> Result<Vec<(String, Node)>, String> {
    let mut entries = Vec::new();
    loop {
        let key = match tokens.next_token()? {
            None if nested => return Err("a block has no `}`".into()),
            None => return Ok(entries),
            Some(Token::Close) if nested => return Ok(entries),
            Some(Token::Close) => return Err("a `}` has no block".into()),
            Some(Token::Open) => return Err("a block has no key".into()),
            Some(Token::Text(key)) => key,
        };
        let value = match tokens.next_token()? {
            Some(Token::Text(value)) => Node::Text(value),
            Some(Token::Open) => Node::Block(parse_entries(tokens, true)?),
            Some(Token::Close) | None => return Err(format!("the key {key:?} has no value")),
        };
        entries.push((key, value));
    }
}

struct Tokens<'a> {
    chars: std::iter::Peekable<std::str::Chars<'a>>,
}

impl Tokens<'_> {
    fn next_token(&mut self) -> Result<Option<Token>, String> {
        loop {
            match self.chars.peek().copied() {
                None => return Ok(None),
                Some(ch) if ch.is_whitespace() => {
                    self.chars.next();
                }
                Some('/') => {
                    self.chars.next();
                    if self.chars.next() != Some('/') {
                        return Err("a single `/` outside quotes".into());
                    }
                    for ch in self.chars.by_ref() {
                        if ch == '\n' {
                            break;
                        }
                    }
                }
                Some('{') => {
                    self.chars.next();
                    return Ok(Some(Token::Open));
                }
                Some('}') => {
                    self.chars.next();
                    return Ok(Some(Token::Close));
                }
                Some('"') => {
                    self.chars.next();
                    return self.quoted().map(|text| Some(Token::Text(text)));
                }
                Some(_) => return Ok(Some(Token::Text(self.bare()))),
            }
        }
    }

    fn quoted(&mut self) -> Result<String, String> {
        let mut text = String::new();
        loop {
            match self.chars.next() {
                None => return Err("a text has no closing quote".into()),
                Some('"') => return Ok(text),
                Some('\\') => match self.chars.next() {
                    Some('n') => text.push('\n'),
                    Some('t') => text.push('\t'),
                    Some(ch @ ('\\' | '"')) => text.push(ch),
                    Some(ch) => {
                        text.push('\\');
                        text.push(ch);
                    }
                    None => return Err("a text has no closing quote".into()),
                },
                Some(ch) => text.push(ch),
            }
        }
    }

    fn bare(&mut self) -> String {
        let mut text = String::new();
        while let Some(&ch) = self.chars.peek() {
            if ch.is_whitespace() || matches!(ch, '"' | '{' | '}') {
                break;
            }
            text.push(ch);
            self.chars.next();
        }
        text
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_blocks_escapes_and_comments() {
        let text = "\u{feff}\"libraryfolders\"\n{\n\t// a comment\n\t\"0\"\n\t{\n\t\t\"path\"\t\t\"C:\\\\Program Files (x86)\\\\Steam\"\n\t\t\"say\" \"a \\\"b\\\"\"\n\t}\n}\n";
        let root = parse(text).unwrap();
        let folder = root.get("LibraryFolders").unwrap().get("0").unwrap();
        assert_eq!(
            folder.get("path").and_then(Node::text),
            Some(r"C:\Program Files (x86)\Steam")
        );
        assert_eq!(folder.get("say").and_then(Node::text), Some("a \"b\""));
    }

    #[test]
    fn broken_text_is_an_error() {
        assert!(parse("\"a\" {").is_err());
        assert!(parse("\"a\"").is_err());
        assert!(parse("}").is_err());
        assert!(parse("\"a\" \"b").is_err());
        assert!(parse("{ }").is_err());
    }
}
