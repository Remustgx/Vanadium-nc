//! The board itself, over USB HID, and a fake one that runs the slices in real time.

use super::*;
use std::collections::VecDeque;
use std::io;
use std::time::{Duration, Instant};

const VID: u16 = 0xa720;
const PID: u16 = 0xf803;

pub trait Board: Send {
    fn write(&mut self, f: &Frame) -> io::Result<()>;
    /// A status report, or None after `ms`.
    fn read(&mut self, ms: u64) -> io::Result<Option<Report>>;
}

/// Runs `f` on the thread kept for the USB search. On macOS hidapi runs the event loop of
/// the thread that calls it: from the interface, the window gets an event inside another
/// one and the program aborts at the start. Always the same thread, that never ends: the
/// HID manager stays tied to its loop.
#[cfg(target_os = "macos")]
fn hid<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> Option<T> {
    use std::sync::{mpsc, Mutex, OnceLock};
    type Job = Box<dyn FnOnce() + Send>;
    static JOBS: OnceLock<Mutex<mpsc::Sender<Job>>> = OnceLock::new();
    let jobs = JOBS.get_or_init(|| {
        let (tx, rx) = mpsc::channel::<Job>();
        std::thread::spawn(move || rx.into_iter().for_each(|j| j()));
        Mutex::new(tx)
    });
    let (tx, rx) = mpsc::channel();
    jobs.lock()
        .ok()?
        .send(Box::new(move || {
            let _ = tx.send(f());
        }))
        .ok()?;
    rx.recv().ok()
}

#[cfg(not(target_os = "macos"))]
fn hid<T>(f: impl FnOnce() -> T) -> Option<T> {
    Some(f())
}

/// True when such a board is plugged in.
pub fn present() -> bool {
    hid(|| {
        hidapi::HidApi::new().is_ok_and(|a| {
            a.device_list()
                .any(|d| d.vendor_id() == VID && d.product_id() == PID)
        })
    })
    .unwrap_or(false)
}

pub struct Usb(hidapi::HidDevice);

impl Usb {
    pub fn open() -> Result<Self, String> {
        hid(Self::find).unwrap_or_else(|| Err("USB".into()))
    }

    fn find() -> Result<Self, String> {
        let a = hidapi::HidApi::new().map_err(|e| e.to_string())?;
        let d = a
            .device_list()
            .find(|d| d.vendor_id() == VID && d.product_id() == PID)
            .ok_or_else(|| {
                crate::t!(
                    "Carte Mach3 USB (a720:f803) pas trouvée",
                    "Mach3 USB board (a720:f803) not found"
                )
            })?;
        // same text as a serial port: refused by Linux, `port_access` offers to allow it
        let path = d.path().to_string_lossy().to_string();
        d.open_device(&a)
            .map(Self)
            .map_err(|e| format!("Impossible d'ouvrir {path} : {e}"))
    }
}

impl Board for Usb {
    fn write(&mut self, f: &Frame) -> io::Result<()> {
        let n = frame_len(f);
        match self.0.write(&f[..n]) {
            Ok(w) if w >= n => Ok(()),
            Ok(w) => Err(io::Error::other(format!("USB: {w}/{n}"))),
            Err(e) => Err(io::Error::other(e)),
        }
    }

    fn read(&mut self, ms: u64) -> io::Result<Option<Report>> {
        let mut b = [0; 64];
        let n = self
            .0
            .read_timeout(&mut b, ms as i32)
            .map_err(io::Error::other)?;
        Ok(Report::parse(&b[..n]))
    }
}

/// Fake board: same states, and the same slowness (5.02 ms per slice) as the real one.
/// The switches are on a machine whose homes are reached at `home`.
pub struct Fake {
    st: Report,
    buf: VecDeque<([i32; AXES], u8)>,
    next: Instant,
    report: Instant,
    /// Real position of the machine (steps): the counters can be changed, not this.
    pub real: [i64; AXES],
    pub home: [i64; AXES],
    /// The probe touches at this Z or lower.
    pub touch_z: i64,
    /// Homes reached going down on these axes (bits).
    neg: u8,
    axis: usize,
    pins: [u8; 10],
    pub outputs: u8,
    pub log: Vec<Frame>,
    /// Slices run, with the state of the board (tests).
    pub ran: Vec<[i32; AXES]>,
    pub underruns: u32,
    starved: bool,
    pub estop: bool,
    pub unplugged: bool,
    /// Firmware measured by BreakoutCNC: SetPositions is ignored, the reset of the e-stop puts
    /// the counters at 0. False: the one of GRBL2MACH, that takes them.
    pub own_count: bool,
}

const REPORT: Duration = Duration::from_millis(50);
const SLICE: Duration = Duration::from_micros(5020);

impl Fake {
    pub fn new(p: &Profile) -> Self {
        let now = Instant::now();
        let spm = p.axes(100);
        // homes 60 mm (or half the travel) away from the start
        let far = |k: usize| (p.get(130 + k as u32) / 2.0).min(60.0) * spm[k];
        let neg = p.get(23) as u8;
        Self {
            st: Report::default(),
            buf: VecDeque::new(),
            next: now,
            report: now,
            real: [0; AXES],
            home: std::array::from_fn(|k| {
                let f = far(k) as i64;
                if neg >> k & 1 == 1 {
                    -f
                } else {
                    f
                }
            }),
            touch_z: (-8.0 * spm[2]) as i64,
            neg,
            axis: 0,
            pins: [0; 10],
            outputs: 0,
            log: Vec::new(),
            ran: Vec::new(),
            underruns: 0,
            starved: false,
            estop: false,
            unplugged: false,
            own_count: false,
        }
    }

    fn at_home(&self, k: usize) -> bool {
        if self.neg >> k & 1 == 1 {
            self.real[k] <= self.home[k]
        } else {
            self.real[k] >= self.home[k]
        }
    }

    /// Raw inputs, with the polarity of the last Configure.
    fn inputs(&self) -> u16 {
        let mut raw = 0u16;
        let mut put = |pin: u8, low: bool, on: bool| {
            if pin > 0 && low {
                raw |= 1 << (pin - 1);
            }
            if pin > 0 && on {
                raw ^= 1 << (pin - 1);
            }
        };
        let p = &self.pins;
        for k in 0..AXES {
            let pin = p[2 * k + 1] & 15;
            // several axes may share one input
            let shared = (0..AXES)
                .filter(|&j| p[2 * j + 1] & 15 == pin)
                .any(|j| self.at_home(j));
            if (0..k).all(|j| p[2 * j + 1] & 15 != pin) {
                put(pin, p[2 * k + 1] & 0x40 != 0, shared);
            }
        }
        put(p[8] & 15, p[9] & 0x10 != 0, self.real[2] <= self.touch_z);
        put(p[8] >> 4, p[9] & 0x20 != 0, self.estop);
        raw
    }

    fn run(&mut self, now: Instant) {
        if self.estop && self.pins[8] >> 4 > 0 {
            self.st.state = ST_ESTOP;
            self.buf.clear();
        }
        while self.next <= now {
            self.next += SLICE;
            let moving = matches!(self.st.state, 2 | 4 | 5 | 6 | 7);
            let Some((d, out)) = self.buf.pop_front().filter(|_| moving) else {
                self.starved = moving;
                if self.st.state == 7 {
                    self.st.state = ST_READY;
                }
                continue;
            };
            self.outputs = out;
            self.ran.push(d);
            // step by step while a switch may stop the run
            let watch = matches!(self.st.state, 4 | 5);
            let n = if watch {
                d.iter().map(|v| v.unsigned_abs()).max().unwrap_or(0).max(1)
            } else {
                1
            };
            for i in 1..=n as i64 {
                for k in 0..AXES {
                    let v = d[k] as i64;
                    let s = v * i / n as i64 - v * (i - 1) / n as i64;
                    self.real[k] += s;
                    self.st.live[k] += s as i32;
                }
                let hit = match self.st.state {
                    4 => self.at_home(self.axis),
                    5 => self.real[2] <= self.touch_z,
                    _ => false,
                };
                if hit {
                    if self.st.state == 5 {
                        self.st.latch = self.st.live;
                    }
                    self.st.state = ST_READY;
                    self.buf.clear();
                    break;
                }
            }
        }
    }
}

impl Board for Fake {
    fn write(&mut self, f: &Frame) -> io::Result<()> {
        if self.unplugged {
            return Err(io::Error::other("unplugged"));
        }
        let now = Instant::now();
        self.run(now);
        self.log.push(*f);
        let seq = u16::from_le_bytes([f[3], f[4]]);
        assert!(
            self.log.len() == 1 || seq == self.st.ack.wrapping_add(1),
            "sequence {seq} after {}",
            self.st.ack
        );
        self.st.ack = seq;
        let st = &mut self.st;
        match f[1] {
            1 => {
                st.state = ST_ESTOP;
                self.buf.clear();
            }
            2 if !self.estop => {
                st.state = ST_READY;
                if self.own_count {
                    st.live = [0; AXES];
                }
            }
            3 => self.outputs = f[5],
            4 | 5 => {
                if f[1] == 4 && st.state == ST_READY {
                    st.state = 6;
                    self.next = now + SLICE;
                    self.starved = false;
                }
                // the real board ignores the slices of a run it has stopped
                if matches!(st.state, 2 | 4 | 5 | 6) {
                    let g = |i: usize| i32::from_le_bytes([f[i], f[i + 1], f[i + 2], f[i + 3]]);
                    self.underruns += std::mem::take(&mut self.starved) as u32;
                    self.buf
                        .push_back((std::array::from_fn(|k| g(9 + 4 * k)), f[25]));
                }
            }
            6 if matches!(st.state, 2 | 4 | 5 | 6) => st.state = 7,
            8 => {
                self.buf.clear();
                if st.state != ST_ESTOP {
                    st.state = ST_READY;
                }
            }
            9 if !self.own_count => {
                for k in 0..AXES {
                    if f[21] >> k & 1 == 1 {
                        let i = 5 + 4 * k;
                        st.live[k] = i32::from_le_bytes([f[i], f[i + 1], f[i + 2], f[i + 3]]);
                    }
                }
            }
            10 | 12 | 13 if st.state == ST_READY => {
                st.state = match f[1] {
                    10 => 2,
                    12 => 5,
                    _ => 4,
                };
                self.axis = f[5] as usize & 3;
                self.next = now + SLICE;
                self.starved = false;
            }
            15 => self.pins.copy_from_slice(&f[5..15]),
            _ => {}
        }
        Ok(())
    }

    fn read(&mut self, ms: u64) -> io::Result<Option<Report>> {
        if self.unplugged {
            return Err(io::Error::other("unplugged"));
        }
        std::thread::sleep(Duration::from_millis(ms));
        let now = Instant::now();
        self.run(now);
        if now < self.report {
            return Ok(None);
        }
        self.report = now + REPORT;
        let mut r = self.st;
        r.inputs = self.inputs();
        r.flags = if self.estop { 0x20 } else { 0 };
        Ok(Some(r))
    }
}
