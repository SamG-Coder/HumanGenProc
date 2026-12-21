//! The extension follows the unmodified original recording. Each range
//! indexes a page-local run of Blender weight rows, including seam copies.
use super::Page;
use std::collections::BTreeMap;

const BASE: usize = 8_497_604;
const SIZE: usize = 23_931_328;
const SHA: &str = "9954e29aeb9234024285f4c69a0c48b3a9206bbd4bde91034bb687d3b8e75801";
const TAG: u32 = 1 << 29;

#[derive(Default)]
pub(crate) struct Muscles(BTreeMap<[u32; 4], u32>);

impl Muscles {
    pub(crate) fn unpack(bytes: &[u8], table: &mut Vec<u8>) -> Result<Self, String> {
        use sha2::{Digest, Sha256};
        if bytes.len() != 13_473_725
            || format!("{:x}", Sha256::digest(bytes)) != SHA
            || bytes[BASE..BASE + 4] != (SIZE as u32).to_le_bytes()
        {
            return Err("Unrecognised muscle recording".into());
        }
        let data =
            miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(&bytes[BASE + 4..], SIZE)
                .map_err(|_| "Invalid muscle weights")?;
        if data.len() != SIZE {
            return Err("Incomplete muscle weights".into());
        }
        let word = |i: usize| u32::from_le_bytes(data[i * 4..i * 4 + 4].try_into().unwrap());
        let offset = table.len() as u32 / 4;
        let mut pages = Self::default();
        let mut i = 1;
        for _ in 0..word(0) {
            let key = std::array::from_fn(|k| word(i + k));
            i += 4;
            if pages.0.insert(key, TAG | (offset + i as u32)).is_some() {
                return Err("Duplicate muscle page".into());
            }
            i += 1 + 4 * word(i) as usize;
        }
        table[12 * 4..13 * 4].copy_from_slice(&(offset + i as u32).to_le_bytes());
        table.extend_from_slice(&data);
        Ok(pages)
    }

    pub(crate) fn binding(&self, page: &Page) -> Option<u32> {
        let slice = page.baked.as_ref()?;
        self.0
            .get(&[
                page.bit.trailing_zeros(),
                slice.first_index,
                page.count,
                u32::from(slice.full),
            ])
            .copied()
    }
}
