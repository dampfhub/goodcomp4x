use std::fmt;

use super::ability::{
    Ability, CHARGE_ATTACK, CHARGE_EXTRA_MOVE, DEPLOYED_EXTRA_RANGE, SHIELD_WALL_DEFENSE,
};
use super::hex::Hex;
use super::terrain::Resource;

/// A side, or the wild. Blue is the player (`PLAYER_TEAM`); every other side
/// is played by the AI, and every team is at war with every other. `Wild`
/// owns the animals (`animals.rs`): it isn't a side, so it isn't in `ALL`
/// and never has a seat, a stockpile, cities, fog or a plan; `index` must
/// never be asked of it.
#[derive(
    Clone, Copy, PartialEq, Eq, Debug, Hash, PartialOrd, Ord, serde::Serialize, serde::Deserialize,
)]
pub enum Team {
    Blue,
    Red,
    Green,
    Gold,
    Purple,
    Teal,
    Orange,
    /// The animals' owner (`animals.rs`): hostile to every side, and not one.
    Wild,
}

impl Team {
    /// Its place in `ALL`. Only for a side: arrays by side are `ALL`'s
    /// length, so the wild has no place in them.
    pub fn index(self) -> usize {
        debug_assert!(self.is_side(), "the wild isn't a side");
        self as usize
    }

    /// Whether it's a side (one of `ALL`), not the wild.
    pub fn is_side(self) -> bool {
        self != Team::Wild
    }

    /// Every team, the player's first: the order AI teams plan their turns in
    /// and take the world's starts in.
    pub const ALL: [Team; 7] = [
        Team::Blue,
        Team::Red,
        Team::Green,
        Team::Gold,
        Team::Purple,
        Team::Teal,
        Team::Orange,
    ];

    pub fn color(self) -> [f32; 4] {
        match self {
            Team::Blue => [0.30, 0.55, 0.95, 1.0],
            Team::Red => [0.92, 0.32, 0.28, 1.0],
            Team::Green => [0.30, 0.78, 0.30, 1.0],
            Team::Gold => [0.95, 0.76, 0.20, 1.0],
            Team::Purple => [0.66, 0.40, 0.92, 1.0],
            Team::Teal => [0.22, 0.80, 0.78, 1.0],
            Team::Orange => [0.97, 0.52, 0.16, 1.0],
            Team::Wild => [0.58, 0.44, 0.30, 1.0],
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum UnitType {
    Melee,
    Ranged,
    Cavalry,
    Siege,
    /// Fast and far-sighted, but hardly a fighter: for exploring.
    Scout,
    Armored,
    PatrolGalley,
    LandingCraft,
    BombardShip,
    /// Cheap pikes, paid in food alone: weak in general, but set against
    /// mounted troops (`combat::versus_mounted`).
    Pikeman,
    /// An animal (`animals.rs`): a wolf pack, fast and fierce but frail.
    Wolf,
    /// An animal: a bear, slow and tough.
    Bear,
}

#[derive(Clone, Copy, Debug)]
pub struct UnitStats {
    pub max_hp: f32,
    pub attack: f32,
    pub defense: f32,
    pub move_range: i32,
    pub attack_range: i32,
}

pub(crate) fn apply_training_upgrade(stats: &mut UnitStats, upgrade: Option<Resource>) {
    match upgrade {
        Some(Resource::Iron) => {
            stats.max_hp *= 1.2;
            stats.defense *= 1.15;
        }
        Some(Resource::Horses) => stats.move_range += 1,
        None => {}
    }
}

impl UnitType {
    pub fn is_naval(self) -> bool {
        matches!(
            self,
            Self::PatrolGalley | Self::LandingCraft | Self::BombardShip
        )
    }

    /// Whether it fights mounted: the troops a Pikeman is set against
    /// (`combat::versus_mounted`).
    pub fn is_mounted(self) -> bool {
        matches!(self, Self::Cavalry)
    }

    /// Whether it's an animal (`animals.rs`), which only the wild owns.
    pub fn is_animal(self) -> bool {
        matches!(self, Self::Wolf | Self::Bear)
    }

    /// Melee is the balanced baseline; ranged trades toughness for reach,
    /// cavalry trades defense for mobility, and siege hits hardest but folds
    /// once anything reaches it. Scouts give up fighting for speed and sight.
    /// Pikemen are weaker than melee all round, but against mounted troops
    /// they gain `combat::PIKE_BONUS` attack and defense.
    /// Of the animals, a wolf pack runs down scouts and settlers and bloodies
    /// a lone troop, and a bear beats a lone melee troop.
    pub fn stats(self) -> UnitStats {
        let (max_hp, attack, defense, move_range, attack_range) = match self {
            UnitType::Melee => (100.0, 22.0, 20.0, 1, 1),
            UnitType::Ranged => (75.0, 24.0, 10.0, 1, 2),
            UnitType::Cavalry => (100.0, 24.0, 14.0, 2, 1),
            UnitType::Siege => (65.0, 32.0, 6.0, 1, 2),
            UnitType::Scout => (60.0, 8.0, 10.0, 3, 1),
            UnitType::Armored => (140.0, 30.0, 28.0, 1, 1),
            UnitType::PatrolGalley => (115.0, 23.0, 17.0, 3, 1),
            UnitType::LandingCraft => (125.0, 8.0, 15.0, 2, 1),
            UnitType::BombardShip => (105.0, 30.0, 12.0, 2, 3),
            UnitType::Pikeman => (90.0, 16.0, 14.0, 1, 1),
            UnitType::Wolf => (80.0, 24.0, 12.0, 2, 1),
            UnitType::Bear => (130.0, 28.0, 20.0, 1, 1),
        };
        UnitStats {
            max_hp: super::headless::balance::health(max_hp),
            attack,
            defense,
            move_range,
            attack_range,
        }
    }

    /// Whether units of this type go on alert: the land troops that fight
    /// (siege only once set up, `Unit::alert_capable`).
    pub fn takes_alert(self) -> bool {
        matches!(
            self,
            Self::Melee
                | Self::Cavalry
                | Self::Armored
                | Self::Ranged
                | Self::Siege
                | Self::Pikeman
        )
    }

    /// How many hexes around it the unit sees through the fog of war.
    pub fn sight(self) -> i32 {
        match self {
            UnitType::Scout | UnitType::Cavalry | UnitType::PatrolGalley => 3,
            _ => 2,
        }
    }
}

/// One later turn in a unit's order queue (Shift-click, `order_queue.rs`).
#[derive(Clone, Copy, PartialEq, Eq, Debug, serde::Serialize, serde::Deserialize)]
pub struct TurnOrder {
    /// Where the unit should stand when this turn starts. If it isn't there
    /// (its earlier move was blocked, say), the rest of the queue is dropped.
    pub from: Hex,
    pub move_to: Option<Hex>,
    pub attack: Option<Hex>,
}

impl TurnOrder {
    /// Where the unit stands once this turn's move is done.
    pub fn end_pos(&self) -> Hex {
        self.move_to.unwrap_or(self.from)
    }
}

#[derive(Clone)]
pub struct Unit {
    pub id: u32,
    pub pos: Hex,
    pub team: Team,
    pub unit_type: UnitType,
    pub hp: f32,
    /// Independent tactical health inside cities. Either health bar reaching
    /// zero kills the same logical unit in both layers.
    pub interior_hp: f32,
    /// A Forge or Stable upgrade earned when this troop was trained.
    pub training_upgrade: Option<Resource>,
    /// The deposit kind a Barracks drew on to train this Cavalry or Armored:
    /// it counts against its side's cap for that resource (`city/barracks.rs`).
    pub drawn_from: Option<Resource>,
    /// Orders queued for this turn. The attack targets a hex rather than a
    /// unit: whichever enemy stands there when it resolves gets hit.
    pub planned_move: Option<Hex>,
    pub planned_attack: Option<Hex>,
    /// Whether the unit's ability is queued for this turn.
    pub ability_queued: bool,
    /// Turns left before the ability can be used again.
    pub ability_cooldown: u32,
    /// Siege only: set up, with extra range but unable to move.
    pub deployed: bool,
    /// The player chose to hold this unit, leaving any move or attack it
    /// hasn't queued unused this turn.
    pub holding: bool,
    /// Like `holding`, but lasting across turns: the unit stays put and is
    /// skipped in the turn order until it's given an order or unguarded.
    pub guarding: bool,
    /// On alert: like `guarding` (it stays put and is skipped in the turn
    /// order until it's given another order), but in its attack step it
    /// attacks an enemy in range (`GameState::alert_target`, `turn.rs`).
    pub alert: bool,
    /// Scout only: spent last turn on lookout, so it sees farther until the
    /// end of this one.
    pub lookout: bool,
    /// Orders for the turns after this one, in turn order: each turn's end
    /// moves the first of them into `planned_move` and `planned_attack`.
    pub queued: Vec<TurnOrder>,
    /// This turn's orders came from a queue the player built with Shift, so
    /// the unit doesn't hold up ending the turn.
    pub following_queue: bool,
    /// Where a queue built by Shift-clicks is going, in order: the hexes
    /// clicked. Each turn the player's machine plans the queue again toward
    /// them along the shortest way it knows (`replan_queues`), dropping each
    /// once reached. Empty for a plan kept as it was built (one with a
    /// queued attack).
    pub waypoints: Vec<Hex>,
    /// Land units carried by a landing craft. Cargo is lost if it sinks.
    pub cargo: Vec<Unit>,
    /// Boarding: the id of the adjacent friendly landing craft this land
    /// troop boards after combat. Any other order drops it.
    pub planned_board: Option<u32>,
    /// Landing craft only: the adjacent land its first passenger lands on
    /// after combat. Any other order drops it.
    pub planned_unload: Option<Hex>,
    /// An animal's den (`animals.rs`): it never leaves its territory, the
    /// hexes within `animals::territory` of it. `None` for everyone else,
    /// and for a stray (an animal with no den, `is_stray`).
    pub home: Option<Hex>,
}

impl Unit {
    pub fn new(id: u32, pos: Hex, team: Team, unit_type: UnitType) -> Self {
        Self {
            id,
            pos,
            team,
            unit_type,
            hp: unit_type.stats().max_hp,
            interior_hp: unit_type.stats().max_hp,
            training_upgrade: None,
            drawn_from: None,
            planned_move: None,
            planned_attack: None,
            ability_queued: false,
            ability_cooldown: 0,
            deployed: false,
            holding: false,
            guarding: false,
            alert: false,
            lookout: false,
            queued: Vec::new(),
            following_queue: false,
            waypoints: Vec::new(),
            cargo: Vec::new(),
            planned_board: None,
            planned_unload: None,
            home: None,
        }
    }

    /// Whether it's an animal, owned by the wild (`animals.rs`).
    pub fn is_animal(&self) -> bool {
        self.team == Team::Wild
    }

    /// Whether it's a stray: an animal with no den to keep to, which a den
    /// at its cap sent out (`animals.rs`).
    pub fn is_stray(&self) -> bool {
        self.is_animal() && self.home.is_none()
    }

    pub fn is_naval(&self) -> bool {
        self.unit_type.is_naval()
    }

    /// Whether it may attack a water hex: ships, and ranged and siege land
    /// troops firing at them from the shore.
    pub fn attacks_water(&self) -> bool {
        self.is_naval() || matches!(self.unit_type, UnitType::Ranged | UnitType::Siege)
    }

    pub fn ability(&self) -> Ability {
        Ability::of(self.unit_type)
    }

    /// The unit's stats with its queued ability and siege deployment applied.
    pub fn stats(&self) -> UnitStats {
        let mut stats = self.unit_type.stats();
        apply_training_upgrade(&mut stats, self.training_upgrade);
        if self.ability_queued {
            match self.ability() {
                Ability::ShieldWall => {
                    stats.defense *= SHIELD_WALL_DEFENSE;
                    stats.move_range = 0;
                }
                Ability::Charge => {
                    stats.attack *= CHARGE_ATTACK;
                    stats.move_range += CHARGE_EXTRA_MOVE;
                }
                // Busy setting up or packing up.
                Ability::Deploy => stats.move_range = 0,
                // Standing still, watching.
                Ability::Lookout => stats.move_range = 0,
                Ability::Volley => {}
            }
        }
        if self.deployed {
            stats.move_range = 0;
            stats.attack_range += DEPLOYED_EXTRA_RANGE;
        }
        stats
    }

    /// Siege spends the turn it sets up or packs up unable to attack.
    pub fn can_attack(&self) -> bool {
        self.unit_type != UnitType::LandingCraft
            && !(self.ability_queued && self.ability() == Ability::Deploy)
    }

    /// Where the unit will be once its queued move (if any) resolves.
    pub fn planned_pos(&self) -> Hex {
        self.planned_move.unwrap_or(self.pos)
    }

    /// Drops the queued attack if the unit can no longer make it, e.g. after
    /// the move that brought it into range was changed.
    pub fn drop_unreachable_attack(&mut self) {
        if let Some(target) = self.planned_attack
            && (!self.can_attack()
                || self.planned_pos().distance(target) > self.stats().attack_range)
        {
            self.planned_attack = None;
        }
    }

    /// The unit's stats in the turns after this one, for planning its queue:
    /// no ability queued, and deployed if it sets up this turn (or packed up
    /// if it packs up).
    pub fn later_stats(&self) -> UnitStats {
        let mut stats = self.unit_type.stats();
        apply_training_upgrade(&mut stats, self.training_upgrade);
        let deploying = self.ability_queued && self.ability() == Ability::Deploy;
        if self.deployed != deploying {
            stats.move_range = 0;
            stats.attack_range += DEPLOYED_EXTRA_RANGE;
        }
        stats
    }

    /// Whether the unit is following a queue of orders built with Shift.
    pub fn has_queue(&self) -> bool {
        self.following_queue || !self.queued.is_empty()
    }

    /// Whether the unit has anything Clear Orders would drop: a move, an
    /// attack, a queue, boarding, landing, a hold, a guard or an alert.
    pub fn has_orders(&self) -> bool {
        self.has_turn_orders() || self.holding || self.guarding || self.alert
    }

    /// Ends a guard or an alert: any order to the unit does.
    pub fn wake(&mut self) {
        self.guarding = false;
        self.alert = false;
    }

    /// A new order to the unit (a move, attack, swap, queued turn, boarding
    /// or landing) replaces its stance and its transport order: it ends a
    /// hold, a guard and an alert, and drops a planned boarding or landing.
    /// The caller sets the new order afterwards.
    pub fn take_new_order(&mut self) {
        self.wake();
        self.holding = false;
        self.planned_board = None;
        self.planned_unload = None;
    }

    /// Whether its type can go on alert: the land troops that fight (melee,
    /// cavalry, armored, ranged), and siege once set up (or setting up this
    /// turn), not while packing up. Scouts and ships can't; nor can
    /// settlers (`GameState::can_go_on_alert`).
    pub fn alert_capable(&self) -> bool {
        let deploying = self.ability_queued && self.ability() == Ability::Deploy;
        self.unit_type.takes_alert()
            && (self.unit_type != UnitType::Siege || self.deployed != deploying)
    }

    /// Whether the unit has an order this turn besides a stance: a move, an
    /// attack, a queue, boarding or landing. An alert unit stays put, so
    /// any of these ends its alert.
    pub fn has_turn_orders(&self) -> bool {
        self.has_queue()
            || self.planned_move.is_some()
            || self.planned_attack.is_some()
            || self.planned_board.is_some()
            || self.planned_unload.is_some()
    }

    /// Whether the unit's plan reaches past this turn, so the map shows it as
    /// numbered turns. A plan of this turn alone draws like ordinary orders:
    /// a ghost and an attack arrow.
    pub fn plans_later_turns(&self) -> bool {
        !self.queued.is_empty()
    }

    /// How many turns the unit has orders for: none, this turn, or this turn
    /// and its queue. A queued turn may be spent waiting.
    pub fn plan_len(&self) -> usize {
        if self.has_queue() {
            1 + self.queued.len()
        } else {
            usize::from(self.planned_move.is_some() || self.planned_attack.is_some())
        }
    }

    /// Where the unit will stand after the first `turns` turns of its plan
    /// (where it stands now for 0; where its plan ends past its last turn).
    pub fn pos_after(&self, turns: usize) -> Hex {
        match turns {
            0 => self.pos,
            1 => self.planned_pos(),
            n => self
                .queued
                .get(n - 2)
                .or(self.queued.last())
                .map_or(self.planned_pos(), TurnOrder::end_pos),
        }
    }

    /// The move planned for turn `turn` of the unit's plan (0 is this turn).
    pub fn move_on_turn(&self, turn: usize) -> Option<Hex> {
        match turn {
            0 => self.planned_move,
            n => self.queued.get(n - 1).and_then(|order| order.move_to),
        }
    }

    /// The attack planned for turn `turn` of the unit's plan (0 is this turn).
    pub fn attack_on_turn(&self, turn: usize) -> Option<Hex> {
        match turn {
            0 => self.planned_attack,
            n => self.queued.get(n - 1).and_then(|order| order.attack),
        }
    }

    /// Where the unit's plan leaves it.
    pub fn plan_end(&self) -> Hex {
        self.queued
            .last()
            .map_or(self.planned_pos(), TurnOrder::end_pos)
    }

    /// Drops the turns queued after this one; this turn's orders stay.
    pub fn cancel_queue(&mut self) {
        self.queued.clear();
        self.following_queue = false;
        self.waypoints.clear();
    }

    /// Clears every order: this turn's, the queue, and a hold.
    pub fn clear_orders(&mut self) {
        self.planned_move = None;
        self.planned_attack = None;
        self.planned_board = None;
        self.planned_unload = None;
        self.ability_queued = false;
        self.holding = false;
        self.cancel_queue();
    }

    /// End-of-turn bookkeeping: puts a used ability on cooldown (or ticks the
    /// cooldown down), completes a siege setup or pack-up, starts or ends a
    /// scout's lookout, and clears this turn's orders. The queue stays, for
    /// `advance_queues` to take the next turn from.
    pub fn end_turn(&mut self) {
        self.lookout = self.ability_queued && self.ability() == Ability::Lookout;
        if self.ability_queued {
            self.ability_cooldown = self.ability().cooldown();
            if self.ability() == Ability::Deploy {
                self.deployed = !self.deployed;
            }
        } else {
            self.ability_cooldown = self.ability_cooldown.saturating_sub(1);
        }
        let queued = std::mem::take(&mut self.queued);
        let waypoints = std::mem::take(&mut self.waypoints);
        self.clear_orders();
        self.queued = queued;
        self.waypoints = waypoints;
    }

    pub fn max_hp(&self) -> f32 {
        self.stats().max_hp
    }

    pub fn is_alive(&self) -> bool {
        self.hp > 0.0
    }
}

impl fmt::Display for Unit {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{:?} {:?} #{}", self.team, self.unit_type, self.id)
    }
}
