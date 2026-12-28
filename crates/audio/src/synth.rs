//! Real-time synthesis of a supersonic fighter and its weapons.
//!
//! The mix follows what full-scale measurements of tactical jets report:
//!
//! * the exhaust radiates broadband mixing noise that peaks near 125 Hz and is
//!   strongest 40° to 60° off the tail, where Mach waves leave the plume;
//! * at high power the pressure has steep positive shocks, heard as crackle;
//! * shock cells add broadband shock-associated noise at `U_c / L` with a
//!   Doppler factor, which dominates towards the front;
//! * the fan and compressor whine is heard mostly from ahead.
//!
//! Levels are chosen by ear and are not calibrated. No recordings are used.

use std::f32::consts::TAU;

/// Peak frequency of the aft mixing noise in hertz.
pub const ROAR_PEAK: f64 = 125.0;

/// Continuous inputs, set once per frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SynthInput {
    /// Spool speed in `0..=1`.
    pub spool: f64,
    /// Afterburner intensity in `0..=1`.
    pub reheat: f64,
    /// Dynamic pressure in pascals.
    pub dynamic_pressure: f64,
    /// Angle between the nose and the listener, in radians; π is dead aft.
    pub aspect: f64,
    /// Distance gain of the own engine in `0..=1`.
    pub engine_gain: f64,
    /// Length of one shock cell in metres.
    pub shock_cell: f64,
    /// Whether the listener sits in the cockpit.
    pub inside: bool,
    /// Whether the gun fires.
    pub gun: bool,
    /// Missile seeker: 0 silent, 1 searching, 2 locked.
    pub seeker: u8,
    /// Seconds between warning beeps; zero is silent.
    pub warning_interval: f64,
    /// Ground speed on the wheels in m/s; zero in the air.
    pub rolling: f64,
    /// Engine speed of a car as a share of its limit; zero without a car.
    pub motor: f64,
    /// Master volume in `0..=1`.
    pub volume: f64,
    /// Flight Mach number, `0` to about `20`.
    pub mach: f32,
    /// Air density divided by the sea-level standard density, `1` down to `0` in space.
    pub air_density_ratio: f32,
    /// Light-speed (warp) blend in `0..=1`.
    pub warp: f32,
    /// Character of the engines.
    pub timbre: EngineTimbre,
}

/// Character of an aircraft's engines, which shapes the roar and the whine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum EngineTimbre {
    /// One small, fast-spooling engine: a sharp high whine.
    #[default]
    LightFighter,
    /// Two large engines: a heavy beat between them and a deeper roar.
    HeavyFighter,
    /// Many engines: a deep, slow multi-engine rumble.
    Bomber,
    /// Ramjet or scramjet: a screaming shock cone and a resonant howl.
    Hypersonic,
    /// Rocket: a broadband roar without turbine tones.
    Rocket,
}

/// Sound of one engine character, as multipliers of the base fighter.
#[derive(Debug, Clone, Copy)]
struct Timbre {
    /// Shift of the roar peak and the sub-bass.
    depth: f32,
    /// Level of the sub-bass.
    sub: f32,
    /// Shift of the fan and compressor tones.
    whine_pitch: f32,
    /// Level of the fan and compressor tones.
    whine: f32,
    /// Beat between engines, in hertz; zero for none.
    beat: f32,
    /// Level of the beat.
    beat_depth: f32,
    /// Level of the shock-cone scream.
    scream: f32,
    /// Share of the roar that stays in thin air, as for a rocket.
    vacuum: f32,
}

impl EngineTimbre {
    fn params(self) -> Timbre {
        match self {
            Self::LightFighter => Timbre {
                depth: 1.0,
                sub: 1.0,
                whine_pitch: 1.0,
                whine: 1.3,
                beat: 0.0,
                beat_depth: 0.0,
                scream: 0.0,
                vacuum: 0.0,
            },
            Self::HeavyFighter => Timbre {
                depth: 0.9,
                sub: 1.25,
                whine_pitch: 0.92,
                whine: 0.95,
                beat: 2.6,
                beat_depth: 0.16,
                scream: 0.0,
                vacuum: 0.0,
            },
            Self::Bomber => Timbre {
                depth: 0.72,
                sub: 1.6,
                whine_pitch: 0.7,
                whine: 0.45,
                beat: 1.3,
                beat_depth: 0.24,
                scream: 0.0,
                vacuum: 0.0,
            },
            Self::Hypersonic => Timbre {
                depth: 0.95,
                sub: 1.1,
                whine_pitch: 1.15,
                whine: 0.6,
                beat: 0.0,
                beat_depth: 0.0,
                scream: 1.0,
                vacuum: 0.1,
            },
            Self::Rocket => Timbre {
                depth: 0.8,
                sub: 1.7,
                whine_pitch: 1.0,
                whine: 0.08,
                beat: 0.0,
                beat_depth: 0.0,
                scream: 0.35,
                vacuum: 0.85,
            },
        }
    }
}

/// Smooth step from 0 at `low` to 1 at `high`.
fn ramp(low: f32, high: f32, x: f32) -> f32 {
    let t = ((x - low) / (high - low)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

impl Default for SynthInput {
    fn default() -> Self {
        Self {
            spool: 0.0,
            reheat: 0.0,
            dynamic_pressure: 0.0,
            aspect: 2.4,
            engine_gain: 1.0,
            shock_cell: 1.2,
            inside: false,
            gun: false,
            seeker: 0,
            warning_interval: 0.0,
            rolling: 0.0,
            motor: 0.0,
            volume: 0.8,
            mach: 0.0,
            air_density_ratio: 1.0,
            warp: 0.0,
            timbre: EngineTimbre::LightFighter,
        }
    }
}

/// One-shot sounds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shot {
    /// Warhead or aircraft exploding.
    Explosion,
    /// Rocket motor lighting and leaving.
    Missile,
    /// Flare cartridge.
    Flare,
    /// Damage to the own aircraft.
    Impact,
    /// Landing gear doors, hydraulics and lock.
    Gear,
    /// Tyres spinning up at touchdown.
    Screech,
    /// Afterburner ignition.
    Ignition,
    /// Short confirmation tone.
    Beep,
    /// Passing Mach 1: an N-wave double crack with a deep boom.
    SonicBoom,
}

/// Relative strength of Mach-wave radiation at an angle from the nose.
///
/// A lobe around 130°, normalised to 1; a quarter is left ahead of the jet.
pub fn mach_wave_directivity(aspect: f64) -> f64 {
    let lobe = ((aspect.to_degrees() - 130.0) / 28.0).powi(2);
    0.25 + 0.75 * (-0.5 * lobe).exp()
}

/// Peak frequency of broadband shock-associated noise in hertz.
///
/// `f = U_c / (L·(1 − M_c·cos θ))` (Harper-Bourne and Fisher), with θ measured
/// from the jet axis downstream and `U_c` the eddy convection speed.
pub fn shock_noise_peak(shock_cell: f64, convection_speed: f64, aspect: f64) -> f64 {
    let cos_downstream = (std::f64::consts::PI - aspect).cos();
    let doppler = (1.0 - convection_speed / crate::SPEED_OF_SOUND * cos_downstream).abs();
    convection_speed / (shock_cell.max(0.2) * doppler.max(0.35))
}

/// Two-pole state-variable filter.
#[derive(Debug, Clone, Copy, Default)]
struct Filter {
    low: f32,
    band: f32,
}

impl Filter {
    /// Returns the low-pass and band-pass outputs.
    fn run(&mut self, input: f32, frequency: f32, q: f32, rate: f32) -> (f32, f32) {
        let g = (std::f32::consts::PI * (frequency / rate).clamp(0.000_1, 0.45)).tan();
        let k = 1.0 / q;
        let a = 1.0 / (1.0 + g * (g + k));
        let v3 = input - self.low;
        let v1 = a * self.band + a * g * v3;
        let v2 = self.low + g * v1;
        self.band = 2.0 * v1 - self.band;
        self.low = 2.0 * v2 - self.low;
        (v2, v1 * k)
    }
}

#[derive(Debug, Clone, Copy)]
struct Voice {
    kind: Shot,
    /// Seconds since the start; negative while the sound travels.
    age: f32,
    gain: f32,
    pan: f32,
    phase: f32,
    filters: [Filter; 2],
}

impl Voice {
    fn length(kind: Shot) -> f32 {
        match kind {
            Shot::Explosion => 3.6,
            Shot::Missile => 3.0,
            Shot::Flare => 0.35,
            Shot::Impact => 0.4,
            Shot::Gear => 2.2,
            Shot::Screech => 0.55,
            Shot::Ignition => 1.1,
            Shot::Beep => 0.07,
            Shot::SonicBoom => 1.9,
        }
    }

    fn sample(&mut self, noise: f32, rate: f32) -> f32 {
        let t = self.age;
        let [a, b] = &mut self.filters;
        let mut tone = |frequency: f32| {
            self.phase = (self.phase + frequency / rate).fract();
            (self.phase * TAU).sin()
        };
        match self.kind {
            Shot::Explosion => {
                let crack = a.run(noise, 2_600.0 * (-t * 5.0).exp() + 90.0, 0.7, rate).0;
                let boom = b.run(noise, 70.0 + 160.0 * (-t * 3.0).exp(), 1.1, rate).0;
                let thump = tone(34.0 + 50.0 * (-t * 9.0).exp());
                2.2 * crack * (-t * 4.0).exp()
                    + 6.0 * boom * (-t * 1.3).exp()
                    + 0.9 * thump * (-t * 2.6).exp()
            }
            Shot::Missile => {
                let rise = (t * 14.0).min(1.0);
                let hiss = a
                    .run(noise, 3_200.0 * (-t * 0.9).exp() + 300.0, 0.8, rate)
                    .1;
                let roar = b.run(noise, 420.0 * (-t * 0.5).exp() + 60.0, 0.9, rate).0;
                rise * (-t * 1.3).exp() * (1.5 * hiss + 4.0 * roar)
            }
            Shot::Flare => {
                // A crisp pyrotechnic pop, then the burning hiss.
                let pop = b
                    .run(noise, 2_400.0 * (-t * 40.0).exp() + 500.0, 1.1, rate)
                    .0;
                let hiss = a.run(noise, 4_200.0, 0.7, rate).1;
                let body = (-t * 60.0).exp();
                pop * body * 7.0
                    + tone(180.0) * (-t * 45.0).exp() * 0.8
                    + hiss * (t * 120.0).min(1.0) * (-t * 9.0).exp() * 0.9
            }
            Shot::Impact => {
                let clang = a.run(noise, 900.0, 5.0, rate).1;
                (clang * 1.8 + tone(140.0) * 0.8) * (-t * 13.0).exp()
            }
            Shot::Gear => {
                // Pump whine, then the locks close.
                let pump = tone(210.0 + 30.0 * (t * 3.0).sin()) * 0.10 * (1.0 - t / 2.2).max(0.0);
                let flow = a.run(noise, 700.0, 1.2, rate).1 * 0.16;
                let clunk = |at: f32| {
                    if t >= at {
                        (-(t - at) * 24.0).exp()
                    } else {
                        0.0
                    }
                };
                let hit = clunk(0.02) + 1.3 * clunk(1.72) + clunk(1.86);
                pump + flow + b.run(noise, 130.0, 2.2, rate).0 * hit * 6.0
            }
            Shot::Screech => {
                // Rubber chirps as the tyres spin up, and the oleo takes the weight.
                let slide = 1_250.0 - 500.0 * t;
                let chirp = 0.65 + 0.35 * (t * 38.0 * TAU).sin();
                let rubber = a.run(noise, slide, 9.0, rate).1 + 0.5 * tone(slide);
                let oleo = b.run(noise, 58.0, 1.3, rate).0 * (-t * 9.0).exp() * 7.0;
                let thump = tone(42.0 - 14.0 * t) * (-t * 11.0).exp() * 0.9;
                rubber * chirp * (t * 80.0).min(1.0) * (-t * 7.0).exp() * 1.3 + oleo + thump
            }
            Shot::SonicBoom => {
                // N-wave: a sharp rise, a linear fall through zero and a sharp
                // recovery, the pressure signature of a supersonic aircraft.
                let width = 0.085;
                let n_wave = if t < width {
                    1.0 - 2.0 * t / width
                } else {
                    0.0
                };
                let edge = |at: f32| {
                    if t >= at {
                        (-(t - at) * 260.0).exp()
                    } else {
                        0.0
                    }
                };
                let crack = a.run(noise, 1_800.0, 0.8, rate).1 * (edge(0.0) + 0.8 * edge(width));
                let boom = b.run(noise, 48.0 + 40.0 * (-t * 3.0).exp(), 1.2, rate).0;
                let slap = a.run(noise, 600.0 * (-t * 2.0).exp() + 120.0, 0.6, rate).0;
                let after = (t - width).max(0.0);
                n_wave * 0.95
                    + crack * 2.4
                    + boom * 7.0 * (t * 90.0).min(1.0) * (-t * 2.4).exp()
                    + tone(31.0) * (-t * 3.0).exp() * 0.55
                    + slap * 2.2 * (-after * 3.2).exp() * f32::from(t >= width)
            }
            Shot::Ignition => {
                let bang = b.run(noise, 180.0 * (-t * 3.0).exp() + 45.0, 1.4, rate).0;
                6.0 * bang * (-t * 4.5).exp() + 0.9 * tone(48.0) * (-t * 6.0).exp()
            }
            Shot::Beep => tone(1_900.0) * 0.4,
        }
    }
}

/// Generates the whole soundscape as interleaved stereo.
#[derive(Debug, Clone)]
pub struct Synth {
    rate: f32,
    input: SynthInput,
    seed: u32,
    spool: f32,
    reheat: f32,
    roar: [Filter; 4],
    shock: [Filter; 2],
    wind: [Filter; 2],
    gun: [Filter; 2],
    crackle: f32,
    crackle_step: f32,
    whine: [f32; 4],
    gun_phase: f32,
    gun_level: f32,
    seeker_phase: f32,
    warning_clock: f32,
    warning_phase: f32,
    flicker: f32,
    motor: f32,
    motor_phase: f32,
    motor_filter: Filter,
    voices: Vec<Voice>,
    extra: [Filter; 4],
    beat_phase: f32,
    hyper_phase: [f32; 3],
    warp_phase: f32,
    warp_clock: f32,
    scream_phase: f32,
}

impl Synth {
    /// Most one-shot sounds that play at once.
    const MAX_VOICES: usize = 24;

    /// Creates a silent synthesiser for an output rate in hertz.
    pub fn new(sample_rate: f32) -> Self {
        Self {
            rate: sample_rate,
            input: SynthInput {
                volume: 0.0,
                ..SynthInput::default()
            },
            seed: 0x9E37_79B9,
            spool: 0.0,
            reheat: 0.0,
            roar: Default::default(),
            shock: Default::default(),
            wind: Default::default(),
            gun: Default::default(),
            crackle: 0.0,
            crackle_step: 0.0,
            whine: [0.0; 4],
            gun_phase: 0.0,
            gun_level: 0.0,
            seeker_phase: 0.0,
            warning_clock: 0.0,
            warning_phase: 0.0,
            flicker: 0.0,
            motor: 0.0,
            motor_phase: 0.0,
            motor_filter: Filter::default(),
            voices: Vec::with_capacity(Self::MAX_VOICES),
            extra: Default::default(),
            beat_phase: 0.0,
            hyper_phase: [0.0; 3],
            warp_phase: 0.0,
            warp_clock: 0.0,
            scream_phase: 0.0,
        }
    }

    /// Sets the continuous inputs. Lighting the afterburner adds its thump.
    pub fn set(&mut self, input: SynthInput) {
        if input.reheat > 0.05 && self.input.reheat <= 0.05 && input.volume > 0.0 {
            self.play(Shot::Ignition, input.engine_gain, 0.0, 0.0);
        }
        self.input = input;
    }

    /// Starts a one-shot sound after `delay` seconds. `pan` is -1 to 1.
    pub fn play(&mut self, kind: Shot, gain: f64, pan: f64, delay: f64) {
        if gain < 0.003 || self.voices.len() >= Self::MAX_VOICES {
            return;
        }
        self.voices.push(Voice {
            kind,
            age: -(delay.clamp(0.0, 8.0) as f32),
            gain: gain as f32,
            pan: pan.clamp(-1.0, 1.0) as f32,
            phase: 0.0,
            filters: Default::default(),
        });
    }

    fn noise(&mut self) -> f32 {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 17;
        self.seed ^= self.seed << 5;
        self.seed as f32 / u32::MAX as f32 * 2.0 - 1.0
    }

    /// Fills `output` with interleaved left and right samples in `-1..=1`.
    pub fn render(&mut self, output: &mut [f32]) {
        let (rate, input) = (self.rate, self.input);
        let glide = 1.0 - (-1.0 / (0.06 * rate)).exp();
        let aft = mach_wave_directivity(input.aspect) as f32;
        let ahead = (0.5 + 0.5 * input.aspect.cos()) as f32;
        let shock_peak = shock_noise_peak(input.shock_cell, 520.0, input.aspect) as f32;
        let inside = if input.inside { 1.0 } else { 0.0 };
        let gain = input.engine_gain as f32;
        let wind = ((input.dynamic_pressure / 60_000.0).clamp(0.0, 1.4) as f32).sqrt();
        let peak = ROAR_PEAK as f32;
        let timbre = input.timbre.params();
        let mach = if input.mach.is_finite() {
            input.mach.max(0.0)
        } else {
            0.0
        };
        let density = if input.air_density_ratio.is_finite() {
            input.air_density_ratio.clamp(0.0, 1.0)
        } else {
            1.0
        };
        let warp = if input.warp.is_finite() {
            input.warp.clamp(0.0, 1.0)
        } else {
            0.0
        };
        // Outside air carries the roar and the wind; thin air and space take them away.
        let air = density.powf(0.6);
        let roar_air = air + (1.0 - air) * timbre.vacuum;
        // Transonic buffet between Mach 0.92 and 1.06.
        let buffet = ramp(0.92, 0.97, mach) * (1.0 - ramp(1.01, 1.06, mach)) * air;
        // Hypersonic hum and laminar roar grow from Mach 3.5 to Mach 10 and beyond.
        let hyper = ramp(3.5, 10.0, mach) * (0.25 + 0.75 * air);
        let hyper_base = 170.0 + 26.0 * mach.min(16.0);

        for frame in output.chunks_exact_mut(2) {
            self.spool += (input.spool as f32 - self.spool) * glide;
            self.reheat += (input.reheat as f32 - self.reheat) * glide;
            let (spool, reheat) = (self.spool, self.reheat);
            let power = 0.10 + 0.50 * spool * spool + 0.75 * reheat;
            let (n1, n2) = (self.noise(), self.noise());

            // Slow turbulence keeps the roar from sounding like static noise.
            self.flicker += (n1 - self.flicker) * 9.0 / rate;
            let swell = 1.0 + 9.0 * self.flicker;

            // Aft mixing noise: a broad hump around the peak frequency.
            let shift = 0.75 + 0.25 * spool;
            // Speed and thin air move the roar; the afterburner deepens the throat.
            let mach_shift = 1.0 + 0.05 * mach.min(6.0);
            let deep = self.roar[0]
                .run(n1, peak * shift * timbre.depth * mach_shift, 0.75, rate)
                .1;
            let sub_hz = 52.0 * timbre.depth * (1.0 - 0.12 * reheat);
            let sub = self.roar[1].run(n2, sub_hz, 0.9, rate).0;
            let throat = self.extra[0].run(n2, 31.0 * timbre.depth, 1.1, rate).0
                * (0.35 * spool + 1.1 * reheat);
            let body = self.roar[2].run(n1, 360.0 + 500.0 * reheat, 0.55, rate).1;
            // Twin and multi-engine aircraft beat slowly between their engines.
            self.beat_phase = (self.beat_phase + timbre.beat / rate).fract();
            let beat =
                1.0 + timbre.beat_depth * (self.beat_phase * TAU).sin() * (0.4 + 0.6 * spool);
            let roar = (5.2 * deep
                + (5.0 * sub * (0.4 + reheat) + 6.0 * throat * timbre.sub) * timbre.sub
                + 0.75 * body)
                * power
                * (0.35 + 0.65 * aft)
                * swell
                * beat;

            // Crackle: sparse steep shocks that relax exponentially.
            let violence = (reheat * 0.9 + (spool - 0.85).max(0.0) * 1.5) * aft;
            let chance = self.noise() * 0.5 + 0.5;
            if chance < 260.0 * violence / rate {
                self.crackle_step += (0.5 + 0.9 * (n2 * 0.5 + 0.5).powi(3)) * violence;
            }
            self.crackle += (self.crackle_step - self.crackle) * 0.55;
            self.crackle_step *= 1.0 - 900.0 / rate;
            let crackle = self.crackle * 0.75;

            // Broadband shock-associated noise from the diamonds.
            let bbsan = self.shock[0].run(n2, shock_peak, 2.4, rate).1
                + 0.5 * self.shock[1].run(n1, shock_peak * 1.9, 2.2, rate).1;
            let bbsan = bbsan * reheat * 0.7 * (0.35 + 0.65 * ahead);

            // Fan and compressor tones.
            let base = (260.0 + 2_150.0 * spool.powf(1.25)) * timbre.whine_pitch;
            let mut whine = 0.0;
            for (index, ratio) in [1.0_f32, 1.31, 2.02, 2.97].into_iter().enumerate() {
                let phase = &mut self.whine[index];
                *phase = (*phase + base * ratio / rate).fract();
                whine += (*phase * TAU).sin() / (1.0 + 1.4 * index as f32);
            }
            let whine = whine
                * (0.015 + 0.055 * spool)
                * timbre.whine
                * (0.3 + 0.7 * ahead.max(inside * 0.8));

            // Shock-cone scream and scramjet resonance of hypersonic engines.
            let scream = if timbre.scream > 0.0 {
                let hz = 1_350.0 + 900.0 * spool + 700.0 * reheat;
                self.scream_phase = (self.scream_phase + hz / rate).fract();
                let tone = (self.scream_phase * TAU).sin();
                let band = self.extra[1].run(n1, hz * 1.5, 3.0, rate).1;
                (tone * 0.05 + band * 0.5) * timbre.scream * spool * (0.5 + 0.5 * reheat)
            } else {
                0.0
            };

            // The canopy passes the lows and little else.
            let muffle = 1.0 - 0.72 * inside;
            let engine = ((roar * (1.0 - 0.45 * inside) + (crackle + bbsan) * muffle) * roar_air
                + (whine + scream) * (0.35 + 0.65 * roar_air))
                * gain;

            let rush = self.wind[0].run(n2, 420.0 + 1_300.0 * wind, 0.5, rate).1;
            let rumble = self.wind[1]
                .run(n1, 60.0 + input.rolling as f32, 1.2, rate)
                .0;
            let rolling = (input.rolling as f32 / 70.0).min(1.2);
            let airflow = rush * wind * (0.22 + 0.30 * inside) * air + rumble * rolling * 2.4;

            // Airframe buffet through the transonic range.
            let shake = self.extra[2]
                .run(n2, 38.0 + 30.0 * self.flicker.abs(), 1.4, rate)
                .0;
            let buffet_noise = shake * buffet * 4.5 * (0.6 + 0.4 * inside);

            // Hypersonic plasma and scramjet harmonics with a laminar roar.
            let hypersonic = if hyper > 0.0 {
                let mut sum = 0.0;
                for (index, ratio) in [1.0_f32, 2.0, 3.01].into_iter().enumerate() {
                    let phase = &mut self.hyper_phase[index];
                    *phase = (*phase + hyper_base * ratio / rate).fract();
                    sum += (*phase * TAU).sin() / (1.0 + index as f32);
                }
                let laminar = self.extra[3]
                    .run(n1, 900.0 + 250.0 * mach.min(12.0), 0.6, rate)
                    .1;
                (sum * 0.22 + laminar * 1.2) * hyper
            } else {
                0.0
            };

            // Light speed: a harmonic sweep that rises and falls slowly.
            let warp_hum = if warp > 0.001 {
                self.warp_clock = (self.warp_clock + 0.11 / rate).fract();
                let sweep = 0.5 - 0.5 * (self.warp_clock * TAU).cos();
                let hz = 82.0 + 70.0 * sweep + 40.0 * warp;
                self.warp_phase = (self.warp_phase + hz / rate).fract();
                let p = self.warp_phase * TAU;
                let tone = p.sin() + 0.5 * (2.0 * p).sin() + 0.25 * (3.0 * p + sweep).sin();
                tone * 0.2 * warp
            } else {
                0.0
            };

            // M61: 100 shots a second merge into one ripping note.
            let wanted = if input.gun { 1.0 } else { 0.0 };
            self.gun_level += (wanted - self.gun_level) * 1.0 / (0.012 * rate);
            self.gun_phase = (self.gun_phase + 100.0 / rate).fract();
            let pulse = (-self.gun_phase * 7.0).exp();
            let blast = self.gun[0].run(n1, 1_700.0, 0.7, rate).0;
            let punch = self.gun[1].run(pulse * 2.0 - 0.3, 230.0, 1.3, rate).0;
            // Each shot adds a short low thump under the ripping note.
            let thump = (pulse * pulse * pulse) * 0.55;
            let gun = (blast * pulse * 1.5 + punch * 0.7 + thump)
                * self.gun_level
                * (0.95 - 0.25 * inside);

            // Seeker growl and warning receiver.
            let (pitch, level) = match input.seeker {
                1 => (380.0 + 70.0 * (self.seeker_phase * 0.11).sin(), 0.030),
                2 => (1_050.0, 0.045),
                _ => (0.0, 0.0),
            };
            self.seeker_phase = (self.seeker_phase + pitch / rate) % 4_096.0;
            let growl = (self.seeker_phase.fract() * TAU).sin();
            let seeker = (growl * 3.0).tanh() * level;
            self.warning_clock += 1.0 / rate;
            let interval = input.warning_interval as f32;
            if interval <= 0.0 || self.warning_clock > interval {
                self.warning_clock = 0.0;
            }
            self.warning_phase = (self.warning_phase + 1_450.0 / rate).fract();
            let beep = if interval > 0.0 && self.warning_clock < interval * 0.5 {
                (self.warning_phase * TAU).sin().signum() * 0.055
            } else {
                0.0
            };

            // A four-cylinder engine: two firings per turn, one a little uneven.
            self.motor += (input.motor as f32 - self.motor) * glide;
            let motor = if self.motor > 0.01 {
                let firing = 24.0 + 190.0 * self.motor;
                self.motor_phase = (self.motor_phase + firing * 0.5 / rate).fract();
                let bang = |shift: f32, size: f32| {
                    let t = (self.motor_phase + shift).fract();
                    size * (-t * 9.0).exp() * (t * TAU * 2.0).sin()
                };
                let pulse = bang(0.0, 1.0) + bang(0.5, 0.82) + n1 * 0.05;
                let cut = 260.0 + 1_900.0 * self.motor;
                self.motor_filter.run(pulse, cut, 0.9, rate).0 * (0.20 + 0.30 * self.motor)
            } else {
                0.0
            };

            let mono = engine
                + airflow
                + buffet_noise
                + hypersonic
                + warp_hum
                + gun
                + seeker
                + beep
                + motor;
            let (mut left, mut right) = (mono, mono);
            // Uncorrelated lows widen the exhaust.
            let wide = self.roar[3].run(self.seed as f32 / u32::MAX as f32 - 0.5, 210.0, 0.7, rate);
            let width = wide.1 * power * gain * (1.0 - 0.6 * inside);
            left += width;
            right -= width;
            for voice in &mut self.voices {
                voice.age += 1.0 / rate;
                if voice.age < 0.0 {
                    continue;
                }
                let value = voice.sample(n1, rate) * voice.gain * (1.0 - 0.3 * inside);
                left += value * (1.0 - voice.pan.max(0.0) * 0.7);
                right += value * (1.0 + voice.pan.min(0.0) * 0.7);
            }

            let master = input.volume as f32 * 0.62;
            frame[0] = (left * master).tanh();
            frame[1] = (right * master).tanh();
        }
        // Finished one-shots are dropped once per buffer, not once per sample.
        self.voices
            .retain(|voice| voice.age < Voice::length(voice.kind));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f32 = 48_000.0;

    fn render(input: SynthInput, seconds: f32) -> Vec<f32> {
        let mut synth = Synth::new(RATE);
        synth.set(input);
        let mut buffer = vec![0.0; (RATE * seconds) as usize * 2];
        synth.render(&mut buffer);
        // Skip the glide-in and the ignition thump, and keep the left channel.
        buffer[buffer.len() / 2..]
            .iter()
            .step_by(2)
            .copied()
            .collect()
    }

    fn rms(samples: &[f32]) -> f32 {
        (samples.iter().map(|s| s * s).sum::<f32>() / samples.len() as f32).sqrt()
    }

    /// Power around one frequency, averaged over short blocks.
    fn power(samples: &[f32], frequency: f32) -> f32 {
        samples
            .chunks_exact(4_800)
            .map(|block| {
                let (mut re, mut im) = (0.0, 0.0);
                for (i, s) in block.iter().enumerate() {
                    let phase = TAU * frequency * i as f32 / RATE;
                    let window = (std::f32::consts::PI * i as f32 / 4_800.0).sin().powi(2);
                    re += s * window * phase.cos();
                    im += s * window * phase.sin();
                }
                re * re + im * im
            })
            .sum()
    }

    fn reheat(aspect: f64) -> SynthInput {
        SynthInput {
            spool: 1.0,
            reheat: 1.0,
            aspect,
            volume: 0.25,
            ..SynthInput::default()
        }
    }

    #[test]
    fn afterburner_noise_peaks_near_125_hertz_behind_the_jet() {
        let samples = render(reheat(2.3), 12.0);
        let band = |center: f32| {
            (-4..=4)
                .map(|k| power(&samples, center * (1.0 + 0.04 * k as f32)))
                .sum::<f32>()
        };
        let peak = band(ROAR_PEAK as f32);
        assert!(peak > 2.0 * band(500.0), "falls off above the peak");
        assert!(peak > 30.0 * band(3_000.0));
    }

    #[test]
    fn output_is_finite_limited_and_grows_with_power() {
        let idle = SynthInput {
            spool: 0.1,
            volume: 0.25,
            ..SynthInput::default()
        };
        let quiet = render(idle, 2.0);
        let loud = render(reheat(2.3), 2.0);
        assert!(loud.iter().all(|s| s.is_finite() && s.abs() <= 1.0));
        assert!(rms(&loud) > 3.0 * rms(&quiet));
        assert_eq!(
            rms(&render(
                SynthInput {
                    volume: 0.0,
                    ..idle
                },
                0.2
            )),
            0.0
        );
    }

    #[test]
    fn crackle_skews_the_pressure_positive() {
        let samples = render(reheat(2.3), 6.0);
        let sigma = rms(&samples);
        let skew = samples.iter().map(|s| (s / sigma).powi(3)).sum::<f32>() / samples.len() as f32;
        assert!(skew > 0.05, "skewness {skew}");
    }

    #[test]
    fn directivity_and_shock_noise_follow_theory() {
        let aft = mach_wave_directivity(130f64.to_radians());
        assert!((aft - 1.0).abs() < 1e-12);
        assert!(mach_wave_directivity(0.3) < 0.3);
        // Shock noise rises in pitch from the inlet side towards the exhaust.
        let ahead = shock_noise_peak(1.2, 200.0, 0.4);
        let beside = shock_noise_peak(1.2, 200.0, 1.57);
        assert!(ahead < beside);
        assert!((beside - 200.0 / 1.2).abs() < 1.0);
    }

    #[test]
    fn one_shots_wait_for_the_sound_to_arrive() {
        let mut synth = Synth::new(RATE);
        synth.set(SynthInput {
            engine_gain: 0.0,
            volume: 0.8,
            ..SynthInput::default()
        });
        synth.play(Shot::Explosion, 1.0, -1.0, 0.5);
        let mut buffer = vec![0.0; 48_000];
        synth.render(&mut buffer);
        let before = rms(&buffer);
        synth.render(&mut buffer);
        assert!(rms(&buffer) > 20.0 * before.max(1e-4));
        for _ in 0..10 {
            synth.render(&mut buffer);
        }
        assert!(synth.voices.is_empty());
    }

    fn left(buffer: &[f32]) -> Vec<f32> {
        buffer.iter().step_by(2).copied().collect()
    }

    fn peak(samples: &[f32]) -> f32 {
        samples.iter().fold(0.0_f32, |m, s| m.max(s.abs()))
    }

    fn band(samples: &[f32], centre: f32) -> f32 {
        (-3..=3)
            .map(|k| power(samples, centre * (1.0 + 0.03 * k as f32)))
            .sum()
    }

    fn quiet_engine() -> SynthInput {
        SynthInput {
            engine_gain: 0.0,
            volume: 0.8,
            ..SynthInput::default()
        }
    }

    #[test]
    fn sonic_boom_is_a_finite_double_crack_with_a_deep_boom() {
        let mut synth = Synth::new(RATE);
        synth.set(quiet_engine());
        synth.play(Shot::SonicBoom, 1.0, 0.0, 0.0);
        let mut buffer = vec![0.0; (RATE * 2.2) as usize * 2];
        synth.render(&mut buffer);
        let samples = left(&buffer);
        assert!(samples.iter().all(|s| s.is_finite() && s.abs() <= 1.0));
        assert!(rms(&samples) > 0.02, "boom is audible: {}", rms(&samples));
        // Two shocks about 85 ms apart.
        let window = |from: f32, to: f32| {
            let a = (from * RATE) as usize;
            let b = (to * RATE) as usize;
            peak(&samples[a..b])
        };
        assert!(window(0.0, 0.02) > 0.1, "first shock");
        assert!(window(0.08, 0.11) > 0.05, "second shock");
        let low = band(&samples, 45.0);
        let high = band(&samples, 4_000.0);
        assert!(low > high, "deep boom dominates: {low} vs {high}");
        assert!(synth.voices.is_empty(), "the boom ends");
    }

    #[test]
    fn hypersonic_flight_adds_a_harmonic_hum() {
        let base = SynthInput {
            spool: 1.0,
            volume: 0.5,
            ..SynthInput::default()
        };
        let slow = render(base, 3.0);
        let fast = render(SynthInput { mach: 10.5, ..base }, 3.0);
        let fundamental = 170.0 + 26.0 * 10.5;
        let hum = |s: &[f32]| band(s, fundamental) + band(s, 2.0 * fundamental);
        assert!(fast.iter().all(|s| s.is_finite() && s.abs() <= 1.0));
        assert!(
            hum(&fast) > 4.0 * hum(&slow),
            "hum {} vs {}",
            hum(&fast),
            hum(&slow)
        );
    }

    #[test]
    fn warp_adds_a_harmonic_hum_and_blends_in() {
        let base = SynthInput {
            engine_gain: 0.0,
            volume: 0.6,
            ..SynthInput::default()
        };
        let off = render(base, 2.0);
        let on = render(SynthInput { warp: 1.0, ..base }, 2.0);
        let half = render(SynthInput { warp: 0.5, ..base }, 2.0);
        assert_eq!(rms(&off), 0.0);
        assert!(on.iter().all(|s| s.is_finite() && s.abs() <= 1.0));
        assert!(rms(&on) > 0.03, "warp hum {}", rms(&on));
        assert!(rms(&half) < rms(&on) && rms(&half) > 0.3 * rms(&on));
        let tone = band(&on, 110.0) + band(&on, 200.0) + band(&on, 300.0);
        assert!(tone > 10.0 * band(&on, 3_000.0), "harmonic sweep");
    }

    #[test]
    fn thin_air_silences_the_jet_but_not_the_rocket_or_the_warp() {
        let jet = SynthInput {
            spool: 1.0,
            reheat: 1.0,
            dynamic_pressure: 40_000.0,
            volume: 0.5,
            ..SynthInput::default()
        };
        let space = SynthInput {
            air_density_ratio: 0.0,
            ..jet
        };
        let sea = rms(&render(jet, 3.0));
        let vacuum = rms(&render(space, 3.0));
        assert!(vacuum < 0.45 * sea, "jet in space {vacuum} vs {sea}");
        let rocket = rms(&render(
            SynthInput {
                timbre: EngineTimbre::Rocket,
                ..space
            },
            3.0,
        ));
        assert!(rocket > 2.0 * vacuum, "rocket {rocket} vs jet {vacuum}");
        let warp = rms(&render(SynthInput { warp: 1.0, ..space }, 3.0));
        assert!(warp > 2.0 * vacuum, "warp {warp} vs jet {vacuum}");
    }

    #[test]
    fn engine_timbres_have_distinct_spectra() {
        let base = SynthInput {
            spool: 1.0,
            reheat: 0.6,
            volume: 0.4,
            ..SynthInput::default()
        };
        let spectrum = |timbre| {
            let s = render(SynthInput { timbre, ..base }, 4.0);
            assert!(s.iter().all(|v| v.is_finite() && v.abs() <= 1.0));
            let low = band(&s, 35.0) + band(&s, 50.0);
            let mid = band(&s, 125.0) + band(&s, 250.0);
            // How far the fan tones stand out above the noise beside them.
            let pitch = timbre.params().whine_pitch;
            let whine = [1.0, 1.31, 2.02]
                .iter()
                .map(|ratio| {
                    let f = 2_410.0 * pitch * ratio;
                    band(&s, f) / band(&s, f * 1.12)
                })
                .sum::<f32>();
            (low / mid, whine, rms(&s))
        };
        let light = spectrum(EngineTimbre::LightFighter);
        let heavy = spectrum(EngineTimbre::HeavyFighter);
        let bomber = spectrum(EngineTimbre::Bomber);
        let hyper = spectrum(EngineTimbre::Hypersonic);
        let rocket = spectrum(EngineTimbre::Rocket);
        assert!(
            bomber.0 > 1.3 * light.0,
            "bomber deeper {bomber:?} {light:?}"
        );
        assert!(heavy.0 > light.0, "heavy deeper {heavy:?} {light:?}");
        assert!(
            light.1 > bomber.1,
            "light whine sharper {light:?} {bomber:?}"
        );
        assert!(
            rocket.1 < light.1 - 0.8 && rocket.0 > 2.0 * light.0,
            "rocket has no turbine and a deep roar {rocket:?} {light:?}"
        );
        assert!(hyper.2 > 0.0 && rocket.2 > 0.0);
    }

    #[test]
    fn transonic_buffet_rumbles_only_around_mach_one() {
        let base = SynthInput {
            engine_gain: 0.0,
            volume: 0.6,
            ..SynthInput::default()
        };
        let at = |mach| rms(&render(SynthInput { mach, ..base }, 3.0));
        let (sub, trans, sup) = (at(0.6), at(0.99), at(1.6));
        assert!(trans > 5.0 * sub.max(1e-5), "{trans} vs {sub}");
        assert!(trans > 5.0 * sup.max(1e-5), "{trans} vs {sup}");
    }

    #[test]
    fn many_voices_render_in_small_buffers_without_glitches() {
        let mut synth = Synth::new(RATE);
        synth.set(SynthInput {
            spool: 0.9,
            reheat: 1.0,
            gun: true,
            seeker: 2,
            mach: 1.0,
            warp: 0.4,
            volume: 0.8,
            ..SynthInput::default()
        });
        for kind in [
            Shot::SonicBoom,
            Shot::Explosion,
            Shot::Missile,
            Shot::Flare,
            Shot::Screech,
            Shot::Gear,
            Shot::Impact,
        ] {
            for i in 0..4 {
                synth.play(kind, 1.0, 0.2 * i as f64 - 0.3, 0.05 * i as f64);
            }
        }
        assert_eq!(synth.voices.len(), Synth::MAX_VOICES);
        let mut previous = [0.0_f32; 2];
        let mut jump = 0.0_f32;
        let mut inside = 0.0_f32;
        // Odd buffer sizes cross voice lifetimes.
        for block in 0..1_800 {
            let frames = [64, 100, 255, 480, 37][block % 5];
            let mut buffer = vec![0.0; frames * 2];
            synth.render(&mut buffer);
            for (index, frame) in buffer.chunks_exact(2).enumerate() {
                for (channel, s) in frame.iter().enumerate() {
                    assert!(s.is_finite() && s.abs() <= 1.0);
                    let step = (s - previous[channel]).abs();
                    if index == 0 {
                        jump = jump.max(step);
                    } else {
                        inside = inside.max(step);
                    }
                    previous[channel] = *s;
                }
            }
        }
        assert!(
            jump <= inside * 1.05 + 1e-3,
            "buffer edges jump {jump}, inside buffers {inside}"
        );
        assert!(synth.voices.is_empty(), "voices are pruned after they end");
    }

    #[test]
    fn invalid_inputs_stay_finite() {
        let samples = render(
            SynthInput {
                spool: 1.0,
                mach: f32::NAN,
                air_density_ratio: f32::INFINITY,
                warp: -3.0,
                volume: 0.5,
                ..SynthInput::default()
            },
            1.0,
        );
        assert!(samples.iter().all(|s| s.is_finite() && s.abs() <= 1.0));
    }
}
