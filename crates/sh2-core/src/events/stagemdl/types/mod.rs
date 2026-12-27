//! Constants, [`StageModelKind`], and state structs for animated stage-placed `.mdl` props
//! (`stagemdl.c`).

pub mod constants;
pub mod state;

pub use constants::*;
pub use state::*;

/// Identifies which stage-placed `.mdl` prop an instance represents.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StageModelKind {
    /// Hotel Lobby Music Box (`Stage 40`, `0x0524`, `data/chr/item/org.mdl`).
    HotelMusicBox,
    /// Hotel 3F Corridor Key orbiting on Music Box (`Stage 40`, `0x0747`, `data/chr/item/x_key3f.mdl`).
    HotelKey3F,
    /// Labyrinth Rotating Cube Room (`Stage 34`, `0x0522`, `data/chr/item/cub.mdl`).
    LabyrinthRotatingCube,
    /// Labyrinth Spinning Fan (`Stage 34`, `0x0523`, `data/chr/item/fan.mdl`).
    LabyrinthFan,
    /// Labyrinth Elevator Gate (`Stage 34`, `0x0530`, `data/chr/item/b_ell.mdl`).
    LabyrinthElevatorGate,
    /// Labyrinth Hanging Noose Ropes (`Stage 36`, `0x041c`, `data/chr/item/b_rop.mdl`, 6 instances).
    LabyrinthRope,
    /// Labyrinth Prisoner Cage (`Stage 36`, `0x043a`, `data/chr/item/b_ori.mdl`).
    LabyrinthCage,
    /// Hotel 2F Employee Elevator (`Stage 41`, `0x0556`, `data/chr/item/evj.mdl`).
    HotelEmployeeElevator,
    /// Otherworld Hotel BF Elevator (`Stage 43`, `0x0519`, `data/chr/item/evk.mdl`).
    HotelOtherworldElevator,
    /// Final Boss Rooftop Bed/Frame (`Stages 48..=51`, `0x0517`, `data/chr/item/lsi.mdl`).
    RooftopBedFrame,
    /// BFW Baldwin Mansion 1F Door (`Stage 55`, `0x0572`, `data/chr2/item/b_d2x.mdl`).
    BfwMansionDoor,
    /// BFW Baldwin Mansion 1F Intact Statue (`Stage 55`, `0x0566`, `data/chr2/item/s0x.mdl`).
    BfwStatueIntact,
    /// BFW Baldwin Mansion 1F Moved Statue (`Stage 55`, `0x0567`, `data/chr2/item/s1x.mdl`).
    BfwStatueMoved,
    /// Old Man Coin in Garbage Chute (`Stage 13`, `0x071f`, `data/chr/item/x_coinelder.mdl`).
    OldManCoin,
    /// Maria Resting in Brookhaven Room S3 (`Stage 20`, `0x0106`, `data/chr/mar/hhh_mar.mdl`).
    MariaRestingRoomS3,
    /// Abstract Daddy Room 24-Bone Wall Pistons (`Stage 35`, `ps97`, `0x051f`, `data/chr/item/cda.mdl`).
    AbstractDaddyPistons,
    /// Eddie Boss Room 2 (`ps193`) Hanging Meat Carcasses (`Stage 37`, `0x0421`, `data/chr/item/b_nik.mdl`, 11 instances).
    EddieHangingMeat,
}

impl StageModelKind {
    /// Returns the original PS2/PC `chara_data_load` model kind ID.
    #[inline]
    #[must_use]
    pub const fn model_kind_id(self) -> u16 {
        match self {
            Self::HotelMusicBox => MODEL_KIND_HOTEL_MUSIC_BOX,
            Self::HotelKey3F => MODEL_KIND_HOTEL_KEY_3F,
            Self::LabyrinthRotatingCube => MODEL_KIND_LABYRINTH_CUBE,
            Self::LabyrinthFan => MODEL_KIND_LABYRINTH_FAN,
            Self::LabyrinthElevatorGate => MODEL_KIND_LABYRINTH_ELEVATOR_GATE,
            Self::LabyrinthRope => MODEL_KIND_LABYRINTH_ROPE,
            Self::LabyrinthCage => MODEL_KIND_LABYRINTH_CAGE,
            Self::HotelEmployeeElevator => MODEL_KIND_HOTEL_EMPLOYEE_ELEVATOR,
            Self::HotelOtherworldElevator => MODEL_KIND_HOTEL_OTHERWORLD_ELEVATOR,
            Self::RooftopBedFrame => MODEL_KIND_ROOFTOP_BED_FRAME,
            Self::BfwMansionDoor => MODEL_KIND_BFW_MANSION_DOOR,
            Self::BfwStatueIntact => MODEL_KIND_BFW_STATUE_INTACT,
            Self::BfwStatueMoved => MODEL_KIND_BFW_STATUE_MOVED,
            Self::OldManCoin => MODEL_KIND_OLD_MAN_COIN,
            Self::MariaRestingRoomS3 => MODEL_KIND_MARIA_RESTING,
            Self::AbstractDaddyPistons => MODEL_KIND_ABSTRACT_DADDY_PISTONS,
            Self::EddieHangingMeat => super::eddie_meat::MODEL_KIND_EDDIE_HANGING_MEAT,
        }
    }

    /// Returns the canonical relative `.mdl` path under `data/` (`sh2pc.exe` `item_list` `0x0088a910`
    /// and `0x008d8bbc` for Maria Room S3 `0x0106`).
    #[inline]
    #[must_use]
    pub const fn asset_rel_path(self) -> &'static str {
        match self {
            Self::HotelMusicBox => "chr/item/org.mdl",
            Self::HotelKey3F => "chr/item/x_key3f.mdl",
            Self::LabyrinthRotatingCube => "chr/item/cub.mdl",
            Self::LabyrinthFan => "chr/item/fan.mdl",
            Self::LabyrinthElevatorGate => "chr/item/b_ell.mdl",
            Self::LabyrinthRope => "chr/item/b_rop.mdl",
            Self::LabyrinthCage => "chr/item/b_ori.mdl",
            Self::HotelEmployeeElevator => "chr/item/evj.mdl",
            Self::HotelOtherworldElevator => "chr/item/evk.mdl",
            Self::RooftopBedFrame => "chr/item/lsi.mdl",
            Self::BfwMansionDoor => "chr2/item/b_d2x.mdl",
            Self::BfwStatueIntact => "chr2/item/s0x.mdl",
            Self::BfwStatueMoved => "chr2/item/s1x.mdl",
            Self::OldManCoin => "chr/item/x_coinelder.mdl",
            Self::MariaRestingRoomS3 => "chr/mar/hhh_mar.mdl",
            Self::AbstractDaddyPistons => "chr/item/cda.mdl",
            Self::EddieHangingMeat => "chr/item/b_nik.mdl",
        }
    }

    /// Returns the optional relative `.anm` path under `data/` for skeletally animated stage models.
    #[inline]
    #[must_use]
    pub const fn anm_rel_path(self) -> Option<&'static str> {
        match self {
            Self::MariaRestingRoomS3 => Some(MARIA_ROOM_S3_ANM_REL_PATH),
            Self::EddieHangingMeat => Some(super::eddie_meat::EDDIE_MEAT_ANM_REL_PATH),
            _ => None,
        }
    }
}
