use super::*;
use ge_core::combat::{Ground, Gun, GunId, Reach, STAND_IN_PISTOL};

fn gun(inventory_key: u32) -> Gun {
    let id = GunId {
        inventory_key,
        attachments: 0,
    };
    Gun::with_ammo(
        id,
        STAND_IN_PISTOL,
        ge_core::combat::Ammo {
            magazine: 3,
            reserve: 9,
        },
    )
    .unwrap()
}

fn at(z: f32) -> Option<PlayerPose> {
    Some(PlayerPose {
        position: [0., 0., z],
        yaw: 0.,
    })
}

/// Walks to one drop, takes it and walks back. Returns what was taken.
fn fetch(collect: &mut Collect, guns: &mut Arsenal, ground: &mut Ground) -> Vec<Taken> {
    let mut z = 0.;
    let mut taken = Vec::new();
    let mut farthest: f32 = 0.;
    let mut before = false;
    collect.dropped([0., 0., 3.], [0.; 3]);
    for _ in 0..200 {
        z += collect.stick(at(z))[1] * 0.1;
        farthest = farthest.max(z);
        let pressed = collect
            .held()
            .is_some_and(|(_, held)| held.contains(Buttons::A));
        let reach = Reach {
            position: [0., 0., z],
            use_pressed: pressed && !before,
        };
        before = pressed;
        let result = ground.reach(guns, reach);
        collect.reached(result);
        if matches!(result, Taken::Ammunition(_) | Taken::Swapped(_)) {
            taken.push(result);
        }
        guns.step(Default::default(), 0.1);
    }
    assert!(farthest > 1., "walked to the gun");
    assert!(z.abs() < ARRIVED, "came back");
    taken
}

#[test]
fn the_first_player_fetches_ammunition_then_swaps_once() {
    let loadout = Arsenal::new(vec![gun(1), gun(2)]).unwrap();
    let mut collect = Collect::default();
    let mut guns = collect.guns(0, &loadout);
    let mut ground = Ground::default();
    for key in [1, 2] {
        let mut victim = collect.guns(1, &loadout);
        assert_eq!(victim.guns(), [gun(key)]);
        ground.drop_on_death(&mut victim, [0., 0., 3.]);
        let taken = fetch(&mut collect, &mut guns, &mut ground);
        match key {
            1 => assert!(matches!(taken[..], [Taken::Ammunition(_)])),
            _ => assert!(matches!(taken[..], [Taken::Swapped(_)])),
        }
    }
    assert_eq!(guns.guns()[0].id(), gun(2).id());
}

#[test]
fn a_gun_out_of_reach_is_given_up() {
    let mut collect = Collect::default();
    assert_eq!(collect.stick(at(0.)), [0.; 2]);
    collect.dropped([0., 0., 9.], [0.; 3]);
    for _ in 1..PATIENCE {
        assert_eq!(collect.stick(at(2.)), [0., 1.]);
    }
    assert_eq!(collect.stick(at(2.)), [0., -1.]);
    assert_eq!(collect.stick(None), [0.; 2]);
}
