use crate::eval::lexer::{Lexer, Token};
use crate::eval::{TokenConversionError, TokenConverter};
use crate::session::variable::{Primitive, VariableType};

#[derive(Debug, Copy, Clone)]
pub enum UnaryOperator {
    Ref,   // &
    Deref, // *
    Neg,   // -
    Pos,   // +
}

#[derive(Debug, Copy, Clone)]
pub enum BinaryOperator {
    Mul,     // *
    Add,     // +
    Sub,     // -
    Div,     // /
    Greater, // >
    Lesser,  // <
}

impl<'a> TokenConverter for Token<'_> {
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
    fn binary_convert(&self) -> Result<BinaryOperator, Self::Error> {
        match self {
            Token::Plus => Ok(BinaryOperator::Add),
            Token::Star => Ok(BinaryOperator::Mul),
            Token::Minus => Ok(BinaryOperator::Sub),
            Token::Slash => Ok(BinaryOperator::Div),
            Token::LAngleBracket => Ok(BinaryOperator::Lesser),
            Token::RAngleBracket => Ok(BinaryOperator::Greater),
            _ => Err(TokenConversionError::BinaryConversionFailure),
        }
    }
}

#[derive(Debug, Default, Clone)]
pub struct PtrType {
    pub name: String,
    pub depth: u8,
}

#[derive(Debug, Clone)]
pub enum ValueType<'a> {
    /// Base types like standard i32, u32, or custom types like Foo
    Base(&'a str),

    PtrType(PtrType),
}

impl<'a> ValueType<'a> {
    pub fn to_variable_type(&self) -> Option<VariableType> {
        match self {
            ValueType::Base(prim) => Some(VariableType::Primitive(Primitive::from_str(prim)?)),
            ValueType::PtrType(ptr) => Some(VariableType::PtrType(ptr.clone())),
        }
    }
}

#[derive(Debug, Clone)]
pub enum Node<'a> {
    Int(u64),
    Float(f64),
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
    StructFieldExpr {
        target: Box<Node<'a>>,
        field: Box<Node<'a>>,
    },
    ArrayIndexExpr {
        target: Box<Node<'a>>,
        index: Box<Node<'a>>,
    },
    CastExpr {
        value: Box<Node<'a>>,
        val_type: ValueType<'a>,
    },
}

#[derive(Debug, Clone)]
pub enum Location<'a> {
    FileLine { file: &'a str, line: u32 },
    Expr(Node<'a>),
}

#[derive(Debug, Clone)]
pub enum Stmt<'a> {
    Print {
        variable: Node<'a>,
        condition: Option<Node<'a>>,
    },
    Break {
        location: Location<'a>,
        condition: Option<Node<'a>>,
    },
    Continue,
    Run,
    Quit,
}

impl<'a> Node<'a> {
    /// Return a mutable reference to child on UnaryExpr variant
    /// SAFETY: Only valid on UnaryExpr variant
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
    pub stmt: Stmt<'a>,
}

impl<'a> AST<'a> {
    pub fn parse(tokens: &mut Lexer<'a>) -> Result<Self, ASTError> {
        let stmt = match tokens.next() {
            Token::Print => {
                let variable = AST::parse_expr(tokens)?;
                let mut condition = None;

                if matches!(tokens.peek(), Token::If) {
                    // Consume If token
                    let _ = tokens.next();
                    condition = Some(AST::parse_expr(tokens)?);
                }

                Stmt::Print {
                    variable,
                    condition,
                }
            }
            Token::Break => {
                let location = AST::parse_location(tokens)?;
                let mut condition = None;

                if matches!(tokens.peek(), Token::If) {
                    // Consume If token
                    let _ = tokens.next();
                    condition = Some(AST::parse_expr(tokens)?);
                }

                Stmt::Break {
                    location,
                    condition,
                }
            }
            Token::Continue => Stmt::Continue,
            Token::Run => Stmt::Run,
            Token::Quit => Stmt::Quit,
            other => panic!("{:?} + {:?}", other, tokens),
        };

        Ok(Self { stmt })
    }

    fn parse_location(tokens: &mut Lexer<'a>) -> Result<Location<'a>, ASTError> {
        match tokens.peek() {
            Token::Location((lhs, rhs)) => {
                let line = rhs.parse::<u32>()?;

                Ok(Location::FileLine { file: lhs, line })
            }
            _ => Ok(Location::Expr(AST::parse_expr(tokens)?)),
        }
    }

    /// Entry for parsing expressions
    fn parse_expr(tokens: &mut Lexer<'a>) -> Result<Node<'a>, ASTError> {
        AST::parse_comparision(tokens)
    }

    /// Parse expressions with comparisons eg. x > y
    fn parse_comparision(tokens: &mut Lexer<'a>) -> Result<Node<'a>, ASTError> {
        let mut lhs = AST::parse_additive(tokens)?;

        loop {
            let op = tokens.peek();
            match op {
                Token::LAngleBracket | Token::RAngleBracket => {
                    // Consume token and drop reference
                    let op = tokens.next();

                    let rhs = AST::parse_additive(tokens)?;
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

    /// Parse expressions with addition and subtraction
    fn parse_additive(tokens: &mut Lexer<'a>) -> Result<Node<'a>, ASTError> {
        let mut lhs = AST::parse_term(tokens)?;

        loop {
            let op = tokens.peek();
            match op {
                Token::Plus | Token::Minus => {
                    // Consume token and drop reference
                    let op = tokens.next();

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
        let mut lhs = AST::parse_cast(tokens)?;

        loop {
            // View token without consuming
            let op = tokens.peek();
            match op {
                Token::Star | Token::Slash => {
                    // Consume token and drop reference
                    let op = tokens.next();

                    let rhs = AST::parse_cast(tokens)?;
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

    /// Parse cast expressions like 'x as u32'
    fn parse_cast(tokens: &mut Lexer<'a>) -> Result<Node<'a>, ASTError> {
        let mut value = AST::parse_unary(tokens)?;

        loop {
            let op = tokens.peek();
            match op {
                Token::As => {
                    // Consume 'As' token
                    let _ = tokens.next();

                    let val_type = AST::parse_type(tokens)?;
                    value = Node::CastExpr {
                        value: Box::new(value),
                        val_type,
                    };
                }
                _ => break,
            }
        }

        Ok(value)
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
            return AST::parse_postfix(tokens);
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

        // After all unary expressions, get the expression being operated on
        *child_ptr = Box::new(AST::parse_postfix(tokens)?);

        Ok(node)
    }

    fn parse_postfix(tokens: &mut Lexer<'a>) -> Result<Node<'a>, ASTError> {
        let mut target = AST::parse_factor(tokens)?;

        loop {
            let op = tokens.peek();
            match op {
                Token::Dot => {
                    // Consume . token
                    let _ = tokens.next();

                    let field = AST::parse_factor(tokens)?;

                    // If both sides of a dot operation are integers
                    // It is not an access operation on struct but a float
                    if let Node::Int(decimal) = target {
                        if let Node::Int(mantissa) = field {
                            let float = format!("{}.{}", decimal, mantissa).parse::<f64>()?;

                            target = Node::Float(float);
                            continue;
                        }
                    }

                    target = Node::StructFieldExpr {
                        target: Box::new(target),
                        field: Box::new(field),
                    };
                }
                Token::LBracket => {
                    // Consume [ token
                    let _ = tokens.next();

                    let index = AST::parse_factor(tokens)?;
                    target = Node::ArrayIndexExpr {
                        target: Box::new(target),
                        index: Box::new(index),
                    };

                    // Consume ] token
                    let _ = tokens.next();
                }
                _ => break,
            }
        }

        Ok(target)
    }

    /// Base case: parse literal expressions
    /// Also parses parens by starting another recursive call to resolve the inner
    fn parse_factor(tokens: &mut Lexer<'a>) -> Result<Node<'a>, ASTError> {
        let op = tokens.next();
        match op {
            Token::LParen => {
                let val = AST::parse_expr(tokens)?;
                // Consume right paren
                tokens.next();

                Ok(val)
            }
            Token::Int(num) => Ok(Node::Int(num)),
            Token::Literal(lit) => Ok(Node::Literal(lit)),
            _ => Err(ASTError::SyntaxError),
        }
    }

    fn parse_type(tokens: &mut Lexer<'a>) -> Result<ValueType<'a>, ASTError> {
        match tokens.next() {
            Token::Literal(type_) => Ok(ValueType::Base(type_)),
            Token::Star => match tokens.peek() {
                Token::Const | Token::Mut => {
                    let mut ptr_type: PtrType = PtrType::default();
                    loop {
                        let qualifier = if tokens.next() == Token::Const {
                            "*const "
                        } else {
                            "*mut "
                        };

                        ptr_type.name.push_str(qualifier);
                        ptr_type.depth += 1;

                        match tokens.next() {
                            Token::Star => {}
                            Token::Literal(type_) => {
                                ptr_type.name.push_str((*type_).into());
                                break;
                            }
                            _ => {}
                        }
                    }

                    return Ok(ValueType::PtrType(ptr_type));
                }
                _ => return Err(ASTError::UnrecognizedType),
            },
            _ => return Err(ASTError::UnrecognizedType),
        }
    }
}

use std::num::{ParseFloatError, ParseIntError};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum ASTError {
    #[error("Failed to convert token")]
    TokenFailure(#[from] TokenConversionError),

    #[error("Failed to parse integer")]
    ParseIntFailure(#[from] ParseIntError),

    #[error("Failed to parse float")]
    ParseFloatFailure(#[from] ParseFloatError),

    #[error("Target type in cast operator not supported")]
    UnrecognizedType,

    #[error("Syntax not supported")]
    SyntaxError,
}
