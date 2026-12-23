//! The weapon stores of the post-publication reset (80139d90): level loadout
//! admission (8014b460 / 8014bc00) and slot reselection (80139ed0) over the
//! actual multi-record container.
use super::*;

/// Placeholder key whose record the grant paths overwrite before appending.
const PLACEHOLDER_KEY: u32 = 0x0200_0000;
/// Ordinal byte -1, stored for the two Tutorial grants.
const NO_ORDINAL: u8 = 0xff;

impl Inventory {
    fn index_of(&self, key: u32) -> Option<usize> {
        self.records.iter().position(|record| record.key == key)
    }
    /// 8010b6a0: append with the count capped by the limit, growing capacity by
    /// the constructor growth.
    fn append(&mut self, record: Record, budget: Budget) -> Result<usize> {
        let index = self.records.len();
        ensure!(index < budget.records, "inventory record budget exhausted");
        if index == self.capacity {
            ensure!(self.growth > 0, "inventory growth is zero");
            let capacity = self
                .capacity
                .checked_add(self.growth)
                .context("inventory capacity overflow")?;
            ensure!(
                capacity <= budget.records,
                "inventory backing record budget exhausted"
            );
            self.records.try_reserve_exact(capacity - index)?;
            self.capacity = capacity;
        }
        self.records.push(Record {
            count: record.count.min(record.limit),
            ..record
        });
        Ok(index)
    }
    /// 8014b460 for a row with no ammunition or magazine keys, ordinal -1 and
    /// no alternate forms. The caller proves those properties from metadata.
    pub fn grant_single_weapon(&mut self, key: u32, budget: Budget) -> Result<usize> {
        let record = Record {
            key,
            count: 1,
            limit: 1,
            flags: 0,
            ordinal: NO_ORDINAL,
            padding: None,
        };
        match self.index_of(PLACEHOLDER_KEY) {
            Some(index) => {
                // The overwrite leaves the placeholder's limit in place.
                let slot = &mut self.records[index];
                *slot = Record {
                    limit: slot.limit,
                    ..record
                };
                Ok(index)
            }
            None => self.append(record, budget),
        }
    }
    /// 8014bc00: reuse the key or a placeholder, else append an empty record,
    /// then store all five fields. Counts are not capped on this path.
    pub fn store_item(
        &mut self,
        key: u32,
        count: i32,
        limit: i32,
        flags: u16,
        ordinal: u8,
        budget: Budget,
    ) -> Result<usize> {
        let index = match self
            .index_of(key)
            .or_else(|| self.index_of(PLACEHOLDER_KEY))
        {
            Some(index) => index,
            None => self.append(
                Record {
                    key: 0,
                    count: 0,
                    limit: 0,
                    flags: 0,
                    ordinal: NO_ORDINAL,
                    padding: None,
                },
                budget,
            )?,
        };
        let slot = &mut self.records[index];
        *slot = Record {
            key,
            count,
            limit,
            flags,
            ordinal,
            padding: slot.padding,
        };
        Ok(index)
    }
    /// 8014aec0 with its filter arguments clear and +5ed zero.
    fn selectable(&self, index: usize) -> bool {
        self.records[index].count != 0
    }
    /// 8014b0a0 from no current weapon, forward: ordinal wheel first, then the
    /// supplied weapon order.
    fn first_primary(&self, primary_order: &[u32]) -> Option<usize> {
        let highest = self
            .records
            .iter()
            .filter(|record| record.key != PLACEHOLDER_KEY)
            .map(|record| record.ordinal as i8)
            .fold(-1, i8::max);
        for ordinal in 0..=i32::from(highest) {
            let found = (0..self.records.len()).find(|&index| {
                i32::from(self.records[index].ordinal as i8) == ordinal && self.selectable(index)
            });
            if found.is_some() {
                return found;
            }
        }
        self.first_in_order(primary_order)
    }
    /// The order walk shared with 8014b240: the first listed key whose first
    /// record has a count.
    fn first_in_order(&self, order: &[u32]) -> Option<usize> {
        order
            .iter()
            .filter_map(|&key| self.index_of(key))
            .find(|&index| self.selectable(index))
    }
    /// 80139ed0 with its keep-current argument clear. `default` is the row the
    /// current record must resolve to through 8014b300.
    pub fn reselect(
        &mut self,
        primary_order: &[u32],
        secondary_order: &[u32],
        default: &Metadata,
        inputs: PoseInputs,
        budget: Budget,
    ) -> Result<Selection> {
        ensure!(
            primary_order
                .len()
                .checked_add(secondary_order.len())
                .context("inventory order size overflow")?
                <= budget.order_words,
            "inventory selection order budget exhausted"
        );
        self.selection = None;
        self.slots.c96 = Some(NO_ORDINAL);
        self.slots.c97 = Some(NO_ORDINAL);
        let primary = self
            .first_primary(primary_order)
            .context("reset selection found no primary weapon")?;
        let primary_slot = u8::try_from(primary)?;
        self.slots.c96 = Some(primary_slot);
        self.slots.c97 = Some(primary_slot);
        let secondary = self.first_in_order(secondary_order);
        self.slots.c99 = Some(match secondary {
            Some(index) => u8::try_from(index)?,
            None => NO_ORDINAL,
        });
        let current = self.records[primary];
        // 8014b300 matches the current record's inventory key and flag bit 3
        // against row byte +8. Only the retained default row is available.
        ensure!(
            current.key == default.inventory_key
                && current.flags & 0xf == 0
                && default.byte_8_raw == 0
                && default.native_sorted_index <= i8::MAX as usize,
            "reset selection needs another weapon metadata row"
        );
        self.slots.c98 = Some(default.native_sorted_index as u8);
        self.slots.c55 = Some(NO_ORDINAL);
        self.slots.ca0 = Some(0);
        let pose_bits = pose::normal(default, inputs, &mut self.slots.pose_bits)?;
        self.slots.pose_bits = Some(pose_bits);
        let selected = Selection {
            primary_record: primary,
            primary_order_index: primary_order
                .iter()
                .position(|&key| key == current.key)
                .context("reset selection is outside the primary order")?,
            secondary_record: secondary,
            metadata_sorted_index: default.native_sorted_index,
            pose_bits,
            // Dirty bits are applied by the reset cursor itself.
            interface_callbacks: 0,
        };
        self.selection = Some(selected);
        Ok(selected)
    }
}

#[cfg(test)]
#[path = "tests/reset.rs"]
mod tests;
