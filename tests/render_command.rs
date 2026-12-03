use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use chrono::Days;
use github_dragon::behavior::{Behavior, select_behavior};
use github_dragon::coat::DragonBody;
use github_dragon::dragon::{DragonDevelopment, derive_dragon_development};
use github_dragon::history::{AccountSnapshot, ContributionDay};
use github_dragon::motion::frame_count;
use github_dragon::output::{
    ExportScale, encode_gif, encode_gif_scaled, encode_png, encode_png_scaled,
};
use github_dragon::render::{
    DragonFrame, FlightLoop, render_dragon, render_dragon_in, render_flight_frame,
};
use github_dragon::sky::SkySize;

const HISTORY_FIXTURE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/fixtures/account-with-history.json"
);

#[test]
fn render_writes_the_days_loop_still_and_preview_as_the_renderer_draws_them() {
    let mut account_snapshot = read_fixture_snapshot();
    let contribution_history = account_snapshot.contribution_history.as_mut().unwrap();
    for day_offset in 1..=14 {
        contribution_history.days.push(ContributionDay {
            date: contribution_history.observed_on + Days::new(day_offset),
            contribution_count: 0,
        });
    }
    contribution_history.observed_on = contribution_history.days.last().unwrap().date;
    let scratch_directory = fresh_directory("render-default");
    let snapshot_path = scratch_directory.join("snapshot.json");
    fs::write(
        &snapshot_path,
        serde_json::to_string(&account_snapshot).unwrap(),
    )
    .unwrap();
    let output_directory = scratch_directory.join("dragon");
    let command_output = run_github_dragon(&[
        "render",
        snapshot_path.to_str().unwrap(),
        "--output-dir",
        output_directory.to_str().unwrap(),
    ]);
    assert_eq!(
        command_output.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&command_output.stderr)
    );

    let dragon_development = derive_dragon_development(&account_snapshot).unwrap();
    let behavior = select_behavior(&dragon_development);
    assert_eq!(behavior, Behavior::Roost);
    let flight_frames: Vec<DragonFrame> = (0..frame_count(behavior))
        .map(|frame_index| {
            render_flight_frame(
                &dragon_development,
                DragonBody::Obsidian,
                behavior,
                frame_index,
            )
        })
        .collect();
    assert_eq!(
        fs::read(output_directory.join("dragon.gif")).unwrap(),
        encode_gif(&flight_frames).unwrap()
    );
    assert_eq!(
        fs::read(output_directory.join("dragon.png")).unwrap(),
        encode_png(&render_dragon(&dragon_development, DragonBody::Obsidian)).unwrap()
    );
    let preview_html = fs::read_to_string(output_directory.join("preview.html")).unwrap();
    assert!(preview_html.contains(r#"src="dragon.gif""#));
    assert!(preview_html.contains(r#"src="dragon.png""#));
    assert!(!preview_html.contains("<script"));
    assert!(preview_html.contains(&dragon_development.observed_on.to_string()));
    assert!(command_output.stdout.is_empty());
}

#[test]
fn the_body_option_redraws_the_dragon_in_that_body() {
    let output_directory = fresh_directory("render-ivory");
    let command_output = run_github_dragon(&[
        "render",
        HISTORY_FIXTURE,
        "--output-dir",
        output_directory.to_str().unwrap(),
        "--body",
        "ivory",
    ]);
    assert_eq!(command_output.status.code(), Some(0));
    let dragon_development = read_fixture_development();
    let ivory_png = encode_png(&render_dragon(&dragon_development, DragonBody::Ivory)).unwrap();
    assert_ne!(
        ivory_png,
        encode_png(&render_dragon(&dragon_development, DragonBody::Obsidian)).unwrap()
    );
    assert_eq!(
        fs::read(output_directory.join("dragon.png")).unwrap(),
        ivory_png
    );
    let preview_html = fs::read_to_string(output_directory.join("preview.html")).unwrap();
    assert!(preview_html.contains("ivory body"));
}

#[test]
fn the_size_and_scale_options_draw_the_days_sky_in_any_order() {
    let output_directory = fresh_directory("render-sky");
    let command_output = run_github_dragon(&[
        "render",
        HISTORY_FIXTURE,
        "--scale",
        "1",
        "--body",
        "jade",
        "--size",
        "300x256",
        "--output-dir",
        output_directory.to_str().unwrap(),
    ]);
    assert_eq!(
        command_output.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&command_output.stderr)
    );
    let dragon_development = read_fixture_development();
    let behavior = select_behavior(&dragon_development);
    let sky_size: SkySize = "300x256".parse().unwrap();
    let flight_loop = FlightLoop::new(&dragon_development, DragonBody::Jade, behavior, sky_size);
    let flight_frames: Vec<DragonFrame> = (0..flight_loop.frame_count())
        .map(|frame_index| flight_loop.render_frame(frame_index))
        .collect();
    assert_eq!(
        fs::read(output_directory.join("dragon.gif")).unwrap(),
        encode_gif_scaled(&flight_frames, ExportScale::new(1).unwrap()).unwrap()
    );
    assert_eq!(
        fs::read(output_directory.join("dragon.png")).unwrap(),
        encode_png_scaled(
            &render_dragon_in(sky_size, &dragon_development, DragonBody::Jade),
            ExportScale::new(1).unwrap()
        )
        .unwrap()
    );
    let preview_html = fs::read_to_string(output_directory.join("preview.html")).unwrap();
    assert!(preview_html.contains(r#"width="300" height="256""#));
    assert!(preview_html.contains("jade body, 300x256 sky"));
}

#[test]
fn a_failed_render_exits_one_and_keeps_the_previous_files() {
    let output_directory = fresh_directory("render-failure");
    for file_name in ["dragon.gif", "dragon.png", "preview.html"] {
        fs::write(
            output_directory.join(file_name),
            format!("previous {file_name}"),
        )
        .unwrap();
    }
    let command_output = run_github_dragon(&[
        "render",
        concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/account.json"),
        "--output-dir",
        output_directory.to_str().unwrap(),
    ]);
    assert_eq!(command_output.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&command_output.stderr).starts_with("github-dragon: "));
    for file_name in ["dragon.gif", "dragon.png", "preview.html"] {
        assert_eq!(
            fs::read_to_string(output_directory.join(file_name)).unwrap(),
            format!("previous {file_name}")
        );
    }
    assert_eq!(fs::read_dir(&output_directory).unwrap().count(), 3);
}

#[test]
fn render_usage_errors_exit_two_and_help_exits_zero() {
    for invalid_arguments in [
        &["render", HISTORY_FIXTURE][..],
        &["render", "--output-dir", "dragon"],
        &[
            "render",
            HISTORY_FIXTURE,
            "--output-dir",
            "dragon",
            "--body",
            "purple",
        ],
        &[
            "render",
            HISTORY_FIXTURE,
            "--output-dir",
            "dragon",
            "--size",
            "100x100",
        ],
        &[
            "render",
            HISTORY_FIXTURE,
            "--output-dir",
            "dragon",
            "--size",
            "wide",
        ],
        &[
            "render",
            HISTORY_FIXTURE,
            "--output-dir",
            "dragon",
            "--scale",
            "0",
        ],
        &[
            "render",
            HISTORY_FIXTURE,
            "--output-dir",
            "dragon",
            "--scale",
            "5",
        ],
        &[
            "render",
            HISTORY_FIXTURE,
            "--output-dir",
            "dragon",
            "--size",
        ],
        &[
            "render",
            HISTORY_FIXTURE,
            "--output-dir",
            "dragon",
            "--body",
            "obsidian",
            "--body",
            "ivory",
        ],
        &["render", HISTORY_FIXTURE, "--body", "obsidian"],
    ] {
        let command_output = run_github_dragon(invalid_arguments);
        assert_eq!(
            command_output.status.code(),
            Some(2),
            "{invalid_arguments:?}"
        );
        assert!(String::from_utf8_lossy(&command_output.stderr).starts_with("Usage:"));
    }
    let help_output = run_github_dragon(&["render", "--help"]);
    assert_eq!(help_output.status.code(), Some(0));
    assert!(String::from_utf8_lossy(&help_output.stdout).contains("frost"));
}

#[test]
fn version_prints_the_manifest_version_and_exits_zero() {
    let version_output = run_github_dragon(&["--version"]);
    assert_eq!(version_output.status.code(), Some(0));
    assert_eq!(
        String::from_utf8_lossy(&version_output.stdout),
        format!("github-dragon {}\n", env!("CARGO_PKG_VERSION"))
    );
}

fn read_fixture_snapshot() -> AccountSnapshot {
    serde_json::from_str(&fs::read_to_string(HISTORY_FIXTURE).unwrap()).unwrap()
}

fn read_fixture_development() -> DragonDevelopment {
    derive_dragon_development(&read_fixture_snapshot()).unwrap()
}

fn fresh_directory(directory_name: &str) -> PathBuf {
    let directory_path = Path::new(env!("CARGO_TARGET_TMPDIR")).join(directory_name);
    let _ = fs::remove_dir_all(&directory_path);
    fs::create_dir_all(&directory_path).unwrap();
    directory_path
}

fn run_github_dragon(arguments: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_github-dragon"))
        .args(arguments)
        .output()
        .unwrap()
}
