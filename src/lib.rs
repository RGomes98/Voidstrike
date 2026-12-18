pub mod audio;
pub mod common;
pub mod foes;
pub mod game;
pub mod gfx;
pub mod net;
pub mod run;
pub mod ships;
pub mod ui;
pub mod world;

use game::Voidstrike;

redixel::entry_point!(Voidstrike::new());
