use crate::eval::lexer::{Lexer, Token};
use crate::eval::{BinaryConverter, TokenConversionError, UnaryConverter};

#[derive(Debug, Copy, Clone)]
pub enum UnaryOperator {
    Ref,   // &
    Deref, // *
    Neg,   // -
    Pos,   // +
}

impl<'a> UnaryConverter for Token<'_> {
    type Error = TokenConversionError;
    fn unary_convert(&self) -> Result<UnaryOperator, Self::Error> {
        match self {
            Token::Plus => Ok(UnaryOperator::Pos),
            Token::Ampersand => Ok(UnaryOperator::Ref),
            Token::Minus => Ok(UnaryOperator::Neg),
            Token::Star => Ok(UnaryOperator::Deref),
            _ => Err(TokenConversionError::UnaryConversionFailure),
        }
    }
}

#[derive(Debug, Copy, Clone)]
pub enum BinaryOperator {
    Mul, // *
    Add, // +
    Sub, // -
    Div, // /
}

impl<'a> BinaryConverter for Token<'_> {
    type Error = TokenConversionError;
    fn binary_convert(&self) -> Result<BinaryOperator, Self::Error> {
        match self {
            Token::Plus => Ok(BinaryOperator::Add),
            Token::Star => Ok(BinaryOperator::Mul),
            Token::Minus => Ok(BinaryOperator::Sub),
            Token::Slash => Ok(BinaryOperator::Div),
            _ => Err(TokenConversionError::BinaryConversionFailure),
        }
    }
}

#[derive(Debug, Clone)]
pub enum Node<'a> {
    Literal(&'a str),
    UnaryExpr {
        op: UnaryOperator,
        child: Box<Node<'a>>,
    },
    BinaryExpr {
        op: BinaryOperator,
        lhs: Box<Node<'a>>,
        rhs: Box<Node<'a>>,
    },
}

impl<'a> Node<'a> {
    pub fn child(&mut self) -> &mut Box<Node<'a>> {
        match self {
            Node::UnaryExpr { child, .. } => {
                return child;
            }
            _ => unreachable!(),
        }
    }
}

impl<'a> Default for Node<'a> {
    fn default() -> Self {
        Self::Literal("")
    }
}

#[derive(Debug)]
pub struct AST<'a> {
    pub stmt: Node<'a>,
}

impl<'a> AST<'a> {
    pub fn parse(tokens: &mut Lexer<'a>) -> Result<Self, ASTError> {
        let mut stmt: Node<'a> = Self::parse_expr(tokens)?;
        println!("{:?}", stmt);
        Ok(Self { stmt })
    }

    /// Parse expressions with addition and subtraction
    fn parse_expr(tokens: &mut Lexer<'a>) -> Result<Node<'a>, ASTError> {
        let mut lhs = AST::parse_term(tokens)?;

        loop {
            // Allowed to consume token immediately
            let op = tokens.next();
            match op {
                Token::Plus | Token::Minus => {
                    let rhs = AST::parse_term(tokens)?;
                    lhs = Node::BinaryExpr {
                        op: op.binary_convert()?,
                        lhs: Box::new(lhs),
                        rhs: Box::new(rhs),
                    };
                }
                _ => break,
            }
        }

        Ok(lhs)
    }

    /// Parse expressions with product and quotient
    fn parse_term(tokens: &mut Lexer<'a>) -> Result<Node<'a>, ASTError> {
        let mut lhs = AST::parse_unary(tokens)?;

        loop {
            // View token without consuming
            let op = tokens.peek();
            match op {
                Token::Star | Token::Slash => {
                    // Consume token and drop reference
                    let op = tokens.next();

                    let rhs = AST::parse_unary(tokens)?;
                    lhs = Node::BinaryExpr {
                        op: op.binary_convert()?,
                        lhs: Box::new(lhs),
                        rhs: Box::new(rhs),
                    };
                }
                _ => break,
            }
        }

        Ok(lhs)
    }

    /// Parse unary expersssions
    /// eg. !2, -(2 + 3)
    fn parse_unary(tokens: &mut Lexer<'a>) -> Result<Node<'a>, ASTError> {
        let is_unary = |token: &Token<'_>| -> bool {
            matches!(
                token,
                Token::Plus | Token::Ampersand | Token::Star | Token::Minus
            )
        };

        // Create default node with unary operator if possible
        let mut node = if is_unary(tokens.peek()) {
            let token = tokens.next();
            Node::UnaryExpr {
                op: token.unary_convert()?,
                child: Default::default(),
            }
        } else {
            // Skip unary parsing if no unary op available
            return AST::parse_factor(tokens);
        };

        // Pointer to the child of a unary expression
        let mut child_ptr = node.child();
        while is_unary(tokens.peek()) {
            // Consume token
            let token = tokens.next();

            let mut node = Node::UnaryExpr {
                op: token.unary_convert()?,
                child: Default::default(),
            };

            // Update current child with the found unary op
            *child_ptr = Box::new(node);

            // Advance child pointer to the next node
            child_ptr = child_ptr.child();
        }

        *child_ptr = Box::new(AST::parse_factor(tokens)?);

        Ok(node)
    }

    /// Base case: parse literal expressions
    /// Also parses parens by starting another recursive call to resolve the inner
    fn parse_factor(tokens: &mut Lexer<'a>) -> Result<Node<'a>, ASTError> {
        match tokens.next() {
            Token::LParen => {
                let val = AST::parse_expr(tokens)?;
                // Consume right paren
                tokens.next();

                Ok(val)
            }
            Token::Literal(lit) => Ok(Node::Literal(lit)),
            _ => Err(ASTError::UnsupportedToken),
        }
    }
}

use thiserror::Error;
#[derive(Debug, Error)]
pub enum ASTError {
    #[error("Input token not recognized")]
    UnsupportedToken,

    #[error("Failed to convert token")]
    TokenFailure(#[from] TokenConversionError),

    #[error("Syntax not supported")]
    SyntaxError,
}
