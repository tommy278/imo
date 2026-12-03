pub mod utils;

use crate::dwarf::debug_info::ParamType;
use crate::session::{variable::DebugValue, DebugSession};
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

use crate::session::operations::OperationType;

#[cfg(target_os = "linux")]
use crate::cli::utils::{
    handle_breakpoint_clearing, handle_breakpoint_setting, handle_breakpoint_with_addr,
    handle_watchpoint_setting,
};

/// Display an interactive menu at breakpoints
pub fn handle_user_debugger_menu(session: &mut DebugSession, rl: &mut DefaultEditor) -> Result<()> {
    loop {
        let read_line = rl.readline("(\x1b[36mimo\x1b[0m) ");

        match read_line {
            Ok(line) => {
                rl.add_history_entry(line.as_str())?;

                let mut parts = line.split_whitespace();

                let Some(part) = parts.next() else {
                    continue;
                };

                match part {
                    "run" => {
                        if session.is_idle() {
                            session.toggle_running();
                            if let Err(err) = session.continue_session() {
                                eprintln!("{err}")
                            }
                            return Ok(());
                        } else {
                            println!("Session is already running")
                        }
                    }
                    "c" | "continue" => {
                        if !session.is_idle() {
                            session.toggle_running();
                            if let Err(err) = session.continue_session() {
                                eprintln!("{err}")
                            }
                            return Ok(());
                        } else {
                            println!("Session not started yet")
                        }
                    }
                    // Step a single instruction
                    "si" | "stepi" => handle_cmd!(session, session.complete_single_step()),
                    // Step into
                    "s" | "step" => handle_cmd!(session, session.begin_step_into()),
                    // Step Over / Next
                    "n" | "next" => handle_cmd!(session, session.begin_step_over()),

                    "f" | "fin" | "finish" => handle_cmd!(session, session.begin_finish()),

                    #[cfg(target_os = "linux")]
                    "w" | "watch" => {
                        let arg = parse_arg!(parts, "break");
                        // Handle setting watchpoint if var name and line_number are provided
                        // Example : watch foo:32
                        if let Some((var_name, line_num)) = arg.split_once(":") {
                            let line_number = parse_line_arg!(line_num, u32);

                            // By default, the trigger is only when the variable changes of value
                            let access = parts.next().unwrap_or("c");

                            handle_watchpoint_setting(session, &var_name, access, line_number);
                            continue;
                        } else {
                            display_error!(
                                "Please provide the variable name and the corresponding line"
                            )
                        }
                    }

                    #[cfg(target_os = "linux")]
                    "b" | "break" => {
                        let arg = parse_arg!(parts, "break");

                        // Breaking at raw addresses
                        if arg.starts_with('*') {
                            let breakpoint_addr = get_address!(arg);
                            handle_breakpoint_with_addr!(create, session, breakpoint_addr);
                            continue;
                        }

                        // Handle setting breakpoint if filename and line_number are provided
                        // eg: break running_task:6
                        if let Some((file_name, line_num)) = arg.split_once(":") {
                            let line_number = parse_line_arg!(line_num, u32);

                            let line_index =
                                session.get_specific_breakpoint_target(file_name, line_number);

                            handle_breakpoint_setting(session, &line_index, line_number);
                            continue;
                        }

                        if let Some(breakpoint_addr) = session.get_func_low_pc(arg) {
                            handle_breakpoint_with_addr!(create, session, breakpoint_addr);
                            continue;
                        }

                        // Handle setting breakpoint if only line_number is provided
                        // eg: break 12

                        let line_number = parse_line_arg!(arg, u32);
                        let Some(line_index) = session.get_operation_target(line_number) else {
                            display_error!("Cannot set breakpoint at target");
                            continue;
                        };
                        handle_breakpoint_setting(session, &line_index, line_number);
                    }
                    #[cfg(target_os = "linux")]
                    "clear" => {
                        let arg = parse_arg!(parts, "clear");

                        // Handle clearing breakpoint if filename and line_number are provided
                        // eg: clear running_task:6
                        if let Some((file_name, line_number)) = arg.split_once(":") {
                            let line_number = parse_line_arg!(line_number, u32);
                            handle_breakpoint_clearing(session, line_number, Some(file_name));
                            continue;
                        }

                        if let Some(breakpoint_addr) = session.get_func_low_pc(arg) {
                            handle_breakpoint_with_addr!(clear, session, breakpoint_addr);
                            continue;
                        }

                        if arg.starts_with('*') {
                            let breakpoint_addr = get_address!(arg);
                            handle_breakpoint_with_addr!(clear, session, breakpoint_addr);
                            continue;
                        }

                        // Handle clearing breakpoint if only line_number is provided
                        // eg: clear 12

                        let line_number = parse_line_arg!(arg, u32);
                        handle_breakpoint_clearing(session, line_number, None);
                    }
                    #[cfg(target_os = "linux")]
                    "d" | "delete" => {
                        let arg = parse_arg!(parts, "delete");

                        let user_index = parse_line_arg!(arg, usize);
                        handle_event_by_index(
                            session,
                            user_index,
                            |s, idx| s.delete_breakpoint(idx),
                            "delete",
                            OperationType::Breakpoint,
                        );
                    }
                    #[cfg(target_os = "linux")]
                    "dw" | "delete-w" | "delete-watchpoint" | "del-watch" => {
                        let arg = parse_arg!(parts, "delete-watchpoint");

                        let user_index = parse_line_arg!(arg, usize);
                        handle_event_by_index(
                            session,
                            user_index,
                            |s, idx| s.delete_watchpoint(idx),
                            "delete ",
                            OperationType::Watchpoint,
                        );
                    }
                    #[cfg(target_os = "linux")]
                    "e" | "enable" => {
                        let arg = parse_arg!(parts, "enable");

                        let user_index = parse_line_arg!(arg, usize);
                        handle_event_by_index(
                            session,
                            user_index,
                            |s, idx| s.enable_breakpoint(idx),
                            "enable",
                            OperationType::Breakpoint,
                        );
                    }
                    #[cfg(target_os = "linux")]
                    "ew" | "enable-w" | "enable-watchpoint" | "ena-watch" => {
                        let arg = parse_arg!(parts, "enable");

                        let user_index = parse_line_arg!(arg, usize);
                        handle_event_by_index(
                            session,
                            user_index,
                            |s, idx| s.enable_watchpoint(idx),
                            "enable ",
                            OperationType::Watchpoint,
                        );
                    }
                    #[cfg(target_os = "linux")]
                    "dis" | "disable" => {
                        let arg = parse_arg!(parts, "disable");

                        let user_index = parse_line_arg!(arg, usize);
                        handle_event_by_index(
                            session,
                            user_index,
                            |s, idx| s.disable_breakpoint(idx),
                            "disable ",
                            OperationType::Breakpoint,
                        );
                    }
                    #[cfg(target_os = "linux")]
                    "disw" | "disable-watchpoint" | "dis-watch" => {
                        let arg = parse_arg!(parts, "disable");

                        let user_index = parse_line_arg!(arg, usize);
                        handle_event_by_index(
                            session,
                            user_index,
                            |s, idx| s.disable_watchpoint(idx),
                            "disable",
                            OperationType::Watchpoint,
                        );
                    }
                    "i" | "info" => {
                        let arg = parse_arg!(parts, "info");

                        match arg {
                            #[cfg(target_os = "linux")]
                            "b" | "break" | "breakpoints" => {
                                if session.breakpoint_index_tracker.is_empty() {
                                    println!("No breakpoint found");
                                    continue;
                                }
                                for (idx, bp) in session.breakpoint_index_tracker.iter().enumerate()
                                {
                                    // NOTE: User index is 1 based
                                    if let Some(bp) = bp {
                                        let user_idx = idx + 1;
                                        println!("{} {}", user_idx.cyan(), bp);
                                    }
                                }
                            }
                            #[cfg(target_os = "linux")]
                            "w" | "watch" | "watchpoints" => {
                                if session.watchpoints.watchpoints_index_tracker.is_empty() {
                                    println!("No watchpoint found");
                                    continue;
                                }
                                for (idx, wp) in session
                                    .watchpoints
                                    .watchpoints_index_tracker
                                    .iter()
                                    .enumerate()
                                {
                                    if let Some(wp) = wp {
                                        let user_idx = idx + 1;
                                        println!("{} {}", user_idx.cyan(), wp)
                                    }
                                }
                            }
                            "r" | "reg" | "regs" | "register" | "registers" => {
                                if let Ok(regs) = session.get_regs() {
                                    println!("{}", regs);
                                } else {
                                    display_error!("Failed to fetch registers");
                                }
                            }
                            "lo" | "local" | "locals" => {
                                match session
                                    .get_all_values_for_specified_param(ParamType::Variable)
                                {
                                    Ok(field) => {
                                        if field.is_empty() {
                                            println!("No variable in scope");
                                        }

                                        for (name, val) in field.iter() {
                                            print!("{} = ", name);
                                            flush_output();

                                            if let Some(val) = val {
                                                println!("{}", val);
                                            } else {
                                                display_error!("<Could not parse variable>")
                                            }
                                        }
                                    }
                                    Err(e) => display_error!("{}", e),
                                }
                            }
                            "a" | "arg" | "args" | "argument" | "arguments" => {
                                match session
                                    .get_all_values_for_specified_param(ParamType::Argument)
                                {
                                    Ok(field) => {
                                        if field.is_empty() {
                                            println!("No argument in scope");
                                        }

                                        for (name, val) in field.iter() {
                                            print!("{} = ", name);
                                            flush_output();

                                            if let Some(val) = val {
                                                println!("{}", val);
                                            } else {
                                                display_error!("<Could not parse argument>")
                                            }
                                        }
                                    }
                                    Err(e) => display_error!("{}", e),
                                }
                            }
                            _ => {
                                display_error!(
                                    "Unsupported command: Use help for valid valid commands"
                                )
                            }
                        }
                    }
                    "p" | "print" => {
                        let mut arg = parse_arg!(parts, "print");

                        let mut arr_idx: Option<usize> = None;
                        // Split cmd in p arr[10] to
                        // p arr  10]
                        if let Some((var_name, raw_idx)) = arg.split_once("[") {
                            arg = var_name;

                            // Strip trailing ']' and parse as a num
                            arr_idx = raw_idx[..raw_idx.len() - 1].parse::<usize>().ok();
                        }

                        let scope_result = session.find_specified_param(ParamType::All);
                        match scope_result {
                            Ok(scope) => {
                                let param_result = session.get_param_value(&scope, arg);

                                match param_result {
                                    Ok(param) => {
                                        if let Some(val) = param {
                                            match val {
                                                DebugValue::Array(ref arr) => {
                                                    if let Some(idx) = arr_idx {
                                                        if idx >= arr.len() {
                                                            display_error!("Index out of bounds");
                                                            continue;
                                                        }

                                                        // Index into the array and print the
                                                        // singular value
                                                        println!("{}[{}] = {}", arg, idx, arr[idx]);
                                                        continue;
                                                    }

                                                    // No idx provided -> Print the whole array
                                                    println!("{} = {}", arg, val)
                                                }
                                                DebugValue::Vec(ref arr) => {
                                                    if let Some(idx) = arr_idx {
                                                        if idx >= arr.len() {
                                                            display_error!("Index out of bounds");
                                                            continue;
                                                        }

                                                        // Index into the array and print the
                                                        // singular value
                                                        println!("{}[{}] = {}", arg, idx, arr[idx]);
                                                        continue;
                                                    }

                                                    // No idx provided -> Print the whole array
                                                    println!("{} = {}", arg, val)
                                                }
                                                _ => println!("{} = {}", arg, val),
                                            }
                                        } else {
                                            display_error!(
                                                "Var '{}' not in scope at current breakpoint",
                                                arg
                                            );
                                        }
                                    }
                                    Err(err) => {
                                        display_error!("Error occured parsing variable: {}", err)
                                    }
                                }
                            }
                            Err(err) => display_error!("Could not resolve current scope: {}", err),
                        }
                    }
                    "bt" | "backtrace" => match session.backtrace() {
                        Ok(stack_frames) => {
                            if stack_frames.is_empty() {
                                display_error!(
                                    "Could not find stack frame info for current location"
                                );
                            }

                            let mut frame = 0;
                            stack_frames.iter().for_each(|f| {
                                println!("#{:<4} {}", frame, f);
                                frame += 1;
                            });
                        }
                        Err(e) => {
                            display_error!("{}", e)
                        }
                    },
                    "l" | "ls" | "list" => {
                        if !session.is_idle() {
                            match session.get_current_list_entry() {
                                Some(list) => {
                                    list.iter().for_each(|s| {
                                        println!("{s}");
                                    });
                                }
                                None => {
                                    display_error!("Could not resolve path");
                                }
                            }
                        } else {
                            println!("Session not started yet")
                        }
                    }
                    "q" | "quit" => {
                        // End current debug session
                        if let Err(e) = session.kill_session() {
                            display_error!("{}", e)
                        }
                        return Ok(());
                    }
                    "h" | "help" => {
                        if let Some(arg) = parts.next() {
                            match arg {
                                "b" | "break" => display_break_help(),
                                "clear" => display_clear_help(),
                                "e" | "enable" => display_enable_help(),
                                "dis" | "disable" => display_disable_help(),
                                "d" | "delete" => display_delete_help(),
                                "c" | "cont" | "continue" => display_continue_help(),
                                "n" | "next" => display_next_help(),
                                "si" | "stepi" => display_single_step_help(),
                                "s" | "step" => display_step_help(),
                                "f" | "fin" | "finish" => display_finish_help(),
                                "p" | "print" => display_print_help(),
                                "i" | "info" => display_info_help(),
                                "bt" | "backtrace" => display_backtrace_help(),
                                "l" | "ls" | "list" => display_list_help(),
                                "q" | "quit" => display_quit_help(),
                                "w" | "watch" => display_watch_help(),
                                "dw" => display_wd_help(),
                                "disw" => display_disw_help(),
                                "ew" => display_ew_help(),
                                _ => eprintln!("No help entry exists for {} cmd", arg.red()),
                            }
                            continue;
                        }

                        display_help()
                    }
                    _ => {
                        display_error!("Unsupported command. Use 'help' for valid commands");
                    }
                }
            }
            Err(ReadlineError::Interrupted) => {
                println!("Use 'q' to quit current session")
            }
            Err(ReadlineError::Eof) => {
                continue;
            }
            Err(e) => {
                eprintln!("Failed due to {}", e.red());
                break Ok(());
            }
        }
    }
}
