use super::*;

/// Mono, silent apart from each block's first sample stepping up from its
/// block number times 100.
fn stream(blocks: u32, frames: u32, loop_start: i32) -> Vec<u8> {
    let mut bytes = vec![0; 0x800 + 32 * blocks as usize];
    let length = bytes.len() as u32;
    bytes[..4].copy_from_slice(b"MUSX");
    bytes[0x10..0x14].copy_from_slice(b"WII_");
    bytes[0x40..0x44].copy_from_slice(b"DAT8");
    for (at, value) in [
        (4, 0x2d40_0001),
        (8, 10),
        (0xc, length),
        (0x44, length - 0x800),
        (0x48, 1),
        (0x4c, 32_000),
        (0x50, 1),
        (0x60, frames),
        (0x64, loop_start as u32),
    ] {
        bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
    }
    for block in 0..blocks as usize {
        let at = 0x800 + block * 32;
        bytes[at..at + 2].copy_from_slice(&(block as i16 * 100).to_le_bytes());
    }
    bytes
}

fn part(bytes: &[u8], frame: u64) -> (Vec<i16>, Option<u64>) {
    let read = |at: u64, count: usize| Ok(bytes[at as usize..at as usize + count].to_vec());
    let info = frontend_stream::read_header(bytes.len() as u64, read).unwrap();
    section(&info, frame, read).unwrap()
}

#[test]
fn a_loop_goes_back_to_the_exact_sample() {
    let bytes = stream(3, 150, 60);
    let (all, next) = part(&bytes, 0);
    assert_eq!((all.len(), next), (150, Some(60)));
    let (again, next) = part(&bytes, 60);
    assert_eq!((again.len(), next), (90, Some(60)));
    assert_eq!(again, all[60..]);
}

#[test]
fn long_streams_come_in_parts_and_one_without_a_loop_ends() {
    let bytes = stream(1030, 1030 * 56, -1);
    let (first, next) = part(&bytes, 0);
    assert_eq!((first.len(), next), (1024 * 56, Some(1024 * 56)));
    let (last, next) = part(&bytes, 1024 * 56);
    assert_eq!((last.len(), next), (6 * 56, None));
}

#[test]
fn a_stream_that_cannot_be_read_is_reported_and_dropped() {
    let mut streams = Streams::new(PathBuf::from("absent.iso"));
    streams.start(0x2d40_0001, 0x2d70_0001, true, [1.; 2]);
    assert_eq!(streams.live(), [(0x2d40_0001, true)]);
    for _ in 0..500 {
        streams.pump(None);
        thread::sleep(std::time::Duration::from_millis(2));
        if streams.live().is_empty() {
            break;
        }
    }
    let report = &streams.reports[&0x2d40_0001];
    assert!(report.error.is_some() && report.started == 1);
}
