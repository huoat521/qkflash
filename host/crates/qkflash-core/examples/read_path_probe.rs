use qkflash_core::{ChipDatabase, ProgrammerClient, default_transport};
use std::io;
use std::time::{Duration, Instant};

const MODEL: &str = "W25N01GV";
const TARGET_MV: u32 = 3_300;
const TEST_BYTES: u32 = 8 * 1024 * 1024;

fn measure_read(
    programmer: &mut ProgrammerClient,
    chunk: u32,
) -> Result<(f64, f64), Box<dyn std::error::Error>> {
    let started = Instant::now();
    let mut address = 0u32;
    while address < TEST_BYTES {
        let size = chunk.min(TEST_BYTES - address);
        programmer.read_to_writer(address, size, false, &mut io::sink(), |_| {})?;
        address += size;
    }
    let seconds = started.elapsed().as_secs_f64();
    Ok((seconds, TEST_BYTES as f64 / seconds / 1024.0 / 1024.0))
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let database = ChipDatabase::embedded()?;
    let mut chip = database
        .by_name(MODEL)
        .ok_or("chip model was not found")?
        .clone();
    let mut legacy_profile = hex::decode(&chip.profile_hex)?;
    legacy_profile[10..14].copy_from_slice(&50_000u32.to_le_bytes());
    chip.profile_hex = hex::encode(legacy_profile);
    let mut programmer = ProgrammerClient::new(default_transport());
    programmer.connect()?;
    programmer.target_enable(false, 0)?;
    std::thread::sleep(Duration::from_millis(500));
    programmer.target_enable(true, TARGET_MV)?;

    println!("frequency_sweep_bytes={TEST_BYTES}");
    for (requested_khz, actual_khz) in [(18_000, 18_000), (36_000, 36_000), (50_000, 43_200)] {
        programmer.configure_chip(&chip, false, requested_khz, 4, 1)?;
        let (seconds, mib_s) = measure_read(&mut programmer, 32 * 1024)?;
        println!(
            "freq requested_khz={requested_khz} actual_khz={actual_khz} seconds={seconds:.3} mib_s={mib_s:.3}"
        );
    }

    programmer.configure_chip(&chip, false, 50_000, 4, 1)?;
    let iterations = 1_000u32;
    let started = Instant::now();
    for _ in 0..iterations {
        programmer.probe_id()?;
    }
    println!(
        "probe_id iterations={iterations} total_seconds={:.3} average_us={:.1}",
        started.elapsed().as_secs_f64(),
        started.elapsed().as_secs_f64() * 1_000_000.0 / iterations as f64
    );

    println!("chunk_sweep_bytes={TEST_BYTES} actual_khz=43200");
    for chunk in [2, 4, 8, 16, 32].map(|kib| kib * 1024) {
        let (seconds, mib_s) = measure_read(&mut programmer, chunk)?;
        println!("chunk bytes={chunk} seconds={seconds:.3} mib_s={mib_s:.3}");
    }

    programmer.release_flash()?;
    programmer.target_enable(false, 0)?;
    programmer.disconnect();
    Ok(())
}
