//! Physics contact gather and manager step (static SJBE52 revision-zero
//! evidence; see docs/player-contacts.md). Pure and unwired.
//!
//! - [`pass::run`] is the `XItemPhysics_Path` contact pass (vtable +0x60,
//!   800f12d0): [`request`] preparation, collection through a caller
//!   provider, [`classify`] (802cef90), the item-class filter and
//!   [`resolve`] (802cf760), ending in `PathBody::finish_contact_pass`.
//! - [`shape::PhysicsShape::extent`] is 802cd5d0; [`zone::zone_word`] is
//!   8032ac70.
//! - [`manager::step`] is the physics manager pass order (80364b20).
//!
//! Shape/triangle distance kernels for spheres, capsules and kind two are not
//! reconstructed; [`resolve::PendingKernel`] reports them as errors.
pub mod classify;
pub mod manager;
pub mod pass;
pub mod record;
pub mod request;
pub mod resolve;
pub mod shape;
pub mod zone;
