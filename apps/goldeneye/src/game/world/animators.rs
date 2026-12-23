use ge_core::mission::{animator, trigger_scripts::Program};

#[derive(Default)]
pub(super) struct Owned {
    pub values: Vec<animator::Runtime>,
    /// The program of each animator, in the same order; `None` when its
    /// states or instructions could not be read.
    pub programs: Vec<Option<Program>>,
}
