//! Battle rules: two squads fight in rounds until one side has no one standing or the
//! player retreats (the decisions are in docs/design.md, "Battle").
//!
//! Every fighter still standing acts once a round, in order of initiative with a random
//! spread of ±10%. On its turn a fighter attacks, defends (blows against it are halved
//! until its next turn starts), waits (it acts again once the others in the round have;
//! once a round) or, on the player's side, retreats with the whole squad. Whom it can
//! strike depends on its reach:
//! - melee: the enemy's front line, or the back line once the front line is down; from
//!   its own back line, only once its own front line is down;
//! - ranged: any enemy;
//! - magic: the whole enemy squad at once.
//!
//! Some blows do more than damage (see [`Affliction`]): poison takes health as each of
//! the struck fighter's next few turns begins, paralysis may cost it its next turn.
//! Some fighters may help their own side instead of striking (see [`Aid`]): heal a
//! wounded fighter, or raise a war cry that makes the whole squad strike harder for
//! their next turns. A turn lost to paralysis counts as one of them; a wait does not.
//!
//! A hero may instead use up one of the supplies it carries (see [`Effect`]): a potion
//! on a fighter of its side, a scroll on the enemy, whatever their reach.
//!
//! Once it is over, the fighters left standing on each side share the worth of the foes
//! that fell, and a victorious player takes the gold of the whole enemy squad (see
//! [`Battle::spoils`] and [`super::experience`]).
//!
//! The numbers come from `figure::FigureKind`; they are starting values to tune.

use std::collections::VecDeque;

use super::experience;
use super::figure::FigureKind;
use super::skills::more;
use super::squad::{Cell, Line};

/// Which side of the battle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Player,
    Enemy,
}

/// Whom a fighter's attack reaches (see the module's notes).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reach {
    // The rules below that no kind uses yet wait for the new units (the tests cover them).
    #[allow(dead_code)]
    Melee,
    #[allow(dead_code)]
    Ranged,
    Magic,
}

/// What a blow does besides its damage, to a fighter it does not fell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Affliction {
    /// The fighter loses `damage` health as each of its next `turns` turns begins (a
    /// new poison takes the old one's place).
    // Waits for the new units, like [`Reach::Melee`].
    #[allow(dead_code)]
    Poison { damage: u32, turns: u32 },
    /// The fighter loses its next turn, `chance` times in 100.
    Paralysis { chance: u32 },
}

/// What a fighter may do for its own side instead of striking.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Aid {
    /// One wounded fighter of its side gets this much health back (never above whole).
    Heal(u32),
    /// Everyone standing on its side, itself too, strikes `percent` harder for their
    /// next `turns` turns.
    // Waits for the new units, like [`Reach::Melee`].
    #[allow(dead_code)]
    WarCry { percent: u32, turns: u32 },
}

/// What a supply does as its user uses it up (instead of acting otherwise on its turn):
/// a potion's on a fighter of its side, a scroll's on the enemy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Effect {
    /// One wounded fighter gets this much health back (never above whole).
    Heal(u32),
    /// One fighter is rid of poison and paralysis.
    Cleanse,
    /// One fighter strikes `amount` percent harder for its next `turns` turns (in a war
    /// cry's place).
    Might(Lasting),
    /// One fighter takes `amount` percent less damage from blows for its next `turns`
    /// turns, on top of its armor.
    Ward(Lasting),
    /// This much damage to one enemy (halved while it defends, lessened by its armor,
    /// as a blow's).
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
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Lasting {
    pub amount: u32,
    pub turns: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fighter {
    pub side: Side,
    /// Its place in its squad; a large one's is the front one of its lane.
    pub cell: Cell,
    pub large: bool,
    pub health: u32,
    pub max_health: u32,
    /// Smallest and largest damage of a blow.
    pub damage: [u32; 2],
    pub initiative: u32,
    pub reach: Reach,
    /// Defending: blows are halved until its next turn starts.
    pub defending: bool,
    /// Experience its foes share if it falls, and the gold it brings the player.
    pub worth: u32,
    pub gold: u32,
    /// What its blows do besides damage, and what it may do for its side.
    pub affliction: Option<Affliction>,
    pub aid: Option<Aid>,
    /// Poison in it: the health it loses as each of its next turns begins.
    pub poisoned: Option<Lasting>,
    /// It loses its next turn.
    pub paralyzed: bool,
    /// A war cry: its blows are this many percent stronger for its next turns.
    pub rallied: Option<Lasting>,
    /// It takes this many percent less damage from blows (a hero's shield wall).
    pub armor: u32,
    /// A potion's ward: this many percent less damage for its next turns.
    pub warded: Option<Lasting>,
    /// What it carries to use up (a hero's potions and scrolls), by what each does.
    pub supplies: Vec<Effect>,
}

impl Fighter {
    /// A fighter of `kind` at `level` on `side`, standing at `cell` of its squad with
    /// `health`; each level above the first adds to its health, damage, worth, poison
    /// and healing.
    pub fn of(kind: &FigureKind, level: u32, side: Side, cell: Cell, health: u32) -> Self {
        let grown = |value| experience::at_level(value, level);
        let [low, high] = kind.damage.map(grown);
        let max_health = grown(kind.health);
        Self {
            side,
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
            initiative: kind.initiative,
            reach: kind.reach,
            defending: false,
            worth: grown(kind.worth),
            gold: kind.gold,
            affliction: kind.affliction.map(|affliction| match affliction {
                Affliction::Poison { damage, turns } => Affliction::Poison {
                    damage: grown(damage),
                    turns,
                },
                paralysis @ Affliction::Paralysis { .. } => paralysis,
            }),
            aid: kind.aid.map(|aid| match aid {
                Aid::Heal(amount) => Aid::Heal(grown(amount)),
                cry @ Aid::WarCry { .. } => cry,
            }),
            poisoned: None,
            paralyzed: false,
            rallied: None,
            armor: 0,
            warded: None,
            supplies: Vec::new(),
        }
    }

    pub fn is_standing(&self) -> bool {
        self.health > 0
    }

    /// The share of a blow's damage it is spared, percent: its armor and a ward.
    fn guard(&self) -> u32 {
        (self.armor + self.warded.map_or(0, |ward| ward.amount)).min(100)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// The enemy's squad fell.
    Victory,
    /// The player's squad fell.
    Defeat,
    /// The player left the battle.
    Retreat,
}

/// What a blow did to one fighter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hit {
    pub target: usize,
    pub damage: u32,
    /// The target was defending: the damage is already halved (and lessened by its
    /// armor, as always).
    pub defended: bool,
    /// The target fell.
    pub fatal: bool,
    /// What took hold of it besides the damage (a paralysis only when it did).
    pub affliction: Option<Affliction>,
}

/// What an attack did: one hit, or one per enemy for magic.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Strike {
    pub attacker: usize,
    pub hits: Vec<Hit>,
}

/// What an aid did: the fighters it reached, each with the health it gave back (none
/// for a war cry).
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
    /// Poison took `damage` health (`fatal`: it fell, and lost the turn).
    Poison {
        fighter: usize,
        damage: u32,
        fatal: bool,
    },
    /// It lost the turn to paralysis.
    Paralyzed(usize),
}

/// What a battle gave once it is over.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Spoils {
    /// The experience each fighter left standing takes: the player's side's, the
    /// enemy's.
    pub experience: [u32; 2],
    /// The gold the player takes (from a victory only).
    pub gold: u32,
}

impl Spoils {
    /// The experience each of `side`'s fighters left standing takes.
    pub fn experience_for(&self, side: Side) -> u32 {
        match side {
            Side::Player => self.experience[0],
            Side::Enemy => self.experience[1],
        }
    }
}

/// What a fighter does on its turn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Order {
    /// Strike this fighter (magic strikes its whole squad).
    Attack(usize),
    /// Help this fighter of its own side (a war cry reaches them all).
    Aid(usize),
    /// Use up the supply at this index of its supplies on `target` (a storm reaches
    /// the target's whole squad).
    Use {
        supply: usize,
        target: usize,
    },
    Defend,
    Wait,
}

/// What a side takes from a battle beyond the usual, percent more (a hero's skills).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Boons {
    /// Experience for each of its fighters left standing.
    pub experience: u32,
    /// Gold from a victory (the player's side only takes gold).
    pub gold: u32,
}

#[derive(Debug, Clone)]
pub struct Battle {
    fighters: Vec<Fighter>,
    /// What each side takes beyond the usual: the player's side's, the enemy's.
    boons: [Boons; 2],
    /// The fighter whose turn it is.
    current: usize,
    /// Those still to act this round, the next first.
    queue: VecDeque<usize>,
    /// Who has waited this round (a fighter waits once a round).
    waited: Vec<bool>,
    round: u32,
    rng: u64,
    outcome: Option<Outcome>,
    /// What befell fighters as their turns came, since [`Self::take_ticks`].
    ticks: Vec<Tick>,
}

impl Battle {
    /// A battle of `fighters` (both sides); `seed` draws the order and the damage (the
    /// same seed, the same fight).
    pub fn new(fighters: Vec<Fighter>, seed: u64) -> Self {
        let mut battle = Self {
            waited: vec![false; fighters.len()],
            fighters,
            boons: [Boons::default(); 2],
            current: 0,
            queue: VecDeque::new(),
            round: 0,
            rng: scramble(seed),
            outcome: None,
            ticks: Vec::new(),
        };
        battle.outcome = battle.decided();
        if battle.outcome.is_none() {
            battle.advance();
        }
        battle
    }

    pub fn fighters(&self) -> &[Fighter] {
        &self.fighters
    }

    /// The fighter whose turn it is.
    pub fn current(&self) -> usize {
        self.current
    }

    /// The side whose turn it is.
    pub fn turn(&self) -> Side {
        self.fighters
            .get(self.current)
            .map_or(Side::Player, |fighter| fighter.side)
    }

    /// From 1.
    pub fn round(&self) -> u32 {
        self.round
    }

    pub fn outcome(&self) -> Option<Outcome> {
        self.outcome
    }

    /// Gives `side` what its hero's skills bring from the battle beyond the usual.
    pub fn set_boons(&mut self, side: Side, boons: Boons) {
        self.boons[side_slot(side)] = boons;
    }

    /// What each side takes, as things stand: the fighters left standing share the worth
    /// of the foes that fell, rounded up (the fallen take nothing, and a side with no one
    /// standing, nothing); the player takes the enemies' gold from a victory. A side's
    /// [`Boons`] add to its share and its gold (rounded down).
    pub fn spoils(&self) -> Spoils {
        let share = |side: Side| {
            let worth: u32 = self
                .fighters
                .iter()
                .filter(|fighter| fighter.side == other(side) && !fighter.is_standing())
                .map(|fighter| fighter.worth)
                .sum();
            let standing = self
                .fighters
                .iter()
                .filter(|fighter| fighter.side == side && fighter.is_standing())
                .count() as u32;
            if standing == 0 {
                0
            } else {
                more(
                    worth.div_ceil(standing),
                    self.boons[side_slot(side)].experience,
                )
            }
        };
        let gold = if self.outcome == Some(Outcome::Victory) {
            let taken = self
                .fighters
                .iter()
                .filter(|fighter| fighter.side == Side::Enemy)
                .map(|fighter| fighter.gold)
                .sum();
            more(taken, self.boons[side_slot(Side::Player)].gold)
        } else {
            0
        };
        Spoils {
            experience: [share(Side::Player), share(Side::Enemy)],
            gold,
        }
    }

    /// The experience fighter `index` takes from [`Self::spoils`]: its side's share if it
    /// stands, else none.
    pub fn experience_of(&self, spoils: &Spoils, index: usize) -> u32 {
        self.fighters
            .get(index)
            .filter(|fighter| fighter.is_standing())
            .map_or(0, |fighter| spoils.experience_for(fighter.side))
    }

    /// Whom `attacker` can strike now (all of them at once for magic).
    pub fn targets(&self, attacker: usize) -> Vec<usize> {
        let Some(me) = self.fighters.get(attacker).filter(|me| me.is_standing()) else {
            return Vec::new();
        };
        let standing = |side: Side, line: Option<Line>| {
            self.fighters
                .iter()
                .enumerate()
                .filter(move |(_, fighter)| {
                    fighter.is_standing()
                        && fighter.side == side
                        && line.is_none_or(|line| fighter.cell.line == line)
                })
                .map(|(index, _)| index)
        };
        let foe = other(me.side);
        match me.reach {
            Reach::Ranged | Reach::Magic => standing(foe, None).collect(),
            Reach::Melee => {
                let shielded = me.cell.line == Line::Back
                    && standing(me.side, Some(Line::Front)).next().is_some();
                if shielded {
                    return Vec::new();
                }
                let front: Vec<usize> = standing(foe, Some(Line::Front)).collect();
                if front.is_empty() {
                    standing(foe, None).collect()
                } else {
                    front
                }
            }
        }
    }

    /// The fighter whose turn it is strikes `target` (magic: `target`'s whole squad);
    /// `None` once the battle is over or if it cannot reach `target`.
    pub fn attack(&mut self, target: usize) -> Option<Strike> {
        if self.outcome.is_some() {
            return None;
        }
        let attacker = self.current;
        let targets = self.targets(attacker);
        if !targets.contains(&target) {
            return None;
        }
        let struck = match self.fighters[attacker].reach {
            Reach::Magic => targets,
            Reach::Melee | Reach::Ranged => vec![target],
        };
        let [low, high] = self.fighters[attacker].damage;
        let rally = self.fighters[attacker]
            .rallied
            .map_or(0, |rally| rally.amount);
        let affliction = self.fighters[attacker].affliction;
        let mut hits = Vec::with_capacity(struck.len());
        for target in struck {
            let drawn = low + (self.next_random() % u64::from(high - low + 1)) as u32;
            let mut damage = (u64::from(drawn) * u64::from(100 + rally) / 100) as u32;
            // Drawn only for a paralysing blow, so that other fights draw as before.
            let paralyses = match affliction {
                Some(Affliction::Paralysis { chance }) => {
                    self.next_random() % 100 < u64::from(chance)
                }
                _ => false,
            };
            let fighter = &mut self.fighters[target];
            let defended = fighter.defending;
            if defended {
                damage = damage.div_ceil(2);
            }
            damage -= damage * fighter.guard() / 100;
            fighter.health = fighter.health.saturating_sub(damage);
            let fatal = fighter.health == 0;
            let took = match affliction {
                _ if fatal => None,
                Some(Affliction::Poison { damage, turns }) => {
                    fighter.poisoned = Some(Lasting {
                        amount: damage,
                        turns,
                    });
                    affliction
                }
                Some(Affliction::Paralysis { .. }) if paralyses => {
                    fighter.paralyzed = true;
                    affliction
                }
                Some(Affliction::Paralysis { .. }) | None => None,
            };
            hits.push(Hit {
                target,
                damage,
                defended,
                fatal,
                affliction: took,
            });
        }
        self.outcome = self.decided();
        if self.outcome.is_none() {
            self.wear_off(attacker);
            self.advance();
        }
        Some(Strike { attacker, hits })
    }

    /// Whom `helper` can help now: the wounded of its side for a healer, everyone
    /// standing on its side (itself too) for a war cry; no one without an aid.
    pub fn aided(&self, helper: usize) -> Vec<usize> {
        let Some(me) = self.fighters.get(helper).filter(|me| me.is_standing()) else {
            return Vec::new();
        };
        let Some(aid) = me.aid else {
            return Vec::new();
        };
        self.fighters
            .iter()
            .enumerate()
            .filter(|(_, fighter)| fighter.side == me.side && fighter.is_standing())
            .filter(|(_, fighter)| match aid {
                Aid::Heal(_) => fighter.health < fighter.max_health,
                Aid::WarCry { .. } => true,
            })
            .map(|(index, _)| index)
            .collect()
    }

    /// The fighter whose turn it is helps `target` (a war cry: its whole side); `None`
    /// once the battle is over or if it cannot help `target`.
    pub fn aid(&mut self, target: usize) -> Option<Help> {
        if self.outcome.is_some() {
            return None;
        }
        let helper = self.current;
        let aided = self.aided(helper);
        if !aided.contains(&target) {
            return None;
        }
        let aid = self.fighters[helper].aid?;
        // The helper's own turn counts first: its war cry lasts its next turns.
        self.wear_off(helper);
        let helped = match aid {
            Aid::Heal(amount) => {
                let fighter = &mut self.fighters[target];
                let before = fighter.health;
                fighter.health = fighter
                    .health
                    .saturating_add(amount)
                    .min(fighter.max_health);
                vec![(target, fighter.health - before)]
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
        };
        self.advance();
        Some(Help {
            helper,
            aid,
            helped,
        })
    }

    /// Whom `user` can use its supply at `supply` on now: a potion, those of its side
    /// standing (for healing the wounded ones, for cleansing the poisoned or paralysed
    /// ones); a scroll, every enemy standing; no one without such a supply.
    pub fn supplied(&self, user: usize, supply: usize) -> Vec<usize> {
        let Some(me) = self.fighters.get(user).filter(|me| me.is_standing()) else {
            return Vec::new();
        };
        let Some(&effect) = me.supplies.get(supply) else {
            return Vec::new();
        };
        let side = if effect.on_foes() {
            other(me.side)
        } else {
            me.side
        };
        self.fighters
            .iter()
            .enumerate()
            .filter(|(_, fighter)| fighter.side == side && fighter.is_standing())
            .filter(|(_, fighter)| match effect {
                Effect::Heal(_) => fighter.health < fighter.max_health,
                Effect::Cleanse => fighter.poisoned.is_some() || fighter.paralyzed,
                _ => true,
            })
            .map(|(index, _)| index)
            .collect()
    }

    /// The fighter whose turn it is uses up its supply at `supply` on `target` (a storm:
    /// on `target`'s whole squad); `None` once the battle is over or if it cannot.
    pub fn use_supply(&mut self, supply: usize, target: usize) -> Option<Usage> {
        if self.outcome.is_some() {
            return None;
        }
        let user = self.current;
        let reached = self.supplied(user, supply);
        if !reached.contains(&target) {
            return None;
        }
        let effect = self.fighters[user].supplies.remove(supply);
        // The user's own turn counts first: what it gives itself lasts its next turns.
        self.wear_off(user);
        let mut usage = Usage {
            user,
            effect,
            hits: Vec::new(),
            helped: None,
        };
        match effect {
            Effect::Fire(damage) => usage.hits.push(self.harm(target, damage)),
            Effect::Storm(damage) => {
                usage.hits = reached
                    .into_iter()
                    .map(|index| self.harm(index, damage))
                    .collect();
            }
            Effect::Bind => {
                self.fighters[target].paralyzed = true;
                usage.hits.push(Hit {
                    target,
                    damage: 0,
                    defended: false,
                    fatal: false,
                    affliction: Some(Affliction::Paralysis { chance: 100 }),
                });
            }
            potion => {
                let fighter = &mut self.fighters[target];
                let before = fighter.health;
                match potion {
                    Effect::Heal(amount) => {
                        fighter.health = fighter
                            .health
                            .saturating_add(amount)
                            .min(fighter.max_health);
                    }
                    Effect::Cleanse => {
                        fighter.poisoned = None;
                        fighter.paralyzed = false;
                    }
                    Effect::Might(lasting) => fighter.rallied = Some(lasting),
                    Effect::Ward(lasting) => fighter.warded = Some(lasting),
                    Effect::Fire(_) | Effect::Storm(_) | Effect::Bind => {}
                }
                usage.helped = Some((target, fighter.health - before));
            }
        }
        self.outcome = self.decided();
        if self.outcome.is_none() {
            self.advance();
        }
        Some(usage)
    }

    /// A scroll's `damage` on `target`: halved while it defends, lessened by its armor.
    fn harm(&mut self, target: usize, damage: u32) -> Hit {
        let fighter = &mut self.fighters[target];
        let defended = fighter.defending;
        let mut damage = if defended { damage.div_ceil(2) } else { damage };
        damage -= damage * fighter.guard() / 100;
        fighter.health = fighter.health.saturating_sub(damage);
        Hit {
            target,
            damage,
            defended,
            fatal: fighter.health == 0,
            affliction: None,
        }
    }

    /// What befell fighters as their turns came since the last call (poison, lost
    /// turns), oldest first.
    pub fn take_ticks(&mut self) -> Vec<Tick> {
        std::mem::take(&mut self.ticks)
    }

    /// The fighter whose turn it is defends; false once the battle is over.
    pub fn defend(&mut self) -> bool {
        if self.outcome.is_some() {
            return false;
        }
        self.fighters[self.current].defending = true;
        self.wear_off(self.current);
        self.advance();
        true
    }

    /// Whether the fighter whose turn it is may wait: once a round, while someone else
    /// is still to act in it.
    pub fn can_wait(&self) -> bool {
        self.outcome.is_none()
            && !self.waited[self.current]
            && self
                .queue
                .iter()
                .any(|&index| self.fighters[index].is_standing())
    }

    /// The fighter whose turn it is waits: it acts again at the round's end.
    pub fn wait(&mut self) -> bool {
        if !self.can_wait() {
            return false;
        }
        self.waited[self.current] = true;
        self.queue.push_back(self.current);
        self.advance();
        true
    }

    /// Fights the battle out with every fighter doing what it would on its own (see
    /// [`Self::choose`]), for at most `turns` turns; an order the rules refuse is taken
    /// as defending, so each turn moves the battle on. Returns the supplies used up, by
    /// whom (their heroes' bags lose them), oldest first. Nothing waits to be shown:
    /// the ticks are dropped.
    pub fn play_out(&mut self, turns: usize) -> Vec<(usize, Effect)> {
        let mut used = Vec::new();
        for _ in 0..turns {
            if self.outcome.is_some() {
                break;
            }
            let done = match self.choose() {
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
            };
            if !done {
                self.defend();
            }
        }
        self.ticks.clear();
        used
    }

    /// The player's squad leaves the battle, on the player's turn only.
    pub fn retreat(&mut self) -> bool {
        if self.outcome.is_some() || self.turn() != Side::Player {
            return false;
        }
        self.outcome = Some(Outcome::Retreat);
        true
    }

    /// What the fighter whose turn it is would do on its own (the enemy's choice, and
    /// the player's in an auto-battle):
    /// - a healer heals the most wounded of its side once one is down to half health;
    /// - a war cry is raised when no one of its side is under one and at least two
    ///   stand to hear it;
    /// - otherwise it strikes [`Self::best_target`];
    /// - reaching no one, it helps whom it can (the most wounded), or defends.
    ///
    /// An enemy hero uses its supplies first (see [`Self::choose_supply`]); the
    /// player's are the player's to use, even in an auto-battle.
    pub fn choose(&self) -> Order {
        if let Some(order) = self.choose_supply() {
            return order;
        }
        let me = self.current;
        let aided = self.aided(me);
        let most_wounded = |only_badly: bool| {
            aided
                .iter()
                .copied()
                .filter(|&index| {
                    let fighter = &self.fighters[index];
                    !only_badly || 2 * fighter.health <= fighter.max_health
                })
                .max_by_key(|&index| {
                    let fighter = &self.fighters[index];
                    (
                        fighter.max_health - fighter.health,
                        std::cmp::Reverse(index),
                    )
                })
        };
        match self.fighters.get(me).and_then(|fighter| fighter.aid) {
            Some(Aid::Heal(_)) => {
                if let Some(target) = most_wounded(true) {
                    return Order::Aid(target);
                }
            }
            Some(Aid::WarCry { .. }) => {
                let unrallied = aided
                    .iter()
                    .all(|&index| self.fighters[index].rallied.is_none());
                if unrallied && aided.len() >= 2 {
                    return Order::Aid(me);
                }
            }
            None => {}
        }
        if let Some(target) = self.best_target() {
            return Order::Attack(target);
        }
        most_wounded(false).map_or(Order::Defend, Order::Aid)
    }

    /// What an enemy fighter whose turn it is would use up of its supplies, if anything,
    /// the first of these that applies:
    /// - a healing potion on the most wounded of its side, once one is down to half
    ///   health;
    /// - a cleansing one on a poisoned or paralysed fighter of its side;
    /// - a storm once two enemies stand; fire on whom it is likeliest to fell; a binding
    ///   on the enemy whose blows are hardest, unless already paralysed;
    /// - might or a ward on itself, unless already under one.
    fn choose_supply(&self) -> Option<Order> {
        let me = self.current;
        let fighter = self.fighters.get(me)?;
        if fighter.side != Side::Enemy {
            return None;
        }
        let pick = |wanted: fn(Effect) -> bool, target: &dyn Fn(&[usize]) -> Option<usize>| {
            fighter
                .supplies
                .iter()
                .enumerate()
                .filter(|&(_, &effect)| wanted(effect))
                .find_map(|(supply, _)| {
                    let target = target(&self.supplied(me, supply))?;
                    Some(Order::Use { supply, target })
                })
        };
        let health = |index: usize| {
            let fighter = &self.fighters[index];
            if fighter.defending {
                2 * fighter.health
            } else {
                fighter.health
            }
        };
        let heal = pick(|effect| matches!(effect, Effect::Heal(_)), &|reached| {
            reached
                .iter()
                .copied()
                .filter(|&index| {
                    let fighter = &self.fighters[index];
                    2 * fighter.health <= fighter.max_health
                })
                .max_by_key(|&index| {
                    let fighter = &self.fighters[index];
                    (
                        fighter.max_health - fighter.health,
                        std::cmp::Reverse(index),
                    )
                })
        });
        heal.or_else(|| {
            pick(|effect| effect == Effect::Cleanse, &|reached| {
                reached.first().copied()
            })
        })
        .or_else(|| {
            pick(|effect| matches!(effect, Effect::Storm(_)), &|reached| {
                (reached.len() >= 2).then(|| reached[0])
            })
        })
        .or_else(|| {
            pick(|effect| matches!(effect, Effect::Fire(_)), &|reached| {
                reached
                    .iter()
                    .copied()
                    .min_by_key(|&index| (health(index), index))
            })
        })
        .or_else(|| {
            pick(|effect| effect == Effect::Bind, &|reached| {
                reached
                    .iter()
                    .copied()
                    .filter(|&index| !self.fighters[index].paralyzed)
                    .max_by_key(|&index| (self.fighters[index].damage[1], std::cmp::Reverse(index)))
            })
        })
        .or_else(|| {
            pick(|effect| matches!(effect, Effect::Might(_)), &|_| {
                fighter.rallied.is_none().then_some(me)
            })
        })
        .or_else(|| {
            pick(|effect| matches!(effect, Effect::Ward(_)), &|_| {
                fighter.warded.is_none().then_some(me)
            })
        })
    }

    /// Whom the fighter whose turn it is would strike: whom it is likeliest to fell, the
    /// one with least health (counted double while defending); `None` if it reaches
    /// no one.
    pub fn best_target(&self) -> Option<usize> {
        self.targets(self.current).into_iter().min_by_key(|&index| {
            let fighter = &self.fighters[index];
            let health = if fighter.defending {
                2 * fighter.health
            } else {
                fighter.health
            };
            (health, index)
        })
    }

    /// Victory or defeat once a side has no one standing.
    fn decided(&self) -> Option<Outcome> {
        let standing = |side: Side| {
            self.fighters
                .iter()
                .any(|fighter| fighter.side == side && fighter.is_standing())
        };
        if !standing(Side::Player) {
            Some(Outcome::Defeat)
        } else if !standing(Side::Enemy) {
            Some(Outcome::Victory)
        } else {
            None
        }
    }

    /// The turn passes to the next fighter standing, starting a new round when everyone
    /// has acted. As a fighter's turn comes its defence ends, poison takes its health
    /// (not again on its turn back from a wait; a fighter that falls to it loses the
    /// turn, and may end the battle) and a paralysis costs it the turn; each is kept
    /// for [`Self::take_ticks`].
    fn advance(&mut self) {
        loop {
            if self.queue.is_empty() {
                self.start_round();
            }
            let Some(next) = self.queue.pop_front() else {
                return;
            };
            if !self.fighters[next].is_standing() {
                continue;
            }
            let back_from_waiting = self.waited[next];
            let fighter = &mut self.fighters[next];
            fighter.defending = false;
            if let Some(poison) = fighter.poisoned.filter(|_| !back_from_waiting) {
                fighter.health = fighter.health.saturating_sub(poison.amount);
                fighter.poisoned = (poison.turns > 1).then_some(Lasting {
                    turns: poison.turns - 1,
                    ..poison
                });
                let fatal = fighter.health == 0;
                self.ticks.push(Tick::Poison {
                    fighter: next,
                    damage: poison.amount,
                    fatal,
                });
                if fatal {
                    self.outcome = self.decided();
                    if self.outcome.is_some() {
                        return;
                    }
                    continue;
                }
            }
            if self.fighters[next].paralyzed {
                self.fighters[next].paralyzed = false;
                self.wear_off(next);
                self.ticks.push(Tick::Paralyzed(next));
                continue;
            }
            self.current = next;
            return;
        }
    }

    /// `fighter`'s turn is over: a war cry (or might) and a ward on it have one turn
    /// less to last.
    fn wear_off(&mut self, fighter: usize) {
        let less = |lasting: Option<Lasting>| {
            lasting
                .filter(|lasting| lasting.turns > 1)
                .map(|lasting| Lasting {
                    turns: lasting.turns - 1,
                    ..lasting
                })
        };
        if let Some(fighter) = self.fighters.get_mut(fighter) {
            fighter.rallied = less(fighter.rallied);
            fighter.warded = less(fighter.warded);
        }
    }

    /// Everyone standing acts once more, the quickest first.
    fn start_round(&mut self) {
        self.round += 1;
        self.waited.fill(false);
        let mut order: Vec<(u64, usize)> = Vec::new();
        for index in 0..self.fighters.len() {
            if !self.fighters[index].is_standing() {
                continue;
            }
            // Initiative times 0.9 to 1.1, in thousandths.
            let spread = 900 + self.next_random() % 201;
            order.push((u64::from(self.fighters[index].initiative) * spread, index));
        }
        order.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
        self.queue = order.into_iter().map(|(_, index)| index).collect();
    }

    /// xorshift64*: plenty for drawing damage.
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

#[cfg(test)]
mod tests {
    use super::*;

    fn fighter(side: Side, cell: &str, initiative: u32, reach: Reach) -> Fighter {
        Fighter {
            side,
            cell: Cell::parse(cell).unwrap(),
            large: false,
            health: 100,
            max_health: 100,
            damage: [18, 28],
            initiative,
            reach,
            defending: false,
            worth: 40,
            gold: 30,
            affliction: None,
            aid: None,
            poisoned: None,
            paralyzed: false,
            rallied: None,
            armor: 0,
            warded: None,
            supplies: Vec::new(),
        }
    }

    fn duel() -> Battle {
        Battle::new(
            vec![
                fighter(Side::Player, "front middle", 60, Reach::Melee),
                fighter(Side::Enemy, "front middle", 30, Reach::Melee),
            ],
            7,
        )
    }

    #[test]
    fn the_quickest_acts_first_and_everyone_acts_once_a_round() {
        // Initiatives far enough apart that the ±10% never swaps them.
        let mut battle = Battle::new(
            vec![
                fighter(Side::Player, "front middle", 30, Reach::Melee),
                fighter(Side::Player, "front top", 70, Reach::Melee),
                fighter(Side::Enemy, "front middle", 50, Reach::Melee),
            ],
            3,
        );
        assert_eq!((battle.current(), battle.round()), (1, 1));
        assert!(battle.defend());
        assert_eq!(battle.current(), 2);
        assert!(battle.defend());
        assert_eq!((battle.current(), battle.round()), (0, 1));
        assert!(battle.defend());
        assert_eq!((battle.current(), battle.round()), (1, 2));
        // A defence lasts until the defender's next turn.
        assert!(!battle.fighters()[1].defending);
        assert!(battle.fighters()[0].defending);
    }

    #[test]
    fn the_spread_reorders_close_initiatives_from_round_to_round() {
        let mut firsts = Vec::new();
        let mut battle = Battle::new(
            vec![
                fighter(Side::Player, "front middle", 50, Reach::Melee),
                fighter(Side::Enemy, "front middle", 51, Reach::Melee),
            ],
            11,
        );
        for _ in 0..40 {
            firsts.push(battle.current());
            battle.defend();
            battle.defend();
        }
        assert!(firsts.contains(&0) && firsts.contains(&1), "{firsts:?}");
    }

    #[test]
    fn melee_reaches_the_front_line_first_and_not_from_behind_its_own() {
        let battle = Battle::new(
            vec![
                fighter(Side::Player, "front middle", 90, Reach::Melee),
                fighter(Side::Player, "back top", 10, Reach::Melee),
                fighter(Side::Enemy, "front top", 20, Reach::Melee),
                fighter(Side::Enemy, "back middle", 20, Reach::Melee),
            ],
            5,
        );
        assert_eq!(battle.targets(0), [2]);
        assert!(battle.targets(1).is_empty(), "its own front line stands");
        let mut battle = battle;
        // Fell the enemy's front: its back line is in reach.
        battle.fighters[2].health = 0;
        assert_eq!(battle.targets(0), [3]);
        // Fell the player's front: the back-line fighter steps up.
        battle.fighters[0].health = 0;
        assert_eq!(battle.targets(1), [3]);
    }

    #[test]
    fn ranged_reaches_anyone_and_magic_strikes_the_whole_squad() {
        let mut battle = Battle::new(
            vec![
                fighter(Side::Player, "back middle", 90, Reach::Magic),
                fighter(Side::Player, "back top", 10, Reach::Ranged),
                fighter(Side::Enemy, "front top", 20, Reach::Melee),
                fighter(Side::Enemy, "back middle", 20, Reach::Melee),
            ],
            5,
        );
        assert_eq!(battle.targets(1), [2, 3]);
        assert_eq!(battle.targets(0), [2, 3]);
        let strike = battle.attack(3).unwrap();
        assert_eq!(strike.attacker, 0);
        let struck: Vec<usize> = strike.hits.iter().map(|hit| hit.target).collect();
        assert_eq!(struck, [2, 3]);
        for hit in &strike.hits {
            assert!((18..=28).contains(&hit.damage), "{hit:?}");
            assert_eq!(battle.fighters()[hit.target].health, 100 - hit.damage);
        }
    }

    #[test]
    fn an_attack_out_of_reach_or_on_a_friend_is_refused() {
        let mut battle = duel();
        assert_eq!(battle.attack(0), None);
        assert_eq!(battle.attack(5), None);
        assert_eq!(battle.current(), 0, "the turn has not passed");
        assert!(battle.attack(1).is_some());
        assert_eq!(battle.current(), 1);
    }

    #[test]
    fn defending_halves_blows_until_the_defenders_next_turn() {
        let mut battle = duel();
        assert!(battle.defend());
        let strike = battle.attack(0).unwrap();
        assert!(strike.hits[0].defended);
        assert!((9..=14).contains(&strike.hits[0].damage), "{strike:?}");
        assert_eq!(battle.current(), 0);
        assert!(!battle.fighters()[0].defending);
    }

    #[test]
    fn a_fighter_waits_once_a_round_while_others_are_to_act() {
        let mut battle = Battle::new(
            vec![
                fighter(Side::Player, "front middle", 90, Reach::Melee),
                fighter(Side::Player, "front top", 60, Reach::Melee),
                fighter(Side::Enemy, "front middle", 30, Reach::Melee),
            ],
            9,
        );
        assert!(battle.wait());
        assert_eq!(battle.current(), 1);
        assert!(battle.defend());
        assert_eq!(battle.current(), 2);
        assert!(battle.defend());
        // The one that waited acts last, and may not wait again this round.
        assert_eq!((battle.current(), battle.round()), (0, 1));
        assert!(!battle.can_wait() && !battle.wait());
        assert!(battle.defend());
        assert_eq!(battle.round(), 2);
        assert!(battle.can_wait());
    }

    #[test]
    fn the_battle_ends_when_a_squad_falls_or_the_player_retreats() {
        let mut battle = duel();
        battle.fighters[1].health = 5;
        let strike = battle.attack(1).unwrap();
        assert!(strike.hits[0].fatal);
        assert_eq!(battle.outcome(), Some(Outcome::Victory));
        assert_eq!(battle.attack(1), None);
        assert!(!battle.defend() && !battle.wait() && !battle.retreat());

        let mut battle = duel();
        battle.defend();
        assert!(!battle.retreat(), "only on the player's turn");
        battle.fighters[0].health = 3;
        battle.attack(0);
        assert_eq!(battle.outcome(), Some(Outcome::Defeat));

        let mut battle = duel();
        assert!(battle.retreat());
        assert_eq!(battle.outcome(), Some(Outcome::Retreat));
        // Fallen fighters lose their turns; a squad already down loses at once.
        let mut fallen = fighter(Side::Enemy, "front top", 99, Reach::Melee);
        fallen.health = 0;
        let battle = Battle::new(
            vec![fighter(Side::Player, "front top", 10, Reach::Melee), fallen],
            1,
        );
        assert_eq!(battle.outcome(), Some(Outcome::Victory));
    }

    #[test]
    fn the_enemy_strikes_the_weakest_it_reaches_or_defends() {
        let mut battle = Battle::new(
            vec![
                fighter(Side::Enemy, "front middle", 90, Reach::Ranged),
                fighter(Side::Player, "front top", 10, Reach::Melee),
                fighter(Side::Player, "back top", 10, Reach::Melee),
            ],
            2,
        );
        battle.fighters[1].health = 60;
        battle.fighters[2].health = 40;
        assert_eq!(battle.choose(), Order::Attack(2));
        battle.fighters[2].defending = true;
        assert_eq!(battle.choose(), Order::Attack(1));
        let shielded = Battle::new(
            vec![
                fighter(Side::Enemy, "back middle", 90, Reach::Melee),
                fighter(Side::Enemy, "front middle", 10, Reach::Melee),
                fighter(Side::Player, "front top", 10, Reach::Melee),
            ],
            2,
        );
        assert_eq!(shielded.choose(), Order::Defend);
    }

    #[test]
    fn damage_covers_its_range_and_repeats_with_the_seed() {
        let draw = |seed| {
            let mut tough = [
                fighter(Side::Player, "front middle", 90, Reach::Melee),
                fighter(Side::Enemy, "front middle", 10, Reach::Melee),
            ];
            for fighter in &mut tough {
                fighter.health = 100_000;
                fighter.max_health = 100_000;
            }
            let mut battle = Battle::new(tough.to_vec(), seed);
            (0..200)
                .map(|_| {
                    let strike = battle.attack(1 - battle.current()).unwrap();
                    strike.hits[0].damage
                })
                .collect::<Vec<_>>()
        };
        let blows = draw(42);
        assert_eq!(blows, draw(42));
        assert_ne!(blows, draw(43));
        assert_eq!(blows.iter().min(), Some(&18));
        assert_eq!(blows.iter().max(), Some(&28));
    }

    #[test]
    fn a_fighter_comes_from_its_kind() {
        use crate::game::world::figure::{AEGIS_KNIGHT, DRAGON};
        let knight = Fighter::of(&AEGIS_KNIGHT, 1, Side::Player, Cell::FRONT_MIDDLE, 500);
        assert_eq!(knight.health, AEGIS_KNIGHT.health, "never above whole");
        assert_eq!(knight.initiative, AEGIS_KNIGHT.initiative);
        assert_eq!(
            (knight.damage, knight.worth, knight.gold),
            (AEGIS_KNIGHT.damage, AEGIS_KNIGHT.worth, AEGIS_KNIGHT.gold)
        );
        // A large one stands in the front of its lane.
        let back = Cell::parse("back top").unwrap();
        let dragon = Fighter::of(&DRAGON, 1, Side::Enemy, back, 10);
        assert!(dragon.large);
        assert_eq!(dragon.cell, Cell::parse("front top").unwrap());
        // Levels make it stronger.
        let veteran = Fighter::of(&AEGIS_KNIGHT, 3, Side::Player, Cell::FRONT_MIDDLE, 500);
        let grown = |value| experience::at_level(value, 3);
        assert_eq!(veteran.max_health, grown(AEGIS_KNIGHT.health));
        assert_eq!(veteran.health, veteran.max_health);
        assert_eq!(veteran.damage, AEGIS_KNIGHT.damage.map(grown));
        assert_eq!(veteran.worth, grown(AEGIS_KNIGHT.worth));
    }

    #[test]
    fn the_standing_share_the_worth_of_the_fallen_and_the_victor_takes_gold() {
        let mut fighters = vec![
            fighter(Side::Player, "front top", 50, Reach::Melee),
            fighter(Side::Player, "front middle", 50, Reach::Melee),
            fighter(Side::Player, "front bottom", 50, Reach::Melee),
            fighter(Side::Enemy, "front top", 50, Reach::Melee),
            fighter(Side::Enemy, "front middle", 50, Reach::Melee),
        ];
        fighters[3].worth = 70;
        fighters[4].worth = 31;
        fighters[4].gold = 25;
        let mut battle = Battle::new(fighters, 1);
        assert_eq!(
            battle.spoils(),
            Spoils::default(),
            "nothing before anyone falls"
        );
        // One of ours fell and so did the enemies: 101 worth over the two standing.
        battle.fighters[0].health = 0;
        battle.fighters[3].health = 0;
        battle.fighters[4].health = 0;
        battle.outcome = Some(Outcome::Victory);
        let spoils = battle.spoils();
        assert_eq!(spoils.experience, [51, 0]);
        assert_eq!(spoils.gold, 30 + 25);
        assert_eq!(
            battle.experience_of(&spoils, 0),
            0,
            "the fallen take nothing"
        );
        assert_eq!(battle.experience_of(&spoils, 1), 51);
        assert_eq!(battle.experience_of(&spoils, 4), 0);
        // A retreat brings experience for the fallen foes, but no gold.
        battle.outcome = Some(Outcome::Retreat);
        battle.fighters[4].health = 5;
        let spoils = battle.spoils();
        assert_eq!(spoils.experience, [35, 40]);
        assert_eq!(spoils.gold, 0);
    }

    /// A fight with fixed blows (20 each) between `fighters`, in the order given:
    /// initiatives far apart, so the ±10% never reorders them.
    fn fixed(mut fighters: Vec<Fighter>) -> Battle {
        let count = fighters.len() as u32;
        for (at, fighter) in fighters.iter_mut().enumerate() {
            fighter.damage = [20, 20];
            fighter.initiative = 10 + 30 * (count - at as u32);
        }
        Battle::new(fighters, 4)
    }

    #[test]
    fn a_battle_out_of_sight_is_fought_to_its_end() {
        // Three against one: the three win, and the same seed fights the same way.
        let squads = || {
            vec![
                fighter(Side::Player, "front middle", 50, Reach::Melee),
                fighter(Side::Enemy, "front top", 40, Reach::Melee),
                fighter(Side::Enemy, "front middle", 30, Reach::Melee),
                fighter(Side::Enemy, "front bottom", 20, Reach::Melee),
            ]
        };
        let mut battle = Battle::new(squads(), 11);
        assert!(battle.play_out(1000).is_empty(), "nobody has supplies");
        assert_eq!(battle.outcome(), Some(Outcome::Defeat));
        assert!(battle.take_ticks().is_empty());
        let mut again = Battle::new(squads(), 11);
        again.play_out(1000);
        let health = |battle: &Battle| -> Vec<u32> {
            battle
                .fighters()
                .iter()
                .map(|fighter| fighter.health)
                .collect()
        };
        assert_eq!(health(&battle), health(&again));

        // An enemy hero uses up its supplies as it would in a shown battle.
        let mut fighters = squads();
        fighters[1].supplies = vec![Effect::Fire(30)];
        let mut battle = Battle::new(fighters, 11);
        assert_eq!(battle.play_out(1000), [(1, Effect::Fire(30))]);

        // Too few turns: the battle is left undecided.
        let mut battle = Battle::new(squads(), 11);
        battle.play_out(2);
        assert_eq!(battle.outcome(), None);
    }

    #[test]
    fn poison_takes_health_as_each_of_the_next_turns_begins() {
        let mut dancer = fighter(Side::Player, "front middle", 0, Reach::Melee);
        dancer.affliction = Some(Affliction::Poison {
            damage: 6,
            turns: 3,
        });
        let mut battle = fixed(vec![
            dancer,
            fighter(Side::Enemy, "front middle", 0, Reach::Melee),
            fighter(Side::Enemy, "front top", 0, Reach::Melee),
        ]);
        let strike = battle.attack(1).unwrap();
        assert_eq!(
            strike.hits[0].affliction,
            Some(Affliction::Poison {
                damage: 6,
                turns: 3
            })
        );
        // The poisoned one's turn comes: 6 more health gone.
        assert_eq!(battle.current(), 1);
        assert_eq!(battle.fighters()[1].health, 100 - 20 - 6);
        assert_eq!(
            battle.take_ticks(),
            [Tick::Poison {
                fighter: 1,
                damage: 6,
                fatal: false
            }]
        );
        assert!(battle.take_ticks().is_empty());
        // Its turn back from a wait does not count.
        assert!(battle.wait());
        assert!(battle.defend());
        assert_eq!(battle.current(), 1);
        assert!(battle.take_ticks().is_empty());
        assert!(battle.defend());
        // Two more of its turns, then it is gone.
        for _ in 0..3 {
            assert!(battle.defend());
            assert!(battle.defend());
            assert!(battle.defend());
        }
        assert_eq!(battle.fighters()[1].health, 100 - 20 - 3 * 6);
        assert_eq!(battle.fighters()[1].poisoned, None);
    }

    #[test]
    fn poison_may_fell_the_last_foe_and_end_the_battle() {
        let mut dancer = fighter(Side::Player, "front middle", 0, Reach::Melee);
        dancer.affliction = Some(Affliction::Poison {
            damage: 6,
            turns: 3,
        });
        let mut foe = fighter(Side::Enemy, "front middle", 0, Reach::Melee);
        foe.health = 25;
        let mut battle = fixed(vec![dancer, foe]);
        let strike = battle.attack(1).unwrap();
        assert!(!strike.hits[0].fatal);
        assert_eq!(battle.outcome(), Some(Outcome::Victory));
        assert_eq!(
            battle.take_ticks(),
            [Tick::Poison {
                fighter: 1,
                damage: 6,
                fatal: true
            }]
        );
    }

    #[test]
    fn a_paralysed_fighter_loses_its_next_turn() {
        let mut sentinel = fighter(Side::Player, "front middle", 0, Reach::Melee);
        sentinel.affliction = Some(Affliction::Paralysis { chance: 100 });
        let mut battle = fixed(vec![
            sentinel.clone(),
            fighter(Side::Enemy, "front middle", 0, Reach::Melee),
            fighter(Side::Enemy, "front top", 0, Reach::Melee),
        ]);
        let strike = battle.attack(1).unwrap();
        assert_eq!(strike.hits[0].affliction, sentinel.affliction);
        assert_eq!(battle.current(), 2, "the paralysed one's turn is skipped");
        assert_eq!(battle.take_ticks(), [Tick::Paralyzed(1)]);
        assert!(!battle.fighters()[1].paralyzed);
        // Just the one turn.
        assert!(battle.defend());
        assert!(battle.defend());
        assert_eq!(battle.current(), 1);
        // Never with no chance, and nothing takes hold of the fallen.
        sentinel.affliction = Some(Affliction::Paralysis { chance: 0 });
        let mut battle = fixed(vec![
            sentinel,
            fighter(Side::Enemy, "front middle", 0, Reach::Melee),
        ]);
        assert_eq!(battle.attack(1).unwrap().hits[0].affliction, None);
        assert_eq!(battle.current(), 1);
        battle.fighters[0].affliction = Some(Affliction::Paralysis { chance: 100 });
        battle.defend();
        battle.fighters[1].health = 10;
        let strike = battle.attack(1).unwrap();
        assert!(strike.hits[0].fatal && strike.hits[0].affliction.is_none());
    }

    #[test]
    fn a_healer_heals_a_wounded_fighter_of_its_side() {
        let mut paladin = fighter(Side::Player, "front middle", 0, Reach::Melee);
        paladin.aid = Some(Aid::Heal(30));
        let mut battle = fixed(vec![
            paladin,
            fighter(Side::Player, "front top", 0, Reach::Melee),
            fighter(Side::Player, "front bottom", 0, Reach::Melee),
            fighter(Side::Enemy, "front middle", 0, Reach::Melee),
        ]);
        assert!(battle.aided(0).is_empty(), "no one is wounded");
        battle.fighters[1].health = 90;
        battle.fighters[2].health = 40;
        assert_eq!(battle.aided(0), [1, 2]);
        assert_eq!(battle.aid(3), None, "not a foe");
        assert_eq!(battle.choose(), Order::Aid(2), "down to half health");
        let help = battle.aid(1).unwrap();
        assert_eq!(help.helped, [(1, 10)], "never above whole");
        assert_eq!(battle.fighters()[1].health, 100);
        assert_eq!(battle.current(), 1, "the turn has passed");
        assert!(battle.aided(1).is_empty(), "only a healer heals");
    }

    #[test]
    fn a_war_cry_strengthens_the_whole_side_for_its_next_turns() {
        let mut warlord = fighter(Side::Enemy, "front middle", 0, Reach::Melee);
        warlord.aid = Some(Aid::WarCry {
            percent: 25,
            turns: 2,
        });
        let mut battle = fixed(vec![
            warlord,
            fighter(Side::Enemy, "front top", 0, Reach::Melee),
            fighter(Side::Player, "front middle", 0, Reach::Melee),
        ]);
        for fighter in &mut battle.fighters {
            fighter.health = 1000;
            fighter.max_health = 1000;
        }
        assert_eq!(battle.choose(), Order::Aid(0));
        let help = battle.aid(1).unwrap();
        assert_eq!(help.helped, [(0, 0), (1, 0)]);
        let rallied = Some(Lasting {
            amount: 25,
            turns: 2,
        });
        assert_eq!(battle.fighters()[0].rallied, rallied, "the crier's too");
        assert_eq!(battle.fighters()[2].rallied, None, "not the foe's");
        // Two turns of blows a quarter harder, a wait not counted, then plain ones.
        assert_eq!(battle.attack(2).unwrap().hits[0].damage, 25);
        assert_eq!(battle.attack(0).unwrap().hits[0].damage, 20);
        assert_eq!(battle.attack(2).unwrap().hits[0].damage, 25);
        assert!(battle.wait());
        assert_eq!(battle.attack(0).unwrap().hits[0].damage, 20);
        assert_eq!(battle.attack(2).unwrap().hits[0].damage, 25);
        assert_eq!(battle.fighters()[1].rallied, None);
        assert_eq!(battle.choose(), Order::Attack(2), "one is still rallied");
        assert_eq!(battle.attack(2).unwrap().hits[0].damage, 25);
        assert_eq!(battle.attack(2).unwrap().hits[0].damage, 20);
        assert_eq!(battle.attack(0).unwrap().hits[0].damage, 20);
        assert_eq!(battle.choose(), Order::Aid(0), "no one is: cry again");
    }

    #[test]
    fn a_kinds_aid_and_affliction_grow_with_its_level() {
        use crate::game::world::figure::{PALADIN, UNDERDARK_BLADE_DANCER};
        let dancer = Fighter::of(
            &UNDERDARK_BLADE_DANCER,
            3,
            Side::Enemy,
            Cell::FRONT_MIDDLE,
            100,
        );
        let Some(Affliction::Poison { damage, .. }) = UNDERDARK_BLADE_DANCER.affliction else {
            panic!("the dancer's blades poison");
        };
        let Some(Affliction::Poison { damage: grown, .. }) = dancer.affliction else {
            panic!("its fighter's too");
        };
        assert_eq!(grown, experience::at_level(damage, 3));
        let paladin = Fighter::of(&PALADIN, 2, Side::Player, Cell::FRONT_MIDDLE, 100);
        let Some(Aid::Heal(amount)) = PALADIN.aid else {
            panic!("the paladin heals");
        };
        assert_eq!(
            paladin.aid,
            Some(Aid::Heal(experience::at_level(amount, 2)))
        );
    }

    #[test]
    fn armor_lessens_blows_after_a_defence_halves_them() {
        let mut battle = fixed(vec![
            fighter(Side::Player, "front middle", 0, Reach::Melee),
            fighter(Side::Enemy, "front middle", 0, Reach::Melee),
        ]);
        battle.fighters[1].armor = 10;
        assert_eq!(battle.attack(1).unwrap().hits[0].damage, 18);
        // The armored one defends; 20 halved is 10, a tenth less is 9.
        assert!(battle.defend());
        assert_eq!(battle.attack(1).unwrap().hits[0].damage, 9);
        assert_eq!(battle.fighters()[1].health, 100 - 18 - 9);
    }

    #[test]
    fn boons_add_to_a_sides_experience_and_the_players_gold() {
        let mut battle = Battle::new(
            vec![
                fighter(Side::Player, "front middle", 50, Reach::Melee),
                fighter(Side::Enemy, "front middle", 50, Reach::Melee),
                fighter(Side::Enemy, "front top", 50, Reach::Melee),
            ],
            1,
        );
        battle.set_boons(
            Side::Player,
            Boons {
                experience: 20,
                gold: 25,
            },
        );
        battle.set_boons(
            Side::Enemy,
            Boons {
                experience: 50,
                gold: 50,
            },
        );
        battle.fighters[1].health = 0;
        battle.outcome = Some(Outcome::Victory);
        battle.fighters[2].health = 0;
        // 80 worth, a fifth more; 60 gold, a quarter more.
        let spoils = battle.spoils();
        assert_eq!((spoils.experience, spoils.gold), ([96, 0], 75));
        battle.fighters[2].health = 10;
        battle.fighters[0].health = 0;
        battle.outcome = Some(Outcome::Defeat);
        // The enemy's boons count for its experience; it takes no gold.
        let spoils = battle.spoils();
        assert_eq!((spoils.experience, spoils.gold), ([0, 60], 0));
    }
    #[test]
    fn a_hero_uses_up_potions_on_its_own_side() {
        let mut hero = fighter(Side::Player, "front middle", 0, Reach::Melee);
        hero.supplies = vec![
            Effect::Heal(50),
            Effect::Cleanse,
            Effect::Might(Lasting {
                amount: 25,
                turns: 2,
            }),
            Effect::Ward(Lasting {
                amount: 50,
                turns: 2,
            }),
        ];
        let mut battle = fixed(vec![
            hero,
            fighter(Side::Player, "front top", 0, Reach::Melee),
            fighter(Side::Enemy, "front middle", 0, Reach::Melee),
        ]);
        battle.fighters[1].health = 30;
        battle.fighters[1].poisoned = Some(Lasting {
            amount: 5,
            turns: 2,
        });
        // Healing reaches the wounded of its side, cleansing the poisoned, the rest all
        // of its side; no one is reached by what it does not carry.
        assert_eq!(battle.supplied(0, 0), [1]);
        assert_eq!(battle.supplied(0, 1), [1]);
        assert_eq!(battle.supplied(0, 2), [0, 1]);
        assert!(battle.supplied(0, 9).is_empty());
        assert!(battle.supplied(1, 0).is_empty());
        assert_eq!(battle.use_supply(0, 2), None, "not on a foe");
        let usage = battle.use_supply(0, 1).unwrap();
        assert_eq!(usage.helped, Some((1, 50)));
        assert!(usage.hits.is_empty());
        assert_eq!(battle.fighters()[0].supplies.len(), 3, "used up");
        assert_eq!(battle.current(), 1, "the turn has passed");
        assert_eq!(
            battle.fighters()[1].health,
            75,
            "poison still takes its due"
        );
        assert!(battle.defend());
        assert_eq!(battle.attack(0).unwrap().hits[0].damage, 20);
        // Cleansed, the poison takes no more.
        let usage = battle.use_supply(0, 1).unwrap();
        assert_eq!(
            (usage.effect, usage.helped),
            (Effect::Cleanse, Some((1, 0)))
        );
        assert_eq!(battle.fighters()[1].health, 75);
        assert!(battle.defend());
        assert_eq!(battle.attack(0).unwrap().hits[0].damage, 20);
        // A ward halves blows for its drinker's next two turns.
        assert!(battle.use_supply(1, 0).is_some());
        assert!(battle.defend());
        assert_eq!(battle.attack(0).unwrap().hits[0].damage, 10);
        assert!(battle.use_supply(0, 0).is_some());
        assert!(battle.fighters()[0].supplies.is_empty());
        assert!(battle.defend());
        assert_eq!(battle.attack(0).unwrap().hits[0].damage, 10);
        // Might makes its blows a quarter harder; the ward is over.
        assert_eq!(battle.attack(2).unwrap().hits[0].damage, 25);
        assert_eq!(battle.fighters()[0].warded, None);
        assert!(battle.defend());
        assert_eq!(battle.attack(0).unwrap().hits[0].damage, 20);
    }

    #[test]
    fn a_hero_reads_scrolls_on_enemies_out_of_its_reach() {
        let mut hero = fighter(Side::Player, "back middle", 0, Reach::Melee);
        hero.supplies = vec![Effect::Fire(45), Effect::Storm(25), Effect::Bind];
        let mut battle = fixed(vec![
            hero,
            fighter(Side::Player, "front middle", 0, Reach::Melee),
            fighter(Side::Enemy, "front middle", 0, Reach::Melee),
            fighter(Side::Enemy, "back top", 0, Reach::Melee),
        ]);
        battle.fighters[3].armor = 20;
        assert!(battle.targets(0).is_empty(), "its front line shields it");
        assert_eq!(battle.supplied(0, 0), [2, 3]);
        assert_eq!(battle.use_supply(0, 1), None, "not on its own side");
        // Fire on one, lessened by its armor.
        let usage = battle.use_supply(0, 3).unwrap();
        assert_eq!(
            usage.hits,
            [Hit {
                target: 3,
                damage: 36,
                defended: false,
                fatal: false,
                affliction: None,
            }]
        );
        for _ in 0..3 {
            assert!(battle.defend());
        }
        // A storm on every enemy, halved for those defending.
        let usage = battle.use_supply(0, 2).unwrap();
        let hits: Vec<(usize, u32, bool)> = usage
            .hits
            .iter()
            .map(|hit| (hit.target, hit.damage, hit.defended))
            .collect();
        assert_eq!(hits, [(2, 13, true), (3, 11, true)]);
        for _ in 0..3 {
            assert!(battle.defend());
        }
        // A binding does no damage, and its target loses its next turn.
        let usage = battle.use_supply(0, 2).unwrap();
        assert_eq!(usage.hits[0].damage, 0);
        assert_eq!(
            usage.hits[0].affliction,
            Some(Affliction::Paralysis { chance: 100 })
        );
        assert!(battle.fighters()[0].supplies.is_empty());
        battle.take_ticks();
        assert!(battle.defend());
        assert_eq!(battle.current(), 3);
        assert_eq!(battle.take_ticks(), [Tick::Paralyzed(2)]);
        // A scroll may end the battle.
        let mut hero = fighter(Side::Player, "front middle", 0, Reach::Melee);
        hero.supplies = vec![Effect::Fire(45)];
        let mut battle = fixed(vec![
            hero,
            fighter(Side::Enemy, "front middle", 0, Reach::Melee),
        ]);
        battle.fighters[1].health = 40;
        assert!(battle.use_supply(0, 1).unwrap().hits[0].fatal);
        assert_eq!(battle.outcome(), Some(Outcome::Victory));
    }

    #[test]
    fn an_enemy_hero_uses_its_supplies_and_the_players_auto_battle_does_not() {
        let lasting = Lasting {
            amount: 25,
            turns: 3,
        };
        let supplies = vec![
            Effect::Fire(45),
            Effect::Heal(50),
            Effect::Storm(25),
            Effect::Bind,
            Effect::Might(lasting),
            Effect::Ward(lasting),
            Effect::Cleanse,
        ];
        let mut enemy = fighter(Side::Enemy, "front middle", 0, Reach::Melee);
        enemy.supplies = supplies.clone();
        let mut battle = fixed(vec![
            enemy,
            fighter(Side::Player, "front middle", 0, Reach::Melee),
            fighter(Side::Player, "front top", 0, Reach::Melee),
        ]);
        let order = |battle: &Battle| battle.choose();
        // Two foes stand: a storm.
        assert_eq!(
            order(&battle),
            Order::Use {
                supply: 2,
                target: 1
            }
        );
        // Down to half health: heal first.
        battle.fighters[0].health = 50;
        assert_eq!(
            order(&battle),
            Order::Use {
                supply: 1,
                target: 0
            }
        );
        battle.fighters[0].health = 100;
        battle.fighters[0].poisoned = Some(lasting);
        assert_eq!(
            order(&battle),
            Order::Use {
                supply: 6,
                target: 0
            }
        );
        battle.fighters[0].poisoned = None;
        // One foe left: fire on it, then a binding.
        battle.fighters[2].health = 0;
        assert_eq!(
            order(&battle),
            Order::Use {
                supply: 0,
                target: 1
            }
        );
        battle.fighters[0].supplies.drain(..4);
        battle.fighters[0].supplies.insert(0, Effect::Bind);
        assert_eq!(
            order(&battle),
            Order::Use {
                supply: 0,
                target: 1
            }
        );
        battle.fighters[1].paralyzed = true;
        // Might, then a ward on itself; then it strikes.
        assert_eq!(
            order(&battle),
            Order::Use {
                supply: 1,
                target: 0
            }
        );
        battle.fighters[0].rallied = Some(lasting);
        assert_eq!(
            order(&battle),
            Order::Use {
                supply: 2,
                target: 0
            }
        );
        battle.fighters[0].warded = Some(lasting);
        assert_eq!(order(&battle), Order::Attack(1));
        // The player's are the player's to use, however wounded.
        let mut hero = fighter(Side::Player, "front middle", 0, Reach::Melee);
        hero.supplies = supplies;
        hero.health = 10;
        let battle = fixed(vec![
            hero,
            fighter(Side::Enemy, "front middle", 0, Reach::Melee),
        ]);
        assert_eq!(battle.choose(), Order::Attack(1));
    }
}
