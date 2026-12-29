use crate::dwarf::debug_info::TypeCacheNode;
use rustc_hash::FxHashMap;

#[derive(Debug, Default)]
pub struct TypeIndex {
    /// Map for offset to type
    offset_to_type: FxHashMap<usize, TypeCacheNode>,

    /// Map for string to offset
    // NOTE: using a Box<str> instead of a String to avoid using unneeded capacity field
    str_to_offset: FxHashMap<Box<str>, usize>,
}

impl TypeIndex {
    pub fn insert(&mut self, offset: usize, node: TypeCacheNode) {
        let name = node.dwarf_type.get_name();

        self.str_to_offset.insert(name.into_boxed_str(), offset);
        self.offset_to_type.insert(offset, node);
    }

    pub fn get_with_offset(&self, offset: &usize) -> Option<&TypeCacheNode> {
        self.offset_to_type.get(offset)
    }

    pub fn get_offset_with_name(&self, name: &str) -> Option<&usize> {
        self.str_to_offset.get(name)
    }

    pub fn get_with_name(&self, name: &str) -> Option<&TypeCacheNode> {
        let offset = self.get_offset_with_name(name)?;
        self.get_with_offset(offset)
    }
}
