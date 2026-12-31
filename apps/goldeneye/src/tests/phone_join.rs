use super::*;

fn join() -> PhoneJoin {
    let server = PhoneServer::start(Ipv4Addr::LOCALHOST, 0).unwrap();
    PhoneJoin {
        qr: server.qr_code().unwrap(),
        server,
        phones: Phones::default(),
        shown: None,
        connected: 0,
    }
}

#[test]
fn the_panel_shows_until_a_phone_joins_or_the_player_decides() {
    let mut join = join();
    let mut frame = ChannelFrame::default();
    join.pump(&mut frame, true, Screen::Menu);
    assert_eq!(frame, ChannelFrame::default(), "no phone, no pad");
    assert!(join.visible());
    join.count(1);
    assert!(!join.visible());
    join.toggle();
    join.count(1);
    assert!(join.visible(), "opened for a second phone");
    join.count(2);
    assert!(!join.visible(), "which has joined");
    join.toggle();
    join.toggle();
    assert!(!join.visible());
}

#[test]
fn the_code_stays_inside_its_square() {
    let join = join();
    let mut out = Vec::new();
    code_layers(&mut out, &join.qr, [90., 130.]);
    assert!(out.len() > 100);
    for layer in &out[1..] {
        let Layer::Quad(quad) = layer else {
            panic!("modules are quads")
        };
        let [x, y, width, height] = quad.rect;
        assert!(x > 90. && y > 130.);
        assert!(x + width < 90. + CODE_SIDE && y + height < 130. + CODE_SIDE);
    }
}
