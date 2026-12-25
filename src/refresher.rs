use std::{
    collections::VecDeque,
    sync::{
        Arc, Condvar, Mutex, MutexGuard,
        atomic::{AtomicUsize, Ordering},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use crate::{Layer, Rect, brush::join};

/**************************************************************************************************/

/// Between two requests. Without it there would be one for each of the 480 samples per second.
const PAUSE: Duration = Duration::from_millis(5);

/// How long erased pixels have to stay for the driver to repaint them.
const REPAINT_TIME: Duration = Duration::from_millis(20);

/**************************************************************************************************/

type Pixels = Vec<(i32, i32)>;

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

    /// Refreshes an area soon, together with others that are waiting. Takes the pixels in it that were
    /// erased, to empty them afterwards.
    pub fn push(&self, area: Rect, erased: impl IntoIterator<Item = (i32, i32)>) {
        let mut queue = self.shared.queue.lock().unwrap();
        queue.area = join(queue.area, Some(area));
        queue.erased.extend(erased);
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
    erased: Pixels,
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

        // What to empty, and when.
        let mut erased: VecDeque<(Instant, Pixels)> = VecDeque::new();

        loop {
            let queue = self.wait(erased.front().map(|(at, _)| *at));
            let (is_idle, is_closed) = (queue.area.is_none(), queue.is_closed);
            drop(queue);

            while let Some((_, pixels)) = erased.pop_front_if(|(at, _)| *at <= Instant::now()) {
                pixels.into_iter().for_each(|(x, y)| layer.empty(x, y));
            }

            if is_idle {
                if is_closed && erased.is_empty() {
                    return;
                }

                continue;
            }

            // More may come in meanwhile.
            if let Some(last) = last {
                thread::sleep(PAUSE.saturating_sub(last.elapsed()));
            }

            let mut queue = self.queue.lock().unwrap();
            let (area, pixels) = (queue.area.take(), std::mem::take(&mut queue.erased));
            drop(queue);

            if area.is_some_and(|area| layer.refresh(area).is_err()) {
                self.failures.fetch_add(1, Ordering::Relaxed);
            }

            last = Some(Instant::now());

            if !pixels.is_empty() {
                erased.push_back((Instant::now() + REPAINT_TIME, pixels));
            }
        }
    }

    /// Until there is something to refresh, the time has come, or it is closed with nothing to wait for.
    fn wait(&self, until: Option<Instant>) -> MutexGuard<'_, Queue> {
        let queue = self.queue.lock().unwrap();

        let Some(until) = until else {
            let is_idle = |queue: &mut Queue| queue.area.is_none() && !queue.is_closed;
            return self.wake.wait_while(queue, is_idle).unwrap();
        };

        let time = until.saturating_duration_since(Instant::now());
        self.wake
            .wait_timeout_while(queue, time, |queue| queue.area.is_none())
            .unwrap()
            .0
    }
}

/**************************************************************************************************/
