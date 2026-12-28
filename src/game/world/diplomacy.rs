//! Diplomacy between the two sides (see docs/design.md "Diplomacy"): war, peace or an
//! alliance, the offers that change it and war declared a turn ahead.
//!
//! The first scenario has two sides, the Order of Dawn and the Ash Forge, so one stance
//! holds between them. Neutral figures stand outside it: everyone may fight them.
//!
//! - **War** (the start): the sides fight as before.
//! - **Peace**: neither attacks the other's heroes, cities or capital, nor takes its
//!   mines and sources.
//! - **Alliance**: peace, and each side sees what the other sees.
//!
//! A side offers peace at war and an alliance at peace. The game's side answers at once:
//! peace when it is the weaker, an alliance after [`PEACE_BEFORE_ALLIANCE`] days of
//! peace (see [`Diplomacy::accepts`]); a person answers as their next turn begins.
//! Either side may declare war at peace or in an alliance: it begins as the declaring
//! side's next turn begins, so the other side has a turn to make ready. The game's side
//! never breaks a treaty.

/// Sides in diplomacy: the first scenario's two.
const SIDES: usize = 2;

/// Days of peace before the game's side takes an alliance.
pub const PEACE_BEFORE_ALLIANCE: u32 = 7;

/// How the two sides stand.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Stance {
    #[default]
    War,
    Peace,
    Alliance,
}

impl Stance {
    /// The name a save keeps it by.
    pub fn key(self) -> &'static str {
        match self {
            Stance::War => "war",
            Stance::Peace => "peace",
            Stance::Alliance => "alliance",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        [Stance::War, Stance::Peace, Stance::Alliance]
            .into_iter()
            .find(|stance| stance.key() == key)
    }
}

/// An offer one side made the other, waiting for its answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Offer {
    pub from: usize,
    /// Peace or an alliance.
    pub stance: Stance,
}

/// What a side learns as its next turn begins.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Told {
    /// The other side took its offer.
    Accepted,
    /// The other side turned its offer down.
    Refused,
    /// The other side declared war: it begins with that side's next turn.
    WarDeclared,
}

impl Told {
    /// The name a save keeps it by.
    pub fn key(self) -> &'static str {
        match self {
            Told::Accepted => "accepted",
            Told::Refused => "refused",
            Told::WarDeclared => "war_declared",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        [Told::Accepted, Told::Refused, Told::WarDeclared]
            .into_iter()
            .find(|told| told.key() == key)
    }
}

/// News waiting for side `to`: what it is told, about which stance (the one offered,
/// or war).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct News {
    pub to: usize,
    pub told: Told,
    pub stance: Stance,
}

/// The stance between the two sides, and what is under way to change it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Diplomacy {
    stance: Stance,
    /// The day the stance began (0: at the start).
    since: u32,
    /// The side that declared war: it begins as that side's next turn begins.
    declared_by: Option<usize>,
    offer: Option<Offer>,
    news: Option<News>,
}

/// The other side of the two.
pub fn other(side: usize) -> usize {
    (side + 1) % SIDES
}

impl Diplomacy {
    /// The diplomacy a save kept (unknown sides are dropped).
    pub fn restored(
        stance: Stance,
        since: u32,
        declared_by: Option<usize>,
        offer: Option<Offer>,
        news: Option<News>,
    ) -> Self {
        let known = |side: usize| side < SIDES;
        Self {
            stance,
            since,
            declared_by: declared_by.filter(|&side| known(side) && stance != Stance::War),
            offer: offer.filter(|offer| known(offer.from) && Some(offer.stance) == next(stance)),
            news: news.filter(|news| known(news.to)),
        }
    }

    pub fn stance(&self) -> Stance {
        self.stance
    }

    /// The day the stance began (0: at the start).
    pub fn since(&self) -> u32 {
        self.since
    }

    pub fn declared_by(&self) -> Option<usize> {
        self.declared_by
    }

    pub fn offer(&self) -> Option<Offer> {
        self.offer
    }

    pub fn news(&self) -> Option<News> {
        self.news
    }

    /// Whether figures of sides `a` and `b` (`None`: neutral) may fight and take each
    /// other's places: different sides at war, or a neutral and anyone else.
    pub fn hostile(&self, a: Option<usize>, b: Option<usize>) -> bool {
        match (a, b) {
            (Some(a), Some(b)) => a != b && self.stance == Stance::War,
            (None, None) => false,
            _ => true,
        }
    }

    /// Whether each side sees what the other sees.
    pub fn allied(&self) -> bool {
        self.stance == Stance::Alliance
    }

    /// What either side may offer now: peace at war, an alliance at peace; nothing while
    /// an offer waits or war is declared.
    pub fn may_offer(&self) -> Option<Stance> {
        if self.offer.is_some() || self.declared_by.is_some() {
            return None;
        }
        next(self.stance)
    }

    /// Whether war may be declared now: at peace or in an alliance, not declared yet.
    pub fn may_declare_war(&self) -> bool {
        self.stance != Stance::War && self.declared_by.is_none()
    }

    /// Whether the game's side takes `stance` on `day`, being the `weaker` of the two:
    /// peace when it is the weaker, an alliance after a week of peace.
    pub fn accepts(&self, stance: Stance, weaker: bool, day: u32) -> bool {
        if self.may_offer() != Some(stance) {
            return false;
        }
        match stance {
            Stance::Peace => weaker,
            Stance::Alliance => day >= self.since.saturating_add(PEACE_BEFORE_ALLIANCE),
            Stance::War => false,
        }
    }

    /// The sides take `stance` on `day`, the game's side having taken it at once.
    pub fn agree(&mut self, stance: Stance, day: u32) {
        self.stance = stance;
        self.since = day;
        self.offer = None;
        self.declared_by = None;
    }

    /// `from` offers `stance` to a person, who answers as their turn begins. `false`
    /// when it may not be offered now.
    pub fn propose(&mut self, from: usize, stance: Stance) -> bool {
        if from >= SIDES || self.may_offer() != Some(stance) {
            return false;
        }
        self.offer = Some(Offer { from, stance });
        true
    }

    /// The offer waiting for `side`'s answer.
    pub fn offer_to(&self, side: usize) -> Option<Offer> {
        self.offer.filter(|offer| offer.from != side)
    }

    /// `side` answers the offer made to it on `day`: taken, the stance is the offered
    /// one from that day. The side that offered learns the answer as its turn begins.
    pub fn answer(&mut self, side: usize, accept: bool, day: u32) -> Option<Offer> {
        let offer = self.offer_to(side)?;
        self.offer = None;
        if accept {
            self.stance = offer.stance;
            self.since = day;
        }
        self.news = Some(News {
            to: offer.from,
            told: if accept {
                Told::Accepted
            } else {
                Told::Refused
            },
            stance: offer.stance,
        });
        Some(offer)
    }

    /// `side` declares war: it begins as `side`'s next turn begins, and a person playing
    /// the other side learns of it first. `false` when there is no peace to break.
    pub fn declare_war(&mut self, side: usize) -> bool {
        if side >= SIDES || !self.may_declare_war() {
            return false;
        }
        self.declared_by = Some(side);
        self.offer = None;
        self.news = Some(News {
            to: other(side),
            told: Told::WarDeclared,
            stance: Stance::War,
        });
        true
    }

    /// `side`'s turn begins on `day`: war it declared begins. Returns whether it did.
    pub fn turn_begins(&mut self, side: usize, day: u32) -> bool {
        if self.declared_by != Some(side) {
            return false;
        }
        self.stance = Stance::War;
        self.since = day;
        self.declared_by = None;
        // Told or not, the war is here: the warning is past.
        if self.news.is_some_and(|news| news.told == Told::WarDeclared) {
            self.news = None;
        }
        true
    }

    /// The news waiting for `side`, taken (it is told once).
    pub fn take_news(&mut self, side: usize) -> Option<News> {
        let news = self.news.filter(|news| news.to == side)?;
        self.news = None;
        Some(news)
    }
}

/// The stance one offers from `stance`: peace at war, an alliance at peace.
fn next(stance: Stance) -> Option<Stance> {
    match stance {
        Stance::War => Some(Stance::Peace),
        Stance::Peace => Some(Stance::Alliance),
        Stance::Alliance => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DAWN: usize = 0;
    const FORGE: usize = 1;

    #[test]
    fn the_sides_start_at_war_and_neutrals_are_everyones_foes() {
        let diplomacy = Diplomacy::default();
        assert_eq!(diplomacy.stance(), Stance::War);
        assert!(diplomacy.hostile(Some(DAWN), Some(FORGE)));
        assert!(!diplomacy.hostile(Some(DAWN), Some(DAWN)));
        assert!(diplomacy.hostile(Some(DAWN), None));
        assert!(diplomacy.hostile(None, Some(FORGE)));
        assert!(!diplomacy.hostile(None, None));
        assert_eq!(diplomacy.may_offer(), Some(Stance::Peace));
        assert!(!diplomacy.may_declare_war(), "already at war");
    }

    #[test]
    fn peace_and_alliance_stop_the_fighting_but_not_with_neutrals() {
        let mut diplomacy = Diplomacy::default();
        diplomacy.agree(Stance::Peace, 3);
        assert!(!diplomacy.hostile(Some(DAWN), Some(FORGE)));
        assert!(diplomacy.hostile(Some(DAWN), None));
        assert!(!diplomacy.allied());
        assert_eq!(diplomacy.since(), 3);
        diplomacy.agree(Stance::Alliance, 10);
        assert!(!diplomacy.hostile(Some(FORGE), Some(DAWN)));
        assert!(diplomacy.allied());
        assert_eq!(diplomacy.may_offer(), None, "nothing beyond an alliance");
    }

    #[test]
    fn the_game_takes_peace_when_weaker_and_an_alliance_after_a_week_of_peace() {
        let mut diplomacy = Diplomacy::default();
        assert!(
            !diplomacy.accepts(Stance::Peace, false, 1),
            "the stronger fights on"
        );
        assert!(diplomacy.accepts(Stance::Peace, true, 1));
        assert!(
            !diplomacy.accepts(Stance::Alliance, true, 1),
            "no alliance at war"
        );
        diplomacy.agree(Stance::Peace, 4);
        assert!(
            !diplomacy.accepts(Stance::Peace, true, 5),
            "already at peace"
        );
        assert!(!diplomacy.accepts(Stance::Alliance, true, 10));
        assert!(diplomacy.accepts(Stance::Alliance, false, 11));
    }

    #[test]
    fn a_persons_offer_waits_for_their_turn_and_the_answer_goes_back() {
        let mut diplomacy = Diplomacy::default();
        assert!(
            !diplomacy.propose(DAWN, Stance::Alliance),
            "peace comes first"
        );
        assert!(diplomacy.propose(DAWN, Stance::Peace));
        assert_eq!(diplomacy.may_offer(), None, "one offer at a time");
        assert_eq!(
            diplomacy.offer_to(DAWN),
            None,
            "not to the side that made it"
        );
        assert_eq!(
            diplomacy.offer_to(FORGE),
            Some(Offer {
                from: DAWN,
                stance: Stance::Peace
            })
        );
        assert_eq!(diplomacy.take_news(DAWN), None);
        assert!(diplomacy.answer(FORGE, true, 2).is_some());
        assert_eq!(diplomacy.stance(), Stance::Peace);
        assert_eq!(diplomacy.since(), 2);
        assert_eq!(
            diplomacy.take_news(FORGE),
            None,
            "the news is for the offerer"
        );
        assert_eq!(
            diplomacy.take_news(DAWN),
            Some(News {
                to: DAWN,
                told: Told::Accepted,
                stance: Stance::Peace
            })
        );
        assert_eq!(diplomacy.take_news(DAWN), None, "told once");

        assert!(diplomacy.propose(FORGE, Stance::Alliance));
        assert!(diplomacy.answer(DAWN, false, 3).is_some());
        assert_eq!(diplomacy.stance(), Stance::Peace, "turned down");
        assert_eq!(
            diplomacy.take_news(FORGE).map(|news| news.told),
            Some(Told::Refused)
        );
        assert_eq!(
            diplomacy.answer(DAWN, true, 3),
            None,
            "nothing left to answer"
        );
    }

    #[test]
    fn declared_war_begins_with_the_declarers_next_turn() {
        let mut diplomacy = Diplomacy::default();
        assert!(!diplomacy.declare_war(DAWN), "no peace to break");
        diplomacy.agree(Stance::Alliance, 2);
        assert!(diplomacy.declare_war(DAWN));
        assert!(!diplomacy.declare_war(FORGE), "already declared");
        assert_eq!(diplomacy.may_offer(), None);
        assert!(
            !diplomacy.hostile(Some(DAWN), Some(FORGE)),
            "the alliance holds"
        );
        assert_eq!(
            diplomacy.take_news(FORGE).map(|news| news.told),
            Some(Told::WarDeclared)
        );
        assert!(!diplomacy.turn_begins(FORGE, 5), "the warned side's turn");
        assert!(!diplomacy.hostile(Some(DAWN), Some(FORGE)));
        assert!(diplomacy.turn_begins(DAWN, 6));
        assert_eq!(diplomacy.stance(), Stance::War);
        assert_eq!(diplomacy.since(), 6);
        assert!(diplomacy.hostile(Some(DAWN), Some(FORGE)));
        assert_eq!(diplomacy.declared_by(), None);
    }

    #[test]
    fn declaring_war_withdraws_a_waiting_offer_and_an_untold_warning_lapses() {
        let mut diplomacy = Diplomacy::default();
        diplomacy.agree(Stance::Peace, 1);
        assert!(diplomacy.propose(FORGE, Stance::Alliance));
        assert!(diplomacy.declare_war(DAWN));
        assert_eq!(diplomacy.offer(), None);
        // The game's side was warned and never took the news: the war still begins.
        assert!(diplomacy.turn_begins(DAWN, 2));
        assert_eq!(diplomacy.news(), None);
    }

    #[test]
    fn a_saved_diplomacy_comes_back_and_nonsense_is_dropped() {
        let offer = Offer {
            from: FORGE,
            stance: Stance::Alliance,
        };
        let news = News {
            to: DAWN,
            told: Told::Refused,
            stance: Stance::Peace,
        };
        let restored = Diplomacy::restored(Stance::Peace, 4, Some(DAWN), Some(offer), Some(news));
        assert_eq!(restored.stance(), Stance::Peace);
        assert_eq!(restored.since(), 4);
        assert_eq!(restored.declared_by(), Some(DAWN));
        assert_eq!(restored.offer(), Some(offer));
        assert_eq!(restored.news(), Some(news));
        let nonsense = Diplomacy::restored(
            Stance::War,
            0,
            Some(DAWN),
            Some(offer),
            Some(News { to: 7, ..news }),
        );
        assert_eq!(
            nonsense,
            Diplomacy::default(),
            "no war on war, no alliance from war"
        );
        for stance in [Stance::War, Stance::Peace, Stance::Alliance] {
            assert_eq!(Stance::from_key(stance.key()), Some(stance));
        }
        for told in [Told::Accepted, Told::Refused, Told::WarDeclared] {
            assert_eq!(Told::from_key(told.key()), Some(told));
        }
        assert_eq!(other(DAWN), FORGE);
        assert_eq!(other(FORGE), DAWN);
    }
}
