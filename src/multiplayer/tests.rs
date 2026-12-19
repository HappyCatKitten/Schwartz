use super::*;
use crate::math::{v, X, ZERO};

fn right() -> Input {
    Input::new(127, 0, false).unwrap()
}

fn at_x(x: i32) -> Body {
    Body::new([x, 0, 0], [0; 3]).unwrap()
}

fn advance(server: &mut Server, ticks: u64) {
    for _ in 0..ticks {
        assert!(server.step().unwrap().is_empty());
    }
}

#[test]
fn quantization_rejects_bad_state_and_extremes() {
    assert_eq!(
        Body::at(v(0.0016, -0.0032, 0.)).unwrap().position_mm(),
        [2, -3, 0]
    );
    assert_eq!(Body::at(X * f32::NAN), Err(Error::InvalidBody));
    assert_eq!(Body::at(X * f32::MAX), Err(Error::InvalidBody));
    assert_eq!(Body::new([i32::MIN; 3], [0; 3]), Err(Error::InvalidBody));
    assert_eq!(Body::new([0; 3], [i16::MIN; 3]), Err(Error::InvalidBody));
    assert_eq!(Input::axes(9., 0., false), Ok(right()));
    assert_eq!(
        Input::axes(1., f32::INFINITY, true),
        Err(Error::InvalidInput)
    );
    assert_eq!(Input::new(-128, 0, false), Err(Error::InvalidInput));
    assert!(InputBatch::new(1, 1, &[]).is_err());
    assert!(InputBatch::new(1, 0, &[right()]).is_err());
    assert!(InputBatch::new(1, u64::MAX, &[right(); 2]).is_err());
    assert!(InputBatch::new(1, 1, &[right(); REDUNDANCY + 1]).is_err());
}

#[test]
fn integer_ground_motion_stays_bounded() {
    let edge = Ground.step(1, 1, at_x(Body::LIMIT - 1), right());
    assert_eq!(edge, at_x(Body::LIMIT));
    let mut body = Body::default();
    let mut peak = 0;
    for tick in 1..=90 {
        let input = Input::axes(1., -1., tick == 1).unwrap();
        body = Ground.step(1, tick, body, input);
        let [vx, _, vz] = body.velocity_per_tick().map(i32::from);
        assert!(vx * vx + vz * vz <= 100 * 100);
        peak = peak.max(body.position_mm()[1]);
    }
    assert_eq!(peak, 1711);
    assert_eq!(body.position_mm(), [6130, 0, -6130]);
    assert_eq!(body.velocity_per_tick(), [70, 0, -70]);
    for tick in 91..=100 {
        body = Ground.step(1, tick, body, Input::default());
    }
    assert_eq!(body.velocity(), ZERO);
}

#[test]
fn server_binds_sender_and_rejects_conflicting_batch_atomically() {
    let mut server = Server::new();
    let first = server.join(Body::default()).unwrap().owner;
    let second = server.join(Body::default()).unwrap().owner;
    let later = InputBatch::new(first, 2, &[right()]).unwrap();
    assert_eq!(server.receive(second, &later), Err(Error::WrongOwner));
    assert_eq!(server.receive(first, &later).unwrap().accepted, 1);
    assert_eq!(server.receive(first, &later).unwrap().duplicates, 1);
    let conflict = InputBatch::new(first, 1, &[right(), Input::default()]).unwrap();
    assert_eq!(server.receive(first, &conflict), Err(Error::Conflict));
    let early = InputBatch::new(first, MAX_LEAD as u64, &[right(); 2]).unwrap();
    assert_eq!(server.receive(first, &early), Err(Error::TooEarly));
    advance(&mut server, 1);
    assert_eq!(server.player(first).unwrap().body, Body::default());
    assert_eq!(server.player(first).unwrap().acknowledged, 0);
    assert_eq!(server.receive(first, &early).unwrap().accepted, 2);
    advance(&mut server, 1);
    assert_eq!(server.player(first).unwrap().acknowledged, 2);
    assert_eq!(server.receive(first, &later).unwrap().late, 1);
    assert_eq!(server.player(second).unwrap().body, Body::default());
    advance(&mut server, MAX_LEAD as u64 - 1);
    assert_eq!(
        server.player(first).unwrap().acknowledged,
        MAX_LEAD as u64 + 1
    );
}

#[test]
fn stale_and_duplicate_packets_cannot_keep_dead_connections_alive() {
    let mut server = Server::new();
    let owner = server.join(Body::default()).unwrap().owner;
    let batch = InputBatch::new(owner, 1, &[right()]).unwrap();
    server.receive(owner, &batch).unwrap();
    for tick in 1..TIMEOUT_TICKS {
        assert_eq!(server.receive(owner, &batch).unwrap().accepted, 0);
        advance(&mut server, 1);
        let p = server.player(owner).unwrap();
        assert_eq!(p.acknowledged, 1);
        if tick == 4 {
            assert_eq!(p.body.velocity_per_tick()[0], 48);
        }
        if tick > 8 {
            assert_eq!(p.body.velocity_per_tick(), [0; 3]);
        }
    }
    assert_eq!(server.step().unwrap(), vec![owner]);
    assert!(server.snapshot().players.is_empty());
    assert_eq!(server.receive(owner, &batch), Err(Error::UnknownId));
    let new_owner = server.join(Body::default()).unwrap().owner;
    assert_ne!(owner, new_owner);
    assert_eq!(server.receive(new_owner, &batch), Err(Error::WrongOwner));
}

#[test]
fn scores_objects_and_explicit_disconnect_are_authoritative() {
    let mut server = Server::new();
    let first = server.join(at_x(100)).unwrap().owner;
    let object = server.spawn_object(at_x(200), 3).unwrap();
    let second = server.join(at_x(300)).unwrap().owner;
    server.set_score(second, 5).unwrap();
    server.set_object(object, at_x(600), -3).unwrap();
    server
        .receive(first, &InputBatch::new(first, 2, &[right()]).unwrap())
        .unwrap();
    server.disconnect(first).unwrap();
    assert_eq!(server.disconnect(first), Err(Error::UnknownId));
    let third = server.join(at_x(800)).unwrap().owner;
    assert!(third > second);
    advance(&mut server, 3);
    let welcome = server.welcome(second).unwrap();
    assert_eq!(welcome.world.players.len(), 2);
    assert_eq!(welcome.world.player(second).unwrap().score, 5);
    assert_eq!(welcome.world.player(third).unwrap().body, at_x(800));
    assert_eq!(welcome.world.object(object).unwrap().value, -3);
    assert_eq!(server.set_score(object, 4), Err(Error::UnknownId));
    server.despawn_object(object).unwrap();
    assert_eq!(server.despawn_object(object), Err(Error::UnknownId));
    assert!(server.snapshot().objects.is_empty());
}

#[test]
fn reconcile_replays_after_snapshot_including_authoritative_fallback_ticks() {
    let mut server = Server::new();
    let welcome = server.join(Body::default()).unwrap();
    let id = welcome.owner;
    let mut client = Client::from_welcome(welcome, 0).unwrap();
    for _ in 0..5 {
        client.predict(right()).unwrap();
    }
    // Tick 2 is missing. The ACK is 1, but replay must begin at 3.
    server
        .receive(id, &InputBatch::new(id, 1, &[right()]).unwrap())
        .unwrap();
    advance(&mut server, 2);
    server.correct_player(id, at_x(500)).unwrap();
    let before = client.position();
    let correction = client.reconcile(server.snapshot()).unwrap();
    assert_eq!(correction.replayed, 3);
    assert!(!correction.snapped);
    assert_eq!(client.predicted_body().position_mm()[0], 572);
    assert!((before - client.position()).len() < 1e-6);
    assert_eq!(client.reconcile(server.snapshot()), Err(Error::Stale));
    let mut invalid = server.snapshot();
    invalid.tick += 1;
    invalid.players.clear();
    assert_eq!(client.reconcile(invalid), Err(Error::UnknownId));
    let after = client.predict(Input::default()).unwrap();
    assert_eq!(after.first_tick(), 3);
    assert_eq!(after.last_tick(), 6);
    assert_eq!(client.latest().tick, 2);
    assert!(
        (client.position() - client.predicted_body().position()).len() < correction.error.len()
    );
    server.teleport(id, at_x(510)).unwrap();
    advance(&mut server, 1);
    assert!(client.reconcile(server.snapshot()).unwrap().snapped);
    assert_eq!(client.position(), client.predicted_body().position());
}

#[test]
fn history_is_bounded_and_recovers_without_silently_discarding_commands() {
    let mut server = Server::new();
    let welcome = server.join(Body::default()).unwrap();
    assert!(matches!(
        Client::from_welcome(welcome.clone(), MAX_LEAD as u8),
        Err(Error::TooEarly)
    ));
    let mut client = Client::from_welcome(welcome, 6).unwrap();
    for _ in 6..MAX_PENDING {
        let batch = client.predict(right()).unwrap();
        assert!(batch.inputs().len() <= REDUNDANCY);
    }
    assert_eq!(client.predict(right()), Err(Error::HistoryFull));
    assert_eq!(client.predicted_tick(), MAX_PENDING as u64);
    advance(&mut server, MAX_PENDING as u64 + 1);
    assert!(client.reconcile(server.snapshot()).unwrap().snapped);
    assert_eq!(client.predicted_tick(), server.tick() + 6);
    assert!(client.predict(right()).is_ok());
    let mut last = server.snapshot();
    last.tick = u64::MAX;
    assert_eq!(client.reconcile(last), Err(Error::InvalidTick));
    assert_eq!(client.latest().tick, server.tick());
}

#[test]
fn remote_samples_honor_lifetimes_and_discontinuities() {
    let mut server = Server::new();
    let object = server.spawn_object(at_x(3000), 1).unwrap();
    let mut client = Client::from_welcome(server.join(Body::default()).unwrap(), 0).unwrap();
    let other = server.join(at_x(1000)).unwrap().owner;
    advance(&mut server, 3);
    server.set_object(object, at_x(6000), 2).unwrap();
    client.reconcile(server.snapshot()).unwrap();
    assert_eq!(client.render_tick(12, 0.9), 0.);
    assert_eq!(client.sample_player(other, 2.9), None);
    assert!((client.sample_object(object, 1.5).unwrap().x - 4.5).abs() < 1e-5);
    advance(&mut server, 3);
    server
        .correct_player(other, Body::new([2000, 0, 0], [100, 0, 0]).unwrap())
        .unwrap();
    server.teleport_object(object, at_x(50000)).unwrap();
    client.reconcile(server.snapshot()).unwrap();
    assert_eq!(client.sample_player(other, 4.5), Some(X * 1.5));
    assert!((client.sample_player(other, 600.).unwrap().x - 2.3).abs() < 1e-5);
    assert_eq!(client.sample_object(object, 5.9), Some(X * 6.));
    assert!((client.sample_object(object, 6.).unwrap().x - 50.).abs() < 1e-5);
    advance(&mut server, 3);
    server.teleport(other, at_x(-10000)).unwrap();
    client.reconcile(server.snapshot()).unwrap();
    assert_eq!(client.sample_player(other, 8.9), Some(X * 2.));
    assert_eq!(client.sample_player(other, 9.), Some(-X * 10.));
    advance(&mut server, 3);
    server.disconnect(other).unwrap();
    server.despawn_object(object).unwrap();
    client.reconcile(server.snapshot()).unwrap();
    assert!(client.sample_player(other, 11.9).is_some());
    assert_eq!(client.sample_player(other, 12.), None);
    assert_eq!(client.sample_object(object, 12.), None);
    assert_eq!(client.sample_player(client.owner(), f64::NAN), None);
    assert_eq!(client.sample_player(client.owner(), -1.), None);
    assert_eq!(client.render_tick(3, 0.5), 9.5);
    assert!(client.render_tick(3, f32::NAN).is_finite());
}

#[test]
fn custom_movement_uses_owner_and_exact_tick_on_replay() {
    struct Track;
    impl Movement for Track {
        fn step(&self, id: u32, tick: u64, body: Body, input: Input) -> Body {
            let delta = if input.jump() { 1 } else { -1 };
            at_x(body.position_mm()[0] + delta * ((tick % 15) as i32 + id as i32))
        }
    }
    let mut server = Server::with_movement(Track);
    let welcome = server.join(Body::default()).unwrap();
    let mut client = Client::with_movement(welcome, 4, Track).unwrap();
    for i in 1..=300 {
        let batch = client
            .predict(Input::new(0, 0, i % 5 == 0).unwrap())
            .unwrap();
        server.receive(client.owner(), &batch).unwrap();
        server.step().unwrap();
        if server.snapshot_due() {
            let result = client.reconcile(server.snapshot()).unwrap();
            assert_eq!(result.error, ZERO);
            assert_eq!(result.replayed, 4);
        }
    }
    assert_eq!(client.sample_player(client.owner(), 0.), None);
}

#[test]
fn packets_roundtrip_at_capacity_and_reject_trailing_or_truncated_data() {
    let mut server = Server::new();
    for _ in 0..MAX_PLAYERS {
        server.join(at_x(-123)).unwrap();
    }
    for _ in 0..MAX_OBJECTS {
        server
            .spawn_object(Body::new([12, 34, 56], [-2, 3, -4]).unwrap(), i32::MIN)
            .unwrap();
    }
    assert_eq!(server.join(at_x(0)), Err(Error::Capacity));
    assert_eq!(server.spawn_object(at_x(0), 0), Err(Error::Capacity));
    advance(&mut server, 12);
    let packets = [
        Packet::Hello { nonce: u64::MAX },
        Packet::Welcome {
            nonce: 123,
            welcome: server.welcome(1).unwrap(),
        },
        Packet::Snapshot(server.snapshot()),
        Packet::Inputs(
            InputBatch::new(
                1,
                u64::MAX - REDUNDANCY as u64 + 1,
                &[Input::new(-127, 127, true).unwrap(); REDUNDANCY],
            )
            .unwrap(),
        ),
        Packet::Leave { owner: 1 },
        Packet::Closed { owner: 1 },
    ];
    let mut bytes = vec![255; 100000];
    for packet in packets {
        packet.encode_into(&mut bytes).unwrap();
        assert!(bytes.len() <= MAX_PACKET);
        if matches!(packet, Packet::Welcome { .. }) {
            assert_eq!(bytes.len(), 1084);
        }
        assert_eq!(Packet::decode(&bytes), Ok(packet));
        for n in 0..bytes.len() {
            assert!(Packet::decode(&bytes[..n]).is_err());
        }
        bytes.push(0);
        assert!(Packet::decode(&bytes).is_err());
    }
    assert_eq!(
        Packet::Leave { owner: 0 }.encode_into(&mut bytes),
        Err(Error::InvalidId)
    );
    assert!(bytes.is_empty());
    assert_eq!(Packet::Hello { nonce: 0 }.encode(), Err(Error::InvalidId));
    assert_eq!(Packet::decode(&[0; MAX_PACKET + 1]), Err(Error::Capacity));
}

#[test]
fn wire_is_canonical_and_rejects_bad_flags_ids_counts_and_bounds() {
    let inputs = Packet::Inputs(
        InputBatch::new(
            0x04030201,
            0x0807060504030201,
            &[Input::new(-2, 3, true).unwrap()],
        )
        .unwrap(),
    );
    let bytes = inputs.encode().unwrap();
    assert_eq!(
        &bytes,
        b"SCMP\x01\x03\x01\x02\x03\x04\x01\x02\x03\x04\x05\x06\x07\x08\x01\xfe\x03\x01"
    );
    for (index, bad) in [
        (0, 0),
        (4, 2),
        (5, 0),
        (18, 9),
        (19, 128),
        (20, 128),
        (21, 2),
    ] {
        let mut mutated = bytes.clone();
        mutated[index] = bad;
        assert!(Packet::decode(&mutated).is_err());
    }
    let mut server = Server::new();
    server.join(at_x(2)).unwrap();
    server.join(at_x(3)).unwrap();
    server.spawn_object(at_x(4), 5).unwrap();
    let world = Packet::Snapshot(server.snapshot()).encode().unwrap();
    for (index, bad) in [
        (14, 255),
        (15, 255),
        (16, 0),
        (20, 1),
        (31, 255),
        (41, 127),
        (54, 1),
        (92, 2),
    ] {
        let mut mutated = world.clone();
        mutated[index] = bad;
        assert!(
            Packet::decode(&mutated).is_err(),
            "accepted invalid byte at {index}"
        );
    }
    // Every one-byte mutation is either rejected or re-encodes exactly.
    let mut mutated = world.clone();
    for i in 0..world.len() {
        for mask in [1, 3, 7, 30, 127, 128, 255] {
            mutated[i] = world[i] ^ mask;
            if let Ok(packet) = Packet::decode(&mutated) {
                assert_eq!(packet.encode().unwrap(), mutated);
            }
        }
        mutated[i] = world[i];
    }
}

#[test]
fn deterministic_replay_converges_through_loss_delay_reordering_and_cuts() {
    use std::collections::BTreeMap;

    fn run() -> (Snapshot, usize, usize, usize) {
        let mut server = Server::new();
        let mut client = Client::from_welcome(server.join(Body::default()).unwrap(), 6).unwrap();
        let id = client.owner();
        let mut queue: BTreeMap<u64, Vec<Packet>> = BTreeMap::new();
        let (mut stale, mut corrected, mut fallback) = (0, 0, 0);
        for tick in 1..=900 {
            let input = if tick < 750 {
                Input::new(if tick % 40 < 20 { 127 } else { -127 }, 70, tick % 72 == 1).unwrap()
            } else {
                Input::default()
            };
            let batch = client.predict(input).unwrap();
            // The loss burst is longer than redundancy plus the server hold.
            if tick % 11 != 0 && !(180..198).contains(&tick) {
                queue
                    .entry(tick + 1 + (tick * 13) % 5)
                    .or_default()
                    .push(Packet::Inputs(batch));
            }
            for packet in queue.remove(&tick).unwrap_or_default() {
                match packet {
                    Packet::Inputs(batch) => {
                        server.receive(id, &batch).unwrap();
                    }
                    Packet::Snapshot(world) => match client.reconcile(world) {
                        Ok(correction) => {
                            if correction.error != ZERO {
                                corrected += 1;
                            }
                        }
                        Err(Error::Stale) => stale += 1,
                        other => panic!("unexpected correction {other:?}"),
                    },
                    _ => unreachable!(),
                }
            }
            advance(&mut server, 1);
            let player = server.player(id).unwrap();
            if player.acknowledged != tick {
                fallback += 1;
            }
            if tick == 120 {
                server.correct_player(id, at_x(700)).unwrap();
            }
            if tick == 420 {
                server.teleport(id, at_x(-12000)).unwrap();
            }
            if server.snapshot_due() && tick % 21 != 0 {
                queue
                    .entry(tick + 1 + tick % 8)
                    .or_default()
                    .push(Packet::Snapshot(server.snapshot()));
            }
        }
        let world = server.snapshot();
        assert_eq!(client.predicted_body(), world.player(id).unwrap().body);
        let last = client.reconcile(world.clone()).unwrap();
        assert_eq!(last.error, ZERO);
        assert_eq!(last.replayed, 6);
        assert_eq!(client.position(), client.predicted_body().position());
        assert_eq!(*client.latest(), world);
        (world, stale, corrected, fallback)
    }
    let a = run();
    assert_eq!(a, run());
    assert!(a.1 > 0 && a.2 > 2 && a.3 > 3, "{a:?}");
}
