//! Who fights in a battle, and what their attacks, aids and supplies do (the rules that use
//! them are in [`super`]). The damage, the armor and what lasts on a fighter follow
//! Gallean's battle (Apache-2.0, see licenses/GALLEAN.md).

use serde::Deserialize;

use super::super::experience;
use super::super::figure::FigureKind;
use super::super::squad::{Cell, Line};

/// Which side of the battle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Player,
    Enemy,
}

/// Whom a fighter's attack reaches (see [`super::Battle::targets`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Reach {
    Melee,
    Ranged,
    Magic,
}

/// What an attack is made of: a ward may hold off all of one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    #[default]
    Weapon,
    Mind,
    Life,
    Death,
    Fire,
    Water,
    Earth,
    Air,
}

/// What may take hold of a fighter that is struck.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Ill {
    /// It loses health as each of its next turns begins. The three are apart: a fighter may
    /// have them all at once.
    Poison,
    Frostbite,
    Blister,
    /// It loses its next turns.
    Paralysis,
    Petrify,
    /// It flees as its next turn comes.
    Fear,
    /// Its blows are weaker, for its next turns.
    Weaken,
    /// It acts later, for the next rounds.
    Slow,
    /// It loses armor, to the battle's end.
    Shatter,
}

impl Ill {
    pub const ALL: [Self; 9] = [
        Self::Poison,
        Self::Frostbite,
        Self::Blister,
        Self::Paralysis,
        Self::Petrify,
        Self::Fear,
        Self::Weaken,
        Self::Slow,
        Self::Shatter,
    ];

    /// Whether it takes health turn after turn.
    pub fn eats(self) -> bool {
        matches!(self, Self::Poison | Self::Frostbite | Self::Blister)
    }

    /// Whether it costs its fighter whole turns.
    pub fn holds(self) -> bool {
        matches!(self, Self::Paralysis | Self::Petrify)
    }

    /// Whether how strong it is matters (see [`Affliction::power`]).
    pub fn has_power(self) -> bool {
        !self.holds() && self != Self::Fear
    }
}

/// What a blow does besides its damage to those it hits and does not fell. (A kind whose
/// blows do no damage has nothing but this.)
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Affliction {
    pub kind: Ill,
    /// The health lost each turn, the percent the blows or the initiative lose, or the
    /// armor lost.
    #[serde(default)]
    pub power: u32,
    /// How many turns it lasts: drawn from the first to the second.
    #[serde(default = "one_turn")]
    pub turns: [u32; 2],
    /// How sure it is, as [`Fighter::accuracy`].
    #[serde(default = "sure")]
    pub chance: u32,
}

/// The least a kind's data has to say of its affliction and accuracy.
pub fn sure() -> u32 {
    100
}

fn one_turn() -> [u32; 2] {
    [1, 1]
}

/// What a ward holds off: an attack made of something, or an ill of a kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(
    untagged,
    expecting = "neither what attacks are made of (weapon, mind, life, death, fire, water, \
                 earth, air) nor an ill (poison, frostbite, blister, paralysis, petrify, fear, \
                 weaken, slow, shatter)"
)]
pub enum Threat {
    Of(Source),
    An(Ill),
}

/// A ward on a fighter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ward {
    pub against: Threat,
    /// It is used up by the first it holds off; else it holds off every one.
    pub once: bool,
    /// Who gave it (it ends as that one's next turn begins); `None`: its fighter's own.
    pub from: Option<usize>,
}

/// An attack that gives its fighter health.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Drain {
    /// The share of the health it takes.
    pub percent: u32,
    /// What its fighter has no room for goes to the wounded of its side.
    #[serde(default)]
    pub shared: bool,
}

/// What a fighter may do for its own side instead of striking.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Aid {
    /// One wounded fighter of its side gets this much health back (never above whole).
    Heal(u32),
    /// All the wounded of its side do.
    HealAll(u32),
    /// One is rid of what eats its health and of what holds it.
    Cure,
    /// One that fell gets back up with this share of its whole health (once a battle).
    Revive(u32),
    /// Everyone standing on its side, itself too, strikes `percent` harder for their
    /// next `turns` turns.
    WarCry { percent: u32, turns: u32 },
    /// Another one acts at once, besides its own turn.
    Urge,
    /// One is warded against this until the giver's next turn.
    Protect(Threat),
}

impl Aid {
    /// Whether it gives health: only that is of use once the foe is beaten.
    pub fn mends(self) -> bool {
        matches!(self, Self::Heal(_) | Self::HealAll(_) | Self::Revive(_))
    }

    /// It with the health it heals made `stronger`.
    pub fn healing(self, stronger: impl Fn(u32) -> u32) -> Self {
        match self {
            Self::Heal(amount) => Self::Heal(stronger(amount)),
            Self::HealAll(amount) => Self::HealAll(stronger(amount)),
            other => other,
        }
    }
}

/// What a supply does as its user uses it up (instead of acting otherwise on its turn):
/// a potion's on a fighter of its side, a scroll's on the enemy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Effect {
    /// One wounded fighter gets this much health back (never above whole).
    Heal(u32),
    /// One fighter is rid of what a [`Aid::Cure`] rids it of.
    Cleanse,
    /// One fighter strikes `amount` percent harder for its next `turns` turns (in a war
    /// cry's place).
    Might(Lasting),
    /// One fighter has `amount` more armor for its next `turns` turns.
    Ward(Lasting),
    /// This much damage to one enemy, lessened by its armor as a blow's.
    Fire(u32),
    /// This much damage to every enemy standing, the same way.
    Storm(u32),
    /// One enemy loses its next turn.
    Bind,
}

impl Effect {
    /// A scroll's, used on the enemy (a potion's goes to its user's own side).
    pub fn on_foes(self) -> bool {
        matches!(self, Effect::Fire(_) | Effect::Storm(_) | Effect::Bind)
    }
}

/// Something that lasts a fighter's next few turns: how strong, and how many turns.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Lasting {
    pub amount: u32,
    pub turns: u32,
}

impl Lasting {
    /// It a turn later; `None` once it is over.
    pub fn later(self) -> Option<Self> {
        (self.turns > 1).then_some(Self {
            turns: self.turns - 1,
            ..self
        })
    }
}

/// The most armor counts (percent of a blow taken off), whatever it comes from.
pub const MOST_ARMOR: u32 = 90;
/// What defending adds: this share of what the armor lets through.
const DEFENCE: u32 = 50;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fighter {
    pub side: Side,
    /// It leads its squad: a hero.
    pub leads: bool,
    /// Its place in its squad; a large one's is the front one of its lane.
    pub cell: Cell,
    pub large: bool,
    pub health: u32,
    pub max_health: u32,
    /// Smallest and largest damage of a blow; none for one that only afflicts.
    pub damage: [u32; 2],
    /// How often its blows land: they do when the mean of two draws of 0 to 99 is no
    /// higher (so 80 is a good nine times in ten, 50 a half).
    pub accuracy: u32,
    pub source: Source,
    pub initiative: u32,
    pub reach: Reach,
    /// It strikes again right after a strike.
    pub twice: bool,
    pub drain: Option<Drain>,
    /// Percent of a blow taken off (its kind's, a hero's shield wall, a city's walls).
    pub armor: u32,
    pub wards: Vec<Ward>,
    /// Defending: harder to hurt until its next turn starts.
    pub defending: bool,
    /// Experience its foes share if it falls, and the gold it brings the player.
    pub worth: u32,
    pub gold: u32,
    /// What its blows do besides damage, and what it may do for its side.
    pub affliction: Option<Affliction>,
    pub aid: Option<Aid>,
    /// The health it loses as each of its next turns begins, to each of the ills that eat
    /// it.
    pub poisoned: Option<Lasting>,
    pub frostbitten: Option<Lasting>,
    pub blistered: Option<Lasting>,
    /// How many of its next turns it loses.
    pub paralyzed: u32,
    pub petrified: u32,
    /// Its blows are this many percent stronger, or weaker, for its next turns.
    pub rallied: Option<Lasting>,
    pub weakened: Option<Lasting>,
    /// Its initiative is this many percent less for the next rounds.
    pub slowed: Option<Lasting>,
    /// The armor it lost.
    pub shattered: u32,
    /// A potion's ward: this much more armor for its next turns.
    pub warded: Option<Lasting>,
    /// It is retreating: it leaves the field as this turn of its next ones comes.
    pub retreating: Option<u32>,
    /// It has left the field, alive.
    pub fled: bool,
    /// It fell and got back up in this battle.
    pub revived: bool,
    /// What it carries to use up (a hero's potions and scrolls), by what each does.
    pub supplies: Vec<Effect>,
}

impl Fighter {
    /// A fighter of `kind` at `level` on `side`, standing at `cell` of its squad with
    /// `health`; each level above the first adds to its health, damage, worth, healing
    /// and what its ills eat.
    pub fn of(kind: &FigureKind, level: u32, side: Side, cell: Cell, health: u32) -> Self {
        let grown = |value| experience::at_level(value, level);
        let [low, high] = kind.damage.map(grown);
        let max_health = grown(kind.health);
        let ward = |once: bool| {
            move |&against: &Threat| Ward {
                against,
                once,
                from: None,
            }
        };
        Self {
            side,
            leads: false,
            cell: if kind.large {
                Cell {
                    line: Line::Front,
                    ..cell
                }
            } else {
                cell
            },
            large: kind.large,
            health: health.min(max_health),
            max_health,
            damage: [low.min(high), low.max(high)],
            accuracy: kind.accuracy,
            source: kind.source,
            initiative: kind.initiative,
            reach: kind.reach,
            twice: kind.twice,
            drain: kind.drain,
            armor: kind.armor,
            wards: (kind.immune.iter().map(ward(false)))
                .chain(kind.resists.iter().map(ward(true)))
                .collect(),
            defending: false,
            worth: grown(kind.worth),
            gold: kind.gold,
            affliction: kind.affliction.map(|affliction| Affliction {
                power: if affliction.kind.eats() {
                    grown(affliction.power)
                } else {
                    affliction.power
                },
                ..affliction
            }),
            aid: kind.aid.map(|aid| aid.healing(grown)),
            poisoned: None,
            frostbitten: None,
            blistered: None,
            paralyzed: 0,
            petrified: 0,
            rallied: None,
            weakened: None,
            slowed: None,
            shattered: 0,
            warded: None,
            retreating: None,
            fled: false,
            revived: false,
            supplies: Vec::new(),
        }
    }

    pub fn is_alive(&self) -> bool {
        self.health > 0
    }

    /// Alive and on the field.
    pub fn is_standing(&self) -> bool {
        self.is_alive() && !self.fled
    }

    /// Whether it cannot act: paralysed or petrified.
    pub fn is_held(&self) -> bool {
        self.paralyzed > 0 || self.petrified > 0
    }

    /// How many blows in 100 it lands, all told (see [`Self::accuracy`]).
    pub fn hit_chance(&self) -> u32 {
        // Of the pairs of draws, those whose mean (rounded down) is no higher.
        let accuracy = self.accuracy.min(100);
        let most = 2 * accuracy + 1;
        let landing: u32 = (0..100)
            .map(|first: u32| (most + 1).saturating_sub(first).min(100))
            .sum();
        if accuracy == 0 {
            0
        } else {
            (landing + 50) / 100
        }
    }

    /// Percent of a blow taken off now.
    pub fn guard(&self) -> u32 {
        let ward = self.warded.map_or(0, |ward| ward.amount);
        let armor = (self.armor + ward)
            .saturating_sub(self.shattered)
            .min(MOST_ARMOR);
        if self.defending {
            (armor + DEFENCE * (100 - armor) / 100).min(MOST_ARMOR)
        } else {
            armor
        }
    }

    /// What is left of `damage` past its guard: at least 1, unless there is none.
    pub fn takes(&self, damage: u32) -> u32 {
        let stopped = u64::from(damage) * u64::from(self.guard()) / 100;
        (damage - stopped as u32).max(damage.min(1))
    }

    /// `drawn` damage of its blow as strong as it strikes now.
    pub fn struck(&self, drawn: u32) -> u32 {
        let share = |lasting: Option<Lasting>| {
            u64::from(drawn) * u64::from(lasting.map_or(0, |lasting| lasting.amount)) / 100
        };
        let damage = (u64::from(drawn) + share(self.rallied)).saturating_sub(share(self.weakened));
        u32::try_from(damage).unwrap_or(u32::MAX)
    }

    /// What it is to act by this round, before luck.
    pub fn quickness(&self) -> u32 {
        let less = self.slowed.map_or(0, |slowed| slowed.amount.min(100));
        self.initiative - (u64::from(self.initiative) * u64::from(less) / 100) as u32
    }

    /// The ward that would hold `threats` off, by its index among [`Self::wards`]: one that
    /// holds off every one before one that would be used up.
    pub fn ward_against(&self, threats: &[Threat]) -> Option<usize> {
        let find = |once: bool| {
            (self.wards.iter())
                .position(|ward| ward.once == once && threats.contains(&ward.against))
        };
        find(false).or_else(|| find(true))
    }

    /// The health each of the ills that eat it takes, and for how many turns.
    pub fn eaten(&self) -> [(Ill, Option<Lasting>); 3] {
        [
            (Ill::Poison, self.poisoned),
            (Ill::Frostbite, self.frostbitten),
            (Ill::Blister, self.blistered),
        ]
    }

    /// Where the `ill` that eats it is kept; `None` for another ill.
    pub(super) fn eater(&mut self, ill: Ill) -> Option<&mut Option<Lasting>> {
        match ill {
            Ill::Poison => Some(&mut self.poisoned),
            Ill::Frostbite => Some(&mut self.frostbitten),
            Ill::Blister => Some(&mut self.blistered),
            _ => None,
        }
    }

    /// How many ills it has that a cure rids it of.
    pub fn curable(&self) -> usize {
        self.eaten()
            .iter()
            .filter(|(_, lasting)| lasting.is_some())
            .count()
            + usize::from(self.paralyzed > 0)
            + usize::from(self.petrified > 0)
    }

    /// It is rid of what eats and what holds it.
    pub(super) fn cured(&mut self) {
        self.poisoned = None;
        self.frostbitten = None;
        self.blistered = None;
        self.paralyzed = 0;
        self.petrified = 0;
    }

    /// Whether `affliction` could take hold of it: nothing that eats takes the place of
    /// something stronger, nothing holds one that is held or fleeing already, and nothing
    /// lessens it less than it is.
    pub fn may_suffer(&self, affliction: &Affliction) -> bool {
        let free = self.retreating.is_none() && !self.is_held();
        let weaker = |lasting: Option<Lasting>| {
            lasting.is_none_or(|lasting| lasting.amount < affliction.power)
        };
        match affliction.kind {
            Ill::Poison | Ill::Frostbite | Ill::Blister => {
                let now = self.eaten().into_iter();
                let has = now
                    .filter(|(ill, _)| *ill == affliction.kind)
                    .find_map(|(_, lasting)| lasting);
                self.retreating.is_none()
                    && has.is_none_or(|lasting| lasting.amount <= affliction.power)
            }
            Ill::Paralysis | Ill::Petrify => !self.is_held(),
            Ill::Fear => free,
            Ill::Weaken => free && self.damage[1] > 0 && weaker(self.weakened),
            Ill::Slow => self.retreating.is_none() && weaker(self.slowed),
            Ill::Shatter => self.armor > self.shattered,
        }
    }
}
