use std::f64::consts::TAU;

use github_dragon::behavior::Behavior;
use github_dragon::motion::{Course, FlightPose, calculate_flight_pose, frame_count};

type PoseValue = (&'static str, fn(&FlightPose) -> f64, bool);

const POSE_VALUES: [PoseValue; 17] = [
    ("lap angle", read_lap_angle, true),
    ("wave phase", |pose| pose.wave_phase_radians, true),
    ("wave strength", |pose| pose.wave_strength, false),
    ("middle tail bend", |pose| pose.tail_bends_radians[0], false),
    ("tip tail bend", |pose| pose.tail_bends_radians[1], false),
    ("left wing extent", |pose| pose.wing_extents[0], false),
    ("right wing extent", |pose| pose.wing_extents[1], false),
    ("left wing sweep", |pose| pose.wing_sweeps_radians[0], false),
    (
        "left wing tip bend",
        |pose| pose.wing_tip_bends_radians[0],
        false,
    ),
    ("leg swing", |pose| pose.leg_swing_radians, false),
    ("barbel sway", |pose| pose.barbel_sway_radians, false),
    ("heading offset", |pose| read_hover(pose).0, false),
    ("drift across", |pose| read_hover(pose).1[0], false),
    ("drift down", |pose| read_hover(pose).1[1], false),
    ("depth", |pose| pose.depth, false),
    (
        "fire phase",
        |pose| pose.fire_phase.unwrap_or(0.0) * TAU,
        true,
    ),
    ("jaw opening", |pose| pose.jaw_opening, false),
];

#[test]
fn every_pose_value_flows_across_the_loop_boundary() {
    for behavior in [
        Behavior::Soar,
        Behavior::Skyrush,
        Behavior::Roost,
        Behavior::Slumber,
        Behavior::FireBreath,
    ] {
        assert_pose_values_flow(behavior);
    }
}

#[test]
fn wingbeats_and_waves_keep_whole_rhythms() {
    let poses = collect_loop(Behavior::Soar);
    let glide_strength = poses[59].wave_strength;
    for stroke_half in [&poses[..60], &poses[60..]] {
        let strongest_wave = stroke_half
            .iter()
            .map(|pose| pose.wave_strength)
            .fold(0.0, f64::max);
        assert!(strongest_wave > glide_strength);
        assert!(
            stroke_half[40..]
                .iter()
                .all(|pose| (pose.wave_strength - glide_strength).abs() < 1e-12)
        );
    }
    for frame_index in 0..60 {
        assert!(
            (poses[frame_index].wave_strength - poses[frame_index + 60].wave_strength).abs()
                < 1e-12
        );
    }
    for frame_index in 0..frame_count(Behavior::Soar) {
        let pose = calculate_flight_pose(Behavior::Soar, frame_index);
        let wave_later = calculate_flight_pose(Behavior::Soar, frame_index + 8);
        let phase_step = (wave_later.wave_phase_radians - pose.wave_phase_radians).rem_euclid(TAU);
        assert!(phase_step < 1e-9 || TAU - phase_step < 1e-9);
    }
}

#[test]
fn wing_tips_trail_their_roots_and_inside_wing_banks() {
    let soar_frames = frame_count(Behavior::Soar);
    let mut largest_bend: f64 = 0.0;
    for frame_index in 0..soar_frames {
        let pose = calculate_flight_pose(Behavior::Soar, frame_index);
        let earlier = calculate_flight_pose(Behavior::Soar, frame_index + soar_frames - 3);
        for side_index in 0..2 {
            let expected_bend =
                earlier.wing_sweeps_radians[side_index] - pose.wing_sweeps_radians[side_index];
            assert!((pose.wing_tip_bends_radians[side_index] - expected_bend).abs() < 1e-12);
            largest_bend = largest_bend.max(pose.wing_tip_bends_radians[side_index].abs());
        }
        assert!(pose.wing_extents[0] > pose.wing_extents[1]);
    }
    assert!(largest_bend > 0.04);
}

#[test]
fn skyrush_flies_two_laps_of_bursts_with_ember_trail() {
    let poses = collect_loop(Behavior::Skyrush);
    let lap_turn_radians: f64 = poses
        .iter()
        .zip(poses.iter().cycle().skip(1))
        .map(|(pose, next_pose)| {
            (read_lap_angle(next_pose) - read_lap_angle(pose) + TAU / 2.0).rem_euclid(TAU)
                - TAU / 2.0
        })
        .sum();
    assert!((lap_turn_radians - 2.0 * TAU).abs() < 1e-9);
    assert!(poses.iter().all(|pose| pose.ember_trail > 0.5));
    let strongest_wave = |poses: &[FlightPose]| {
        poses
            .iter()
            .map(|pose| pose.wave_strength)
            .fold(0.0, f64::max)
    };
    assert!(strongest_wave(&poses) > strongest_wave(&collect_loop(Behavior::Soar)));
}

#[test]
fn roost_hovers_in_shallow_mist_and_slumber_deeper_still() {
    let mut depths = Vec::new();
    for (behavior, expected_frames) in [(Behavior::Roost, 90), (Behavior::Slumber, 120)] {
        assert_eq!(frame_count(behavior), expected_frames);
        let poses = collect_loop(behavior);
        let depth = poses[0].depth;
        for pose in poses {
            assert!(matches!(pose.course, Course::Hover { .. }));
            assert_eq!(pose.depth, depth);
            assert!(pose.smoke_phase.is_some());
        }
        depths.push(depth);
    }
    assert!(0.0 < depths[0] && depths[0] < depths[1] && depths[1] < 1.0);
    for behavior in [Behavior::Soar, Behavior::Skyrush] {
        assert!(
            collect_loop(behavior)
                .iter()
                .all(|pose| matches!(pose.course, Course::Lap { .. }) && pose.depth == 0.0)
        );
    }
}

#[test]
fn fire_breath_pulses_jaw_and_fire_three_times_per_loop() {
    let poses = collect_loop(Behavior::FireBreath);
    assert!(
        poses
            .iter()
            .all(|pose| pose.fire_phase.is_some() && pose.depth == 0.0)
    );
    let wide_open_count = poses.iter().filter(|pose| pose.jaw_opening > 0.8).count();
    assert!(wide_open_count >= 9);
}

fn collect_loop(behavior: Behavior) -> Vec<FlightPose> {
    (0..frame_count(behavior))
        .map(|frame_index| calculate_flight_pose(behavior, frame_index))
        .collect()
}

fn assert_pose_values_flow(behavior: Behavior) {
    let loop_frames = frame_count(behavior);
    assert_eq!(
        calculate_flight_pose(behavior, loop_frames),
        calculate_flight_pose(behavior, 0)
    );
    let poses = collect_loop(behavior);
    for (value_name, read_value, wraps_turn) in POSE_VALUES {
        let step = |from_pose: &FlightPose, to_pose: &FlightPose| {
            let delta = read_value(to_pose) - read_value(from_pose);
            if wraps_turn {
                ((delta + TAU / 2.0).rem_euclid(TAU) - TAU / 2.0).abs()
            } else {
                delta.abs()
            }
        };
        let steps: Vec<f64> = poses
            .iter()
            .zip(poses.iter().cycle().skip(1))
            .map(|(pose, next_pose)| step(pose, next_pose))
            .collect();
        let boundary_step = steps[steps.len() - 1];
        let max_interior_step = steps[..steps.len() - 1].iter().copied().fold(0.0, f64::max);
        assert!(
            boundary_step <= max_interior_step + 1e-6,
            "{behavior:?} {value_name} jumps at loop seam: {boundary_step} > {max_interior_step}"
        );
    }
}

fn read_lap_angle(pose: &FlightPose) -> f64 {
    match pose.course {
        Course::Lap { angle_radians } => angle_radians,
        Course::Hover { .. } => 0.0,
    }
}

fn read_hover(pose: &FlightPose) -> (f64, [f64; 2]) {
    match pose.course {
        Course::Hover {
            heading_offset_radians,
            drift_pixels,
        } => (heading_offset_radians, drift_pixels),
        Course::Lap { .. } => (0.0, [0.0; 2]),
    }
}
