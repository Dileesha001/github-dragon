//! Flight over time: the pose for each frame of a behavior's seamless loop.
//!
//! Every behavior holds whole numbers of laps, wingbeats, waves, and breaths per loop, so
//! the last frame flows into the first without a jump.

use std::f64::consts::{PI, TAU};

use crate::behavior::Behavior;

/// Frames per second of every behavior's loop; GIF frame delays derive from it.
pub const FRAMES_PER_SECOND: u32 = 15;

const TAIL_BEND_PER_WAVE_STRENGTH: f64 = 0.4;
const TAIL_BEND_LAG_RADIANS: f64 = 1.4;
const TAIL_TIP_LAG_RADIANS: f64 = 2.6;
const TAIL_TIP_GAIN: f64 = 0.6;
/// A wing tip points where its root pointed this many frames earlier.
const WING_TRAIL_FRAMES: u32 = 3;
const LEG_SHARE_OF_WING_SWEEP: f64 = 0.5;
const BARBEL_SWAY_RADIANS: f64 = 0.22;
const BARBEL_SWAY_LAG_RADIANS: f64 = 0.8;

/// Roost and fire breath share this loop length.
const HOVER_FRAME_COUNT: u32 = 90;
const ROOST_DEPTH: f64 = 0.22;
/// Fire pulses and jaw openings per loop of fire breath.
const FIRE_PULSES_PER_LOOP: f64 = 3.0;
/// Soaring and skyrushing open the jaw this many times per loop.
const BREATHS_PER_LOOP: f64 = 4.0;
const BREATH_OPENING: f64 = 0.3;
const SLUMBER_FRAME_COUNT: u32 = 120;
const SLUMBER_DEPTH: f64 = 0.5;

/// The numbers behind one kind of lap flying.
struct LapStyle {
    loop_frame_count: u32,
    lap_count: f64,
    stroke_frame_count: f64,
    /// Share of each stroke cycle spent beating; the rest is a glide.
    stroke_share: f64,
    speed_lag_frames: f64,
    glide_speed: f64,
    stroke_speed_gain: f64,
    wave_frame_count: f64,
    glide_wave_strength: f64,
    stroke_wave_gain: f64,
    /// How far the wings fold in at the bottom of a downstroke.
    stroke_wing_dip: f64,
    /// How far the wings sweep back during the stroke.
    stroke_sweep_radians: f64,
    glide_sweep_radians: f64,
    /// On the clockwise lap the right wing is inside the turn and draws in this much.
    bank_extent: f64,
    ember_trail: f64,
}

/// One slow lap in eight seconds: two wingbeats, fifteen body waves.
const SOAR_STYLE: LapStyle = LapStyle {
    loop_frame_count: 120,
    lap_count: 1.0,
    stroke_frame_count: 60.0,
    stroke_share: 0.55,
    speed_lag_frames: 6.0,
    glide_speed: 0.75,
    stroke_speed_gain: 0.5,
    wave_frame_count: 8.0,
    glide_wave_strength: 0.3,
    stroke_wave_gain: 0.7,
    stroke_wing_dip: 0.35,
    stroke_sweep_radians: 0.3,
    glide_sweep_radians: 0.05,
    bank_extent: 0.1,
    ember_trail: 0.0,
};

/// Two fast laps in eight seconds: four wing bursts and twenty body waves.
const SKYRUSH_STYLE: LapStyle = LapStyle {
    loop_frame_count: 120,
    lap_count: 2.0,
    stroke_frame_count: 30.0,
    stroke_share: 0.4,
    speed_lag_frames: 3.0,
    glide_speed: 0.35,
    stroke_speed_gain: 2.2,
    wave_frame_count: 6.0,
    glide_wave_strength: 0.25,
    stroke_wave_gain: 1.1,
    stroke_wing_dip: 0.55,
    stroke_sweep_radians: 0.55,
    glide_sweep_radians: 0.2,
    bank_extent: 0.08,
    ember_trail: 1.0,
};

/// Where the dragon flies in a frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Course {
    /// Clockwise around the frame center, or along the sky's track in a sky that is not
    /// square. The head's angle is measured clockwise on screen from the right, a full
    /// turn per lap; loops start with the head at the top, or where the track starts.
    Lap {
        /// Where the head is on the lap.
        angle_radians: f64,
    },
    /// In place, in the still pose turned by the heading offset and moved by the drift.
    Hover {
        /// How far the still heading is turned.
        heading_offset_radians: f64,
        /// How far the dragon is moved from the hover center, in native pixels.
        drift_pixels: [f64; 2],
    },
}

/// How the dragon's body, wings, and tail look in one frame. Paired values list the left
/// wing, then the right, as the dragon sees them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FlightPose {
    /// Where the dragon is in the frame.
    pub course: Course,
    /// How deep in mist the dragon is, from zero in clear sky to one.
    pub depth: f64,
    /// Where the body wave is in its cycle.
    pub wave_phase_radians: f64,
    /// Multiplies the still pose's wave amplitude.
    pub wave_strength: f64,
    /// Bend along the tail's middle and its tip; the tip trails the wave.
    pub tail_bends_radians: [f64; 2],
    /// How far each wing reaches, from one fully spread down to a tucked fraction.
    pub wing_extents: [f64; 2],
    /// How far each wing is swept back from straight out.
    pub wing_sweeps_radians: [f64; 2],
    /// Bend along each wing so its tip trails its root.
    pub wing_tip_bends_radians: [f64; 2],
    /// How far the legs swing.
    pub leg_swing_radians: f64,
    /// The barbels swing together, trailing the head.
    pub barbel_sway_radians: f64,
    /// Where the fire breath is in its cycle, from zero up to one; only in fire breath.
    pub fire_phase: Option<f64>,
    /// Where the smoke wisps are in their cycle; only while roosting or slumbering.
    pub smoke_phase: Option<f64>,
    /// How many embers trail the dragon, from zero to one.
    pub ember_trail: f64,
    /// How far the jaw is open, from zero closed to one wide open.
    pub jaw_opening: f64,
}

/// The still image: hovering in clear sky with the gentle wave and wings spread.
pub(crate) const STILL_POSE: FlightPose = FlightPose {
    course: Course::Hover {
        heading_offset_radians: 0.0,
        drift_pixels: [0.0; 2],
    },
    depth: 0.0,
    wave_phase_radians: 0.8,
    wave_strength: 1.0,
    tail_bends_radians: [0.0; 2],
    wing_extents: [1.0; 2],
    wing_sweeps_radians: [0.1; 2],
    wing_tip_bends_radians: [0.0; 2],
    leg_swing_radians: 0.0,
    barbel_sway_radians: 0.0,
    fire_phase: None,
    smoke_phase: None,
    ember_trail: 0.0,
    jaw_opening: 0.0,
};

/// Frames in a behavior's loop at [`FRAMES_PER_SECOND`].
pub fn frame_count(behavior: Behavior) -> u32 {
    stretched_frame_count(behavior, 1)
}

/// Frames in a behavior's loop when each lap lasts `lap_stretch` times as long; behaviors
/// that never lap ignore it.
///
/// # Panics
///
/// If `lap_stretch` is zero.
pub fn stretched_frame_count(behavior: Behavior, lap_stretch: u32) -> u32 {
    assert!(lap_stretch > 0, "a lap lasts at least one loop");
    match behavior {
        Behavior::Soar => SOAR_STYLE.loop_frame_count * lap_stretch,
        Behavior::Skyrush => SKYRUSH_STYLE.loop_frame_count * lap_stretch,
        Behavior::Roost | Behavior::FireBreath => HOVER_FRAME_COUNT,
        Behavior::Slumber => SLUMBER_FRAME_COUNT,
    }
}

/// The pose for a frame of a behavior's loop; frame numbers wrap around the loop.
pub fn calculate_flight_pose(behavior: Behavior, frame_index: u32) -> FlightPose {
    calculate_stretched_flight_pose(behavior, frame_index, 1)
}

/// The pose for a frame when each lap lasts `lap_stretch` times as long, as
/// [`stretched_frame_count`] counts it.
///
/// # Panics
///
/// If `lap_stretch` is zero.
pub fn calculate_stretched_flight_pose(
    behavior: Behavior,
    frame_index: u32,
    lap_stretch: u32,
) -> FlightPose {
    let loop_frame_count = stretched_frame_count(behavior, lap_stretch);
    let loop_frame = frame_index % loop_frame_count;
    let drive = calculate_drive(behavior, loop_frame, lap_stretch);
    let trailing_drive = calculate_drive(
        behavior,
        (loop_frame + loop_frame_count - WING_TRAIL_FRAMES) % loop_frame_count,
        lap_stretch,
    );
    let tail_bend = TAIL_BEND_PER_WAVE_STRENGTH
        * drive.wave_strength
        * (drive.wave_phase_radians - TAIL_BEND_LAG_RADIANS).sin();
    let tail_tip_bend = TAIL_TIP_GAIN
        * TAIL_BEND_PER_WAVE_STRENGTH
        * drive.wave_strength
        * (drive.wave_phase_radians - TAIL_TIP_LAG_RADIANS).sin();
    let wing_sweeps = drive.wing_sweeps();
    let trailing_sweeps = trailing_drive.wing_sweeps();
    FlightPose {
        course: drive.course,
        depth: drive.depth,
        wave_phase_radians: drive.wave_phase_radians,
        wave_strength: drive.wave_strength,
        tail_bends_radians: [tail_bend, tail_tip_bend],
        wing_extents: drive.wing_extents(),
        wing_sweeps_radians: wing_sweeps,
        wing_tip_bends_radians: [
            trailing_sweeps[0] - wing_sweeps[0],
            trailing_sweeps[1] - wing_sweeps[1],
        ],
        leg_swing_radians: LEG_SHARE_OF_WING_SWEEP * drive.sweep_radians,
        barbel_sway_radians: BARBEL_SWAY_RADIANS
            * (drive.wave_phase_radians - BARBEL_SWAY_LAG_RADIANS).sin(),
        fire_phase: drive.fire_phase,
        smoke_phase: drive.smoke_phase,
        ember_trail: drive.ember_trail,
        jaw_opening: drive.jaw_opening,
    }
}

/// What a behavior decides for one frame; the tail, wing trail, legs, and barbels follow
/// from it the same way for every behavior.
struct Drive {
    course: Course,
    depth: f64,
    wave_phase_radians: f64,
    wave_strength: f64,
    /// How far in both wings are drawn at once (0 spread, higher folded).
    wing_dip: f64,
    /// Shared sweep back of both wings.
    sweep_radians: f64,
    /// Draws the right wing in and pushes the left out by this much.
    bank_extent: f64,
    fire_phase: Option<f64>,
    smoke_phase: Option<f64>,
    ember_trail: f64,
    jaw_opening: f64,
}

impl Drive {
    fn wing_extents(&self) -> [f64; 2] {
        [
            (1.0 - self.wing_dip + self.bank_extent).clamp(0.2, 1.0),
            (1.0 - self.wing_dip - self.bank_extent).clamp(0.2, 1.0),
        ]
    }

    fn wing_sweeps(&self) -> [f64; 2] {
        [self.sweep_radians, self.sweep_radians]
    }
}

fn calculate_drive(behavior: Behavior, loop_frame: u32, lap_stretch: u32) -> Drive {
    match behavior {
        Behavior::Soar => SOAR_STYLE.calculate_drive(loop_frame, lap_stretch),
        Behavior::Skyrush => SKYRUSH_STYLE.calculate_drive(loop_frame, lap_stretch),
        Behavior::Roost => calculate_roost_drive(loop_frame),
        Behavior::FireBreath => calculate_fire_breath_drive(loop_frame),
        Behavior::Slumber => calculate_slumber_drive(loop_frame),
    }
}

/// Hovers in place: a slow swing and drift with the given wingbeat count per loop.
fn hover_course(loop_turn: f64, swing: f64, drift: [f64; 2], sink: f64) -> Course {
    Course::Hover {
        heading_offset_radians: swing * loop_turn.sin(),
        drift_pixels: [
            -drift[0] * loop_turn.sin(),
            sink - drift[1] * (2.0 * loop_turn + 1.0).sin(),
        ],
    }
}

/// Roosts lower in mist: slow wing breaths and curling smoke.
fn calculate_roost_drive(loop_frame: u32) -> Drive {
    const WAVE_FRAME_COUNT: f64 = 15.0;
    const BREATH_FRAME_COUNT: f64 = 45.0;
    let frame = f64::from(loop_frame);
    let loop_turn = TAU * frame / f64::from(HOVER_FRAME_COUNT);
    let stroke = calculate_beat(frame, BREATH_FRAME_COUNT, 0.5);
    Drive {
        course: hover_course(loop_turn, 0.08, [3.0, 2.0], 0.0),
        depth: ROOST_DEPTH,
        wave_phase_radians: STILL_POSE.wave_phase_radians + frame * TAU / WAVE_FRAME_COUNT,
        wave_strength: 0.15 + 0.3 * stroke,
        wing_dip: 0.2 + 0.2 * stroke,
        sweep_radians: 0.25 + 0.1 * stroke,
        bank_extent: 0.0,
        fire_phase: None,
        smoke_phase: Some((2.0 * frame / f64::from(HOVER_FRAME_COUNT)).fract()),
        ember_trail: 0.0,
        jaw_opening: 0.0,
    }
}

/// Hovers proudly, beating its wings and pulsing fire from an open jaw.
fn calculate_fire_breath_drive(loop_frame: u32) -> Drive {
    const WAVE_FRAME_COUNT: f64 = 15.0;
    const WING_FRAME_COUNT: f64 = 15.0;
    let frame = f64::from(loop_frame);
    let loop_turn = TAU * frame / f64::from(HOVER_FRAME_COUNT);
    let stroke = calculate_beat(frame, WING_FRAME_COUNT, 0.6);
    let pulse = (FIRE_PULSES_PER_LOOP * loop_turn).sin().max(0.0);
    Drive {
        course: hover_course(loop_turn, 0.06, [2.0, 3.0], 0.0),
        depth: 0.0,
        wave_phase_radians: STILL_POSE.wave_phase_radians + frame * TAU / WAVE_FRAME_COUNT,
        wave_strength: 0.3 + 0.4 * stroke,
        wing_dip: 0.45 * stroke,
        sweep_radians: 0.1 + 0.3 * stroke,
        bank_extent: 0.0,
        fire_phase: Some((FIRE_PULSES_PER_LOOP * frame / f64::from(HOVER_FRAME_COUNT)).fract()),
        smoke_phase: None,
        ember_trail: 0.0,
        jaw_opening: pulse,
    }
}

/// Slumbers deep in mist: a slow breath, one lazy wing twitch, and one smoke ring.
fn calculate_slumber_drive(loop_frame: u32) -> Drive {
    const WAVE_FRAME_COUNT: f64 = 30.0;
    const TWITCH_START_FRAME: f64 = 70.0;
    const TWITCH_FRAME_COUNT: f64 = 10.0;
    let frame = f64::from(loop_frame);
    let loop_turn = TAU * frame / f64::from(SLUMBER_FRAME_COUNT);
    let twitch_fraction = (frame - TWITCH_START_FRAME) / TWITCH_FRAME_COUNT;
    let twitch = if (0.0..=1.0).contains(&twitch_fraction) {
        (PI * twitch_fraction).sin()
    } else {
        0.0
    };
    Drive {
        course: hover_course(loop_turn, 0.04, [1.5, 1.0], 4.0),
        depth: SLUMBER_DEPTH,
        wave_phase_radians: STILL_POSE.wave_phase_radians + frame * TAU / WAVE_FRAME_COUNT,
        wave_strength: 0.12 + 0.1 * (2.0 * loop_turn).sin(),
        wing_dip: 0.45 + 0.05 * loop_turn.sin() - 0.2 * twitch,
        sweep_radians: 0.4 - 0.15 * twitch,
        bank_extent: 0.0,
        fire_phase: None,
        smoke_phase: Some(frame / f64::from(SLUMBER_FRAME_COUNT)),
        ember_trail: 0.0,
        jaw_opening: 0.0,
    }
}

/// Beat strength at a frame: a smooth beat over the first part of each cycle, then
/// nothing through the glide.
fn calculate_beat(frame: f64, cycle_frame_count: f64, beat_share: f64) -> f64 {
    let cycle_fraction = frame.rem_euclid(cycle_frame_count) / cycle_frame_count;
    if cycle_fraction < beat_share {
        (PI * cycle_fraction / beat_share).sin()
    } else {
        0.0
    }
}

impl LapStyle {
    fn calculate_stroke(&self, frame: f64) -> f64 {
        calculate_beat(frame, self.stroke_frame_count, self.stroke_share)
    }

    fn calculate_drive(&self, loop_frame: u32, lap_stretch: u32) -> Drive {
        let loop_frame_count = self.loop_frame_count * lap_stretch;
        let lap_speeds: Vec<f64> = (0..loop_frame_count)
            .map(|speed_frame| {
                self.glide_speed
                    + self.stroke_speed_gain
                        * self.calculate_stroke(f64::from(speed_frame) - self.speed_lag_frames)
            })
            .collect();
        let total_speed: f64 = lap_speeds.iter().sum();
        let covered_speed: f64 = lap_speeds[..loop_frame as usize].iter().sum();
        let frame = f64::from(loop_frame);
        let stroke = self.calculate_stroke(frame);
        let wave_phase_radians =
            STILL_POSE.wave_phase_radians + frame * TAU / self.wave_frame_count;
        let breaths = BREATHS_PER_LOOP * f64::from(lap_stretch);
        let breath = (TAU * breaths * frame / f64::from(loop_frame_count))
            .sin()
            .max(0.0);
        Drive {
            course: Course::Lap {
                angle_radians: -PI / 2.0 + TAU * self.lap_count * covered_speed / total_speed,
            },
            depth: 0.0,
            wave_phase_radians,
            wave_strength: self.glide_wave_strength + self.stroke_wave_gain * stroke,
            wing_dip: self.stroke_wing_dip * stroke,
            sweep_radians: self.glide_sweep_radians + self.stroke_sweep_radians * stroke,
            bank_extent: self.bank_extent,
            fire_phase: None,
            smoke_phase: None,
            ember_trail: self.ember_trail,
            jaw_opening: BREATH_OPENING * breath * breath,
        }
    }
}
