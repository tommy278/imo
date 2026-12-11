pub mod ast;
pub mod error;
pub mod lexer;

pub trait UnaryConverter {
    fn unary_convert(&self) -> ast::UnaryOperator;
}

pub trait BinaryConverter {
    fn binary_convert(&self) -> ast::BinaryOperator;
}
