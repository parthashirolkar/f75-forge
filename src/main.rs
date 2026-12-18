use f75_forge::{Config, Error, brightness_slot, connect, read_config, write_and_verify};
use std::env;
use std::fs::OpenOptions;
use std::io::Write;
use std::path::PathBuf;
use std::process::ExitCode;

fn brightness_change(mut config: Config) -> Result<Config, &'static str> {
    let offset = brightness_slot(&config)?;
    let effect = config[10];
    let brightness = config[offset];
    config[offset] = if brightness <= 1 {
        brightness + 1
    } else {
        brightness - 1
    };
    println!(
        "Effect {effect} brightness: {brightness} -> {}",
        config[offset]
    );
    Ok(config)
}

fn run() -> Result<(), Error> {
    let mut args = env::args_os().skip(1);
    let usage = if cfg!(target_os = "linux") {
        "usage: f75-probe [--test-brightness] <new-backup.bin>\n       f75-probe --grant-access"
    } else {
        "usage: f75-probe [--test-brightness] <new-backup.bin>"
    };
    let Some(first) = args.next() else {
        return Err(usage.into());
    };
    #[cfg(target_os = "linux")]
    if first == "--grant-access" {
        f75_forge::access::install_rule()?;
        println!(
            "Installed {}. Replug the receiver if it still isn't found.",
            f75_forge::access::RULE_PATH
        );
        return Ok(());
    }
    let test_brightness = first == "--test-brightness";
    let output = if test_brightness {
        args.next().ok_or(usage)?
    } else {
        first
    };
    if args.next().is_some() {
        return Err(usage.into());
    }
    let output = PathBuf::from(output);

    let (device, config) = connect(|message| eprintln!("{message}"))?;
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&output)
        .map_err(|error| format!("could not create {} ({error})", output.display()))?;
    file.write_all(&config)?;
    file.sync_all()?;
    println!("Saved {} bytes to {}", config.len(), output.display());
    if test_brightness {
        let changed = brightness_change(config)?;
        let test_result = write_and_verify(&device, &changed);
        match &test_result {
            Ok(()) => println!("Brightness change verified by full-block readback."),
            Err(error) => eprintln!("Brightness test failed ({error}). Checking original state."),
        }
        // A failed write or readback can still leave the test value on the board.
        if !matches!(read_config(&device), Ok(current) if current == config) {
            write_and_verify(&device, &config).map_err(|error| {
                format!(
                    "could not verify restoration ({error}). Original block: {}",
                    output.display()
                )
            })?;
        }
        println!("Original configuration verified byte for byte.");
        test_result?;
    }
    Ok(())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn brightness_test_edits_only_the_active_effect_slot() {
        let mut original = [0; f75_forge::CONFIG_SIZE];
        original[10] = 11;
        original[78] = 9;
        original[79] = 0x47;
        original[126..].copy_from_slice(&[0x5a, 0xa5]);
        let mut expected = original;
        expected[78] = 8;
        assert_eq!(brightness_change(original), Ok(expected));
        original[9] = 1;
        assert!(brightness_change(original).is_err());
    }
}
