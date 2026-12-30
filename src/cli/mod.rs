pub mod utils;

use crate::dwarf::debug_info::ParamType;
use crate::session::DebugSession;
use owo_colors::OwoColorize;
use rustyline::error::ReadlineError;
use rustyline::{DefaultEditor, Result};
use utils::{
    display_backtrace_help, display_break_help, display_clear_help, display_continue_help,
    display_delete_help, display_disable_help, display_disw_help, display_enable_help,
    display_error, display_ew_help, display_finish_help, display_help, display_info_help,
    display_list_help, display_next_help, display_print_help, display_quit_help,
    display_single_step_help, display_step_help, display_watch_help, display_wd_help, flush_output,
    get_address, handle_cmd, handle_event_by_index, parse_arg, parse_line_arg,
};

use crate::eval::interpreter::EvaluateResult;
use crate::session::operations::OperationType;

#[cfg(target_os = "linux")]
use crate::cli::utils::{
    handle_breakpoint_clearing, handle_breakpoint_with_addr, handle_watchpoint_setting,
};

use crate::fmt::PrettyPrint;
use std::io::Write;

/// Display an interactive menu at breakpoints
pub fn handle_user_debugger_menu(session: &mut DebugSession, rl: &mut DefaultEditor) -> Result<()> {
    let mut stdout = std::io::stdout().lock();
    loop {
        let read_line = rl.readline("(\x1b[36mimo\x1b[0m) ");

        match read_line {
            Ok(line) => {
                rl.add_history_entry(line.as_str())?;

                let mut parts = line.split_whitespace();

                let mut lex = crate::eval::lexer::Lexer::new(parts.clone());
                writeln!(&mut stdout, "Lexer: {:?}", lex);
                let ast = crate::eval::parser::AST::parse(&mut lex);
                writeln!(&mut stdout, "Parser: {:?}", ast);

                let eval = crate::eval::interpreter::evaluate(session, &mut ast.unwrap());

                match eval {
                    Ok(EvaluateResult::Quit) => break Ok(()),
                    Ok(EvaluateResult::Run) => break Ok(()),
                    Ok(EvaluateResult::Continue) => break Ok(()),
                    Ok(EvaluateResult::Print(val)) => {
                        val.pretty_print(&mut stdout, session)?;
                        writeln!(&mut stdout, "");
                    }
                    _ => {}
                }
            }
            _ => unimplemented!(),
        }
    }
}
