//! Sole retained UI selection authority.
#[cfg(test)]
use super::property_descriptors::Handle;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SelectionKey {
    /// Existing actual native object resolver domain. Never derive this from
    /// category, render-vector position, or a modern Handle.
    #[cfg(test)]
    NativeObject(u32),
    #[cfg(test)]
    PropertyDescriptor(Handle),
    ResidentDescriptor(super::resident_descriptors::Handle),
}
#[cfg(test)]
impl SelectionKey {
    /// Source cycling accepts only an issued actual resident-domain handle.
    pub fn require_resident(self) -> Result<(), String> {
        match self {
            Self::ResidentDescriptor(_) => Ok(()),
            _ => Err("participant source requires actual6899a0 resident origin".into()),
        }
    }
    pub fn native_key(self) -> Result<u32, String> {
        match self {
            Self::NativeObject(key) => Ok(key),
            Self::ResidentDescriptor(_) => {
                Err("resident handle has no native pointer/category/player conversion".into())
            }
            Self::PropertyDescriptor(_) => {
                Err("modern property handle has no proven native pointer/key conversion".into())
            }
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Selected {
    pub key: SelectionKey,
    pub kind: i16,
    pub category: u32,
    pub hit: Option<crate::selection::Hit>, // display projection, not identity
}
/// Actual6175f8 related object domain; NOT a pavement handle or selected
/// building590f60 alias. No related-object dereference is implemented here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RelatedKey(u32);
#[cfg(test)]
impl RelatedKey {
    pub fn from_native_cell(raw: u32) -> Option<Self> {
        (raw != 0).then_some(Self(raw))
    }
    pub fn native_key(self) -> u32 {
        self.0
    }
}
#[derive(Clone, Debug)]
pub struct SelectionState {
    pub current: Option<Selected>,      //822d50
    pub published: Option<Selected>,    //590f58
    pub transient: Option<Selected>,    //823168
    pub related: Option<RelatedKey>,    //6175f8
    pub selected_building: Option<u32>, //590f60
    #[allow(dead_code)] // Retained process sequence index read in tests.
    pub sequence_index: Option<i32>,
    pub list_business: i32,
    pub list_commodity: i32,
}
impl SelectionState {
    /// Explicit process-cell/live-producer install only. Never Default.
    #[allow(clippy::too_many_arguments)]
    pub fn installed(
        current: Option<Selected>,
        published: Option<Selected>,
        transient: Option<Selected>,
        related: Option<RelatedKey>,
        selected_building: Option<u32>,
        sequence_index: Option<i32>,
        list_business: i32,
        list_commodity: i32,
    ) -> Self {
        Self {
            current,
            published,
            transient,
            related,
            selected_building,
            sequence_index,
            list_business,
            list_commodity,
        }
    }
    ///40f890 preserved: it does not implicitly overwrite823168/6175f8.
    pub fn strategic_hide(&mut self, retained: Option<Selected>) {
        self.selected_building = None;
        self.current = retained;
        self.list_business = -1;
        self.list_commodity = -1;
    }
    pub fn publish_current(&mut self) {
        self.published = self.current;
    }
}
