//! Name field of the new, unsaved campaign profile owned by this host launch.
//! This is not a Wii save reader or the alternate local-user profile field.
use anyhow::{Result, ensure};
use ge_assets::{frontend_text::Budget, resource::GameAssets};

const DEFAULT_NAME_TEXT: u32 = 0x4300_14cb;
const NAME_CAPACITY: usize = ge_core::profile::Name::CAPACITY;

#[derive(Clone)]
pub(crate) struct FreshCampaignProfile {
    name: Box<[u16]>,
}

impl FreshCampaignProfile {
    pub(crate) fn load(assets: &mut GameAssets) -> Result<Self> {
        let text = assets.load_edb("o_text.edb")?.frontend_text(
            DEFAULT_NAME_TEXT,
            Budget {
                pages: 256,
                rows_per_page: 16_384,
                code_units: NAME_CAPACITY - 1,
            },
        )?;
        Self::from_lookup(text.as_ref().map(|entry| entry.text.as_str()))
    }

    /// A saved host profile's name in an otherwise new campaign profile.
    pub(super) fn named(name: &ge_core::profile::Name) -> Self {
        Self {
            name: name.units().into(),
        }
    }

    /// None means the checked lookup missed, not that the provider is unknown.
    /// The original reset seeds this field before the optional text override.
    pub(super) fn from_lookup(text: Option<&str>) -> Result<Self> {
        let name: Vec<_> = text.unwrap_or("Player").encode_utf16().collect();
        ensure!(
            name.len() < NAME_CAPACITY && !name.contains(&0),
            "invalid fresh campaign profile name"
        );
        Ok(Self { name: name.into() })
    }

    pub(super) fn name(&self) -> &[u16] {
        &self.name
    }
}

#[cfg(test)]
mod tests;
