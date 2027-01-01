use owo_colors::OwoColorize;

use crate::common::UniqueFileId;
use crate::dwarf::debug_info::get_type;
use crate::dwarf::debug_info::{AddressRange, DebugVariable};
use crate::session::error;
use crate::session::{DebugSession, ParamType};
use crate::sys::{os, SystemError};

use crate::eval::parser::PtrType;

pub const NOT_IN_MEMORY: usize = usize::MAX;

// Possible prefixes for a pointer
const PREFIXES: [&str; 2] = ["*const ", "*mut "];

#[derive(Debug)]
pub enum Primitive {
    Char,
    Boolean,
    U8,
    U16,
    U32,
    U64,
    Usize,
    I8,
    I16,
    I32,
    I64,
    Isize,
    F32,
    F64,
}

impl Primitive {
    pub fn from_str(type_str: &str) -> Option<Self> {
        match type_str {
            "char" => Some(Self::Char),
            "bool" => Some(Self::Boolean),

            "u8" => Some(Self::U8),
            "u16" => Some(Self::U16),
            "u32" => Some(Self::U32),
            "u64" => Some(Self::U64),
            "usize" => Some(Self::Usize),

            "i8" => Some(Self::I8),
            "i16" => Some(Self::I16),
            "i32" => Some(Self::I32),
            "i64" => Some(Self::I64),
            "isize" => Some(Self::Isize),

            "f32" => Some(Self::F32),
            "f64" => Some(Self::F64),

            _ => None,
        }
    }
}

pub type TypeTracker = PtrType;

#[derive(Debug)]
pub enum VariableType {
    Primitive(Primitive),
    PtrType(TypeTracker),
}

impl TypeTracker {
    pub fn from_str(name: &str) -> Self {
        let mut depth = 0;

        name.chars().for_each(|c| {
            if c == '*' {
                depth += 1;
            }
        });

        Self {
            name: name.to_string(),
            depth,
        }
    }

    pub fn deref(&mut self) {
        // Remove prefix from the display layer
        for prefix in PREFIXES {
            if self.name.starts_with(prefix) {
                self.name.drain(..prefix.len());
            }
        }

        self.depth -= 1;
    }

    pub fn reference(&mut self) {
        self.name.insert_str(0, "*mut ");
        self.depth += 1;
    }

    pub fn is_ptr(&self) -> bool {
        self.depth != 0
    }
}

/// Info needed to parse a variable into runtime value
#[derive(Default, Debug)]
pub struct VariableInfo {
    pub var_type: TypeTracker,
    pub address: u64,
    pub type_offset: usize,
}

impl DebugSession {
    // Turning into debug value implicitly dereferences pointer
    fn deref_ptr(&self, address: usize, offset: usize) -> Result<Option<DebugValue>, SystemError> {
        let ty = get_type!(&self.metadata.type_index, &offset);
        ty.dwarf_type.to_debug_value(
            &self.metadata.type_index,
            address as u64,
            self.pid,
            &self.process_map,
        )
    }

    pub fn get_debug_func(&self, name: &str) -> Option<DebugValue> {
        if let Some(func) = self.metadata.get_func_with_name(name) {
            return Some(func.to_debug_value());
        }

        None
    }

    /// Attempt to parse the variable to its value
    /// If any issue occurs down the road, dont throw an error, simply return None
    pub fn var_to_value(
        &self,
        var: &DebugVariable,
        frame_base: Option<&Vec<u8>>,
    ) -> Option<DebugValue> {
        let regs = self.get_regs().ok()?;

        let endian = self.metadata.endian;
        let abi = &self.metadata.abi;
        let encoding = self.metadata.encoding?;

        let frame_base = frame_base?;

        let address = var
            .parse_value(
                &regs,
                encoding,
                endian,
                abi,
                frame_base,
                &self.metadata.type_index,
                self.pid,
                &self.process_map,
            )
            .ok()??;

        // TODO: Remove upper portion for new api

        if let Some(ty) = self
            .metadata
            .type_index
            .get_with_offset(&var.target_type_offset)
        {
            let result = ty
                .dwarf_type
                .to_debug_value(
                    &self.metadata.type_index,
                    address,
                    self.pid,
                    &self.process_map,
                )
                .ok()?;

            return result;
        }

        None
    }

    pub fn get_variable_info(
        &self,
        name: &str,
        included_type: ParamType,
    ) -> Result<VariableInfo, error::VariableParseError> {
        let node = self.find_specified_param(included_type)?;
        let regs = self.get_regs()?;

        let endian = self.metadata.endian;
        let abi = &self.metadata.abi;
        let Some(encoding) = self.metadata.encoding else {
            return Err(error::VariableParseError::Encoding);
        };

        if let Some(param) = node.get_param_with_name(name) {
            let Some(frame_base) = node.frame_base else {
                return Err(error::VariableParseError::FrameBase);
            };

            // Get the variable's address
            if let Some(address) = param.parse_value(
                &regs,
                encoding,
                endian,
                abi,
                frame_base,
                &self.metadata.type_index,
                self.pid,
                &self.process_map,
            )? {
                if let Some(ty) = self
                    .metadata
                    .type_index
                    .get_with_offset(&param.target_type_offset)
                {
                    let var_type = TypeTracker::from_str(&ty.dwarf_type.get_name());

                    return Ok(VariableInfo {
                        var_type,
                        address,
                        type_offset: param.target_type_offset,
                    });
                }
                unreachable!()
            } else {
                return Err(error::VariableParseError::Address);
            };
        }

        Err(error::VariableParseError::VariableNotInScope(
            name.to_string(),
        ))
    }

    /// Get the value of a variable with the given name
    /// Requires current scope to evaluate the value
    pub fn get_variable_with_info(
        &self,
        var_info: &VariableInfo,
    ) -> Result<Option<DebugValue>, error::VariableParseError> {
        // Resolve the variable's live value with address and current pid
        if let Some(ty) = self
            .metadata
            .type_index
            .get_with_offset(&var_info.type_offset)
        {
            let result = ty.dwarf_type.to_debug_value(
                &self.metadata.type_index,
                var_info.address,
                self.pid,
                &self.process_map,
            )?;

            return Ok(result);
        }

        unreachable!()
    }

    pub fn get_variable_with_name_and_type(
        &self,
        name: &str,
        type_: &str,
        included_type: ParamType,
    ) -> Result<Option<DebugValue>, error::VariableParseError> {
        let var_info = self.get_variable_info(name, included_type)?;

        if let Some(ty) = self.metadata.type_index.get_with_name(type_) {
            let result = ty.dwarf_type.to_debug_value(
                &self.metadata.type_index,
                var_info.address,
                self.pid,
                &self.process_map,
            )?;

            return Ok(result);
        }

        unreachable!()
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct DebugStructField {
    pub name: String,
    pub type_offset: usize,
    pub location: u64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum WrapperKind {
    Box,
    Rc,
    Arc,
}

impl Into<String> for WrapperKind {
    fn into(self) -> String {
        match self {
            Self::Box => "Box".to_string(),
            Self::Rc => "Rc".to_string(),
            Self::Arc => "Arc".to_string(),
        }
    }
}

/// Covers all possible return values for the data found
/// Add enums
#[derive(Debug, Clone, PartialEq)]
pub enum DebugValue {
    None,
    Signed(i64),
    Unsigned(u64),
    Float(f64),
    Char(char),
    StringSlice(String),
    String(String),
    FilePath(String),
    FilePathBuf(String),
    Boolean(bool),
    Pointer {
        name: String,
        ptr: usize,
        type_offset: usize,
    },
    Array {
        address: u64,
        size: u64,
        type_offset: usize,
        count: u64,
    },
    Vec {
        address: u64,
        size: u64,
        type_offset: usize,
        count: u64,
    },
    VecDeque {
        heap_ptr: u64,
        size: u64,
        type_offset: usize,
        count: u64,
        base_pointer: u64,
        max_address: u64,
    },
    Tuple {
        base_address: u64,
        fields: Vec<DebugStructField>,
    },
    PointerWrapper {
        kind: WrapperKind,
        value: Box<DebugValue>,

        ptr: usize,
        type_offset: usize,
    },
    HashMap {
        entries: Vec<(DebugValue, DebugValue)>,
    },
    HashSet {
        elements: Vec<DebugValue>,
    },
    Enum {
        name: String,
        inner_name: String,
    },
    RawVecInner {
        heap_pointer_value: usize,
        cap: u64,
    },
    RawParts {
        heap_pointer_value: usize,
        len: u64,
        cap: u64,
    },
    RawTableInner {
        bucket_mask: u64,
        ctrl: usize,
        growth_left: u64,
        items: u64,
    },
    Variant {
        name: String,
        field: Option<Box<DebugValue>>,
    },
    Struct {
        name: String,
        base_address: u64,
        fields: Vec<DebugStructField>,
    },
    Function {
        name: String,
        decl_file_id: UniqueFileId,
        decl_line: u32,
        lowest_range: AddressRange,
        params: Vec<DebugVariable>,
    },
    FnPointer {
        func_name: String,
        ptr: u64,
    },
    InvalidAddress,
    Err(String),
}

// NOTE: Operations for float are not supported at the moment

impl DebugValue {
    pub fn pos(&self) -> DebugValue {
        match self {
            Self::Unsigned(x) => Self::Unsigned(*x),
            Self::Signed(x) => Self::Signed(*x),
            Self::Float(x) => Self::Float(*x),
            _ => todo!("Cannot perform"),
        }
    }

    pub fn neg(&self) -> DebugValue {
        match self {
            Self::Unsigned(x) => Self::Signed(-(*x as i64) as i64),
            Self::Signed(x) => Self::Unsigned(-*x as u64),
            Self::Float(x) => Self::Float(-*x),
            _ => todo!("Cannot perform"),
        }
    }

    pub fn add(&self, val: DebugValue) -> DebugValue {
        match (self, val) {
            // Same types
            (Self::Unsigned(a), Self::Unsigned(b)) => Self::Unsigned(a.wrapping_add(b)),
            (Self::Signed(a), Self::Signed(b)) => Self::Signed(a.wrapping_add(b)),

            // Unsigned and Signed
            (Self::Unsigned(a), Self::Signed(b)) => Self::Signed((*a as i64).wrapping_add(b)),
            (Self::Signed(a), Self::Unsigned(b)) => Self::Signed(a.wrapping_add(b as i64)),

            // Floats
            (Self::Float(a), Self::Float(b)) => Self::Float(a + b),
            _ => todo!("Cannot perform"),
        }
    }
    pub fn sub(&self, val: DebugValue) -> DebugValue {
        match (self, val) {
            // Same types
            (Self::Unsigned(a), Self::Unsigned(b)) => Self::Unsigned(a.wrapping_sub(b)),
            (Self::Signed(a), Self::Signed(b)) => Self::Signed(a.wrapping_sub(b)),

            // Unsigned and Signed
            (Self::Unsigned(a), Self::Signed(b)) => Self::Signed((*a as i64).wrapping_sub(b)),
            (Self::Signed(a), Self::Signed(b)) => Self::Signed(a.wrapping_sub(b as i64)),

            // Floats
            (Self::Float(a), Self::Float(b)) => Self::Float(a - b),

            _ => todo!("Cannot perform"),
        }
    }
    pub fn mul(&self, val: DebugValue) -> DebugValue {
        match (self, val) {
            // Same types
            (Self::Unsigned(a), Self::Unsigned(b)) => Self::Unsigned(a.wrapping_mul(b)),
            (Self::Signed(a), Self::Signed(b)) => Self::Signed(a.wrapping_mul(b)),

            // Unsigned and Signed
            (Self::Unsigned(a), Self::Signed(b)) => Self::Signed((*a as i64).wrapping_mul(b)),
            (Self::Signed(a), Self::Signed(b)) => Self::Signed(a.wrapping_mul(b as i64)),

            // Floats
            (Self::Float(a), Self::Float(b)) => Self::Float(a * b),

            _ => todo!("Cannot perform"),
        }
    }
    pub fn div(&self, val: DebugValue) -> DebugValue {
        match (self, val) {
            // Same types
            (Self::Unsigned(a), Self::Unsigned(b)) => Self::Unsigned(a.wrapping_div(b)),
            (Self::Signed(a), Self::Signed(b)) => Self::Signed(a.wrapping_div(b)),

            // Unsigned and Signed
            (Self::Unsigned(a), Self::Signed(b)) => Self::Signed((*a as i64).wrapping_div(b)),
            (Self::Signed(a), Self::Signed(b)) => Self::Signed(a.wrapping_div(b as i64)),

            // Floats
            (Self::Float(a), Self::Float(b)) => Self::Float(a / b),

            _ => todo!("Cannot perform"),
        }
    }
    pub fn access_field(
        &self,
        field: DebugValue,
        session: &DebugSession,
        ctx: &mut VariableInfo,
    ) -> DebugValue {
        match (self, &field) {
            (
                Self::Struct {
                    base_address,
                    fields,
                    ..
                },
                Self::StringSlice(field_name),
            ) => {
                let field = fields.iter().find(|f| f.name == *field_name).unwrap();

                let Some(field_type) = session
                    .metadata
                    .type_index
                    .get_with_offset(&field.type_offset)
                else {
                    todo!()
                };

                let field_addr = *base_address + field.location;

                let val = field_type
                    .dwarf_type
                    .to_debug_value(
                        &session.metadata.type_index,
                        field_addr,
                        session.pid,
                        &session.process_map,
                    )
                    .unwrap()
                    .unwrap();

                // Update context to reflect changes
                ctx.type_offset = field.type_offset;
                ctx.address = field_addr;
                ctx.var_type = TypeTracker::from_str(&field_type.dwarf_type.get_name());

                return val;
            }
            (
                Self::Tuple {
                    base_address,
                    fields,
                },
                Self::Unsigned(num),
            ) => {
                let field = &fields[*num as usize];
                let Some(field_type) = session
                    .metadata
                    .type_index
                    .get_with_offset(&field.type_offset)
                else {
                    todo!()
                };

                let field_addr = *base_address + field.location;

                let val = field_type
                    .dwarf_type
                    .to_debug_value(
                        &session.metadata.type_index,
                        field_addr,
                        session.pid,
                        &session.process_map,
                    )
                    .unwrap()
                    .unwrap();

                // Update context to reflect changes
                ctx.type_offset = field.type_offset;
                ctx.address = field_addr;
                ctx.var_type = TypeTracker::from_str(&field_type.dwarf_type.get_name());

                return val;
            }
            _ => todo!("Fields{:?}\nField: {:?}", self, field.clone()),
        }
    }
    pub fn index(
        &self,
        index: DebugValue,
        session: &DebugSession,
        ctx: &mut VariableInfo,
    ) -> DebugValue {
        let raw_index = match index {
            Self::Unsigned(idx) => idx,
            _ => unreachable!(),
        };

        match self {
            Self::Array {
                count,
                type_offset,
                size,
                address,
            } => {
                if raw_index >= *count {
                    todo!("Index out of bounds")
                }

                let Some(val_type) = session.metadata.type_index.get_with_offset(type_offset)
                else {
                    todo!()
                };

                // Get specified index
                let val = val_type
                    .dwarf_type
                    .to_debug_value(
                        &session.metadata.type_index,
                        *address + *size * raw_index,
                        session.pid,
                        &session.process_map,
                    )
                    .unwrap()
                    .unwrap();

                // Update context to reflect changes
                ctx.type_offset = *type_offset;
                ctx.address = *address;
                ctx.var_type = TypeTracker::from_str(&val_type.dwarf_type.get_name());

                return val;
            }
            Self::Vec {
                count,
                type_offset,
                size,
                address,
            } => {
                if raw_index >= *count {
                    todo!("Index out of bounds")
                }

                let Some(val_type) = session.metadata.type_index.get_with_offset(type_offset)
                else {
                    todo!()
                };

                // Get specified index
                let val = val_type
                    .dwarf_type
                    .to_debug_value(
                        &session.metadata.type_index,
                        *address + *size * raw_index,
                        session.pid,
                        &session.process_map,
                    )
                    .unwrap()
                    .unwrap();

                // Update context to reflect changes
                ctx.type_offset = *type_offset;
                ctx.address = *address;
                ctx.var_type = TypeTracker::from_str(&val_type.dwarf_type.get_name());

                return val;
            }
            Self::VecDeque {
                count,
                type_offset,
                base_pointer,
                max_address,
                size,
                heap_ptr,
            } => {
                if raw_index >= *count {
                    todo!("Index out of bounds");
                }

                let Some(val_type) = session.metadata.type_index.get_with_offset(type_offset)
                else {
                    todo!()
                };

                let current_ptr = base_pointer + raw_index * size;
                let address = if current_ptr < *max_address {
                    current_ptr
                } else {
                    let offset = current_ptr - max_address;
                    heap_ptr + offset
                };

                let val = val_type
                    .dwarf_type
                    .to_debug_value(
                        &session.metadata.type_index,
                        address,
                        session.pid,
                        &session.process_map,
                    )
                    .unwrap()
                    .unwrap();

                // Update context to reflect changes
                ctx.type_offset = *type_offset;
                ctx.address = address;
                ctx.var_type = TypeTracker::from_str(&val_type.dwarf_type.get_name());

                return val;
            }
            _ => unreachable!(),
        }
    }
    pub fn deref(&self, session: &DebugSession, ctx: &mut VariableInfo) -> DebugValue {
        match self {
            Self::Pointer {
                ptr,
                type_offset,
                name,
            } => {
                if !ctx.var_type.is_ptr() {
                    return DebugValue::Err("Cannot deref value".to_string());
                }

                // Remove a pointer layer in the name
                // eg. *mut *const i32 -> *const i32
                ctx.var_type.deref();

                if *type_offset == NOT_IN_MEMORY {
                    // Virtual deref led to another pointer
                    if ctx.var_type.is_ptr() {
                        let data = crate::sys::os::syscalls::peek_data(session.pid, *ptr as u64)
                            .unwrap() as usize;

                        return Self::Pointer {
                            ptr: data,
                            type_offset: NOT_IN_MEMORY,
                            name: ctx.var_type.name.to_string(),
                        };
                    }

                    // Type has no pointer layer / base type
                    let type_ = &ctx.var_type.name;
                    let type_offset = session.metadata.type_index.get_offset_with_name(type_);

                    match type_.as_str() {
                        // Manually handle f32 and f64 since they are often missing
                        "f32" | "f64" => {
                            let raw_data =
                                crate::sys::os::syscalls::peek_data(session.pid, *ptr as u64)
                                    .unwrap();

                            let value = if type_ == "f32" {
                                let bits_32 = (raw_data & 0xFFFF_FFFF) as u32;
                                f32::from_bits(bits_32) as f64
                            } else {
                                let bits_64 = raw_data as u64;
                                f64::from_bits(bits_64)
                            };

                            return Self::Float(value);
                        }
                        "char" => {
                            let raw_data =
                                crate::sys::os::syscalls::peek_data(session.pid, *ptr as u64)
                                    .unwrap();
                            let raw_char = raw_data as u32;
                            if let Some(char) = char::from_u32(raw_char) {
                                return Self::Char(char);
                            };

                            todo!()
                        }
                        "bool" => {
                            let raw_data =
                                crate::sys::os::syscalls::peek_data(session.pid, *ptr as u64)
                                    .unwrap();
                            let masked = raw_data & 0xFF;
                            return Self::Boolean(masked != 0);
                        }
                        _ => {
                            // Virtual deref lead to an actual value
                            let val = session.deref_ptr(*ptr, *type_offset.unwrap());
                            return val.unwrap().unwrap();
                        }
                    }
                }

                // Deref normally
                let val = session.deref_ptr(*ptr, *type_offset);
                return val.unwrap().unwrap();
            }
            Self::PointerWrapper {
                ptr, type_offset, ..
            } => {
                let val = session.deref_ptr(*ptr, *type_offset);
                return val.unwrap().unwrap();
            }
            Self::Function {
                name, lowest_range, ..
            } => Self::FnPointer {
                func_name: name.to_string(),
                ptr: lowest_range.low_pc,
            },
            _ => todo!(),
        }
    }
    pub fn reference(&self, session: &DebugSession, ctx: &mut VariableInfo) -> DebugValue {
        match self {
            Self::FnPointer { func_name, .. } => {
                return session.get_debug_func(func_name).unwrap();
            }
            Self::Function { .. } => return self.clone(),
            Self::Pointer {
                ptr,
                type_offset,
                name,
            } => {
                // Connot reference further
                if *ptr == ctx.address as usize && *type_offset == ctx.type_offset {
                    return Self::Err("Cannot dereference value not in memory".to_string());
                }

                ctx.var_type.reference();

                Self::Pointer {
                    ptr: ctx.address as usize,
                    type_offset: ctx.type_offset,
                    name: ctx.var_type.name.to_string(),
                }
            }
            _ => {
                ctx.var_type.reference();
                Self::Pointer {
                    ptr: ctx.address as usize,
                    type_offset: ctx.type_offset,
                    name: ctx.var_type.name.to_string(),
                }
            }
        }
    }

    pub fn as_u64(&self) -> Option<u64> {
        match self {
            Self::Signed(x) => Some(*x as u64),
            Self::Unsigned(x) => Some(*x),
            Self::Char(x) => Some(*x as u64),
            Self::Boolean(x) => Some(*x as u64),
            _ => None,
        }
    }

    fn as_f64(&self) -> Option<f64> {
        match self {
            Self::Float(x) => Some(*x as f64),
            _ => None,
        }
    }

    pub fn cast(
        &self,
        session: &DebugSession,
        type_: VariableType,
        ctx: &mut VariableInfo,
    ) -> DebugValue {
        // Casting from signed / unsigned
        if let Some(val) = self.as_u64() {
            match type_ {
                VariableType::Primitive(prim) => match prim {
                    Primitive::Boolean => {
                        return DebugValue::Boolean(val != 0);
                    }
                    Primitive::Char => {
                        if val <= u8::MAX as u64 {
                            return DebugValue::Char(val as u8 as char);
                        }

                        return DebugValue::Err("Value cannot be casted as a char".to_string());
                    }

                    Primitive::U8 => return DebugValue::Unsigned(val as u8 as u64),
                    Primitive::U16 => return DebugValue::Unsigned(val as u16 as u64),
                    Primitive::U32 => return DebugValue::Unsigned(val as u32 as u64),
                    Primitive::U64 => return DebugValue::Unsigned(val),
                    Primitive::Usize => return DebugValue::Unsigned(val),

                    Primitive::I8 => return DebugValue::Signed(val as i8 as i64),
                    Primitive::I16 => return DebugValue::Signed(val as i16 as i64),
                    Primitive::I32 => return DebugValue::Signed(val as i32 as i64),
                    Primitive::I64 => return DebugValue::Signed(val as i64),
                    Primitive::Isize => return DebugValue::Signed(val as i64),

                    Primitive::F32 => return DebugValue::Float(val as f32 as f64),
                    Primitive::F64 => return DebugValue::Float(val as f64),
                },

                // Unsigned / Signed to pointer
                _ => todo!(),
            };
        }

        // Casting from float

        if let Some(val) = self.as_f64() {
            match type_ {
                VariableType::Primitive(prim) => match prim {
                    Primitive::Boolean => return DebugValue::Boolean(val != 0.0),
                    Primitive::F32 => return DebugValue::Float(val as f32 as f64),
                    Primitive::F64 => return DebugValue::Float(val as f64),
                    _ => todo!(),
                },
                // Float to pointer
                _ => todo!(),
            }
        }

        match self {
            Self::Pointer {
                ptr,
                type_offset,
                name,
            } => match type_ {
                VariableType::PtrType(ptr_type) => {
                    ctx.var_type = ptr_type.clone();
                    return DebugValue::Pointer {
                        ptr: *ptr,
                        type_offset: NOT_IN_MEMORY,
                        name: ctx.var_type.name.clone(),
                    };
                }
                _ => todo!(),
            },
            _ => unreachable!(),
        }

        todo!()
    }

    pub fn to_buffer(&self, pid: os::ProcessId) -> Option<Vec<u8>> {
        match self {
            Self::Vec { count, address, .. } => {
                let mut buffer = Vec::with_capacity(*count as usize);

                for i in 0..*count {
                    let val = os::syscalls::peek_data(pid, *address).ok()? as u8;
                    buffer.push(val);
                }

                Some(buffer)
            }
            _ => None,
        }
    }
}

use crate::fmt::PrettyPrint;

impl PrettyPrint for DebugValue {
    fn pretty_print(
        &self,
        f: &mut dyn std::io::Write,
        session: &DebugSession,
    ) -> std::io::Result<()> {
        match self {
            DebugValue::Signed(int) => write!(f, "{}", int.blue()),
            DebugValue::Unsigned(u) => write!(f, "{}", u.blue()),
            DebugValue::Float(fl) => write!(f, "{}", fl.blue()),
            DebugValue::Char(c) => write!(f, "\'{}\'", c.cyan()),
            DebugValue::String(s) => write!(f, "\"{}\"", s.green()),
            DebugValue::StringSlice(slice) => write!(f, "\"{}\"", slice.green()),
            DebugValue::FilePath(path) => {
                write!(f, "{}(\"{}\")", "Path".bright_yellow(), path.green(),)
            }
            DebugValue::FilePathBuf(path_buf) => {
                write!(f, "{}(\"{}\")", "PathBuf".bright_yellow(), path_buf.green(),)
            }
            DebugValue::Boolean(bool) => write!(f, "{}", bool.yellow()),
            DebugValue::Pointer { name, ptr, .. } => {
                write!(f, "{} {:#x}", name, ptr.bright_blue())
            }
            DebugValue::None => write!(f, "{}", "None".blue()),
            DebugValue::Array {
                count,
                type_offset,
                size,
                address,
            } => {
                // Empty array
                if *count == 0 {
                    write!(f, "[]")?;
                    return Ok(());
                }

                // Non empty array
                write!(f, "[")?;

                let Some(val_type) = session.metadata.type_index.get_with_offset(type_offset)
                else {
                    todo!()
                };

                for i in 0..*count {
                    let val = val_type
                        .dwarf_type
                        .to_debug_value(
                            &session.metadata.type_index,
                            *address + size * i,
                            session.pid,
                            &session.process_map,
                        )
                        .unwrap()
                        .unwrap();

                    val.pretty_print(f, session);
                    if i != count - 1 {
                        write!(f, ",")?;
                    }
                }
                write!(f, "]")?;
                Ok(())
            }
            DebugValue::Vec {
                count,
                type_offset,
                size,
                address,
            } => {
                // Empty vec
                if *count == 0 {
                    write!(f, "[]")?;
                    return Ok(());
                }

                // Non empty vec
                write!(f, "[")?;

                let Some(val_type) = session.metadata.type_index.get_with_offset(type_offset)
                else {
                    todo!()
                };

                for i in 0..*count {
                    let val = val_type
                        .dwarf_type
                        .to_debug_value(
                            &session.metadata.type_index,
                            *address + size * i,
                            session.pid,
                            &session.process_map,
                        )
                        .unwrap()
                        .unwrap();

                    val.pretty_print(f, session);
                    if i != count - 1 {
                        write!(f, ",")?;
                    }
                }
                write!(f, "]")?;
                Ok(())
            }
            DebugValue::VecDeque {
                size,
                type_offset,
                count,
                base_pointer,
                max_address,
                heap_ptr,
            } => {
                if *count == 0 {
                    write!(f, "[]")?;
                    return Ok(());
                }

                let Some(val_type) = session.metadata.type_index.get_with_offset(type_offset)
                else {
                    todo!()
                };

                write!(f, "[")?;

                for i in 0..*count {
                    let current_ptr = base_pointer + i * size;
                    let address = if current_ptr < *max_address {
                        current_ptr
                    } else {
                        let offset = current_ptr - max_address;
                        heap_ptr + offset
                    };

                    let val = val_type
                        .dwarf_type
                        .to_debug_value(
                            &session.metadata.type_index,
                            address,
                            session.pid,
                            &session.process_map,
                        )
                        .unwrap()
                        .unwrap();

                    val.pretty_print(f, session);

                    if i != count - 1 {
                        write!(f, ",")?;
                    }
                }

                write!(f, "]")?;
                Ok(())
            }
            DebugValue::HashMap { entries } => {
                write!(f, "{} {{", "HashMap".bright_yellow())?;

                for (key, value) in entries {
                    writeln!(f, "")?;
                    key.pretty_print(f, session)?;
                    value.pretty_print(f, session)?;
                }

                write!(f, "\n}}")?;

                Ok(())
            }
            DebugValue::HashSet { elements } => {
                write!(f, "{} (", "HashSet".bright_yellow())?;

                let len = elements.len();

                for i in 0..len {
                    elements[i].pretty_print(f, session)?;

                    if i != len - 1 {
                        write!(f, ",")?;
                    }
                }

                write!(f, ")")?;

                Ok(())
            }
            DebugValue::PointerWrapper { kind, value, .. } => {
                let name: String = (*kind).into();
                write!(
                    f,
                    "{}({})",
                    name.cyan(),
                    value.to_pretty_string(session)?.magenta()
                )
            }
            DebugValue::Tuple {
                base_address,
                fields: tup,
            } => {
                if tup.is_empty() {
                    return Ok(());
                }
                write!(f, "(")?;

                for (i, field) in tup.iter().enumerate() {
                    let Some(field_type) = session
                        .metadata
                        .type_index
                        .get_with_offset(&field.type_offset)
                    else {
                        todo!()
                    };

                    let val = field_type
                        .dwarf_type
                        .to_debug_value(
                            &session.metadata.type_index,
                            *base_address + field.location,
                            session.pid,
                            &session.process_map,
                        )
                        .unwrap()
                        .unwrap();

                    val.pretty_print(f, session)?;

                    if i != tup.len() - 1 {
                        write!(f, ",")?;
                    }
                }

                write!(f, "{}", ")".white())?;
                Ok(())
            }
            DebugValue::Enum { name, inner_name } => {
                write!(f, "{}::{}", name.cyan(), inner_name)
            }
            DebugValue::RawVecInner {
                heap_pointer_value,
                cap,
            } => write!(
                f,
                "RawVecInner {{\nptr: {:#x}\ncapacity: {}}}",
                heap_pointer_value.bright_blue(),
                cap.blue()
            ),
            DebugValue::RawParts {
                heap_pointer_value,
                len,
                cap,
            } => write!(
                f,
                "RawParts {{\nptr: {:#x}\nlen: {}\ncap: {}}}",
                heap_pointer_value.bright_blue(),
                len,
                cap
            ),
            DebugValue::RawTableInner {
                bucket_mask,
                ctrl,
                growth_left,
                items,
            } => {
                write!(
                    f,
                    "RawTableInner {{\n bucket_mask: {}\nctrl: {:#x}\ngrowth_left: {}\nitems: {}}}",
                    bucket_mask.blue(),
                    ctrl.bright_blue(),
                    growth_left.blue(),
                    items.blue()
                )
            }
            DebugValue::Variant { name, field } => {
                if let Some(field) = field {
                    // Avoid double parentheses from tuple and variant
                    if matches!(**field, DebugValue::Tuple { .. }) {
                        write!(f, "{}{}", name.cyan(), field.to_pretty_string(session)?)?;
                    } else {
                        write!(
                            f,
                            "{}({})",
                            name.bright_yellow(),
                            field.to_pretty_string(session)?
                        )?;
                    }
                    return Ok(());
                }
                write!(f, "{}", name)
            }
            DebugValue::Struct {
                name,
                base_address,
                fields,
            } => {
                // Empty Struct
                if fields.is_empty() {
                    write!(f, "{name}")?;
                    return Ok(());
                }

                // Non empty Struct
                write!(f, "{} ", name.bright_blue())?;
                write!(f, "{{")?;

                for field in fields {
                    writeln!(f, "")?;
                    write!(f, "    {}", field.name.bright_red())?;

                    let Some(field_type) = session
                        .metadata
                        .type_index
                        .get_with_offset(&field.type_offset)
                    else {
                        todo!()
                    };

                    let val = field_type
                        .dwarf_type
                        .to_debug_value(
                            &session.metadata.type_index,
                            *base_address + field.location,
                            session.pid,
                            &session.process_map,
                        )
                        .unwrap()
                        .unwrap();

                    val.pretty_print(f, session)?;
                }
                write!(f, "\n}}")?;
                Ok(())
            }
            DebugValue::Function { name, params, .. } => {
                write!(f, "{}", name)?;
                // add params within here
                write!(f, "(")?;

                for (i, param) in params.iter().enumerate() {
                    write!(f, "{}", param.name)?;
                    if i != params.len() - 1 {
                        write!(f, ",")?;
                    }
                }

                write!(f, ")")?;
                Ok(())
            }
            // TODO: Upgrade function pointer display by possibly adding more metadata
            DebugValue::FnPointer { func_name, ptr } => {
                write!(f, "&{} *mut {}", ptr, func_name)
            }
            DebugValue::InvalidAddress => write!(
                f,
                "{}",
                "Variable not initialized. (Located at invalid address)".red()
            ),
            DebugValue::Err(err) => write!(f, "{}", err.red()),
            _ => todo!(),
        }
    }
}
