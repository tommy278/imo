use crate::eval::lexer::{Lexer, Token};
use crate::eval::{BinaryConverter, UnaryConverter};

#[derive(Debug, Copy, Clone)]
pub enum UnaryOperator {
    Ref,   // &
    Deref, // *
    Neg,   // -
    Pos,   // +
}

impl<'a> UnaryConverter for Token<'_> {
    fn unary_convert(&self) -> UnaryOperator {
        match self {
            Token::Plus => UnaryOperator::Pos,
            Token::Ampersand => UnaryOperator::Ref,
            Token::Minus => UnaryOperator::Neg,
            Token::Star => UnaryOperator::Deref,
            // TODO: Should be error
            _ => unreachable!(),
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
    fn binary_convert(&self) -> BinaryOperator {
        match self {
            Token::Plus => BinaryOperator::Add,
            Token::Star => BinaryOperator::Mul,
            Token::Minus => BinaryOperator::Sub,
            Token::Slash => BinaryOperator::Div,
            // TODO: should be error
            _ => unreachable!(),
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

impl<'a> Default for Node<'a> {
    fn default() -> Self {
        Self::Literal("")
    }
}

#[derive(Debug)]
pub struct AST<'a> {
    pub nodes: Vec<Node<'a>>,
}

impl<'a> AST<'a> {
    pub fn parse(tokens: &mut Lexer<'a>) -> Self {
        let mut ast_nodes: Vec<Node<'a>> = Vec::new();
        while !tokens.eof() {
            let node = Self::parse_expr(tokens);
            println!("{:?}", node);
            ast_nodes.push(node.unwrap());
        }
        println!("{:?}", ast_nodes.len());
        Self { nodes: ast_nodes }
    }

    fn parse_expr(tokens: &mut Lexer<'a>) -> Result<Node<'a>, ASTError> {
        let mut lhs = AST::parse_term(tokens)?;

        // Allowed to consume token immediately
        let op = tokens.next();
        match op {
            Token::Plus | Token::Minus => {
                let rhs = AST::parse_term(tokens)?;
                lhs = Node::BinaryExpr {
                    op: op.binary_convert(),
                    lhs: Box::new(lhs),
                    rhs: Box::new(rhs),
                };
            }
            _ => {}
        }

        Ok(lhs)
    }

    fn parse_term(tokens: &mut Lexer<'a>) -> Result<Node<'a>, ASTError> {
        let mut lhs = AST::parse_unary(tokens)?;

        // View token without consuming
        let op = tokens.peek();

        match op {
            Token::Star | Token::Slash => {
                // Consume token and drop reference
                let op = tokens.next();

                let rhs = AST::parse_term(tokens)?;
                lhs = Node::BinaryExpr {
                    op: op.binary_convert(),
                    lhs: Box::new(lhs),
                    rhs: Box::new(rhs),
                };
            }
            _ => {}
        }

        Ok(lhs)
    }

    fn parse_unary(tokens: &mut Lexer<'a>) -> Result<Node<'a>, ASTError> {
        match tokens.peek() {
            Token::Plus | Token::Minus | Token::Ampersand | Token::Star => {
                // Consume token
                let token = tokens.next();

                let expr = AST::parse_factor(tokens)?;
                Ok(Node::UnaryExpr {
                    op: token.unary_convert(),
                    child: Box::new(expr),
                })
            }
            _ => AST::parse_factor(tokens),
        }
    }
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

    #[error("Syntax not supported")]
    SyntaxError,
}
