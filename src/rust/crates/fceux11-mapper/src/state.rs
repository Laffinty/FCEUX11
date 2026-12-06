//! Mapper-state snapshot encoding.
//!
//! The C++ `NromCart::save_mapper_state()` (`src/boards/datalatch.cpp:640-650`)
//! emits 16 bytes: four `u32` little-endian fields, in this order —
//! `mapper_number`, `mirror`, `wram_size`, `battery_wram_size`.
//!
//! Two of those four are *header* values, not the size the mapper actually
//! allocated: NROM always allocates 8192 bytes of WRAM, while `wram_size` is
//! whatever the iNES / NES 2.0 header said (0 for an iNES 1.0 cart). That
//! quirk is preserved deliberately — the golden file
//! `tests/fixtures/golden_mapper/nrom.bin` is built from it, and "fixing" it
//! would break the parity oracle for no user-visible gain.
//!
//! Little-endian is written byte-by-byte rather than with `to_le_bytes` on a
//! struct, so the layout cannot drift with the target's endianness.

/// Size of the mapper-0 state body in bytes.
pub const SNAPSHOT_LEN: usize = 16;

/// Field order of the body. Mirrors the C++ `pack_u32` sequence.
pub const SNAPSHOT_FIELDS: [&str; 4] = [
    "mapper_number",
    "mirror",
    "wram_size",
    "battery_wram_size",
];

/// Write the 16-byte body into `dst`.
///
/// Returns the number of bytes written, or `0` when `dst` is too short —
/// never a partial body, because a truncated body would compare equal to a
/// short golden file and hide a real difference.
pub fn encode_snapshot(
    mapper_number: u32,
    mirror: u32,
    wram_size: i32,
    battery_wram_size: i32,
    dst: &mut [u8],
) -> usize {
    if dst.len() < SNAPSHOT_LEN {
        return 0;
    }
    // The C++ side casts the two signed header fields to uint32 before
    // packing, so a negative header value (never produced by the loader, but
    // representable) must round-trip through the same cast.
    let fields: [u32; 4] = [
        mapper_number,
        mirror,
        wram_size as u32,
        battery_wram_size as u32,
    ];
    for (i, field) in fields.iter().enumerate() {
        let bytes = field.to_le_bytes();
        dst[i * 4..i * 4 + 4].copy_from_slice(&bytes);
    }
    SNAPSHOT_LEN
}

/// Read the four fields back. `None` when `src` is too short.
pub fn decode_snapshot(src: &[u8]) -> Option<(u32, u32, i32, i32)> {
    if src.len() < SNAPSHOT_LEN {
        return None;
    }
    let mut raw = [0u32; 4];
    for (i, slot) in raw.iter_mut().enumerate() {
        let mut bytes = [0u8; 4];
        bytes.copy_from_slice(&src[i * 4..i * 4 + 4]);
        *slot = u32::from_le_bytes(bytes);
    }
    Some((raw[0], raw[1], raw[2] as i32, raw[3] as i32))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_four_le_u32_fields() {
        let mut dst = [0u8; SNAPSHOT_LEN];
        let n = encode_snapshot(0, 1, 0, 8192, &mut dst);
        assert_eq!(n, SNAPSHOT_LEN);
        assert_eq!(&dst[0..4], &0u32.to_le_bytes());
        assert_eq!(&dst[4..8], &1u32.to_le_bytes());
        assert_eq!(&dst[8..12], &0u32.to_le_bytes());
        assert_eq!(&dst[12..16], &8192u32.to_le_bytes());
    }

    #[test]
    fn round_trips_through_decode() {
        let mut dst = [0u8; SNAPSHOT_LEN];
        encode_snapshot(0, 2, 4096, 8192, &mut dst);
        assert_eq!(decode_snapshot(&dst), Some((0, 2, 4096, 8192)));
    }

    #[test]
    fn refuses_a_short_buffer_without_writing() {
        let mut dst = [0xAAu8; 8];
        assert_eq!(encode_snapshot(0, 0, 0, 0, &mut dst), 0);
        assert_eq!(dst, [0xAAu8; 8], "a refused encode must not scribble");
    }

    #[test]
    fn decode_refuses_a_short_body() {
        assert_eq!(decode_snapshot(&[0u8; 15]), None);
    }

    #[test]
    fn negative_header_fields_survive_the_uint32_cast() {
        // The loader never produces these, but the C++ cast is part of the
        // layout, so the round trip must agree with it.
        let mut dst = [0u8; SNAPSHOT_LEN];
        encode_snapshot(0, 0, -1, -2, &mut dst);
        assert_eq!(&dst[8..12], &0xFFFF_FFFFu32.to_le_bytes());
        assert_eq!(decode_snapshot(&dst), Some((0, 0, -1, -2)));
    }

    #[test]
    fn body_length_matches_the_cpp_constant() {
        assert_eq!(SNAPSHOT_LEN, 16);
        assert_eq!(SNAPSHOT_FIELDS.len(), 4);
    }
}
