use crate::{session::{DebugSession, operations::{ManagedOperation, OperationTarget, PlatformOperation}}};
use owo_colors::OwoColorize;
use std::path::Path;
use crate::sys::SystemError;
use crate::utils::trim_file_path;
use crate::session::operations::OperationResult;

#[cfg(target_os = "linux")]
use crate::sys::linux::PlatformBreakpoint;

#[cfg(target_os = "linux")]
/// A [`PlatformBreakpoint`] wrapped in a [`ManagedOperation`]
pub type ManagedBreakpoint = ManagedOperation<PlatformBreakpoint>;

/// Empty implementation, only for allowing [`PlatformBreakpoint`] to be used as 
/// a Platform operation in [`ManagedOperation`]
#[cfg(target_os = "linux")]
impl PlatformOperation for PlatformBreakpoint {

}

#[derive(Debug, Clone)]
pub struct BreakpointData {
    pub target: Vec<OperationTarget>,
    pub line: u32,
    pub file: Box<Path>,
    pub enabled: bool,
}


#[cfg(target_os = "linux")]
impl DebugSession {
    /// Create a specific breakpoint at a given address
    pub fn create_specific_breakpoint(&mut self, relative_address: u64) -> Result<(), SystemError> {
        let absolute_address = self.get_absolute_address(relative_address);

        // If breakpoint already exists dont write simply increment the reference counter
        if let Some(managed_breakpoint) = self.active_breakpoints.get_mut(&absolute_address) {
            managed_breakpoint.ref_count += 1;
            return Ok(());
        }

        // First time seeing the address
        // Create the breakpoint
        let mut breakpoint = crate::sys::os::PlatformBreakpoint::new(absolute_address);
        breakpoint.enable(self.pid)?;

        self.active_breakpoints
            .insert(absolute_address, ManagedBreakpoint::new(breakpoint));

        Ok(())
    }

    /// Clear breakpoint at specfic breakpoint address
    pub fn clear_specific_breakpoint(&mut self, relative_address: u64) -> Result<(), SystemError> {
        let absolute_address = self.get_absolute_address(relative_address);

        // If breakpoint doesnt exist, simply ignore it
        if let Some(managed_breakpoint) = self.active_breakpoints.get_mut(&absolute_address) {
            if managed_breakpoint.ref_count > 1 {
                // Other breakpoints exist, dont remove it, simply decrement
                managed_breakpoint.ref_count -= 1;
            } else {
                managed_breakpoint.operation.disable(self.pid)?;
                self.active_breakpoints.remove(&absolute_address);
            }
        }

        Ok(())
    }

    /// Get breakpoint target (file name and relative address ) from line number and file name
    pub fn get_specific_breakpoint_target(
        &self,
        file_name: &str,
        line_number: u32,
    ) -> Vec<OperationTarget> {
        let Some(line_index) = self.get_operation_target(line_number) else {
            return vec![];
        };

        line_index
            .into_iter()
            .filter(|x| x.file.ends_with(file_name))
            .collect()
    }

    /// Enable breakpoint at a specific index in the tracker
    pub fn enable_breakpoint(
        &mut self,
        index: usize,
    ) -> Result<OperationResult, SystemError> {
        // NOTE: Safe index, bounds are checked by the cli
        let target = self.breakpoint_index_tracker[index].clone();

        if let Some(mut data) = target {
            // If already enabled, DO NOTHING
            if data.enabled {
                return Ok(OperationResult::AlreadyInState);
            }

            for bp in data.target.iter() {
                self.create_specific_breakpoint(bp.address)?
            }

            data.enabled = true;

            // Update the actual session instance
            self.breakpoint_index_tracker[index] = Some(data);
            return Ok(OperationResult::Updated);
        }

        Ok(OperationResult::NotFound)
    }

    /// Disable breakpoint and returns true if successful
    pub fn disable_breakpoint(
        &mut self,
        index: usize,
    ) -> Result<OperationResult, SystemError> {
        // NOTE: Safe index, bounds are checked by the cli
        let target = self.breakpoint_index_tracker[index].clone();

        if let Some(mut data) = target {
            // If already disabled, DO NOTHING
            if !data.enabled {
                return Ok(OperationResult::AlreadyInState);
            }

            for bp in data.target.iter() {
                self.clear_specific_breakpoint(bp.address)?;
            }

            data.enabled = false;

            // Update the actual session instance
            self.breakpoint_index_tracker[index] = Some(data);
            return Ok(OperationResult::Updated);
        }

        Ok(OperationResult::NotFound)
    }

    /// Deletes breakpoint and returns true if successful
    pub fn delete_breakpoint(
        &mut self,
        index: usize,
    ) -> Result<OperationResult, SystemError> {
        // NOTE: Safe index, bounds are checked by the cli
        let target = self.breakpoint_index_tracker[index].take();

        if let Some(data) = target {
            for bp in data.target.iter() {
                self.clear_specific_breakpoint(bp.address)?
            }
            return Ok(OperationResult::Updated);
        }

        Ok(OperationResult::NotFound)
    }

    /// Create breakpoint with address
    pub fn create_breakpoint_with_addr(&mut self, address: u64) -> Result<OperationResult, SystemError> {
        // Create breakpoint within session
        self.create_specific_breakpoint(address)?;

        // TODO: Specify the type of not found eg. Location not found
        let Some(location) = self.get_location_with_address(address) else {
            return Ok(OperationResult::NotFound);
        };

        let Some(path) = self.interner.get_str(location.file) else {
            return Ok(OperationResult::NotFound);
        };

        let bp_target = OperationTarget {
            file: Box::new(path.into()),
            address
        };

        let line_index = vec![bp_target];

        self.insert_breakpoint(&line_index, location.line)
    }

    /// Create breakpoint with line number and optional file
    pub fn create_breakpoint_with_location(
        &mut self,
        line_number: u32,
        file: Option<&Path>,
    ) -> Result<OperationResult, SystemError> {
        // Target does not exist for provided line number
        let Some(mut line_index) = self.get_operation_target(line_number) else {
            return Ok(OperationResult::NotFound);
        };

        // If file was provided, filter found line_index
        if let Some(file) = file {
            line_index.retain(|f| f.file.ends_with(file))
        }

        if line_index.is_empty() {
            return Ok(OperationResult::NotFound);
        }
        
        // Check if all files are unique
        let default = &line_index[0];
        for target in line_index.iter() {
            if target.file != default.file {
                return Ok(OperationResult::AmbiguousTarget { targets: line_index });
            }
        }

        // If all are the exact same, insert the breakpoints
        self.insert_breakpoint(&line_index, line_number)
    }

    /// Insert the breakpoints into the program and update session
    pub fn insert_breakpoint(&mut self, line_index: &[OperationTarget], line_number: u32) -> Result<OperationResult, SystemError> {
        let mut bp_for_line: u8 = 0;
        for bp in line_index.iter() {
            self.create_specific_breakpoint(bp.address)?;
            bp_for_line += 1;
        }

        self.breakpoint_index_tracker
            .push(Some(BreakpointData::from_target(
                line_index.to_vec(),
                line_number,
                &line_index[0].file,
            )));

        Ok(OperationResult::Created {
            count: bp_for_line,
            target: line_index[0].clone(),
        })
    }

    /// Clear all breakpoint for line_number by default
    /// Only clear specified breakpoints if file name is provided
    pub fn clear_breakpoint(
        &mut self,
        line_number: u32,
        file: Option<&str>,
    ) -> Result<Vec<usize>, SystemError> {
        let mut cleared_breakpoints = Vec::new();
        let mut bp_idx = Vec::new();

        let filter_by_file = file.is_some();

        // Map every breakpoints that macthes the user's choice into being None
        // Store these breakpoints and their indices
        for (idx, opt_bp) in self.breakpoint_index_tracker.iter_mut().enumerate() {
            if let Some(bp) = opt_bp {
                if !filter_by_file 
                    && bp.line == line_number {
                        if let Some(removed_bp) = opt_bp.take() {
                            cleared_breakpoints.push(removed_bp);
                            bp_idx.push(idx + 1);
                        }
                } else {
                    if let Some(bp_file) = bp.file.to_str() {
                        // Safe unwrap since this is the path where the file is Some
                        if bp.line == line_number && bp_file.ends_with(file.unwrap())
                            && let Some(removed_bp) = opt_bp.take() {
                                cleared_breakpoints.push(removed_bp);
                                bp_idx.push(idx + 1);
                            }
                    } else {
                        // TODO: Remove println from non-cli file
                        eprintln!("[Warning] Failed to convert file path at index {}", idx)
                    }
                }
            }
        }

        for data in cleared_breakpoints.iter() {
            for bp in data.target.iter() {
                self.clear_specific_breakpoint(bp.address)?
            }
        }

        Ok(bp_idx)
    }
}

impl BreakpointData {
    pub fn from_target(target: Vec<OperationTarget>, line: u32, file: &Path) -> Self {
        Self {
            target,
            line,
            file: Box::from(file),
            enabled: true,
        }
    }
}

impl std::fmt::Display for BreakpointData {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let enabled = if self.enabled { "y" } else { "n" };

        if self.target.len() == 1 {
            let target = &self.target[0];
            let file_path = trim_file_path(*target.file.clone());

            write!(
                f,
                "breakpoint\tkeep {}\t{:#x} at {}:{}",
                enabled,
                target.address.bright_blue(),
                file_path.green(),
                self.line
            )?;
        } else {
            writeln!(f, "breakpoint\tkeep {}\t<MULTIPLE>", enabled)?;

            for (idx, target) in self.target.iter().enumerate() {
                let user_idx = idx + 1;
                write!(
                    f,
                    "  .{}\t\t     {}\t{:#x} at {}:{}",
                    user_idx.cyan(),
                    enabled,
                    target.address.blue(),
                    trim_file_path(*target.file.clone()).green(),
                    self.line
                )?;

                // Avoid an extra trailing newline at the very last location
                if idx < self.target.len() - 1 {
                    writeln!(f)?;
                }
            }
        }
        Ok(())
    }
}

