use f75_probe::{Error, connect, macros, read_keymap, write_keymap};
use f75_probe::{lighting, write_and_verify};

#[test]
#[ignore = "writes and restores wired F75 lighting"]
fn lighting_round_trip() -> Result<(), Error> {
    let (device, original) = connect(|message| eprintln!("{message}"))?;
    assert!(device.wired(), "connect the F75 by cable for this test");
    let palette = lighting::read_palette(&device)?;
    let backup = std::env::temp_dir().join(format!("f75-lighting-{}", std::process::id()));
    std::fs::create_dir(&backup)?;
    std::fs::write(backup.join("config.bin"), original)?;
    std::fs::write(backup.join("palette.bin"), palette)?;
    eprintln!("Original lighting backed up in {}", backup.display());

    let effect = lighting::EFFECTS[0];
    let mut changed = original;
    let mut colors = palette;
    lighting::select(&mut changed, effect);
    lighting::set_parameters(&mut changed, effect, 6, 2, 0);
    lighting::set_color(&mut colors, effect, 0, [54, 211, 173]);
    let result = lighting::write_palette(&device, &colors)
        .and_then(|()| write_and_verify(&device, &changed));
    let restored_palette = lighting::write_palette(&device, &palette);
    let restored_config = write_and_verify(&device, &original);
    restored_palette?;
    restored_config?;
    eprintln!("Original effect and palette restored and verified.");
    result?;
    eprintln!("Effect and custom RGB read back successfully.");
    Ok(())
}

#[test]
#[ignore = "writes and restores a wired F75"]
fn wired_round_trip() -> Result<(), Error> {
    let (device, _) = connect(|_| {})?;
    assert!(device.wired(), "connect the F75 by cable for this test");
    let original = read_keymap(&device, true)?;
    let base = read_keymap(&device, false)?;
    let backup = std::env::temp_dir().join(format!("f75-live-{}", std::process::id()));
    std::fs::create_dir(&backup)?;
    std::fs::write(backup.join("fn.bin"), original)?;
    std::fs::write(backup.join("base.bin"), base)?;
    eprintln!("Original data backed up in {}", backup.display());
    let mut changed_base = base;
    // Use a single letter slot and restore it before reporting a write error.
    changed_base[36..40].copy_from_slice(&[0, 0, 0, 5]);
    let result = write_keymap(&device, false, &changed_base);
    write_keymap(&device, false, &base)?;
    result?;
    eprintln!("Base map change and restore verified.");
    let mut remapped = original;
    remapped[36..40].copy_from_slice(&[0, 0, 0, 5]);
    let result = write_keymap(&device, true, &remapped);
    write_keymap(&device, true, &original)?;
    result?;
    eprintln!("Fn map change and restore verified.");
    let store = macros::read(&device)?;
    std::fs::write(backup.join("macros.bin"), store)?;
    eprintln!("Read 4096 bytes of macro storage.");
    let (edited, index) = macros::append(&store, &[4, 5])?;
    let test = macros::write(&device, &edited).and_then(|()| {
        remapped[36..40].copy_from_slice(&[3, 1, 1, index]);
        write_keymap(&device, true, &remapped)
    });
    write_keymap(&device, true, &original)?;
    macros::write(&device, &store)?;
    test?;
    eprintln!("Macro storage and Fn binding change and restore verified.");
    Ok(())
}
