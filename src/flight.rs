use super::*;
use std::{
    sync::{
        Arc,
        atomic::{AtomicU32, Ordering},
    },
    time::Instant,
};

// One animation thread owns the small topmost window. Large Explorer
// bitmaps and icon rescans must never block its next compositor frame.
pub struct Flight {
    toss: Arc<AtomicU32>,
    stop: mpsc::Sender<()>,
    worker: Option<std::thread::JoinHandle<()>>,
}
impl Drop for Flight {
    fn drop(&mut self) {
        let _ = self.stop.send(());
        if let Some(thread) = self.worker.take() {
            let _ = thread.join();
        }
    }
}

impl Flight {
    pub fn set_toss(&self, time: Option<f32>) {
        self.toss
            .store(time.unwrap_or(f32::INFINITY).to_bits(), Ordering::Relaxed);
    }
    pub fn start(screens: &[RECT], epoch: Instant) -> Self {
        let routes = paint::itinerary(screens);
        let (stop, rx) = mpsc::channel();
        let toss = Arc::new(AtomicU32::new(f32::INFINITY.to_bits()));
        let cue = toss.clone();
        let worker = std::thread::spawn(move || unsafe {
            let mut layer = paint::SpriteLayer::default();
            loop {
                let mut msg = MSG::default();
                while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                    if msg.message == WM_QUIT {
                        return;
                    }
                    DispatchMessageW(&msg);
                }
                if rx.try_recv().is_ok() {
                    return;
                }
                let t = epoch.elapsed().as_secs_f32();
                let Some(&route) = routes.iter().find(|r| t < r.start + r.duration) else {
                    return;
                };
                let delta = t - f32::from_bits(cue.load(Ordering::Relaxed));
                if layer
                    .draw(route, t, (-0.52..0.24).contains(&delta))
                    .is_err()
                {
                    return;
                }
                if DwmFlush().is_err() {
                    std::thread::sleep(Duration::from_millis(8));
                }
            }
        });
        Self {
            toss,
            stop,
            worker: Some(worker),
        }
    }
}

// Keep the penguin's layered windows on their own compositor-paced thread.
// Only a route change requires a new worker. Icon scans stay on the UI thread.
pub struct Skating {
    bars: Arc<[RECT]>,
    screens: Vec<RECT>,
    delivery: bool,
    error: Arc<AtomicU32>,
    stop: mpsc::Sender<()>,
    worker: Option<std::thread::JoinHandle<()>>,
}

impl Drop for Skating {
    fn drop(&mut self) {
        let _ = self.stop.send(());
        if let Some(thread) = self.worker.take() {
            let _ = thread.join();
        }
    }
}

impl Skating {
    pub fn matches(&self, bars: &[RECT], screens: &[RECT], delivery: bool) -> bool {
        self.bars.as_ref() == bars
            && self.screens == screens
            && self.delivery == delivery
            && self
                .worker
                .as_ref()
                .is_some_and(|thread| !thread.is_finished())
    }

    pub fn error(&self) -> Option<u32> {
        let code = self.error.load(Ordering::Relaxed);
        (code != 0).then_some(code)
    }

    pub fn start(
        bars: Vec<RECT>,
        screens: &[RECT],
        flight: Option<&Flight>,
        epoch: Instant,
        seed: std::hash::RandomState,
    ) -> Self {
        let first = bars[0];
        let intro = flight.and_then(|_| {
            let i = screens.iter().position(|m| {
                first.left >= m.left
                    && first.right <= m.right
                    && first.top >= m.top
                    && first.bottom <= m.bottom
            })?;
            let leg = paint::itinerary(screens)[i];
            let start = leg.release(first.left as f32 - 274. * leg.scale) + 0.38;
            Some((leg, start + 3.06))
        });
        if let Some(flight) = flight {
            flight.set_toss(intro.map(|(_, toss)| toss));
        }
        let end = paint::intro_end(flight.is_some(), screens);
        let bars: Arc<[RECT]> = bars.into();
        let route = bars.clone();
        let (stop, rx) = mpsc::channel();
        let error = Arc::new(AtomicU32::new(0));
        let status = error.clone();
        let worker = std::thread::spawn(move || unsafe {
            let mut penguin = paint::Penguin::default();
            loop {
                let mut msg = MSG::default();
                while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                    if msg.message == WM_QUIT {
                        return;
                    }
                    DispatchMessageW(&msg);
                }
                if rx.try_recv().is_ok() {
                    return;
                }
                if DwmFlush().is_err() {
                    std::thread::sleep(Duration::from_millis(16));
                }
                let time = epoch.elapsed().as_secs_f64();
                if let Err(err) = penguin.skate(&route, time, &seed, intro, end) {
                    status.store(err.code().0 as u32, Ordering::Relaxed);
                    penguin = paint::Penguin::default();
                    if rx.recv_timeout(Duration::from_millis(250)).is_ok() {
                        return;
                    }
                } else {
                    status.store(0, Ordering::Relaxed);
                }
            }
        });
        Self {
            bars,
            screens: screens.to_vec(),
            delivery: flight.is_some(),
            error,
            stop,
            worker: Some(worker),
        }
    }
}
