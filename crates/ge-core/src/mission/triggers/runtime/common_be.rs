//! CommonBe (class 1e000004/subtype 1f0000be) runtime: a message-driven
//! tutorial hint. It never activates itself; ENABLE shows the hint token in
//! numeric slot 0 and DISABLE hides it.

use super::{Cx, Halt, HintOutcome, KindRuntime, Message, Response, code, flags};
use crate::mission::triggers::TriggerId;

#[derive(Debug, Clone, Copy, Default)]
pub struct CommonBeRuntime;

fn hint(outcome: HintOutcome, id: TriggerId) -> Result<bool, Halt> {
    match outcome {
        HintOutcome::Done => Ok(true),
        HintOutcome::NoLocalUser => Ok(false),
        HintOutcome::Unavailable => Err(Halt::unavailable(id, "tutorial hint")),
    }
}

impl KindRuntime for CommonBeRuntime {
    fn active_update(&self, cx: &mut Cx<'_>, id: TriggerId) -> Result<Response, Halt> {
        Ok(if cx.graph.node(id).header & flags::header::DISABLED != 0 {
            Response::Deactivate
        } else {
            Response::Keep
        })
    }

    fn inactive_update(&self, _cx: &mut Cx<'_>, _id: TriggerId) -> Result<Response, Halt> {
        Ok(Response::Keep)
    }

    fn message(&self, cx: &mut Cx<'_>, id: TriggerId, message: Message) -> Result<Response, Halt> {
        cx.base_message(id, message)?;
        let token = cx.graph.node(id).numeric[0];
        match message.code() {
            code::ENABLE => {
                if hint(cx.host.show_tutorial_hint(token), id)? {
                    cx.applied(
                        id,
                        |host| host.after_tutorial_hint(),
                        "tutorial hint follow-up",
                    )?;
                }
            }
            code::DISABLE => {
                hint(cx.host.hide_tutorial_hint(token), id)?;
            }
            _ => {}
        }
        Ok(Response::Keep)
    }

    fn exit(&self, cx: &mut Cx<'_>, id: TriggerId) -> Result<(), Halt> {
        cx.common_exit(id)
    }
}
