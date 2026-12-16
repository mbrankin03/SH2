//! Static NTSC-frame-indexed FMV subtitle cues (SH2:EE `Patches/FmvSubtitles.cpp`).

use super::header::BinkHeader;

/// Timed subtitle cue synchronized to NTSC 29.97 FPS base frame indices (`Patches/FmvSubtitles.cpp`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FmvSubtitleCue {
    /// Start frame in NTSC `29.97` FPS reference timeline.
    pub start_ntsc_frame: u32,
    /// End frame in NTSC `29.97` FPS reference timeline.
    pub end_ntsc_frame: u32,
    /// Subtitle dialogue text displayed over the FMV.
    pub text: &'static str,
}

/// Subtitle cues for cutscenes that lack retail `.mes` subtitles or when testing without retail assets.
/// Dialogue FMVs use exact frame timings matching the retail PS2/PC engine. Cutscenes without
/// subtitles in retail Silent Hill 2 (e.g. `open` attract movie per `SLUS_202.28` `MoviePlayOPMovie`
/// `0x00287910:209` `movieSetSubTitleData(0, 0, 0)`, `toilet` mirror scene, `water` car scene)
/// return an empty slice.
pub fn fmv_subtitles_for_movie(movie_id: &str) -> &'static [FmvSubtitleCue] {
    match movie_id {
        "hakaba" => &[
            FmvSubtitleCue {
                start_ntsc_frame: 564,
                end_ntsc_frame: 624,
                text: "Excuse me, I...",
            },
            FmvSubtitleCue {
                start_ntsc_frame: 630,
                end_ntsc_frame: 720,
                text: "I, I'm sorry...I, I....\nI was just....",
            },
            FmvSubtitleCue {
                start_ntsc_frame: 720,
                end_ntsc_frame: 831,
                text: "No, it's okay.\nI didn't mean to scare you.",
            },
            FmvSubtitleCue {
                start_ntsc_frame: 831,
                end_ntsc_frame: 921,
                text: "I'm kind of lost.",
            },
            FmvSubtitleCue {
                start_ntsc_frame: 987,
                end_ntsc_frame: 1026,
                text: "Lost?",
            },
        ],
        "deai" => &[
            FmvSubtitleCue {
                start_ntsc_frame: 12,
                end_ntsc_frame: 54,
                text: "Mary?",
            },
            FmvSubtitleCue {
                start_ntsc_frame: 246,
                end_ntsc_frame: 327,
                text: "No... you're not.",
            },
            FmvSubtitleCue {
                start_ntsc_frame: 327,
                end_ntsc_frame: 405,
                text: "Do I look like your girlfriend?",
            },
            FmvSubtitleCue {
                start_ntsc_frame: 405,
                end_ntsc_frame: 522,
                text: "No... my late wife.",
            },
            FmvSubtitleCue {
                start_ntsc_frame: 522,
                end_ntsc_frame: 582,
                text: "I can't believe it...",
            },
            FmvSubtitleCue {
                start_ntsc_frame: 582,
                end_ntsc_frame: 708,
                text: "You could be her twin.\nYour face, your voice...",
            },
            FmvSubtitleCue {
                start_ntsc_frame: 708,
                end_ntsc_frame: 798,
                text: "Just your hair and clothes are\ndifferent.",
            },
            FmvSubtitleCue {
                start_ntsc_frame: 798,
                end_ntsc_frame: 873,
                text: "My name... is Maria.",
            },
            FmvSubtitleCue {
                start_ntsc_frame: 873,
                end_ntsc_frame: 966,
                text: "I don't look like a ghost. \nDo I?",
            },
        ],
        "hei" => &[
            FmvSubtitleCue {
                start_ntsc_frame: 36,
                end_ntsc_frame: 174,
                text: "It was you, wasn't it? \nYou're the one who stepped\non my hand.",
            },
            FmvSubtitleCue {
                start_ntsc_frame: 174,
                end_ntsc_frame: 210,
                text: "I don't know...",
            },
            FmvSubtitleCue {
                start_ntsc_frame: 210,
                end_ntsc_frame: 306,
                text: "Maybe I did...",
            },
            FmvSubtitleCue {
                start_ntsc_frame: 306,
                end_ntsc_frame: 429,
                text: "What's a little girl like you doing\nhere anyway?",
            },
            FmvSubtitleCue {
                start_ntsc_frame: 429,
                end_ntsc_frame: 522,
                text: "Huh?\nAre you blind or something?",
            },
            FmvSubtitleCue {
                start_ntsc_frame: 522,
                end_ntsc_frame: 606,
                text: "What's that letter?",
            },
            FmvSubtitleCue {
                start_ntsc_frame: 606,
                end_ntsc_frame: 708,
                text: "None of your business.",
            },
            FmvSubtitleCue {
                start_ntsc_frame: 708,
                end_ntsc_frame: 774,
                text: "You didn't love Mary anyway!",
            },
            FmvSubtitleCue {
                start_ntsc_frame: 774,
                end_ntsc_frame: 804,
                text: "Wait!",
            },
            FmvSubtitleCue {
                start_ntsc_frame: 804,
                end_ntsc_frame: 873,
                text: "How do you know Mary's name!",
            },
        ],
        "knife" => &[FmvSubtitleCue {
            start_ntsc_frame: 201,
            end_ntsc_frame: 279,
            text: "Oh... it's you.",
        }],
        "saikai" => &[
            FmvSubtitleCue {
                start_ntsc_frame: 0,
                end_ntsc_frame: 45,
                text: "James!",
            },
            FmvSubtitleCue {
                start_ntsc_frame: 45,
                end_ntsc_frame: 90,
                text: "Mary!",
            },
            FmvSubtitleCue {
                start_ntsc_frame: 90,
                end_ntsc_frame: 255,
                text: "Oh Maria it's you...\nI thought you were....",
            },
            FmvSubtitleCue {
                start_ntsc_frame: 255,
                end_ntsc_frame: 300,
                text: "Sorry...",
            },
            FmvSubtitleCue {
                start_ntsc_frame: 348,
                end_ntsc_frame: 477,
                text: "Anyway, I'm glad you're alive...",
            },
            FmvSubtitleCue {
                start_ntsc_frame: 501,
                end_ntsc_frame: 528,
                text: "\"Anyway\"!?",
            },
            FmvSubtitleCue {
                start_ntsc_frame: 528,
                end_ntsc_frame: 585,
                text: "What do you mean \"Anyway\"!?",
            },
            FmvSubtitleCue {
                start_ntsc_frame: 585,
                end_ntsc_frame: 678,
                text: "You don't sound very happy\nto see me.",
            },
            FmvSubtitleCue {
                start_ntsc_frame: 678,
                end_ntsc_frame: 744,
                text: "I was almost killed back there!",
            },
            FmvSubtitleCue {
                start_ntsc_frame: 744,
                end_ntsc_frame: 819,
                text: "Why didn't you try to save me?",
            },
            FmvSubtitleCue {
                start_ntsc_frame: 819,
                end_ntsc_frame: 918,
                text: "All you care about is that dead\nwife of yours!",
            },
            FmvSubtitleCue {
                start_ntsc_frame: 918,
                end_ntsc_frame: 1035,
                text: "I've never been so scared in my\nwhole life!",
            },
            FmvSubtitleCue {
                start_ntsc_frame: 1035,
                end_ntsc_frame: 1188,
                text: "You couldn't care less about me,\ncould you?",
            },
            FmvSubtitleCue {
                start_ntsc_frame: 1230,
                end_ntsc_frame: 1284,
                text: "No, I just...",
            },
            FmvSubtitleCue {
                start_ntsc_frame: 1284,
                end_ntsc_frame: 1344,
                text: "Then stay with me!",
            },
            FmvSubtitleCue {
                start_ntsc_frame: 1344,
                end_ntsc_frame: 1413,
                text: "Don't ever leave me alone!",
            },
            FmvSubtitleCue {
                start_ntsc_frame: 1413,
                end_ntsc_frame: 1572,
                text: "You're supposed to take care\nof me!",
            },
            FmvSubtitleCue {
                start_ntsc_frame: 1572,
                end_ntsc_frame: 1692,
                text: "So what about Laura?\nDid you find her?",
            },
            FmvSubtitleCue {
                start_ntsc_frame: 1692,
                end_ntsc_frame: 1800,
                text: "Yeah, but she ran away.",
            },
            FmvSubtitleCue {
                start_ntsc_frame: 1800,
                end_ntsc_frame: 1896,
                text: "We've got to find her!",
            },
        ],
        "rouya" => &[
            FmvSubtitleCue {
                start_ntsc_frame: 63,
                end_ntsc_frame: 174,
                text: "Killin' a person ain't no big deal.",
            },
            FmvSubtitleCue {
                start_ntsc_frame: 174,
                end_ntsc_frame: 285,
                text: "Just put the gun to their head... pow!",
            },
            FmvSubtitleCue {
                start_ntsc_frame: 348,
                end_ntsc_frame: 495,
                text: "You... you killed him?",
            },
            FmvSubtitleCue {
                start_ntsc_frame: 570,
                end_ntsc_frame: 657,
                text: "B, but... it wasn't my fault.",
            },
            FmvSubtitleCue {
                start_ntsc_frame: 657,
                end_ntsc_frame: 759,
                text: "He, he made me do it!",
            },
            FmvSubtitleCue {
                start_ntsc_frame: 795,
                end_ntsc_frame: 891,
                text: "Calm down, Eddie.",
            },
            FmvSubtitleCue {
                start_ntsc_frame: 891,
                end_ntsc_frame: 960,
                text: "Tell me what happened.",
            },
            FmvSubtitleCue {
                start_ntsc_frame: 960,
                end_ntsc_frame: 1104,
                text: "That guy... he, he had it coming!",
            },
            FmvSubtitleCue {
                start_ntsc_frame: 1104,
                end_ntsc_frame: 1203,
                text: "I didn't do anything.\nHe just came after me!",
            },
            FmvSubtitleCue {
                start_ntsc_frame: 1203,
                end_ntsc_frame: 1296,
                text: "Besides he was making fun of\nme with his eyes!",
            },
            FmvSubtitleCue {
                start_ntsc_frame: 1296,
                end_ntsc_frame: 1386,
                text: "Like that other one...",
            },
            FmvSubtitleCue {
                start_ntsc_frame: 1386,
                end_ntsc_frame: 1500,
                text: "Just for that you killed him?",
            },
            FmvSubtitleCue {
                start_ntsc_frame: 1500,
                end_ntsc_frame: 1614,
                text: "Whadda ya mean \"Just for that\"!",
            },
            FmvSubtitleCue {
                start_ntsc_frame: 1647,
                end_ntsc_frame: 1770,
                text: "Eddie, you can't just kill someone\ncause of the way they looked\nat you...",
            },
            FmvSubtitleCue {
                start_ntsc_frame: 1770,
                end_ntsc_frame: 1896,
                text: "Oh yeah! Why not?",
            },
            FmvSubtitleCue {
                start_ntsc_frame: 1941,
                end_ntsc_frame: 2049,
                text: "'Til now, I always let people walk\nall over me.",
            },
            FmvSubtitleCue {
                start_ntsc_frame: 2049,
                end_ntsc_frame: 2130,
                text: "Just like that stupid dog.",
            },
            FmvSubtitleCue {
                start_ntsc_frame: 2130,
                end_ntsc_frame: 2265,
                text: "He had it coming too!!",
            },
        ],
        "korosu_a" => &[
            FmvSubtitleCue {
                start_ntsc_frame: 249,
                end_ntsc_frame: 375,
                text: "Killin' a person ain't no big deal.",
            },
            FmvSubtitleCue {
                start_ntsc_frame: 375,
                end_ntsc_frame: 480,
                text: "Just put the gun to their head... pow!",
            },
        ],
        "korosu_b" => &[
            FmvSubtitleCue {
                start_ntsc_frame: 24,
                end_ntsc_frame: 78,
                text: "Whadda ya mean \"Just for that\"!",
            },
            FmvSubtitleCue {
                start_ntsc_frame: 78,
                end_ntsc_frame: 237,
                text: "Eddie, you can't just kill someone\ncause of the way they looked\nat you...",
            },
            FmvSubtitleCue {
                start_ntsc_frame: 237,
                end_ntsc_frame: 300,
                text: "Oh yeah! Why not?",
            },
            FmvSubtitleCue {
                start_ntsc_frame: 300,
                end_ntsc_frame: 420,
                text: "'Til now, I always let people walk\nall over me.",
            },
            FmvSubtitleCue {
                start_ntsc_frame: 420,
                end_ntsc_frame: 519,
                text: "Just like that stupid dog.",
            },
            FmvSubtitleCue {
                start_ntsc_frame: 519,
                end_ntsc_frame: 570,
                text: "He had it coming too!!",
            },
            FmvSubtitleCue {
                start_ntsc_frame: 570,
                end_ntsc_frame: 612,
                text: "Eddie!!",
            },
            FmvSubtitleCue {
                start_ntsc_frame: 660,
                end_ntsc_frame: 744,
                text: "He he. I was just jokin', James.",
            },
        ],
        "murder" => &[
            FmvSubtitleCue {
                start_ntsc_frame: 45,
                end_ntsc_frame: 195,
                text: "Are you taping again?\nC'mon...",
            },
            FmvSubtitleCue {
                start_ntsc_frame: 258,
                end_ntsc_frame: 375,
                text: "I don't know why, but I just\nlove it here.",
            },
            FmvSubtitleCue {
                start_ntsc_frame: 375,
                end_ntsc_frame: 459,
                text: "It's so peaceful.",
            },
            FmvSubtitleCue {
                start_ntsc_frame: 459,
                end_ntsc_frame: 501,
                text: "You know what I heard?",
            },
            FmvSubtitleCue {
                start_ntsc_frame: 501,
                end_ntsc_frame: 636,
                text: "This whole area used to be a\nsacred place.",
            },
            FmvSubtitleCue {
                start_ntsc_frame: 636,
                end_ntsc_frame: 723,
                text: "I think I can see why.",
            },
            FmvSubtitleCue {
                start_ntsc_frame: 723,
                end_ntsc_frame: 807,
                text: "It's too bad we have to leave...",
            },
            FmvSubtitleCue {
                start_ntsc_frame: 807,
                end_ntsc_frame: 948,
                text: "Please promise you'll take me\nagain, James.",
            },
        ],
        _ => &[],
    }
}

/// Looks up the active subtitle text for a movie at a given video frame index, automatically
/// rescaling the frame index for 59.94 FPS SH2:EE videos (`Patches/FmvSubtitles.cpp`).
pub fn active_subtitle_for_frame(
    movie_id: &str,
    header: &BinkHeader,
    video_frame: u32,
) -> Option<&'static str> {
    let ntsc_frame = header.subtitle_ntsc_frame(video_frame);
    let cues = fmv_subtitles_for_movie(movie_id);
    for cue in cues {
        if ntsc_frame >= cue.start_ntsc_frame && ntsc_frame <= cue.end_ntsc_frame {
            return Some(cue.text);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn open_attract_fmv_has_no_subtitles_per_movie_play_op_movie() {
        // `SLUS_202.28` `movie/movie_main.c` `MoviePlayOPMovie` (`0x00287910:209`):
        // `movieSetSubTitleData(0, 0, 0)` — opening attract movie has zero subtitles.
        assert!(fmv_subtitles_for_movie("open").is_empty());
        assert!(fmv_subtitles_for_movie("toilet").is_empty());
        assert!(!fmv_subtitles_for_movie("hakaba").is_empty());
        assert!(!fmv_subtitles_for_movie("deai").is_empty());
    }
}
