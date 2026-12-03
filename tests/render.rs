use std::collections::{BTreeMap, BTreeSet};
use std::io::Cursor;

use chrono::{Datelike, Days, NaiveDate};
use github_dragon::behavior::Behavior;
use github_dragon::coat::DragonBody;
use github_dragon::dragon::{
    ADULT_CONTRIBUTIONS, DragonDevelopment, FULL_COLOR_CONTRIBUTIONS, MAX_GROWTH_CONTRIBUTIONS,
    RecentStreak, derive_dragon_development,
};
use github_dragon::history::{AccountSnapshot, ContributionDay, ContributionWeek, LanguageColor};
use github_dragon::motion::frame_count;
use github_dragon::output::{encode_gif, encode_png};
use github_dragon::render::{
    DragonFrame, FRAME_HEIGHT_PIXELS, FRAME_WIDTH_PIXELS, render_dragon, render_flight_frame,
};

type LanguageMix<'a> = &'a [(&'a str, Option<&'a str>, f64)];

const RED_MIX: LanguageMix = &[("C++", Some("#f34b7d"), 1.0)];
const BODIES: [DragonBody; 6] = [
    DragonBody::Obsidian,
    DragonBody::Ivory,
    DragonBody::Jade,
    DragonBody::Crimson,
    DragonBody::Gold,
    DragonBody::Frost,
];
const FOUR_LANGUAGE_MIX: LanguageMix = &[
    ("C", Some("#555555"), 0.25),
    ("Python", Some("#3572a5"), 0.25),
    ("C++", Some("#f34b7d"), 0.25),
    ("JavaScript", Some("#f1e05a"), 0.25),
];

#[test]
fn language_mixes_color_the_same_dragon_reproducibly() {
    let uncolored_frame = render_dragon(&develop_with_languages(1_500, &[]), DragonBody::default());
    let mut distinct_images = BTreeSet::new();
    for language_mix in [
        RED_MIX,
        &[
            ("Python", Some("#3572a5"), 0.65),
            ("C", Some("#555555"), 0.35),
        ],
        &[
            ("TypeScript", Some("#3178c6"), 0.45),
            ("C++", Some("#f34b7d"), 0.35),
            ("Shell", Some("#89e051"), 0.2),
        ],
        FOUR_LANGUAGE_MIX,
        &[("Rust", Some("#dea584"), 1.0)],
    ] {
        let dragon_frame = render_dragon(
            &develop_with_languages(1_500, language_mix),
            DragonBody::default(),
        );
        assert_ne!(dragon_frame, uncolored_frame);
        for (uncolored_pixel, colored_pixel) in uncolored_frame
            .as_rgba_bytes()
            .as_chunks::<4>()
            .0
            .iter()
            .zip(dragon_frame.as_rgba_bytes().as_chunks::<4>().0.iter())
        {
            assert_eq!(uncolored_pixel[3], colored_pixel[3]);
        }
        let png_bytes = encode_png(&dragon_frame).unwrap();
        assert_eq!(
            png_bytes,
            encode_png(&render_dragon(
                &develop_with_languages(1_500, language_mix),
                DragonBody::default()
            ))
            .unwrap()
        );
        assert!(distinct_images.insert(png_bytes));
    }
}

#[test]
fn languages_on_one_pigment_share_its_patches() {
    let render_mix = |language_mix| {
        render_dragon(
            &develop_with_languages(ADULT_CONTRIBUTIONS, language_mix),
            DragonBody::default(),
        )
    };
    assert_eq!(
        render_mix(&[
            ("Python", Some("#3572a5"), 0.5),
            ("TypeScript", Some("#3178c6"), 0.5),
        ]),
        render_mix(&[("Python", Some("#3572a5"), 1.0)])
    );
    assert_eq!(
        render_mix(&[("C", Some("#555555"), 1.0)]),
        render_mix(&[("Unrecognized", None, 1.0)])
    );
    assert_ne!(
        render_mix(&[
            ("Python", Some("#3572a5"), 0.5),
            ("Rust", Some("#dea584"), 0.5),
        ]),
        render_mix(&[("Python", Some("#3572a5"), 1.0)])
    );
}

#[test]
fn the_same_languages_form_different_patches_on_another_account() {
    let mut dragon_development = develop_with_languages(ADULT_CONTRIBUTIONS, FOUR_LANGUAGE_MIX);
    let original_frame = render_dragon(&dragon_development, DragonBody::default());
    dragon_development.identity_seed += 1_u64 << 32;
    assert_ne!(
        original_frame,
        render_dragon(&dragon_development, DragonBody::default())
    );
}

#[test]
fn young_dragons_show_pale_pigments_until_full_color() {
    let collect_mix_colors = |contribution_total, language_mix| {
        collect_opaque_colors(&render_dragon(
            &develop_with_languages(contribution_total, language_mix),
            DragonBody::Ivory,
        ))
    };
    let full_colors = collect_mix_colors(MAX_GROWTH_CONTRIBUTIONS, RED_MIX);
    let red_colors: BTreeSet<_> = full_colors
        .difference(&collect_mix_colors(MAX_GROWTH_CONTRIBUTIONS, &[]))
        .copied()
        .collect();
    let pale_colors: BTreeSet<_> = collect_mix_colors(0, RED_MIX)
        .difference(&collect_mix_colors(0, &[]))
        .filter(|pixel_color| !full_colors.contains(*pixel_color))
        .copied()
        .collect();
    assert!(!pale_colors.is_empty());
    let midway_colors = collect_mix_colors(100, RED_MIX);
    assert!(!midway_colors.is_disjoint(&pale_colors));
    assert!(!midway_colors.is_disjoint(&red_colors));
    for contribution_total in [FULL_COLOR_CONTRIBUTIONS, ADULT_CONTRIBUTIONS] {
        assert!(collect_mix_colors(contribution_total, RED_MIX).is_disjoint(&pale_colors));
    }
}

#[test]
fn every_body_keeps_each_pigment_visible() {
    for dragon_body in BODIES {
        let plain_frame = render_dragon(
            &develop_with_languages(FULL_COLOR_CONTRIBUTIONS, &[]),
            dragon_body,
        );
        for single_pigment_mix in [
            RED_MIX,
            &[("C", Some("#555555"), 1.0)],
            &[("JavaScript", Some("#f1e05a"), 1.0)],
            &[("Rust", Some("#dea584"), 1.0)],
            &[("Python", Some("#3572a5"), 1.0)],
        ] {
            let pigment_frame = render_dragon(
                &develop_with_languages(FULL_COLOR_CONTRIBUTIONS, single_pigment_mix),
                dragon_body,
            );
            let opaque_pixels: Vec<_> = plain_frame
                .as_rgba_bytes()
                .as_chunks::<4>()
                .0
                .iter()
                .zip(pigment_frame.as_rgba_bytes().as_chunks::<4>().0.iter())
                .filter(|(plain_pixel, _)| plain_pixel[3] != 0)
                .collect();
            let changed_pixel_count = opaque_pixels
                .iter()
                .filter(|(plain_pixel, pigment_pixel)| plain_pixel != pigment_pixel)
                .count();
            assert!(
                changed_pixel_count * 12 > opaque_pixels.len(),
                "{} nearly disappears on the {dragon_body:?} body ({changed_pixel_count}/{})",
                single_pigment_mix[0].0,
                opaque_pixels.len()
            );
        }
    }
}

#[test]
fn bodies_change_colors_but_not_shape() {
    let five_pigment_mix: LanguageMix = &[
        ("C++", Some("#f34b7d"), 0.2),
        ("C", Some("#555555"), 0.2),
        ("JavaScript", Some("#f1e05a"), 0.2),
        ("Rust", Some("#dea584"), 0.2),
        ("Python", Some("#3572a5"), 0.2),
    ];
    let dragon_development = develop_with_languages(1_500, five_pigment_mix);
    let default_frame = render_dragon(&dragon_development, DragonBody::default());
    assert_eq!(
        default_frame,
        render_dragon(&dragon_development, DragonBody::Obsidian)
    );
    let mut distinct_images = BTreeSet::new();
    for dragon_body in BODIES {
        let dragon_frame = render_dragon(&dragon_development, dragon_body);
        for (default_pixel, body_pixel) in default_frame
            .as_rgba_bytes()
            .as_chunks::<4>()
            .0
            .iter()
            .zip(dragon_frame.as_rgba_bytes().as_chunks::<4>().0.iter())
        {
            assert_eq!(default_pixel[3], body_pixel[3]);
        }
        assert!(distinct_images.insert(dragon_frame.as_rgba_bytes().to_vec()));
    }
}

#[test]
fn streak_flames_show_on_every_body() {
    let unmarked_development = develop_with_languages(FULL_COLOR_CONTRIBUTIONS, FOUR_LANGUAGE_MIX);
    let mut streaking_development =
        develop_with_languages(FULL_COLOR_CONTRIBUTIONS, FOUR_LANGUAGE_MIX);
    streaking_development.streaks.recent = Some(RecentStreak::Current(build_weeks(13)));
    for dragon_body in BODIES {
        let unmarked_frame = render_dragon(&unmarked_development, dragon_body);
        let streaking_frame = render_dragon(&streaking_development, dragon_body);
        let pixel_pairs: Vec<_> = unmarked_frame
            .as_rgba_bytes()
            .as_chunks::<4>()
            .0
            .iter()
            .zip(streaking_frame.as_rgba_bytes().as_chunks::<4>().0.iter())
            .collect();
        assert!(
            pixel_pairs
                .iter()
                .all(|(unmarked_pixel, streaking_pixel)| unmarked_pixel[3] == streaking_pixel[3])
        );
        let opaque_pixel_count = pixel_pairs
            .iter()
            .filter(|(unmarked_pixel, _)| unmarked_pixel[3] != 0)
            .count();
        let changed_pixel_count = pixel_pairs
            .iter()
            .filter(|(unmarked_pixel, streaking_pixel)| unmarked_pixel != streaking_pixel)
            .count();
        assert!(
            changed_pixel_count * 20 > opaque_pixel_count,
            "streak flames barely show on the {dragon_body:?} body"
        );
    }
}

#[test]
fn the_longest_streak_changes_only_language_colors() {
    let render_with_longest = |language_mix, longest_week_count| {
        let mut dragon_development = develop_with_languages(ADULT_CONTRIBUTIONS, language_mix);
        dragon_development.streaks.longest = build_weeks(longest_week_count);
        render_dragon(&dragon_development, DragonBody::default())
    };
    let plain_frame = render_with_longest(&[], 4);
    assert_eq!(render_with_longest(&[], 0), plain_frame);
    assert_eq!(render_with_longest(&[], 208), plain_frame);
    let normal_frame = render_with_longest(FOUR_LANGUAGE_MIX, 4);
    assert_ne!(render_with_longest(FOUR_LANGUAGE_MIX, 0), normal_frame);
    assert_ne!(render_with_longest(FOUR_LANGUAGE_MIX, 208), normal_frame);
}

#[test]
fn growth_slows_and_keeps_the_whole_dragon_inside_a_transparent_frame() {
    let mut dragon_development = read_fixture_development();
    let mut visible_widths = BTreeMap::new();
    let mut maximum_frame = None;
    for contribution_total in [0, 500, 1_500, 12_750, 50_000, 100_000, u64::MAX] {
        dragon_development.total_contributions = contribution_total;
        let dragon_frame = render_dragon(&dragon_development, DragonBody::default());
        let opaque_bounds = measure_opaque_bounds(&dragon_frame);
        assert!(opaque_bounds.left_x > 0 && opaque_bounds.top_y > 0);
        assert!(opaque_bounds.right_x < FRAME_WIDTH_PIXELS - 1);
        assert!(opaque_bounds.bottom_y < FRAME_HEIGHT_PIXELS - 1);
        let visible_width_pixels = opaque_bounds.right_x - opaque_bounds.left_x + 1;
        visible_widths.insert(contribution_total, visible_width_pixels);
        if contribution_total == 100_000 {
            maximum_frame = Some(dragon_frame);
        } else if contribution_total > 100_000 {
            assert_eq!(Some(dragon_frame), maximum_frame);
        }
    }
    let growth_widths: Vec<_> = visible_widths.values().copied().collect();
    assert!(
        growth_widths
            .windows(2)
            .all(|adjacent_widths| adjacent_widths[0] <= adjacent_widths[1])
    );
    assert!(visible_widths[&100_000] > visible_widths[&12_750]);
}

#[test]
fn flying_keeps_the_whole_dragon_inside_the_frame_and_fits_gif_palette() {
    let mut dragon_development = develop_with_languages(0, FOUR_LANGUAGE_MIX);
    dragon_development.streaks.recent = Some(RecentStreak::Current(build_weeks(13)));
    for behavior in [
        Behavior::Soar,
        Behavior::Skyrush,
        Behavior::Roost,
        Behavior::FireBreath,
        Behavior::Slumber,
    ] {
        for contribution_total in [0, 1_500, ADULT_CONTRIBUTIONS, MAX_GROWTH_CONTRIBUTIONS] {
            dragon_development.total_contributions = contribution_total;
            let sample_frames: Vec<_> = (0..frame_count(behavior))
                .step_by(10)
                .map(|frame_index| {
                    let frame = render_flight_frame(
                        &dragon_development,
                        DragonBody::default(),
                        behavior,
                        frame_index,
                    );
                    let opaque_bounds = measure_opaque_bounds(&frame);
                    assert!(
                        opaque_bounds.left_x > 0
                            && opaque_bounds.top_y > 0
                            && opaque_bounds.right_x < FRAME_WIDTH_PIXELS - 1
                            && opaque_bounds.bottom_y < FRAME_HEIGHT_PIXELS - 1,
                        "{behavior:?} at {contribution_total} contributions leaves the frame at \
                         frame {frame_index}: ({}, {})..=({}, {})",
                        opaque_bounds.left_x,
                        opaque_bounds.top_y,
                        opaque_bounds.right_x,
                        opaque_bounds.bottom_y
                    );
                    frame
                })
                .collect();
            assert!(
                encode_gif(&sample_frames).is_ok(),
                "{behavior:?} at {contribution_total} exceeds GIF palette limit"
            );
        }
    }
}

#[test]
fn fire_breath_draws_flame_colors_that_roost_does_not() {
    let dragon_development = develop_with_languages(1_500, FOUR_LANGUAGE_MIX);
    let colors_of = |behavior| {
        (0..frame_count(behavior))
            .step_by(5)
            .flat_map(|frame_index| {
                collect_opaque_colors(&render_flight_frame(
                    &dragon_development,
                    DragonBody::default(),
                    behavior,
                    frame_index,
                ))
            })
            .collect::<BTreeSet<_>>()
    };
    let mut baseline_colors = colors_of(Behavior::Roost);
    baseline_colors.extend(colors_of(Behavior::Soar));
    assert!(
        colors_of(Behavior::FireBreath)
            .iter()
            .any(|color| !baseline_colors.contains(color))
    );
}

#[test]
fn deeper_slumber_turns_the_dragon_toward_cool_mist() {
    let dragon_development = develop_with_languages(ADULT_CONTRIBUTIONS, RED_MIX);
    let measure_blue_lean = |behavior| {
        let frame = render_flight_frame(&dragon_development, DragonBody::Crimson, behavior, 0);
        let opaque_pixels: Vec<_> = frame
            .as_rgba_bytes()
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|pixel_channels| pixel_channels[3] != 0)
            .copied()
            .collect();
        opaque_pixels
            .iter()
            .map(|pixel_channels| f64::from(pixel_channels[2]) - f64::from(pixel_channels[0]))
            .sum::<f64>()
            / opaque_pixels.len() as f64
    };
    let soar_lean = measure_blue_lean(Behavior::Soar);
    let roost_lean = measure_blue_lean(Behavior::Roost);
    let slumber_lean = measure_blue_lean(Behavior::Slumber);
    assert!(
        roost_lean > soar_lean + 10.0,
        "{soar_lean} then {roost_lean}"
    );
    assert!(
        slumber_lean > roost_lean + 10.0,
        "{roost_lean} then {slumber_lean}"
    );
}

#[test]
fn the_flight_loop_is_seamless_and_never_jumps() {
    let dragon_development = develop_with_languages(1_500, FOUR_LANGUAGE_MIX);
    let soar_frame_count = frame_count(Behavior::Soar);
    let flight_frames: Vec<_> = (0..=soar_frame_count)
        .map(|frame_index| {
            render_flight_frame(
                &dragon_development,
                DragonBody::default(),
                Behavior::Soar,
                frame_index,
            )
        })
        .collect();
    assert_eq!(flight_frames[soar_frame_count as usize], flight_frames[0]);
    let centroids: Vec<_> = flight_frames.iter().map(measure_opaque_centroid).collect();
    let centroid_steps: Vec<f64> = centroids
        .windows(2)
        .map(|centroid_pair| {
            (centroid_pair[1][0] - centroid_pair[0][0])
                .hypot(centroid_pair[1][1] - centroid_pair[0][1])
        })
        .collect();
    assert!(
        centroid_steps
            .iter()
            .all(|&centroid_step| centroid_step > 0.0 && centroid_step < 9.0),
        "{centroid_steps:?}"
    );
    let boundary_step = centroid_steps[soar_frame_count as usize - 1];
    let nearby_steps =
        &centroid_steps[soar_frame_count as usize - 6..soar_frame_count as usize - 1];
    let nearby_average = nearby_steps.iter().sum::<f64>() / nearby_steps.len() as f64;
    assert!((0.5..1.5).contains(&(boundary_step / nearby_average)));
}

#[test]
fn png_output_doubles_each_pixel_and_repeats_exactly() {
    let mut dragon_development = read_fixture_development();
    dragon_development.total_contributions = 1_500;
    let dragon_frame = render_dragon(&dragon_development, DragonBody::default());
    let png_bytes = encode_png(&dragon_frame).unwrap();
    assert_eq!(
        png_bytes,
        encode_png(&render_dragon(&dragon_development, DragonBody::default())).unwrap()
    );
    let mut png_reader = png::Decoder::new(Cursor::new(&png_bytes))
        .read_info()
        .unwrap();
    let mut decoded_pixels = vec![0; png_reader.output_buffer_size().unwrap()];
    let frame_info = png_reader.next_frame(&mut decoded_pixels).unwrap();
    assert_eq!((frame_info.width, frame_info.height), (512, 512));
    assert_eq!(frame_info.color_type, png::ColorType::Rgba);
}

#[test]
fn quiet_days_change_streak_state_without_changing_the_anatomy() {
    let mut account_snapshot: AccountSnapshot =
        serde_json::from_str(include_str!("fixtures/account-with-history.json")).unwrap();
    let active_development = derive_dragon_development(&account_snapshot).unwrap();
    let contribution_history = account_snapshot.contribution_history.as_mut().unwrap();
    for day_offset in 1..=14 {
        contribution_history.days.push(ContributionDay {
            date: contribution_history
                .observed_on
                .checked_add_days(Days::new(day_offset))
                .unwrap(),
            contribution_count: 0,
        });
    }
    contribution_history.observed_on = contribution_history.days.last().unwrap().date;
    let quiet_development = derive_dragon_development(&account_snapshot).unwrap();
    assert_ne!(active_development.streaks, quiet_development.streaks);
    let active_frame = render_dragon(&active_development, DragonBody::default());
    let quiet_frame = render_dragon(&quiet_development, DragonBody::default());
    for (active_pixel, quiet_pixel) in active_frame
        .as_rgba_bytes()
        .as_chunks::<4>()
        .0
        .iter()
        .zip(quiet_frame.as_rgba_bytes().as_chunks::<4>().0.iter())
    {
        assert_eq!(active_pixel[3], quiet_pixel[3]);
    }
}

fn read_fixture_development() -> DragonDevelopment {
    let account_snapshot =
        serde_json::from_str(include_str!("fixtures/account-with-history.json")).unwrap();
    derive_dragon_development(&account_snapshot).unwrap()
}

fn develop_with_languages(contribution_total: u64, language_mix: LanguageMix) -> DragonDevelopment {
    let mut dragon_development = read_fixture_development();
    dragon_development.total_contributions = contribution_total;
    dragon_development.language_shares = language_mix
        .iter()
        .map(|&(language_name, _, language_share)| (language_name.to_owned(), language_share))
        .collect();
    dragon_development.language_colors = language_mix
        .iter()
        .map(|&(language_name, color_text, _)| {
            (
                language_name.to_owned(),
                color_text.map(|color_text| LanguageColor::try_from(color_text).unwrap()),
            )
        })
        .collect();
    dragon_development.streaks.longest = build_weeks(4);
    dragon_development.streaks.recent = Some(RecentStreak::Ended {
        weeks: build_weeks(4),
        ended_on: dragon_development.observed_on - Days::new(70),
    });
    dragon_development
}

fn build_weeks(week_count: usize) -> Vec<ContributionWeek> {
    let first_monday: NaiveDate = "2024-01-01".parse().unwrap();
    (0..week_count)
        .map(|week_index| ContributionWeek {
            iso_week: (first_monday + Days::new(7 * week_index as u64)).iso_week(),
            active_day_count: 7,
            observed_day_count: 7,
        })
        .collect()
}

fn measure_opaque_centroid(dragon_frame: &DragonFrame) -> [f64; 2] {
    let mut position_sum = [0.0; 2];
    let mut opaque_pixel_count = 0.0;
    for (pixel_index, pixel_channels) in dragon_frame
        .as_rgba_bytes()
        .as_chunks::<4>()
        .0
        .iter()
        .enumerate()
    {
        if pixel_channels[3] != 0 {
            position_sum[0] += (pixel_index as u32 % FRAME_WIDTH_PIXELS) as f64;
            position_sum[1] += (pixel_index as u32 / FRAME_WIDTH_PIXELS) as f64;
            opaque_pixel_count += 1.0;
        }
    }
    [
        position_sum[0] / opaque_pixel_count,
        position_sum[1] / opaque_pixel_count,
    ]
}

fn collect_opaque_colors(dragon_frame: &DragonFrame) -> BTreeSet<[u8; 4]> {
    dragon_frame
        .as_rgba_bytes()
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|pixel_channels| pixel_channels[3] != 0)
        .copied()
        .collect()
}

struct OpaqueBounds {
    left_x: u32,
    top_y: u32,
    right_x: u32,
    bottom_y: u32,
}

fn measure_opaque_bounds(dragon_frame: &DragonFrame) -> OpaqueBounds {
    let mut opaque_bounds = OpaqueBounds {
        left_x: FRAME_WIDTH_PIXELS,
        top_y: FRAME_HEIGHT_PIXELS,
        right_x: 0,
        bottom_y: 0,
    };
    for (pixel_index, pixel_channels) in dragon_frame
        .as_rgba_bytes()
        .as_chunks::<4>()
        .0
        .iter()
        .enumerate()
    {
        if pixel_channels[3] == 0 {
            continue;
        }
        let pixel_x = pixel_index as u32 % FRAME_WIDTH_PIXELS;
        let pixel_y = pixel_index as u32 / FRAME_WIDTH_PIXELS;
        opaque_bounds.left_x = opaque_bounds.left_x.min(pixel_x);
        opaque_bounds.top_y = opaque_bounds.top_y.min(pixel_y);
        opaque_bounds.right_x = opaque_bounds.right_x.max(pixel_x);
        opaque_bounds.bottom_y = opaque_bounds.bottom_y.max(pixel_y);
    }
    assert!(
        opaque_bounds.left_x < opaque_bounds.right_x
            && opaque_bounds.top_y < opaque_bounds.bottom_y
    );
    opaque_bounds
}
