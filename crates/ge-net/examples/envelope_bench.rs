//! Opt-in host benchmark. Keep clocks and filesystem access out of the library.
use ge_net::SessionEpoch;
use ge_net::identity::Sequence;
use ge_net::protocol::{
    envelope::{self, Header},
    message::MessageKind,
};
use std::{fs, hint::black_box, io::Write, process::Command, time::Instant};

const COUNT: usize = 1_000_000;
const WARMUP: usize = 3;
const REPEATS: usize = 10;

fn batch(packet: &[u8]) {
    for _ in 0..COUNT {
        black_box(envelope::decode(black_box(packet), 1024).unwrap());
    }
}

fn main() -> std::io::Result<()> {
    let kind = MessageKind::Ping;
    let header = Header {
        kind: kind.wire(),
        channel: kind.channel(),
        epoch: SessionEpoch::new(1),
        sequence: Sequence::new(7),
        tick: None,
        fragment: None,
    };
    let mut packet = Vec::new();
    envelope::encode(&header, &[0x5a; 256], 1024, &mut packet).unwrap();
    assert_eq!(packet.len(), 270);
    let git = Command::new("git").args(["rev-parse", "HEAD"]).output()?;
    let revision = String::from_utf8_lossy(&git.stdout);
    assert!(git.status.success() && revision.trim().len() == 40);
    fs::create_dir_all("local")?;
    let mut out = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open("local/envelope.jsonl")?;
    for _ in 0..WARMUP {
        batch(&packet);
    }
    for sample in 1..=REPEATS {
        let start = Instant::now();
        batch(&packet);
        let elapsed = start.elapsed();
        writeln!(
            out,
            r#"{{"revision":"{}","bytes":{},"warmup":{WARMUP},"repeats":{REPEATS},"sample":{sample},"decodes":{COUNT},"elapsed_ns":{},"decodes_per_second":{:.2}}}"#,
            revision.trim(),
            packet.len(),
            elapsed.as_nanos(),
            COUNT as f64 / elapsed.as_secs_f64()
        )?;
    }
    println!("Appended {REPEATS} samples to local/envelope.jsonl");
    Ok(())
}
