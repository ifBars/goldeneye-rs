use super::*;
use crate::game::world::post_trigger_resources::FileBinding;
use ge_core::mission::player::{
    actions::suffix::{MaskLookup, MaskSource, SuffixStage},
    components::Identity,
};

struct Sources {
    fp: (Identity, FileBinding),
    tp: (Identity, FileBinding),
}
impl MaskSource for Sources {
    fn mask(&mut self, receiver: Identity, reference: u32) -> Result<MaskLookup> {
        let (identity, source) = [&self.fp, &self.tp]
            .into_iter()
            .find(|(identity, _)| *identity == receiver)
            .context("suffix mask wrapper owner absent")?;
        ensure!(
            identity.player() == receiver.player(),
            "suffix wrapper player differs"
        );
        source.animation_bone_mask(reference)
    }
}

pub(super) fn apply(action: &mut actions::Pending, receivers: &mut Receivers) -> Result<()> {
    let hook = receivers.hook;
    hook.ensure_current()?;
    let preparation = &mut *receivers.preparation;
    let fp = preparation
        .first_person()
        .context("suffix FP owner absent")?
        .animator();
    let tp = preparation.animator().context("suffix TP owner absent")?;
    let fp_source = receivers.first_person;
    let tp_source = receivers.third_person;
    for (owner, source) in [(fp, fp_source), (tp, tp_source)] {
        ensure!(
            owner
                .component()
                .is_some_and(|binding| binding.file == source.file()),
            "suffix component/wrapper file differs"
        );
    }
    let mut sources = Sources {
        fp: (fp.identity(), fp_source.shared_script_source()),
        tp: (tp.identity(), tp_source.shared_script_source()),
    };
    action.begin_action_suffix(receivers.reset)?;
    action.advance_action_masks(preparation, receivers.item, &mut sources)?;
    hook.ensure_current()?;
    if action
        .action_suffix()
        .is_some_and(|s| s.stage() == SuffixStage::FirstPersonParameters)
    {
        let globals = hook.animation_parameter_globals()?;
        action.finish_action_parameters_with_globals(
            receivers.reset,
            preparation,
            receivers.item,
            Some(&globals),
        )?;
        hook.ensure_current()?;
    }
    Ok(())
}
