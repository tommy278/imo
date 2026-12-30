use crate::cli::handle_user_debugger_menu;
use crate::display_error;
use crate::error::DebuggerError;
use crate::session::{execution::CurrentStopCmd, DebugSession};
use crate::sys::linux::error::LinuxError;
use crate::sys::linux::watchpoint::watch;
use crate::sys::registers::RegisterViewer;
use nix::sys::ptrace;
use nix::sys::signal::{raise, Signal};
use nix::sys::wait::{waitpid, WaitStatus};
use nix::unistd::{fork, ForkResult};
use owo_colors::OwoColorize;
use rustyline::DefaultEditor;

macro_rules! wait {
    ($child: expr) => {
        waitpid($child, None).map_err(|e| LinuxError::Ptrace(e))
    };
}

macro_rules! set_regs {
    ($pid: expr, $regs: expr) => {
        ptrace::setregs($pid, $regs).map_err(|e| LinuxError::Ptrace(e))
    };
}

/// Begin the parent and child processes.
/// \
/// Child Process executes the binary.
/// \
/// Parent Process begins the loop that monitors child process
pub fn debug(rl: &mut DefaultEditor, binary_path: &str) -> Result<(), DebuggerError> {
    let fork_result = unsafe { fork() }.map_err(|e| LinuxError::Ptrace(e))?;

    match fork_result {
        ForkResult::Child => {
            ptrace::traceme().map_err(|e| LinuxError::Ptrace(e))?;

            // Stop child to avoid race condition with parent
            raise(Signal::SIGSTOP).map_err(|e| LinuxError::Ptrace(e))?;

            let path = std::ffi::CString::new(binary_path).map_err(|e| LinuxError::CString(e))?;

            let err = nix::unistd::execv(&path, &[&path]).unwrap_err();

            eprintln!("Failed to execute process: {}", err);
            Ok(())
        }

        ForkResult::Parent { child } => {
            // Catch the initial SIGSTOP from the child
            let _status_1 = wait!(child)?;

            // Tell child to continue to the execv call
            ptrace::cont(child, None).map_err(|e| LinuxError::Ptrace(e))?;

            // Catch the automatic SIGTRAP generated after execv finishes loading
            let _status_2 = wait!(child)?;

            // Setup session cache
            let mut session = DebugSession::new(child, binary_path)?;

            // Handle initial user input
            handle_user_debugger_menu(&mut session, rl)?;

            // Enter the event execution loop
            loop {
                if session.current_cmd.is_completed() {
                    let source_display = session.get_current_source_file();
                    println!("{}", source_display);
                    handle_user_debugger_menu(&mut session, rl)?;
                }

                let status = wait!(child)?;
                match status {
                    WaitStatus::Exited(_, code) => {
                        return Err(DebuggerError::Exit(code));
                    }
                    WaitStatus::Stopped(pid, sig) => {
                        if let Ok(mut regs) = ptrace::getregs(pid) {
                            // if let Ok(accessed_register) = watch(pid) {
                            //     for register in accessed_register {
                            //         match session.get_changed_watchpoint_from_register(&register) {
                            //             Ok(Some(result)) => println!("{}", result),
                            //             Err(e) => display_error!(
                            //                 "Error while observing a watchpoint : {}",
                            //                 e
                            //             ),
                            //             _ => {}
                            //         }
                            //     }
                            // }
                            session.registers = Some(RegisterViewer { regs });
                            // If stop was due to SIGTRAP, do not forward it to the child.
                            // Pass None to let the child continue its execution.
                            if sig == Signal::SIGTRAP {
                                assert!(!session.is_idle());
                                match session.current_cmd {
                                    CurrentStopCmd::SingleStep => {
                                        session.current_cmd = CurrentStopCmd::Completed;
                                    }
                                    CurrentStopCmd::StepInto {
                                        start_file,
                                        start_line,
                                    } => {
                                        // Location is not valid so step until a valid one is found
                                        let Some(current_location) = session.current_location()
                                        else {
                                            session.single_step()?;
                                            continue;
                                        };

                                        // If the location changed then stop
                                        if current_location.file != start_file
                                            || current_location.line != start_line
                                        {
                                            session.current_cmd = CurrentStopCmd::Completed;
                                        } else {
                                            // Still on the same location keep going
                                            session.single_step()?;
                                        }
                                    }
                                    CurrentStopCmd::StepOver {
                                        start_stack_pointer,
                                        start_file,
                                        start_line,
                                        started_from_inline,
                                    } => {
                                        let current_rsp = regs.rsp;

                                        // If current rsp is greater than the start rsp then we stepped out of a function and should stop there
                                        if current_rsp > start_stack_pointer {
                                            session.current_cmd = CurrentStopCmd::Completed;
                                        }
                                        // If rsp are the same then we are in the same function or it was inlined
                                        else if current_rsp == start_stack_pointer {
                                            // We need location so keep stepping until we find a valid one
                                            let Some(line_row) = session
                                                .find_line_range(regs.rip - session.base_address)
                                            else {
                                                session.single_step()?;
                                                continue;
                                            };

                                            if !line_row.is_stmt {
                                                session.single_step()?;
                                                continue;
                                            }

                                            let current_location = &line_row.location;

                                            // If its not an inline function just step till we areaddress_range. back in same file but not same line
                                            if !started_from_inline {
                                                if start_file == current_location.file
                                                    && start_line != current_location.line
                                                {
                                                    session.current_cmd = CurrentStopCmd::Completed;
                                                } else {
                                                    session.single_step()?;
                                                }
                                                continue;
                                            } else {
                                                // If we are in an inline function, behave exactly like a
                                                // normal stepover with the inclusion
                                                // that it can now step out to a function that is not inlined
                                                let pc = regs.rip - session.base_address;
                                                if (start_file == current_location.file
                                                    && start_line != current_location.line)
                                                    || !session.metadata.is_in_inline(pc)
                                                {
                                                    session.current_cmd = CurrentStopCmd::Completed;
                                                } else {
                                                    session.single_step()?;
                                                }
                                                continue;
                                            }
                                        } else {
                                            // If current rsp is lower then we stepped into a child
                                            // In that case get the return address and continue there
                                            let Some(return_address) = session.get_return_address(
                                                &mut session.virtual_registers()?,
                                            ) else {
                                                session.single_step()?;
                                                continue;
                                            };

                                            let relative_address =
                                                session.get_relative_address(return_address);
                                            session.create_specific_breakpoint(relative_address)?;
                                            session.current_cmd = CurrentStopCmd::StepOut {
                                                original_stack_pointer: start_stack_pointer,
                                                original_file: start_file,
                                                original_line: start_line,
                                                return_address,
                                                started_from_inline,
                                            };
                                            session.continue_session()?;
                                        }
                                    }
                                    CurrentStopCmd::StepOut {
                                        original_stack_pointer,
                                        original_file,
                                        original_line,
                                        return_address,
                                        started_from_inline,
                                    } => {
                                        // A handshake from the step over
                                        // Simply clear breakpoint and send data back to finish stepover to handle completion
                                        let breakpoint_addr = regs.rip - 1;

                                        let relative_address =
                                            session.get_relative_address(breakpoint_addr);
                                        session.clear_specific_breakpoint(relative_address)?;

                                        regs.rip = breakpoint_addr;
                                        set_regs!(pid, regs)?;
                                        session.registers = Some(RegisterViewer { regs });

                                        if return_address == breakpoint_addr {
                                            // If we are at the specific breakpoint to step out from then continue step over like normal
                                            session.current_cmd = CurrentStopCmd::FinishStepOver {
                                                original_stack_pointer,
                                                original_file,
                                                original_line,
                                                started_from_inline,
                                            };
                                            session.single_step()?;
                                        } else {
                                            // If we are at a different breakpoint continue till we reach the target
                                            session.continue_session()?;
                                        }
                                    }
                                    CurrentStopCmd::FinishStepOver {
                                        original_stack_pointer,
                                        original_file,
                                        original_line,
                                        started_from_inline,
                                    } => {
                                        // If we stepped out of original function or back to
                                        // original function then complete else go back to stepping over
                                        if original_stack_pointer >= regs.rsp {
                                            session.current_cmd = CurrentStopCmd::StepOver {
                                                start_stack_pointer: original_stack_pointer,
                                                start_file: original_file,
                                                start_line: original_line,
                                                started_from_inline,
                                            };
                                            session.single_step()?;
                                        } else {
                                            session.current_cmd = CurrentStopCmd::Completed;
                                        }
                                    }
                                    CurrentStopCmd::Finish {
                                        start_stack_pointer,
                                        started_from_inline,
                                    } => {
                                        let current_rsp = regs.rsp;

                                        if current_rsp > start_stack_pointer {
                                            session.current_cmd = CurrentStopCmd::Completed;
                                        } else if started_from_inline
                                            && start_stack_pointer == current_rsp
                                        {
                                            let pc = regs.rip - session.base_address;
                                            if !session.metadata.is_in_inline(pc) {
                                                session.current_cmd = CurrentStopCmd::Completed;
                                            } else {
                                                session.single_step()?;
                                            }
                                            continue;
                                        } else {
                                            let Some(return_address) = session.get_return_address(
                                                &mut session.virtual_registers()?,
                                            ) else {
                                                session.single_step()?;
                                                continue;
                                            };

                                            let relative_address =
                                                session.get_relative_address(return_address);
                                            session.create_specific_breakpoint(relative_address)?;
                                            session.current_cmd = CurrentStopCmd::StepOutFinish {
                                                return_address,
                                                original_stack_pointer: start_stack_pointer,
                                                started_from_inline,
                                            };
                                            session.continue_session()?;
                                        }
                                    }

                                    CurrentStopCmd::StepOutFinish {
                                        return_address,
                                        original_stack_pointer,
                                        started_from_inline,
                                    } => {
                                        // A handshake from the step over
                                        // Simply clear breakpoint and send data back to finish stepover to handle completion
                                        let breakpoint_addr = regs.rip - 1;

                                        let relative_address =
                                            session.get_relative_address(breakpoint_addr);
                                        session.clear_specific_breakpoint(relative_address)?;

                                        regs.rip = breakpoint_addr;
                                        set_regs!(pid, regs)?;

                                        session.registers = Some(RegisterViewer { regs });
                                        if return_address == breakpoint_addr {
                                            // If we are at the specific breakpoint to step out from then continue step over like normal
                                            session.current_cmd = CurrentStopCmd::CompleteFinish {
                                                start_stack_pointer: original_stack_pointer,
                                                started_from_inline: started_from_inline,
                                            };
                                            session.single_step()?;
                                        } else {
                                            // If we are at a different breakpoint continue till we reach the target
                                            session.continue_session()?;
                                        }
                                    }

                                    CurrentStopCmd::CompleteFinish {
                                        start_stack_pointer,
                                        started_from_inline,
                                    } => {
                                        // If we stepped out of original function or back to
                                        // original function then complete else go back to stepping over
                                        if start_stack_pointer >= regs.rsp {
                                            session.current_cmd = CurrentStopCmd::Finish {
                                                start_stack_pointer,
                                                started_from_inline,
                                            };
                                            session.single_step()?;
                                        } else {
                                            session.current_cmd = CurrentStopCmd::Completed;
                                        }
                                    }
                                    CurrentStopCmd::SearchingForValidLocation => {
                                        // If the location is valid then complete the search
                                        if session.current_location().is_some() {
                                            session.current_cmd = CurrentStopCmd::Completed;
                                        } else {
                                            // Location is not valid continue searching
                                            session.single_step()?;
                                        }
                                    }
                                    CurrentStopCmd::Running | CurrentStopCmd::Continuing => {
                                        // On x86/x86_64 CPU the CPU has already advanced to the next instruction before handing control back

                                        // INT3 is exacly 1 byte long so checking the previous byte
                                        // signifies whether there was a breakpoint instruction
                                        let breakpoint_addr = regs.rip - 1;

                                        // Read a word from the child's memory
                                        match ptrace::read(
                                            pid,
                                            breakpoint_addr as ptrace::AddressType,
                                        ) {
                                            Ok(_word) => {
                                                if let Some(bp) = session
                                                    .active_breakpoints
                                                    .get_mut(&breakpoint_addr)
                                                {
                                                    // Rollback the instruction pointer by 1 byte
                                                    regs.rip = breakpoint_addr;

                                                    // Update pid register for future instruction continuation
                                                    set_regs!(pid, regs)?;

                                                    session.registers =
                                                        Some(RegisterViewer { regs });

                                                    // Replace the 0xCC (INT3) back with the previous instruction
                                                    bp.operation.disable(pid)?;

                                                    session.current_cmd = CurrentStopCmd::Completed;
                                                } else {
                                                    // It was probably a SIGTRAP from the step
                                                    handle_user_debugger_menu(&mut session, rl)?;
                                                }
                                            }
                                            Err(err) => {
                                                println!(
                                                    "Failed to read child's memory: {:?}",
                                                    err
                                                );
                                                session.continue_session()?;
                                            }
                                        }
                                    }
                                    // At this state the session should not be Idle or completed
                                    // Completion occurs on the next iteration which is intercepted by the debugger menu to avoid waiting for the child
                                    _ => unreachable!(),
                                }
                            } else {
                                // Forward other unexpected signals (like SIGINT, SIGSEGV) to the child
                                ptrace::cont(pid, sig).map_err(|e| LinuxError::Ptrace(e))?;
                            }
                        }
                    }
                    WaitStatus::Signaled(_, sig, _) => {
                        println!("Child process was killed by {:?} signal", sig);
                        return Ok(());
                    }
                    _ => session.continue_session()?,
                }
            }
        }
    }
}
