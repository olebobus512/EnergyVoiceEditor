use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::f64::consts::TAU;
use std::sync::OnceLock;

pub const MAX_EFFECTS: usize = 32;
pub const MAX_TAIL_SECONDS: f32 = 30.0;
pub type Frame = [f32; 2];

#[derive(Clone, Debug, Deserialize, Default)]
pub struct Chain {
    pub version: u32,
    pub bypass: bool,
    pub chain: Vec<Instance>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Instance {
    pub id: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub version: u32,
    pub enabled: bool,
    #[serde(default)]
    pub parameters: Map<String, Value>,
}

#[derive(Deserialize)]
struct EffectSpec {
    id: String,
    version: u32,
    params: Vec<Parameter>,
}

#[derive(Deserialize)]
struct Parameter {
    id: String,
    min: f64,
    max: f64,
    initial: f64,
    choices: Option<Vec<String>>,
}

fn spec(kind: &str) -> Option<&'static EffectSpec> {
    static REGISTRY: OnceLock<Vec<EffectSpec>> = OnceLock::new();
    REGISTRY
        .get_or_init(|| {
            serde_json::from_str(include_str!("../../src/effects.registry.json"))
                .expect("valid FX registry")
        })
        .iter()
        .find(|entry| entry.id == kind)
}

impl Chain {
    pub fn validate(&self) -> Result<(), String> {
        if self.chain.len() > MAX_EFFECTS {
            return Err(format!("Too many effects (max {MAX_EFFECTS} per chain)"));
        }
        if self.version != 1 {
            return Ok(());
        }
        let mut ids = std::collections::HashSet::new();
        for fx in &self.chain {
            if fx.id.is_empty() || fx.id.len() > 200 || !ids.insert(&fx.id) {
                return Err("Invalid or duplicate effect ID".into());
            }
            fx.validate()?;
        }
        Ok(())
    }

    pub fn prepare(&self, rate: u32, tempo: f32) -> Processor {
        let effects = if self.version != 1 || self.bypass {
            Vec::new()
        } else {
            self.chain
                .iter()
                .filter(|fx| fx.enabled)
                .filter_map(|fx| Effect::prepare(fx, rate, tempo))
                .collect()
        };
        Processor { effects }
    }
}

impl Instance {
    fn spec(&self) -> Option<&'static EffectSpec> {
        spec(&self.kind).filter(|entry| entry.version == self.version)
    }

    pub fn validate(&self) -> Result<(), String> {
        if let Some(spec) = self.spec() {
            for param in &spec.params {
                if let Some(value) = self.parameters.get(&param.id) {
                    let valid = value.as_f64().is_some_and(|number| {
                        (param.min..=param.max).contains(&number)
                            && (param.choices.is_none() || number.fract() == 0.0)
                    });
                    if !valid {
                        return Err(format!("Invalid parameter {}.{}", self.kind, param.id));
                    }
                }
            }
        }
        Ok(())
    }
}

struct Params<'a>(&'a Instance, &'static EffectSpec);

impl Params<'_> {
    fn get(&self, id: &str) -> f32 {
        let p = self
            .1
            .params
            .iter()
            .find(|p| p.id == id)
            .expect("parameter present in registry");
        self.0
            .parameters
            .get(id)
            .and_then(Value::as_f64)
            .unwrap_or(p.initial) as f32
    }
}

pub struct Processor {
    effects: Vec<Effect>,
}

#[derive(Clone, Copy, Default, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EffectMeter {
    reduction_db: f32,
    gate_open: Option<bool>,
}

impl Processor {
    pub fn is_empty(&self) -> bool {
        self.effects.is_empty()
    }

    pub fn tail_frames(&self, rate: u32) -> usize {
        frames(
            self.effects
                .iter()
                .map(Effect::tail_seconds)
                .sum::<f32>()
                .min(MAX_TAIL_SECONDS),
            rate,
        )
    }

    pub fn process(&mut self, buffer: &mut [Frame], meter: Option<(&str, &mut EffectMeter)>) {
        let (meter_id, mut reading) =
            meter.map_or((None, None), |(id, reading)| (Some(id), Some(reading)));
        for effect in &mut self.effects {
            let meter = (meter_id == Some(effect.id.as_str()))
                .then(|| reading.take())
                .flatten();
            effect.process(buffer, meter);
        }
    }
}

fn frames(seconds: f32, rate: u32) -> usize {
    (seconds * rate as f32).round() as usize
}

fn db(value: f32) -> f32 {
    10.0_f32.powf(value / 20.0)
}

fn peak(frame: Frame) -> f32 {
    frame[0].abs().max(frame[1].abs())
}

fn smoothing(ms: f32, rate: u32) -> f32 {
    (-1000.0 / (ms * rate as f32)).exp()
}

fn blend(dry: Frame, wet: Frame, mix: f32) -> Frame {
    std::array::from_fn(|i| dry[i] + (wet[i] - dry[i]) * mix)
}

struct Effect {
    id: String,
    dsp: Dsp,
}

enum Dsp {
    Eq { filters: Vec<Biquad>, gain: f32 },
    Compressor(Compressor),
    Limiter(Limiter),
    Gate(Gate),
    Delay(Delay),
    Reverb(Box<Reverb>),
    Chorus(Chorus),
    Gain(GainUtil),
}

impl Effect {
    fn prepare(fx: &Instance, rate: u32, tempo: f32) -> Option<Self> {
        let p = Params(fx, fx.spec()?);
        let dsp = match fx.kind.as_str() {
            "eq" => Dsp::Eq {
                filters: eq_filters(&p, rate),
                gain: db(p.get("output_db")),
            },
            "compressor" => Dsp::Compressor(Compressor {
                threshold: p.get("threshold_db"),
                slope: 1.0 / p.get("ratio") - 1.0,
                attack: smoothing(p.get("attack_ms"), rate),
                release: smoothing(p.get("release_ms"), rate),
                knee: p.get("knee_db"),
                makeup: db(p.get("makeup_db")),
                mix: p.get("mix") * 0.01,
                reduction: 0.0,
            }),
            "limiter" => Dsp::Limiter(Limiter {
                ceiling: db(p.get("ceiling_db")),
                input: db(p.get("input_db")),
                release: smoothing(p.get("release_ms"), rate),
                gain: 1.0,
            }),
            "gate" => Dsp::Gate(Gate {
                threshold: db(p.get("threshold_db")),
                close: db(p.get("threshold_db") - 3.0),
                attack: smoothing(p.get("attack_ms"), rate),
                release: smoothing(p.get("release_ms"), rate),
                hold: frames(p.get("hold_ms") * 0.001, rate),
                floor: db(-p.get("range_db")),
                remaining: 0,
                open: false,
                gain: db(-p.get("range_db")),
            }),
            "delay" => Dsp::Delay(Delay::new(&p, rate, tempo)),
            "reverb" => Dsp::Reverb(Box::new(Reverb::new(&p, rate))),
            "chorus" => Dsp::Chorus(Chorus::new(&p, rate)),
            "gain" => Dsp::Gain(GainUtil::new(&p)),
            _ => return None,
        };
        Some(Self {
            id: fx.id.clone(),
            dsp,
        })
    }

    fn tail_seconds(&self) -> f32 {
        match &self.dsp {
            Dsp::Delay(delay) if delay.mix > 0.0 => delay.tail,
            Dsp::Reverb(reverb) if reverb.mix > 0.0 => reverb.tail,
            Dsp::Chorus(chorus) if chorus.mix > 0.0 => 0.12,
            _ => 0.0,
        }
    }

    fn process(&mut self, buffer: &mut [Frame], meter: Option<&mut EffectMeter>) {
        let mut reduction = 0.0_f32;
        let mut gate_open = None;
        match &mut self.dsp {
            Dsp::Eq { filters, gain } => {
                for filter in filters {
                    for frame in &mut *buffer {
                        *frame = filter.tick(*frame);
                    }
                }
                if *gain != 1.0 {
                    for frame in buffer {
                        *frame = frame.map(|sample| sample * *gain);
                    }
                }
            }
            Dsp::Compressor(dsp) => {
                for frame in buffer {
                    *frame = dsp.tick(*frame);
                    reduction = reduction.max(-dsp.reduction * dsp.mix);
                }
            }
            Dsp::Limiter(dsp) => {
                for frame in buffer {
                    *frame = dsp.tick(*frame);
                    reduction = reduction.max(-20.0 * dsp.gain.log10());
                }
            }
            Dsp::Gate(dsp) => {
                for frame in buffer {
                    *frame = dsp.tick(*frame);
                }
                gate_open = Some(dsp.open);
            }
            Dsp::Delay(dsp) => {
                for frame in buffer {
                    *frame = dsp.tick(*frame);
                }
            }
            Dsp::Reverb(dsp) => {
                for frame in buffer {
                    *frame = dsp.tick(*frame);
                }
            }
            Dsp::Chorus(dsp) => {
                for frame in buffer {
                    *frame = dsp.tick(*frame);
                }
            }
            Dsp::Gain(dsp) => {
                for frame in buffer {
                    *frame = dsp.tick(*frame);
                }
            }
        }
        if let Some(meter) = meter {
            meter.reduction_db = meter.reduction_db.max(reduction);
            meter.gate_open = gate_open;
        }
    }
}

struct Chorus {
    left_buf: Vec<f32>,
    right_buf: Vec<f32>,
    write: usize,
    phase: f64,
    phase_inc: f64,
    base_delay: f32,
    depth: f32,
    feedback: f32,
    mix: f32,
}

impl Chorus {
    fn new(p: &Params<'_>, rate: u32) -> Self {
        let rate_f = rate as f32;
        let max_delay_ms = 80.0;
        let buf_len = ((max_delay_ms * 0.001 * rate_f).ceil() as usize).max(4);
        Self {
            left_buf: vec![0.0; buf_len],
            right_buf: vec![0.0; buf_len],
            write: 0,
            phase: 0.0,
            phase_inc: p.get("rate_hz") as f64 / f64::from(rate),
            base_delay: p.get("delay_ms") * 0.001 * rate_f,
            depth: p.get("depth_ms") * 0.001 * rate_f,
            feedback: (p.get("feedback") * 0.01).clamp(0.0, 0.7),
            mix: (p.get("mix") * 0.01).clamp(0.0, 1.0),
        }
    }

    fn read_interp(buf: &[f32], write: usize, delay: f32) -> f32 {
        let len = buf.len() as f32;
        let clamped = delay.clamp(1.0, len - 2.0);
        let mut read = write as f32 - clamped;
        while read < 0.0 {
            read += len;
        }
        let i0 = read.floor() as usize % buf.len();
        let i1 = (i0 + 1) % buf.len();
        let frac = read - read.floor();
        buf[i0] * (1.0 - frac) + buf[i1] * frac
    }

    fn tick(&mut self, input: Frame) -> Frame {
        let lfo_l = (TAU * self.phase).sin() as f32;
        let lfo_r = (TAU * (self.phase + 0.25)).sin() as f32;
        self.phase = (self.phase + self.phase_inc).fract();

        let wet_l = Self::read_interp(&self.left_buf, self.write, self.base_delay + lfo_l * self.depth);
        let wet_r = Self::read_interp(&self.right_buf, self.write, self.base_delay + lfo_r * self.depth);

        self.left_buf[self.write] = input[0] + wet_l * self.feedback;
        self.right_buf[self.write] = input[1] + wet_r * self.feedback;
        self.write = (self.write + 1) % self.left_buf.len();

        blend(input, [wet_l, wet_r], self.mix)
    }
}

struct GainUtil {
    left_gain: f32,
    right_gain: f32,
    mono: bool,
}

impl GainUtil {
    fn new(p: &Params<'_>) -> Self {
        let base = db(p.get("gain_db"));
        let sign = if p.get("invert_phase") >= 0.5 { -1.0 } else { 1.0 };
        let pan = (p.get("pan") * 0.01).clamp(-1.0, 1.0);
        let angle = (pan + 1.0) * std::f32::consts::FRAC_PI_4;
        // Center pan keeps unity gain (cos(pi/4) * sqrt(2) == 1.0).
        let pan_l = angle.cos() * std::f32::consts::SQRT_2;
        let pan_r = angle.sin() * std::f32::consts::SQRT_2;
        Self {
            left_gain: base * sign * pan_l,
            right_gain: base * sign * pan_r,
            mono: p.get("mono") >= 0.5,
        }
    }

    fn tick(&mut self, input: Frame) -> Frame {
        let (l, r) = if self.mono {
            let mid = 0.5 * (input[0] + input[1]);
            (mid, mid)
        } else {
            (input[0], input[1])
        };
        [l * self.left_gain, r * self.right_gain]
    }
}

#[derive(Clone, Copy)]
enum Filter {
    LowPass,
    HighPass,
    Bell,
    LowShelf,
    HighShelf,
}

struct Biquad {
    b: [f64; 3],
    a: [f64; 2],
    state: [[f64; 2]; 2],
}

impl Biquad {
    fn new(kind: Filter, rate: u32, hz: f32, gain: f32, q: f32) -> Self {
        let omega = TAU * f64::from(hz).min(f64::from(rate) * 0.45) / f64::from(rate);
        let (sin, cos) = omega.sin_cos();
        let amp = 10_f64.powf(f64::from(gain) / 40.0);
        let alpha = sin / (2.0 * f64::from(q));
        let (b, a) = match kind {
            Filter::LowPass => (
                [(1.0 - cos) / 2.0, 1.0 - cos, (1.0 - cos) / 2.0],
                [1.0 + alpha, -2.0 * cos, 1.0 - alpha],
            ),
            Filter::HighPass => (
                [(1.0 + cos) / 2.0, -1.0 - cos, (1.0 + cos) / 2.0],
                [1.0 + alpha, -2.0 * cos, 1.0 - alpha],
            ),
            Filter::Bell => (
                [1.0 + alpha * amp, -2.0 * cos, 1.0 - alpha * amp],
                [1.0 + alpha / amp, -2.0 * cos, 1.0 - alpha / amp],
            ),
            Filter::LowShelf | Filter::HighShelf => {
                let side = if matches!(kind, Filter::LowShelf) {
                    -1.0
                } else {
                    1.0
                };
                let plus = amp + 1.0;
                let minus = amp - 1.0;
                let width = (2.0 * amp).sqrt() * sin;
                (
                    [
                        amp * (plus + side * minus * cos + width),
                        -side * 2.0 * amp * (minus + side * plus * cos),
                        amp * (plus + side * minus * cos - width),
                    ],
                    [
                        plus - side * minus * cos + width,
                        side * 2.0 * (minus - side * plus * cos),
                        plus - side * minus * cos - width,
                    ],
                )
            }
        };
        Self {
            b: b.map(|v| v / a[0]),
            a: [a[1] / a[0], a[2] / a[0]],
            state: [[0.0; 2]; 2],
        }
    }

    fn tick(&mut self, input: Frame) -> Frame {
        std::array::from_fn(|ch| {
            let x = f64::from(input[ch]);
            let y = self.b[0] * x + self.state[ch][0];
            self.state[ch][0] = self.b[1] * x - self.a[0] * y + self.state[ch][1];
            self.state[ch][1] = self.b[2] * x - self.a[1] * y;
            y as f32
        })
    }

    fn response(&self, rate: u32, hz: f64) -> f64 {
        let (sin, cos) = (TAU * hz / f64::from(rate)).sin_cos();
        let (sin2, cos2) = (2.0 * sin * cos, cos * cos - sin * sin);
        let power = |[b0, b1, b2]: [f64; 3]| {
            (b0 + b1 * cos + b2 * cos2).powi(2) + (b1 * sin + b2 * sin2).powi(2)
        };
        10.0 * (power(self.b).max(1e-30) / power([1.0, self.a[0], self.a[1]])).log10()
    }
}

const EQ_BANDS: [(&str, Filter); 7] = [
    ("hp", Filter::HighPass),
    ("low", Filter::LowShelf),
    ("bell1", Filter::Bell),
    ("bell2", Filter::Bell),
    ("bell3", Filter::Bell),
    ("high", Filter::HighShelf),
    ("lp", Filter::LowPass),
];

fn eq_filters(p: &Params, rate: u32) -> Vec<Biquad> {
    EQ_BANDS
        .iter()
        .filter_map(|(id, kind)| {
            if p.get(&format!("{id}_on")) == 0.0 {
                return None;
            }
            let pass = matches!(kind, Filter::HighPass | Filter::LowPass);
            let gain = if pass {
                0.0
            } else {
                p.get(&format!("{id}_db"))
            };
            if !pass && gain == 0.0 {
                return None;
            }
            let q = if matches!(kind, Filter::LowShelf | Filter::HighShelf) {
                1.0
            } else {
                p.get(&format!("{id}_q"))
            };
            Some(Biquad::new(
                *kind,
                rate,
                p.get(&format!("{id}_hz")),
                gain,
                q,
            ))
        })
        .collect()
}

pub fn eq_response(fx: &Instance, rate: u32) -> Result<Vec<f64>, String> {
    fx.validate()?;
    if fx.kind != "eq" || !(8000..=192_000).contains(&rate) {
        return Err("Invalid EQ or sample rate".into());
    }
    let p = Params(fx, fx.spec().ok_or("Unsupported EQ version")?);
    let filters = eq_filters(&p, rate);
    let max_hz = (f64::from(rate) * 0.45).min(20000.0);
    Ok((0..=160)
        .map(|index| {
            let hz = 20.0 * (max_hz / 20.0).powf(f64::from(index) / 160.0);
            f64::from(p.get("output_db"))
                + filters
                    .iter()
                    .map(|filter| filter.response(rate, hz))
                    .sum::<f64>()
        })
        .collect())
}

struct Compressor {
    threshold: f32,
    slope: f32,
    attack: f32,
    release: f32,
    knee: f32,
    makeup: f32,
    mix: f32,
    reduction: f32,
}

impl Compressor {
    fn tick(&mut self, input: Frame) -> Frame {
        let over = 20.0 * peak(input).max(1e-12).log10() - self.threshold;
        let target = if over <= -self.knee / 2.0 {
            0.0
        } else if over >= self.knee / 2.0 {
            self.slope * over
        } else {
            self.slope * (over + self.knee / 2.0).powi(2) / (2.0 * self.knee)
        };
        let coefficient = if target < self.reduction {
            self.attack
        } else {
            self.release
        };
        self.reduction = target + coefficient * (self.reduction - target);
        let gain = db(self.reduction) * self.makeup;
        blend(input, input.map(|x| x * gain), self.mix)
    }
}

struct Limiter {
    ceiling: f32,
    input: f32,
    release: f32,
    gain: f32,
}

impl Limiter {
    fn tick(&mut self, input: Frame) -> Frame {
        let pushed = input.map(|x| x * self.input);
        let target = self.ceiling / peak(pushed).max(self.ceiling);
        self.gain = target.min(1.0 + self.release * (self.gain - 1.0));
        pushed.map(|x| x * self.gain)
    }
}

struct Gate {
    threshold: f32,
    close: f32,
    attack: f32,
    release: f32,
    hold: usize,
    floor: f32,
    remaining: usize,
    open: bool,
    gain: f32,
}

impl Gate {
    fn tick(&mut self, input: Frame) -> Frame {
        let detector = peak(input);
        if detector >= self.threshold || (self.open && detector >= self.close) {
            self.open = true;
            self.remaining = self.hold;
        } else if self.remaining > 0 {
            self.remaining -= 1;
        } else {
            self.open = false;
        }
        let (target, coefficient) = if self.open {
            (1.0, self.attack)
        } else {
            (self.floor, self.release)
        };
        self.gain = target + coefficient * (self.gain - target);
        input.map(|x| x * self.gain)
    }
}

struct Line<T> {
    buffer: Vec<T>,
    cursor: usize,
}

impl<T: Default + Copy> Line<T> {
    fn new(length: usize) -> Self {
        Self {
            buffer: vec![T::default(); length.max(1)],
            cursor: 0,
        }
    }

    fn read(&self) -> T {
        self.buffer[self.cursor]
    }

    fn write(&mut self, value: T) {
        self.buffer[self.cursor] = value;
        self.cursor += 1;
        if self.cursor == self.buffer.len() {
            self.cursor = 0;
        }
    }
}

struct BandLimit {
    hp: Option<Biquad>,
    lp: Option<Biquad>,
}

impl BandLimit {
    fn new(rate: u32, p: &Params, flat_edges: bool) -> Self {
        let low = p.get("low_hz");
        let high = p.get("high_hz");
        Self {
            hp: (!flat_edges || low > 20.0)
                .then(|| Biquad::new(Filter::HighPass, rate, low, 0.0, 0.707)),
            lp: (!flat_edges || high < 20000.0)
                .then(|| Biquad::new(Filter::LowPass, rate, high, 0.0, 0.707)),
        }
    }

    fn tick(&mut self, mut frame: Frame) -> Frame {
        if let Some(hp) = &mut self.hp {
            frame = hp.tick(frame);
        }
        if let Some(lp) = &mut self.lp {
            frame = lp.tick(frame);
        }
        frame
    }
}

struct Delay {
    line: Line<Frame>,
    filter: BandLimit,
    feedback: f32,
    ping_pong: bool,
    mix: f32,
    tail: f32,
}

impl Delay {
    fn new(p: &Params, rate: u32, tempo: f32) -> Self {
        let beats = [0.0, 1.0, 0.5, 0.25, 0.75, 1.0 / 3.0][p.get("sync") as usize];
        let time = if beats == 0.0 {
            p.get("time_ms") * 0.001
        } else {
            beats * 60.0 / tempo
        };
        let feedback = p.get("feedback") * 0.01;
        let repeats = if feedback == 0.0 {
            1.0
        } else {
            1.0 + (-4.5 / feedback.log10()).ceil()
        };
        Self {
            line: Line::new(frames(time, rate)),
            filter: BandLimit::new(rate, p, true),
            feedback,
            ping_pong: p.get("mode") == 1.0,
            mix: p.get("mix") * 0.01,
            tail: time * repeats + 0.15,
        }
    }

    fn tick(&mut self, input: Frame) -> Frame {
        let wet = self.filter.tick(self.line.read());
        let feed = if self.ping_pong {
            [wet[1], wet[0]]
        } else {
            wet
        };
        // Start a centred source on the left so successive echoes alternate sides.
        let send = if self.ping_pong {
            [(input[0] + input[1]) * 0.5, 0.0]
        } else {
            input
        };
        self.line
            .write(std::array::from_fn(|i| send[i] + feed[i] * self.feedback));
        blend(input, wet, self.mix)
    }
}

struct Reverb {
    predelay: Option<Line<Frame>>,
    diffuser: [Line<Frame>; 2],
    lines: [Line<f32>; 4],
    feedback: [f32; 4],
    damped: [f32; 4],
    damping: f32,
    filter: BandLimit,
    mix: f32,
    tail: f32,
}

impl Reverb {
    fn new(p: &Params, rate: u32) -> Self {
        let (diffuse, lengths) = match p.get("mode") as u8 {
            1 => ([0.0091, 0.0137], [0.0443, 0.0557, 0.0613, 0.0719]),
            2 => ([0.0047, 0.0127], [0.0199, 0.0299, 0.0367, 0.0463]),
            _ => ([0.0043, 0.0067], [0.0151, 0.0217, 0.0277, 0.0347]),
        };
        let size = 0.55 + p.get("size") * 0.012;
        let decay = p.get("decay");
        let predelay = p.get("predelay_ms") * 0.001;
        let lengths = lengths.map(|time| time * size);
        Self {
            predelay: (predelay > 0.0).then(|| Line::new(frames(predelay, rate))),
            diffuser: diffuse.map(|time| Line::new(frames(time * size, rate))),
            lines: lengths.map(|time| Line::new(frames(time, rate))),
            feedback: lengths.map(|time| 10.0_f32.powf(-3.0 * time / decay)),
            damped: [0.0; 4],
            damping: (-std::f32::consts::TAU
                * (16000.0 * 0.04_f32.powf(p.get("damping") * 0.01)).min(rate as f32 * 0.45)
                / rate as f32)
                .exp(),
            filter: BandLimit::new(rate, p, false),
            mix: p.get("mix") * 0.01,
            tail: predelay + 1.5 * decay + 0.35,
        }
    }

    fn tick(&mut self, input: Frame) -> Frame {
        let mut send = input;
        if let Some(delay) = &mut self.predelay {
            send = delay.read();
            delay.write(input);
        }
        for line in &mut self.diffuser {
            let delayed = line.read();
            let phase = std::array::from_fn(|i| delayed[i] - 0.55 * send[i]);
            line.write(std::array::from_fn(|i| send[i] + 0.55 * phase[i]));
            send = phase;
        }
        for (i, line) in self.lines.iter().enumerate() {
            self.damped[i] += (1.0 - self.damping) * (line.read() - self.damped[i]);
        }
        let [a, b, c, d] = self.damped;
        // Orthogonal feedback matrix spreads reflections without increasing loop gain.
        let rotated = [a + b + c + d, a - b + c - d, a + b - c - d, a - b - c + d];
        for (i, line) in self.lines.iter_mut().enumerate() {
            line.write(send[i % 2] * 0.35 + rotated[i] * 0.5 * self.feedback[i]);
        }
        let wet = self.filter.tick([(a + b - c) * 0.45, (b - c + d) * 0.45]);
        blend(input, wet, self.mix)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    pub fn instance(kind: &str, params: Value) -> Instance {
        serde_json::from_value(
            json!({"id": kind, "type": kind, "enabled": true, "version": 1, "parameters": params}),
        )
        .unwrap()
    }

    fn prepare(kind: &str, params: Value, rate: u32) -> Effect {
        let fx = instance(kind, params);
        fx.validate().unwrap();
        Effect::prepare(&fx, rate, 120.0).unwrap()
    }

    #[test]
    fn eq_is_flat_at_default_and_matches_peak_response() {
        let rate = 48000;
        let original: Vec<Frame> = (0..rate)
            .map(|i| {
                let phase = TAU * 1000.0 * f64::from(i) / f64::from(rate);
                [0.2 * phase.sin() as f32, 0.0]
            })
            .collect();
        let power = |buffer: &[Frame]| {
            buffer[4800..]
                .iter()
                .map(|f| f64::from(f[0]).powi(2))
                .sum::<f64>()
        };
        let mut flat = original.clone();
        prepare("eq", json!({}), rate).process(&mut flat, None);
        assert_eq!(flat, original);
        for gain in [-6.0, 6.0] {
            let fx = instance("eq", json!({"bell2_hz": 1000, "bell2_db": gain}));
            let mut effected = original.clone();
            Effect::prepare(&fx, rate, 120.0)
                .unwrap()
                .process(&mut effected, None);
            let response = eq_response(&fx, rate).unwrap();
            assert!((response[91] - gain).abs() < 0.03);
            assert!((10.0 * (power(&effected) / power(&original)).log10() - gain).abs() < 0.01);
            assert!(effected.iter().all(|f| f[1] == 0.0));
        }
        let response =
            eq_response(&instance("eq", json!({"low_db": 6, "high_db": -6})), rate).unwrap();
        assert!((response[0] - 6.0).abs() < 0.03);
        assert!(response[160] < -5.8);
    }

    #[test]
    fn compressor_matches_ratio_and_attack_and_keeps_stereo_balance() {
        let rate = 48000;
        let mut compressor = prepare(
            "compressor",
            json!({"threshold_db": -18, "ratio": 3, "attack_ms": 10, "knee_db": 0}),
            rate,
        );
        let mut signal = vec![[1.0, 0.2]; rate as usize / 2];
        compressor.process(&mut signal, None);
        assert!((20.0 * signal[479][0].log10() + 12.0 * (1.0 - (-1.0_f32).exp())).abs() < 0.01);
        let [left, right] = *signal.last().unwrap();
        assert!((20.0 * left.log10() + 12.0).abs() < 0.01);
        assert!((left * 0.2 - right).abs() < 1e-6);
        let mut dry = [[0.9, 0.1]; 20];
        prepare("compressor", json!({"mix": 0, "makeup_db": 18}), rate).process(&mut dry, None);
        assert_eq!(dry, [[0.9, 0.1]; 20]);
    }

    #[test]
    fn limiter_enforces_sample_ceiling_with_linked_channels() {
        let rate = 44100;
        let mut signal = [[-1.4, 0.35], [0.1, 0.025], [0.2, -1.7], [0.0, 0.0]];
        let mut meter = EffectMeter::default();
        prepare("limiter", json!({"ceiling_db": -4, "input_db": 12}), rate)
            .process(&mut signal, Some(&mut meter));
        assert!(signal.iter().all(|f| peak(*f) <= db(-4.0) + 1e-6));
        assert!((signal[0][0] + db(-4.0)).abs() < 1e-6);
        assert!((signal[0][0] / signal[0][1] + 4.0).abs() < 1e-6);
        assert!(meter.reduction_db > 10.0);
    }

    #[test]
    fn gate_reports_hysteresis_and_hold() {
        let mut gate = prepare("gate", json!({"threshold_db": -20, "hold_ms": 50}), 1000);
        let mut reading = EffectMeter::default();
        gate.process(&mut [[0.03; 2]; 10], Some(&mut reading));
        assert_eq!(reading.gate_open, Some(false));
        gate.process(&mut [[0.2; 2]; 1], Some(&mut reading));
        gate.process(&mut [[0.085; 2]; 60], Some(&mut reading));
        assert_eq!(reading.gate_open, Some(true));
        gate.process(&mut [[0.03; 2]; 50], Some(&mut reading));
        assert_eq!(reading.gate_open, Some(true));
        gate.process(&mut [[0.03; 2]; 1], Some(&mut reading));
        assert_eq!(reading.gate_open, Some(false));
    }

    #[test]
    fn delay_repeat_time_feedback_and_ping_pong_follow_project_tempo() {
        let params = json!({"sync": 3, "mix": 100, "feedback": 50, "low_hz": 20, "high_hz": 20000, "mode": 1});
        let mut samples = vec![[0.0; 2]; 20000];
        samples[0] = [1.0, 1.0];
        prepare("delay", params, 48000).process(&mut samples, None);
        assert_eq!(samples[0], [0.0, 0.0]);
        assert_eq!(samples[6000], [1.0, 0.0]);
        assert_eq!(samples[12000], [0.0, 0.5]);
        assert_eq!(samples[18000], [0.25, 0.0]);
    }

    #[test]
    fn reverb_algorithms_have_distinct_decaying_tails() {
        let rate = 22050;
        let mut variants = Vec::new();
        for mode in 0..3 {
            let mut samples = vec![[0.0; 2]; rate as usize * 3];
            samples[0] = [1.0, 0.0];
            prepare(
                "reverb",
                json!({"mode": mode, "decay": 1, "mix": 100}),
                rate,
            )
            .process(&mut samples, None);
            assert_eq!(samples[0], [0.0, 0.0]);
            let energy = |values: &[Frame]| {
                values
                    .iter()
                    .map(|f| f[0] * f[0] + f[1] * f[1])
                    .sum::<f32>()
            };
            let (early, late) = samples.split_at(rate as usize);
            assert!(energy(early) > 0.001);
            assert!(energy(late) < energy(early) * 0.001);
            variants.push(samples);
        }
        assert_ne!(variants[0], variants[1]);
        assert_ne!(variants[1], variants[2]);
    }

    #[test]
    fn all_processors_are_block_invariant_finite_and_silent_without_input() {
        let cases = [
            (
                "eq",
                json!({"hp_on":1, "hp_hz":800, "bell1_hz":90, "bell1_db":18, "bell1_q":10, "lp_on":1, "lp_hz":20000}),
            ),
            (
                "compressor",
                json!({"threshold_db":-60, "ratio":20, "attack_ms":0.1, "makeup_db":18}),
            ),
            (
                "limiter",
                json!({"input_db":18, "ceiling_db":-12, "release_ms":10}),
            ),
            (
                "gate",
                json!({"range_db":80, "threshold_db":0, "release_ms":10}),
            ),
            (
                "delay",
                json!({"feedback":95, "time_ms":1, "mix":100, "mode":1}),
            ),
            (
                "reverb",
                json!({"decay":12, "size":100, "damping":0, "mix":100, "mode":2}),
            ),
            (
                "chorus",
                json!({"rate_hz":1.2, "depth_ms":6, "delay_ms":15, "feedback":20, "mix":50}),
            ),
            (
                "gain",
                json!({"gain_db":3, "pan":-25, "invert_phase":1, "mono":0}),
            ),
        ];
        for rate in [44100, 48000, 96000] {
            let input: Vec<Frame> = (0..40000_u32)
                .map(|i| {
                    let noise =
                        i.wrapping_mul(1_103_515_245).wrapping_add(12345) as f32 / u32::MAX as f32;
                    [noise * 2.0 - 1.0, (i as f32 * 0.017).sin()]
                })
                .collect();
            for (kind, params) in &cases {
                let mut block = input.clone();
                prepare(kind, params.clone(), rate).process(&mut block, None);
                assert!(
                    block
                        .iter()
                        .all(|f| f.iter().all(|s| s.is_finite() && s.abs() < 100.0)),
                    "{kind}"
                );
                for size in [128, 256, 512, 1024] {
                    let mut interrupted = input.clone();
                    let mut dsp = prepare(kind, params.clone(), rate);
                    for buffer in interrupted.chunks_mut(size) {
                        dsp.process(buffer, None);
                    }
                    assert_eq!(block, interrupted, "{kind} {rate} Hz / {size}");
                }
                let mut quiet = [[0.0; 2]; 4096];
                prepare(kind, params.clone(), rate).process(&mut quiet, None);
                assert!(quiet.iter().all(|&f| f == [0.0; 2]), "{kind}");
            }
        }
    }

    #[test]
    fn validation_rejects_invalid_known_values_and_skips_unknown_versions() {
        assert!(instance("delay", json!({"sync":2.5})).validate().is_err());
        assert!(
            instance("delay", json!({"feedback":96}))
                .validate()
                .is_err()
        );
        assert!(instance("eq", json!({"bell1_db":"3"})).validate().is_err());
        let mut future = instance("delay", json!({"feedback":"expression"}));
        future.version = 2;
        assert!(future.validate().is_ok());
        assert!(Effect::prepare(&future, 48000, 120.0).is_none());
    }

    #[test]
    #[ignore = "DSP throughput benchmark; run in release mode"]
    fn fx_dsp_benchmark() {
        use std::time::Instant;

        const RATE: u32 = 48000;
        const BLOCK: usize = 256;
        const TRACKS: usize = 8;
        let count = 60 * RATE as usize / BLOCK;
        let chain = Chain {
            version: 1,
            bypass: false,
            chain: vec![
                instance(
                    "eq",
                    json!({"hp_on":1, "low_db":2, "bell1_db":-2, "bell2_db":3, "bell3_db":1, "high_db":-2, "lp_on":1}),
                ),
                instance("compressor", json!({})),
                instance("reverb", json!({})),
            ],
        };
        let mut processors: Vec<_> = (0..TRACKS).map(|_| chain.prepare(RATE, 120.0)).collect();
        let mut samples = Vec::with_capacity(count);
        for block in 0..count {
            let mut input = std::array::from_fn::<_, TRACKS, _>(|track| {
                std::array::from_fn::<_, BLOCK, _>(|i| {
                    let phase = (block * BLOCK + i) as f32 * (0.021 + track as f32 * 0.001);
                    [phase.sin() * 0.3, phase.cos() * 0.2]
                })
            });
            let start = Instant::now();
            let mut result = [[0.0; 2]; BLOCK];
            for (dsp, buffer) in processors.iter_mut().zip(&mut input) {
                dsp.process(buffer, None);
                for (dst, src) in result.iter_mut().zip(buffer) {
                    dst[0] += src[0];
                    dst[1] += src[1];
                }
            }
            std::hint::black_box(result);
            samples.push(start.elapsed().as_secs_f64() * 1000.0);
        }
        samples.sort_by(f64::total_cmp);
        let budget = BLOCK as f64 / f64::from(RATE) * 1000.0;
        let missed = samples.iter().filter(|&&elapsed| elapsed > budget).count();
        println!(
            "{TRACKS} stereo tracks at {RATE} Hz / {BLOCK} frames, {count} blocks: p50 {:.3} ms, p99 {:.3} ms, max {:.3} ms; {missed} > {budget:.3} ms",
            samples[count / 2],
            samples[count * 99 / 100],
            samples[count - 1],
        );
    }
}
