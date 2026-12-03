use std::sync::OnceLock;

use github_dragon::behavior::Behavior;
use github_dragon::coat::DragonBody;
use github_dragon::dragon::derive_dragon_development;
use github_dragon::history::AccountSnapshot;
use github_dragon::motion::FRAMES_PER_SECOND;
use github_dragon::output::{
    GifEncodingError, STATIC_HEIGHT_PIXELS, STATIC_WIDTH_PIXELS, encode_gif,
};
use github_dragon::render::{DragonFrame, FRAME_WIDTH_PIXELS, render_flight_frame};

#[test]
fn the_gif_rebuilds_every_frame_exactly_at_twice_the_size() {
    let (dragon_frames, gif_bytes) = encoded_feeding_excerpt();
    assert_eq!(encode_gif(dragon_frames).unwrap(), *gif_bytes);
    let mut gif_options = gif::DecodeOptions::new();
    gif_options.set_color_output(gif::ColorOutput::Indexed);
    let mut gif_decoder = gif_options.read_info(gif_bytes.as_slice()).unwrap();
    assert_eq!(
        (
            u32::from(gif_decoder.width()),
            u32::from(gif_decoder.height())
        ),
        (STATIC_WIDTH_PIXELS, STATIC_HEIGHT_PIXELS)
    );
    // Composite the way a browser does: draw each frame's box over the canvas, show
    // the result, then apply the frame's disposal before the next one.
    let mut canvas = vec![[0; 4]; (STATIC_WIDTH_PIXELS * STATIC_HEIGHT_PIXELS) as usize];
    for dragon_frame in dragon_frames {
        let gif_frame = gif_decoder.read_next_frame().unwrap().unwrap();
        let palette = gif_frame.palette.as_ref().unwrap();
        let box_pixels = |box_index: usize| {
            let canvas_x = usize::from(gif_frame.left) + box_index % usize::from(gif_frame.width);
            let canvas_y = usize::from(gif_frame.top) + box_index / usize::from(gif_frame.width);
            canvas_y * STATIC_WIDTH_PIXELS as usize + canvas_x
        };
        for (box_index, &palette_index) in gif_frame.buffer.iter().enumerate() {
            if Some(palette_index) != gif_frame.transparent {
                let color_start = usize::from(palette_index) * 3;
                let [red, green, blue] = palette[color_start..color_start + 3] else {
                    unreachable!()
                };
                canvas[box_pixels(box_index)] = [red, green, blue, 255];
            }
        }
        assert_eq!(canvas, scale_to_export(dragon_frame));
        if gif_frame.dispose == gif::DisposalMethod::Background {
            for box_index in 0..gif_frame.buffer.len() {
                canvas[box_pixels(box_index)] = [0; 4];
            }
        }
    }
    assert!(gif_decoder.read_next_frame().unwrap().is_none());
}

#[test]
fn frames_store_only_the_box_around_the_koi() {
    let mut gif_decoder = gif::DecodeOptions::new()
        .read_info(encoded_feeding_excerpt().1.as_slice())
        .unwrap();
    while let Some(gif_frame) = gif_decoder.read_next_frame().unwrap() {
        assert!(u32::from(gif_frame.width) < STATIC_WIDTH_PIXELS);
        assert!(u32::from(gif_frame.height) < STATIC_HEIGHT_PIXELS);
    }
}

#[test]
fn the_gif_repeats_forever_at_fifteen_frames_per_second() {
    let mut gif_decoder = gif::DecodeOptions::new()
        .read_info(encoded_feeding_excerpt().1.as_slice())
        .unwrap();
    let mut frame_delays = Vec::new();
    while let Some(gif_frame) = gif_decoder.read_next_frame().unwrap() {
        frame_delays.push(gif_frame.delay);
    }
    // Six frames at fifteen per second last exactly 0.4 s; the delays must add up to
    // that, with no frame held for zero time.
    assert!(frame_delays.iter().all(|&delay| delay > 0));
    let loop_hundredths: u32 = frame_delays.iter().map(|&delay| u32::from(delay)).sum();
    assert_eq!(
        loop_hundredths * FRAMES_PER_SECOND,
        frame_delays.len() as u32 * 100
    );
    assert_eq!(gif_decoder.repeat(), gif::Repeat::Infinite);
}

#[test]
fn an_empty_loop_is_an_error() {
    assert!(matches!(encode_gif(&[]), Err(GifEncodingError::NoFrames)));
}

/// The first six frames of surface feeding, which draws the mouth, ripples, and pellets,
/// and their GIF, rendered once for every test.
fn encoded_feeding_excerpt() -> &'static (Vec<DragonFrame>, Vec<u8>) {
    static FEEDING_EXCERPT: OnceLock<(Vec<DragonFrame>, Vec<u8>)> = OnceLock::new();
    FEEDING_EXCERPT.get_or_init(|| {
        let account_snapshot: AccountSnapshot =
            serde_json::from_str(include_str!("fixtures/account-with-history.json")).unwrap();
        let dragon_development = derive_dragon_development(&account_snapshot).unwrap();
        let dragon_frames: Vec<DragonFrame> = (0..6)
            .map(|frame_index| {
                render_flight_frame(
                    &dragon_development,
                    DragonBody::default(),
                    Behavior::FireBreath,
                    frame_index,
                )
            })
            .collect();
        let gif_bytes = encode_gif(&dragon_frames).unwrap();
        (dragon_frames, gif_bytes)
    })
}

/// Repeat each native pixel twice in both dimensions, as the export does.
fn scale_to_export(dragon_frame: &DragonFrame) -> Vec<[u8; 4]> {
    let native_pixels = dragon_frame.as_rgba_bytes().as_chunks::<4>().0;
    (0..STATIC_WIDTH_PIXELS * STATIC_HEIGHT_PIXELS)
        .map(|export_index| {
            let native_x = export_index % STATIC_WIDTH_PIXELS / 2;
            let native_y = export_index / STATIC_WIDTH_PIXELS / 2;
            native_pixels[(native_y * FRAME_WIDTH_PIXELS + native_x) as usize]
        })
        .collect()
}
