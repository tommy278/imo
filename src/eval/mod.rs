pub mod parser;
pub mod error;
pub mod interpreter;
pub mod lexer;

pub trait TokenConverter {
    type Error;
    fn unary_convert(&self) -> Result<parser::UnaryOperator, Self::Error>;
    fn binary_convert(&self) -> Result<parser::BinaryOperator, Self::Error>;
}

#[derive(Debug, thiserror::Error)]
pub enum TokenConversionError {
    #[error("Could not convert token into valid unary operator")]
    UnaryConversionFailure,

    #[error("Could not convert token into valid binary operator")]
    BinaryConversionFailure,
}
