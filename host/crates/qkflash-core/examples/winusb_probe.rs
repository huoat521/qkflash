use qkflash_core::{ChipDatabase, ProgrammerClient, default_transport};
use std::env;

fn main() {
    let mut arguments = env::args().skip(1);
    let target_mv = arguments.next().map(|value| {
        value
            .parse::<u32>()
            .expect("target voltage must be millivolts")
    });
    let model = arguments.next();
    let preferred_width = arguments
        .next()
        .map(|value| value.parse::<u8>().expect("bus width must be 1 or 4"))
        .unwrap_or(4);
    let maximum_frequency_khz = arguments
        .next()
        .map(|value| value.parse::<u32>().expect("frequency must be in kHz"))
        .unwrap_or(50_000);
    let action = arguments.next();
    let mut programmer = ProgrammerClient::new(default_transport());
    match programmer.connect() {
        Ok(snapshot) => {
            println!("connect=ok");
            println!("firmware_version={}", snapshot.firmware_version);
            println!("active_slot={}", snapshot.active_slot);
            println!(
                "capability_bits=0x{:08X}",
                programmer.capabilities.capability_bits
            );
            println!(
                "profile_version={}",
                programmer.capabilities.profile_version
            );
            println!("max_payload={}", programmer.capabilities.max_payload);
            println!("max_qspi_khz={}", programmer.capabilities.max_qspi_khz);
            print_target_state(&mut programmer, "initial");
            if let Some(millivolts) = target_mv {
                match programmer.target_enable(true, millivolts) {
                    Ok(()) => println!("target_enable=ok expected_mv={millivolts}"),
                    Err(error) => {
                        println!("target_enable=error expected_mv={millivolts}");
                        println!("target_error={error}");
                        println!("target_error_debug={error:?}");
                    }
                }
                print_target_state(&mut programmer, "after_enable");
            }
            if let Some(model) = model {
                let database = ChipDatabase::embedded().expect("embedded chip database is invalid");
                let chip = database.by_name(&model).expect("chip model was not found");
                match programmer.configure_chip(
                    &chip,
                    true,
                    maximum_frequency_khz,
                    preferred_width,
                    3,
                ) {
                    Ok(id) => {
                        println!("configure_chip=ok model={}", chip.name);
                        println!("jedec_id={}", hex::encode_upper(id));
                        println!("clock_khz={}", programmer.snapshot.current_clock_khz);
                        println!("read_width={}", programmer.snapshot.read_width);
                        println!("program_width={}", programmer.snapshot.program_width);
                        if action.as_deref() == Some("scan") {
                            match programmer.scan_bad_blocks() {
                                Ok(blocks) => println!("bad_blocks={blocks:?}"),
                                Err(error) => println!("scan_bad_blocks_error={error}"),
                            }
                        }
                    }
                    Err(error) => {
                        println!("configure_chip=error model={}", chip.name);
                        println!("configure_error={error}");
                        println!("configure_error_debug={error:?}");
                    }
                }
            }
            let _ = programmer.target_enable(false, 0);
            programmer.disconnect();
        }
        Err(error) => {
            eprintln!("connect=error");
            eprintln!("error={error}");
            eprintln!("debug={error:?}");
            std::process::exit(1);
        }
    }
}

fn print_target_state(programmer: &mut ProgrammerClient, label: &str) {
    match programmer.refresh_target_state() {
        Ok(state) => {
            println!("{label}_target_enabled={}", state.target_enabled);
            println!("{label}_selected_mv={}", state.selected_voltage_mv);
            println!("{label}_measured_mv={}", state.measured_voltage_mv);
        }
        Err(error) => println!("{label}_target_state_error={error}"),
    }
}
