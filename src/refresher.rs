use std::{
    sync::{
        Arc, Condvar, Mutex,
        atomic::{AtomicUsize, Ordering},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use crate::{Layer, Rect, brush::join};

/**************************************************************************************************/

/// Between two requests. Without it there would be one for each of the 480 samples per second.
const PAUSE: Duration = Duration::from_millis(5);

/**************************************************************************************************/

/// Refreshes the display on a thread of its own, as some requests take long.
pub struct Refresher {
    shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
}

/**************************************************************************************************/

impl Refresher {
    pub fn new(layer: Arc<Layer>) -> Self {
        let shared = Arc::new(Shared::default());

        let thread = thread::spawn({
            let shared = shared.clone();
            move || shared.run(&layer)
        });

        Self { shared, thread: Some(thread) }
    }

    /// How many requests the driver has refused.
    pub fn failures(&self) -> usize { self.shared.failures.load(Ordering::Relaxed) }

    /// Refreshes an area soon, together with others that are waiting.
    pub fn push(&self, area: Rect) {
        let mut queue = self.shared.queue.lock().unwrap();
        queue.area = join(queue.area, Some(area));
        self.shared.wake.notify_one();
    }
}

impl Drop for Refresher {
    /// Finishes what is waiting.
    fn drop(&mut self) {
        self.shared.queue.lock().unwrap().is_closed = true;
        self.shared.wake.notify_one();

        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/**************************************************************************************************/

#[derive(Default)]
struct Queue {
    area: Option<Rect>,
    is_closed: bool,
}

/**************************************************************************************************/

#[derive(Default)]
struct Shared {
    queue: Mutex<Queue>,
    wake: Condvar,
    failures: AtomicUsize,
}

/**************************************************************************************************/

impl Shared {
    fn run(&self, layer: &Layer) {
        let mut last: Option<Instant> = None;

        loop {
            let is_idle = |queue: &mut Queue| queue.area.is_none() && !queue.is_closed;
            drop(self.wake.wait_while(self.queue.lock().unwrap(), is_idle).unwrap());

            // More may come in meanwhile.
            if let Some(last) = last {
                thread::sleep(PAUSE.saturating_sub(last.elapsed()));
            }

            // Nothing is left only once it is closed.
            let Some(area) = self.queue.lock().unwrap().area.take() else { return };

            if layer.refresh(area).is_err() {
                self.failures.fetch_add(1, Ordering::Relaxed);
            }

            last = Some(Instant::now());
        }
    }
}

/**************************************************************************************************/
