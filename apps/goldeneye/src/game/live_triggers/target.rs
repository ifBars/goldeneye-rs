//! The shooting range's target boards.
//!
//! The original tests the model on the sequence's item, a board that swings on
//! a hinge. Here a board is an upright box that is there only while its
//! sequence waits for a shot. The sizes are the original boards', and both
//! kinds face along the world's x axis.
use ge_core::combat::Board;

/// The sequence of the targets that pop up from behind their stands.
const POP_UP: u32 = 0x0400_0012;
const HALF_WIDTH: f32 = 0.3;
const HALF_THICKNESS: f32 = 0.065;
/// Bottom and top from the trigger's position.
const POP_UP_SPAN: [f32; 2] = [-1.22, 0.25];
const HANGING_SPAN: [f32; 2] = [-0.46, 1.61];

/// The board of a trigger at `position` that plays `definition`.
pub(super) fn board(definition: u32, position: [f32; 3]) -> Board {
    let [bottom, top] = if definition & 0x7fff_ffff == POP_UP {
        POP_UP_SPAN
    } else {
        HANGING_SPAN
    };
    let [x, y, z] = position;
    Board {
        low: [x - HALF_THICKNESS, y + bottom, z - HALF_WIDTH],
        high: [x + HALF_THICKNESS, y + top, z + HALF_WIDTH],
    }
}
