use super::*;

const BULLET: Cause = Cause::Bullet { head: false };

fn gun(key: u32) -> Gun {
    let id = GunId {
        inventory_key: key,
        attachments: 0,
    };
    Gun::full(id, STAND_IN_PISTOL).unwrap()
}

#[test]
fn damage_perks_multiply_and_know_the_cause() {
    let none = Perks::default();
    let tough = Perks {
        reactive_armor: true,
        bio_booster: true,
        heavy_hitter: true,
        ..none
    };
    let near = |a: f32, b: f32| assert!((a - b).abs() < 1e-6, "{a} is not {b}");
    for cause in [BULLET, Cause::Explosion, Cause::Melee, Cause::Fall] {
        near(none.dealt(cause) * none.taken(cause), 1.);
    }
    near(tough.taken(BULLET), 0.765);
    near(tough.taken(Cause::Explosion), 0.765);
    near(tough.taken(Cause::Melee), 0.9);
    near(tough.taken(Cause::Fall), 0.9);
    near(tough.dealt(BULLET), 1.15);
    near(tough.dealt(Cause::Explosion), 1.);
}

#[test]
fn a_bigger_magazine_and_faster_reload_stay_with_the_player() {
    let perks = Perks {
        hi_cap_magazine: true,
        speed_loader: true,
        ..Perks::default()
    };
    let mut guns = Arsenal::new(vec![gun(1)]).unwrap().with_perks(perks);
    let held = guns.held().unwrap();
    assert_eq!(held.ammo().magazine, 9, "7 x 1.25, spawned full");
    assert_eq!(held.ammo().reserve, STAND_IN_PISTOL.reserve);
    assert_eq!(held.spec().handling.reload, 1.2);
    assert_eq!(
        held.spec().handling.raise,
        STAND_IN_PISTOL.handling.raise,
        "switching is not faster"
    );

    // A gun from the ground gets the perks, but no rounds; the dropped one
    // goes back to its own size.
    let dropped = guns.swap(gun(2)).unwrap();
    assert_eq!(dropped, {
        let mut plain = gun(1);
        plain = Gun::with_ammo(plain.id(), *plain.spec(), dropped.ammo()).unwrap();
        plain
    });
    assert_eq!(dropped.ammo().magazine, 7);
    assert_eq!(guns.held().unwrap().spec().magazine, 9);
    assert_eq!(guns.held().unwrap().ammo().magazine, 7);
    assert_eq!(guns.die().unwrap().spec(), &STAND_IN_PISTOL);
    assert_eq!(guns.perks(), Perks::default());
}

#[test]
fn a_dropped_gun_keeps_the_rounds_its_magazine_cannot_hold() {
    let perks = Perks {
        hi_cap_magazine: true,
        ..Perks::default()
    };
    let id = gun(1).id();
    let empty = Gun::with_ammo(id, STAND_IN_PISTOL, Ammo::default()).unwrap();
    let mut guns = Arsenal::new(vec![empty]).unwrap().with_perks(perks);
    assert_eq!(guns.held().unwrap().ammo().magazine, 0, "not a full gun");
    let mut more = Gun::with_ammo(
        id,
        STAND_IN_PISTOL,
        Ammo {
            magazine: 7,
            reserve: 5,
        },
    )
    .unwrap();
    assert_eq!(guns.take_rounds(&mut more), 12);
    for _ in 0..300 {
        guns.step(Controls::default(), 0.01);
    }
    assert_eq!(guns.held().unwrap().ammo().magazine, 9);
    let dropped = guns.die().unwrap().ammo();
    assert_eq!((dropped.magazine, dropped.reserve), (7, 5));
}

#[test]
fn a_single_round_stays_single() {
    let perks = Perks {
        hi_cap_magazine: true,
        ..Perks::default()
    };
    let spec = WeaponSpec {
        magazine: 1,
        ..STAND_IN_PISTOL
    };
    let id = gun(1).id();
    let guns = Arsenal::new(vec![Gun::full(id, spec).unwrap()]).unwrap();
    assert_eq!(guns.with_perks(perks).held().unwrap().spec().magazine, 1);
}
