//! 2.4 GHz receiver (3554:FA09) transport, as OemDrv's `CDev3632` drives it.
//!
//! Frames are 20-byte output/input reports on report ID 0x13:
//! `[0x13, cmd, total, index, flags << 4 | len, payload[14], sum(bytes 0..19)]`.
//! Reads send one empty frame and collect `total` reply chunks. Writes send
//! 14-byte chunks and wait for each chunk's acknowledgement.

use std::{
    thread,
    time::{Duration, Instant},
};

use hidapi::HidDevice;

use crate::Error;

const REPORT_ID: u8 = 0x13;
const CHUNK: usize = 14;
/// The radio drops a few percent of frames, sometimes several in a row.
const ATTEMPTS: usize = 5;

fn frame(cmd: u8, total: u8, index: u8, len: u8, payload: &[u8]) -> [u8; 20] {
    let mut frame = [0; 20];
    frame[..5].copy_from_slice(&[REPORT_ID, cmd, total, index, len]);
    frame[5..5 + payload.len()].copy_from_slice(payload);
    frame[19] = frame_sum(&frame);
    frame
}

/// Drop queued input, such as earlier replies and link-status (0x0a) frames.
fn drain(hid: &HidDevice) -> Result<(), Error> {
    let mut frame = [0; 20];
    while hid.read_timeout(&mut frame, 0)? > 0 {}
    Ok(())
}

/// Next intact reply that `wanted` accepts within a second, skipping unrelated frames:
/// link status (0x0a) and stale replies from earlier transactions arrive in bursts.
fn reply(hid: &HidDevice, wanted: impl Fn(&[u8; 20]) -> bool) -> Result<[u8; 20], Error> {
    let deadline = Instant::now() + Duration::from_secs(1);
    while let Some(left) = deadline.checked_duration_since(Instant::now()) {
        let mut buffer = [0; 20];
        let length = hid.read_timeout(&mut buffer, left.as_millis().max(1) as i32)?;
        if length == 0 {
            break;
        }
        if buffer[0] == 0xff {
            return Err("The receiver reported an error.".into());
        }
        if length != 20 || buffer[0] != REPORT_ID || !wanted(&buffer) {
            continue;
        }
        // OemDrv trusts replies blindly; the sum is checked only on frames we act on.
        if frame_sum(&buffer) != buffer[19] {
            return Err("The receiver sent a corrupt frame.".into());
        }
        return Ok(buffer);
    }
    Err("The receiver did not answer. Press a key to wake the keyboard and retry.".into())
}

fn frame_sum(frame: &[u8; 20]) -> u8 {
    frame[..19]
        .iter()
        .fold(0, |sum, byte| sum.wrapping_add(*byte))
}

/// Reads `cmd`'s reply into `out`; returns how many bytes the keyboard sent.
/// Reads are side-effect free, so a request or reply lost over the radio is simply re-sent.
pub fn read(hid: &HidDevice, cmd: u8, flags: u8, out: &mut [u8]) -> Result<usize, Error> {
    retry(|| {
        drain(hid)?;
        hid.write(&frame(cmd, 1, 0, flags << 4, &[]))?;
        gather(cmd, out, || reply(hid, |frame| frame[1] & 0x7f == cmd))
    })
}

/// Reassembles reply chunks. Chunks out of sequence are stale replies and are skipped;
/// a fresh chunk 0 restarts the reply. Malformed or oversized replies are rejected.
fn gather(
    cmd: u8,
    out: &mut [u8],
    mut next: impl FnMut() -> Result<[u8; 20], Error>,
) -> Result<usize, Error> {
    let corrupt = || Error::from(format!("Corrupt receiver reply for command {cmd:#04x}."));
    let (mut length, mut index, mut total) = (0, 0, None);
    loop {
        let frame = next()?;
        if frame[3] == 0 {
            (length, index, total) = (0, 0, None);
        } else if frame[3] != index {
            continue;
        }
        let part = usize::from(frame[4] & 0xf);
        let count = frame[2] & 0x7f;
        if frame[1] & 0x80 != 0
            || frame[2] & 0x80 != 0
            || count == 0
            || *total.get_or_insert(count) != count
            || part > CHUNK
            || length + part > out.len()
        {
            return Err(corrupt());
        }
        out[length..length + part].copy_from_slice(&frame[5..5 + part]);
        length += part;
        index += 1;
        if index == count {
            return Ok(length);
        }
    }
}

pub fn write(hid: &HidDevice, cmd: u8, flags: u8, data: &[u8]) -> Result<(), Error> {
    let total = u8::try_from(data.len().div_ceil(CHUNK))?;
    // A lost chunk or ack restarts the whole command: the keyboard won't re-ack a chunk it
    // already took, but a fresh chunk 0 starts over. Callers verify by readback.
    retry(|| {
        drain(hid)?;
        for (index, part) in data.chunks(CHUNK).enumerate() {
            thread::sleep(Duration::from_millis(15));
            hid.write(&frame(
                cmd,
                total,
                index as u8,
                flags << 4 | part.len() as u8,
                part,
            ))?;
            let ack = |frame: &[u8; 20]| frame[1] == cmd && usize::from(frame[3]) == index;
            if reply(hid, ack)?[2] & 0x80 != 0 {
                return Err(
                    format!("The receiver rejected chunk {index} of command {cmd:#04x}.").into(),
                );
            }
        }
        Ok(())
    })
}

fn retry<T>(mut attempt: impl FnMut() -> Result<T, Error>) -> Result<T, Error> {
    let mut result = attempt();
    for _ in 1..ATTEMPTS {
        if result.is_ok() {
            break;
        }
        result = attempt();
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_matches_captured_receiver_packet() {
        // Captured link-status frame; its last byte is the sum of the first 19.
        let captured = [
            0x13, 0x0a, 1, 0, 4, 5, 0x62, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0x8a,
        ];
        assert_eq!(frame(0x0a, 1, 0, 4, &[5, 0x62, 1, 0]), captured);
    }

    fn chunk(total: u8, index: u8, len: u8) -> Result<[u8; 20], Error> {
        Ok(frame(
            0x41,
            total,
            index,
            len,
            &[index; 14][..usize::from(len).min(CHUNK)],
        ))
    }

    fn run(frames: Vec<Result<[u8; 20], Error>>, out: &mut [u8]) -> Result<usize, Error> {
        let mut frames = frames.into_iter();
        gather(0x41, out, || frames.next().unwrap_or(Err("timeout".into())))
    }

    #[test]
    fn gather_accepts_exact_reply_and_rejects_bad_ones() {
        let mut out = [0; 16];
        assert_eq!(
            run(vec![chunk(2, 0, 14), chunk(2, 1, 2)], &mut out).ok(),
            Some(16)
        );
        assert_eq!(out[13..], [0, 1, 1]);
        // Stale tail of an earlier reply, then a stale reply cut short by a fresh one.
        let stale = vec![
            chunk(3, 2, 1),
            chunk(2, 0, 14),
            chunk(2, 0, 14),
            chunk(2, 1, 2),
        ];
        assert_eq!(run(stale, &mut out).ok(), Some(16));
        let bad = [
            vec![chunk(3, 0, 14), chunk(3, 1, 2), chunk(3, 2, 1)], // more than fits
            vec![chunk(2, 0, 15)],                                 // chunk longer than 14
            vec![chunk(2, 1, 14)],                                 // never starts
            vec![chunk(2, 0, 14), chunk(3, 1, 2)],                 // total changed
            vec![chunk(0, 0, 0)],                                  // no chunks
            vec![chunk(0x82, 0, 14)],                              // error flag
        ];
        for frames in bad {
            assert!(run(frames, &mut out).is_err());
        }
    }
}
