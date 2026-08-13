use qkflash_core::{ChipDatabase, OperationProgress, ProgrammerClient, default_transport};
use std::env;
use std::fs::File;
use std::io::{self, Write};
use std::path::PathBuf;
use std::time::Instant;

const MODEL: &str = "W25N01GV";
const TARGET_MV: u32 = 3_300;
const REQUESTED_KHZ: u32 = 104_000;
// The selected chip profile currently caps W25N01GV at 18 MHz before the
// request reaches firmware. Keep this explicit so benchmark output does not
// confuse the requested clock with the effective profile clock.
const EFFECTIVE_PROFILE_KHZ: u32 = 18_000;

struct BlankCounter {
    bytes: u64,
    non_ff: u64,
    first_non_ff: Option<u64>,
}

impl Write for BlankCounter {
    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        for (index, value) in buffer.iter().enumerate() {
            if *value != 0xFF {
                self.non_ff += 1;
                self.first_non_ff.get_or_insert(self.bytes + index as u64);
            }
        }
        self.bytes += buffer.len() as u64;
        Ok(buffer.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn progress_printer() -> impl FnMut(OperationProgress) {
    let mut next_report = 16 * 1024 * 1024;
    move |progress| {
        if progress.completed >= next_report || progress.completed == progress.total {
            eprintln!(
                "{}: {}/{} MiB, {:.2} MiB/s",
                progress.operation,
                progress.completed / 1024 / 1024,
                progress.total / 1024 / 1024,
                progress.bytes_per_second as f64 / 1024.0 / 1024.0
            );
            next_report = progress.completed.saturating_add(16 * 1024 * 1024);
        }
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let image_path = env::args_os()
        .nth(1)
        .map(PathBuf::from)
        .ok_or("usage: full_chip_benchmark <128-MiB backup image>")?;
    let image_size = File::open(&image_path)?.metadata()?.len();

    let database = ChipDatabase::embedded()?;
    let chip = database.by_name(MODEL).ok_or("chip model was not found")?;
    if image_size != chip.total_size {
        return Err(format!(
            "backup image size is {image_size}, expected {}",
            chip.total_size
        )
        .into());
    }
    let total = u32::try_from(chip.total_size)?;

    let mut programmer = ProgrammerClient::new(default_transport());
    let snapshot = programmer.connect()?;
    println!("firmware={}", snapshot.firmware_version);
    programmer.target_enable(false, 0)?;
    std::thread::sleep(std::time::Duration::from_millis(1_000));
    programmer.target_enable(true, TARGET_MV)?;
    let id = programmer.configure_chip(&chip, true, REQUESTED_KHZ, 4, 3)?;
    println!("jedec_id={}", hex::encode_upper(id));
    println!("requested_clock_khz={REQUESTED_KHZ}");
    println!("effective_profile_clock_khz={EFFECTIVE_PROFILE_KHZ}");
    println!("read_width={}", programmer.snapshot.read_width);
    println!("program_width={}", programmer.snapshot.program_width);

    let started = Instant::now();
    programmer.erase(0, total)?;
    let erase_seconds = started.elapsed().as_secs_f64();
    println!("erase_seconds={erase_seconds:.3}");

    let mut blank = BlankCounter {
        bytes: 0,
        non_ff: 0,
        first_non_ff: None,
    };
    let started = Instant::now();
    programmer.read_to_writer(0, total, false, &mut blank, progress_printer())?;
    let read_seconds = started.elapsed().as_secs_f64();
    println!("read_seconds={read_seconds:.3}");
    println!("read_mib_per_second={:.3}", 128.0 / read_seconds);
    println!("blank_check_bytes={}", blank.bytes);
    println!("blank_check_non_ff={}", blank.non_ff);
    println!(
        "blank_check_first_non_ff={}",
        blank
            .first_non_ff
            .map(|value| value.to_string())
            .unwrap_or_else(|| "none".into())
    );
    if blank.non_ff != 0 {
        return Err("full-chip erase verification failed".into());
    }

    let mut image = File::open(&image_path)?;
    let started = Instant::now();
    programmer.program_reader(0, &mut image, image_size, false, false, progress_printer())?;
    let write_seconds = started.elapsed().as_secs_f64();
    println!("write_seconds={write_seconds:.3}");
    println!("write_mib_per_second={:.3}", 128.0 / write_seconds);

    let mut image = File::open(&image_path)?;
    let started = Instant::now();
    programmer.verify_reader(0, &mut image, image_size, false, progress_printer())?;
    let verify_seconds = started.elapsed().as_secs_f64();
    println!("verify_seconds={verify_seconds:.3}");
    println!("verify_mib_per_second={:.3}", 128.0 / verify_seconds);

    programmer.release_flash()?;
    programmer.target_enable(false, 0)?;
    programmer.disconnect();
    println!("result=pass");
    Ok(())
}
