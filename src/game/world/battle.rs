//! Battle rules: two squads fight in rounds until one side has no one on the field (the
//! decisions are in docs/design.md, "Battle"). They follow Gallean's battle (Apache-2.0,
//! see licenses/GALLEAN.md), rewritten from C# for this game's squads, units and supplies.
//!
//! **Order.** Everyone standing acts once a round, the highest initiative with 0 to 9 more
//! by luck first, drawn anew every round. A fighter may wait once a round, while someone is
//! still to act: it acts after everyone else, in the order they waited. One that strikes
//! twice has a second turn right after a strike (to strike or defend only), and one that is
//! urged acts at once, besides its own turn.
//!
//! **Reach.**
//! - melee: from its side's nearest line (the back one only once the front one is down) to
//!   the enemy's nearest line, its own lane and those beside it; anyone of that line when
//!   nobody stands there;
//! - ranged: any enemy;
//! - magic: the whole enemy squad at once.
//!
//! **A blow** lands or misses by its fighter's accuracy (see [`Fighter::accuracy`]); a hero
//! that strikes a whole squad does so in a random order, each further one less surely. A
//! ward may hold it off. Armor takes its share of the damage, up to [`MOST_ARMOR`] in 100,
//! and defending half of what is left; a blow that lands always does at least 1. Those it
//! hits and does not fell it may afflict too, with a chance of its own (see [`Ill`]), and
//! some blows give their fighter health (see [`Drain`]).
//!
//! **As a fighter's own turn comes** its defence and the wards it gave end; poison,
//! frostbite and blisters take their health, and may fell it; one that is held loses the
//! turn; one that is retreating leaves the field, alive.
//!
//! Some may help their own side instead of striking (see [`Aid`]), and a hero may use up
//! one of the supplies it carries (see [`Effect`]).
//!
//! **The end.** A side with no one on the field has lost; those of it that got away live.
//! The winners' healers then have a last turn each, while there is someone to mend. Each
//! fighter that falls is worth experience to the foes on the field at that moment, in equal
//! shares (see [`Battle::spoils`] and [`super::experience`]).
//!
//! The numbers come from `figure::FigureKind`; they are starting values to tune. What a
//! fighter does on its own is in [`mind`].

mod fighter;
mod mind;
#[cfg(test)]
mod tests;

use std::collections::VecDeque;

pub use fighter::{
    Affliction, Aid, Drain, Effect, Fighter, Ill, Lasting, MOST_ARMOR, Reach, Side, Source, Threat,
    Ward, sure,
};

use super::skills::more;
use super::squad::Line;

/// Luck adds up to this much, less one, to an initiative each round.
const LUCK: u32 = 10;
/// A hero that strikes a whole squad is this much less sure of each further one.
const FADES: u32 = 10;
/// In a battle nobody watches the attackers give up after this many rounds, the defenders
/// only defend after so many, and it is called off after the last.
const GIVE_UP_ROUND: u32 = 40;
const DIG_IN_ROUND: u32 = 55;
const LAST_ROUND: u32 = 70;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// The enemy has no one left on the field.
    Victory,
    /// The player's squad fell.
    Defeat,
    /// The player's squad left the field, at least one of it alive.
    Retreat,
}

/// How a blow at one fighter went.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Landing {
    Struck,
    Missed,
    /// A ward held it off.
    Warded,
}

/// What a blow did to one fighter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hit {
    pub target: usize,
    pub landing: Landing,
    pub damage: u32,
    /// The target was defending: the damage is already lessened.
    pub defended: bool,
    /// The target fell.
    pub fatal: bool,
    /// What took hold of it besides the damage.
    pub affliction: Option<Affliction>,
}

/// What an attack did: one hit, or one per enemy for magic; and whom it gave health, with
/// how much.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Strike {
    pub attacker: usize,
    pub hits: Vec<Hit>,
    pub drained: Vec<(usize, u32)>,
}

/// What an aid did: the fighters it reached, each with the health it gave back (none for
/// one that does not mend).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Help {
    pub helper: usize,
    pub aid: Aid,
    pub helped: Vec<(usize, u32)>,
}

/// What a supply did: to each enemy a scroll reached (a binding does no damage, and
/// paralyses), or the fighter a potion reached with the health it gave back (none but a
/// healing one's).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Usage {
    pub user: usize,
    pub effect: Effect,
    pub hits: Vec<Hit>,
    pub helped: Option<(usize, u32)>,
}

/// What befell a fighter as its turn came.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tick {
    /// An ill took `damage` health (`fatal`: it fell, and lost the turn).
    Eaten {
        fighter: usize,
        ill: Ill,
        damage: u32,
        fatal: bool,
    },
    /// It lost the turn: paralysed or petrified.
    Held(usize),
    /// It lost the turn on its way off the field.
    Retreats(usize),
    /// It left the field.
    Fled(usize),
}

/// What a battle gave once it is over.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Spoils {
    /// The experience each fighter takes, in [`Battle::fighters`]' order.
    pub experience: Vec<u32>,
    /// The gold the player takes (from a victory only).
    pub gold: u32,
}

impl Spoils {
    /// The experience the fighter at `index` takes.
    pub fn experience_of(&self, index: usize) -> u32 {
        self.experience.get(index).copied().unwrap_or(0)
    }
}

/// What a fighter does on its turn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Order {
    /// Strike this fighter (magic strikes its whole squad).
    Attack(usize),
    /// Help this fighter of its own side (some aids reach them all).
    Aid(usize),
    /// Use up the supply at this index of its supplies on `target` (a storm reaches
    /// the target's whole squad).
    Use {
        supply: usize,
        target: usize,
    },
    Defend,
    Wait,
    /// Leave the field as its next turn comes.
    Retreat,
}

/// What a side takes from a battle beyond the usual, percent more (a hero's skills).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Boons {
    /// Experience for each of its fighters left alive.
    pub experience: u32,
    /// Gold from a victory (the player's side only takes gold).
    pub gold: u32,
}

/// How a side takes to leaving the field.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Retreating {
    /// Its fighters may, and its leader does on its own once it looks lost.
    #[default]
    Freely,
    /// Its fighters may be scared off, but none goes on its own (a neutral guard).
    Unwilling,
    /// Nobody can: it fights behind walls.
    Never,
}

/// Why it is a fighter's turn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TurnKind {
    /// Its own of the round.
    Own,
    /// Its own again, after it waited.
    Resumed,
    /// Right after a strike, for one that strikes twice.
    Second,
    /// One of its side urged it.
    Granted,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Turn {
    fighter: usize,
    kind: TurnKind,
}

#[derive(Debug, Clone)]
pub struct Battle {
    fighters: Vec<Fighter>,
    /// What each side takes beyond the usual, and how it takes to leaving: the player's
    /// side's, the enemy's.
    boons: [Boons; 2],
    retreating: [Retreating; 2],
    /// The experience each fighter has earned so far.
    earned: Vec<u32>,
    /// Whose turn it is.
    current: Turn,
    /// Those still to act this round, the next first; then those who waited.
    queue: VecDeque<Turn>,
    waiting: VecDeque<Turn>,
    round: u32,
    rng: u64,
    /// How it ends, while the winners' healers have their last turns.
    won: Option<Outcome>,
    outcome: Option<Outcome>,
    /// What befell fighters as their turns came, since [`Self::take_ticks`].
    ticks: Vec<Tick>,
}

impl Battle {
    /// A battle of `fighters` (both sides); `seed` draws the order, the luck of the blows
    /// and their damage (the same seed, the same fight).
    pub fn new(fighters: Vec<Fighter>, seed: u64) -> Self {
        let mut battle = Self {
            earned: vec![0; fighters.len()],
            fighters,
            boons: [Boons::default(); 2],
            retreating: [Retreating::default(); 2],
            current: Turn {
                fighter: 0,
                kind: TurnKind::Own,
            },
            queue: VecDeque::new(),
            waiting: VecDeque::new(),
            round: 0,
            rng: scramble(seed),
            won: None,
            outcome: None,
            ticks: Vec::new(),
        };
        battle.pass();
        battle
    }

    pub fn fighters(&self) -> &[Fighter] {
        &self.fighters
    }

    /// The fighter whose turn it is.
    pub fn current(&self) -> usize {
        self.current.fighter
    }

    /// The side whose turn it is.
    pub fn turn(&self) -> Side {
        self.fighters
            .get(self.current.fighter)
            .map_or(Side::Player, |fighter| fighter.side)
    }

    /// From 1.
    pub fn round(&self) -> u32 {
        self.round
    }

    pub fn outcome(&self) -> Option<Outcome> {
        self.outcome
    }

    /// Whether it is won, and the winners' healers have their last turns: there is only
    /// mending to do.
    pub fn is_mending(&self) -> bool {
        self.won.is_some() && self.outcome.is_none()
    }

    /// Gives `side` what its hero's skills bring from the battle beyond the usual.
    pub fn set_boons(&mut self, side: Side, boons: Boons) {
        self.boons[side_slot(side)] = boons;
    }

    /// Says how `side` takes to leaving the field.
    pub fn set_retreating(&mut self, side: Side, retreating: Retreating) {
        self.retreating[side_slot(side)] = retreating;
    }

    /// What each fighter and the player take, as things stand: a fighter alive (on the
    /// field or away) the experience it earned, at least 1, the fallen nothing; the player,
    /// from a victory, the gold of the enemies that fell. A side's [`Boons`] add to it
    /// (rounded down).
    pub fn spoils(&self) -> Spoils {
        let experience = (self.fighters.iter().zip(&self.earned))
            .map(|(fighter, &earned)| {
                let boon = self.boons[side_slot(fighter.side)].experience;
                if fighter.is_alive() {
                    more(earned, boon).max(1)
                } else {
                    0
                }
            })
            .collect();
        let gold = if self.outcome == Some(Outcome::Victory) {
            let taken = (self.fighters.iter())
                .filter(|fighter| fighter.side == Side::Enemy && !fighter.is_alive())
                .map(|fighter| fighter.gold)
                .sum();
            more(taken, self.boons[side_slot(Side::Player)].gold)
        } else {
            0
        };
        Spoils { experience, gold }
    }

    /// The fighters of `side` on the field.
    fn standing(&self, side: Side) -> impl Iterator<Item = usize> + Clone + '_ {
        (self.fighters.iter().enumerate())
            .filter(move |(_, fighter)| fighter.side == side && fighter.is_standing())
            .map(|(index, _)| index)
    }

    /// The line of `side` that meets the enemy: the front one while anyone stands there.
    fn nearest_line(&self, side: Side) -> Line {
        let front =
            (self.standing(side)).any(|index| self.fighters[index].cell.line == Line::Front);
        if front { Line::Front } else { Line::Back }
    }

    /// Whom `attacker` can strike now (all of them at once for magic).
    pub fn targets(&self, attacker: usize) -> Vec<usize> {
        let Some(me) = self.fighters.get(attacker).filter(|me| me.is_standing()) else {
            return Vec::new();
        };
        if self.won.is_some() {
            return Vec::new();
        }
        let foe = other(me.side);
        let mut reached: Vec<usize> = match me.reach {
            Reach::Ranged | Reach::Magic => self.standing(foe).collect(),
            Reach::Melee if me.cell.line != self.nearest_line(me.side) => Vec::new(),
            Reach::Melee => {
                let line = self.nearest_line(foe);
                let met = (self.standing(foe)).filter(|&at| self.fighters[at].cell.line == line);
                let beside = |&at: &usize| self.fighters[at].cell.lane.abs_diff(me.cell.lane) <= 1;
                let near: Vec<usize> = met.clone().filter(beside).collect();
                if near.is_empty() { met.collect() } else { near }
            }
        };
        // One whose blows only afflict strikes whom they could take hold of.
        if me.damage[1] == 0 {
            reached.retain(|&at| {
                (me.affliction).is_some_and(|ill| self.fighters[at].may_suffer(&ill))
            });
        }
        reached
    }

    /// The fighter whose turn it is strikes `target` (magic: `target`'s whole squad);
    /// `None` once the battle is over or if it cannot reach `target`.
    pub fn attack(&mut self, target: usize) -> Option<Strike> {
        let attacker = self.current.fighter;
        let mut struck = self.targets(attacker);
        if !struck.contains(&target) {
            return None;
        }
        let me = self.fighters[attacker].clone();
        let mut accuracy = me.accuracy;
        let mut fades = 0;
        if me.reach != Reach::Magic {
            struck = vec![target];
        } else if me.leads {
            self.shuffle(&mut struck);
            fades = FADES;
        }
        let mut hits = Vec::with_capacity(struck.len());
        let mut taken = 0;
        for target in struck {
            let before = self.fighters[target].health;
            hits.push(self.blow(&me, target, accuracy));
            taken += before - self.fighters[target].health;
            accuracy = accuracy.saturating_sub(fades);
        }
        let drained = (me.drain).map_or_else(Vec::new, |drain| self.drain(attacker, drain, taken));
        if me.twice && self.current.kind != TurnKind::Second {
            self.queue.push_front(Turn {
                fighter: attacker,
                kind: TurnKind::Second,
            });
        } else {
            self.wear_off();
        }
        self.pass();
        Some(Strike {
            attacker,
            hits,
            drained,
        })
    }

    /// A blow of `me` at `target`, as sure as `accuracy`.
    fn blow(&mut self, me: &Fighter, target: usize, accuracy: u32) -> Hit {
        let mut hit = Hit {
            target,
            landing: Landing::Missed,
            damage: 0,
            defended: self.fighters[target].defending,
            fatal: false,
            affliction: None,
        };
        if !self.lands(accuracy) {
            return hit;
        }
        let hurts = me.damage[1] > 0;
        let ill = me.affliction.map(|affliction| Threat::An(affliction.kind));
        let threats: Vec<Threat> = std::iter::once(Threat::Of(me.source))
            .chain(ill.filter(|_| !hurts))
            .collect();
        if self.held_off(target, &threats) {
            hit.landing = Landing::Warded;
            return hit;
        }
        hit.landing = Landing::Struck;
        if hurts {
            let drawn = self.draw(me.damage);
            (hit.damage, hit.fatal) = self.wound(target, me.struck(drawn));
        }
        if let Some(affliction) = me.affliction.filter(|_| !hit.fatal) {
            // A blow that does nothing else has taken its chance already.
            let takes = self.fighters[target].may_suffer(&affliction)
                && (!hurts
                    || (self.lands(affliction.chance)
                        && !self.held_off(target, &[Threat::An(affliction.kind)])));
            if takes {
                hit.affliction = Some(self.afflict(target, affliction));
            }
        }
        hit
    }

    /// Whether something as sure as `accuracy` happens: when the mean of two draws of 0 to
    /// 99 is no higher.
    fn lands(&mut self, accuracy: u32) -> bool {
        match accuracy {
            0 => false,
            100.. => true,
            _ => (self.draw([0, 99]) + self.draw([0, 99])) / 2 <= accuracy,
        }
    }

    /// Whether a ward of `target`'s holds off `threats` (one that does so once is gone).
    fn held_off(&mut self, target: usize, threats: &[Threat]) -> bool {
        let fighter = &mut self.fighters[target];
        let Some(ward) = fighter.ward_against(threats) else {
            return false;
        };
        if fighter.wards[ward].once {
            fighter.wards.remove(ward);
        }
        true
    }

    /// `target` is dealt `damage`, less its armor's share: what it took, and whether it
    /// fell.
    fn wound(&mut self, target: usize, damage: u32) -> (u32, bool) {
        let fighter = &mut self.fighters[target];
        let damage = fighter.takes(damage);
        fighter.health = fighter.health.saturating_sub(damage);
        let fatal = fighter.health == 0;
        if fatal {
            self.fell(target);
        }
        (damage, fatal)
    }

    /// `affliction` takes hold of `target`. Returns what did: fear only holds for a turn
    /// one that cannot leave.
    fn afflict(&mut self, target: usize, affliction: Affliction) -> Affliction {
        let turns = self.draw(affliction.turns).max(1);
        let cornered = self.retreating[side_slot(self.fighters[target].side)] == Retreating::Never;
        let lasting = Some(Lasting {
            amount: affliction.power,
            turns,
        });
        let fighter = &mut self.fighters[target];
        match affliction.kind {
            Ill::Poison => fighter.poisoned = lasting,
            Ill::Frostbite => fighter.frostbitten = lasting,
            Ill::Blister => fighter.blistered = lasting,
            Ill::Paralysis => fighter.paralyzed = turns,
            Ill::Petrify => fighter.petrified = turns,
            Ill::Fear if cornered => {
                fighter.paralyzed = 1;
                return Affliction {
                    kind: Ill::Paralysis,
                    ..affliction
                };
            }
            Ill::Fear => fighter.retreating = Some(1),
            Ill::Weaken => fighter.weakened = lasting,
            Ill::Slow => fighter.slowed = lasting,
            Ill::Shatter => {
                fighter.shattered = (fighter.shattered + affliction.power).min(fighter.armor);
            }
        }
        affliction
    }

    /// `drain` gives `attacker` its share of the `taken` health and, if it shares, what it
    /// has no room for to the wounded of its side, evenly. Returns whom, with how much.
    fn drain(&mut self, attacker: usize, drain: Drain, taken: u32) -> Vec<(usize, u32)> {
        let mut left = (u64::from(taken) * u64::from(drain.percent) / 100) as u32;
        let mut healed = Vec::new();
        let kept = self.mend(attacker, left);
        if kept > 0 {
            healed.push((attacker, kept));
        }
        left -= kept;
        if !drain.shared {
            return healed;
        }
        let side = self.fighters[attacker].side;
        loop {
            let wounded: Vec<usize> = (self.standing(side))
                .filter(|&index| index != attacker && self.is_wounded(index))
                .collect();
            if left == 0 || wounded.is_empty() {
                return healed;
            }
            let share = (left / wounded.len() as u32).max(1);
            for index in wounded {
                let given = self.mend(index, share.min(left));
                left -= given;
                match healed.iter_mut().find(|(at, _)| *at == index) {
                    Some((_, sum)) => *sum += given,
                    None if given > 0 => healed.push((index, given)),
                    None => {}
                }
            }
        }
    }

    fn is_wounded(&self, index: usize) -> bool {
        let fighter = &self.fighters[index];
        fighter.health < fighter.max_health
    }

    /// The fighter at `index` gets up to `amount` health back, never above whole: how much
    /// it got.
    fn mend(&mut self, index: usize, amount: u32) -> u32 {
        let fighter = &mut self.fighters[index];
        let given = amount.min(fighter.max_health.saturating_sub(fighter.health));
        fighter.health += given;
        given
    }

    /// The fighter at `index` fell: nothing lasts on it any more, nor do the wards it gave,
    /// and the foes on the field share its worth (rounded down).
    fn fell(&mut self, index: usize) {
        let fallen = &mut self.fighters[index];
        fallen.cured();
        fallen.rallied = None;
        fallen.weakened = None;
        fallen.slowed = None;
        fallen.shattered = 0;
        fallen.warded = None;
        fallen.retreating = None;
        fallen.defending = false;
        fallen.wards.retain(|ward| ward.from.is_none());
        let (side, worth) = (fallen.side, fallen.worth);
        self.end_wards_of(index);
        let foes: Vec<usize> = self.standing(other(side)).collect();
        for &foe in &foes {
            self.earned[foe] = self.earned[foe].saturating_add(worth / foes.len() as u32);
        }
    }

    /// The wards that `giver` gave end.
    fn end_wards_of(&mut self, giver: usize) {
        for fighter in &mut self.fighters {
            fighter.wards.retain(|ward| ward.from != Some(giver));
        }
    }

    /// Whom `helper` can help now: those of its side its aid would do something for; no one
    /// without an aid, or once the battle is won unless it mends.
    pub fn aided(&self, helper: usize) -> Vec<usize> {
        let Some(me) = self.fighters.get(helper).filter(|me| me.is_standing()) else {
            return Vec::new();
        };
        let Some(aid) = (me.aid).filter(|aid| self.won.is_none() || aid.mends()) else {
            return Vec::new();
        };
        if self.outcome.is_some() || self.second_blow() {
            return Vec::new();
        }
        (self.fighters.iter().enumerate())
            .filter(|(_, fighter)| fighter.side == me.side)
            .filter(|&(index, fighter)| match aid {
                Aid::Revive(_) => !fighter.is_alive() && !fighter.revived,
                _ if !fighter.is_standing() => false,
                Aid::Heal(_) | Aid::HealAll(_) => self.is_wounded(index),
                Aid::Cure => fighter.curable() > 0,
                Aid::WarCry { .. } => true,
                Aid::Urge => {
                    index != helper && fighter.retreating.is_none() && fighter.aid != Some(aid)
                }
                Aid::Protect(threat) => {
                    fighter.retreating.is_none() && fighter.ward_against(&[threat]).is_none()
                }
            })
            .map(|(index, _)| index)
            .collect()
    }

    /// The fighter whose turn it is helps `target` (some aids: its whole side); `None`
    /// once the battle is over or if it cannot help `target`.
    pub fn aid(&mut self, target: usize) -> Option<Help> {
        let helper = self.current.fighter;
        let aided = self.aided(helper);
        if !aided.contains(&target) {
            return None;
        }
        let aid = self.fighters[helper].aid?;
        // The helper's own turn counts first: its war cry lasts its next turns.
        self.wear_off();
        let helped = match aid {
            Aid::Heal(amount) => vec![(target, self.mend(target, amount))],
            Aid::HealAll(amount) => (aided.into_iter())
                .map(|index| (index, self.mend(index, amount)))
                .collect(),
            Aid::Cure => {
                self.fighters[target].cured();
                vec![(target, 0)]
            }
            Aid::Revive(percent) => {
                let fighter = &mut self.fighters[target];
                let whole = u64::from(fighter.max_health);
                fighter.health = ((whole * u64::from(percent.min(100)) / 100) as u32).max(1);
                fighter.revived = true;
                vec![(target, fighter.health)]
            }
            Aid::WarCry { percent, turns } => {
                for &index in &aided {
                    self.fighters[index].rallied = Some(Lasting {
                        amount: percent,
                        turns,
                    });
                }
                aided.into_iter().map(|index| (index, 0)).collect()
            }
            Aid::Urge => {
                self.queue.push_front(Turn {
                    fighter: target,
                    kind: TurnKind::Granted,
                });
                vec![(target, 0)]
            }
            Aid::Protect(against) => {
                self.fighters[target].wards.push(Ward {
                    against,
                    once: false,
                    from: Some(helper),
                });
                vec![(target, 0)]
            }
        };
        self.pass();
        Some(Help {
            helper,
            aid,
            helped,
        })
    }

    /// Whom `user` can use its supply at `supply` on now: a potion, those of its side
    /// standing (for healing the wounded ones, for cleansing the ill ones); a scroll, every
    /// enemy standing (for binding those not held); no one without such a supply, on a
    /// second blow's turn, or once the battle is won.
    pub fn supplied(&self, user: usize, supply: usize) -> Vec<usize> {
        let Some(me) = self.fighters.get(user).filter(|me| me.is_standing()) else {
            return Vec::new();
        };
        let Some(&effect) = me.supplies.get(supply) else {
            return Vec::new();
        };
        if self.won.is_some() || self.second_blow() {
            return Vec::new();
        }
        let side = if effect.on_foes() {
            other(me.side)
        } else {
            me.side
        };
        self.standing(side)
            .filter(|&index| match effect {
                Effect::Heal(_) => self.is_wounded(index),
                Effect::Cleanse => self.fighters[index].curable() > 0,
                Effect::Bind => !self.fighters[index].is_held(),
                _ => true,
            })
            .collect()
    }

    /// The fighter whose turn it is uses up its supply at `supply` on `target` (a storm:
    /// on `target`'s whole squad); `None` once the battle is over or if it cannot.
    pub fn use_supply(&mut self, supply: usize, target: usize) -> Option<Usage> {
        let user = self.current.fighter;
        let reached = self.supplied(user, supply);
        if !reached.contains(&target) {
            return None;
        }
        let effect = self.fighters[user].supplies.remove(supply);
        // The user's own turn counts first: what it gives itself lasts its next turns.
        self.wear_off();
        let mut usage = Usage {
            user,
            effect,
            hits: Vec::new(),
            helped: None,
        };
        let mut healed = 0;
        match effect {
            Effect::Fire(damage) => {
                usage.hits.push(self.scorch(target, damage, Source::Fire));
            }
            Effect::Storm(damage) => {
                usage.hits = (reached.into_iter())
                    .map(|index| self.scorch(index, damage, Source::Air))
                    .collect();
            }
            Effect::Bind => {
                let affliction = Affliction {
                    kind: Ill::Paralysis,
                    power: 0,
                    turns: [1, 1],
                    chance: sure(),
                };
                let threats = [Threat::Of(Source::Mind), Threat::An(affliction.kind)];
                let (landing, affliction) = if self.held_off(target, &threats) {
                    (Landing::Warded, None)
                } else {
                    let took = self.afflict(target, affliction);
                    (Landing::Struck, Some(took))
                };
                usage.hits.push(Hit {
                    target,
                    landing,
                    damage: 0,
                    defended: false,
                    fatal: false,
                    affliction,
                });
            }
            Effect::Heal(amount) => healed = self.mend(target, amount),
            Effect::Cleanse => self.fighters[target].cured(),
            Effect::Might(lasting) => self.fighters[target].rallied = Some(lasting),
            Effect::Ward(lasting) => self.fighters[target].warded = Some(lasting),
        }
        if !effect.on_foes() {
            usage.helped = Some((target, healed));
        }
        self.pass();
        Some(usage)
    }

    /// A scroll's `damage` on `target`: it never misses, but a ward may hold it off.
    fn scorch(&mut self, target: usize, damage: u32, source: Source) -> Hit {
        let defended = self.fighters[target].defending;
        let warded = self.held_off(target, &[Threat::Of(source)]);
        let (damage, fatal) = if warded {
            (0, false)
        } else {
            self.wound(target, damage)
        };
        Hit {
            target,
            landing: if warded {
                Landing::Warded
            } else {
                Landing::Struck
            },
            damage,
            defended,
            fatal,
            affliction: None,
        }
    }

    /// What befell fighters as their turns came since the last call, oldest first.
    pub fn take_ticks(&mut self) -> Vec<Tick> {
        std::mem::take(&mut self.ticks)
    }

    /// The fighter whose turn it is defends (once the battle is won: it leaves its turn);
    /// false once the battle is over.
    pub fn defend(&mut self) -> bool {
        if self.outcome.is_some() {
            return false;
        }
        if self.won.is_none() {
            self.fighters[self.current.fighter].defending = true;
        }
        self.wear_off();
        self.pass();
        true
    }

    /// Whether the fighter whose turn it is may wait: once a round, on its own turn, while
    /// someone else is still to act in it.
    pub fn can_wait(&self) -> bool {
        self.won.is_none()
            && self.current.kind == TurnKind::Own
            && (self.queue.iter().chain(&self.waiting))
                .any(|turn| self.fighters[turn.fighter].is_standing())
    }

    /// The fighter whose turn it is waits: it acts again at the round's end.
    pub fn wait(&mut self) -> bool {
        if !self.can_wait() {
            return false;
        }
        self.waiting.push_back(Turn {
            kind: TurnKind::Resumed,
            ..self.current
        });
        self.advance();
        true
    }

    /// Whether the fighter whose turn it is may leave the field: not between two blows, nor
    /// from behind walls, nor one already on its way out.
    pub fn can_retreat(&self) -> bool {
        self.won.is_none()
            && !self.second_blow()
            && self.fighters[self.current.fighter].retreating.is_none()
            && self.retreating[side_slot(self.turn())] != Retreating::Never
    }

    /// The fighter whose turn it is retreats: it leaves the field as its next turn comes,
    /// or the one after if it waited in this round.
    pub fn retreat(&mut self) -> bool {
        if !self.can_retreat() {
            return false;
        }
        let waited = self.current.kind == TurnKind::Resumed;
        self.fighters[self.current.fighter].retreating = Some(1 + u32::from(waited));
        self.wear_off();
        self.pass();
        true
    }

    /// Whether this is the turn of a second blow: there is only striking and defending.
    fn second_blow(&self) -> bool {
        self.current.kind == TurnKind::Second
    }

    /// Fights the battle out with every fighter doing what it would on its own (see
    /// [`Self::choose`]). The enemy's side attacks: after [`GIVE_UP_ROUND`] rounds it
    /// leaves; should even that not end the battle, it is left undecided. Returns the
    /// supplies used up, by whom (their heroes' bags lose them), oldest first. Nothing
    /// waits to be shown: the ticks are dropped.
    pub fn play_out(&mut self) -> Vec<(usize, Effect)> {
        let mut used = Vec::new();
        while self.outcome.is_none() && self.round <= LAST_ROUND {
            let order = match self.turn() {
                Side::Enemy if self.round > GIVE_UP_ROUND && self.can_retreat() => Order::Retreat,
                Side::Player if self.round > DIG_IN_ROUND => Order::Defend,
                _ => self.choose(),
            };
            let done = match order {
                Order::Attack(target) => self.attack(target).is_some(),
                Order::Aid(target) => self.aid(target).is_some(),
                Order::Use { supply, target } => match self.use_supply(supply, target) {
                    Some(usage) => {
                        used.push((usage.user, usage.effect));
                        true
                    }
                    None => false,
                },
                Order::Defend => self.defend(),
                Order::Wait => self.wait(),
                Order::Retreat => self.retreat(),
            };
            // (An order the rules refuse is taken as defending: each turn moves it on.)
            if !done {
                self.defend();
            }
        }
        self.ticks.clear();
        used
    }

    /// How the battle ends as things stand: a side with no one on the field has lost.
    fn decided(&self) -> Option<Outcome> {
        if self.standing(Side::Player).next().is_none() {
            let away = (self.fighters.iter())
                .any(|fighter| fighter.side == Side::Player && fighter.is_alive());
            Some(if away {
                Outcome::Retreat
            } else {
                Outcome::Defeat
            })
        } else if self.standing(Side::Enemy).next().is_none() {
            Some(Outcome::Victory)
        } else {
            None
        }
    }

    /// The turn is over: the next one's comes, or the battle's end.
    fn pass(&mut self) {
        self.settle();
        self.advance();
    }

    /// Once a side has lost, the winners are rid of what eats them, and those of them who
    /// mend have the last turns.
    fn settle(&mut self) {
        if self.won.is_some() {
            return;
        }
        let Some(won) = self.decided() else {
            return;
        };
        self.won = Some(won);
        self.queue.clear();
        self.waiting.clear();
        self.current.kind = TurnKind::Own;
        let side = match won {
            Outcome::Victory => Side::Player,
            Outcome::Defeat | Outcome::Retreat => Side::Enemy,
        };
        for fighter in self.fighters.iter_mut().filter(|one| one.side == side) {
            fighter.poisoned = None;
            fighter.frostbitten = None;
            fighter.blistered = None;
        }
        let mut healers: Vec<usize> = (self.standing(side))
            .filter(|&index| !self.fighters[index].is_held() && !self.aided(index).is_empty())
            .collect();
        healers.sort_by_key(|&index| std::cmp::Reverse(self.fighters[index].initiative));
        self.queue = (healers.into_iter())
            .map(|fighter| Turn {
                fighter,
                kind: TurnKind::Own,
            })
            .collect();
    }

    /// The turn passes to the next fighter that can act, starting a new round when everyone
    /// has; or the battle is over. What befalls fighters as their turns come is kept for
    /// [`Self::take_ticks`].
    fn advance(&mut self) {
        while self.outcome.is_none() {
            let next = (self.queue.pop_front()).or_else(|| self.waiting.pop_front());
            let Some(turn) = next else {
                if self.won.is_some() {
                    self.outcome = self.won;
                } else {
                    self.start_round();
                }
                continue;
            };
            if !self.fighters[turn.fighter].is_standing() {
                continue;
            }
            // Until it is seen whether it can: what one may do depends on whose turn it is.
            self.current = turn;
            if self.won.is_some() {
                if self.aided(turn.fighter).is_empty() {
                    continue;
                }
                return;
            }
            if self.starts(turn) {
                return;
            }
            self.settle();
        }
    }

    /// `turn` comes: whether its fighter gets to act.
    fn starts(&mut self, turn: Turn) -> bool {
        let Turn {
            fighter: index,
            kind,
        } = turn;
        self.fighters[index].defending = false;
        if kind == TurnKind::Own {
            self.end_wards_of(index);
            for ill in Ill::ALL {
                let Some(eater) = self.fighters[index].eater(ill) else {
                    continue;
                };
                let Some(lasting) = *eater else {
                    continue;
                };
                *eater = lasting.later();
                let fighter = &mut self.fighters[index];
                let damage = lasting.amount.min(fighter.health);
                fighter.health -= damage;
                let fatal = fighter.health == 0;
                self.ticks.push(Tick::Eaten {
                    fighter: index,
                    ill,
                    damage,
                    fatal,
                });
                if fatal {
                    self.fell(index);
                    return false;
                }
            }
        }
        let fighter = &mut self.fighters[index];
        if fighter.is_held() {
            if kind == TurnKind::Own {
                fighter.paralyzed = fighter.paralyzed.saturating_sub(1);
                fighter.petrified = fighter.petrified.saturating_sub(1);
            }
            self.wear_off();
            self.ticks.push(Tick::Held(index));
            return false;
        }
        if kind == TurnKind::Granted {
            return true;
        }
        match fighter.retreating {
            None => true,
            Some(left) if left > 1 => {
                fighter.retreating = Some(left - 1);
                self.ticks.push(Tick::Retreats(index));
                false
            }
            Some(_) => {
                fighter.retreating = None;
                fighter.fled = true;
                self.end_wards_of(index);
                self.ticks.push(Tick::Fled(index));
                false
            }
        }
    }

    /// The turn of the fighter whose turn it is is over: what makes its blows stronger or
    /// weaker and a potion's ward on it have one turn less to last (a turn it was urged to
    /// is not one of them).
    fn wear_off(&mut self) {
        if self.current.kind == TurnKind::Granted {
            return;
        }
        let fighter = &mut self.fighters[self.current.fighter];
        for lasting in [
            &mut fighter.rallied,
            &mut fighter.weakened,
            &mut fighter.warded,
        ] {
            *lasting = lasting.and_then(Lasting::later);
        }
    }

    /// Everyone standing acts once more, the quickest first.
    fn start_round(&mut self) {
        self.round += 1;
        let mut order: Vec<(u32, usize)> = Vec::new();
        for index in 0..self.fighters.len() {
            if self.fighters[index].is_standing() {
                let quickness = self.fighters[index].quickness() + self.draw([0, LUCK - 1]);
                order.push((quickness, index));
            }
            let slowed = &mut self.fighters[index].slowed;
            *slowed = slowed.and_then(Lasting::later);
        }
        order.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
        self.queue = (order.into_iter())
            .map(|(_, fighter)| Turn {
                fighter,
                kind: TurnKind::Own,
            })
            .collect();
    }

    /// A number from `low` to `high`, both included.
    fn draw(&mut self, [low, high]: [u32; 2]) -> u32 {
        let span = u64::from(high.saturating_sub(low)) + 1;
        low + (self.next_random() % span) as u32
    }

    fn shuffle(&mut self, list: &mut [usize]) {
        for last in (1..list.len()).rev() {
            list.swap(last, self.draw([0, last as u32]) as usize);
        }
    }

    /// xorshift64*: plenty for drawing luck.
    fn next_random(&mut self) -> u64 {
        self.rng ^= self.rng >> 12;
        self.rng ^= self.rng << 25;
        self.rng ^= self.rng >> 27;
        self.rng.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
}

/// A side's place in per-side arrays: the player's first.
fn side_slot(side: Side) -> usize {
    match side {
        Side::Player => 0,
        Side::Enemy => 1,
    }
}

/// The other side.
pub fn other(side: Side) -> Side {
    match side {
        Side::Player => Side::Enemy,
        Side::Enemy => Side::Player,
    }
}

/// Spreads `seed` over all bits (nearby seeds start far apart), never 0: xorshift stays
/// at 0 once there.
fn scramble(seed: u64) -> u64 {
    let mixed = (seed ^ 0x9E37_79B9_7F4A_7C15).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    let mixed = mixed ^ (mixed >> 31);
    if mixed == 0 { 1 } else { mixed }
}
