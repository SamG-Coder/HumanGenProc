//! Four interleaved range ANS states for byte planes with skewed frequencies
//! but few long repeated substrings (notably normals and colour differences).
//! A 12-bit table fits in 16 KiB. Each symbol consumes at most one u16.

const SCALE: u32 = 4096;
const START: u32 = 65536;
pub(super) const FLAG: u32 = 1 << 31;

#[cfg(not(target_arch = "wasm32"))]
pub(super) fn pack(src: &[u8], limit: usize) -> Option<Vec<u8>> {
    if limit < 2048 {
        return None;
    }
    let mut count = [0u32; 256];
    for &b in src {
        count[b as usize] += 1;
    }
    // Reserve one slot per represented symbol. Divide the remaining slots
    // by cumulative counts so rounding cannot change the final table size.
    let used = count.iter().filter(|&&n| n != 0).count() as u32;
    if used < 2 {
        return None;
    }
    let mut bounds = [(0, 0); 256];
    let mut dst = Vec::new();
    let mut total = 0u64;
    let mut assigned = 0;
    let mut base = 0;
    for (i, n) in count.into_iter().enumerate() {
        total += n as u64 * (SCALE - used) as u64;
        let slots = (total / src.len() as u64) as u32;
        let freq = slots - assigned + u32::from(n != 0);
        assigned = slots;
        bounds[i] = (base, freq);
        base += freq;
        dst.extend_from_slice(&(freq as u16).to_le_bytes());
    }
    let mut states = [START; 4];
    for (i, &b) in src.iter().enumerate().rev() {
        let (offset, freq) = bounds[b as usize];
        let x = &mut states[i % 4];
        if *x >= freq << 20 {
            dst.extend_from_slice(&(*x as u16).to_le_bytes());
            *x >>= 16;
        }
        *x = (*x / freq) * SCALE + *x % freq + offset;
    }
    for x in states {
        dst.extend_from_slice(&x.to_le_bytes());
    }
    (dst.len() < limit).then_some(dst)
}

fn refill(x: &mut u32, words: &mut &[u8]) -> Result<(), String> {
    if *x < START {
        let (rest, &word) = words
            .split_last_chunk::<2>()
            .ok_or("Truncated capture entropy stream")?;
        *x = (*x << 16) | u16::from_le_bytes(word) as u32;
        *words = rest;
    }
    Ok(())
}

// Four lanes consume at most four little-endian words in reverse.
// Peek once. Each lane advances by 0 or 16 bits, so the last
// shift is at most 48 even when all four need a word.
#[inline]
fn refill_batch(states: &mut [u32; 4], batch: [u8; 8]) -> usize {
    let batch = u64::from_le_bytes(batch);
    let mut bits = 0;
    for x in states {
        let refill = u32::from(*x < START);
        let word = ((batch << bits) >> 48) as u32;
        *x = (*x << (refill * 16)) | (word & 0u32.wrapping_sub(refill));
        bits += refill * 16;
    }
    (bits / 8) as usize
}

pub(super) fn unpack(src: &[u8], dest: &mut [u8]) -> Result<(), String> {
    if src.len() < 528 || !src.len().is_multiple_of(2) {
        return Err("Invalid capture entropy stream".into());
    }
    let (freqs, tail) = src.split_at(512);
    let (data, init) = tail.split_at(tail.len() - 16);
    let mut states = [0; 4];
    for (x, &b) in states.iter_mut().zip(init.as_chunks::<4>().0) {
        *x = u32::from_le_bytes(b);
        if *x < START {
            return Err("Invalid capture entropy state".into());
        }
    }
    let mut table = [0u32; SCALE as usize];
    let mut pos = 0;
    for (symbol, &b) in freqs.as_chunks::<2>().0.iter().enumerate() {
        let freq = u16::from_le_bytes(b) as usize;
        if freq >= table.len() || freq + pos > table.len() {
            return Err("Invalid capture frequency".into());
        }
        for k in 0..freq {
            table[pos + k] = (symbol | freq << 8 | k << 20) as u32;
        }
        pos += freq;
    }
    if pos != table.len() {
        return Err("Incomplete capture frequency table".into());
    }
    // When more than one in ten symbols needs a word, the individual
    // refill branches are costly. Sparse planes favour the scalar path.
    let frequent_refills = data.len() > dest.len() / 5;
    let mut words = data;
    let (chunks, tail) = dest.as_chunks_mut::<4>();
    for out in chunks {
        // Decode four independent states before refilling.
        for j in 0..4 {
            let x = states[j];
            let entry = table[(x % SCALE) as usize];
            out[j] = entry as u8;
            states[j] = (x / SCALE) * ((entry >> 8) & 4095) + (entry >> 20);
        }
        if let (true, Some(&batch)) = (frequent_refills, words.last_chunk::<8>()) {
            let consumed = refill_batch(&mut states, batch);
            words = &words[..words.len() - consumed];
        } else {
            for x in &mut states {
                refill(x, &mut words)?;
            }
        }
    }
    for (b, x) in tail.iter_mut().zip(&mut states) {
        let entry = table[(*x % SCALE) as usize];
        *b = entry as u8;
        *x = (*x / SCALE) * ((entry >> 8) & 4095) + (entry >> 20);
        refill(x, &mut words)?;
    }
    if !words.is_empty() || states != [START; 4] {
        return Err("Invalid capture entropy terminator".into());
    }
    Ok(())
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;

    #[test]
    fn batch_matches_scalar_for_every_refill_mask() {
        let batch = [0x12, 0x34, 0x56, 0x78, 0x9a, 0xbc, 0xde, 0xf0];
        for mask in 0..16 {
            let mut states = std::array::from_fn(|i| {
                if mask & (1 << i) == 0 {
                    START + i as u32
                } else {
                    START - 1 - i as u32
                }
            });
            let mut expected = states;
            let mut words = batch.as_slice();
            for x in &mut expected {
                refill(x, &mut words).unwrap();
            }
            assert_eq!(refill_batch(&mut states, batch), batch.len() - words.len());
            assert_eq!(states, expected);
        }
    }

    #[test]
    fn dense_and_sparse_planes_require_exact_word_count() {
        for alphabet in [2, 64] {
            let raw: Vec<_> = (0..8195).map(|i| (i % alphabet) as u8).collect();
            let mut packed = pack(&raw, raw.len()).unwrap();
            let mut out = vec![0; raw.len()];
            unpack(&packed, &mut out).unwrap();
            assert_eq!(out, raw);

            // Preserve the frequency table and initial states, changing only
            // the number of words available at the end of decoding.
            packed.splice(512..512, [0, 0]);
            assert_eq!(
                unpack(&packed, &mut out).unwrap_err(),
                "Invalid capture entropy terminator"
            );
            packed.drain(512..516);
            assert_eq!(
                unpack(&packed, &mut out).unwrap_err(),
                "Truncated capture entropy stream"
            );
        }
    }
}
