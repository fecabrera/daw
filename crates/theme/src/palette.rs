use ecolor::Color32;

pub const BACKGROUND: Color32 = Color32::from_rgb(18, 18, 18);
pub const PANEL: Color32 = Color32::from_rgb(30, 30, 30);
pub const INPUT: Color32 = Color32::from_rgb(15, 15, 15);
pub const BORDER: Color32 = Color32::from_rgb(55, 55, 55);
pub const DIVIDER: Color32 = Color32::from_rgb(8, 8, 8);
pub const TEXT: Color32 = Color32::from_rgb(199, 201, 204);
pub const TIME_UNIT: Color32 = Color32::from_rgb(170, 174, 179);
pub const SECONDARY: Color32 = Color32::from_rgb(139, 143, 148);
pub const GRID: Color32 = Color32::from_rgb(40, 40, 40);
pub const GRID_SUBDIVISION: Color32 = Color32::from_rgb(28, 28, 28);
pub const MISSING: Color32 = Color32::from_rgb(47, 47, 47);
pub const WARNING: Color32 = Color32::from_rgb(213, 165, 89);
pub const ERROR: Color32 = Color32::from_rgb(223, 100, 100);
pub const METER: Color32 = Color32::from_rgb(92, 179, 80);
/// Surface and foreground colors for custom painting. Clip palettes are independent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Palette {
    pub background: Color32,
    pub panel: Color32,
    pub button_background: Color32,
    pub input: Color32,
    pub border: Color32,
    pub divider: Color32,
    pub text: Color32,
    pub hover_text: Option<Color32>,
    pub time_unit: Color32,
    pub secondary: Color32,
    pub grid: Color32,
    pub grid_subdivision: Color32,
    pub piano_white_key: Color32,
    pub piano_white_key_pressed: Color32,
    pub piano_black_key: Color32,
    pub piano_black_key_pressed: Color32,
    pub piano_key_label: Color32,
    pub missing: Color32,
    pub warning: Color32,
    pub error: Color32,
    pub meter: Color32,
}

pub const DARK: Palette = Palette {
    background: BACKGROUND,
    panel: PANEL,
    button_background: Color32::from_gray(43),
    input: INPUT,
    border: BORDER,
    divider: DIVIDER,
    text: TEXT,
    hover_text: None,
    time_unit: TIME_UNIT,
    secondary: SECONDARY,
    grid: GRID,
    grid_subdivision: GRID_SUBDIVISION,
    piano_white_key: Color32::from_gray(218),
    piano_white_key_pressed: Color32::from_gray(193),
    piano_black_key: Color32::from_gray(26),
    piano_black_key_pressed: Color32::from_gray(53),
    piano_key_label: Color32::from_gray(37),
    missing: MISSING,
    warning: WARNING,
    error: ERROR,
    meter: METER,
};

/// Near-white workspace surfaces with darker control and separator colors.
pub const LIGHT: Palette = Palette {
    background: Color32::from_rgb(251, 251, 251),
    panel: Color32::WHITE,
    button_background: Color32::from_gray(240),
    input: Color32::from_rgb(234, 234, 240),
    border: Color32::from_gray(224),
    divider: Color32::from_rgb(220, 220, 220),
    text: Color32::from_rgb(40, 43, 47),
    hover_text: None,
    time_unit: Color32::from_rgb(85, 89, 94),
    secondary: Color32::from_rgb(96, 100, 105),
    grid: Color32::from_rgb(208, 210, 213),
    grid_subdivision: Color32::from_rgb(221, 223, 225),
    piano_white_key: Color32::from_gray(253),
    piano_white_key_pressed: Color32::from_gray(225),
    piano_black_key: Color32::from_gray(33),
    piano_black_key_pressed: Color32::from_gray(58),
    piano_key_label: Color32::from_gray(59),
    missing: Color32::from_rgb(219, 221, 223),
    warning: Color32::from_rgb(150, 93, 0),
    error: Color32::from_rgb(179, 38, 30),
    meter: Color32::from_rgb(56, 142, 60),
};

pub const SILVER_THEME_NAME: &str = "Silver";

/// Neutral grey surfaces shared by SoundDesk and plugin editors.
pub const SILVER: Palette = Palette {
    background: Color32::from_gray(229),
    panel: Color32::from_gray(236),
    button_background: Color32::from_gray(229),
    input: Color32::from_gray(216),
    border: Color32::from_gray(216),
    divider: Color32::from_gray(216),
    secondary: Color32::from_gray(110),
    grid: Color32::from_gray(208),
    grid_subdivision: Color32::from_gray(220),
    missing: Color32::from_gray(216),
    ..LIGHT
};
