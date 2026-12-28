//! Audio interface: what should be heard, independent of how it is played.
//!
//! The simulation emits [`SoundEvent`]s and continuous parameters. An
//! [`AudioEngine`] renders them. The web client plays sound with
//! Web Audio in `web/js/audio.js`; the desktop client plays [`Synth`].
//! Positions and velocities use the NED world frame.

mod synth;

pub use synth::{
    EngineTimbre, ROAR_PEAK, Shot, Synth, SynthInput, mach_wave_directivity, shock_noise_peak,
};

use std::fmt;

use glam::DVec3;

/// Speed of sound used for Doppler, in m/s (sea-level standard day).
pub const SPEED_OF_SOUND: f64 = 340.29;

/// Errors reported by an audio engine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AudioError {
    /// Browsers block audio until the user interacts with the page.
    NotUnlocked,
    /// The sound asset has not been loaded.
    MissingSound(SoundId),
    /// The platform refused to provide an output device.
    DeviceUnavailable(String),
}

impl fmt::Display for AudioError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotUnlocked => f.write_str("audio is locked until the user interacts"),
            Self::MissingSound(id) => write!(f, "sound {} is not loaded", id.0),
            Self::DeviceUnavailable(reason) => write!(f, "no audio device: {reason}"),
        }
    }
}

impl std::error::Error for AudioError {}

/// Identifier of a loaded sound asset.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SoundId(pub u32);

/// Mixer channel, each with its own volume.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MixBus {
    /// Own-ship and other engines.
    Engine,
    /// Guns, missiles and explosions.
    Weapons,
    /// Warnings, clicks and lock tones.
    Cockpit,
    /// Radio and voice.
    Voice,
    /// Menu sounds and music.
    Interface,
}

/// The pilot's ears.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Listener {
    /// World position in metres.
    pub position: DVec3,
    /// World velocity in m/s.
    pub velocity: DVec3,
}

/// A positioned source of sound.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Emitter {
    /// World position in metres.
    pub position: DVec3,
    /// World velocity in m/s.
    pub velocity: DVec3,
    /// Distance in metres inside which the sound is at full volume.
    pub reference_distance: f64,
}

impl Emitter {
    /// Inverse-distance gain in `0..=1`.
    pub fn gain(&self, listener: &Listener) -> f64 {
        let reference = self.reference_distance.max(1.0);
        reference / self.position.distance(listener.position).max(reference)
    }

    /// Doppler pitch ratio, limited to `0.25..=4.0`.
    ///
    /// The limit keeps playback rates usable when a source approaches at or
    /// above the speed of sound.
    pub fn doppler(&self, listener: &Listener) -> f64 {
        let Some(to_listener) = (listener.position - self.position).try_normalize() else {
            return 1.0;
        };
        let source_speed = self.velocity.dot(to_listener);
        let listener_speed = listener.velocity.dot(to_listener);
        let denominator = (SPEED_OF_SOUND - source_speed).max(1.0);
        ((SPEED_OF_SOUND - listener_speed) / denominator).clamp(0.25, 4.0)
    }
}

/// Discrete sounds raised by the simulation or the interface.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SoundEvent {
    /// A weapon fired at a position.
    WeaponFired(Emitter),
    /// Something exploded.
    Explosion(Emitter),
    /// Own aircraft was hit; severity is in `0..=1`.
    HullImpact {
        /// Severity of the impact.
        severity: f64,
    },
    /// A cockpit warning started or stopped.
    Warning {
        /// Tone to control.
        tone: WarningTone,
        /// Whether the tone should sound.
        active: bool,
    },
    /// A menu or cockpit control was used.
    InterfaceClick,
}

/// Looping cockpit tones.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WarningTone {
    /// Approaching the stall.
    Stall,
    /// An enemy radar has locked the aircraft.
    RadarLock,
    /// A missile is inbound.
    MissileLaunch,
    /// Terrain ahead.
    PullUp,
    /// Fuel is low.
    LowFuel,
}

/// Continuous inputs for engine and wind synthesis.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct EngineSound {
    /// Spool speed as a fraction of maximum.
    pub spool: f64,
    /// Whether the afterburner is lit.
    pub afterburner: bool,
    /// Dynamic pressure in pascals; drives wind noise.
    pub dynamic_pressure: f64,
}

/// Synthesis parameters for the engine and airflow, derived from [`EngineSound`].
///
/// The browser feeds these straight into its oscillators, filters and gains.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct EngineMix {
    /// Fundamental of the turbine whine in hertz.
    pub whine_frequency: f64,
    /// Level of the turbine whine in `0..=1`.
    pub whine_gain: f64,
    /// Cut-off of the exhaust roar low-pass filter in hertz.
    pub roar_cutoff: f64,
    /// Level of the exhaust roar in `0..=1`.
    pub roar_gain: f64,
    /// Level of the afterburner rumble in `0..=1`.
    pub rumble_gain: f64,
    /// Level of the wind noise in `0..=1`.
    pub wind_gain: f64,
}

impl EngineMix {
    /// Computes the mix. Inputs outside their range are clamped.
    pub fn new(engine: &EngineSound) -> Self {
        let spool = engine.spool.clamp(0.0, 1.0);
        let reheat = if engine.afterburner { 1.0 } else { 0.0 };
        let wind = (engine.dynamic_pressure.max(0.0) / 60_000.0).min(1.0);
        Self {
            whine_frequency: 420.0 + 1_900.0 * spool.powf(1.3),
            whine_gain: 0.10 + 0.22 * spool,
            roar_cutoff: 160.0 + 620.0 * spool + 500.0 * reheat,
            roar_gain: 0.12 + 0.48 * spool * spool,
            rumble_gain: 0.75 * reheat,
            wind_gain: wind.sqrt() * 0.5,
        }
    }
}

/// An audio backend.
pub trait AudioEngine {
    /// Starts output. Call this from a user-gesture handler in browsers.
    fn unlock(&mut self) -> Result<(), AudioError>;

    /// Sets a channel volume in `0..=1`.
    fn set_volume(&mut self, bus: MixBus, volume: f64);

    /// Plays or updates a discrete sound.
    fn play(&mut self, event: SoundEvent) -> Result<(), AudioError>;

    /// Updates the listener and continuous engine sound once per frame.
    fn update(&mut self, listener: &Listener, engine: &EngineSound);
}

/// Silent engine that records events. Used in headless tests.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct NullAudioEngine {
    unlocked: bool,
    events: Vec<SoundEvent>,
}

impl NullAudioEngine {
    /// Events accepted so far, oldest first.
    pub fn events(&self) -> &[SoundEvent] {
        &self.events
    }
}

impl AudioEngine for NullAudioEngine {
    fn unlock(&mut self) -> Result<(), AudioError> {
        self.unlocked = true;
        Ok(())
    }

    fn set_volume(&mut self, _bus: MixBus, _volume: f64) {}

    fn play(&mut self, event: SoundEvent) -> Result<(), AudioError> {
        if !self.unlocked {
            return Err(AudioError::NotUnlocked);
        }
        self.events.push(event);
        Ok(())
    }

    fn update(&mut self, _listener: &Listener, _engine: &EngineSound) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn engine_mix_follows_spool_and_afterburner() {
        let mix = |spool, afterburner| {
            EngineMix::new(&EngineSound {
                spool,
                afterburner,
                dynamic_pressure: 20_000.0,
            })
        };
        let (idle, military, reheat) = (mix(0.1, false), mix(1.0, false), mix(1.0, true));
        assert!(military.whine_frequency > 2.0 * idle.whine_frequency);
        assert!(military.roar_gain > idle.roar_gain);
        assert_eq!(military.rumble_gain, 0.0);
        assert!(reheat.rumble_gain > 0.5 && reheat.roar_cutoff > military.roar_cutoff);
        assert_eq!(mix(f64::INFINITY, false), military);
    }

    fn emitter(distance: f64, speed: f64) -> Emitter {
        Emitter {
            position: DVec3::X * distance,
            velocity: DVec3::X * speed,
            reference_distance: 10.0,
        }
    }

    #[test]
    fn gain_halves_when_distance_doubles() {
        let listener = Listener::default();
        assert_eq!(emitter(5.0, 0.0).gain(&listener), 1.0);
        let near = emitter(100.0, 0.0).gain(&listener);
        let far = emitter(200.0, 0.0).gain(&listener);
        assert!((near / far - 2.0).abs() < 1e-12);
    }

    #[test]
    fn doppler_raises_approaching_and_lowers_receding_sources() {
        let listener = Listener::default();
        assert!(emitter(500.0, -100.0).doppler(&listener) > 1.0);
        assert!(emitter(500.0, 100.0).doppler(&listener) < 1.0);
        assert_eq!(emitter(500.0, -900.0).doppler(&listener), 4.0);
    }

    #[test]
    fn events_are_refused_until_audio_is_unlocked() {
        let mut engine = NullAudioEngine::default();
        assert_eq!(
            engine.play(SoundEvent::InterfaceClick),
            Err(AudioError::NotUnlocked)
        );
        engine.unlock().unwrap();
        engine.play(SoundEvent::InterfaceClick).unwrap();
        assert_eq!(engine.events(), [SoundEvent::InterfaceClick]);
    }
}
