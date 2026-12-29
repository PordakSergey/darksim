//! Игровой мир: что в нём есть и откуда мы на него смотрим.
//! Ничего не знает о Vulkan и об окне.

mod area;
mod blueprints;
mod bushes;
mod camera;
mod construction;
mod fields;
mod grass;
mod hearths;
mod items;
mod light;
pub mod map;
mod needs;
mod picking;
mod random;
mod scene;
mod seasons;
mod settlers;
mod sky;
mod sounds;
mod structures;
mod time;
mod trees;
mod walking;
mod wind;
mod work;

pub use area::{Area, TilePos};
pub use camera::Camera;
pub use construction::Plan;
pub use fields::Crop;
pub use grass::{Tuft, grow as grow_grass};
pub use items::{Item, Pile};
pub use light::Light;
pub use needs::Needs;
pub use picking::Ray;
pub use random::random;
pub use scene::{Mark, MeshKind, Object, Scene, Selection};
pub use seasons::{Date, Season};
pub use settlers::{Activity, NAMES, Settler, SettlerId};
pub use sky::Sky;
pub use sounds::{Sound, SoundEvent, Surface};
pub use structures::{Design, MASK_SIZE, Material, Room, Structure};
