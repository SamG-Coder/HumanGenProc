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
    let mut words = data.as_chunks::<2>().0.iter().rev();
    let (chunks, tail) = dest.as_chunks_mut::<4>();
    for out in chunks {
        // Decode four independent states before refilling.
        for j in 0..4 {
            let x = states[j];
            let entry = table[(x % SCALE) as usize];
            out[j] = entry as u8;
            states[j] = (x / SCALE) * ((entry >> 8) & 4095) + (entry >> 20);
        }
        for x in &mut states {
            if *x < START {
                let word = words.next().ok_or("Truncated capture entropy stream")?;
                *x = (*x << 16) | u16::from_le_bytes(*word) as u32;
            }
        }
    }
    for (b, x) in tail.iter_mut().zip(&mut states) {
        let entry = table[(*x % SCALE) as usize];
        *b = entry as u8;
        *x = (*x / SCALE) * ((entry >> 8) & 4095) + (entry >> 20);
        if *x < START {
            let word = words.next().ok_or("Truncated capture entropy stream")?;
            *x = (*x << 16) | u16::from_le_bytes(*word) as u32;
        }
    }
    if words.len() != 0 || states != [START; 4] {
        return Err("Invalid capture entropy terminator".into());
    }
    Ok(())
}
