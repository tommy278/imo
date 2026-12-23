use std::path::Path;

use crate::dwarf::debug_info::ParamType;
use crate::eval::parser::{Location, Node, Stmt, AST};
use crate::session::{operations::OperationResult, variable::DebugValue, DebugSession};

#[derive(Debug)]
pub enum EvaluateResult {
    Run,
    Continue,
    Quit,
    Break(OperationResult),
    Print(DebugValue),
}

pub fn evaluate(session: &mut DebugSession, ast: &mut AST) -> Result<EvaluateResult, EvalError> {
    match &ast.stmt {
        Stmt::Print {
            variable,
            condition,
        } => {
            let res = eval_expr(session, variable).unwrap();
            println!("{:?}", res);
            return Ok(EvaluateResult::Print(res));
        }
        Stmt::Break {
            location,
            condition,
        } => match location {
            Location::FileLine { file, line } => {
                let res = session.create_breakpoint_with_location(*line, Some(Path::new(*file)))?;
                return Ok(EvaluateResult::Break(res));
            }
            _ => todo!(),
        },
        Stmt::Run => {
            if session.is_idle() {
                session.toggle_running();
                session.continue_session().unwrap();
            }

            Ok(EvaluateResult::Run)
        }
        Stmt::Continue => {
            if !session.is_idle() {
                session.continue_session().unwrap();
            }

            Ok(EvaluateResult::Continue)
        }
        Stmt::Quit => {
            session.kill_session().unwrap();

            Ok(EvaluateResult::Quit)
        }
        _ => todo!(),
    }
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

use crate::sys::SystemError;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum EvalError {
    #[error("Could not find varibale {0} within current scope")]
    VariableNotFound(String),

    // TODO: Add system error
    #[error("Failure to execute system command: {0}")]
    SystemFailure(#[from] SystemError),
}
