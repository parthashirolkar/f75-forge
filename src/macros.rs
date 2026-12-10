use std::{thread, time::Duration};

use crate::{Device, Error, REPORT_ID, REPORT_SIZE, read_report};

// OemDrv's receiver driver can upload macros (0x03) but has no command to read them,
// so append-and-verify only works over the cable.
const WIRED_ONLY: &str = "Macros can only be edited over the USB cable.";

pub type Store = [u8; 4096];

pub fn read(device: &Device) -> Result<Store, Error> {
    if device.dongle {
        return Err(WIRED_ONLY.into());
    }
    let device = &device.hid;
    let mut store = [0; 4096];
    for (chunk, bytes) in store.as_chunks_mut::<512>().0.iter_mut().enumerate() {
        let header = [REPORT_ID, 0x85, 0, 0, 8, chunk as u8, 0, 2];
        let (reply, length) = read_report(device, header)?;
        if length != REPORT_SIZE || !reply.starts_with(&header) {
            return Err(format!("Invalid macro reply for page {chunk} ({length} bytes).").into());
        }
        bytes.copy_from_slice(&reply[8..]);
    }
    Ok(store)
}

pub fn write(device: &Device, store: &Store) -> Result<(), Error> {
    if device.dongle {
        return Err(WIRED_ONLY.into());
    }
    for (chunk, bytes) in store.as_chunks::<512>().0.iter().enumerate() {
        let mut report = [0; REPORT_SIZE];
        report[..8].copy_from_slice(&[REPORT_ID, 5, 0, 0, 8, chunk as u8, 0, 2]);
        report[8..].copy_from_slice(bytes);
        device.hid.send_feature_report(&report)?;
        thread::sleep(Duration::from_millis(30));
    }
    thread::sleep(Duration::from_millis(150));
    if read(device)? != *store {
        return Err("Macro store readback differs from the requested data.".into());
    }
    Ok(())
}

pub fn append(original: &Store, taps: &[u8]) -> Result<(Store, u8), Error> {
    if taps.is_empty() || taps.len() > 32 || taps.iter().any(|&key| !(4..=0x52).contains(&key)) {
        return Err("A macro needs 1 to 32 supported key taps.".into());
    }
    let table_end = usize::from(u16::from_le_bytes([original[0], original[1]]));
    if table_end > 120 || table_end % 4 != 0 {
        return Err("The macro directory is invalid or full.".into());
    }
    let mut records = Vec::new();
    let mut previous_end = table_end;
    for entry in original[..table_end].as_chunks::<4>().0 {
        let start = usize::from(u16::from_le_bytes([entry[0], entry[1]]));
        let length = usize::from(u16::from_le_bytes([entry[2], entry[3]]));
        let record = original
            .get(start..start + length)
            .filter(|record| {
                start >= previous_end
                    && record.first().is_some_and(|&n| {
                        record.len() > usize::from(n) + 1
                            && (record.len() - usize::from(n) - 1) % 4 == 0
                    })
            })
            .ok_or("The existing macro directory could not be validated.")?;
        previous_end = start + length;
        records.push(record.to_vec());
    }

    let index = records.len() as u8;
    let name = format!("Studio {}", index + 1);
    let mut record = vec![(name.len() * 2) as u8];
    record.extend(name.encode_utf16().flat_map(u16::to_le_bytes));
    for &key in taps {
        record.extend([0, 0, 25, key, 0x80, 0, 75, key]);
    }
    records.push(record);

    let mut changed = *original;
    let mut offset = 4 * records.len();
    for (index, record) in records.iter().enumerate() {
        // Some F75 variants reserve bytes 126–127 when writing macro storage.
        if offset < 128 && offset + record.len() > 126 {
            offset = 128;
        }
        let target = changed
            .get_mut(offset..offset + record.len())
            .ok_or("Macro storage is full.")?;
        target.copy_from_slice(record);
        changed[4 * index..4 * index + 2].copy_from_slice(&(offset as u16).to_le_bytes());
        changed[4 * index + 2..4 * index + 4].copy_from_slice(&(record.len() as u16).to_le_bytes());
        offset += record.len();
    }
    // The first record address doubles as the directory length.
    if usize::from(u16::from_le_bytes([changed[0], changed[1]])) != records.len() * 4 {
        return Err("The first macro would overlap reserved storage bytes.".into());
    }
    Ok((changed, index))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn appending_preserves_existing_index_and_encodes_paired_events() {
        let mut store = [0; 4096];
        store[..10].copy_from_slice(&[4, 0, 6, 0, 1, b'A', 0, 0, 25, 4]);
        let (changed, index) = append(&store, &[5]).unwrap();
        assert_eq!(index, 1);
        assert_eq!(&changed[..4], &[8, 0, 6, 0]);
        assert_eq!(&changed[8..14], &store[4..10]);
        let end = 14 + usize::from(u16::from_le_bytes([changed[6], changed[7]]));
        assert_eq!(&changed[end - 8..end], &[0, 0, 25, 5, 0x80, 0, 75, 5]);
        assert!(append(&store, &[]).is_err());
    }
}
