pub fn copy_bgra(
    src: &[u8],
    (w, h): (u32, u32),
    stride: i32,
    (x, y, cw, ch): (u32, u32, u32, u32),
) -> Option<Vec<u8>> {
    let pitch = stride.unsigned_abs() as usize;
    if cw == 0
        || ch == 0
        || x.checked_add(cw)? > w
        || y.checked_add(ch)? > h
        || pitch < (w as usize).checked_mul(4)?
        || pitch.checked_mul(h as usize)? > src.len()
    {
        return None;
    }
    let mut dst = Vec::with_capacity(cw as usize * ch as usize * 4);
    for row in y..y + ch {
        let physical = if stride < 0 { h - 1 - row } else { row };
        let start = physical as usize * pitch + x as usize * 4;
        dst.extend_from_slice(&src[start..start + cw as usize * 4]);
    }
    Some(dst)
}
#[test]
fn padded_video() {
    let mut src = vec![0; 1920 * 1088 * 4];
    src[1920 * 1080 * 4..].fill(255);
    let out = copy_bgra(&src, (1920, 1088), 7680, (0, 0, 1920, 1080)).unwrap();
    assert_eq!(out.len(), 1920 * 1080 * 4);
    assert!(out.iter().all(|b| *b == 0));
}
#[test]
fn offsets_and_bounds() {
    let src = (0..48).collect::<Vec<u8>>();
    let copy = |stride, area| copy_bgra(&src, (3, 3), stride, area);
    assert_eq!(
        copy(16, (1, 1, 1, 2)).unwrap(),
        [20, 21, 22, 23, 36, 37, 38, 39]
    );
    assert_eq!(
        copy(-16, (1, 1, 1, 2)).unwrap(),
        [20, 21, 22, 23, 4, 5, 6, 7]
    );
    for area in [
        (0, 0, 0, 1),
        (2, 1, 2, 1),
        (1, 2, 1, 2),
        (u32::MAX, 0, 1, 1),
    ] {
        assert!(copy(16, area).is_none())
    }
    assert!(copy(8, (0, 0, 1, 1)).is_none());
    assert!(copy(20, (0, 0, 1, 1)).is_none());
}
