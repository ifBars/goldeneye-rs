use super::Bytes;

#[test]
fn authored_ranges_distinguish_overflow_from_truncation() {
    let data = [1, 2, 3, 4];
    for end in 0..=data.len() {
        let bytes = Bytes(&data[..end]);
        assert_eq!(bytes.u32(0).ok(), (end == 4).then_some(0x01020304));
        assert_eq!(bytes.u16(0).ok(), (end >= 2).then_some(0x0102));
        assert_eq!(bytes.range(end, 0).unwrap(), &[] as &[u8]);
        for start in [0, end, end + 1, usize::MAX] {
            for count in [0, 1, 4, usize::MAX] {
                let expected = match start.checked_add(count) {
                    None => "range overflow",
                    Some(stop) if stop > end => "binary range out of bounds",
                    Some(stop) => {
                        assert_eq!(bytes.range(start, count).unwrap(), &data[start..stop]);
                        continue;
                    }
                };
                assert_eq!(bytes.range(start, count).unwrap_err().to_string(), expected);
            }
        }
    }
}

#[test]
fn signed_offsets_allow_both_endpoints_only_within_input() {
    for delta in [i32::MIN, -2, -1, 0, 4, 5, i32::MAX] {
        let mut data = [0; 5];
        data[1..].copy_from_slice(&delta.to_be_bytes());
        assert_eq!(
            Bytes(&data).relative(1).ok(),
            match delta {
                -1 => Some(0),
                0 => Some(1),
                4 => Some(5),
                _ => None,
            }
        );
    }
}
