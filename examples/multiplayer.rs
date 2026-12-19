//! Headless localhost demo. Run with `--clean` to remove synthetic packet loss,
//! duplication and jitter. All three endpoints exchange real UDP datagrams.
#[cfg(target_arch = "wasm32")]
fn main() {}

#[cfg(not(target_arch = "wasm32"))]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let impaired = match std::env::args().nth(1).as_deref() {
        None => true,
        Some("--clean") => false,
        Some("--help" | "-h") => {
            println!("multiplayer [--clean]\nRuns an accelerated 60 Hz simulation over three localhost UDP sockets.");
            return Ok(());
        }
        Some(_) => return Err("usage: multiplayer [--clean]".into()),
    };
    let report = native::run(impaired)?;
    println!("{report}");
    Ok(())
}

#[cfg(not(target_arch = "wasm32"))]
mod native {
    use schwartz::multiplayer::{
        Body, Client, Error, Input, InputBatch, Packet, Server, HZ, MAX_PACKET, TIMEOUT_TICKS,
    };
    use std::{
        collections::BTreeMap,
        fmt,
        net::{Ipv4Addr, SocketAddr, UdpSocket},
        time::Duration,
    };

    type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
    const TICKS: u64 = 540;
    const LEAD: u8 = 6;

    #[derive(Debug, Default, PartialEq, Eq)]
    pub struct Report {
        impaired: bool,
        datagrams: u32,
        wire_bytes: usize,
        lost: u32,
        duplicate: u32,
        late_inputs: usize,
        stale: u32,
        fallback: u32,
        replays: usize,
        corrections: u32,
        snaps: u32,
        interpolated: u32,
        max_error_mm: u32,
    }

    impl fmt::Display for Report {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            let mode = if self.impaired { "impaired" } else { "clean" };
            writeln!(
                f,
                "Localhost UDP, 1 authority and 2 clients, {TICKS} ticks at {HZ} Hz ({mode})"
            )?;
            writeln!(
                f,
                "{} datagrams, {} payload bytes, {} dropped, {} duplicated",
                self.datagrams, self.wire_bytes, self.lost, self.duplicate
            )?;
            writeln!(
                f,
                "{} late input copies, {} stale snapshots, {} active player ticks using fallback",
                self.late_inputs, self.stale, self.fallback
            )?;
            writeln!(
                f,
                "{} commands replayed, soft corrections = {}, teleports = {}, peak soft correction = {} mm",
                self.replays, self.corrections, self.snaps, self.max_error_mm
            )?;
            writeln!(
                f,
                "{} fractional remote samples verified",
                self.interpolated
            )?;
            write!(f, "PASS  Both players, scores and moving object agreed. Leave and timeout removed both players.")
        }
    }

    fn socket() -> Result<UdpSocket> {
        let sock = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0))?;
        sock.set_read_timeout(Some(Duration::from_secs(2)))?;
        Ok(sock)
    }

    /// The caller determines the delivery tick. Once due, a real send and
    /// receive complete before the next simulated event, independent of CPU speed.
    fn transfer(
        from: &UdpSocket,
        to: &UdpSocket,
        message: Packet,
        report: &mut Report,
    ) -> Result<(SocketAddr, Packet)> {
        let bytes = message.encode()?;
        let sent = from.send_to(&bytes, to.local_addr()?)?;
        let mut buffer = [0; MAX_PACKET + 1];
        let (size, sender) = to.recv_from(&mut buffer)?;
        if sender != from.local_addr()? || sent != bytes.len() || buffer[..size] != bytes {
            return Err("unexpected loopback datagram".into());
        }
        report.datagrams += 1;
        report.wire_bytes += size;
        Ok((sender, Packet::decode(&buffer[..size])?))
    }

    struct Link {
        socket: UdpSocket,
        binding: (SocketAddr, u32),
        client: Client,
    }

    fn join(
        host: &UdpSocket,
        server: &mut Server,
        index: usize,
        report: &mut Report,
    ) -> Result<Link> {
        let socket = socket()?;
        let nonce = 100 + index as u64;
        let (addr, Packet::Hello { nonce: received }) =
            transfer(&socket, host, Packet::Hello { nonce }, report)?
        else {
            return Err("missing hello".into());
        };
        let welcome = server.join(Body::new([index as i32 * 4000, 0, 0], [0; 3])?)?;
        let binding = (addr, welcome.owner);
        let response = Packet::Welcome {
            nonce: received,
            welcome,
        };
        let (
            _,
            Packet::Welcome {
                nonce: echoed,
                welcome,
            },
        ) = transfer(host, &socket, response, report)?
        else {
            return Err("missing welcome".into());
        };
        if nonce != echoed {
            return Err("welcome belongs to another handshake".into());
        }
        let client = Client::from_welcome(welcome, LEAD)?;
        Ok(Link {
            socket,
            binding,
            client,
        })
    }

    /// Use a small deterministic delivery queue per direction. The initial
    /// handshake and final synchronization are intentionally reliable.
    #[derive(Default)]
    struct Queue(BTreeMap<u64, Vec<(usize, Packet)>>);

    impl Queue {
        fn send(&mut self, now: u64, index: usize, packet: Packet, report: &mut Report) {
            let uplink = matches!(&packet, Packet::Inputs(_));
            let key = now * 41 + index as u64 * 73 + u64::from(uplink) * 127;
            let burst = uplink && index == 0 && (135..149).contains(&now);
            if report.impaired && (key.is_multiple_of(11) || burst) {
                report.lost += 1;
                return;
            }
            let delay = if report.impaired { 1 + key % 8 } else { 0 };
            if report.impaired && key.is_multiple_of(37) {
                self.0
                    .entry(now + delay + 1)
                    .or_default()
                    .push((index, packet.clone()));
                report.duplicate += 1;
            }
            self.0.entry(now + delay).or_default().push((index, packet));
        }
    }

    fn command(index: usize, tick: u64) -> Result<Input> {
        if tick > 420 {
            return Ok(Input::default());
        }
        let axis = if (tick + index as u64 * 10) % 40 < 20 {
            127
        } else {
            -127
        };
        let (x, z) = if index == 0 { (axis, 36) } else { (-48, axis) };
        Ok(Input::new(x, z, tick % 90 == 20)?)
    }

    fn observe(client: &mut Client, packet: Packet, report: &mut Report) -> Result<()> {
        let Packet::Snapshot(world) = packet else {
            return Err("expected snapshot".into());
        };
        match client.reconcile(world) {
            Ok(change) => {
                let error_mm = (change.error.len() * 1000.).round() as u32;
                if change.snapped {
                    report.snaps += 1;
                } else if error_mm != 0 {
                    report.corrections += 1;
                    report.max_error_mm = report.max_error_mm.max(error_mm);
                }
                report.replays += change.replayed;
            }
            Err(Error::Stale) => report.stale += 1,
            Err(error) => return Err(error.into()),
        }
        Ok(())
    }

    pub fn run(impaired: bool) -> Result<Report> {
        let mut report = Report {
            impaired,
            ..Report::default()
        };
        let mut server = Server::new();
        let host = socket()?;
        let object = server.spawn_object(Body::new([-8000, 1500, 0], [30, 0, 0])?, 0)?;
        let mut links = [
            join(&host, &mut server, 0, &mut report)?,
            join(&host, &mut server, 1, &mut report)?,
        ];
        let ids = [links[0].binding.1, links[1].binding.1];
        let mut up = Queue::default();
        let mut down = Queue::default();

        // Run the simulation clock faster than wall time. Leave the final
        // twelve ticks free of new traffic so both delivery queues drain.
        for tick in 1..=TICKS {
            for (i, link) in links.iter_mut().enumerate() {
                let batch = link.client.predict(command(i, tick)?)?;
                if tick <= TICKS - 12 {
                    up.send(tick, i, Packet::Inputs(batch), &mut report);
                }
            }
            for (i, packet) in up.0.remove(&tick).unwrap_or_default() {
                let (addr, Packet::Inputs(batch)) =
                    transfer(&links[i].socket, &host, packet, &mut report)?
                else {
                    return Err("expected inputs".into());
                };
                // The received source address selects the owner. Never authorize
                // using a player ID supplied inside an untrusted message.
                let owner = links
                    .iter()
                    .find(|l| l.binding.0 == addr)
                    .ok_or("unbound source")?
                    .binding
                    .1;
                report.late_inputs += server.receive(owner, &batch)?.late;
            }
            if !server.step()?.is_empty() {
                return Err("unexpected timeout during active session".into());
            }
            for &id in &ids {
                if server.player(id).ok_or("missing player")?.acknowledged != tick
                    && tick <= TICKS - 12
                {
                    report.fallback += 1;
                }
            }
            if tick == 90 {
                let body = server.player(ids[0]).ok_or("missing owner")?.body;
                let mut p = body.position_mm();
                p[0] += 500;
                server.correct_player(ids[0], Body::new(p, body.velocity_per_tick())?)?;
                server.set_score(ids[0], 7)?;
            }
            if tick == 270 {
                server.teleport(ids[1], Body::new([14000, 0, -5000], [0; 3])?)?;
                server.set_score(ids[1], 13)?;
            }
            let platform = Body::new([-8000 + 30 * tick as i32, 1500, 0], [30, 0, 0])?;
            server.set_object(object, platform, tick as i32)?;
            if server.snapshot_due() && tick <= TICKS - 12 {
                for i in 0..2 {
                    down.send(tick, i, Packet::Snapshot(server.snapshot()), &mut report);
                }
            }
            for (i, packet) in down.0.remove(&tick).unwrap_or_default() {
                let (_, received) = transfer(&host, &links[i].socket, packet, &mut report)?;
                observe(&mut links[i].client, received, &mut report)?;
            }
            for (i, link) in links.iter().enumerate() {
                let t = link.client.render_tick(12, 0.5);
                if t > 30. && t < link.client.latest().tick as f64 {
                    let p = link
                        .client
                        .sample_object(object, t)
                        .ok_or("missing platform")?;
                    let remote = link
                        .client
                        .sample_player(ids[1 - i], t)
                        .ok_or("missing remote")?;
                    if !remote.finite() || (p.x - (-8. + 0.03 * t as f32)).abs() > 0.0001 {
                        return Err("bad interpolated sample".into());
                    }
                    report.interpolated += 1;
                }
            }
        }
        if !up.0.is_empty() || !down.0.is_empty() {
            return Err("delivery queue did not drain".into());
        }
        let world = server.snapshot();
        for link in &mut links {
            let local = world.player(link.binding.1).ok_or("lost owner")?;
            if link.client.predicted_body() != local.body {
                return Err("prediction failed to settle before the final snapshot".into());
            }
            let (_, packet) = transfer(
                &host,
                &link.socket,
                Packet::Snapshot(world.clone()),
                &mut report,
            )?;
            observe(&mut link.client, packet, &mut report)?;
            if link.client.latest() != &world || link.client.predicted_body() != local.body {
                return Err("client and server disagree".into());
            }
        }

        // One explicit leave, one inactive connection and one late packet.
        let (sender, Packet::Leave { owner }) = transfer(
            &links[0].socket,
            &host,
            Packet::Leave { owner: ids[0] },
            &mut report,
        )?
        else {
            return Err("expected leave".into());
        };
        if links[0].binding != (sender, owner) {
            return Err("unexpected sender".into());
        }
        server.disconnect(owner)?;
        transfer(
            &host,
            &links[0].socket,
            Packet::Closed { owner },
            &mut report,
        )?;
        let late = InputBatch::new(owner, TICKS + 1, &[Input::default()])?;
        if server.receive(owner, &late) != Err(Error::UnknownId) {
            return Err("disconnected owner still active".into());
        }
        let mut expired = Vec::new();
        for _ in 0..TIMEOUT_TICKS {
            expired.extend(server.step()?);
        }
        if expired != [ids[1]] || !server.snapshot().players.is_empty() {
            return Err("idle player was not removed".into());
        }
        if report.snaps != 1 || report.corrections == 0 || report.interpolated == 0 {
            return Err("expected correction and interpolation paths were not exercised".into());
        }
        Ok(report)
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn loopback_converges_clean_and_impaired() {
            let clean = run(false).unwrap();
            assert_eq!(clean.lost + clean.stale + clean.fallback, 0);
            assert_eq!(clean.corrections, 1);
            assert_eq!(clean.max_error_mm, 500);
            let impaired = run(true).unwrap();
            assert_eq!(impaired, run(true).unwrap());
            assert!(
                impaired.fallback > 0
                    && impaired.lost > 0
                    && impaired.duplicate > 0
                    && impaired.stale > 0
            );
            assert!(impaired.corrections > clean.corrections);
        }
    }
}
