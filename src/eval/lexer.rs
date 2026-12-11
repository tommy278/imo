use std::str::SplitWhitespace;

#[derive(Debug)]
pub enum Token<'a> {
    Literal(&'a str),

    Dot,       // .
    Ampersand, // &
    Star,      // *
    Plus,      // +
    Minus,     // -
    Slash,     // /

    LBracket, // [
    RBracket, // ]
    LParen,   // (
    RParen,   // )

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
            _ => None,
        }
    }

    /// Create a literal token from any arbitrary string
    fn from_str(token: &'a str) -> Token<'a> {
        Token::Literal(token)
    }
}

#[derive(Debug)]
pub struct Lexer<'a> {
    pub tokens: Vec<Token<'a>>,
}

impl<'a> Lexer<'a> {
    pub fn new(cmd: SplitWhitespace<'a>) -> Lexer<'a> {
        let mut tokens: Vec<Token<'a>> = Vec::new();

        'outer: for str in cmd {
            for mut i in 0..str.len() {
                let c = str.chars().nth(i).unwrap();

                if let Some(token) = Token::from_char(c) {
                    tokens.push(token);
                    continue;
                }

                let mut end_idx = i;
                let len = str.len();
                loop {
                    // End of input for current string
                    if end_idx >= len {
                        // Avoid pushing empty strings
                        if !&str[i..end_idx].is_empty() {
                            tokens.push(Token::from_str(&str[i..end_idx]));
                        }
                        // Skip over to the next str
                        continue 'outer;
                    }

                    let c = str.chars().nth(end_idx).unwrap();

                    if let Some(token) = Token::from_char(c) {
                        // If a known token is encountered
                        // Check to see if there were any literals behind and push it
                        if !&str[i..end_idx].is_empty() {
                            tokens.push(Token::from_str(&str[i..end_idx]));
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

    pub fn peek(&self) -> &Token<'a> {
        self.tokens.last().unwrap_or(&Token::EOF)
    }

    pub fn eof(&self) -> bool {
        matches!(self.peek(), &Token::EOF)
    }
}
