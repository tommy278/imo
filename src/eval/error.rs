use crate::eval::parser::ASTError;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum EvalError {
    #[error("Failed to parse input: {0}")]
    ParseFailure(#[from] ASTError),
}
