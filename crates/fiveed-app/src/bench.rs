//! The opt-in frame log consumed by scripts/bench.sh. Keep I/O off the
//! rendering path. Wall time aligns frames with the harness, while elapsed
//! times come from a monotonic clock and exclude waiting for Wayland events.
use std::{
    env, fs,
    io::{self, BufWriter, Write},
    path::PathBuf,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

const LIMIT: usize = 262_144;

fn wall_us() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_micros()
}

pub struct Bench {
    start: u128,
    path: PathBuf,
    frames: Vec<(u128, u128, u128)>,
    dropped: usize,
    step: Duration,
}

impl Bench {
    pub fn from_env() -> Option<Self> {
        let path = env::var_os("FIVEED_BENCH").filter(|p| !p.is_empty())?;
        Some(Self {
            start: wall_us(),
            path: path.into(),
            frames: vec![],
            dropped: 0,
            step: Duration::ZERO,
        })
    }
    pub fn step(&mut self, start: Instant) {
        self.step += start.elapsed();
    }
    pub fn presented(&mut self, render: Instant) {
        let elapsed = render.elapsed();
        let step = std::mem::take(&mut self.step);
        if self.frames.len() == LIMIT {
            self.dropped += 1;
        } else {
            self.frames
                .push((wall_us(), step.as_micros(), elapsed.as_micros()));
        }
    }
    pub fn save(&self) -> io::Result<()> {
        let rss = fs::read_to_string("/proc/self/status")?
            .lines()
            .find_map(|line| line.strip_prefix("VmHWM:"))
            .and_then(|field| field.split_whitespace().next())
            .and_then(|value| value.parse::<u64>().ok())
            .ok_or_else(|| io::Error::other("missing VmHWM"))?;
        let mut output = BufWriter::new(fs::File::create_new(&self.path)?);
        self.write(&mut output, rss)?;
        output.flush()
    }
    fn write(&self, out: &mut impl Write, rss: u64) -> io::Result<()> {
        writeln!(out, "# main_us {}", self.start)?;
        writeln!(out, "# peak_rss_kb {rss}")?;
        writeln!(
            out,
            "# frames {} dropped {}",
            self.frames.len(),
            self.dropped
        )?;
        for (wall, step, render) in &self.frames {
            writeln!(out, "{wall}\t{step}\t{render}")?;
        }
        Ok(())
    }
}

#[test]
fn log_uses_the_reference_columns_and_units() {
    let b = Bench {
        start: 2,
        path: PathBuf::new(),
        frames: vec![(1250, 17, 34)],
        dropped: 5,
        step: Duration::ZERO,
    };
    let mut data = vec![];
    b.write(&mut data, 1024).unwrap();
    assert_eq!(
        data,
        b"# main_us 2\n# peak_rss_kb 1024\n# frames 1 dropped 5\n1250\t17\t34\n"
    );
}
