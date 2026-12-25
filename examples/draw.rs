//! Draws what the pen does for some seconds, or with `test` a line for one second.

use std::{env, io::Result, thread, time::Duration};

use supernote_ink::{Ink, Pen, Sample, now};

/**************************************************************************************************/

fn draw(seconds: u64) -> Result<()> {
    let mut ink = Ink::open()?;
    let mut pen = Pen::open()?;
    let mut samples = Vec::new();
    let mut delays = Vec::new();
    let end = now() + Duration::from_secs(seconds);

    while now() < end {
        samples.clear();
        pen.read(Duration::from_millis(100), &mut samples)?;
        ink.draw(&samples);
        let now = now();
        let touching = samples.iter().filter(|sample| sample.is_touching);
        delays.extend(touching.map(|sample| now.saturating_sub(sample.time)));
    }

    delays.sort();
    let (count, failures) = (delays.len(), ink.failures());
    println!(
        "{count} samples, {failures} failed requests, {} pixels left",
        ink.clear()
    );

    if let Some(last) = count.checked_sub(1) {
        let [median, most] = [last / 2, last * 9 / 10].map(|at| delays[at]);
        println!("from the pen to the layer: median {median:?}, 90% {most:?}");
    }

    Ok(())
}

fn test() -> Result<()> {
    let mut ink = Ink::open()?;
    let start = Sample {
        x: 836,
        y: 702,
        is_touching: true,
        ..Sample::default()
    };
    ink.draw(&[start, Sample { x: 1036, pressure: 1.0, ..start }]);
    thread::sleep(Duration::from_secs(1));
    println!(
        "{} failed requests, {} pixels left",
        ink.failures(),
        ink.clear()
    );

    Ok(())
}

/**************************************************************************************************/

fn main() -> Result<()> {
    match env::args().nth(1).as_deref() {
        Some("test") => test(),
        seconds => draw(seconds.and_then(|seconds| seconds.parse().ok()).unwrap_or(30)),
    }
}

/**************************************************************************************************/
