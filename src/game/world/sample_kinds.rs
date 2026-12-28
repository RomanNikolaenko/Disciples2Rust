//! The first units (the Order of Dawn's and the Ash Forge's), taken out of the game to
//! make room for new ones (2026-12-27): only the tests of the rules still fight, hire and
//! grow with them. Their models and portraits are gone, so the paths here lead nowhere.

use super::battle::{Affliction, Aid, Reach};
use super::buildings::{Building, MAGE_TOWER, Opens};
use super::figure::FigureKind;
use super::hire::Offer;

/// Mixamo's paladin with sword and shield: idles, runs, strikes, reels from a blow to
/// the head and falls on its back.
pub static PALADIN: FigureKind = FigureKind {
    name: "Paladin",
    model: "models/hero/paladin.fbx",
    idle: Some("Idle"),
    run: Some("Run"),
    // The sword arm is fastest 0.83 s in: the blow lands then.
    attack: Some(("Attack", 0.85)),
    hit: Some("Hit"),
    death: Some("Death"),
    portrait: Some("models/hero/paladin_portrait.webp"),
    height_tiles: 0.85,
    facing: 0.4,
    health: 100,
    damage: [18, 28],
    large: false,
    initiative: 50,
    reach: Reach::Melee,
    experience: 150,
    worth: 60,
    gold: 60,
    upgrade: None,
    affliction: None,
    // A paladin's prayer mends a wounded fighter of its squad.
    aid: Some(Aid::Heal(30)),
    spy: false,
};

/// The Azure Aegis Knight (the user's Meshy AI character): runs with its own clip; its
/// idle, strike, flinch and fall are the paladin's, retargeted onto it (see its folder's
/// SOURCES.md).
pub static AEGIS_KNIGHT: FigureKind = FigureKind {
    name: "Aegis Knight",
    model: "models/aegis_knight/aegis_knight.fbx",
    idle: Some("Idle"),
    run: Some("Run"),
    attack: Some(("Attack", 0.85)),
    hit: Some("Hit"),
    death: Some("Death"),
    portrait: Some("models/aegis_knight/aegis_knight_portrait.webp"),
    height_tiles: 0.85,
    facing: 0.4,
    health: 100,
    damage: [18, 28],
    large: false,
    initiative: 50,
    reach: Reach::Melee,
    experience: 100,
    worth: 35,
    gold: 30,
    upgrade: Some(&GILDED_AEGIS),
    affliction: None,
    aid: None,
    spy: false,
};

/// One of the user's Meshy AI characters made without a skeleton (see each folder's
/// SOURCES.md), rigged in Blender: root at the feet, torso from the waist and head from
/// the neck (weights by height, so the pose, cloak and robe all follow), plus the arm
/// that holds its weapon with the weapon itself (both arms for the dancer's two blades,
/// the staff from the harbinger's hand). Five clips: it breathes and looks about, bobs
/// as it runs, strikes with its own weapon (an axe chop, a sword cut, a halberd chop, a
/// staff levelled at the foe, two blade slashes; the blow lands 0.75 s in), reels back
/// when struck and falls on its back.
const fn standing(
    name: &'static str,
    model: &'static str,
    portrait: &'static str,
    initiative: u32,
) -> FigureKind {
    FigureKind {
        name,
        model,
        idle: Some("Idle"),
        run: Some("Run"),
        attack: Some(("Attack", 0.75)),
        hit: Some("Hit"),
        death: Some("Death"),
        portrait: Some(portrait),
        height_tiles: 0.85,
        facing: 0.4,
        health: 100,
        damage: [18, 28],
        large: false,
        initiative,
        reach: Reach::Melee,
        experience: 120,
        worth: 45,
        gold: 40,
        upgrade: None,
        affliction: None,
        aid: None,
        spy: false,
    }
}

/// An orc warlord with an axe; its war cry makes its whole squad strike harder.
pub static IRONBOUND_WARLORD: FigureKind = FigureKind {
    aid: Some(Aid::WarCry {
        percent: 25,
        turns: 2,
    }),
    experience: 150,
    worth: 60,
    gold: 60,
    ..standing(
        "Ironbound Warlord",
        "models/ironbound_warlord/ironbound_warlord.fbx",
        "models/ironbound_warlord/ironbound_warlord_portrait.webp",
        50,
    )
};
/// A gilded knight with sword and shield: what an Aegis Knight becomes with
/// experience, so sturdier and harder-hitting.
pub static GILDED_AEGIS: FigureKind = FigureKind {
    health: 125,
    damage: [22, 32],
    experience: 160,
    worth: 55,
    gold: 50,
    ..standing(
        "Gilded Aegis",
        "models/gilded_aegis/gilded_aegis.fbx",
        "models/gilded_aegis/gilded_aegis_portrait.webp",
        50,
    )
};
/// A stone-armored sentinel with a spear and a tower shield: slow, and the sturdiest;
/// a blow of its shield may stun a foe for a turn.
pub static STONEBOUND_SENTINEL: FigureKind = FigureKind {
    health: 130,
    affliction: Some(Affliction::Paralysis { chance: 50 }),
    ..standing(
        "Stonebound Sentinel",
        "models/stonebound_sentinel/stonebound_sentinel.fbx",
        "models/stonebound_sentinel/stonebound_sentinel_portrait.webp",
        35,
    )
};
/// A horned, robed caster with a staff: its fire falls on the whole enemy squad, each
/// blow weaker than a sword's.
pub static CRIMSON_HARBINGER: FigureKind = FigureKind {
    health: 80,
    damage: [10, 16],
    reach: Reach::Magic,
    ..standing(
        "Crimson Harbinger",
        "models/crimson_harbinger/crimson_harbinger.fbx",
        "models/crimson_harbinger/crimson_harbinger_portrait.webp",
        40,
    )
};
/// A dark elf with two curved blades, poisoned.
pub static UNDERDARK_BLADE_DANCER: FigureKind = FigureKind {
    gold: 50,
    affliction: Some(Affliction::Poison {
        damage: 6,
        turns: 3,
    }),
    ..standing(
        "Underdark Blade Dancer",
        "models/underdark_blade_dancer/underdark_blade_dancer.fbx",
        "models/underdark_blade_dancer/underdark_blade_dancer_portrait.webp",
        60,
    )
};

/// A low-poly knight, standing idle (its file also holds walking, running, sword and
/// death clips).
pub static KNIGHT: FigureKind = FigureKind {
    name: "Knight",
    model: "models/hero/knight.fbx",
    idle: Some("Idle"),
    run: None,
    attack: None,
    hit: None,
    death: None,
    portrait: None,
    height_tiles: 0.85,
    facing: -0.4,
    health: 100,
    damage: [15, 25],
    large: false,
    initiative: 50,
    reach: Reach::Melee,
    experience: 100,
    worth: 35,
    gold: 30,
    upgrade: None,
    affliction: None,
    aid: None,
    spy: false,
};

/// The Order of Dawn's spy (docs/design.md "Spies"): a hero that walks alone, leading
/// nobody, and scouts, steals or poisons instead of fighting. *Default:* until a model
/// of its own comes it borrows the low-poly knight, which walks (its run clip leaves the
/// ground) and falls with its death clip; its numbers are a light fighter's.
pub static SPY: FigureKind = FigureKind {
    name: "Spy",
    model: "models/hero/knight.fbx",
    idle: Some("Idle"),
    run: Some("Walking"),
    attack: None,
    hit: None,
    death: Some("Death"),
    portrait: None,
    height_tiles: 0.85,
    facing: -0.4,
    health: 60,
    damage: [10, 16],
    large: false,
    initiative: 60,
    reach: Reach::Melee,
    experience: 120,
    worth: 40,
    gold: 40,
    upgrade: None,
    affliction: None,
    aid: None,
    spy: true,
};

/// A dragon resting on the map ("Idel_New" is the file's own spelling). The model's
/// head points along +X, so a turn of about -127° brings it towards the viewer and the
/// screen's left.
pub static DRAGON: FigureKind = FigureKind {
    name: "Dragon",
    model: "models/dragon/dragon.fbx",
    idle: Some("Idel_New"),
    run: None,
    attack: None,
    hit: None,
    death: None,
    portrait: None,
    height_tiles: 1.0,
    facing: -2.2,
    health: 300,
    damage: [30, 45],
    large: true,
    initiative: 35,
    reach: Reach::Magic,
    experience: 300,
    worth: 150,
    gold: 200,
    upgrade: None,
    affliction: None,
    aid: None,
    spy: false,
};

/// The kinds by name, as [`super::figure::kind_named`] reads them in tests.
pub static KINDS: [(&str, &FigureKind); 10] = [
    ("paladin", &PALADIN),
    ("aegis_knight", &AEGIS_KNIGHT),
    ("ironbound_warlord", &IRONBOUND_WARLORD),
    ("gilded_aegis", &GILDED_AEGIS),
    ("stonebound_sentinel", &STONEBOUND_SENTINEL),
    ("crimson_harbinger", &CRIMSON_HARBINGER),
    ("underdark_blade_dancer", &UNDERDARK_BLADE_DANCER),
    ("knight", &KNIGHT),
    ("spy", &SPY),
    ("dragon", &DRAGON),
];

/// The fighters and heroes a capital hires in tests.
pub static FIGHTERS: [Offer; 1] = [Offer {
    kind: &AEGIS_KNIGHT,
    price: 80,
}];
pub static HEROES: [Offer; 2] = [
    Offer {
        kind: &PALADIN,
        price: 200,
    },
    Offer {
        kind: &SPY,
        price: 150,
    },
];

/// Opens the Aegis Knight's branch, into the Gilded Aegis.
pub static GILDED_HALL: Building = Building {
    key: "gilded_hall",
    name: "Gilded Hall",
    price: 400,
    needs: None,
    opens: Opens::Branch(&AEGIS_KNIGHT),
};

/// The buildings of a capital in tests.
pub static TREE: [&Building; 2] = [&GILDED_HALL, &MAGE_TOWER];
