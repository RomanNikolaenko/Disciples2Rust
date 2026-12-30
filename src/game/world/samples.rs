//! The entries of the tests' own data files (`tests/data`) that the tests name.

use std::sync::LazyLock;

use super::buildings::{self, Building};
use super::figure::{self, FigureKind};
use super::spells::{self, Spell};

macro_rules! samples {
    ($find:path => $kind:ty: $($name:ident = $key:literal),+ $(,)?) => {
        $(pub static $name: LazyLock<&'static $kind> =
            LazyLock::new(|| $find($key).expect($key));)+
    };
}

samples! { figure::kind_named => FigureKind:
    PALADIN = "paladin",
    AEGIS_KNIGHT = "aegis_knight",
    GILDED_AEGIS = "gilded_aegis",
    CRIMSON_HARBINGER = "crimson_harbinger",
    UNDERDARK_BLADE_DANCER = "underdark_blade_dancer",
    KNIGHT = "knight",
    SPY = "spy",
    DRAGON = "dragon",
}

samples! { buildings::named => Building:
    GILDED_HALL = "gilded_hall",
    MAGE_TOWER = "mage_tower",
}

samples! { spells::named => Spell:
    SUNLANCE = "sunlance",
    HEALING_LIGHT = "healing_light",
    MORNING_CLARITY = "morning_clarity",
    SHIELD_OF_FIRST_LIGHT = "shield_of_first_light",
    RADIANT_JUDGEMENT = "radiant_judgement",
    HAWKS_EYE = "hawks_eye",
    GENTLE_RAIN = "gentle_rain",
    HAILSTORM = "hailstorm",
}
