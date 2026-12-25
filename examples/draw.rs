//! Draws what the pen does for some seconds, or with `test` a line for one second.

use std::{
    env,
    io::{Error, Result},
    sync::Arc,
    thread,
    time::Duration,
};

use supernote_ink::{Dot, Ink, Layer, Pen, Refresher, now};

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

/// Asks the panel, as nobody may be looking.
fn test() -> Result<()> {
    let layer = Arc::new(Layer::open()?);
    let refresher = Refresher::new(layer.clone());
    let mut line = Vec::new();

    // Only what the page does not have already.
    let (start, end) = (
        Dot { x: 836, y: 702, width: 3 },
        Dot { x: 1036, y: 702, width: 8 },
    );

    let area = start.draw_to(end, |x, y| {
        if !layer.is_page_dark(x, y) && layer.fill(x, y) {
            line.push((x, y));
        }
    });

    let area = area.ok_or_else(|| Error::other("the line is outside the panel"))?;
    let count = || line.iter().filter(|&&(x, y)| layer.is_shown(x, y)).count();
    refresher.push(area, []);
    thread::sleep(Duration::from_secs(1));
    let drawn = count();

    for &(x, y) in &line {
        layer.erase(x, y);
    }

    refresher.push(area, line.iter().copied());
    thread::sleep(Duration::from_millis(500));
    let (total, left, failures) = (line.len(), count(), refresher.failures());
    println!("the panel showed {drawn} of {total} pixels, then {left}; {failures} failed requests");

    if drawn == total && left == 0 && failures == 0 {
        Ok(())
    } else {
        Err(Error::other("failed"))
    }
}

/**************************************************************************************************/

fn main() -> Result<()> {
    match env::args().nth(1).as_deref() {
        Some("test") => test(),
        seconds => draw(seconds.and_then(|seconds| seconds.parse().ok()).unwrap_or(30)),
    }
}

/**************************************************************************************************/
