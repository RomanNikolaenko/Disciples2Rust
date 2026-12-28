//! The world map: terrain data, the figures standing on it (the hero, creatures,
//! scenery), the paths they walk, the turns they take, their battles, and the screen
//! that shows them.

pub mod ai;
pub mod battle;
pub mod battle_view;
pub mod buildings;
pub mod buildings_view;
pub mod camp_view;
pub mod camps;
pub mod clash;
pub mod diplomacy;
pub mod economy;
pub mod experience;
pub mod figure;
pub mod fog;
pub mod gear_view;
pub mod hire;
pub mod hire_view;
pub mod items;
pub mod lands;
pub mod map;
pub mod market_view;
pub mod markets;
pub mod marks;
pub mod merchant_view;
pub mod merchants;
pub mod minimap;
pub mod path;
pub mod relief;
pub mod ruins;
#[cfg(test)]
mod sample_kinds;
pub mod scenery;
pub mod screen;
pub mod skill_view;
pub mod skills;
pub mod spells;
pub mod spells_view;
pub mod spy;
pub mod squad;
pub mod squad_view;
pub mod tower_view;
pub mod towers;
pub mod trail;
pub mod training;
pub mod training_view;
pub mod treasures;
pub mod turns;
