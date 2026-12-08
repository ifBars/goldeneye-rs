//! Raw bit meanings recovered from the common trigger runtime. Names describe
//! observed effects only; unnamed bits are preserved untouched.

/// Serialized header flags (the per-row header word, mutable at runtime).
pub mod header {
    /// Set by message 0x21 and cleared by 0x22. Generic and CommonBe treat it
    /// as "disabled": no self-activation and deactivation while active.
    pub const DISABLED: u32 = 0x1;
    /// On activation, mark the trigger's own message for sending on its next
    /// visit. Message 0 also sets the pending bit when the trigger is inactive.
    pub const SEND_ON_ACTIVATE: u32 = 0x2;
    /// Generic active update: attached-item hide check.
    pub const ATTACHED_HIDE: u32 = 0x20;
    /// Generic active update: attached-item room/physics wake.
    pub const ATTACHED_WAKE: u32 = 0x40;
    /// Reference slot 7 is the parent (applied at map registration).
    pub const PARENTED: u32 = 0x100;
    /// Inside test skips the room visibility gate.
    pub const SKIP_ROOM_GATE: u32 = 0x200;
    /// Set by message 0x9a, cleared by 0x9b. Consumer not reconstructed.
    pub const MESSAGE_9A: u32 = 0x400;
}

/// Runtime state word (zero at construction).
pub mod state {
    pub const ACTIVE: u32 = 0x1;
    /// Set when an own update returns 0. Dead triggers are never visited or
    /// messaged again (one-shot completion).
    pub const DEAD: u32 = 0x2;
    /// The trigger's own message is sent on its next visit.
    pub const SEND_PENDING: u32 = 0x4;
    pub const MESSAGE_10: u32 = 0x10;
    pub const MESSAGE_11: u32 = 0x20;
    /// Any nonzero message code was handled by the base handler.
    pub const MESSAGED: u32 = 0x40;
    /// The attached item's key matched an incoming message.
    pub const ATTACHED_KEY_MATCH: u32 = 0x4000;
}

/// Serialized property mask bits beyond the numeric/reference presence bits.
pub mod property {
    /// Word 0x78 present (attached-item model token).
    pub const WORD78: u32 = 0x0100_0000;
    /// Word 0x74 present (attached-item variant token).
    pub const WORD74: u32 = 0x0200_0000;
    /// Animator index present.
    pub const ANIMATOR: u32 = 0x0400_0000;
    /// Shape selector present: the inside test also asks the shape gate.
    pub const SHAPE: u32 = 0x0800_0000;
}
