use super::*;

fn prof() -> Profile {
    let mut p = Profile::default();
    for (n, v) in [
        (600, 3.0),
        (601, 3.0),
        (602, 3.0),
        (612, 2.0),
        (613, 1.0),
        (640, 1.0),
        (642, 2.0),
        (110, 6000.0),
        (111, 6000.0),
        (112, 3000.0),
        (120, 500.0),
        (121, 500.0),
        (122, 300.0),
        (25, 3000.0),
        (24, 300.0),
        (20, 1.0),
    ] {
        p.set(n, v).unwrap();
    }
    p.ready = true;
    p
}

thread_local! {
    /// Board of `new`: see `Fake::own_count`.
    static OWN_COUNT: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// The test on both firmwares, together.
fn both(test: fn()) {
    std::thread::scope(|s| {
        for own in [false, true] {
            s.spawn(move || {
                OWN_COUNT.set(own);
                test();
            });
        }
    });
}

fn new(p: Profile) -> Ctl<Fake> {
    let mut c = Ctl::new(Fake::new(&p), p, None);
    c.b.own_count = OWN_COUNT.get();
    c.connect().unwrap();
    text(&mut c);
    c
}

fn text(c: &mut Ctl<Fake>) -> String {
    String::from_utf8(std::mem::take(&mut c.out)).unwrap()
}

fn put(c: &mut Ctl<Fake>, s: &str) {
    s.bytes().for_each(|b| c.byte(b));
}

/// Runs until `ok` says so, 15 s at most.
fn until(c: &mut Ctl<Fake>, ok: impl Fn(&Ctl<Fake>) -> bool) -> String {
    let end = Instant::now() + Duration::from_secs(15);
    while !ok(c) {
        c.step().unwrap();
        assert!(Instant::now() < end, "too long: {}", text(c));
    }
    text(c)
}

fn idle(c: &Ctl<Fake>) -> bool {
    c.lines.is_empty() && !c.owed && !c.busy() && c.at_rest()
}

fn all(c: &mut Ctl<Fake>, s: &str) -> String {
    put(c, s);
    until(c, idle)
}

fn state(c: &mut Ctl<Fake>) -> String {
    text(c);
    c.byte(b'?');
    let t = text(c);
    t[1..t.find('|').unwrap()].to_string()
}

fn mm(c: &Ctl<Fake>) -> [f64; 3] {
    let p = c.mm(c.b_live());
    [p[0], p[1], p[2]]
}

impl Ctl<Fake> {
    fn b_live(&self) -> [i32; AXES] {
        self.st.live
    }
}

fn near(a: [f64; 3], b: [f64; 3]) -> bool {
    (0..3).all(|k| (a[k] - b[k]).abs() < 0.011)
}

/// Homing: alarm before, 0 minus the pull-off after, the same place every time.
#[test]
fn homing_repetable() {
    both(|| {
        for ms in [0.0, 60.0, 500.0] {
            homing_repetable_(ms);
        }
    });
}

fn homing_repetable_(ms: f64) {
    let mut c = new(prof());
    c.p.set(SMOOTH, ms).unwrap();
    assert_eq!(state(&mut c), "Alarm");
    assert!(all(&mut c, "G0X1\n").contains("error:9"));
    assert!(all(&mut c, "$H\n").trim() == "ok");
    assert_eq!(state(&mut c), "Idle");
    assert!(near(mm(&c), [-0.5; 3]), "{:?}", mm(&c));
    let first = c.b.real;
    all(&mut c, "G21G90G0X-20Y-7Z-3\n");
    assert!(near(mm(&c), [-20.0, -7.0, -3.0]));
    all(&mut c, "$H\n");
    for k in 0..3 {
        assert!((c.b.real[k] - first[k]).abs() <= 2, "axis {k}");
    }
    // a switch that never comes
    c.b.home[2] = i64::MAX;
    c.p.set(132, 20.0).unwrap();
    assert!(all(&mut c, "$H\n").contains("ALARM:9"));
    assert_eq!(state(&mut c), "Alarm");
}

/// The board makes exactly the steps of the program, without running dry; the outputs
/// follow the program order.
#[test]
fn programme_complet() {
    let mut c = new(prof());
    all(&mut c, "$X\n");
    let mut g = String::from("G21G90G54\nG10L20P1X0Y0Z0\nS12000M3\nG1F3000\nZ-2\n");
    for i in 0..400 {
        let a = i as f64 * 0.05;
        g += &format!("X{:.3}Y{:.3}\n", 20.0 * a.sin(), 20.0 - 20.0 * a.cos());
    }
    g += "G1X0Y0\nG2X10Y10I5J5F1500\nG0X0Y0\nM5\n";
    let n = c.b.ran.len();
    let t = all(&mut c, &g);
    assert_eq!(t.matches("ok").count(), g.lines().count(), "{t}");
    assert!(near(mm(&c), [0.0, 0.0, -2.0]), "{:?}", mm(&c));
    assert_eq!(c.b.underruns, 0);
    let ran = &c.b.ran[n..];
    assert!(ran.len() > 300);
    // acceleration seen by the motors, along the path: no jump between slices
    let speed = |d: &[i32; AXES]| (0..3).map(|k| (d[k] as f64 / 200.0).powi(2)).sum::<f64>();
    let v: Vec<f64> = ran.iter().map(|d| speed(d).sqrt() / 0.005).collect();
    let worst = v
        .windows(2)
        .map(|w| (w[1] - w[0]).abs())
        .fold(0.0, f64::max);
    // 500 mm/s² for 5 ms, a corner, and one step of rounding (1 mm/s)
    assert!(worst < 8.0, "speed jump of {worst} mm/s");
    // spindle on before the first cutting slice, off at the end, duty 500 / 1000
    let ops: Vec<u8> = c.b.log.iter().map(|f| f[1]).collect();
    let on = c.b.log.iter().position(|f| f[1] == 3 && f[5] == 1).unwrap();
    assert!(!ops[..on].contains(&4));
    assert!(c.b.log.iter().any(|f| f[1] == 14 && f[5..7] == [0xf4, 1]));
    assert_eq!((c.b.outputs, c.pwm), (0, 0));
    // spindle with on / off only: the output switches, no speed is sent
    all(&mut c, "$647=0\n");
    let n = c.b.log.len();
    all(&mut c, "S12000M3\nG1X1F3000\nM5\n");
    let log = &c.b.log[n..];
    assert!(log.iter().any(|f| f[1] == 3 && f[5] == 1));
    assert!(!log.iter().any(|f| f[1] == 14 && f[5..7] != [0, 0]));
}

#[test]
fn palpage_touche_ou_alarme() {
    both(|| {
        for ms in [0.0, 60.0, 500.0] {
            palpage_touche_ou_alarme_(ms);
        }
    });
}

fn palpage_touche_ou_alarme_(ms: f64) {
    let mut c = new(prof());
    c.p.set(SMOOTH, ms).unwrap();
    all(&mut c, "$X\n");
    let t = all(&mut c, "G21G91G38.2Z-15F600\nG90\n");
    let z: f64 = t
        .split(',')
        .nth(2)
        .unwrap()
        .split(':')
        .next()
        .unwrap()
        .parse()
        .unwrap();
    assert!((z + 8.0).abs() < 0.011 && t.contains(":1]"), "{t}");
    assert!((mm(&c)[2] + 8.0).abs() < 0.011);
    // already touching: refused at once
    assert!(all(&mut c, "G91G38.2Z-1F600\n").contains("ALARM:4"));
    let mut c = new(prof());
    c.p.set(SMOOTH, ms).unwrap();
    all(&mut c, "$X\n");
    let t = all(&mut c, "G91G38.3Z-3F900\n");
    assert!(t.contains(":0]") && t.contains("ok"), "{t}");
    assert!(all(&mut c, "G91G38.2Z-2F900\n").contains("ALARM:5"));
}

#[test]
fn hold_reprise_et_reset() {
    both(|| {
        for ms in [0.0, 60.0, 500.0] {
            hold_reprise_et_reset_(ms);
        }
    });
}

fn hold_reprise_et_reset_(ms: f64) {
    let mut c = new(prof());
    c.p.set(SMOOTH, ms).unwrap();
    all(&mut c, "$X\nG21G90\n");
    put(&mut c, "G1X60F3000\n");
    until(&mut c, |c| c.st.live[0] > 2000);
    c.byte(b'!');
    until(&mut c, |c| c.run.is_none());
    assert_eq!(state(&mut c), "Hold:0");
    let at = mm(&c)[0];
    assert!(at > 10.0 && at < 40.0, "{at}");
    c.byte(b'~');
    until(&mut c, idle);
    assert!(near(mm(&c), [60.0, 0.0, 0.0]));
    // reset while moving: stopped at once, alarm 3, position still the one of the board
    put(&mut c, "G1X0\n");
    until(&mut c, |c| c.st.live[0] < 9000);
    c.byte(0x18);
    let t = until(&mut c, |c| c.halting.is_none());
    assert!(t.contains("ALARM:3") && t.contains("Grbl 1.1"), "{t}");
    assert_eq!(state(&mut c), "Alarm");
    assert_eq!(c.cmd.map(i64::from), c.b.real);
}

#[test]
fn jog_annule() {
    both(|| {
        for ms in [0.0, 60.0, 500.0] {
            jog_annule_(ms);
        }
    });
}

fn jog_annule_(ms: f64) {
    let mut c = new(prof());
    c.p.set(SMOOTH, ms).unwrap();
    all(&mut c, "$X\n");
    put(&mut c, "$J=G91G21X200F3000\n");
    until(&mut c, |c| c.st.live[0] > 1000);
    assert_eq!(state(&mut c), "Jog");
    c.byte(0x85);
    until(&mut c, idle);
    let x = mm(&c)[0];
    assert!(x > 5.0 && x < 40.0, "{x}");
    assert_eq!(c.cmd.map(i64::from), c.b.real);
    // the next move starts from there
    all(&mut c, "$J=G91G21X-1F3000\n");
    assert!((mm(&c)[0] - x + 1.0).abs() < 0.011);
}

/// Whatever the board does with its counters, the machine position stays the real one: after
/// the homing, a reset, an emergency stop, a new homing.
#[test]
fn position_gardee_apres_homing_et_reset() {
    both(|| {
        let mut c = new(prof());
        all(&mut c, "$H\n");
        assert!(near(mm(&c), [-0.5; 3]), "homed: {:?}", mm(&c));
        // steps between the machine position and the real one: set by the homing
        let gap = |c: &Ctl<Fake>| -> [i64; AXES] {
            std::array::from_fn(|k| c.b.real[k] - c.st.live[k] as i64)
        };
        let zero = gap(&c);
        let go = |c: &mut Ctl<Fake>, x: f64| {
            let t = all(c, &format!("G21G90G53G0X{x}Y-7Z-3\n"));
            assert_eq!(t.trim(), "ok");
            assert!(near(mm(c), [x, -7.0, -3.0]), "{:?}", mm(c));
            assert_eq!(gap(c), zero, "to X{x}");
        };
        go(&mut c, -20.0);
        // reset at rest: the board stays armed
        c.byte(0x18);
        until(&mut c, |c| c.halting.is_none());
        go(&mut c, -30.0);
        // emergency stop, then armed again by the spindle
        c.b.estop = true;
        until(&mut c, |c| c.alarm && c.halting.is_none());
        assert!(near(mm(&c), [-30.0, -7.0, -3.0]), "{:?}", mm(&c));
        c.b.estop = false;
        for _ in 0..40 {
            c.step().unwrap();
        }
        all(&mut c, "$X\nM3S1000\nM5\n");
        assert!(near(mm(&c), [-30.0, -7.0, -3.0]), "{:?}", mm(&c));
        go(&mut c, -10.0);
        all(&mut c, "$H\n");
        let now = gap(&c);
        assert!(
            (0..3).all(|k| (now[k] - zero[k]).abs() <= 2),
            "{now:?} {zero:?}"
        );
    });
}

/// Counters that never settle: alarm and homing lost, instead of a position made up.
#[test]
fn compteurs_jamais_stables() {
    let mut c = new(prof());
    all(&mut c, "$H\n");
    c.align(c.st.live);
    // a frame the board never takes
    c.align.as_mut().unwrap().seq = c.seq.wrapping_add(1000);
    put(&mut c, "G21G90G53G0X-20\n");
    let real = c.b.real;
    let t = until(&mut c, |c| c.alarm && c.halting.is_none());
    assert!(t.contains("ALARM:91") && !c.homed, "{t}");
    assert_eq!(c.b.real, real);
}

/// Emergency stop input, board that disappears, unknown settings: nothing goes on.
#[test]
fn arret_urgence_et_carte_perdue() {
    both(arret_urgence_et_carte_perdue_);
}

fn arret_urgence_et_carte_perdue_() {
    let mut c = new(prof());
    all(&mut c, "$X\nG21G90\nM3S1000\n");
    put(&mut c, "G1X60F3000\n");
    until(&mut c, |c| c.st.live[0] > 1000);
    c.b.estop = true;
    let t = until(&mut c, |c| c.alarm && c.halting.is_none());
    assert!(t.contains("ALARM:90"), "{t}");
    assert_eq!(c.b.outputs, 0);
    assert!(all(&mut c, "$X\n").contains("error:9"));
    assert!(all(&mut c, "$H\n").contains("error:9"));
    c.b.estop = false;
    for _ in 0..40 {
        c.step().unwrap();
    }
    assert!(all(&mut c, "$X\nG0X0\n").contains("ok"));
    c.b.unplugged = true;
    assert!(c.step().is_err());
    // settings never made: no motion
    let mut c = new(Profile::default());
    assert!(all(&mut c, "G0X1\n").contains("error:9"));
    assert!(all(&mut c, "$100=400\n").contains("ok"));
    all(&mut c, "G21G91G0X1\n");
    assert_eq!(c.b.real[0], 400);
}

#[test]
fn limites_et_refus() {
    let mut c = new(prof());
    all(&mut c, "$H\n");
    assert!(all(&mut c, "$J=G90G53G21X5F1000\n").contains("error:15"));
    let t = all(&mut c, "G21G90G53G0X-5\nG53G0X-400\n");
    assert!(t.contains("ALARM:2"), "{t}");
    // the move before was finished
    assert!((mm(&c)[0] + 5.0).abs() < 0.011);
    all(&mut c, "$X\n");
    let real = c.b.real;
    for (l, e) in [
        ("G1X1", 22),
        ("G1X1X2", 25),
        ("G0G1X1", 21),
        ("G93", 20),
        ("G5X1", 20),
        ("M6T1", 20),
        ("G2X1Y1F100", 35),
        ("G2X10I1F100", 33),
        ("G0X1Q3", 36),
        ("G10L2P1X5Q1", 36),
        ("G4", 28),
        ("GX", 2),
        ("G38.4X1F100", 20),
        ("$100=0", 4),
        ("$99=1", 3),
        ("G0B1", 36),
        ("#1=2", 1),
    ] {
        let t = all(&mut c, &format!("{l}\n"));
        assert_eq!(t.trim(), format!("error:{e}"), "{l}");
    }
    assert_eq!(c.b.real, real);
    assert_eq!(c.origin(0), [0.0; AXES]);
    // M30 leaves the units, turns everything off
    all(&mut c, "M8\n");
    assert_eq!(c.b.outputs, 2);
    all(&mut c, "G20\nM30\n");
    assert!(c.m.inch && c.b.outputs == 0);
}

#[test]
fn pause_attente_et_origines() {
    let mut c = new(prof());
    all(&mut c, "$X\n");
    put(&mut c, "G21G91\nG0X1\nM0\nG0X1\n");
    until(&mut c, |c| c.paused);
    assert_eq!(state(&mut c), "Hold:0");
    assert!((mm(&c)[0] - 1.0).abs() < 0.011);
    c.byte(b'~');
    until(&mut c, idle);
    assert!((mm(&c)[0] - 2.0).abs() < 0.011);
    let t0 = Instant::now();
    all(&mut c, "G4P0.3\n");
    assert!(t0.elapsed() > Duration::from_millis(300));
    all(&mut c, "G90G10L20P2X10\nG55\nG0X11\n");
    assert!((mm(&c)[0] - 3.0).abs() < 0.011);
    let t = all(&mut c, "G43.1Z5\n$#\n$G\n");
    assert!(
        t.contains("[G55:-8.000,0.000,0.000]") && t.contains("[TLO:5.000]"),
        "{t}"
    );
    assert!(t.contains("[GC:G0 G55 G17 G21 G90 G94 M5 M9"), "{t}");
}

#[test]
fn arcs_comme_grbl() {
    let z = [0.0; AXES];
    let to = [10.0, 10.0, -1.0, 0.0];
    for (ijk, r, cw, mid) in [
        ([Some(10.0), None, None], None, true, [2.929, 7.071]),
        ([None; 3], Some(10.0), true, [2.929, 7.071]),
        ([None; 3], Some(10.0), false, [7.071, 2.929]),
        ([None; 3], Some(-10.0), true, [-7.071, 17.071]),
    ] {
        let p = arc(z, to, ijk, r, cw, 17, 0.002).unwrap();
        assert_eq!(*p.last().unwrap(), to);
        let near = p
            .iter()
            .map(|q| (q[0] - mid[0]).hypot(q[1] - mid[1]))
            .fold(f64::MAX, f64::min);
        assert!(near < 0.4, "{r:?} {cw}: {near}");
    }
    // a whole turn
    let p = arc(z, z, [Some(5.0), None, None], None, false, 17, 0.002).unwrap();
    assert!(p.iter().any(|q| (q[0] - 10.0).abs() < 0.05));
}

/// Slices of a program, worked out without waiting for the machine.
fn slices(c: &mut Ctl<Fake>, g: &str) -> Vec<[i32; AXES]> {
    let (l, spm) = (c.limits(), c.p.axes(100));
    let (mut out, mut at) = (Vec::new(), [0i32; AXES]);
    let mut run = |c: &mut Ctl<Fake>, left: usize| {
        while c.plan.len() > left || (left == 0 && c.plan.moving()) {
            let to = c.plan.advance(SLICE);
            let s: [i32; AXES] = std::array::from_fn(|k| (to[k] * spm[k]).round() as i32);
            out.push(std::array::from_fn(|k| s[k] - at[k]));
            at = s;
        }
    };
    for line in g.lines() {
        for a in c.read_line(line).unwrap_or_else(|e| panic!("{line}: {e}")) {
            if let Act::Line { to, feed, .. } = a {
                run(c, QUEUE - 1);
                let from = c.pos;
                c.plan.line(from, to, feed.map(|f| f / 60.0), false, &l);
                c.pos = to;
            }
        }
    }
    run(c, 0);
    out
}

/// Machine without switches: no homing asked, no lock, no travel limit; the switches added
/// later bring them.
#[test]
fn sans_puis_avec_capteurs() {
    let mut p = prof();
    for n in [600, 601, 602] {
        p.set(n, 0.0).unwrap();
    }
    p.set(20, 1.0).unwrap();
    let mut c = new(p);
    assert_eq!(state(&mut c), "Idle");
    let t = all(&mut c, "$$\n");
    assert!(t.contains("$22=0"), "{t}");
    assert!(all(&mut c, "$H\n").contains("error:5"));
    all(&mut c, "G21G90\nG0X12Y3\n");
    assert!(near(mm(&c), [12.0, 3.0, 0.0]), "{:?}", mm(&c));
    all(&mut c, "G0X0Y0\n");
    // Z alone first, then X and Y
    all(&mut c, "$602=3\n");
    assert!(all(&mut c, "$$\n").contains("$22=1"));
    all(&mut c, "$H\n");
    let t = all(&mut c, "G53G0X15\n");
    assert!(!t.contains("ALARM"), "X has no zero, no limit: {t}");
    assert!(all(&mut c, "G53G0Z5\n").contains("ALARM:2"));
    all(&mut c, "$X\n$600=3\n$601=3\nG53G0X0\n$H\n");
    assert!(all(&mut c, "G53G0X15\n").contains("ALARM:2"));
}

/// Profile of a small mill as Mach3 leaves it: no switch, travels never set. It runs
/// without homing.
#[test]
fn profil_mach3_sans_capteur() {
    let mut x = String::from("<profile><Units>0</Units><PulseRates>100</PulseRates>");
    for (k, v, a) in [(0, "50.", 500), (1, "50.", 500), (2, "16.67", 100)] {
        x += &format!("<Steps{k}>1600.</Steps{k}><Vel{k}>{v}</Vel{k}><Acc{k}>{a}.</Acc{k}>");
        x += &format!("<Motor{k}DirNeg>1</Motor{k}DirNeg>");
        x += &format!("<M{k}Max>100.</M{k}Max><M{k}Min>-100.</M{k}Min>");
    }
    x += "<Input25Active>1</Input25Active><Input25Port>3</Input25Port><Input25Pin>1</Input25Pin>";
    x += "</profile>";
    let (p, notes) = Profile::from_mach3(&x).unwrap();
    assert_eq!(
        (p.get(100), p.get(110), p.get(120)),
        (1600.0, 3000.0, 500.0)
    );
    assert_eq!((p.get(3), p.get(613)), (7.0, 1.0));
    assert!(notes.len() == 1 && notes[0].contains("-100"), "{notes:?}");
    let mut c = new(p);
    assert_eq!(state(&mut c), "Idle");
    all(&mut c, "G21G90\nG0X20Y10\nG1X0F1500\nG2X10Y0I10F1200\n");
    assert!(near(mm(&c), [10.0, 0.0, 0.0]), "{:?}", mm(&c));
}

/// Saved in simulation: the values are kept, a real board still waits for a check.
#[test]
fn simulation_n_autorise_pas_la_vraie_carte() {
    let f = std::env::temp_dir().join(format!("vnc-sim-{}.vcnc", std::process::id()));
    let mut c = new(prof());
    (c.sim, c.file) = (true, Some(f.clone()));
    all(&mut c, "$100=640\n");
    let p = Profile::load(&f).unwrap();
    assert!(p.get(100) == 640.0 && !p.ready);
    c.sim = false;
    all(&mut c, "$100=641\n");
    c.sim = true;
    all(&mut c, "$100=642\n");
    let p = Profile::load(&f).unwrap();
    std::fs::remove_file(&f).unwrap();
    assert!(p.get(100) == 642.0 && p.ready);
}

/// Program of `comme_grbl2mach`, with the S-curve time in ms: slices.
fn reference(ms: f64) -> Vec<[i32; AXES]> {
    let mut p = Profile::default();
    for (n, v) in [
        (102, 400.0),
        (110, 6000.0),
        (111, 6000.0),
        (112, 3000.0),
        (120, 500.0),
        (121, 500.0),
        (122, 300.0),
        (SMOOTH, ms),
    ] {
        p.set(n, v).unwrap();
    }
    p.ready = true;
    let mut c = new(p);
    c.alarm = false;
    let mut g = String::from("G21G90G17\nG0X30Y10Z-2\nG1F1500X0Y0\nX40\nY25\nX0\nY0\nZ-5F600\n");
    for i in 0..300 {
        let a = i as f64 * 0.06;
        g += &format!(
            "G1X{:.3}Y{:.3}Z{:.3}F3000\n",
            25.0 * a.sin(),
            25.0 - 25.0 * a.cos(),
            -5.0 - 0.01 * i as f64
        );
    }
    g += "G0X0Y0Z0\nG2X20Y20I10J10F2400\nG3X0Y0R-15F1200\nG1X0.05F3000\nX0.1Y0.03\nX3Y3\nG0Z5\nX-30Y12\n";
    slices(&mut c, &g)
}

/// Same program as GRBL2MACH (grblHAL): 21.840 s there, paths 0.008 mm apart at most
/// (measured 2026-12-23), same end.
#[test]
fn comme_grbl2mach() {
    let s = reference(0.0);
    let t = s.len() as f64 * SLICE;
    assert!((t - 21.84).abs() < 0.03, "{t} s");
    let end: [i32; AXES] = std::array::from_fn(|k| s.iter().map(|d| d[k]).sum());
    assert_eq!(end, [-6000, 2400, 2000, 0]);
}

/// S-curve: same end, a bit longer.
#[test]
fn s_curve_programme() {
    let t0 = reference(0.0).len() as f64 * SLICE;
    for ms in [20.0, 50.0, 100.0] {
        let s = reference(ms);
        let end: [i32; AXES] = std::array::from_fn(|k| s.iter().map(|d| d[k]).sum());
        assert_eq!(end, [-6000, 2400, 2000, 0]);
        let t = s.len() as f64 * SLICE;
        println!("{ms} ms : {t:.2} s ({t0:.2} s)");
        assert!(t > t0 && t < t0 * 1.35, "{t} {t0}");
    }
}

/// Outputs switched by hand: on, kept while asked for, off after 1 s of silence, at any
/// other command, and refused while something runs or under the emergency stop.
#[test]
fn sorties_a_la_main() {
    let mut c = new(prof());
    // also before the homing: this is how a machine gets wired
    assert_eq!(state(&mut c), "Alarm");
    assert_eq!(all(&mut c, "$OUT=5,250\n").trim(), "ok");
    assert_eq!((c.b.outputs, c.pwm), (5, 250));
    for _ in 0..4 {
        let t = Instant::now();
        until(&mut c, |_| t.elapsed() > Duration::from_millis(400));
        all(&mut c, "$OUT\n");
    }
    assert_eq!((c.b.outputs, c.pwm), (5, 250), "still asked for");
    let t = Instant::now();
    until(&mut c, |_| t.elapsed() > Duration::from_millis(1200));
    assert_eq!((c.b.outputs, c.pwm), (0, 0), "nobody asks any more");
    assert!(all(&mut c, "$OUT\n").contains("error:8"));
    assert_eq!(c.b.outputs, 0, "asking late does not start it again");
    all(&mut c, "$OUT=1,0\n");
    all(&mut c, "$X\n");
    assert_eq!(c.b.outputs, 0, "another command");
    all(&mut c, "M3S1000\n");
    assert!(all(&mut c, "$OUT=2,0\n").contains("error:8"));
    assert_eq!(c.b.outputs, 1, "the spindle stays as it was");
    all(&mut c, "M5\n");
    assert!(
        all(&mut c, "$OUT=16,0\n$OUT=1,1001\n")
            .matches("error:4")
            .count()
            == 2
    );
    all(&mut c, "$OUT=1,0\n");
    c.b.estop = true;
    until(&mut c, |c| c.b.outputs == 0);
    assert!(all(&mut c, "$OUT=1,0\n").contains("error:9"));
}
