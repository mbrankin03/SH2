use sh2_core::endings::{
    SE_IN_WATER_DROWNING_STREAM, SE_LEAVE_LETTER_VOICEOVER, SE_MARIA_LETTER_VOICEOVER,
};

use super::*;
use crate::{AtlasFont, TextRasterizer};

#[test]
fn leave_maria_and_in_water_trigger_authentic_voice_streams_and_bik_durations() {
    let mut leave = EndingCreditsSequence::start(GameEnding::Leave);
    leave.tick(0.5, false);
    assert_eq!(leave.last_triggered_voice_stream, None);
    leave.tick(3.0, false);
    assert_eq!(
        leave.last_triggered_voice_stream,
        Some(SE_LEAVE_LETTER_VOICEOVER)
    );
    assert!(leave
        .current_letter_text()
        .expect("letter visible")
        .contains("In my restless dreams"));

    let font = AtlasFont::load_embedded();
    let mut rast = TextRasterizer::new(640, 480);
    leave.render(&mut rast, &font);
    assert!(rast.pixels.iter().any(|&b| b != 0));

    let mut maria = EndingCreditsSequence::start(GameEnding::Maria);
    maria.tick(0.1, false);
    assert_eq!(
        maria.last_triggered_voice_stream,
        Some(SE_MARIA_LETTER_VOICEOVER)
    );

    let mut water = EndingCreditsSequence::start(GameEnding::InWater);
    assert!(matches!(
        water.phase,
        CreditsSequencePhase::InWaterBedside { .. }
    ));
    water.tick(IN_WATER_BEDSIDE_DURATION_SECS + 0.1, false);
    assert!(matches!(
        water.phase,
        CreditsSequencePhase::PreludeFmv { .. }
    ));
    water.tick(WATER_BIK_DURATION_SECS + 0.1, false);
    water.tick(15.5, false);
    assert_eq!(
        water.last_triggered_voice_stream,
        Some(SE_IN_WATER_DROWNING_STREAM)
    );
    water.tick(10.0, false);
    water.tick(END_BIK_DURATION_SECS + 0.1, false);
    water.tick(30.0, false);
    let mut credits_rast = TextRasterizer::new(640, 480);
    water.render(&mut credits_rast, &font);
    assert!(credits_rast.pixels.iter().any(|&b| b != 0));
    water.tick(CREDITS_BIK_DURATION_SECS, false);
    assert!(water.is_finished());
}

#[test]
fn ufo_and_dog_and_wish_sequences_pair_exact_bik_durations_and_complete() {
    let mut ufo = EndingCreditsSequence::start(GameEnding::Ufo);
    assert_eq!(
        ufo.music_theme(),
        CreditsMusicTheme::SilentHillUfoArrangement
    );
    ufo.tick(90.0, false);
    assert!(ufo.is_finished());

    let mut dog = EndingCreditsSequence::start(GameEnding::Dog);
    assert_eq!(dog.music_theme(), CreditsMusicTheme::DogBlooperPolka);
    dog.tick(5.0, true);
    dog.tick(1.0, true);
    assert!(dog.is_finished());

    let wish = EndingCreditsSequence::start(GameEnding::BornFromAWish);
    assert_eq!(wish.music_theme(), CreditsMusicTheme::LovePsalm);
}

#[test]
fn ufo_ending_blits_actual_retail_staff_tex_slides() {
    let game_root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2");
    if !game_root.join("data/pic/ufo/staff01.tex").exists() {
        return;
    }
    for i in 1..=7 {
        let rel = format!("data/pic/ufo/staff0{i}.tex");
        let decoded = load_ufo_slide_texture(&game_root, &rel, false)
            .unwrap_or_else(|| panic!("expected retail UFO slide {rel} to decode"));
        assert!(decoded.width > 0 && decoded.height > 0);
        assert_eq!(
            decoded.rgba.len(),
            (decoded.width as usize) * (decoded.height as usize) * 4
        );
    }

    let font = AtlasFont::load_embedded();
    let mut ufo = EndingCreditsSequence::start(GameEnding::Ufo);
    assert!(ufo.prepare_ufo_slide_from_disk(&game_root, false));
    // Advance past fade-in so slide alpha > 0
    ufo.tick(2.5, false);
    let mut rast = TextRasterizer::new(640, 480);
    ufo.render(&mut rast, &font);
    let non_black = rast
        .pixels
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|px| px[0] > 0 || px[1] > 0 || px[2] > 0)
        .count();
    assert!(
        non_black > 5_000,
        "expected retail UFO slide texture to blit visible pixels, got {non_black}"
    );
}
