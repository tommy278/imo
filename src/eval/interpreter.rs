use std::path::Path;

use crate::dwarf::debug_info::ParamType;
use crate::eval::parser::{BinaryOperator, Location, Node, Stmt, UnaryOperator, ValueType, AST};
use crate::session::{
    error::VariableParseError,
    operations::OperationResult,
    variable::{DebugValue, TypeTracker, VariableInfo},
    DebugSession,
};

#[derive(Debug)]
pub enum EvaluateResult {
    Run,
    Continue,
    Quit,
    Break(OperationResult),
    Print(DebugValue),
}

pub type EvalContext = VariableInfo;

impl EvalContext {
    pub fn upd_from_var_info(&mut self, info: &VariableInfo) {
        self.address = info.address;
        self.type_offset = info.type_offset;
        self.var_type = info.var_type.clone();
    }
}

pub fn evaluate(session: &mut DebugSession, ast: &mut AST) -> Result<EvaluateResult, EvalError> {
    match &ast.stmt {
        Stmt::Print {
            variable,
            condition,
        } => {
            let mut ctx = EvalContext::default();
            let res = eval_expr(session, variable, &mut ctx)?;
            println!("{:?}", ctx);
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
                session.continue_session()?;
            }

            Ok(EvaluateResult::Run)
        }
        Stmt::Continue => {
            if !session.is_idle() {
                session.continue_session()?;
            }

            Ok(EvaluateResult::Continue)
        }
        Stmt::Quit => {
            session.kill_session()?;

            Ok(EvaluateResult::Quit)
        }
        _ => todo!(),
    }
}

/// Base evaluator for all expressions
pub fn eval_expr<'a>(
    session: &mut DebugSession,
    node: &Node<'a>,
    ctx: &mut EvalContext,
) -> Result<DebugValue, EvalError> {
    match node {
        Node::Int(num) => Ok(DebugValue::Unsigned(num.parse::<u64>()?)),
        Node::Float { decimal, mantissa } => Ok(DebugValue::Float(
            format!("{}.{}", decimal, mantissa).parse::<f64>()?,
        )),
        Node::UnaryExpr { op, child } => {
            let child_val = eval_expr(session, child, ctx)?;

            match op {
                UnaryOperator::Pos => return Ok(child_val.pos()),
                UnaryOperator::Neg => return Ok(child_val.neg()),
                UnaryOperator::Deref => return Ok(child_val.deref(session, ctx)),
                UnaryOperator::Ref => return Ok(child_val.reference(session, ctx)),
            }
        }
        Node::BinaryExpr { op, lhs, rhs } => {
            let lhv = eval_expr(session, lhs, ctx)?;
            let rhv = eval_expr(session, rhs, ctx)?;

            match op {
                BinaryOperator::Add => {
                    return Ok(lhv.add(rhv));
                }
                BinaryOperator::Sub => {
                    return Ok(lhv.sub(rhv));
                }
                BinaryOperator::Mul => {
                    return Ok(lhv.mul(rhv));
                }
                BinaryOperator::Div => {
                    return Ok(lhv.div(rhv));
                }
                _ => unreachable!(),
            }
        }
        Node::StructFieldExpr { target, field } => {
            let target_val = eval_expr(session, target, ctx)?;
            let field_val = eval_field(session, field, ctx)?;

            return Ok(target_val.access_field(field_val, session, ctx));
        }
        Node::ArrayIndexExpr { target, index } => {
            let target_val = eval_expr(session, target, ctx)?;
            let index_val = eval_expr(session, index, ctx)?;

            return Ok(target_val.index(index_val, session, ctx));
        }
        Node::CastExpr {
            value: node_value,
            val_type,
        } => {
            let value = eval_expr(session, node_value, ctx)?;

            if let Some(type_) = ValueType::to_variable_type(val_type) {
                return Ok(value.cast(session, type_, ctx));
            }

            todo!("Not implemented yet")
        }
        Node::Literal(var) => {
            // First try to find a variable with name
            if let Ok(info) = session.get_variable_info(var, ParamType::All) {
                ctx.upd_from_var_info(&info);

                let variable = session.get_variable_with_info(&info).unwrap().unwrap();
                return Ok(variable);
            }

            // If not possible then find a function with said name
            if let Some(func) = session.get_debug_func(var) {
                return Ok(func);
            }

            // If not possible then no match found
            Err(EvalError::VariableNotFound(var.to_string()))
        }
        _ => todo!(),
    }
}

/// Evaluator for fields in a struct
pub fn eval_field<'a>(
    session: &mut DebugSession,
    node: &Node<'a>,
    ctx: &mut EvalContext,
) -> Result<DebugValue, EvalError> {
    match node {
        Node::Literal(var) => {
            if let Ok(info) = session.get_variable_info(var, ParamType::All) {
                ctx.upd_from_var_info(&info);

                let variable = session.get_variable_with_info(&info).unwrap().unwrap();
                return Ok(variable);
            }

            Ok(DebugValue::StringSlice(var.to_string()))
        }
        _ => eval_expr(session, node, ctx),
    }
}

use crate::sys::SystemError;
use std::num::{ParseFloatError, ParseIntError};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum EvalError {
    #[error("Could not find varibale {0} within current scope")]
    VariableNotFound(String),

    #[error("Failure to execute system command: {0}")]
    SystemFailure(#[from] SystemError),

    #[error("Failure to parse variable: {0}")]
    VariableParseFailure(#[from] VariableParseError),

    #[error("Failed to parse integer")]
    ParseIntFailure(#[from] ParseIntError),

    #[error("Failed to parse float")]
    ParseFloatFailure(#[from] ParseFloatError),
}
