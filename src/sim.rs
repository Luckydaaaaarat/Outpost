//! Core simulation: units, weapons, bullets, gore, explosions. No rendering in here.
use crate::map::*;
use crate::math::*;

pub const MAX_DECALS: usize = 5000;
pub const MAX_PARTS: usize = 3500;
pub const MAX_GIBS: usize = 600;
pub const MAX_CORPSES: usize = 500;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Team {
    Squad,
    Hostile,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Soldier,
    Cop,
    Grunt,
    Agent,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum WKind {
    Fists,
    Knife,
    Machete,
    Baton,
    Pistol,
    Smg,
    Rifle,
    Shotgun,
}

pub struct WStats {
    pub name: &'static str,
    pub melee: bool,
    pub dmg: f32,
    pub interval: f32,
    pub spread: f32,
    pub range: f32,
    pub mag: i32,
    pub reserve_mags: i32,
    pub speed: f32,
    pub pellets: i32,
    pub reload: f32,
    pub noise: f32,
    pub knock: f32,
    pub rmin: f32,
    pub rmax: f32,
    pub burst: (i32, i32),
}

impl WKind {
    pub fn stats(self) -> WStats {
        let base = WStats {
            name: "",
            melee: false,
            dmg: 0.0,
            interval: 0.4,
            spread: 0.05,
            range: 600.0,
            mag: 0,
            reserve_mags: 0,
            speed: 1000.0,
            pellets: 1,
            reload: 1.5,
            noise: 600.0,
            knock: 40.0,
            rmin: 0.0,
            rmax: 0.0,
            burst: (1, 1),
        };
        match self {
            WKind::Fists => WStats { name: "Fists", melee: true, dmg: 9.0, interval: 0.42, range: 30.0, knock: 70.0, ..base },
            WKind::Knife => WStats { name: "Knife", melee: true, dmg: 21.0, interval: 0.36, range: 34.0, knock: 45.0, ..base },
            WKind::Machete => WStats { name: "Machete", melee: true, dmg: 40.0, interval: 0.62, range: 48.0, knock: 150.0, ..base },
            WKind::Baton => WStats { name: "Baton", melee: true, dmg: 24.0, interval: 0.5, range: 44.0, knock: 230.0, ..base },
            WKind::Pistol => WStats {
                name: "Pistol", dmg: 20.0, interval: 0.3, spread: 0.05, range: 620.0, mag: 12, reserve_mags: 3,
                speed: 1000.0, reload: 1.3, noise: 650.0, knock: 55.0, rmin: 110.0, rmax: 330.0, burst: (1, 3), ..base
            },
            WKind::Smg => WStats {
                name: "SMG", dmg: 11.0, interval: 0.075, spread: 0.095, range: 520.0, mag: 30, reserve_mags: 3,
                speed: 950.0, reload: 1.7, noise: 720.0, knock: 30.0, rmin: 90.0, rmax: 290.0, burst: (5, 10), ..base
            },
            WKind::Rifle => WStats {
                name: "Rifle", dmg: 27.0, interval: 0.115, spread: 0.035, range: 820.0, mag: 30, reserve_mags: 3,
                speed: 1250.0, reload: 2.0, noise: 920.0, knock: 70.0, rmin: 200.0, rmax: 520.0, burst: (3, 5), ..base
            },
            WKind::Shotgun => WStats {
                name: "Shotgun", dmg: 11.5, interval: 0.85, spread: 0.17, range: 340.0, mag: 6, reserve_mags: 3,
                speed: 900.0, pellets: 8, reload: 2.4, noise: 880.0, knock: 38.0, rmin: 40.0, rmax: 190.0, burst: (1, 1), ..base
            },
        }
    }
    pub fn score(self) -> f32 {
        match self {
            WKind::Fists => 0.0,
            WKind::Knife => 1.0,
            WKind::Baton => 1.5,
            WKind::Machete => 2.6,
            WKind::Pistol => 3.0,
            WKind::Smg => 4.0,
            WKind::Shotgun => 4.5,
            WKind::Rifle => 5.0,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Weapon {
    pub kind: WKind,
    pub ammo: i32,
    pub reserve: i32,
}

impl Weapon {
    pub fn new(kind: WKind) -> Weapon {
        let s = kind.stats();
        Weapon { kind, ammo: s.mag, reserve: s.mag * s.reserve_mags }
    }
    pub fn with_mags(kind: WKind, mags: i32) -> Weapon {
        let s = kind.stats();
        Weapon { kind, ammo: s.mag, reserve: s.mag * mags }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum AiState {
    Idle,
    Patrol,
    Investigate,
    Advance,
    Engage,
    Cover,
    Flank,
    Loot,
    Melee,
}

impl AiState {
    pub fn name(self) -> &'static str {
        match self {
            AiState::Idle => "idle",
            AiState::Patrol => "patrol",
            AiState::Investigate => "investigating",
            AiState::Advance => "clearing",
            AiState::Engage => "engaging",
            AiState::Cover => "taking cover",
            AiState::Flank => "flanking",
            AiState::Loot => "grabbing weapon",
            AiState::Melee => "melee",
        }
    }
}

#[derive(Clone)]
pub struct Unit {
    pub id: usize,
    pub name: String,
    pub kind: Kind,
    pub team: Team,
    pub pos: V2,
    pub mv: V2,
    pub kb: V2,
    pub vel: V2,
    pub want_vel: V2,
    pub ang: f32,
    pub want_ang: f32,
    pub radius: f32,
    pub hp: f32,
    pub max_hp: f32,
    pub speed: f32,
    pub iq: f32,
    pub shield: bool,
    pub gun: Option<Weapon>,
    pub melee: Weapon,
    pub alive: bool,
    // combat timers
    pub cd: f32,
    pub reload_t: f32,
    pub swing_t: f32,
    pub swing_vis: f32,
    pub swing_kind: WKind,
    pub flash: f32,
    pub hit_flash: f32,
    pub stun: f32,
    pub bleed: f32,
    pub dmg_recent: f32,
    pub burst: i32,
    pub kills: u32,
    // ai
    pub state: AiState,
    pub react_t: f32,
    pub target: Option<usize>,
    pub seen_t: f32,
    pub last_seen: Option<V2>,
    pub last_seen_t: f32,
    pub alert: bool,
    pub path: Vec<V2>,
    pub path_goal: V2,
    pub repath_t: f32,
    pub hide_t: f32,
    pub fire_t: f32,
    pub cover: Option<V2>,
    pub flank: Option<V2>,
    pub flank_t: f32,
    pub flank_wait: f32,
    pub engage_t: f32,
    pub strafe: f32,
    pub strafe_t: f32,
    pub wp: Option<usize>,
    pub cur_room: Option<usize>,
    pub patrol: bool,
    pub patrol_wait: f32,
    pub home: V2,
    pub look_t: f32,
    pub barrel_target: Option<V2>,
    pub barrel_t: f32,
    pub stuck_t: f32,
    pub last_pos: V2,
    pub anim: f32,
    pub loot: Option<usize>,
    pub idle_t: f32,
    pub alert_t: f32,
    pub goal: Option<V2>,
}

#[derive(Clone, Copy)]
pub struct Bullet {
    pub pos: V2,
    pub prev: V2,
    pub vel: V2,
    pub dmg: f32,
    pub owner: usize,
    pub dist: f32,
    pub range: f32,
    pub knock: f32,
    pub pellet: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum PKind {
    Blood,
    Spark,
    Smoke,
    Fire,
    Wood,
    Casing,
}

#[derive(Clone, Copy)]
pub struct Particle {
    pub pos: V2,
    pub vel: V2,
    pub life: f32,
    pub max_life: f32,
    pub size: f32,
    pub kind: PKind,
    pub rot: f32,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum DKind {
    Blood,
    Scorch,
    Hole,
    Streak,
}

#[derive(Clone, Copy)]
pub struct Decal {
    pub pos: V2,
    pub r: f32,
    pub kind: DKind,
    pub rot: f32,
    pub shade: f32,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum GibKind {
    Head(Kind),
    Arm,
    Leg,
    Torso,
    Meat,
}

#[derive(Clone, Copy)]
pub struct Gib {
    pub pos: V2,
    pub vel: V2,
    pub ang: f32,
    pub spin: f32,
    pub kind: GibKind,
    pub rest: bool,
    pub size: f32,
}

#[derive(Clone, Copy)]
pub struct Corpse {
    pub pos: V2,
    pub ang: f32,
    pub kind: Kind,
    pub headless: bool,
    pub pool_t: f32,
}

#[derive(Clone, Copy)]
pub struct Item {
    pub pos: V2,
    pub weapon: Weapon,
    pub taken: bool,
    pub spin: f32,
}

#[derive(Clone, Copy)]
pub struct Blast {
    pub pos: V2,
    pub t: f32,
    pub r: f32,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DK {
    Bullet,
    Melee,
    Blast,
    Bleed,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Outcome {
    Running,
    Victory,
    Defeat,
}

#[derive(Clone, Default)]
pub struct Stats {
    pub squad_start: usize,
    pub hostile_start: usize,
    pub squad_lost: usize,
    pub hostile_killed: usize,
    pub shots: u32,
    pub teamkills: u32,
    pub gibbed: u32,
}

pub struct LogLine {
    pub text: String,
    pub t: f32,
    pub team: Team,
}

#[derive(Clone)]
pub struct Setup {
    pub soldiers: usize,
    pub cops: usize,
    pub soldier_kit: usize,
    pub cop_kit: usize,
    pub enemies: usize,
    pub mix: u8, // 0 grunts, 1 mixed, 2 agent-heavy
    pub rooms: usize,
    pub clutter: u8,
    pub seed: u64,
}

impl Default for Setup {
    fn default() -> Setup {
        Setup { soldiers: 3, cops: 1, soldier_kit: 0, cop_kit: 0, enemies: 14, mix: 1, rooms: 6, clutter: 1, seed: 1 }
    }
}

pub const SOLDIER_KITS: [&str; 5] = ["Rifle", "SMG", "Shotgun", "Pistol", "Machete"];
pub const COP_KITS: [&str; 4] = ["Pistol", "Shotgun", "SMG", "Baton"];
pub const MIX_NAMES: [&str; 3] = ["Grunts", "Grunts + Agents", "Mostly Agents"];
pub const CLUTTER_NAMES: [&str; 3] = ["Low", "Medium", "High"];

pub struct World {
    pub map: Map,
    pub units: Vec<Unit>,
    pub bullets: Vec<Bullet>,
    pub parts: Vec<Particle>,
    pub gibs: Vec<Gib>,
    pub decals: Vec<Decal>,
    pub corpses: Vec<Corpse>,
    pub items: Vec<Item>,
    pub blasts: Vec<Blast>,
    pub rng: Rng,
    pub time: f32,
    pub wp_visited: Vec<bool>,
    pub seen: Vec<bool>,
    pub wp_claim: Vec<(usize, f32)>,
    pub shake: f32,
    pub log: Vec<LogLine>,
    pub outcome: Outcome,
    pub end_time: f32,
    pub stats: Stats,
    pub path_budget: i32,
    sweep_t: f32,
    reset_t: f32,
    pub setup: Setup,
}

impl World {
    pub fn new(s: &Setup) -> World {
        let map = Map::generate(&GenParams { rooms: s.rooms, clutter: s.clutter, seed: s.seed });
        let nwp = map.waypoints.len();
        let mut w = World {
            map,
            units: Vec::new(),
            bullets: Vec::new(),
            parts: Vec::new(),
            gibs: Vec::new(),
            decals: Vec::new(),
            corpses: Vec::new(),
            items: Vec::new(),
            blasts: Vec::new(),
            rng: Rng::new(s.seed ^ 0xABCDEF),
            time: 0.0,
            wp_visited: vec![false; nwp],
            seen: Vec::new(),
            wp_claim: vec![(0, 0.0); nwp],
            shake: 0.0,
            log: Vec::new(),
            outcome: Outcome::Running,
            end_time: 0.0,
            stats: Stats::default(),
            path_budget: 0,
            sweep_t: 0.0,
            reset_t: 0.0,
            setup: s.clone(),
        };
        w.seen = vec![false; (w.map.w * w.map.h) as usize];
        w.populate(s);
        w
    }

    fn populate(&mut self, s: &Setup) {
        // squad in the yard, in front of the entrance
        let (sx0, sy0, sx1, sy1) = self.map.spawn;
        let total = s.soldiers + s.cops;
        let mut slots = Vec::new();
        for y in sy0..=sy1 {
            for x in sx0..=sx1 {
                slots.push(self.map.tile_center((x, y)));
            }
        }
        // cops in front (rightmost column), soldiers behind them
        slots.sort_by(|a, b| b.x.partial_cmp(&a.x).unwrap().then(
            (a.y - (sy0 + sy1) as f32 * 0.5 * TS - TS * 0.5).abs().partial_cmp(&(b.y - (sy0 + sy1) as f32 * 0.5 * TS - TS * 0.5).abs()).unwrap()));
        let mut k = 0;
        for _ in 0..s.cops {
            if k < slots.len() {
                let p = slots[k];
                k += 1;
                self.spawn_unit(Kind::Cop, Team::Squad, p, s.cop_kit);
            }
        }
        for _ in 0..s.soldiers {
            if k < slots.len() {
                let p = slots[k];
                k += 1;
                self.spawn_unit(Kind::Soldier, Team::Squad, p, s.soldier_kit);
            }
        }
        let _ = total;
        for u in self.units.iter_mut() {
            u.ang = 0.0;
            u.want_ang = 0.0;
        }

        // enemies: spread through the building, with a few sentries in the yard
        let nrooms = self.map.rooms.len();
        let mut placed = 0;
        let sentries = if s.enemies >= 6 { (s.enemies / 8).min(4) } else { 0 };
        let bx_first = self.map.rooms.iter().map(|r| r.x0).min().unwrap_or(10);
        for _ in 0..sentries {
            for _ in 0..40 {
                let tx = self.rng.irange(sx1 + 6, (bx_first - 2).max(sx1 + 7));
                let ty = self.rng.irange(2, self.map.h - 3);
                if self.map.tile(tx, ty) == Tile::Yard && self.map.walkable_tile(tx, ty) {
                    let p = self.map.tile_center((tx, ty));
                    if self.too_close(p, 40.0) {
                        continue;
                    }
                    self.spawn_enemy(p);
                    placed += 1;
                    break;
                }
            }
        }
        let mut guard = 0;
        while placed < s.enemies && guard < 5000 {
            guard += 1;
            let mut r = self.rng.below(nrooms);
            // the entry room is less crowded
            if self.map.rooms[r].cell.0 == 0 && nrooms > 1 && self.rng.chance(0.55) {
                r = self.rng.below(nrooms);
            }
            if let Some(p) = self.map.random_in_room(r, &mut self.rng) {
                if self.too_close(p, 36.0) {
                    continue;
                }
                self.spawn_enemy(p);
                placed += 1;
            }
        }
        // loose weapons lying around
        let loot_n = nrooms + 1;
        for _ in 0..loot_n {
            let r = self.rng.below(nrooms);
            if let Some(p) = self.map.random_in_room(r, &mut self.rng) {
                let kinds = [WKind::Pistol, WKind::Smg, WKind::Shotgun, WKind::Rifle, WKind::Machete, WKind::Knife, WKind::Baton];
                let k = kinds[self.rng.below(kinds.len())];
                let wp = if k.stats().melee { Weapon::new(k) } else { Weapon::with_mags(k, 2) };
                self.items.push(Item { pos: p, weapon: wp, taken: false, spin: self.rng.range(0.0, 6.28) });
            }
        }
        self.stats.squad_start = self.units.iter().filter(|u| u.team == Team::Squad).count();
        self.stats.hostile_start = self.units.iter().filter(|u| u.team == Team::Hostile).count();
    }

    fn too_close(&self, p: V2, d: f32) -> bool {
        self.units.iter().any(|u| u.pos.dist(p) < d)
    }

    fn spawn_enemy(&mut self, p: V2) {
        let agent_p = match self.setup.mix {
            0 => 0.0,
            1 => 0.3,
            _ => 0.7,
        };
        let kind = if self.rng.chance(agent_p) { Kind::Agent } else { Kind::Grunt };
        self.spawn_unit(kind, Team::Hostile, p, 0);
    }

    pub fn spawn_unit(&mut self, kind: Kind, team: Team, pos: V2, kit: usize) -> usize {
        let id = self.units.len();
        let r = &mut self.rng;
        let (hp, speed, iq, radius, shield) = match kind {
            Kind::Soldier => (100.0, 128.0, 0.85, 11.0, false),
            Kind::Cop => (125.0, 102.0, 0.72, 12.0, true),
            Kind::Grunt => (55.0, 118.0 + r.range(-8.0, 12.0), 0.33, 11.0, false),
            Kind::Agent => (85.0, 136.0, 0.58, 11.0, false),
        };
        let iq = (iq + r.range(-0.04, 0.04)).clamp(0.05, 0.99);
        let (gun, melee): (Option<Weapon>, Weapon) = match kind {
            Kind::Soldier => match kit {
                0 => (Some(Weapon::new(WKind::Rifle)), Weapon::new(WKind::Knife)),
                1 => (Some(Weapon::new(WKind::Smg)), Weapon::new(WKind::Knife)),
                2 => (Some(Weapon::new(WKind::Shotgun)), Weapon::new(WKind::Knife)),
                3 => (Some(Weapon::new(WKind::Pistol)), Weapon::new(WKind::Knife)),
                _ => (None, Weapon::new(WKind::Machete)),
            },
            Kind::Cop => match kit {
                0 => (Some(Weapon::new(WKind::Pistol)), Weapon::new(WKind::Baton)),
                1 => (Some(Weapon::new(WKind::Shotgun)), Weapon::new(WKind::Baton)),
                2 => (Some(Weapon::new(WKind::Smg)), Weapon::new(WKind::Baton)),
                _ => (None, Weapon::new(WKind::Baton)),
            },
            Kind::Grunt => {
                let f = r.f();
                let mags = r.irange(0, 2);
                if f < 0.14 {
                    (None, Weapon::new(WKind::Fists))
                } else if f < 0.24 {
                    (None, Weapon::new(WKind::Knife))
                } else if f < 0.38 {
                    (None, Weapon::new(WKind::Machete))
                } else if f < 0.62 {
                    (Some(Weapon::with_mags(WKind::Pistol, mags)), Weapon::new(WKind::Fists))
                } else if f < 0.74 {
                    (Some(Weapon::with_mags(WKind::Smg, mags)), Weapon::new(WKind::Fists))
                } else if f < 0.88 {
                    (Some(Weapon::with_mags(WKind::Shotgun, mags)), Weapon::new(WKind::Fists))
                } else {
                    (Some(Weapon::with_mags(WKind::Rifle, mags)), Weapon::new(WKind::Fists))
                }
            }
            Kind::Agent => {
                let f = r.f();
                let melee = if r.chance(0.4) { Weapon::new(WKind::Knife) } else { Weapon::new(WKind::Fists) };
                let g = if f < 0.5 {
                    WKind::Pistol
                } else if f < 0.8 {
                    WKind::Smg
                } else if f < 0.92 {
                    WKind::Shotgun
                } else {
                    WKind::Rifle
                };
                (Some(Weapon::with_mags(g, 2)), melee)
            }
        };
        let label = match kind {
            Kind::Soldier => "SOLDIER",
            Kind::Cop => "RIOT COP",
            Kind::Grunt => "GRUNT",
            Kind::Agent => "AGENT",
        };
        let count = self.units.iter().filter(|u| u.kind == kind && u.team == team).count() + 1;
        let patrol = match kind {
            Kind::Agent => self.rng.chance(0.7),
            Kind::Grunt => self.rng.chance(0.2),
            _ => false,
        };
        let ang = if team == Team::Squad { 0.0 } else { self.rng.range(0.0, 6.28) };
        let u = Unit {
            id,
            name: format!("{} {}", label, count),
            kind,
            team,
            pos,
            mv: V2::ZERO,
            kb: V2::ZERO,
            vel: V2::ZERO,
            want_vel: V2::ZERO,
            ang,
            want_ang: ang,
            radius,
            hp,
            max_hp: hp,
            speed,
            iq,
            shield,
            gun,
            melee,
            alive: true,
            cd: 0.0,
            reload_t: 0.0,
            swing_t: 0.0,
            swing_vis: 0.0,
            swing_kind: WKind::Fists,
            flash: 0.0,
            hit_flash: 0.0,
            stun: 0.0,
            bleed: 0.0,
            dmg_recent: 0.0,
            burst: 0,
            kills: 0,
            state: AiState::Idle,
            react_t: 0.0,
            target: None,
            seen_t: 99.0,
            last_seen: None,
            last_seen_t: 0.0,
            alert: false,
            path: Vec::new(),
            path_goal: pos,
            repath_t: 0.0,
            hide_t: 0.0,
            fire_t: self.rng.range(1.5, 3.0),
            cover: None,
            flank: None,
            flank_t: 0.0,
            flank_wait: self.rng.range(4.0, 8.0),
            engage_t: 0.0,
            strafe: 1.0,
            strafe_t: 0.0,
            wp: None,
            cur_room: None,
            patrol,
            patrol_wait: self.rng.range(0.0, 3.0),
            home: pos,
            look_t: 0.0,
            barrel_target: None,
            barrel_t: 0.0,
            stuck_t: 0.0,
            last_pos: pos,
            anim: self.rng.range(0.0, 6.0),
            loot: None,
            idle_t: self.rng.range(0.0, 3.0),
            alert_t: 0.0,
            goal: None,
        };
        self.units.push(u);
        id
    }

    // ------------------------------------------------------------------ update

    pub fn update(&mut self, dt: f32) {
        self.time += dt;
        self.path_budget = 10;
        let n = self.units.len();
        // rotate processing order a little so nobody always gets the path budget first
        let off = (self.time * 7.0) as usize % n.max(1);
        for k in 0..n {
            let i = (k + off) % n;
            if !self.units[i].alive {
                continue;
            }
            self.tick_unit(i, dt);
            if self.units[i].alive {
                self.ai_update(i, dt);
            }
        }
        self.move_units(dt);
        self.update_bullets(dt);
        self.update_fx(dt);
        self.sweep_waypoints(dt);
        self.update_outcome();
        let t = self.time;
        self.log.retain(|l| t - l.t < 9.0);
        if self.log.len() > 9 {
            let extra = self.log.len() - 9;
            self.log.drain(0..extra);
        }
    }

    fn tick_unit(&mut self, i: usize, dt: f32) {
        let mut finish_reload = false;
        let mut swing_now = false;
        let mut bleed_dmg = 0.0;
        let mut drip = false;
        {
            let u = &mut self.units[i];
            u.cd = (u.cd - dt).max(0.0);
            u.flash = (u.flash - dt).max(0.0);
            u.hit_flash = (u.hit_flash - dt).max(0.0);
            u.stun = (u.stun - dt).max(0.0);
            u.swing_vis = (u.swing_vis - dt).max(0.0);
            u.repath_t -= dt;
            u.dmg_recent *= (-1.6 * dt).exp();
            if u.reload_t > 0.0 {
                u.reload_t -= dt;
                if u.reload_t <= 0.0 {
                    finish_reload = true;
                }
            }
            if u.swing_t > 0.0 {
                u.swing_t -= dt;
                if u.swing_t <= 0.0 {
                    swing_now = true;
                }
            }
            if u.bleed > 0.25 {
                bleed_dmg = u.bleed * dt;
                u.bleed -= 0.1 * dt;
                drip = true;
            }
            // turning
            let turn = (5.0 + u.iq * 8.0) * dt;
            let d = angle_diff(u.want_ang, u.ang);
            u.ang += d.clamp(-turn, turn);
        }
        if finish_reload {
            if let Some(g) = self.units[i].gun.as_mut() {
                let need = g.kind.stats().mag - g.ammo;
                let take = need.min(g.reserve);
                g.ammo += take;
                g.reserve -= take;
            }
        }
        if swing_now {
            self.resolve_swing(i);
        }
        if bleed_dmg > 0.0 && self.units[i].alive {
            self.units[i].hp -= bleed_dmg;
            if drip && self.rng.chance(dt * 5.0) {
                let p = self.units[i].pos + self.rng.dir() * 6.0;
                self.add_decal(p, self.rng.range(2.0, 4.5), DKind::Blood);
            }
            if self.units[i].hp <= 0.0 {
                self.kill_unit(i, 0.0, V2::ZERO, None, DK::Bleed, false);
            }
        }
    }

    fn move_units(&mut self, dt: f32) {
        let n = self.units.len();
        for i in 0..n {
            if !self.units[i].alive {
                continue;
            }
            let (pos, r) = (self.units[i].pos, self.units[i].radius);
            let mut u_mv;
            let mut kb;
            {
                let u = &mut self.units[i];
                let want = if u.stun > 0.0 { V2::ZERO } else { u.want_vel };
                let k = 1.0 - (-14.0 * dt).exp();
                u.mv = u.mv.lerp(want, k);
                u.kb *= (-7.0 * dt).exp();
                u_mv = u.mv;
                kb = u.kb;
            }
            let total = u_mv + kb;
            let mut np = pos;
            let tx = v2(pos.x + total.x * dt, pos.y);
            if !self.map.circle_blocked(tx, r) {
                np = tx;
            } else {
                kb.x = 0.0;
                u_mv.x = 0.0;
            }
            let ty = v2(np.x, pos.y + total.y * dt);
            if !self.map.circle_blocked(ty, r) {
                np = ty;
            } else {
                kb.y = 0.0;
                u_mv.y = 0.0;
            }
            let u = &mut self.units[i];
            u.vel = if dt > 0.0 { (np - pos) * (1.0 / dt) } else { V2::ZERO };
            u.pos = np;
            u.kb = kb;
            let sp = u.mv.len();
            u.anim += sp * dt * 0.09;
        }
        // soft separation between living units
        for i in 0..n {
            if !self.units[i].alive {
                continue;
            }
            for j in (i + 1)..n {
                if !self.units[j].alive {
                    continue;
                }
                let d = self.units[j].pos - self.units[i].pos;
                let l2 = d.len2();
                let rr = self.units[i].radius + self.units[j].radius;
                if l2 < rr * rr && l2 > 1e-4 {
                    let l = l2.sqrt();
                    let push = d * (1.0 / l) * ((rr - l) * 0.5);
                    let pi = self.units[i].pos - push;
                    let pj = self.units[j].pos + push;
                    let ri = self.units[i].radius;
                    let rj = self.units[j].radius;
                    if !self.map.circle_blocked(pi, ri) {
                        self.units[i].pos = pi;
                    }
                    if !self.map.circle_blocked(pj, rj) {
                        self.units[j].pos = pj;
                    }
                }
            }
        }
    }

    // ------------------------------------------------------------------ weapons

    pub fn start_reload(&mut self, i: usize) {
        let iq = self.units[i].iq;
        let u = &mut self.units[i];
        if u.reload_t > 0.0 {
            return;
        }
        if let Some(g) = u.gun {
            let s = g.kind.stats();
            if g.ammo < s.mag && g.reserve > 0 {
                u.reload_t = s.reload * (1.25 - 0.35 * iq);
            }
        }
    }

    /// Fire the gun at an aim point. Returns true if a shot was fired.
    pub fn try_fire(&mut self, i: usize, aim: V2) -> bool {
        let (can, kind, pos, ang, iq, moving) = {
            let u = &self.units[i];
            match u.gun {
                Some(g) => (
                    u.cd <= 0.0 && u.reload_t <= 0.0 && g.ammo > 0 && u.stun <= 0.0 && u.swing_t <= 0.0,
                    g.kind,
                    u.pos,
                    u.ang,
                    u.iq,
                    (u.mv.len() / u.speed.max(1.0)).min(1.0),
                ),
                None => (false, WKind::Fists, u.pos, u.ang, u.iq, 0.0),
            }
        };
        if !can {
            return false;
        }
        let s = kind.stats();
        let _ = aim;
        let dirv = V2::from_angle(ang);
        let muzzle = pos + dirv * (self.units[i].radius + 10.0);
        // don't shoot through a wall that the muzzle is poking into
        let mtile = self.map.tile_of(muzzle);
        let muzzle = if self.map.tile(mtile.0, mtile.1) == Tile::Wall { pos } else { muzzle };
        let skill = 1.85 - iq * 1.25;
        let spread = s.spread * skill * (1.0 + moving * 0.7);
        for _ in 0..s.pellets {
            let a = ang + (self.rng.f() + self.rng.f() - 1.0) * spread;
            let v = V2::from_angle(a);
            let sp = s.speed * self.rng.range(0.94, 1.06);
            self.bullets.push(Bullet {
                pos: muzzle,
                prev: muzzle,
                vel: v * sp,
                dmg: s.dmg,
                owner: i,
                dist: 0.0,
                range: s.range,
                knock: s.knock,
                pellet: s.pellets > 1,
            });
        }
        {
            let u = &mut self.units[i];
            if let Some(g) = u.gun.as_mut() {
                g.ammo -= 1;
            }
            u.flash = 0.07;
            u.kb -= dirv * (s.knock * 0.25 + 6.0);
            u.cd = s.interval * self.rng.range(0.92, 1.12);
        }
        // burst discipline
        {
            let (lo, hi) = s.burst;
            let u = &mut self.units[i];
            if u.burst <= 0 {
                u.burst = lo + (self.rng.f() * (hi - lo + 1) as f32) as i32;
            }
            u.burst -= 1;
            if u.burst <= 0 && hi > 1 {
                let pause = 0.18 + (1.0 - iq) * 0.5 + self.rng.f() * 0.25;
                self.units[i].cd += pause;
            }
        }
        self.stats.shots += 1;
        // muzzle flash sparks and a shell casing
        let side = dirv.perp();
        self.spawn_part(muzzle, dirv * 120.0 + self.rng.dir() * 60.0, 0.07, 3.0, PKind::Spark);
        let cvel = side * self.rng.range(40.0, 90.0) + self.rng.dir() * 20.0;
        self.spawn_part(pos + side * 4.0, cvel, 0.9, 1.6, PKind::Casing);
        let team = self.units[i].team;
        self.make_noise(pos, s.noise, team);
        true
    }

    pub fn start_melee(&mut self, i: usize) -> bool {
        let u = &mut self.units[i];
        if u.cd > 0.0 || u.swing_t > 0.0 || u.stun > 0.0 {
            return false;
        }
        let s = u.melee.kind.stats();
        u.swing_t = 0.13;
        u.swing_vis = 0.28;
        u.swing_kind = u.melee.kind;
        u.cd = s.interval * self.rng.range(0.95, 1.15);
        true
    }

    fn resolve_swing(&mut self, i: usize) {
        let (pos, ang, team, kind) = {
            let u = &self.units[i];
            (u.pos, u.ang, u.team, u.swing_kind)
        };
        let s = kind.stats();
        let fwd = V2::from_angle(ang);
        let mut hits = Vec::new();
        for (j, e) in self.units.iter().enumerate() {
            if j == i || !e.alive || e.team == team {
                continue;
            }
            let d = e.pos - pos;
            let l = d.len();
            if l < s.range + e.radius + 4.0 && (l < 14.0 || angle_diff(d.angle(), ang).abs() < 1.15) {
                hits.push(j);
            }
        }
        for j in hits {
            let e_pos = self.units[j].pos;
            let dir = (e_pos - pos).norm();
            let dir = if dir.len2() < 0.1 { fwd } else { dir };
            let dmg = s.dmg * self.rng.range(0.85, 1.2);
            let hitp = e_pos - dir * self.units[j].radius * 0.6;
            self.units[j].kb += dir * s.knock;
            if kind == WKind::Baton {
                self.units[j].stun = self.units[j].stun.max(0.22);
            }
            self.hurt(j, dmg, dir, Some(i), DK::Melee, false, hitp);
        }
    }

    /// Gunfire and explosions alert nearby enemies of the source's team.
    pub fn make_noise(&mut self, pos: V2, radius: f32, src_team: Team) {
        let n = self.units.len();
        for j in 0..n {
            let (alive, team, p) = {
                let u = &self.units[j];
                (u.alive, u.team, u.pos)
            };
            if !alive || team == src_team {
                continue;
            }
            let d = p.dist(pos);
            if d > radius {
                continue;
            }
            let heard = if self.map.los(pos, p) { true } else { d < radius * 0.55 };
            if !heard {
                continue;
            }
            let t = self.time;
            let jitter = self.rng.dir() * self.rng.range(0.0, 60.0 * (1.0 - self.units[j].iq * 0.6));
            let u = &mut self.units[j];
            u.alert = true;
            u.alert_t = 0.0;
            if u.seen_t > 1.0 && (u.last_seen.is_none() || t - u.last_seen_t > 1.5) {
                u.last_seen = Some(pos + jitter);
                u.last_seen_t = t;
            }
        }
    }

    // ------------------------------------------------------------------ damage & gore

    pub fn add_decal(&mut self, pos: V2, r: f32, kind: DKind) {
        if self.decals.len() >= MAX_DECALS {
            self.decals.drain(0..600);
        }
        let rot = self.rng.range(0.0, 6.28);
        let shade = self.rng.f();
        self.decals.push(Decal { pos, r, kind, rot, shade });
    }

    pub fn spawn_part(&mut self, pos: V2, vel: V2, life: f32, size: f32, kind: PKind) {
        if self.parts.len() >= MAX_PARTS {
            return;
        }
        let rot = self.rng.range(0.0, 6.28);
        self.parts.push(Particle { pos, vel, life, max_life: life, size, kind, rot });
    }

    pub fn spawn_blood(&mut self, pos: V2, dir: V2, amount: f32) {
        let count = (amount * 0.7).clamp(4.0, 46.0) as i32;
        for _ in 0..count {
            let spread = self.rng.dir() * self.rng.range(0.0, 140.0);
            let v = dir * self.rng.range(60.0, 340.0) + spread;
            let life = self.rng.range(0.25, 0.8);
            let size = self.rng.range(1.4, 3.6);
            self.spawn_part(pos, v, life, size, PKind::Blood);
        }
        let r = (amount * 0.22).clamp(3.0, 14.0);
        let p = pos + dir * self.rng.range(4.0, 14.0);
        self.add_decal(p, r, DKind::Blood);
        if amount > 14.0 {
            let p2 = pos + dir * self.rng.range(14.0, 40.0) + self.rng.dir() * 6.0;
            self.add_decal(p2, r * 0.6, DKind::Streak);
        }
    }

    pub fn hurt(&mut self, v: usize, amount: f32, dir: V2, src: Option<usize>, kind: DK, head: bool, hit: V2) {
        if !self.units[v].alive {
            return;
        }
        let mut amount = amount;
        let mut head = head;
        if self.units[v].shield && kind != DK::Blast && kind != DK::Bleed {
            let front = V2::from_angle(self.units[v].ang);
            if front.dot(-dir) > 0.5 {
                amount *= if kind == DK::Bullet { 0.1 } else { 0.4 };
                head = false;
                for _ in 0..4 {
                    let sv = (-dir + self.rng.dir() * 0.8) * self.rng.range(60.0, 220.0);
                    self.spawn_part(hit, sv, 0.2, 2.0, PKind::Spark);
                }
            }
        }
        let max_hp = self.units[v].max_hp;
        {
            let u = &mut self.units[v];
            u.hp -= amount;
            u.hit_flash = 0.12;
            u.dmg_recent += amount;
            u.alert = true;
        }
        // victims learn roughly where it came from
        if let Some(s) = src {
            let sp = self.units[s].pos;
            let t = self.time;
            let steam = self.units[s].team;
            let u = &mut self.units[v];
            if u.seen_t > 0.6 && steam != u.team {
                u.last_seen = Some(sp);
                u.last_seen_t = t;
            }
        }
        if kind == DK::Bullet || kind == DK::Melee {
            self.spawn_blood(hit, dir, amount);
            if amount >= 12.0 && self.rng.chance(0.35) {
                let b = self.rng.range(1.2, 3.5);
                let u = &mut self.units[v];
                u.bleed = u.bleed.max(b);
            }
        }
        if self.units[v].hp <= 0.0 {
            let over = -self.units[v].hp;
            let _ = max_hp;
            self.kill_unit(v, over, dir, src, kind, head);
        }
    }

    pub fn kill_unit(&mut self, v: usize, overkill: f32, dir: V2, src: Option<usize>, kind: DK, head: bool) {
        if !self.units[v].alive {
            return;
        }
        self.units[v].alive = false;
        let (pos, ukind, team, max_hp, name) = {
            let u = &self.units[v];
            (u.pos, u.kind, u.team, u.max_hp, u.name.clone())
        };
        if team == Team::Squad {
            self.stats.squad_lost += 1;
        } else {
            self.stats.hostile_killed += 1;
        }
        // credit
        let mut text = match (src, kind) {
            (Some(s), DK::Melee) => format!("{} cut down {}", self.units[s].name, name),
            (Some(s), DK::Blast) => format!("{} blew up {}", self.units[s].name, name),
            (Some(s), _) => format!("{} shot {}", self.units[s].name, name),
            (None, DK::Bleed) => format!("{} bled out", name),
            (None, DK::Blast) => format!("{} was blown apart", name),
            (None, _) => format!("{} died", name),
        };
        if let Some(s) = src {
            if s != v {
                if self.units[s].team == team {
                    self.stats.teamkills += 1;
                    text.push_str("  (FRIENDLY FIRE)");
                } else {
                    self.units[s].kills += 1;
                }
            } else {
                text = format!("{} killed themself", name);
            }
        }
        let t = self.time;
        self.log.push(LogLine { text, t, team });

        // drop what they were carrying
        let u = self.units[v].clone();
        let mut drop_pos = pos;
        if let Some(g) = u.gun {
            if g.ammo > 0 || g.reserve > 0 {
                drop_pos = pos + self.rng.dir() * 8.0;
                self.items.push(Item { pos: drop_pos, weapon: g, taken: false, spin: self.rng.range(0.0, 6.28) });
            }
        }
        if matches!(u.melee.kind, WKind::Machete | WKind::Baton) {
            self.items.push(Item { pos: pos + self.rng.dir() * 10.0, weapon: u.melee, taken: false, spin: self.rng.range(0.0, 6.28) });
        }

        let gib = kind == DK::Blast || overkill > max_hp * 0.6 || (kind == DK::Bullet && overkill > max_hp * 0.38);
        let dir = if dir.len2() < 0.01 { self.rng.dir() } else { dir };
        if gib {
            self.stats.gibbed += 1;
            self.spawn_gibs(pos, dir, ukind, if kind == DK::Blast { 1.6 } else { 1.0 });
        } else {
            let headless = head && self.rng.chance(0.7);
            if self.corpses.len() >= MAX_CORPSES {
                self.corpses.remove(0);
            }
            self.corpses.push(Corpse {
                pos,
                ang: dir.angle() + self.rng.range(-0.6, 0.6),
                kind: ukind,
                headless,
                pool_t: 2.2,
            });
            if headless {
                self.spawn_gib(pos + dir * 8.0, dir * self.rng.range(120.0, 260.0), GibKind::Head(ukind), 5.5);
                self.spawn_blood(pos + dir * 6.0, dir, 60.0);
                for _ in 0..14 {
                    let v = (dir + self.rng.dir() * 0.7) * self.rng.range(80.0, 300.0);
                    self.spawn_part(pos + dir * 6.0, v, self.rng.range(0.4, 1.0), self.rng.range(1.5, 3.5), PKind::Blood);
                }
            } else {
                self.spawn_blood(pos, dir, 40.0);
            }
            if self.rng.chance(0.25) && !head {
                // a limb comes off from a heavy hit
                let k = if self.rng.chance(0.5) { GibKind::Arm } else { GibKind::Leg };
                self.spawn_gib(pos, (dir + self.rng.dir() * 0.6) * self.rng.range(90.0, 220.0), k, 5.0);
            }
        }
        self.shake = self.shake.max(2.5);
    }

    pub fn spawn_gib(&mut self, pos: V2, vel: V2, kind: GibKind, size: f32) {
        if self.gibs.len() >= MAX_GIBS {
            self.gibs.remove(0);
        }
        let ang = self.rng.range(0.0, 6.28);
        let spin = self.rng.range(-12.0, 12.0);
        self.gibs.push(Gib { pos, vel, ang, spin, kind, rest: false, size });
    }

    pub fn spawn_gibs(&mut self, pos: V2, dir: V2, ukind: Kind, power: f32) {
        self.spawn_gib(pos, (dir + self.rng.dir() * 0.9) * self.rng.range(100.0, 320.0) * power, GibKind::Head(ukind), 5.5);
        for _ in 0..2 {
            self.spawn_gib(pos, (dir + self.rng.dir() * 0.9) * self.rng.range(100.0, 300.0) * power, GibKind::Arm, 5.0);
            self.spawn_gib(pos, (dir + self.rng.dir() * 0.9) * self.rng.range(100.0, 300.0) * power, GibKind::Leg, 5.5);
        }
        self.spawn_gib(pos, (dir + self.rng.dir() * 0.6) * self.rng.range(60.0, 200.0) * power, GibKind::Torso, 8.0);
        for _ in 0..9 {
            self.spawn_gib(pos, (dir * 0.6 + self.rng.dir()) * self.rng.range(80.0, 380.0) * power, GibKind::Meat, self.rng.range(2.0, 3.8));
        }
        for _ in 0..34 {
            let v = (dir * 0.5 + self.rng.dir()) * self.rng.range(60.0, 420.0) * power;
            self.spawn_part(pos, v, self.rng.range(0.3, 1.1), self.rng.range(1.5, 4.0), PKind::Blood);
        }
        for _ in 0..6 {
            let p = pos + self.rng.dir() * self.rng.range(0.0, 26.0);
            self.add_decal(p, self.rng.range(8.0, 20.0), DKind::Blood);
        }
        for _ in 0..4 {
            let p = pos + self.rng.dir() * self.rng.range(10.0, 50.0);
            self.add_decal(p, self.rng.range(4.0, 10.0), DKind::Streak);
        }
        self.shake = self.shake.max(4.0);
    }

    // ------------------------------------------------------------------ objects & explosions

    pub fn damage_obj(&mut self, oi: usize, amount: f32, at: V2) {
        if !self.map.objs[oi].alive {
            return;
        }
        let kind = self.map.objs[oi].kind;
        self.map.objs[oi].hp -= amount;
        for _ in 0..3 {
            let v = self.rng.dir() * self.rng.range(40.0, 160.0);
            self.spawn_part(at, v, 0.25, 2.0, if kind == ObjKind::Crate { PKind::Wood } else { PKind::Spark });
        }
        if self.map.objs[oi].hp <= 0.0 {
            let (tx, ty) = (self.map.objs[oi].tx, self.map.objs[oi].ty);
            let c = self.map.tile_center((tx, ty));
            self.map.remove_obj(oi);
            match kind {
                ObjKind::Crate => {
                    for _ in 0..14 {
                        let v = self.rng.dir() * self.rng.range(60.0, 260.0);
                        self.spawn_part(c, v, self.rng.range(0.4, 1.0), self.rng.range(2.0, 4.0), PKind::Wood);
                    }
                    self.add_decal(c, 12.0, DKind::Streak);
                }
                ObjKind::Barrel => {
                    self.explode(c, 125.0, 150.0, None);
                }
            }
        }
    }

    pub fn explode(&mut self, pos: V2, radius: f32, dmg: f32, src: Option<usize>) {
        self.blasts.push(Blast { pos, t: 0.0, r: radius });
        self.shake = self.shake.max(14.0);
        self.add_decal(pos, radius * 0.55, DKind::Scorch);
        for _ in 0..30 {
            let v = self.rng.dir() * self.rng.range(40.0, 300.0);
            self.spawn_part(pos, v, self.rng.range(0.3, 0.9), self.rng.range(3.0, 7.0), PKind::Fire);
        }
        for _ in 0..22 {
            let v = self.rng.dir() * self.rng.range(20.0, 140.0);
            self.spawn_part(pos, v, self.rng.range(0.9, 2.2), self.rng.range(5.0, 11.0), PKind::Smoke);
        }
        for _ in 0..16 {
            let v = self.rng.dir() * self.rng.range(100.0, 420.0);
            self.spawn_part(pos, v, 0.35, 2.0, PKind::Spark);
        }
        self.make_noise(pos, 1100.0, Team::Hostile);
        self.make_noise(pos, 1100.0, Team::Squad);
        // units
        let n = self.units.len();
        for j in 0..n {
            if !self.units[j].alive {
                continue;
            }
            let d = self.units[j].pos - pos;
            let l = d.len();
            if l < radius && self.map.los(pos, self.units[j].pos) {
                let f = 1.0 - l / radius;
                let dir = if l < 1.0 { self.rng.dir() } else { d * (1.0 / l) };
                self.units[j].kb += dir * (420.0 * f + 80.0);
                let hp = self.units[j].pos;
                self.hurt(j, dmg * (0.25 + 0.75 * f), dir, src, DK::Blast, false, hp);
            }
        }
        // objects (chain reactions)
        let mut targets = Vec::new();
        let tr = (radius / TS).ceil() as i32 + 1;
        let (cx, cy) = self.map.tile_of(pos);
        for ty in (cy - tr)..=(cy + tr) {
            for tx in (cx - tr)..=(cx + tr) {
                if let Some(oi) = self.map.obj_idx(tx, ty) {
                    let c = self.map.tile_center((tx, ty));
                    if c.dist(pos) < radius {
                        targets.push((oi, c.dist(pos)));
                    }
                }
            }
        }
        for (oi, d) in targets {
            let f = 1.0 - d / radius;
            let c = self.map.tile_center((self.map.objs[oi].tx, self.map.objs[oi].ty));
            self.damage_obj(oi, 200.0 * f + 15.0, c);
        }
        // blow loose gibs and items around
        for g in self.gibs.iter_mut() {
            let d = g.pos - pos;
            let l = d.len();
            if l < radius * 1.3 && l > 0.1 {
                g.vel += d * (1.0 / l) * (380.0 * (1.0 - l / (radius * 1.3)));
                g.rest = false;
            }
        }
    }

    // ------------------------------------------------------------------ bullets

    fn update_bullets(&mut self, dt: f32) {
        let mut i = 0;
        while i < self.bullets.len() {
            let mut b = self.bullets[i];
            b.prev = b.pos;
            let mv = b.vel * dt;
            let l = mv.len();
            let steps = (l / 5.0).ceil().max(1.0) as i32;
            let sv = mv * (1.0 / steps as f32);
            let sl = sv.len();
            let mut dead = false;
            for _ in 0..steps {
                b.pos += sv;
                b.dist += sl;
                let (tx, ty) = self.map.tile_of(b.pos);
                let falloff = 1.0 - (if b.pellet { 0.7 } else { 0.4 }) * (b.dist / b.range).min(1.0);
                if self.map.tile(tx, ty) == Tile::Wall {
                    for _ in 0..3 {
                        let v = (-b.vel.norm() + self.rng.dir() * 0.9) * self.rng.range(40.0, 180.0);
                        self.spawn_part(b.pos, v, 0.2, 1.8, PKind::Spark);
                    }
                    self.add_decal(b.pos - b.vel.norm() * 2.0, 1.6, DKind::Hole);
                    dead = true;
                    break;
                }
                if let Some(oi) = self.map.obj_idx(tx, ty) {
                    self.damage_obj(oi, b.dmg * falloff * 1.2, b.pos);
                    dead = true;
                    break;
                }
                let mut hit = None;
                for (j, u) in self.units.iter().enumerate() {
                    if !u.alive || j == b.owner {
                        continue;
                    }
                    let rr = u.radius + 1.0;
                    if (u.pos - b.pos).len2() < rr * rr {
                        hit = Some(j);
                        break;
                    }
                }
                if let Some(j) = hit {
                    let dir = b.vel.norm();
                    let head = !b.pellet && self.rng.chance(0.09);
                    let dmg = b.dmg * falloff * if head { 2.2 } else { 1.0 };
                    let upos = self.units[j].pos;
                    self.units[j].kb += dir * b.knock;
                    self.hurt(j, dmg, dir, Some(b.owner), DK::Bullet, head, b.pos.lerp(upos, 0.3));
                    dead = true;
                    break;
                }
                if b.dist > b.range {
                    dead = true;
                    break;
                }
            }
            if dead {
                self.bullets.swap_remove(i);
            } else {
                self.bullets[i] = b;
                i += 1;
            }
        }
    }

    // ------------------------------------------------------------------ particles, gibs, corpses

    fn update_fx(&mut self, dt: f32) {
        self.shake *= (-5.0 * dt).exp();
        // particles
        let mut i = 0;
        while i < self.parts.len() {
            let mut dead = false;
            {
                let p = &mut self.parts[i];
                p.life -= dt;
                p.pos += p.vel * dt;
                let drag = match p.kind {
                    PKind::Smoke => 1.5,
                    PKind::Fire => 2.5,
                    PKind::Casing => 5.0,
                    _ => 3.0,
                };
                p.vel *= (-drag * dt).exp();
                if p.life <= 0.0 {
                    dead = true;
                }
            }
            if dead {
                let p = self.parts[i];
                if p.kind == PKind::Blood && self.rng.chance(0.55) {
                    let tile = self.map.tile_of(p.pos);
                    if self.map.tile(tile.0, tile.1) != Tile::Wall {
                        self.add_decal(p.pos, p.size * self.rng.range(0.7, 1.5), DKind::Blood);
                    }
                }
                self.parts.swap_remove(i);
            } else {
                i += 1;
            }
        }
        // gibs
        let n = self.gibs.len();
        for i in 0..n {
            if self.gibs[i].rest {
                continue;
            }
            let g = self.gibs[i];
            let mut np = g.pos + g.vel * dt;
            let mut vel = g.vel;
            let (tx, ty) = self.map.tile_of(np);
            if self.map.blocks_move(tx, ty) {
                // bounce off whatever we hit
                let tx2 = self.map.tile_of(v2(np.x, g.pos.y));
                let ty2 = self.map.tile_of(v2(g.pos.x, np.y));
                if self.map.blocks_move(tx2.0, tx2.1) {
                    vel.x = -vel.x * 0.4;
                }
                if self.map.blocks_move(ty2.0, ty2.1) {
                    vel.y = -vel.y * 0.4;
                }
                np = g.pos;
                self.add_decal(g.pos, self.rng.range(3.0, 6.0), DKind::Blood);
            }
            vel *= (-3.2 * dt).exp();
            let speed = vel.len();
            let mut rest = false;
            if speed < 14.0 {
                rest = true;
            }
            // leave a bloody trail
            if speed > 50.0 && self.rng.chance(dt * 14.0) {
                self.add_decal(g.pos, self.rng.range(2.0, 4.5), DKind::Blood);
            }
            let gm = &mut self.gibs[i];
            gm.pos = np;
            gm.vel = vel;
            gm.ang += gm.spin * dt * (speed / 200.0).min(1.5);
            gm.rest = rest;
            if rest {
                let p = gm.pos;
                if gm.kind != GibKind::Meat {
                    self.add_decal(p, self.rng.range(5.0, 9.0), DKind::Blood);
                }
            }
        }
        // corpses: blood pools spread for a moment
        let n = self.corpses.len();
        for i in 0..n {
            if self.corpses[i].pool_t > 0.0 {
                self.corpses[i].pool_t -= dt;
                if self.rng.chance(dt * 9.0) {
                    let c = self.corpses[i];
                    let p = c.pos + self.rng.dir() * self.rng.range(2.0, 12.0);
                    self.add_decal(p, self.rng.range(5.0, 11.0), DKind::Blood);
                }
            }
        }
        for b in self.blasts.iter_mut() {
            b.t += dt;
        }
        self.blasts.retain(|b| b.t < 0.45);
        for it in self.items.iter_mut() {
            it.spin += dt * 0.0;
        }
        self.items.retain(|it| !it.taken);
    }

    // ------------------------------------------------------------------ mission bookkeeping

    fn sweep_waypoints(&mut self, dt: f32) {
        self.sweep_t -= dt;
        if self.sweep_t > 0.0 {
            return;
        }
        self.sweep_t = 0.2;
        let n = self.units.len();
        for i in 0..n {
            let (alive, team, pos) = {
                let u = &self.units[i];
                (u.alive, u.team, u.pos)
            };
            if !alive || team != Team::Squad {
                continue;
            }
            // mark the tiles this unit can actually see (forward cone, limited range)
            let ang = self.units[i].ang;
            let fwd = V2::from_angle(ang);
            let (cx, cy) = self.map.tile_of(pos);
            for ty in (cy - 10)..=(cy + 10) {
                for tx in (cx - 10)..=(cx + 10) {
                    if !self.map.in_bounds(tx, ty) || self.map.tile(tx, ty) == Tile::Wall {
                        continue;
                    }
                    let ix = self.map.idx(tx, ty);
                    if self.seen[ix] {
                        continue;
                    }
                    let c = self.map.tile_center((tx, ty));
                    let d = c - pos;
                    let l = d.len();
                    if l > 320.0 || (l > 40.0 && fwd.dot(d) / l < 0.34) {
                        continue;
                    }
                    if self.map.los(pos, c) {
                        self.seen[ix] = true;
                    }
                }
            }
        }
        for k in 0..self.map.waypoints.len() {
            if !self.wp_visited[k] {
                let t = self.map.tile_of(self.map.waypoints[k].pos);
                if self.seen[self.map.idx(t.0, t.1)] {
                    self.wp_visited[k] = true;
                }
            }
        }
        // if everything has been swept but enemies remain, sweep again
        self.reset_t -= 0.2;
        if self.reset_t <= 0.0 {
            self.reset_t = 3.0;
            let hostiles = self.units.iter().any(|u| u.alive && u.team == Team::Hostile);
            let unseen = self.units.iter().any(|u| u.alive && u.team == Team::Squad)
                && (0..self.map.h).any(|y| (0..self.map.w).any(|x| {
                    self.map.walkable_tile(x, y) && !self.seen[self.map.idx(x, y)]
                }));
            if hostiles && !unseen {
                for v in self.wp_visited.iter_mut() {
                    *v = false;
                }
                for v in self.seen.iter_mut() {
                    *v = false;
                }
            }
        }
    }

    fn update_outcome(&mut self) {
        let squad = self.units.iter().any(|u| u.alive && u.team == Team::Squad);
        let host = self.units.iter().any(|u| u.alive && u.team == Team::Hostile);
        let new = if !squad {
            Outcome::Defeat
        } else if !host {
            Outcome::Victory
        } else {
            Outcome::Running
        };
        if new != self.outcome {
            self.outcome = new;
            self.end_time = self.time;
        }
    }

    pub fn alive_count(&self, team: Team) -> usize {
        self.units.iter().filter(|u| u.alive && u.team == team).count()
    }

    /// Debug/sandbox: spawn a unit with sensible defaults.
    pub fn sandbox_spawn(&mut self, kind: Kind, pos: V2) {
        let team = match kind {
            Kind::Soldier | Kind::Cop => Team::Squad,
            _ => Team::Hostile,
        };
        let kit = if kind == Kind::Cop { self.setup.cop_kit } else { self.setup.soldier_kit };
        let id = self.spawn_unit(kind, team, pos, kit);
        self.units[id].alert = true;
        self.stats.hostile_start += (team == Team::Hostile) as usize;
        self.stats.squad_start += (team == Team::Squad) as usize;
    }

    pub fn sandbox_barrel(&mut self, pos: V2) {
        let t = self.map.tile_of(pos);
        let clear = !self.units.iter().any(|u| u.alive && u.pos.dist(self.map.tile_center(t)) < 30.0);
        if clear && self.map.walkable_tile(t.0, t.1) {
            let i = self.map.objs.len();
            let seed = self.rng.f();
            self.map.objs.push(Obj { kind: ObjKind::Barrel, tx: t.0, ty: t.1, hp: 25.0, alive: true, seed });
            let ix = self.map.idx(t.0, t.1);
            self.map.obj_at[ix] = i as i32;
        }
    }
}
