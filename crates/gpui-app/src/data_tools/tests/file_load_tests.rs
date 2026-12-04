use super::*;

#[test]
fn byte_order_mark_is_removed() {
    assert_eq!(
        decode_csv(b"\xef\xbb\xbfid,name\n".to_vec()),
        Ok("id,name\n".to_owned())
    );
}

#[test]
fn oversized_and_binary_files_are_rejected() {
    assert!(decode_csv(vec![b'a'; MAX_CSV_BYTES + 1]).is_err());
    assert!(decode_csv(vec![0xff, 0xfe, 0x00]).is_err());
}
