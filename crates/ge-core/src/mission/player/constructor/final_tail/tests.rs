use super::*;
use anyhow::anyhow;

#[derive(Default)]
struct Fake {
    log: Vec<String>,
    zone_pending: bool,
    string_pending: bool,
    zone_queries: usize,
    fail_zone_store: bool,
}
impl Target for Fake {
    fn store_item_pair(&mut self, region: PairRegion, lanes: [u32; 2]) -> Result<()> {
        self.log.push(format!(
            "{:x}={:x},{:x}",
            region.offset(),
            lanes[0],
            lanes[1]
        ));
        Ok(())
    }
    fn clear_item_dirty(&mut self) -> Result<()> {
        self.log.push("8e".into());
        Ok(())
    }
    fn query_world_zone(&mut self, position: [u32; 4]) -> Result<Step<u32>> {
        self.zone_queries += 1;
        if self.zone_pending {
            return Ok(Step::Pending("world_zone_provider"));
        }
        self.log.push(format!("zone@{:x}", position[0]));
        Ok(Step::Done(0x0003_beef))
    }
    fn store_item_zone(&mut self, zone: u16) -> Result<()> {
        if self.fail_zone_store {
            return Err(anyhow!("item store failed"));
        }
        self.log.push(format!("164={zone:x}"));
        Ok(())
    }
    fn apply_user_string(&mut self) -> Result<Step<()>> {
        if self.string_pending {
            return Ok(Step::Pending("incoming_user_string"));
        }
        self.log.push("string".into());
        Ok(Step::Done(()))
    }
}

fn pose() -> Pose {
    Pose {
        position_bits: [0x11, 0x22, 0x33, 0],
        rotation_bits: [0, 0x44, 0, 0x55],
        rotation_mode: 3,
    }
}

#[test]
fn requires_actual_initializer_return() {
    assert!(Pending::begin(None, pose()).is_err());
}

#[test]
fn writes_pose_zone_and_string_in_source_order() {
    let mut f = Fake::default();
    let mut p = Pending::begin(Some(1), pose()).unwrap();
    p.advance(&mut f).unwrap();
    assert!(p.constructor_returned());
    assert_eq!(
        f.log,
        [
            "f8=11,22", "100=33,0", "8e", "d8=0,44", "e0=0,55", "8e", "zone@11", "164=3", "string"
        ]
    );
    assert_eq!(p.dependency(), "player_creation_publication");
}

#[test]
fn pending_zone_resumes_without_repeating_pose_writes() {
    let mut f = Fake {
        zone_pending: true,
        ..Fake::default()
    };
    let mut p = Pending::begin(Some(1), pose()).unwrap();
    p.advance(&mut f).unwrap();
    assert_eq!(p.dependency(), "world_zone_provider");
    f.zone_pending = false;
    p.advance(&mut f).unwrap();
    assert!(p.constructor_returned());
    assert_eq!(f.log.iter().filter(|s| s.starts_with("f8=")).count(), 1);
}

#[test]
fn missing_user_string_is_pending_not_empty() {
    let mut f = Fake {
        string_pending: true,
        ..Fake::default()
    };
    let mut p = Pending::begin(Some(1), pose()).unwrap();
    p.advance(&mut f).unwrap();
    assert!(!p.constructor_returned());
    assert_eq!(p.dependency(), "incoming_user_string");
    assert_eq!(p.zone_word(), Some(0x0003_beef));
}

#[test]
fn failed_store_latches_after_zone_query() {
    let mut f = Fake {
        fail_zone_store: true,
        ..Fake::default()
    };
    let mut p = Pending::begin(Some(1), pose()).unwrap();
    assert!(p.advance(&mut f).is_err());
    f.fail_zone_store = false;
    assert!(p.advance(&mut f).is_err());
    assert_eq!(f.zone_queries, 1);
}
