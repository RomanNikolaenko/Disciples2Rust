//! What a fighter does on its own: a computer's side always, the player's under
//! auto-battle, and both where nobody watches. It follows the battle planner of Gallean's
//! computer player (Apache-2.0, see licenses/GALLEAN.md): each thing it could do is given a
//! score from 0 to [`FULL`], and it does what scores highest, the first of these if several
//! do: leave the field, drink a healing potion, strike or help its side, use another
//! supply, wait; else it defends.
//!
//! A score is the product of what speaks for the deed, each from 0 (it is out of the
//! question) to [`FULL`]. Damage counts at its least, health as many times more as armor
//! makes it last.
//!
//! Gallean's units either strike or help; here some may do both, and heroes carry more
//! kinds of supplies: see [`Battle::help_instead`] and [`Battle::supply_plan`].

use super::fighter::{Aid, Effect, Fighter, Ill, MOST_ARMOR, Reach, Side, Source, Threat};
use super::{Battle, Order, Retreating, TurnKind, other, side_slot};

/// The highest score, for what nothing speaks against.
const FULL: u32 = 1000;
/// What speaks against a deed without ruling it out leaves this.
const FAINT: u32 = 100;
/// A leader leaves only a foe with more than this share (in thousandths) of the power on
/// the field, the surer the more it has.
const LOST_SHARE: u32 = 750;
/// The more health a leader has when whole the less it leaves; one with this much stays.
const STAYS_HEALTH: u32 = 500;
/// A side uses its scrolls with less than this percent of its foe's power.
const OUTMATCHED: u64 = 70;
/// What a revival counts for as power (a heal counts its health).
const REVIVAL: u32 = 50;

/// An order and how much speaks for it.
type Plan = Option<(u32, Order)>;

/// The product of `scores`; one that is nothing makes nothing, others never do.
fn combined(scores: &[u32]) -> u32 {
    scores.iter().fold(FULL, |product, &score| {
        if product == 0 || score == 0 {
            0
        } else {
            ((product * score.min(FULL) + FULL / 2) / FULL).max(1)
        }
    })
}

/// Full if so, else `otherwise`.
fn flag(so: bool, otherwise: u32) -> u32 {
    if so { FULL } else { otherwise }
}

/// For few things that count: many of them add ever less.
fn count(number: u32) -> u32 {
    f64::from(number * FULL).sqrt().round() as u32
}

/// The better of two plans, `first` when they are as good.
fn better(first: Plan, second: Plan) -> Plan {
    match (first, second) {
        (Some((a, _)), Some((b, _))) if b > a => second,
        (None, _) => second,
        _ => first,
    }
}

/// The best of `plans`, the first of several.
fn best(plans: impl Iterator<Item = (u32, Order)>) -> Plan {
    plans
        .filter(|&(score, _)| score > 0)
        .fold(None, |so_far, plan| better(so_far, Some(plan)))
}

/// How much damage would fell `fighter` if it had `health` left.
fn lasting_health(fighter: &Fighter, health: u32) -> u32 {
    let through = 100 - fighter.guard().min(MOST_ARMOR);
    health * 100 / through
}

/// The least a blow of `fighter`'s does now, before armor.
fn blow(fighter: &Fighter) -> u32 {
    fighter.struck(fighter.damage[0])
}

/// What an attack of `source` that does `damage` (none: it lays `ill`) is, for wards.
fn threats(source: Source, damage: u32, ill: Option<Ill>) -> Vec<Threat> {
    let ill = ill.filter(|_| damage == 0).map(Threat::An);
    std::iter::once(Threat::Of(source)).chain(ill).collect()
}

/// What the blows of `fighter` are, for wards.
fn threats_of(fighter: &Fighter) -> Vec<Threat> {
    let ill = fighter.affliction.map(|affliction| affliction.kind);
    threats(fighter.source, fighter.damage[1], ill)
}

/// The weaker the better.
fn weakness(target: &Fighter) -> u32 {
    FULL - lasting_health(target, target.health).min(FULL) * (FULL - FAINT) / FULL
}

/// A ward that is used up leaves little, one that is not nothing.
fn unwarded(target: &Fighter, threats: &[Threat]) -> u32 {
    match target.ward_against(threats) {
        None => FULL,
        Some(ward) if target.wards[ward].once => FAINT,
        Some(_) => 0,
    }
}

/// What a fighter is worth holding or urging: what its turn does.
fn power(fighter: &Fighter) -> u32 {
    let twice = if fighter.twice { 2 } else { 1 };
    let all = if fighter.reach == Reach::Magic { 3 } else { 1 };
    blow(fighter) * twice * all
}

/// The score of an attack that does `damage` to `target`, or lays `ill` on it.
fn attack_score(target: &Fighter, source: Source, damage: u32, ill: Option<Ill>) -> u32 {
    let threats = threats(source, damage, ill);
    let unwarded = unwarded(target, &threats);
    match ill {
        Some(ill) if damage == 0 => {
            if ill.holds() || ill == Ill::Fear {
                let free = !target.is_held() && target.retreating.is_none();
                combined(&[(power(target) + FAINT).min(FULL), unwarded, flag(free, 0)])
            } else {
                combined(&[weakness(target), unwarded])
            }
        }
        _ => {
            let lethal = unwarded == FULL && damage >= lasting_health(target, target.health);
            let mends = target.aid.is_some_and(Aid::mends);
            combined(&[
                weakness(target),
                flag(lethal || mends, FAINT),
                unwarded,
                flag(lethal || !target.defending, FAINT),
            ])
        }
    }
}

impl Battle {
    /// What the fighter whose turn it is would do on its own.
    pub fn choose(&self) -> Order {
        let deed = self.deed_plan();
        let plans = [
            self.retreat_plan(),
            self.healing_plan(),
            deed,
            self.supply_plan(),
            self.wait_plan(deed),
        ];
        (plans.into_iter())
            .fold(None, better)
            .map_or(Order::Defend, |(_, order)| order)
    }

    /// To strike or to help, whom it is best to.
    fn deed_plan(&self) -> Plan {
        let me = &self.fighters[self.current()];
        let strike = best(self.targets(self.current()).into_iter().map(|target| {
            let ill = me.affliction.map(|affliction| affliction.kind);
            let damage = blow(me);
            let score = attack_score(&self.fighters[target], me.source, damage, ill);
            (score, Order::Attack(target))
        }));
        let help = best(self.aided(self.current()).into_iter().filter_map(|target| {
            let score = self.aid_score(target)?;
            let score = if strike.is_some() {
                self.help_instead(target, score)?
            } else {
                score
            };
            Some((score, Order::Aid(target)))
        }));
        better(strike, help)
    }

    /// How much helping `target` is worth to a fighter that does nothing else.
    fn aid_score(&self, target: usize) -> Option<u32> {
        let me = &self.fighters[self.current()];
        let friend = &self.fighters[target];
        let missing = friend.max_health.saturating_sub(friend.health);
        Some(match me.aid? {
            Aid::Heal(_) | Aid::HealAll(_) => missing.min(FULL),
            Aid::Cure => count(friend.curable() as u32),
            Aid::Revive(_) => count(friend.worth.max(1)).min(FULL),
            Aid::WarCry { .. } => match friend.rallied {
                None => blow(friend).min(FULL),
                Some(_) => 0,
            },
            Aid::Urge => (power(friend) + FAINT).min(FULL),
            Aid::Protect(_) => count(1),
        })
    }

    /// Helping `target`, worth `score` for itself, instead of a strike: only when it is
    /// needed, and then before any strike that does not fell.
    fn help_instead(&self, target: usize, score: u32) -> Option<u32> {
        let me = &self.fighters[self.current()];
        let friend = &self.fighters[target];
        let needed = match me.aid? {
            Aid::Heal(_) | Aid::HealAll(_) => 2 * friend.health <= friend.max_health,
            Aid::Cure | Aid::Revive(_) => true,
            Aid::WarCry { .. } => {
                let mut side = self.standing(me.side);
                self.standing(me.side).count() >= 2
                    && side.all(|index| self.fighters[index].rallied.is_none())
            }
            Aid::Urge => power(friend) > power(me),
            Aid::Protect(threat) => (self.standing(other(me.side)))
                .any(|foe| threats_of(&self.fighters[foe]).contains(&threat)),
        };
        needed.then_some((FULL + score.min(FULL)) / 2)
    }

    /// A leader's way out of a battle that looks lost, while it can still get away and
    /// someone covers it; or out of one its side can do nothing in.
    fn retreat_plan(&self) -> Plan {
        let index = self.current();
        let me = &self.fighters[index];
        let willing = self.retreating[side_slot(me.side)] == Retreating::Freely;
        if !(me.leads && willing && self.can_retreat()) {
            return None;
        }
        let foes = other(me.side);
        let harms = (self.standing(me.side)).any(|own| self.can_harm(own));
        let score = if harms {
            let covered = self.standing(me.side).any(|own| own != index);
            let danger: u32 = (self.standing(foes))
                .map(|foe| self.damage_to(foe, index))
                .sum();
            let (own, theirs) = (self.side_power(me.side), self.side_power(foes));
            let share = (theirs * u64::from(FULL) / (own + theirs).max(1)) as u32;
            let frail = STAYS_HEALTH - me.max_health.min(STAYS_HEALTH);
            combined(&[
                flag(covered, 0),
                flag(danger < lasting_health(me, me.health), 0),
                (frail * FULL / STAYS_HEALTH).max(1),
                (share.saturating_sub(LOST_SHARE) * 7).min(FULL),
            ])
        } else {
            FULL
        };
        (score > 0).then_some((score, Order::Retreat))
    }

    /// Whether `fighter` could ever wear a foe on the field down, or drive it off.
    fn can_harm(&self, fighter: usize) -> bool {
        let fighter = &self.fighters[fighter];
        let harms = fighter.damage[1] > 0
            || (fighter.affliction)
                .is_some_and(|affliction| affliction.kind.eats() || affliction.kind == Ill::Fear);
        let threats = threats_of(fighter);
        harms
            && (self.standing(other(fighter.side)))
                .any(|foe| unwarded(&self.fighters[foe], &threats) > 0)
    }

    /// What `fighter` would do to `target` on its turn; nothing if it cannot act or reach
    /// it, or a ward would hold it off.
    fn damage_to(&self, fighter: usize, target: usize) -> u32 {
        let me = &self.fighters[fighter];
        let acts = !me.is_held() && me.retreating.is_none();
        if acts && self.targets(fighter).contains(&target) {
            self.turn_damage(me, &self.fighters[target])
        } else {
            0
        }
    }

    /// What a turn of `me`'s blows does to `target`, before armor; nothing past a ward.
    fn turn_damage(&self, me: &Fighter, target: &Fighter) -> u32 {
        if target.ward_against(&threats_of(me)).is_some() {
            return 0;
        }
        blow(me) * if me.twice { 2 } else { 1 }
    }

    /// How strong `side` is: for each of it on the field, the health that has to be worn
    /// down and what its turns do, taken together.
    fn side_power(&self, side: Side) -> u64 {
        let foes = self.standing(other(side)).count() as u64;
        (self.standing(side))
            .map(|index| {
                let fighter = &self.fighters[index];
                let health = u64::from(lasting_health(fighter, fighter.health));
                (((health * self.impact(fighter, foes)) as f64)
                    .sqrt()
                    .round() as u64)
                    .max(1)
            })
            .sum()
    }

    /// What a turn of `fighter` does, against `foes` foes: its damage as often as it hits,
    /// or what it mends; one that does neither counts what it is worth.
    fn impact(&self, fighter: &Fighter, foes: u64) -> u64 {
        let strikes = u64::from(blow(fighter)) * u64::from(fighter.accuracy.min(100)) / 100;
        let mends = match fighter.aid {
            Some(Aid::Heal(amount) | Aid::HealAll(amount)) => amount,
            Some(Aid::Revive(_)) => REVIVAL,
            _ => 0,
        };
        let mut impact = strikes.max(u64::from(mends));
        if impact == 0 {
            let worth = u64::from(fighter.worth);
            impact = worth * worth / u64::from(fighter.max_health.max(1));
        }
        if fighter.twice {
            impact *= 2;
        }
        let all = fighter.reach == Reach::Magic || matches!(fighter.aid, Some(Aid::HealAll(_)));
        if all && foes > 0 {
            impact = impact * (10 + 4 * (foes - 1)) / 10;
        }
        impact
    }

    /// Whether the fighter whose turn it is may use its supplies on its own: the player's
    /// are the player's to use.
    fn uses_supplies(&self) -> bool {
        self.fighters[self.current()].side == Side::Enemy
    }

    /// A healing potion for the one that lost the greatest share of its health, when it
    /// gives more than a blow would take.
    fn healing_plan(&self) -> Plan {
        if !self.uses_supplies() {
            return None;
        }
        let me = &self.fighters[self.current()];
        let potions =
            (me.supplies.iter().enumerate()).filter_map(|(supply, effect)| match effect {
                Effect::Heal(amount) => Some((supply, *amount)),
                _ => None,
            });
        best(potions.flat_map(|(supply, amount)| {
            let wounded = self.supplied(self.current(), supply);
            wounded.into_iter().map(move |target| {
                let friend = &self.fighters[target];
                let missing = friend.max_health.saturating_sub(friend.health);
                let share = f64::from(missing) / f64::from(friend.max_health.max(1));
                let wound = (share.powi(3) * f64::from(FULL)).round() as u32;
                let gains = missing.min(amount) > power(me);
                let score = combined(&[wound, flag(gains, 0)]);
                (score, Order::Use { supply, target })
            })
        }))
    }

    /// Another supply: one that cures whenever there is someone to, the others only once
    /// its side is outmatched. A scroll scores as the blow it is, a potion as the help.
    fn supply_plan(&self) -> Plan {
        if !self.uses_supplies() {
            return None;
        }
        let me = self.current();
        let side = self.fighters[me].side;
        let (own, theirs) = (self.side_power(side), self.side_power(other(side)));
        let outmatched = flag(own * 100 < theirs * OUTMATCHED, 0);
        let supplies = self.fighters[me].supplies.iter().enumerate();
        best(supplies.flat_map(|(supply, &effect)| {
            let reached = self.supplied(me, supply).into_iter();
            reached.map(move |target| {
                let one = &self.fighters[target];
                let help = |score: u32| (FULL + score) / 2;
                let score = match effect {
                    Effect::Heal(_) => 0,
                    Effect::Cleanse => help(count(one.curable() as u32)),
                    Effect::Fire(damage) => {
                        combined(&[attack_score(one, Source::Fire, damage, None), outmatched])
                    }
                    Effect::Storm(damage) => {
                        combined(&[attack_score(one, Source::Air, damage, None), outmatched])
                    }
                    Effect::Bind => combined(&[
                        attack_score(one, Source::Mind, 0, Some(Ill::Paralysis)),
                        outmatched,
                    ]),
                    Effect::Might(_) => {
                        let plain = one.rallied.is_none() && blow(one) > 0;
                        combined(&[flag(plain, 0), help(blow(one).min(FULL)), outmatched])
                    }
                    Effect::Ward(_) => {
                        let bare = target == me && one.warded.is_none();
                        combined(&[flag(bare, 0), FULL / 2, outmatched])
                    }
                };
                (score, Order::Use { supply, target })
            })
        }))
    }

    /// To let the others go first, if it lives through what is still to come this round:
    /// one with nothing to do when that would give it something, or one whose blow `deed`
    /// does not fell by itself but does with its next, before anyone mends its target.
    fn wait_plan(&self, deed: Plan) -> Plan {
        if !self.can_wait() {
            return None;
        }
        let index = self.current();
        let me = &self.fighters[index];
        let safe = |battle: &Self| {
            let danger = battle.damage_to_come(index);
            flag(danger < lasting_health(me, me.health), 0)
        };
        let score = match deed {
            None => {
                let mut later = self.clone();
                for own in self.standing(me.side) {
                    let fighter = &mut later.fighters[own];
                    fighter.health = (fighter.health)
                        .saturating_sub(self.damage_to_come(own))
                        .max(1);
                }
                let (then, _) = later.deed_plan()?;
                combined(&[then, safe(self)])
            }
            Some((_, Order::Attack(target))) => {
                let target = &self.fighters[target];
                let damage = self.turn_damage(me, target);
                let mended = target.health + self.mending_to_come(target.side);
                combined(&[
                    weakness(target),
                    flag(damage < lasting_health(target, target.health), 0),
                    flag(2 * damage >= lasting_health(target, target.max_health), 0),
                    flag(2 * damage < lasting_health(target, mended), 0),
                    safe(self),
                ])
            }
            Some(_) => 0,
        };
        (score > 0).then_some((score, Order::Wait))
    }

    /// Those still to act this round.
    fn to_come(&self) -> impl Iterator<Item = usize> + '_ {
        (self.queue.iter().chain(&self.waiting))
            .filter(|turn| turn.kind != TurnKind::Second)
            .map(|turn| turn.fighter)
            .filter(|&index| self.fighters[index].is_standing())
    }

    /// The damage the foes still to act this round would do to `target`.
    fn damage_to_come(&self, target: usize) -> u32 {
        let side = self.fighters[target].side;
        (self.to_come())
            .filter(|&foe| self.fighters[foe].side != side)
            .map(|foe| self.damage_to(foe, target))
            .sum()
    }

    /// The health the healers of `side` still to act this round would give one of it.
    fn mending_to_come(&self, side: Side) -> u32 {
        (self.to_come())
            .map(|index| &self.fighters[index])
            .filter(|one| one.side == side && !one.is_held() && one.retreating.is_none())
            .map(|one| match one.aid {
                Some(Aid::Heal(amount) | Aid::HealAll(amount)) => amount,
                _ => 0,
            })
            .sum()
    }
}
