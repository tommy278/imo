use crate::dwarf::debug_info::ParamType;
use crate::eval::ast::{Node, Stmt, AST};
use crate::session::{variable::DebugValue, DebugSession};

#[derive(Debug)]
pub enum EvaluateResult {
    Run,
    Continue,
    Quit,
    Print(DebugValue),
}

pub fn evaluate(session: &mut DebugSession, ast: &mut AST) -> Result<EvaluateResult, EvalError> {
    match &ast.stmt {
        Stmt::Print(node) => {
            let res = eval_expr(session, node).unwrap();
            println!("{:?}", res);
            return Ok(EvaluateResult::Print(res));
        }
        Stmt::Run => {
            if session.is_idle() {
                session.toggle_running();
                session.continue_session().unwrap();
            }
        }
        Stmt::Continue => {
            if !session.is_idle() {
                session.continue_session().unwrap();
            }
        }
        Stmt::Quit => {
            return Ok(EvaluateResult::Quit);
        }
    }

    Ok(EvaluateResult::Print(DebugValue::Err(
        "Not implemented yet".to_string(),
    )))
}

pub fn eval_expr<'a>(session: &mut DebugSession, node: &Node<'a>) -> Result<DebugValue, EvalError> {
    match node {
        Node::Literal(var) => {
            let scope = session.find_specified_param(ParamType::All).unwrap();
            let param_result = session.get_param_value(&scope, var).unwrap().unwrap();
            Ok(param_result)
        }
        _ => todo!(),
    }
}

use thiserror::Error;
#[derive(Debug, Error)]
pub enum EvalError {
    #[error("Could not find varibale {0} within current scope")]
    VariableNotFound(String),
}
