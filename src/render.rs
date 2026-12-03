//! A winged serpentine dragon colored from its languages on a chosen body, shaded in a
//! pixel-art style with transparent surroundings.
//!
//! The body, tail spade, horns, and legs follow sampled tapered curves, with shading that
//! follows the body surface. Each wing is an arm, three finger struts, and a scalloped
//! membrane. Contribution totals set the size through
//! [`crate::dragon::calculate_growth_fraction`]: a hatchling has a big head, big eyes, and
//! nub horns, and grows into the adult shape by [`crate::dragon::YOUNG_SHAPE_CONTRIBUTIONS`].
//!
//! Every growth level shares one native canvas the size of the [`crate::sky::SkySize`]: by
//! default the square [`FRAME_WIDTH_PIXELS`] by [`FRAME_HEIGHT_PIXELS`], which the encoders
//! in [`crate::output`] scale up exactly. Laps follow the [`crate::sky`]'s lap. Anatomical
//! proportions live here; scales and palettes in [`crate::coat`]; streak mark strengths in
//! [`crate::markings`]; poses in [`crate::motion`].

use std::f64::consts::{PI, TAU};

use crate::behavior::Behavior;
use crate::coat::{CoatPaint, DragonBody, DragonCoat, EYE_COLOR, HORN_RAMP};
use crate::dragon::{
    ADULT_CONTRIBUTIONS, DragonDevelopment, YOUNG_SHAPE_CONTRIBUTIONS, calculate_growth_fraction,
};
use crate::motion::{
    Course, FlightPose, STILL_POSE, calculate_flight_pose, calculate_stretched_flight_pose,
    frame_count, stretched_frame_count,
};
use crate::sky::{Lap, SkySize};

/// Width of the default sky's native canvas, at every growth level.
pub const FRAME_WIDTH_PIXELS: u32 = 256;
/// Height of the default sky's native canvas; the default sky is square.
pub const FRAME_HEIGHT_PIXELS: u32 = FRAME_WIDTH_PIXELS;

/// A renderer-owned frame the size of its sky, with row-major RGBA pixels.
#[derive(Debug, Eq, PartialEq)]
pub struct DragonFrame {
    sky_size: SkySize,
    rgba_pixels: Vec<[u8; 4]>,
}

impl DragonFrame {
    /// The pixels as bytes, row by row from the top left, four channels per pixel: red,
    /// green, blue, alpha. The length is the canvas area times four.
    pub fn as_rgba_bytes(&self) -> &[u8] {
        self.rgba_pixels.as_flattened()
    }

    /// The size of the sky the frame was drawn in, which is the frame's size.
    pub fn sky_size(&self) -> SkySize {
        self.sky_size
    }

    /// Build a default-size frame from chosen pixels, for encoder tests that need colors
    /// no dragon has.
    #[cfg(test)]
    pub(crate) fn from_rgba_pixels(rgba_pixels: Vec<[u8; 4]>) -> Self {
        Self {
            sky_size: SkySize::default(),
            rgba_pixels,
        }
    }
}

/// Render the dragon in a centered, fixed hovering pose, colored from its languages on the
/// caller's chosen body. Identical inputs produce identical pixels without I/O, clock
/// reads, or input mutation.
pub fn render_dragon(
    dragon_development: &DragonDevelopment,
    dragon_body: DragonBody,
) -> DragonFrame {
    render_dragon_in(SkySize::default(), dragon_development, dragon_body)
}

/// Render the dragon as [`render_dragon`] does, centered in a sky of the given size.
pub fn render_dragon_in(
    sky_size: SkySize,
    dragon_development: &DragonDevelopment,
    dragon_body: DragonBody,
) -> DragonFrame {
    let anatomy = calculate_anatomy(dragon_development.total_contributions);
    render_pose(
        sky_size,
        dragon_development,
        dragon_body,
        &anatomy,
        &STILL_POSE,
        Framing::CenterOnDragon,
        None,
    )
}

/// Render one frame of a behavior's seamless loop in the default sky.
pub fn render_flight_frame(
    dragon_development: &DragonDevelopment,
    dragon_body: DragonBody,
    behavior: Behavior,
    frame_index: u32,
) -> DragonFrame {
    FlightLoop::new(
        dragon_development,
        dragon_body,
        behavior,
        SkySize::default(),
    )
    .render_frame(frame_index)
}

/// A behavior's seamless loop in a sky of any size. The lap and any hover framing are
/// worked out once, so drawing a whole loop through one `FlightLoop` is faster than
/// calling [`render_flight_frame`] for each frame.
pub struct FlightLoop<'a> {
    dragon_development: &'a DragonDevelopment,
    dragon_body: DragonBody,
    behavior: Behavior,
    sky_size: SkySize,
    anatomy: Anatomy,
    lap: Lap,
    hover_fit: Option<HoverFit>,
}

impl<'a> FlightLoop<'a> {
    /// Prepare the day's loop of a behavior in a sky of the given size.
    pub fn new(
        dragon_development: &'a DragonDevelopment,
        dragon_body: DragonBody,
        behavior: Behavior,
        sky_size: SkySize,
    ) -> Self {
        let anatomy = calculate_anatomy(dragon_development.total_contributions);
        let lap = Lap::for_day(dragon_development, sky_size, anatomy.body_length_pixels);
        let hover_fit = match calculate_flight_pose(behavior, 0).course {
            Course::Lap { .. } => None,
            Course::Hover { .. } => Some(fit_hover_loop(sky_size, behavior, &anatomy)),
        };
        Self {
            dragon_development,
            dragon_body,
            behavior,
            sky_size,
            anatomy,
            lap,
            hover_fit,
        }
    }

    /// Frames in the loop; frame numbers wrap around it.
    pub fn frame_count(&self) -> u32 {
        stretched_frame_count(self.behavior, self.lap.stretch())
    }

    /// Render one frame of the loop.
    pub fn render_frame(&self, frame_index: u32) -> DragonFrame {
        let pose = calculate_stretched_flight_pose(self.behavior, frame_index, self.lap.stretch());
        let pose_center = match (pose.course, &self.hover_fit) {
            (Course::Hover { drift_pixels, .. }, Some(hover_fit)) => [0, 1].map(|axis_index| {
                hover_fit.sweep_center[axis_index]
                    - hover_fit.drift_scales[axis_index] * drift_pixels[axis_index]
            }),
            _ => [0.0, 0.0],
        };
        render_pose(
            self.sky_size,
            self.dragon_development,
            self.dragon_body,
            &self.anatomy,
            &pose,
            Framing::At(pose_center),
            Some(&self.lap),
        )
    }
}

enum Framing {
    CenterOnDragon,
    At([f64; 2]),
}

struct HoverFit {
    sweep_center: [f64; 2],
    drift_scales: [f64; 2],
}

/// Center a hovering loop on everything the dragon covers across its frames, then shrink
/// the drift on each axis only as far as needed to keep every frame inside the frame.
fn fit_hover_loop(sky_size: SkySize, behavior: Behavior, anatomy: &Anatomy) -> HoverFit {
    const FIT_MARGIN_PIXELS: f64 = 2.5;
    let frame_bounds: Vec<([[f64; 2]; 2], [f64; 2])> = (0..frame_count(behavior))
        .map(|frame_index| {
            let pose = calculate_flight_pose(behavior, frame_index);
            let rig = build_rig(anatomy, &pose, None);
            let [mut min_corner, mut max_corner] = rig.measure_bounds();
            for extra_point in rig.calculate_extra_extent(anatomy, &pose) {
                for axis_index in 0..2 {
                    min_corner[axis_index] = min_corner[axis_index].min(extra_point[axis_index]);
                    max_corner[axis_index] =
                        max_corner[axis_index].max(extra_point[axis_index] + 1.0);
                }
            }
            let drift_pixels = match pose.course {
                Course::Hover { drift_pixels, .. } => drift_pixels,
                Course::Lap { .. } => [0.0; 2],
            };
            ([min_corner, max_corner], drift_pixels)
        })
        .collect();
    let frame_sizes = [
        f64::from(sky_size.width_pixels()),
        f64::from(sky_size.height_pixels()),
    ];
    let mut hover_fit = HoverFit {
        sweep_center: [0.0; 2],
        drift_scales: [1.0; 2],
    };
    for axis_index in 0..2 {
        let sweep_min = frame_bounds
            .iter()
            .map(|(bounds, _)| bounds[0][axis_index])
            .fold(f64::INFINITY, f64::min);
        let sweep_max = frame_bounds
            .iter()
            .map(|(bounds, _)| bounds[1][axis_index])
            .fold(f64::NEG_INFINITY, f64::max);
        let sweep_center = (sweep_min + sweep_max) / 2.0;
        let frame_half = frame_sizes[axis_index] / 2.0;
        let mut drift_scale: f64 = 1.0;
        for (bounds, drift_pixels) in &frame_bounds {
            let drift = drift_pixels[axis_index];
            let room = if drift > 0.0 {
                frame_half - FIT_MARGIN_PIXELS - (bounds[1][axis_index] - sweep_center)
            } else {
                frame_half - FIT_MARGIN_PIXELS + (bounds[0][axis_index] - sweep_center)
            };
            if drift != 0.0 {
                drift_scale = drift_scale.min(room / drift.abs());
            }
        }
        hover_fit.sweep_center[axis_index] = sweep_center;
        hover_fit.drift_scales[axis_index] = drift_scale.clamp(0.0, 1.0);
    }
    hover_fit
}

fn render_pose(
    sky_size: SkySize,
    dragon_development: &DragonDevelopment,
    dragon_body: DragonBody,
    anatomy: &Anatomy,
    pose: &FlightPose,
    framing: Framing,
    lap: Option<&Lap>,
) -> DragonFrame {
    let coat = DragonCoat::new(dragon_development, dragon_body, |along_fraction| {
        calculate_body_half_width(along_fraction, anatomy)
    });
    let rig = build_rig(anatomy, pose, lap);
    let [min_corner, max_corner] = rig.measure_bounds();
    let pose_center = match framing {
        Framing::CenterOnDragon => [
            (min_corner[0] + max_corner[0]) / 2.0,
            (min_corner[1] + max_corner[1]) / 2.0,
        ],
        Framing::At(pose_center) => pose_center,
    };
    let appearance = Appearance {
        anatomy,
        coat: &coat,
    };
    let frame_sizes = [
        f64::from(sky_size.width_pixels()),
        f64::from(sky_size.height_pixels()),
    ];
    let mut rgba_pixels = Vec::with_capacity(sky_size.pixel_count());
    for pixel_y in 0..sky_size.height_pixels() {
        for pixel_x in 0..sky_size.width_pixels() {
            let sample_position = [
                f64::from(pixel_x) + 0.5 - frame_sizes[0] / 2.0 + pose_center[0],
                f64::from(pixel_y) + 0.5 - frame_sizes[1] / 2.0 + pose_center[1],
            ];
            let is_inside_bounds = (0..2).all(|axis_index| {
                (min_corner[axis_index]..=max_corner[axis_index])
                    .contains(&sample_position[axis_index])
            });
            rgba_pixels.push(if is_inside_bounds {
                sample_dragon(&rig, sample_position, [pixel_x, pixel_y], &appearance)
            } else {
                [0; 4]
            });
        }
    }
    let mut painter = Painter {
        sky_size,
        rgba_pixels: &mut rgba_pixels,
        pose_center,
    };
    painter.paint_mouth(&rig.spine.points, dragon_body, pose.jaw_opening);
    let dragon_pixel_mask: Vec<bool> = painter
        .rgba_pixels
        .iter()
        .map(|pixel_channels| pixel_channels[3] != 0)
        .collect();
    painter.paint_barbels(&rig.barbels);
    painter.paint_outline();
    if let Some(fire_phase) = pose.fire_phase {
        painter.paint_fire(&rig.spine.points, anatomy, fire_phase, pose.jaw_opening);
    }
    if let Some(smoke_phase) = pose.smoke_phase {
        painter.paint_smoke(&rig.spine.points, smoke_phase);
    }
    if pose.ember_trail > 0.0 {
        painter.paint_embers(&rig, pose);
    }
    if pose.depth > 0.0 {
        painter.paint_depth(&dragon_pixel_mask, pose.depth);
    }
    DragonFrame {
        sky_size,
        rgba_pixels,
    }
}

const OUTLINE_COLOR: [u8; 4] = [24, 20, 37, 255];
const DITHER_RANKS: [[u8; 4]; 4] = [[0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5]];
const BARBEL_COLOR: [u8; 4] = [254, 231, 97, 255];

struct Anatomy {
    body_length_pixels: f64,
    body_width_pixels: f64,
    /// Young dragons have proportionally bigger heads.
    head_boost: f64,
    wing_reach_pixels: f64,
    horn_length_pixels: f64,
    tail_length_pixels: f64,
    eye_along_fraction: f64,
    /// Young dragons have proportionally larger eyes; adults use 1.
    eye_scale: f64,
}

struct Appearance<'a> {
    anatomy: &'a Anatomy,
    coat: &'a DragonCoat,
}

// Positions and half widths are pixels; consecutive points form tapered strokes.
#[derive(Clone, Copy)]
struct CurvePoint {
    position: [f64; 2],
    half_width_pixels: f64,
}

struct CurveSample {
    along_fraction: f64,
    lateral_pixels: f64,
    distance_pixels: f64,
    half_width_pixels: f64,
    normal_direction: [f64; 2],
}

/// A tapered stroke with its bounding box, so most pixels skip it at once.
struct Curve {
    points: Vec<CurvePoint>,
    min_corner: [f64; 2],
    max_corner: [f64; 2],
}

impl Curve {
    fn new(points: Vec<CurvePoint>) -> Self {
        let mut min_corner = [f64::INFINITY; 2];
        let mut max_corner = [f64::NEG_INFINITY; 2];
        for curve_point in &points {
            for axis_index in 0..2 {
                min_corner[axis_index] = min_corner[axis_index]
                    .min(curve_point.position[axis_index] - curve_point.half_width_pixels);
                max_corner[axis_index] = max_corner[axis_index]
                    .max(curve_point.position[axis_index] + curve_point.half_width_pixels);
            }
        }
        Self {
            points,
            min_corner,
            max_corner,
        }
    }

    // Constructed curves contain at least two points and no zero-length segments.
    fn sample(&self, sample_position: [f64; 2]) -> Option<CurveSample> {
        if (0..2).any(|axis_index| {
            sample_position[axis_index] < self.min_corner[axis_index]
                || sample_position[axis_index] > self.max_corner[axis_index]
        }) {
            return None;
        }
        let curve_points = &self.points;
        let mut closest_sample = None;
        let mut closest_distance_pixels = f64::INFINITY;
        for (segment_index, end_points) in curve_points.windows(2).enumerate() {
            let [start_point, end_point] = [end_points[0], end_points[1]];
            let segment_x = end_point.position[0] - start_point.position[0];
            let segment_y = end_point.position[1] - start_point.position[1];
            let offset_x = sample_position[0] - start_point.position[0];
            let offset_y = sample_position[1] - start_point.position[1];
            let segment_length_pixels = segment_x.hypot(segment_y);
            let segment_progress = ((offset_x * segment_x + offset_y * segment_y)
                / segment_length_pixels.powi(2))
            .clamp(0.0, 1.0);
            let distance_pixels = (offset_x - segment_progress * segment_x)
                .hypot(offset_y - segment_progress * segment_y);
            if distance_pixels >= closest_distance_pixels {
                continue;
            }
            closest_distance_pixels = distance_pixels;
            closest_sample = Some(CurveSample {
                along_fraction: (segment_index as f64 + segment_progress)
                    / (curve_points.len() - 1) as f64,
                lateral_pixels: (offset_x * segment_y - offset_y * segment_x)
                    / segment_length_pixels,
                distance_pixels,
                half_width_pixels: start_point.half_width_pixels
                    + segment_progress
                        * (end_point.half_width_pixels - start_point.half_width_pixels),
                normal_direction: [
                    segment_y / segment_length_pixels,
                    -segment_x / segment_length_pixels,
                ],
            });
        }
        closest_sample.filter(|sample| sample.distance_pixels <= sample.half_width_pixels)
    }
}

/// One wing: an arm, finger struts, and a scalloped membrane between them.
struct Wing {
    root: [f64; 2],
    reach_pixels: f64,
    arm: Curve,
    struts: Vec<Curve>,
    membrane: Vec<[f64; 2]>,
    membrane_min: [f64; 2],
    membrane_max: [f64; 2],
}

impl Wing {
    /// Whether a point is inside the membrane, and its distance to the membrane's edge.
    fn sample_membrane(&self, sample_position: [f64; 2]) -> Option<f64> {
        if (0..2).any(|axis_index| {
            sample_position[axis_index] < self.membrane_min[axis_index]
                || sample_position[axis_index] > self.membrane_max[axis_index]
        }) {
            return None;
        }
        let mut is_inside = false;
        let mut edge_distance = f64::INFINITY;
        let point_count = self.membrane.len();
        for point_index in 0..point_count {
            let from = self.membrane[point_index];
            let to = self.membrane[(point_index + 1) % point_count];
            if (from[1] > sample_position[1]) != (to[1] > sample_position[1])
                && sample_position[0]
                    < (to[0] - from[0]) * (sample_position[1] - from[1]) / (to[1] - from[1])
                        + from[0]
            {
                is_inside = !is_inside;
            }
            let segment = [to[0] - from[0], to[1] - from[1]];
            let offset = [sample_position[0] - from[0], sample_position[1] - from[1]];
            let length_squared = (segment[0] * segment[0] + segment[1] * segment[1]).max(1e-9);
            let progress = ((offset[0] * segment[0] + offset[1] * segment[1]) / length_squared)
                .clamp(0.0, 1.0);
            edge_distance = edge_distance
                .min((offset[0] - progress * segment[0]).hypot(offset[1] - progress * segment[1]));
        }
        is_inside.then_some(edge_distance)
    }
}

/// Every drawn part of the dragon in one pose.
struct Rig {
    spine: Curve,
    tail: Curve,
    horns: Vec<Curve>,
    legs: Vec<Curve>,
    claws: Vec<Curve>,
    wings: Vec<Wing>,
    barbels: Vec<[f64; 2]>,
}

impl Rig {
    /// The corners of the box that holds every part.
    fn measure_bounds(&self) -> [[f64; 2]; 2] {
        let mut min_corner = [f64::INFINITY; 2];
        let mut max_corner = [f64::NEG_INFINITY; 2];
        let mut include = |low: [f64; 2], high: [f64; 2]| {
            for axis_index in 0..2 {
                min_corner[axis_index] = min_corner[axis_index].min(low[axis_index]);
                max_corner[axis_index] = max_corner[axis_index].max(high[axis_index]);
            }
        };
        for curve in [&self.spine, &self.tail]
            .into_iter()
            .chain(&self.horns)
            .chain(&self.legs)
            .chain(&self.claws)
        {
            include(curve.min_corner, curve.max_corner);
        }
        for wing in &self.wings {
            include(wing.arm.min_corner, wing.arm.max_corner);
            include(wing.membrane_min, wing.membrane_max);
        }
        for barbel_point in &self.barbels {
            include(
                *barbel_point,
                [barbel_point[0] + 1.0, barbel_point[1] + 1.0],
            );
        }
        [min_corner, max_corner]
    }

    /// Points that effects reach, so a hover loop is framed with room for them.
    fn calculate_extra_extent(&self, anatomy: &Anatomy, pose: &FlightPose) -> Vec<[f64; 2]> {
        let mut extra_points = Vec::new();
        if pose.fire_phase.is_some() {
            let mouth = calculate_mouth_position(&self.spine.points);
            let forward = calculate_forward_direction(&self.spine.points, 0);
            let reach = anatomy.body_length_pixels * FIRE_REACH_PER_BODY_LENGTH + 6.0;
            extra_points.push([mouth[0] + forward[0] * reach, mouth[1] + forward[1] * reach]);
            extra_points.push([
                mouth[0] + forward[0] * reach - forward[1] * 8.0,
                mouth[1] + forward[1] * reach + forward[0] * 8.0,
            ]);
            extra_points.push([
                mouth[0] + forward[0] * reach + forward[1] * 8.0,
                mouth[1] + forward[1] * reach - forward[0] * 8.0,
            ]);
        }
        extra_points
    }
}

const FIRE_REACH_PER_BODY_LENGTH: f64 = 0.42;

fn calculate_anatomy(total_contributions: u64) -> Anatomy {
    const MIN_BODY_LENGTH_PIXELS: f64 = 54.0;
    const ADULT_BODY_LENGTH_PIXELS: f64 = 120.0;
    const MAX_BODY_LENGTH_PIXELS: f64 = 132.0;
    const YOUNG_BODY_WIDTH_FRACTION: f64 = 0.18;
    const ADULT_BODY_WIDTH_FRACTION: f64 = 0.205;
    const MATURE_BODY_WIDTH_GAIN: f64 = 0.03;
    const YOUNG_HEAD_BOOST: f64 = 1.32;
    const YOUNG_EYE_ALONG_FRACTION: f64 = 0.075;
    const ADULT_EYE_ALONG_FRACTION: f64 = 0.062;
    const YOUNG_EYE_SCALE: f64 = 2.1;
    let growth_fraction = calculate_growth_fraction(total_contributions);
    let adult_growth_fraction = calculate_growth_fraction(ADULT_CONTRIBUTIONS);
    let young_growth_fraction = (growth_fraction / adult_growth_fraction).min(1.0);
    let mature_growth_fraction =
        ((growth_fraction - adult_growth_fraction) / (1.0 - adult_growth_fraction)).max(0.0);
    let adult_shape_fraction =
        (growth_fraction / calculate_growth_fraction(YOUNG_SHAPE_CONTRIBUTIONS)).min(1.0);
    let body_length_pixels = MIN_BODY_LENGTH_PIXELS
        + (ADULT_BODY_LENGTH_PIXELS - MIN_BODY_LENGTH_PIXELS) * young_growth_fraction
        + (MAX_BODY_LENGTH_PIXELS - ADULT_BODY_LENGTH_PIXELS) * mature_growth_fraction;
    let body_width_fraction = interpolate(
        YOUNG_BODY_WIDTH_FRACTION,
        ADULT_BODY_WIDTH_FRACTION,
        adult_shape_fraction,
    ) + MATURE_BODY_WIDTH_GAIN * mature_growth_fraction;
    let shape = smooth_step(adult_shape_fraction);
    Anatomy {
        body_length_pixels,
        body_width_pixels: body_length_pixels * body_width_fraction,
        head_boost: interpolate(YOUNG_HEAD_BOOST, 1.0, adult_shape_fraction),
        wing_reach_pixels: body_length_pixels * interpolate(0.32, 0.42, shape),
        horn_length_pixels: body_length_pixels
            * (0.085 + 0.155 * shape * shape + 0.03 * mature_growth_fraction),
        tail_length_pixels: body_length_pixels * interpolate(0.18, 0.27, shape),
        eye_along_fraction: interpolate(
            YOUNG_EYE_ALONG_FRACTION,
            ADULT_EYE_ALONG_FRACTION,
            adult_shape_fraction,
        ),
        eye_scale: interpolate(YOUNG_EYE_SCALE, 1.15, adult_shape_fraction),
    }
}

fn interpolate(from: f64, to: f64, fraction: f64) -> f64 {
    from + (to - from) * fraction
}

/// Ease in and out across zero through one; values outside are clamped.
fn smooth_step(fraction: f64) -> f64 {
    let fraction = fraction.clamp(0.0, 1.0);
    fraction * fraction * (3.0 - 2.0 * fraction)
}

/// The dragon's width from the snout to the tail: a sculpted head, a narrower neck, broad
/// shoulders, and a long taper into the tail.
fn calculate_body_half_width(along_fraction: f64, anatomy: &Anatomy) -> f64 {
    const PROFILE: [(f64, f64); 11] = [
        (0.0, 0.4),
        (0.04, 0.62),
        (0.09, 0.95),
        (0.13, 1.0),
        (0.17, 0.5),
        (0.28, 0.46),
        (0.36, 0.85),
        (0.46, 0.95),
        (0.6, 0.62),
        (0.8, 0.34),
        (1.0, 0.16),
    ];
    const HEAD_END_FRACTION: f64 = 0.2;
    let along_fraction = along_fraction.clamp(0.0, 1.0);
    let mut width_fraction = PROFILE[PROFILE.len() - 1].1;
    for profile_pair in PROFILE.windows(2) {
        let [(start_along, start_width), (end_along, end_width)] =
            [profile_pair[0], profile_pair[1]];
        if along_fraction <= end_along {
            let blend = smooth_step((along_fraction - start_along) / (end_along - start_along));
            width_fraction = interpolate(start_width, end_width, blend);
            break;
        }
    }
    if along_fraction < HEAD_END_FRACTION {
        width_fraction *=
            1.0 + (anatomy.head_boost - 1.0) * (1.0 - along_fraction / HEAD_END_FRACTION);
    }
    anatomy.body_width_pixels / 2.0 * width_fraction
}

fn build_rig(anatomy: &Anatomy, pose: &FlightPose, lap: Option<&Lap>) -> Rig {
    let spine_points = build_spine(anatomy, pose, lap);
    let tail = Curve::new(build_tail(&spine_points, anatomy, pose));
    let horns = build_horns(&spine_points, anatomy);
    let (legs, claws) = build_legs(&spine_points, anatomy, pose);
    let wings = build_wings(&spine_points, anatomy, pose);
    let barbels = calculate_barbel_points(&spine_points, anatomy, pose.barbel_sway_radians);
    Rig {
        spine: Curve::new(spine_points),
        tail,
        horns,
        legs,
        claws,
        wings,
        barbels,
    }
}

/// The spine follows the pose's course: the still pose's fixed heading and gentle bend,
/// turned by any heading offset, or the sky's lap.
///
/// # Panics
///
/// If the pose laps and no lap is given.
fn build_spine(anatomy: &Anatomy, pose: &FlightPose, lap: Option<&Lap>) -> Vec<CurvePoint> {
    const HEADING_RADIANS: f64 = -0.08;
    const BEND_RADIANS: f64 = 0.45;
    const WAVE_AMPLITUDE_FRACTION: f64 = 0.07;
    const WAVE_CYCLES: f64 = 1.1;
    const MIN_HALF_WIDTH_PIXELS: f64 = 1.3;
    let body_length_pixels = anatomy.body_length_pixels;
    let point_count = body_length_pixels.round() as usize;
    let calculate_point_half_width = |point_index: usize| {
        calculate_body_half_width(point_index as f64 / point_count as f64, anatomy)
            .max(MIN_HALF_WIDTH_PIXELS)
    };
    let center_points = match pose.course {
        Course::Hover {
            heading_offset_radians,
            ..
        } => {
            let mut center_points = vec![CurvePoint {
                position: [0.0, 0.0],
                half_width_pixels: calculate_point_half_width(0),
            }];
            for point_index in 1..point_count {
                let backward_angle_radians = HEADING_RADIANS
                    + heading_offset_radians
                    + PI
                    + BEND_RADIANS * point_index as f64 / point_count as f64;
                let [previous_x, previous_y] = center_points[point_index - 1].position;
                center_points.push(CurvePoint {
                    position: [
                        previous_x + backward_angle_radians.cos(),
                        previous_y + backward_angle_radians.sin(),
                    ],
                    half_width_pixels: calculate_point_half_width(point_index),
                });
            }
            center_points
        }
        // Each body point sits one pixel of lap behind the one in front.
        Course::Lap { angle_radians } => {
            let lap = lap.expect("a lapping pose swims a lap");
            (0..point_count)
                .map(|point_index| CurvePoint {
                    position: lap.position_behind(angle_radians, point_index as f64),
                    half_width_pixels: calculate_point_half_width(point_index),
                })
                .collect()
        }
    };
    let mut body_spine = Vec::with_capacity(point_count);
    for (point_index, center_point) in center_points.iter().enumerate() {
        let along_fraction = point_index as f64 / point_count as f64;
        let forward_direction = calculate_forward_direction(&center_points, point_index);
        let head_wave_fraction = 0.08;
        let wave_envelope =
            head_wave_fraction + (1.0 - head_wave_fraction) * along_fraction.powi(2);
        let wave_offset = body_length_pixels
            * WAVE_AMPLITUDE_FRACTION
            * pose.wave_strength
            * wave_envelope
            * (along_fraction * TAU * WAVE_CYCLES - pose.wave_phase_radians).sin();
        body_spine.push(CurvePoint {
            position: [
                center_point.position[0] - forward_direction[1] * wave_offset,
                center_point.position[1] + forward_direction[0] * wave_offset,
            ],
            half_width_pixels: center_point.half_width_pixels,
        });
    }
    body_spine
}

/// A stroke of tapered segments starting at `root`, heading at `angle_radians` and turning
/// by `bend_radians` along its length.
fn build_stroke(
    root: [f64; 2],
    angle_radians: f64,
    bend_radians: f64,
    length_pixels: f64,
    calculate_half_width: impl Fn(f64) -> f64,
) -> Vec<CurvePoint> {
    let segment_count = (length_pixels.ceil() as usize).max(2);
    let segment_length_pixels = length_pixels / segment_count as f64;
    let mut center_position = root;
    let mut stroke_points = Vec::with_capacity(segment_count + 1);
    for point_index in 0..=segment_count {
        let along_fraction = point_index as f64 / segment_count as f64;
        stroke_points.push(CurvePoint {
            position: center_position,
            half_width_pixels: calculate_half_width(along_fraction),
        });
        let segment_angle = angle_radians + bend_radians * along_fraction;
        center_position[0] += segment_length_pixels * segment_angle.cos();
        center_position[1] += segment_length_pixels * segment_angle.sin();
    }
    stroke_points
}

/// The serpentine tail runs on from the body and ends in a sharp diamond spear-spade
/// that whips behind the wave.
fn build_tail(body_spine: &[CurvePoint], anatomy: &Anatomy, pose: &FlightPose) -> Vec<CurvePoint> {
    let tip_index = body_spine.len() - 1;
    let forward_direction = calculate_forward_direction(body_spine, tip_index);
    let backward_angle_radians = (-forward_direction[1]).atan2(-forward_direction[0]);
    let spade_half_width = anatomy.body_width_pixels * 0.34;
    let [middle_bend, tip_bend] = pose.tail_bends_radians;
    build_stroke(
        body_spine[tip_index].position,
        backward_angle_radians + middle_bend * 0.35,
        middle_bend * 0.65 + tip_bend,
        anatomy.tail_length_pixels,
        |along_fraction| {
            let stalk = 1.45 * (1.0 - along_fraction * 0.75).max(0.3);
            if along_fraction < 0.48 {
                stalk
            } else {
                let blade_progress = (along_fraction - 0.48) / 0.52;
                let diamond = if blade_progress < 0.42 {
                    blade_progress / 0.42
                } else {
                    (1.0 - blade_progress) / 0.58
                };
                (spade_half_width * diamond.powf(0.85)).max(stalk * (1.0 - blade_progress) + 0.35)
            }
        },
    )
}

/// Two swept horns flare outward from the brow and curve gracefully back alongside the neck.
fn build_horns(body_spine: &[CurvePoint], anatomy: &Anatomy) -> Vec<Curve> {
    let root_index = (0.092 * (body_spine.len() - 1) as f64).round() as usize;
    let root_point = body_spine[root_index];
    let forward_direction = calculate_forward_direction(body_spine, root_index);
    let backward_angle_radians = (-forward_direction[1]).atan2(-forward_direction[0]);
    let base_width = (anatomy.horn_length_pixels * 0.15).max(1.45);
    let mut horns = Vec::with_capacity(4);
    for body_side in [-1.0, 1.0] {
        let side_offset = root_point.half_width_pixels * 0.72 * body_side;
        let root = [
            root_point.position[0] - forward_direction[1] * side_offset,
            root_point.position[1] + forward_direction[0] * side_offset,
        ];
        horns.push(Curve::new(build_stroke(
            root,
            backward_angle_radians - body_side * 0.62,
            body_side * 0.48,
            anatomy.horn_length_pixels,
            |along_fraction| base_width * (1.0 - along_fraction * 0.78),
        )));
        // Secondary cheek hornlet behind the jaw.
        if anatomy.horn_length_pixels > 7.0 {
            let cheek_root = [
                root[0] - forward_direction[0] * 2.8 - forward_direction[1] * body_side * 1.4,
                root[1] - forward_direction[1] * 2.8 + forward_direction[0] * body_side * 1.4,
            ];
            horns.push(Curve::new(build_stroke(
                cheek_root,
                backward_angle_radians - body_side * 0.88,
                body_side * 0.25,
                anatomy.horn_length_pixels * 0.44,
                |along_fraction| base_width * 0.68 * (1.0 - along_fraction * 0.8),
            )));
        }
    }
    horns
}

/// Four clawed legs: grasping forelegs ahead of the wings and hindlegs behind them.
fn build_legs(
    body_spine: &[CurvePoint],
    anatomy: &Anatomy,
    pose: &FlightPose,
) -> (Vec<Curve>, Vec<Curve>) {
    const LEG_ROOTS: [(f64, f64, bool); 2] = [(0.19, 0.125, true), (0.58, 0.14, false)];
    let mut legs = Vec::new();
    let mut claws = Vec::new();
    for (root_along_fraction, length_fraction, is_foreleg) in LEG_ROOTS {
        let root_index = (root_along_fraction * (body_spine.len() - 1) as f64).round() as usize;
        let root_point = body_spine[root_index];
        let forward_direction = calculate_forward_direction(body_spine, root_index);
        let heading_radians = forward_direction[1].atan2(forward_direction[0]);
        let backward_angle_radians = (-forward_direction[1]).atan2(-forward_direction[0]);
        let leg_length = anatomy.body_length_pixels * length_fraction;
        for body_side in [-1.0, 1.0] {
            let side_offset = root_point.half_width_pixels * 0.82 * body_side;
            let root = [
                root_point.position[0] - forward_direction[1] * side_offset,
                root_point.position[1] + forward_direction[0] * side_offset,
            ];
            let (outward_angle, bend_radians) = if is_foreleg {
                (
                    heading_radians + body_side * (1.12 + 0.5 * pose.leg_swing_radians),
                    -body_side * 0.35,
                )
            } else {
                (
                    backward_angle_radians - body_side * (1.02 - 0.5 * pose.leg_swing_radians),
                    body_side * 0.42,
                )
            };
            let leg_points = build_stroke(
                root,
                outward_angle,
                bend_radians,
                leg_length,
                |along_fraction| {
                    (anatomy.body_width_pixels * 0.105).max(1.05) * (1.0 - 0.38 * along_fraction)
                },
            );
            let foot = leg_points[leg_points.len() - 1].position;
            let foot_angle = outward_angle + bend_radians;
            for claw_turn in [-0.48, 0.0, 0.48] {
                claws.push(Curve::new(build_stroke(
                    foot,
                    foot_angle + claw_turn,
                    0.0,
                    3.2,
                    |along_fraction| 0.75 * (1.0 - along_fraction * 0.55),
                )));
            }
            legs.push(Curve::new(leg_points));
        }
    }
    (legs, claws)
}

/// Each wing: a muscular leading arm out to a clawed wrist, four long finger spars fanning
/// from the outer wingtip across to the flank, and curved scalloped membrane arches.
fn build_wings(body_spine: &[CurvePoint], anatomy: &Anatomy, pose: &FlightPose) -> Vec<Wing> {
    const FINGER_SPECS: [(f64, f64, f64); 4] = [
        (0.94, 0.34, 0.84),
        (0.62, 0.78, 0.78),
        (0.28, 0.96, 0.68),
        (-0.04, 1.0, 0.52),
    ];
    let root_index = (0.28 * (body_spine.len() - 1) as f64).round() as usize;
    let root_point = body_spine[root_index];
    let trailing_index = (0.51 * (body_spine.len() - 1) as f64).round() as usize;
    let trailing_point = body_spine[trailing_index];
    let forward_direction = calculate_forward_direction(body_spine, root_index);
    let trailing_direction = calculate_forward_direction(body_spine, trailing_index);
    let back_direction = [-forward_direction[0], -forward_direction[1]];
    let mut wings = Vec::new();
    for (side_index, body_side) in [-1.0_f64, 1.0].into_iter().enumerate() {
        let normal = [
            -forward_direction[1] * body_side,
            forward_direction[0] * body_side,
        ];
        let sweep = pose.wing_sweeps_radians[side_index];
        let reach = anatomy.wing_reach_pixels * pose.wing_extents[side_index];
        let outward = normalize([
            normal[0] * sweep.cos() + back_direction[0] * sweep.sin(),
            normal[1] * sweep.cos() + back_direction[1] * sweep.sin(),
        ]);
        let root = [
            root_point.position[0] + normal[0] * root_point.half_width_pixels * 0.7,
            root_point.position[1] + normal[1] * root_point.half_width_pixels * 0.7,
        ];
        let arm_direction = normalize([
            outward[0] + forward_direction[0] * 0.58 * (1.0 - 0.6 * sweep),
            outward[1] + forward_direction[1] * 0.58 * (1.0 - 0.6 * sweep),
        ]);
        let wrist = [
            root[0] + arm_direction[0] * reach * 0.48,
            root[1] + arm_direction[1] * reach * 0.48,
        ];
        let tip_bend = pose.wing_tip_bends_radians[side_index];
        let mut fingertips = Vec::with_capacity(FINGER_SPECS.len());
        let mut struts = Vec::with_capacity(FINGER_SPECS.len() + 1);
        // Short forward thumb-claw spar at the wing wrist.
        let thumb_tip = [
            wrist[0] + (forward_direction[0] * 0.8 + outward[0] * 0.4) * (reach * 0.11).max(2.6),
            wrist[1] + (forward_direction[1] * 0.8 + outward[1] * 0.4) * (reach * 0.11).max(2.6),
        ];
        struts.push(Curve::new(vec![
            CurvePoint {
                position: wrist,
                half_width_pixels: 0.95,
            },
            CurvePoint {
                position: thumb_tip,
                half_width_pixels: 0.55,
            },
        ]));
        for (outward_weight, back_weight, length_fraction) in FINGER_SPECS {
            let finger_direction = normalize([
                outward[0] * outward_weight + back_direction[0] * (back_weight + tip_bend * 0.7),
                outward[1] * outward_weight + back_direction[1] * (back_weight + tip_bend * 0.7),
            ]);
            let finger_length = reach * length_fraction;
            let tip = [
                wrist[0] + finger_direction[0] * finger_length,
                wrist[1] + finger_direction[1] * finger_length,
            ];
            fingertips.push(tip);
            struts.push(Curve::new(vec![
                CurvePoint {
                    position: wrist,
                    half_width_pixels: 0.95,
                },
                CurvePoint {
                    position: tip,
                    half_width_pixels: 0.62,
                },
            ]));
        }
        let trailing_normal = [
            -trailing_direction[1] * body_side,
            trailing_direction[0] * body_side,
        ];
        let back_attachment = [
            trailing_point.position[0]
                + trailing_normal[0] * trailing_point.half_width_pixels * 0.55,
            trailing_point.position[1]
                + trailing_normal[1] * trailing_point.half_width_pixels * 0.55,
        ];
        let mut arch_anchors = fingertips;
        arch_anchors.push(back_attachment);
        let mut membrane = vec![root, wrist, arch_anchors[0]];
        for (arch_index, anchor_pair) in arch_anchors.windows(2).enumerate() {
            let [start_tip, end_tip] = [anchor_pair[0], anchor_pair[1]];
            let pull_target = if arch_index + 2 == arch_anchors.len() {
                [(wrist[0] + root[0]) * 0.5, (wrist[1] + root[1]) * 0.5]
            } else {
                wrist
            };
            for step in 1..=4 {
                let t = f64::from(step) / 4.0;
                let linear = [
                    interpolate(start_tip[0], end_tip[0], t),
                    interpolate(start_tip[1], end_tip[1], t),
                ];
                let scallop_pull = 0.28 * 4.0 * t * (1.0 - t);
                membrane.push([
                    interpolate(linear[0], pull_target[0], scallop_pull),
                    interpolate(linear[1], pull_target[1], scallop_pull),
                ]);
            }
        }
        // Close smoothly along the dragon's flank so no gap opens between wing and body.
        let mid_flank_index = ((root_index + trailing_index) / 2).min(body_spine.len() - 1);
        let mid_flank_dir = calculate_forward_direction(body_spine, mid_flank_index);
        let mid_flank_point = body_spine[mid_flank_index];
        membrane.push([
            mid_flank_point.position[0]
                - mid_flank_dir[1] * body_side * mid_flank_point.half_width_pixels * 0.45,
            mid_flank_point.position[1]
                + mid_flank_dir[0] * body_side * mid_flank_point.half_width_pixels * 0.45,
        ]);
        let mut membrane_min = [f64::INFINITY; 2];
        let mut membrane_max = [f64::NEG_INFINITY; 2];
        for membrane_point in &membrane {
            for axis_index in 0..2 {
                membrane_min[axis_index] = membrane_min[axis_index].min(membrane_point[axis_index]);
                membrane_max[axis_index] = membrane_max[axis_index].max(membrane_point[axis_index]);
            }
        }
        let arm_half_width = (anatomy.body_width_pixels * 0.12).max(1.45);
        wings.push(Wing {
            root,
            reach_pixels: (reach * 1.2).max(1.0),
            arm: Curve::new(vec![
                CurvePoint {
                    position: root,
                    half_width_pixels: arm_half_width * 1.35,
                },
                CurvePoint {
                    position: wrist,
                    half_width_pixels: arm_half_width * 0.9,
                },
            ]),
            struts,
            membrane,
            membrane_min,
            membrane_max,
        });
    }
    wings
}

fn normalize(vector: [f64; 2]) -> [f64; 2] {
    let length = vector[0].hypot(vector[1]).max(1e-9);
    [vector[0] / length, vector[1] / length]
}

/// One point per barbel pixel: long undulating whiskers flowing outward and back from the
/// snout, swung together by the sway.
fn calculate_barbel_points(
    body_spine: &[CurvePoint],
    anatomy: &Anatomy,
    sway_radians: f64,
) -> Vec<[f64; 2]> {
    const ROOT_SIDE_FRACTION: f64 = 0.82;
    let barbel_length = ((anatomy.body_length_pixels * 0.12).round() as u32).clamp(4, 15);
    let snout = body_spine[0];
    let forward_direction = calculate_forward_direction(body_spine, 0);
    let heading_radians = forward_direction[1].atan2(forward_direction[0]);
    let mut barbel_points = Vec::new();
    for body_side in [-1.0, 1.0] {
        let side_offset = snout.half_width_pixels * ROOT_SIDE_FRACTION * body_side;
        let root = [
            snout.position[0] - forward_direction[1] * side_offset
                + forward_direction[0] * snout.half_width_pixels * 0.45,
            snout.position[1]
                + forward_direction[0] * side_offset
                + forward_direction[1] * snout.half_width_pixels * 0.45,
        ];
        let mut position = root;
        for step in 1..=barbel_length {
            let progress = f64::from(step) / f64::from(barbel_length);
            let angle = heading_radians
                + body_side * (1.05 + 1.45 * progress)
                + sway_radians
                + 0.35 * (progress * 5.5 + sway_radians * 3.0).sin() * progress;
            position = [position[0] + angle.cos(), position[1] + angle.sin()];
            barbel_points.push(position);
        }
    }
    barbel_points
}

fn calculate_forward_direction(curve_points: &[CurvePoint], point_index: usize) -> [f64; 2] {
    const DIRECTION_SPAN_SAMPLES: usize = 2;
    let earlier_point = curve_points[point_index.saturating_sub(DIRECTION_SPAN_SAMPLES)].position;
    let later_point =
        curve_points[(point_index + DIRECTION_SPAN_SAMPLES).min(curve_points.len() - 1)].position;
    let tangent_x = earlier_point[0] - later_point[0];
    let tangent_y = earlier_point[1] - later_point[1];
    let tangent_length_pixels = tangent_x.hypot(tangent_y);
    [
        tangent_x / tangent_length_pixels,
        tangent_y / tangent_length_pixels,
    ]
}

/// Where the mouth opens: on the snout's center line, just inside its front.
fn calculate_mouth_position(body_spine: &[CurvePoint]) -> [f64; 2] {
    const MOUTH_FORWARD_FRACTION: f64 = 0.75;
    let snout = body_spine[0];
    let forward_direction = calculate_forward_direction(body_spine, 0);
    [0, 1].map(|axis_index| {
        snout.position[axis_index]
            + forward_direction[axis_index] * snout.half_width_pixels * MOUTH_FORWARD_FRACTION
    })
}

fn sample_dragon(
    rig: &Rig,
    sample_position: [f64; 2],
    pixel_position: [u32; 2],
    appearance: &Appearance,
) -> [u8; 4] {
    for horn in &rig.horns {
        if let Some(horn_sample) = horn.sample(sample_position) {
            return shade_bone(&horn_sample, pixel_position);
        }
    }
    if let Some(body_sample) = rig.spine.sample(sample_position) {
        return shade_body(&body_sample, pixel_position, appearance);
    }
    if let Some(tail_sample) = rig.tail.sample(sample_position) {
        return shade_tail(&tail_sample, pixel_position, appearance.coat);
    }
    for wing in &rig.wings {
        if let Some(arm_sample) = wing.arm.sample(sample_position) {
            return shade_limb(&arm_sample, pixel_position, appearance.coat);
        }
        if let Some((strut_index, strut_sample)) = wing
            .struts
            .iter()
            .enumerate()
            .find_map(|(index, strut)| strut.sample(sample_position).map(|s| (index, s)))
        {
            if strut_index == 0 {
                return shade_bone(&strut_sample, pixel_position);
            }
            return shade_strut(&strut_sample, pixel_position, appearance.coat);
        }
    }
    for wing in &rig.wings {
        if let Some(edge_distance) = wing.sample_membrane(sample_position) {
            return shade_membrane(
                wing,
                sample_position,
                edge_distance,
                pixel_position,
                appearance.coat,
            );
        }
    }
    for leg_curve in rig.legs.iter() {
        if let Some(leg_sample) = leg_curve.sample(sample_position) {
            return shade_limb(&leg_sample, pixel_position, appearance.coat);
        }
    }
    for claw in &rig.claws {
        if let Some(claw_sample) = claw.sample(sample_position) {
            return shade_bone(&claw_sample, pixel_position);
        }
    }
    [0; 4]
}

fn shade_bone(bone_sample: &CurveSample, pixel_position: [u32; 2]) -> [u8; 4] {
    if bone_sample.half_width_pixels > 1.05
        && bone_sample.distance_pixels > bone_sample.half_width_pixels - 0.72
    {
        return OUTLINE_COLOR;
    }
    let lateral_fraction =
        (bone_sample.lateral_pixels / bone_sample.half_width_pixels.max(0.5)).clamp(-1.0, 1.0);
    let cylinder = (1.0 - lateral_fraction.powi(2)).max(0.0).sqrt();
    let brightness = 0.25 + 0.45 * cylinder + 0.35 * bone_sample.along_fraction;
    choose_clean_shade(&HORN_RAMP, brightness, pixel_position)
}

fn shade_limb(limb_sample: &CurveSample, pixel_position: [u32; 2], coat: &DragonCoat) -> [u8; 4] {
    if limb_sample.distance_pixels > limb_sample.half_width_pixels - 0.72 {
        return OUTLINE_COLOR;
    }
    let lateral_fraction =
        (limb_sample.lateral_pixels / limb_sample.half_width_pixels.max(0.5)).clamp(-1.0, 1.0);
    let brightness = calculate_body_brightness(limb_sample, lateral_fraction);
    choose_clean_shade(coat.select_limb_ramp(), brightness, pixel_position)
}

fn shade_strut(strut_sample: &CurveSample, pixel_position: [u32; 2], coat: &DragonCoat) -> [u8; 4] {
    let ramp = coat.select_limb_ramp();
    if strut_sample.distance_pixels < 0.42 {
        ramp[ramp.len() - 1]
    } else {
        choose_clean_shade(ramp, 0.35, pixel_position)
    }
}

fn shade_membrane(
    wing: &Wing,
    sample_position: [f64; 2],
    edge_distance: f64,
    pixel_position: [u32; 2],
    coat: &DragonCoat,
) -> [u8; 4] {
    const MEMBRANE_RIM_PIXELS: f64 = 1.05;
    let distance_from_root =
        (sample_position[0] - wing.root[0]).hypot(sample_position[1] - wing.root[1]);
    let along_fraction = (distance_from_root / wing.reach_pixels).clamp(0.0, 1.0);
    let is_on_rim = edge_distance < MEMBRANE_RIM_PIXELS;
    let wing_paint = coat.select_fin_paint(
        along_fraction,
        0.0,
        is_on_rim,
        calculate_dither_threshold(pixel_position),
    );
    if is_on_rim {
        let rim_index = (wing_paint.shade_ramp.len() - 1).min(2);
        return adjust_saturation(wing_paint.shade_ramp[rim_index], wing_paint.saturation);
    }
    let brightness = 0.48 + 0.44 * along_fraction.sqrt() - 0.14 * (1.0 - along_fraction).powi(2);
    adjust_saturation(
        choose_clean_shade(wing_paint.shade_ramp, brightness, pixel_position),
        wing_paint.saturation,
    )
}

fn shade_body(
    body_sample: &CurveSample,
    pixel_position: [u32; 2],
    appearance: &Appearance,
) -> [u8; 4] {
    let anatomy = appearance.anatomy;
    let body_length_pixels = anatomy.body_length_pixels;
    let lateral_fraction = body_sample.lateral_pixels / body_sample.half_width_pixels;
    let dither_threshold = calculate_dither_threshold(pixel_position);
    let body_paint = appearance.coat.select_body_paint(
        body_sample.along_fraction,
        lateral_fraction,
        body_length_pixels,
        body_sample.half_width_pixels,
        dither_threshold,
    );
    const INNER_RIM_PIXELS: f64 = 0.88;
    if body_sample.distance_pixels > body_sample.half_width_pixels - INNER_RIM_PIXELS {
        return OUTLINE_COLOR;
    }
    let along_pixels = body_sample.along_fraction * body_length_pixels;
    let eye_lateral_fraction = 0.54;
    let eye_half_thickness_pixels = 0.95 * anatomy.eye_scale;
    let eye_half_span_fraction = 0.27 * anatomy.eye_scale.sqrt();
    let eye_along_distance =
        ((body_sample.along_fraction - anatomy.eye_along_fraction) * body_length_pixels).abs();
    let eye_lateral_distance = (lateral_fraction.abs() - eye_lateral_fraction).abs();
    if eye_along_distance < eye_half_thickness_pixels
        && eye_lateral_distance < eye_half_span_fraction
    {
        return EYE_COLOR;
    }
    if eye_along_distance < eye_half_thickness_pixels + 0.85
        && eye_lateral_distance < eye_half_span_fraction + 0.16
    {
        return OUTLINE_COLOR;
    }
    // Twin dark nostril slits near the front of the snout.
    if (along_pixels - 2.8).abs() < 0.75 && (lateral_fraction.abs() - 0.44).abs() < 0.2 {
        return OUTLINE_COLOR;
    }
    // Sculpted jaw-plate crease separating the dragon skull from the neck.
    if ((body_sample.along_fraction - 0.155) * body_length_pixels).abs() < 0.55
        && lateral_fraction.abs() > 0.36
    {
        return body_paint.shade_ramp[0];
    }
    if let Some(glint_color) = body_paint.glint_color {
        return glint_color;
    }
    // Pointed triangular dorsal spines running down the centerline of the back.
    if (0.13..0.96).contains(&body_sample.along_fraction) {
        let tooth_phase = (along_pixels / 4.2).fract();
        let tooth_half_width = 0.25 * (1.0 - tooth_phase * 0.85);
        if tooth_phase < 0.72 && lateral_fraction.abs() < tooth_half_width {
            if lateral_fraction.abs() > tooth_half_width - 0.08 {
                return body_paint.shade_ramp[0];
            }
            return match appearance.coat.select_crest_paint(dither_threshold) {
                Some(streak_ramp) => streak_ramp[streak_ramp.len() - 1],
                None => HORN_RAMP[HORN_RAMP.len() - 1],
            };
        }
    }
    let mut surface_brightness =
        calculate_body_brightness(body_sample, lateral_fraction) + body_paint.brightness_shift;
    // Crisp snout-bridge highlight so the dragon's muzzle reads clearly.
    if body_sample.along_fraction < 0.095 && lateral_fraction.abs() < 0.24 {
        surface_brightness += 0.18;
    }
    adjust_saturation(
        choose_shade(body_paint.shade_ramp, surface_brightness, pixel_position),
        body_paint.saturation,
    )
}

fn calculate_body_brightness(body_sample: &CurveSample, lateral_fraction: f64) -> f64 {
    const AMBIENT_BRIGHTNESS: f64 = 0.24;
    const DIFFUSE_STRENGTH: f64 = 0.7;
    const LIGHT_DIRECTION: [f64; 3] = [-0.32, -0.5, 0.8];
    let surface_normal_z = (1.0 - lateral_fraction.powi(2)).max(0.0).sqrt();
    let incident_light = lateral_fraction
        * (body_sample.normal_direction[0] * LIGHT_DIRECTION[0]
            + body_sample.normal_direction[1] * LIGHT_DIRECTION[1])
        + surface_normal_z * LIGHT_DIRECTION[2];
    AMBIENT_BRIGHTNESS + DIFFUSE_STRENGTH * incident_light.max(0.0)
}

fn shade_tail(tail_sample: &CurveSample, pixel_position: [u32; 2], coat: &DragonCoat) -> [u8; 4] {
    if tail_sample.along_fraction < 0.48 {
        return shade_limb(tail_sample, pixel_position, coat);
    }
    let is_on_rim = tail_sample.distance_pixels > tail_sample.half_width_pixels - 0.7;
    let lateral_fraction =
        (tail_sample.lateral_pixels / tail_sample.half_width_pixels.max(0.5)).clamp(-1.0, 1.0);
    let fin_paint: CoatPaint = coat.select_fin_paint(
        tail_sample.along_fraction,
        lateral_fraction,
        is_on_rim,
        calculate_dither_threshold(pixel_position),
    );
    if is_on_rim {
        return OUTLINE_COLOR;
    }
    // Two-facet beveled spear blade along the centerline.
    let facet_brightness = if lateral_fraction.abs() < 0.16 {
        0.98
    } else if lateral_fraction < 0.0 {
        0.86
    } else {
        0.54
    };
    adjust_saturation(
        choose_clean_shade(fin_paint.shade_ramp, facet_brightness, pixel_position),
        fin_paint.saturation,
    )
}

/// Shade with smooth solid color bands, dithering only inside narrow band edges so flat
/// membranes and armor plates stay crisp instead of checkerboard-speckled.
fn choose_clean_shade(
    shade_ramp: &[[u8; 4]],
    surface_brightness: f64,
    pixel_position: [u32; 2],
) -> [u8; 4] {
    let shade_position = surface_brightness.clamp(0.0, 1.0) * (shade_ramp.len() - 1) as f64;
    let base_index = shade_position.floor() as usize;
    let fraction = shade_position.fract();
    let transition = ((fraction - 0.35) / 0.3).clamp(0.0, 1.0);
    let shade_index =
        base_index + usize::from(transition > calculate_dither_threshold(pixel_position));
    shade_ramp[shade_index.min(shade_ramp.len() - 1)]
}

fn choose_shade(
    shade_ramp: &[[u8; 4]],
    surface_brightness: f64,
    pixel_position: [u32; 2],
) -> [u8; 4] {
    let shade_position = surface_brightness.clamp(0.0, 1.0) * (shade_ramp.len() - 1) as f64;
    let base_index = shade_position.floor() as usize;
    let shade_index = base_index
        + usize::from(shade_position.fract() > calculate_dither_threshold(pixel_position));
    shade_ramp[shade_index.min(shade_ramp.len() - 1)]
}

/// Scale a color's distance from its own gray; one leaves it unchanged.
fn adjust_saturation(pixel_color: [u8; 4], saturation: f64) -> [u8; 4] {
    let [red, green, blue, alpha] = pixel_color.map(f64::from);
    let gray = 0.3 * red + 0.59 * green + 0.11 * blue;
    let saturate = |channel: f64| {
        (gray + (channel - gray) * saturation)
            .round()
            .clamp(0.0, 255.0) as u8
    };
    [saturate(red), saturate(green), saturate(blue), alpha as u8]
}

/// The ordered-dither threshold at a pixel, from zero through one.
fn calculate_dither_threshold(pixel_position: [u32; 2]) -> f64 {
    let dither_x = pixel_position[0] as usize % DITHER_RANKS[0].len();
    let dither_y = pixel_position[1] as usize % DITHER_RANKS.len();
    (f64::from(DITHER_RANKS[dither_y][dither_x]) + 0.5)
        / (DITHER_RANKS.len() * DITHER_RANKS[0].len()) as f64
}

fn hash_to_unit(seed: u64) -> f64 {
    let mut bits = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15);
    bits = (bits ^ (bits >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    bits = (bits ^ (bits >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    bits ^= bits >> 31;
    (bits >> 11) as f64 / (1_u64 << 53) as f64
}

/// Paints effects and finishing touches onto a frame's pixels.
struct Painter<'a> {
    sky_size: SkySize,
    rgba_pixels: &'a mut Vec<[u8; 4]>,
    pose_center: [f64; 2],
}

impl Painter<'_> {
    fn frame_sizes(&self) -> [f64; 2] {
        [
            f64::from(self.sky_size.width_pixels()),
            f64::from(self.sky_size.height_pixels()),
        ]
    }

    /// Frame coordinates of a point in the dragon's world.
    fn to_frame(&self, world_point: [f64; 2]) -> [f64; 2] {
        let frame_sizes = self.frame_sizes();
        [0, 1].map(|axis_index| {
            world_point[axis_index] - self.pose_center[axis_index] + frame_sizes[axis_index] / 2.0
        })
    }

    /// Paint one pixel of a world point, only where nothing is drawn and the dither allows.
    fn paint_if_empty(&mut self, world_point: [f64; 2], color: [u8; 4], dither_limit: f64) {
        let frame_point = self.to_frame(world_point);
        let [pixel_x, pixel_y] = frame_point.map(f64::floor);
        let frame_sizes = self.frame_sizes();
        if !(0.0..frame_sizes[0]).contains(&pixel_x) || !(0.0..frame_sizes[1]).contains(&pixel_y) {
            return;
        }
        let pixel_index =
            pixel_y as usize * self.sky_size.width_pixels() as usize + pixel_x as usize;
        if self.rgba_pixels[pixel_index][3] == 0
            && calculate_dither_threshold([pixel_x as u32, pixel_y as u32]) < dither_limit
        {
            self.rgba_pixels[pixel_index] = color;
        }
    }

    /// The mouth: a circle at the front of the snout with a rim around a dark opening,
    /// growing as the jaw opens. A mostly closed mouth paints nothing.
    fn paint_mouth(
        &mut self,
        body_spine: &[CurvePoint],
        dragon_body: DragonBody,
        jaw_opening: f64,
    ) {
        const VISIBLE_OPENING: f64 = 0.1;
        const CLOSED_RADIUS_PIXELS: f64 = 0.8;
        const OPEN_RADIUS_PER_SNOUT_RADIUS: f64 = 0.6;
        const MIN_OPEN_RADIUS_PIXELS: f64 = 1.8;
        const RIM_WIDTH_PIXELS: f64 = 0.9;
        if jaw_opening <= VISIBLE_OPENING {
            return;
        }
        let open_radius_pixels = (body_spine[0].half_width_pixels * OPEN_RADIUS_PER_SNOUT_RADIUS)
            .max(MIN_OPEN_RADIUS_PIXELS);
        let radius_pixels = interpolate(
            CLOSED_RADIUS_PIXELS,
            open_radius_pixels,
            jaw_opening.min(1.0),
        );
        let mouth = self.to_frame(calculate_mouth_position(body_spine));
        let rim_color = dragon_body.select_mouth_rim_color();
        let frame_width = self.sky_size.width_pixels() as usize;
        let first_y = (mouth[1] - radius_pixels).floor().max(0.0) as usize;
        let last_y = ((mouth[1] + radius_pixels).ceil() as usize)
            .min(self.sky_size.height_pixels() as usize - 1);
        let first_x = (mouth[0] - radius_pixels).floor().max(0.0) as usize;
        let last_x = ((mouth[0] + radius_pixels).ceil() as usize).min(frame_width - 1);
        for pixel_y in first_y..=last_y {
            for pixel_x in first_x..=last_x {
                let distance_pixels =
                    (pixel_x as f64 + 0.5 - mouth[0]).hypot(pixel_y as f64 + 0.5 - mouth[1]);
                if distance_pixels <= radius_pixels {
                    self.rgba_pixels[pixel_y * frame_width + pixel_x] =
                        if distance_pixels > radius_pixels - RIM_WIDTH_PIXELS {
                            rim_color
                        } else {
                            OUTLINE_COLOR
                        };
                }
            }
        }
    }

    /// Paint the barbel points. They fill only empty pixels and are painted before the
    /// outline, so they are outlined like the dragon.
    fn paint_barbels(&mut self, barbel_points: &[[f64; 2]]) {
        for &barbel_point in barbel_points {
            self.paint_if_empty(barbel_point, BARBEL_COLOR, 1.1);
        }
    }

    fn paint_outline(&mut self) {
        let original_pixels = self.rgba_pixels.clone();
        let frame_width = self.sky_size.width_pixels() as usize;
        let frame_height = self.sky_size.height_pixels() as usize;
        for (pixel_index, pixel_channels) in self.rgba_pixels.iter_mut().enumerate() {
            if original_pixels[pixel_index][3] != 0 {
                continue;
            }
            let pixel_x = pixel_index % frame_width;
            let pixel_y = pixel_index / frame_width;
            let touches_shape = (pixel_x > 0 && original_pixels[pixel_index - 1][3] != 0)
                || (pixel_x + 1 < frame_width && original_pixels[pixel_index + 1][3] != 0)
                || (pixel_y > 0 && original_pixels[pixel_index - frame_width][3] != 0)
                || (pixel_y + 1 < frame_height
                    && original_pixels[pixel_index + frame_width][3] != 0);
            if touches_shape {
                *pixel_channels = OUTLINE_COLOR;
            }
        }
    }

    /// Fire breath: a pulsing jet from the open mouth, white-hot at the core and fading
    /// through gold and orange to crimson at the tongues.
    fn paint_fire(
        &mut self,
        body_spine: &[CurvePoint],
        anatomy: &Anatomy,
        fire_phase: f64,
        jaw_opening: f64,
    ) {
        const FLAME_COLORS: [[u8; 4]; 4] = [
            [255, 255, 255, 255],
            [254, 231, 97, 255],
            [247, 118, 34, 255],
            [228, 59, 68, 255],
        ];
        if jaw_opening < 0.15 {
            return;
        }
        let mouth = calculate_mouth_position(body_spine);
        let forward = calculate_forward_direction(body_spine, 0);
        let normal = [-forward[1], forward[0]];
        let snout_clearance = body_spine[0].half_width_pixels * 0.35 + 1.0;
        let jet_origin = [
            mouth[0] + forward[0] * snout_clearance,
            mouth[1] + forward[1] * snout_clearance,
        ];
        let jet_length =
            (anatomy.body_length_pixels * FIRE_REACH_PER_BODY_LENGTH - snout_clearance).max(6.0)
                * jaw_opening.min(1.0);
        let step_count = jet_length.ceil() as i32;
        for step in 0..step_count {
            let progress = f64::from(step) / jet_length;
            let half_width = 1.2 + progress * anatomy.body_length_pixels * 0.055;
            let wobble = (progress * 9.0 - fire_phase * TAU * 2.0).sin() * 1.8 * progress;
            let along = f64::from(step);
            let width_steps = half_width.ceil() as i32;
            for lateral_step in -width_steps..=width_steps {
                let lateral = f64::from(lateral_step) + wobble;
                let edge = (f64::from(lateral_step).abs() / (half_width + 0.5)).min(1.0);
                let heat_index = ((progress * 2.5 + edge * 1.6) as usize).min(3);
                self.paint_if_empty(
                    [
                        jet_origin[0] + forward[0] * along + normal[0] * lateral,
                        jet_origin[1] + forward[1] * along + normal[1] * lateral,
                    ],
                    FLAME_COLORS[heat_index],
                    (1.25 - progress * 0.8) * (1.0 - edge * 0.45),
                );
            }
        }
    }

    /// Curling smoke wisps rising from the snout.
    fn paint_smoke(&mut self, body_spine: &[CurvePoint], smoke_phase: f64) {
        const SMOKE_COLORS: [[u8; 4]; 3] = [
            [192, 203, 220, 255],
            [139, 155, 180, 255],
            [90, 105, 136, 255],
        ];
        const WISP_COUNT: usize = 4;
        let mouth = calculate_mouth_position(body_spine);
        let forward = calculate_forward_direction(body_spine, 0);
        for wisp_index in 0..WISP_COUNT {
            let life = (smoke_phase + wisp_index as f64 / WISP_COUNT as f64).fract();
            let center = [
                mouth[0]
                    + forward[0] * (3.0 + life * 8.0)
                    + (wisp_index as f64 * 2.1 + life * 4.0).sin() * 4.0 * life,
                mouth[1] + forward[1] * (3.0 + life * 8.0) - life * 12.0,
            ];
            let radius = 1.0 + life * 2.5;
            let color = SMOKE_COLORS[((life * 3.0) as usize).min(2)];
            let reach = radius.ceil() as i32;
            for offset_y in -reach..=reach {
                for offset_x in -reach..=reach {
                    if f64::from(offset_x).hypot(f64::from(offset_y)) <= radius {
                        self.paint_if_empty(
                            [
                                center[0] + f64::from(offset_x),
                                center[1] + f64::from(offset_y),
                            ],
                            color,
                            (1.0 - life) * 0.9,
                        );
                    }
                }
            }
        }
    }

    /// Sparks trailing off the tail and wingtips during a skyrush.
    fn paint_embers(&mut self, rig: &Rig, pose: &FlightPose) {
        const EMBER_COUNT: u64 = 10;
        const EMBER_COLORS: [[u8; 4]; 2] = [[254, 231, 97, 255], [247, 118, 34, 255]];
        let flicker_key = (pose.wave_phase_radians / TAU * 2.0).floor() as i64 as u64;
        let spine = &rig.spine.points;
        for ember_index in 0..EMBER_COUNT {
            let along_fraction = 0.3 + 0.7 * ember_index as f64 / EMBER_COUNT as f64;
            let point_index = (along_fraction * (spine.len() - 1) as f64) as usize;
            let forward = calculate_forward_direction(spine, point_index);
            let spread = hash_to_unit(ember_index * 31 + flicker_key) - 0.5;
            let drift = hash_to_unit(ember_index * 17 + flicker_key * 7 + 3) * 4.0;
            let base = spine[point_index].position;
            let color = EMBER_COLORS[(ember_index % 2) as usize];
            let offset = spine[point_index].half_width_pixels + 2.0 + drift;
            self.paint_if_empty(
                [
                    base[0] - forward[1] * spread * offset * 2.0 - forward[0] * drift,
                    base[1] + forward[0] * spread * offset * 2.0 - forward[1] * drift,
                ],
                color,
                pose.ember_trail,
            );
        }
        for wing in &rig.wings {
            if let Some(tip) = wing.membrane.get(wing.membrane.len() - 2) {
                let spark =
                    hash_to_unit(flicker_key.wrapping_add(wing.membrane.len() as u64)) * 3.0;
                self.paint_if_empty(
                    [tip[0] + spark, tip[1] + spark],
                    EMBER_COLORS[0],
                    pose.ember_trail,
                );
            }
        }
    }

    /// In mist the dragon turns toward a cool mist color and partly drops out, more with
    /// depth.
    fn paint_depth(&mut self, dragon_pixel_mask: &[bool], depth: f64) {
        const DEEP_MIST: [f64; 3] = [38.0, 43.0, 68.0];
        const MID_MIST: [f64; 3] = [90.0, 105.0, 136.0];
        const SHALLOW_MIST: [f64; 3] = [200.0, 210.0, 230.0];
        const OUTLINE_MIST: [f64; 3] = [30.0, 36.0, 62.0];
        const DRAGON_DROPOUT_PER_DEPTH: f64 = 0.15;
        const OUTLINE_DROPOUT_PER_DEPTH: f64 = 0.45;
        const TINT_PER_DEPTH: f64 = 1.15;
        let tint = (depth * TINT_PER_DEPTH).min(1.0);
        let frame_width = self.sky_size.width_pixels() as usize;
        for (pixel_index, pixel_channels) in self.rgba_pixels.iter_mut().enumerate() {
            if pixel_channels[3] == 0 {
                continue;
            }
            let is_dragon_pixel = dragon_pixel_mask[pixel_index];
            let dropout_per_depth = if is_dragon_pixel {
                DRAGON_DROPOUT_PER_DEPTH
            } else {
                OUTLINE_DROPOUT_PER_DEPTH
            };
            let pixel_position = [
                (pixel_index % frame_width) as u32,
                (pixel_index / frame_width) as u32,
            ];
            if calculate_dither_threshold(pixel_position) < depth * dropout_per_depth {
                *pixel_channels = [0; 4];
                continue;
            }
            let original_color =
                [0, 1, 2].map(|channel_index| f64::from(pixel_channels[channel_index]));
            let mist_color = if is_dragon_pixel {
                let brightness =
                    (0.3 * original_color[0] + 0.59 * original_color[1] + 0.11 * original_color[2])
                        / 255.0;
                let (from_color, to_color, blend) = if brightness < 0.5 {
                    (DEEP_MIST, MID_MIST, brightness * 2.0)
                } else {
                    (MID_MIST, SHALLOW_MIST, brightness * 2.0 - 1.0)
                };
                [0, 1, 2].map(|channel_index| {
                    interpolate(from_color[channel_index], to_color[channel_index], blend)
                })
            } else {
                OUTLINE_MIST
            };
            for channel_index in 0..3 {
                pixel_channels[channel_index] = interpolate(
                    original_color[channel_index],
                    mist_color[channel_index],
                    tint,
                )
                .round() as u8;
            }
        }
    }
}
