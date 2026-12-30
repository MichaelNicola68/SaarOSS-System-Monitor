// NVML ist optional. Exportnamen und ABI entsprechen der offiziellen NVIDIA-Schnittstelle.
struct Nv {
    lib: Lib,
    dev: Ptr,
    name: String,
}
impl Drop for Nv {
    fn drop(&mut self) {
        unsafe {
            if let Some(p) = self.lib.sym("nvmlShutdown") {
                let shutdown: unsafe extern "C" fn() -> i32 = std::mem::transmute(p);
                shutdown();
            }
        }
    }
}
impl Nv {
    fn open() -> Option<Self> {
        unsafe {
            let lib = Lib::open("libnvidia-ml.so.1")?;
            let init: unsafe extern "C" fn() -> i32 = std::mem::transmute(lib.sym("nvmlInit_v2")?);
            if init() != 0 {
                return None;
            }
            let mut gpu = Nv {
                lib,
                dev: null_mut(),
                name: String::new(),
            };
            let count: unsafe extern "C" fn(*mut u32) -> i32 =
                std::mem::transmute(gpu.lib.sym("nvmlDeviceGetCount_v2")?);
            let at: unsafe extern "C" fn(u32, *mut Ptr) -> i32 =
                std::mem::transmute(gpu.lib.sym("nvmlDeviceGetHandleByIndex_v2")?);
            let name: unsafe extern "C" fn(Ptr, *mut u8, u32) -> i32 =
                std::mem::transmute(gpu.lib.sym("nvmlDeviceGetName")?);
            let mut n = 0;
            if count(&mut n) != 0 {
                return None;
            }
            for i in 0..n.min(128) {
                let mut h = null_mut();
                let mut b = [0u8; 128];
                if at(i, &mut h) == 0 && name(h, b.as_mut_ptr(), 128) == 0 {
                    let text = String::from_utf8_lossy(
                        &b[..b.iter().position(|v| *v == 0).unwrap_or(128)],
                    )
                    .into_owned();
                    if gpu.dev.is_null() || text.contains("RTX 5070") {
                        gpu.dev = h;
                        gpu.name = text;
                    }
                    if gpu.name.contains("RTX 5070") {
                        break;
                    }
                }
            }
            (!gpu.dev.is_null()).then_some(gpu)
        }
    }
    fn simple(&self, n: &'static str) -> V {
        unsafe {
            let f: unsafe extern "C" fn(Ptr, *mut u32) -> i32 =
                std::mem::transmute(self.lib.sym(n)?);
            let mut x = 0;
            (f(self.dev, &mut x) == 0).then_some(x as f64)
        }
    }
    fn kind(&self, n: &'static str, k: u32) -> V {
        unsafe {
            let f: unsafe extern "C" fn(Ptr, u32, *mut u32) -> i32 =
                std::mem::transmute(self.lib.sym(n)?);
            let mut x = 0;
            (f(self.dev, k, &mut x) == 0).then_some(x as f64)
        }
    }
    fn codec(&self, n: &'static str) -> V {
        unsafe {
            let f: unsafe extern "C" fn(Ptr, *mut u32, *mut u32) -> i32 =
                std::mem::transmute(self.lib.sym(n)?);
            let (mut x, mut us) = (0, 0);
            (f(self.dev, &mut x, &mut us) == 0 && x <= 100).then_some(x as f64)
        }
    }
    fn rpm(&self, i: u32) -> V {
        unsafe {
            let f: unsafe extern "C" fn(Ptr, *mut [u32; 3]) -> i32 =
                std::mem::transmute(self.lib.sym("nvmlDeviceGetFanSpeedRPM")?);
            let mut v = [0x0100000c, i, 0];
            (f(self.dev, &mut v) == 0).then_some(v[2] as f64)
        }
    }
    fn read(&self) -> Gpu {
        unsafe {
            let load = self.lib.sym("nvmlDeviceGetUtilizationRates").and_then(|p| {
                let f: unsafe extern "C" fn(Ptr, *mut [u32; 2]) -> i32 = std::mem::transmute(p);
                let mut a = [0; 2];
                (f(self.dev, &mut a) == 0 && a[0] <= 100).then_some(a[0] as f64)
            });
            let mem = self.lib.sym("nvmlDeviceGetMemoryInfo").and_then(|p| {
                let f: unsafe extern "C" fn(Ptr, *mut [u64; 3]) -> i32 = std::mem::transmute(p);
                let mut a = [0; 3];
                (f(self.dev, &mut a) == 0 && a[0] > 0 && a[2] <= a[0]).then_some((a[2], a[0]))
            });
            let count = self.simple("nvmlDeviceGetNumFans").unwrap_or(1.) as u32;
            let fans = (0..count.min(12))
                .map(|i| {
                    let rate = self.kind("nvmlDeviceGetFanSpeed_v2", i).or_else(|| {
                        if i == 0 {
                            self.simple("nvmlDeviceGetFanSpeed")
                        } else {
                            None
                        }
                    });
                    (rate, self.rpm(i))
                })
                .collect();
            Gpu {
                name: self.name.clone(),
                load,
                mem,
                temp: self.kind("nvmlDeviceGetTemperature", 0),
                watt: self.simple("nvmlDeviceGetPowerUsage").map(|v| v / 1000.),
                core: self.kind("nvmlDeviceGetClockInfo", 0),
                memory: self.kind("nvmlDeviceGetClockInfo", 2),
                fans,
                enc: self.codec("nvmlDeviceGetEncoderUtilization"),
                dec: self.codec("nvmlDeviceGetDecoderUtilization"),
            }
        }
    }
}
fn gpu_reader() -> impl FnMut() -> Event {
    let mut card = None;
    let mut retry = Instant::now();
    move || {
        if card.is_none() && Instant::now() >= retry {
            card = Nv::open();
            retry = Instant::now() + Duration::from_secs(15)
        }
        let v = card.as_ref().map(Nv::read).unwrap_or_else(|| Gpu {
            name: "NVIDIA nicht verfügbar".into(),
            ..Gpu::default()
        });
        if v.load.is_none() && v.temp.is_none() && v.mem.is_none() {
            card = None
        }
        Event::Gpu(v)
    }
}
pub struct Workers {
    pub rx: mpsc::Receiver<(f64, Event)>,
    pub procs: Arc<AtomicBool>,
    end: Arc<AtomicBool>,
    handles: Vec<thread::JoinHandle<()>>,
}
impl Workers {
    pub fn start(zero: Instant) -> Self {
        let (tx, rx) = mpsc::sync_channel(48);
        let procs = Arc::new(AtomicBool::new(false));
        let end = Arc::new(AtomicBool::new(false));
        let mut handles = vec![];
        for i in 0..5 {
            let (tx, stop, show) = (tx.clone(), end.clone(), procs.clone());
            handles.push(thread::spawn(move || {
                let mut read: Box<dyn FnMut() -> Event> = match i {
                    0 => Box::new(pc_reader()),
                    1 => Box::new(gpu_reader()),
                    2 => Box::new(disk_reader()),
                    3 => Box::new(extra_reader()),
                    _ => Box::new(process_reader()),
                };
                let mut next = Instant::now();
                while !stop.load(Ordering::Relaxed) {
                    if i == 4 && !show.load(Ordering::Relaxed) {
                        thread::park_timeout(Duration::from_millis(220));
                        next = Instant::now();
                        continue;
                    }
                    let data = read();
                    let ms = match &data {
                        Event::Sensors(s) if s.source.is_empty() && !s.cooling.any() => 5000,
                        Event::Sensors(_) | Event::Top(_) => 2000,
                        Event::Drives(_) => 1000,
                        _ => 500,
                    };
                    if matches!(
                        tx.try_send((zero.elapsed().as_secs_f64(), data)),
                        Err(mpsc::TrySendError::Disconnected(_))
                    ) {
                        break;
                    }
                    next += Duration::from_millis(ms);
                    if next <= Instant::now() {
                        next = Instant::now() + Duration::from_millis(150)
                    }
                    thread::park_timeout(next.saturating_duration_since(Instant::now()));
                }
            }));
        }
        Self {
            rx,
            procs,
            end,
            handles,
        }
    }
    pub fn poll(&self, data: &mut Data, t: f64) {
        while let Ok((stamp, event)) = self.rx.try_recv() {
            data.update(stamp, event)
        }
        data.expire(t)
    }
}
impl Drop for Workers {
    fn drop(&mut self) {
        self.end.store(true, Ordering::Relaxed);
        for t in &self.handles {
            t.thread().unpark()
        }
        let deadline = Instant::now() + Duration::from_millis(450);
        while Instant::now() < deadline && self.handles.iter().any(|h| !h.is_finished()) {
            thread::sleep(Duration::from_millis(5))
        }
        for h in self.handles.drain(..) {
            if h.is_finished() {
                let _ = h.join();
            }
        }
    }
}
