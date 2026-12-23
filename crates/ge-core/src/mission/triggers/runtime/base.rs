//! Base trigger message handler shared by every kind.

use super::{AttachedOp, AttachedOutcome, Cx, Halt, Message, code, flags};
use crate::mission::triggers::TriggerId;

impl Cx<'_> {
    /// Runs the common message rules in source order. The original returns raw
    /// zero; kinds that test that value therefore never take their follow-up.
    pub fn base_message(&mut self, id: TriggerId, message: Message) -> Result<(), Halt> {
        let node = self.graph.node(id);
        if node.script.is_some() && node.property_mask & flags::property::ANIMATOR != 0 {
            self.run_script(id, |vm, host| vm.message(message.raw(), host).map(drop))?;
        } else if let Some(animator) = node.animator
            && node.property_mask & flags::property::ANIMATOR != 0
        {
            self.applied(
                id,
                |host| host.animator_message(animator, 7, message),
                "animator message",
            )?;
            self.applied(
                id,
                |host| host.animator_signal(animator, 0x104),
                "animator signal",
            )?;
        }
        if self.graph.node(id).attached.is_some()
            && self.attached_op(id, AttachedOp::Message(message))? == AttachedOutcome::KeyMatched
        {
            let state = self.state(id);
            self.set_state(id, state | flags::state::ATTACHED_KEY_MATCH);
        }
        let value = message.code();
        let node = self.graph.node_mut(id);
        match value {
            code::ACTIVATE => {
                if node.header & flags::header::SEND_ON_ACTIVATE != 0
                    && node.state & flags::state::ACTIVE == 0
                {
                    node.state |= flags::state::SEND_PENDING;
                }
            }
            code::SELECT_FIRST..=code::SELECT_LAST => {
                node.variant_byte = (value - code::SELECT_FIRST) as u8;
            }
            code::FLAG_10 => node.state |= flags::state::MESSAGE_10,
            code::FLAG_11 => node.state |= flags::state::MESSAGE_11,
            code::DISABLE => node.header |= flags::header::DISABLED,
            code::ENABLE => node.header &= !flags::header::DISABLED,
            code::HEADER_400_SET => node.header |= flags::header::MESSAGE_9A,
            code::HEADER_400_CLEAR => node.header &= !flags::header::MESSAGE_9A,
            // 0x76/0x77 change only the attached item, handled above.
            _ => {}
        }
        if value != 0 {
            node.state |= flags::state::MESSAGED;
        }
        Ok(())
    }

    /// The common default message slot: base rules, then code 0 activates.
    pub fn default_message(
        &mut self,
        id: TriggerId,
        message: Message,
    ) -> Result<super::Response, Halt> {
        self.base_message(id, message)?;
        Ok(super::Response::default_for(message))
    }
}
