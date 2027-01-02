use crate::defs::{DefId, ScienceId, UpgradeId};
use crate::entity::{EntityId, PlayerId};
use crate::fixed::{Angle, Vec2};

/// A player intent scheduled for a specific tick. Commands are the only input to the
/// simulation, so a replay is just the match setup plus this list.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Command {
    pub tick: u32,
    pub player: PlayerId,
    pub kind: CommandKind,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum CommandKind {
    Move {
        units: Vec<EntityId>,
        target: Vec2,
    },
    Gather {
        units: Vec<EntityId>,
        pile: EntityId,
    },
    /// Place a foundation that faces `facing` and send `builder` to construct it. Its units
    /// come out of its front (`world::exit_way`).
    Build {
        builder: EntityId,
        def: DefId,
        pos: Vec2,
        facing: Angle,
    },
    /// Send constructors to help finish an existing foundation.
    Construct {
        units: Vec<EntityId>,
        site: EntityId,
    },
    Train {
        producer: EntityId,
        def: DefId,
    },
    /// Cancels the last item in the producer's queue (unit or research) for a full refund.
    CancelTrain {
        producer: EntityId,
    },
    /// Cancels the last queued `item` of the producer's (a unit or research of that kind) for a
    /// full refund: a right click on its build-grid cell, as in Generals and OpenRA.
    CancelItem {
        producer: EntityId,
        item: crate::entity::Product,
    },
    /// Cancels the foundation `site` before it is finished: it is removed and its price paid
    /// back in full, and its constructors stop (Zero Hour's `onDozerCancelConstruct`).
    CancelConstruction {
        site: EntityId,
    },
    /// Sells the finished building `building` for `world::SELL_PERCENT` of its price: it goes
    /// at once, whatever it was making refunded in full and everyone inside stepping out.
    Sell {
        building: EntityId,
    },
    /// Sends `units` to repair at `target`, a finished building of the player's: constructors
    /// mend a damaged one, and any other damaged unit has itself mended there if that is a place
    /// for it (`World::mends_at`). A building of an ally's does as well.
    Repair {
        units: Vec<EntityId>,
        target: EntityId,
    },
    /// Queue the research of `upgrade` at a building that offers it.
    Research {
        producer: EntityId,
        upgrade: UpgradeId,
    },
    Stop {
        units: Vec<EntityId>,
    },
    /// Concede: the player is defeated and all their assets are removed.
    Surrender,
    /// Armed units chase and fire at one enemy entity.
    Attack {
        units: Vec<EntityId>,
        target: EntityId,
    },
    /// Armed units walk to `target`, fighting anything they meet on the way.
    AttackMove {
        units: Vec<EntityId>,
        target: Vec2,
    },
    /// The whole band goes at the pace of its slowest, whoever can't fight too: how the computer's
    /// teams go to the enemy. If it `fights`, then whatever it meets on the way, as with `AttackMove`.
    March {
        units: Vec<EntityId>,
        target: Vec2,
        fights: bool,
    },
    /// `units` are a formation from now on: sent somewhere together they keep their places and to
    /// the pace of the slowest. Those who are one already fall out.
    Formation {
        units: Vec<EntityId>,
    },
    /// Deployable units set up for their main gun (`deployed: true`) or pack up to move. Any
    /// order that moves a deployed unit packs it up first, so packing is rarely needed.
    Deploy {
        units: Vec<EntityId>,
        deployed: bool,
    },
    /// Use the player's power in `slot` at `at` (`World::powers_of`).
    Power {
        slot: u8,
        at: Vec2,
    },
    /// Spend a general's point on `science` (`Rules::sciences`).
    BuyScience {
        science: ScienceId,
    },
    /// Infantry walk to `container` (a building or vehicle of theirs, an empty neutral one, or an
    /// ally's empty vehicle)
    /// and get in, as many as fit.
    Garrison {
        units: Vec<EntityId>,
        container: EntityId,
    },
    /// Everyone inside `container` gets out, one after the other where its door is narrow
    /// (`Garrison::exit_ticks`).
    Evacuate {
        container: EntityId,
    },
    /// Each of `units` inside `container` gets out there, one after the other where its door is
    /// narrow: its own player's wish, or the container's player's.
    LetOut {
        units: Vec<EntityId>,
        container: EntityId,
    },
    /// Armed units fire at the spot `at` until told otherwise, whoever stands there: Zero Hour's
    /// force-attack on the ground.
    AttackGround {
        units: Vec<EntityId>,
        at: Vec2,
    },
    /// Armed units attack `target`, a unit or building of their own side's: Zero Hour's force-attack.
    ForceAttack {
        units: Vec<EntityId>,
        target: EntityId,
    },
    /// `units` get away from each other, outward from their middle (`World::scatter`).
    Scatter {
        units: Vec<EntityId>,
    },
    /// Whether the player's units go after who hits one of them (`crate::avenge`); they do until told
    /// otherwise.
    Retaliate {
        on: bool,
    },
    /// From now on, units that `producer` (a building that trains units) finishes walk to
    /// `at` (OpenRA's `SetRallyPoint`); collectors from a supply center still go gathering.
    SetRally {
        producer: EntityId,
        at: Vec2,
    },
    /// Units whose ability `slot` (`Def::abilities`) is ready use it: one used where they stand at once, one aimed at an
    /// enemy (`aim`) once they have walked within its reach. An aim that doesn't fit the
    /// ability is refused.
    Ability {
        units: Vec<EntityId>,
        slot: u8,
        aim: Aim,
    },
    /// Armed units fire at bridge `bridge` (`MapDef::bridges` index) until it falls: Zero
    /// Hour's force-attack on a bridge, open to every player.
    AttackBridge {
        units: Vec<EntityId>,
        bridge: u16,
    },
    /// `units` stay where they stand and fire only at what comes within reach, until told
    /// otherwise. A plane, which can't, stops.
    Hold {
        units: Vec<EntityId>,
    },
    /// `units` guard `what`, a spot or a unit or building on their side (never `Aim::Here`):
    /// they fight whoever comes near it, don't chase far, and go back to it. Planes circle there,
    /// and come back to it each time they have been filled up.
    Guard {
        units: Vec<EntityId>,
        what: Aim,
    },
    /// The same against aircraft alone, for those who can (`Def::guards_air`).
    GuardAir {
        units: Vec<EntityId>,
        what: Aim,
    },
    /// The order in the box (`CommandKind::queues`) once those given before it are done; right
    /// away for units with nothing to finish. A building is paid for and its foundation laid now.
    Queue(Box<CommandKind>),
    /// The order in the box, to go somewhere (`CommandKind::goes`), to the ground under the bridge that is
    /// there and not onto its deck.
    Under(Box<CommandKind>),
    /// Constructors walk to an end of bridge `bridge` and repair it, as Zero Hour's dozers and
    /// workers repair a bridge at its towers.
    RepairBridge {
        units: Vec<EntityId>,
        bridge: u16,
    },
}

impl CommandKind {
    /// Whether it sends units to a place on the map, or has them fire there (`Under`).
    pub fn goes(&self) -> bool {
        matches!(
            self,
            CommandKind::Move { .. }
                | CommandKind::AttackMove { .. }
                | CommandKind::AttackGround { .. }
                | CommandKind::Guard { what: Aim::Point(_), .. }
                | CommandKind::GuardAir { what: Aim::Point(_), .. }
        )
    }

    /// Whether it can wait for a unit's earlier orders (`Queue`): it tells units where to go
    /// or what to do there.
    pub fn queues(&self) -> bool {
        if let CommandKind::Under(k) = self {
            return k.queues();
        }
        matches!(
            self,
            CommandKind::Move { .. }
                | CommandKind::Gather { .. }
                | CommandKind::Build { .. }
                | CommandKind::Construct { .. }
                | CommandKind::Repair { .. }
                | CommandKind::Attack { .. }
                | CommandKind::AttackMove { .. }
                | CommandKind::Garrison { .. }
                | CommandKind::AttackBridge { .. }
                | CommandKind::RepairBridge { .. }
                | CommandKind::Hold { .. }
                | CommandKind::Guard { .. }
                | CommandKind::GuardAir { .. }
                | CommandKind::AttackGround { .. }
        )
    }

    /// The units it orders about, for those that wait in line (`queues`).
    pub(crate) fn units_mut(&mut self) -> Option<&mut Vec<EntityId>> {
        match self {
            CommandKind::Move { units, .. }
            | CommandKind::Gather { units, .. }
            | CommandKind::Construct { units, .. }
            | CommandKind::Repair { units, .. }
            | CommandKind::Attack { units, .. }
            | CommandKind::AttackMove { units, .. }
            | CommandKind::March { units, .. }
            | CommandKind::Garrison { units, .. }
            | CommandKind::AttackBridge { units, .. }
            | CommandKind::RepairBridge { units, .. }
            | CommandKind::Hold { units }
            | CommandKind::Guard { units, .. }
            | CommandKind::GuardAir { units, .. }
            | CommandKind::AttackGround { units, .. } => Some(units),
            CommandKind::Under(k) => k.units_mut(),
            _ => None,
        }
    }
}

/// Why a command was ignored. Rejections are deterministic and do not change state.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Reject {
    NotOwner,
    NoSuchEntity,
    CannotBuild,
    CannotProduce,
    InsufficientFunds,
    /// Something is in the way of a building, or the ground is none to build on.
    InvalidPlacement,
    /// The player doesn't see the spot a building is to stand on.
    OutOfSight,
    /// The ground there is too uneven for a building.
    TooSteep,
    /// The constructor can't get to the spot.
    NoWayThere,
    NotAConstructor,
    /// The units can't fire, or the target is not an enemy.
    CannotAttack,
    /// The collector has no supply center to bring anything to.
    NoDepot,
    QueueFull,
    /// None of the units can deploy.
    CannotDeploy,
    /// None of the units has an ability ready in that slot.
    AbilityNotReady,
    /// The player already has the one of it they may have (`Def::unique`), standing or in
    /// training.
    LimitReached,
    /// The player has no power in that slot, or it is still recharging.
    PowerNotReady,
    /// The point is unexplored (except for a recon), off the map, or (for an ambush) not open
    /// ground.
    InvalidTarget,
    /// The upgrade is already researched, or queued somewhere.
    AlreadyResearched,
    /// No unit can go in: none is infantry, the container is full, an enemy's, or holds none.
    CannotGarrison,
    /// Nothing to mend: the building is whole, or trains none of the damaged units.
    CannotRepair,
    /// The building can't be sold: unfinished, a civilian one, or a bunker.
    CannotSell,
    /// Every stand of the airfield has its plane, or one on order.
    NoStand,
    /// The player has none of the buildings it needs first (`Def::needs`).
    NeedsBuilding,
    /// It takes a science the player hasn't bought (`Def::science`), or one they can't buy yet:
    /// another side's, above their rank, or after one they lack.
    Locked,
    /// No general's point left to spend.
    NoPoint,
}

/// What a unit ability is aimed at (`AbilityKind::aim`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Aim {
    /// Nothing: used where the unit stands.
    Here,
    Unit(EntityId),
    Point(Vec2),
}
