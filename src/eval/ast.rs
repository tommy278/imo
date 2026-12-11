use crate::eval::lexer::{Lexer, Token};

#[derive(Debug, Copy, Clone)]
pub enum UnaryOperator {
    Ref,   // &
    Deref, // *
    Neg,   // -
    Pos,   // +
}

#[derive(Debug, Copy, Clone)]
pub enum BinaryOperator {
    Mul, // *
    Add, // +
    Sub, // -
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
        ast_nodes.push(Self::parse_expr(tokens));
        Self { nodes: ast_nodes }
    }

    fn parse_expr(tokens: &mut Lexer<'a>) -> Node<'a> {
        let lhs = AST::parse_factor(tokens);
        let mut node;

        match tokens.next() {
            Token::Plus => {
                let rhs = AST::parse_factor(tokens);
                node = Node::BinaryExpr {
                    op: BinaryOperator::Add,
                    lhs: Box::new(lhs),
                    rhs: Box::new(rhs),
                };
            }
            Token::Minus => {
                let rhs = AST::parse_factor(tokens);
                node = Node::BinaryExpr {
                    op: BinaryOperator::Sub,
                    lhs: Box::new(lhs),
                    rhs: Box::new(rhs),
                };
            }
            _ => todo!(),
        }

        node
    }

    // pub fn parse_term() -> Node<'a> {
    //     todo!()
    // }

    fn parse_factor(tokens: &mut Lexer<'a>) -> Node<'a> {
        match tokens.next() {
            Token::LParen => {
                let val = AST::parse_expr(tokens);
                // Consume right paren
                tokens.next();

                return val;
            }
            Token::Literal(lit) => {
                return Node::Literal(lit);
            }
            _ => unreachable!(),
        }
    }
}
