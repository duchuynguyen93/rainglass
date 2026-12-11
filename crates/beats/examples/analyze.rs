//! In BPM + 20 nhịp đầu: `cargo run -p beats --example analyze --release -- <file>`.

use std::path::Path;
use std::time::Instant;

fn main() {
    let Some(path) = std::env::args().nth(1) else {
        eprintln!("cách dùng: analyze <file âm thanh>");
        std::process::exit(2);
    };
    let t0 = Instant::now();
    let a = match beats::analyze_file(Path::new(&path)) {
        Ok(a) => a,
        Err(e) => {
            eprintln!("lỗi: {e}");
            std::process::exit(1);
        }
    };
    println!(
        "{path}\nthời lượng {:.1}s   phân tích {:.0} ms   onset {}   nhịp {}",
        a.duration,
        t0.elapsed().as_secs_f64() * 1000.0,
        a.onsets.len(),
        a.beats.len()
    );
    println!("BPM {:.2}", a.bpm);
    for (i, b) in a.beats.iter().take(20).enumerate() {
        println!(
            "{:>2}  t={:>8.3}s  mạnh={:.2}{}",
            i + 1,
            b.t,
            b.strength,
            if b.downbeat { "  *phách 1" } else { "" }
        );
    }
}
