use std::str::SplitWhitespace;

#[derive(Debug, PartialEq, Eq)]
pub enum Token<'a> {
    Int(&'a str),
    Literal(&'a str),
    Location((&'a str, &'a str)),

    // <===========>
    // Key terms
    // <===========>

    // Display
    Print,

    // Navigation
    Continue,
    SingleStep,
    StepInto,
    Next,
    Finish,

    // Execution
    Enable,
    Clear,
    Delete,
    Disable,

    Watch,
    Break,

    // Information
    Info,
    Backtrace,
    List,

    // <===========>
    // Operations
    // <===========>
    Dot,       // .
    Ampersand, // &
    Star,      // *
    Plus,      // +
    Minus,     // -
    Slash,     // /

    // <===========>
    // Delimeters
    // <===========>
    LBracket,      // [
    RBracket,      // ]
    LParen,        // (
    RParen,        // )
    LAngleBracket, // <
    RAngleBracket, // >

    // <===========>
    // Session
    // <===========>
    Run,
    Quit,

    // Types & Casts
    As,
    Const,
    Mut,

    // Misc
    If,    // if
    Colon, // :

    EOF, // End of input
}

impl<'a> Token<'a> {
    /// Create token from known single char inputs
    fn from_char(token: char) -> Option<Token<'a>> {
        match token {
            '.' => Some(Token::Dot),
            '[' => Some(Token::LBracket),
            ']' => Some(Token::RBracket),
            '(' => Some(Token::LParen),
            ')' => Some(Token::RParen),
            '+' => Some(Token::Plus),
            '-' => Some(Token::Minus),
            '*' => Some(Token::Star),
            '&' => Some(Token::Ampersand),
            '/' => Some(Token::Slash),
            '<' => Some(Token::LAngleBracket),
            '>' => Some(Token::RAngleBracket),
            ':' => Some(Token::Colon),
            _ => None,
        }
    }

    /// Create a literal token from any arbitrary string
    fn from_str(token: &'a str, is_first_cmd: bool) -> Token<'a> {
        // These key words should only match on first occurence
        if is_first_cmd {
            match token {
                "run" => Token::Run,
                "b" | "break" => Token::Break,
                "w" | "watch" => Token::Watch,
                "clear" => Token::Clear,
                "e" | "enable" => Token::Enable,
                "dis" | "disable" => Token::Disable,
                "d" | "delete" => Token::Delete,
                "c" | "cont" | "continue" => Token::Continue,
                "n" | "next" => Token::Next,
                "si" | "stepi" => Token::SingleStep,
                "s" | "step" => Token::StepInto,
                "f" | "finish" => Token::Finish,
                "p" | "print" => Token::Print,
                "i" | "info" => Token::Info,
                "bt" | "backtrace" => Token::Backtrace,
                "l" | "ls" | "list" => Token::List,
                "q" | "quit" => Token::Quit,
                _ => Token::Literal(token),
            }
        } else {
            match token {
                "if" => Token::If,
                "as" => Token::As,
                "mut" => Token::Mut,
                "const" => Token::Const,
                _ => {
                    for c in token.chars() {
                        // If not all char are digits then its a literal
                        if !c.is_ascii_digit() {
                            return Token::Literal(token);
                        }
                    }

                    // If all tokens are digits then it is a number
                    Token::Int(token)
                },
            }
        }
    }
}

#[derive(Debug)]
pub struct Lexer<'a> {
    pub tokens: Vec<Token<'a>>,
}

impl<'a> Lexer<'a> {
    pub fn new(cmd: SplitWhitespace<'a>) -> Lexer<'a> {
        let mut tokens: Vec<Token<'a>> = Vec::new();

        'outer: for (i, str) in cmd.enumerate() {
            let is_first_cmd = i == 0;
            // If is in the format of left:right keep the whole expressiong as a literal 
            if let Some((lhs, rhs)) = str.rsplit_once(':')
            // Ensure that double colons are ignored
            && !rhs.starts_with(':')
            && !lhs.ends_with(':') {
                tokens.push(Token::Location((lhs, rhs)));
                continue 'outer;
            }

            let bytes = str.as_bytes();
            let mut i = 0;

            'inner: while i < bytes.len() {
                let c: char = bytes[i] as char;

                if let Some(token) = Token::from_char(c) {
                    tokens.push(token);
                    i += 1;
                    continue 'inner;
                }

                let mut end_idx = i;
                let len = str.len();
                
                loop {
                    // End of input for current string
                    if end_idx >= len {
                        // Avoid pushing empty strings
                        if !&str[i..end_idx].is_empty() {
                            tokens.push(Token::from_str(&str[i..end_idx], is_first_cmd));
                        }
                        // Skip over to the next str
                        continue 'outer;
                    }

                    let c: char = bytes[end_idx] as char;

                    if let Some(token) = Token::from_char(c) {
                        // If a known token is encountered
                        // Check to see if there were any literals behind and push it
                        if !&str[i..end_idx].is_empty() {
                            tokens.push(Token::from_str(&str[i..end_idx], is_first_cmd));
                        }

                        // Push known token
                        tokens.push(token);

                        // Skip over the literal and known token
                        i = end_idx + 1;

                        if end_idx >= len {
                            break;
                        };
                    }

                    end_idx += 1;
                }
            }
        }

        tokens.push(Token::EOF);

        // Transfrom list into a stack
        tokens.reverse();

        Self { tokens }
    }

    /// Get the next token in the list
    pub fn next(&mut self) -> Token<'a> {
        self.tokens.pop().unwrap_or(Token::EOF)
    }

    /// Instpect the next token by reference without consuming
    pub fn peek(&self) -> &Token<'a> {
        self.tokens.last().unwrap_or(&Token::EOF)
    }

    pub fn eof(&self) -> bool {
        matches!(self.peek(), &Token::EOF)
    }
}
