//! Combat AI. Every unit (squad or hostile) runs the same brain, tuned by its `iq`:
//!  - low IQ: slow reactions, sloppy aim, no cover, rushes in, ignores friendly fire
//!  - high IQ: fast reactions, leads targets, peeks from cover, flanks, avoids friendly fire,
//!    shoots explosive barrels next to enemies, kites melee enemies.
use crate::map::*;
use crate::math::*;
use crate::sim::*;
use std::collections::VecDeque;

#[derive(PartialEq, Eq, Clone, Copy)]
pub enum GoRes {
    Moving,
    Arrived,
    NoPath,
}

impl Map {
    /// Breadth-first step distance from a tile (4-connected), limited to `max_steps`.
    pub fn dist_field(&self, from: (i32, i32), max_steps: u16) -> Vec<u16> {
        let mut f = vec![u16::MAX; (self.w * self.h) as usize];
        let s = match self.nearest_free(from, 3) {
            Some(s) => s,
            None => return f,
        };
        let mut q = VecDeque::new();
        f[self.idx(s.0, s.1)] = 0;
        q.push_back(s);
        while let Some((x, y)) = q.pop_front() {
            let c = f[self.idx(x, y)];
            if c >= max_steps {
                continue;
            }
            for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                let (nx, ny) = (x + dx, y + dy);
                if self.walkable_tile(nx, ny) {
                    let ni = self.idx(nx, ny);
                    if f[ni] == u16::MAX {
                        f[ni] = c + 1;
                        q.push_back((nx, ny));
                    }
                }
            }
        }
        f
    }
}

impl World {
    pub fn gun_ok(&self, i: usize) -> bool {
        matches!(self.units[i].gun, Some(g) if g.ammo > 0 || g.reserve > 0)
    }

    /// Preferred fighting distance band for whatever the unit is holding.
    pub fn band(&self, i: usize) -> (f32, f32) {
        let u = &self.units[i];
        match u.gun {
            Some(g) if g.ammo > 0 || g.reserve > 0 => {
                let s = g.kind.stats();
                (s.rmin, s.rmax)
            }
            _ => (0.0, u.melee.kind.stats().range),
        }
    }

    pub fn ai_update(&mut self, i: usize, dt: f32) {
        self.units[i].want_vel = V2::ZERO;
        // stuck detection (uses last frame's movement)
        {
            let u = &mut self.units[i];
            let moved = (u.pos - u.last_pos).len();
            u.last_pos = u.pos;
            if u.mv.len() > 20.0 && moved < u.speed * dt * 0.12 {
                u.stuck_t += dt;
            } else {
                u.stuck_t = (u.stuck_t - dt * 2.0).max(0.0);
            }
        }
        if self.units[i].stuck_t > 0.8 {
            let nudge = self.rng.dir() * 90.0;
            let u = &mut self.units[i];
            u.stuck_t = 0.0;
            u.path.clear();
            u.repath_t = 0.0;
            u.kb += nudge;
            if u.hide_t > 0.0 {
                u.hide_t = 0.0;
                u.cover = None;
            }
            u.flank = None;
        }
        if self.units[i].stun > 0.0 {
            return;
        }
        let mut aimed = false;
        self.perceive(i, dt);

        // explosive-barrel opportunism (smart units only)
        self.units[i].barrel_t -= dt;
        if self.units[i].barrel_t <= 0.0 {
            self.units[i].barrel_t = 0.3;
            self.units[i].barrel_target = if self.units[i].iq >= 0.5 { self.pick_barrel(i) } else { None };
        }

        let (vis, mem) = {
            let u = &self.units[i];
            (u.target.is_some() && u.seen_t < 0.3, u.last_seen.is_some())
        };
        if self.units[i].hide_t > 0.0 {
            self.do_hide(i, dt, &mut aimed);
            if vis {
                let j = self.units[i].target.unwrap();
                self.engage_fire(i, j, &mut aimed);
            }
        } else if vis {
            self.combat(i, dt, &mut aimed);
        } else if mem {
            self.units[i].engage_t = 0.0;
            self.hunt(i, dt, &mut aimed);
        } else {
            self.units[i].engage_t = 0.0;
            self.calm(i, dt, &mut aimed);
        }
        // top up the magazine whenever it's quiet
        if !vis {
            let need = matches!(self.units[i].gun, Some(g) if g.ammo < g.kind.stats().mag && g.reserve > 0);
            if need {
                self.start_reload(i);
            }
        }
        if !aimed {
            let u = &mut self.units[i];
            if u.want_vel.len() > 10.0 {
                u.want_ang = u.want_vel.angle();
            }
        }
    }

    // ------------------------------------------------------------ perception

    fn perceive(&mut self, i: usize, dt: f32) {
        let (pos, team, alert, ang, iq) = {
            let u = &self.units[i];
            (u.pos, u.team, u.alert, u.ang, u.iq)
        };
        let range = if alert { 700.0 } else { 440.0 };
        let fov_cos = if alert { -2.0 } else { 80f32.to_radians().cos() };
        let fwd = V2::from_angle(ang);
        let mut best: Option<(usize, f32)> = None;
        for (j, e) in self.units.iter().enumerate() {
            if !e.alive || e.team == team {
                continue;
            }
            let d = e.pos - pos;
            let l = d.len();
            if l > range {
                continue;
            }
            if l > 70.0 && fwd.dot(d) / l < fov_cos {
                continue;
            }
            if best.map_or(false, |b| b.1 <= l) {
                continue;
            }
            if !self.map.los(pos, e.pos) {
                continue;
            }
            best = Some((j, l));
        }
        let t = self.time;
        if let Some((j, _)) = best {
            let epos = self.units[j].pos;
            let first = {
                let u = &self.units[i];
                u.target != Some(j) || u.seen_t > 1.2
            };
            let rt = (0.7 - 0.55 * iq).max(0.08) * self.rng.range(0.8, 1.25);
            {
                let u = &mut self.units[i];
                u.target = Some(j);
                u.seen_t = 0.0;
                u.last_seen = Some(epos);
                u.last_seen_t = t;
                u.alert = true;
                u.alert_t = 0.0;
                if first {
                    u.react_t = rt;
                }
            }
            if first {
                self.callout(i, epos);
            }
        } else {
            let u = &mut self.units[i];
            u.seen_t += dt;
            if u.seen_t > 0.3 {
                let mem = 2.5 + u.iq * 7.0;
                if u.last_seen.is_some() && t - u.last_seen_t > mem {
                    u.last_seen = None;
                    u.target = None;
                }
            }
        }
    }

    /// Spotter shouts / radios the enemy position to nearby friends.
    fn callout(&mut self, i: usize, epos: V2) {
        let (pos, team, iq) = {
            let u = &self.units[i];
            (u.pos, u.team, u.iq)
        };
        let t = self.time;
        let n = self.units.len();
        for j in 0..n {
            if j == i {
                continue;
            }
            let (ok, d, seen_t) = {
                let u = &self.units[j];
                (u.alive && u.team == team, u.pos.dist(pos), u.seen_t)
            };
            if !ok || d > 380.0 || seen_t < 1.0 {
                continue;
            }
            if iq < 0.5 && !self.rng.chance(0.6) {
                continue;
            }
            let u = &mut self.units[j];
            u.alert = true;
            u.alert_t = 0.0;
            if u.last_seen.is_none() || t - u.last_seen_t > 1.0 {
                u.last_seen = Some(epos);
                u.last_seen_t = t;
            }
        }
    }

    // ------------------------------------------------------------ calm behaviour

    fn calm(&mut self, i: usize, dt: f32, aimed: &mut bool) {
        {
            let u = &mut self.units[i];
            if u.alert {
                u.alert_t += dt;
                if u.alert_t > 8.0 {
                    u.alert = false;
                    u.alert_t = 0.0;
                }
            }
        }
        if self.try_loot(i, dt) {
            return;
        }
        if self.units[i].team == Team::Squad {
            self.advance(i, dt);
        } else {
            self.idle_hostile(i, dt, aimed);
        }
    }

    fn idle_hostile(&mut self, i: usize, dt: f32, aimed: &mut bool) {
        let patrol = self.units[i].patrol && !self.map.waypoints.is_empty();
        if patrol {
            if self.units[i].patrol_wait > 0.0 {
                self.units[i].patrol_wait -= dt;
                self.units[i].state = AiState::Idle;
                self.units[i].idle_t -= dt;
                if self.units[i].idle_t <= 0.0 {
                    self.units[i].idle_t = self.rng.range(1.0, 2.5);
                    self.units[i].want_ang = self.rng.range(0.0, 6.28);
                }
                *aimed = true;
                return;
            }
            self.units[i].state = AiState::Patrol;
            let k = match self.units[i].wp {
                Some(k) => k,
                None => {
                    let k = self.rng.below(self.map.waypoints.len());
                    self.units[i].wp = Some(k);
                    k
                }
            };
            let goal = self.map.waypoints[k].pos;
            let r = self.go_to(i, goal, 0.5, dt);
            if r != GoRes::Moving {
                let w = self.rng.range(1.5, 5.0);
                let u = &mut self.units[i];
                u.wp = None;
                u.patrol_wait = w;
            }
        } else {
            self.units[i].state = AiState::Idle;
            self.units[i].idle_t -= dt;
            if self.units[i].idle_t <= 0.0 {
                self.units[i].idle_t = self.rng.range(1.5, 4.5);
                self.units[i].want_ang = self.rng.range(0.0, 6.28);
            }
            *aimed = true;
        }
    }

    fn advance(&mut self, i: usize, dt: f32) {
        if self.alive_count(Team::Hostile) == 0 {
            self.units[i].state = AiState::Idle;
            return;
        }
        let need = {
            let u = &self.units[i];
            match u.wp {
                None => true,
                Some(k) => self.wp_visited[k],
            }
        };
        if need {
            self.choose_waypoint(i);
        }
        if let Some(k) = self.units[i].wp {
            self.units[i].goal = None;
            let goal = self.map.waypoints[k].pos;
            self.units[i].state = AiState::Advance;
            let careful = self.units[i].iq > 0.6;
            let r = self.go_to(i, goal, if careful { 0.8 } else { 0.95 }, dt);
            self.wp_claim[k] = (i, self.time + 12.0);
            if r != GoRes::Moving {
                self.wp_visited[k] = true;
                self.units[i].wp = None;
            }
        } else {
            // every waypoint swept but hostiles remain: look into the nearest unseen corner
            let g = match self.units[i].goal {
                Some(g) => {
                    let t = self.map.tile_of(g);
                    if self.seen[self.map.idx(t.0, t.1)] { None } else { Some(g) }
                }
                None => None,
            };
            let g = g.or_else(|| self.nearest_unseen(i));
            self.units[i].goal = g;
            match g {
                Some(g) => {
                    self.units[i].state = AiState::Advance;
                    let r = self.go_to(i, g, 0.85, dt);
                    if r != GoRes::Moving {
                        let t = self.map.tile_of(g);
                        let ix = self.map.idx(t.0, t.1);
                        self.seen[ix] = true;
                        self.units[i].goal = None;
                    }
                }
                None => self.units[i].state = AiState::Idle,
            }
        }
    }

    fn nearest_unseen(&self, i: usize) -> Option<V2> {
        let pos = self.units[i].pos;
        let t0 = self.map.tile_of(pos);
        let field = self.map.dist_field(t0, u16::MAX - 1);
        let mut best: Option<((i32, i32), u16)> = None;
        for y in 0..self.map.h {
            for x in 0..self.map.w {
                let ix = self.map.idx(x, y);
                if self.seen[ix] || field[ix] == u16::MAX {
                    continue;
                }
                if best.map_or(true, |b| field[ix] < b.1) {
                    best = Some(((x, y), field[ix]));
                }
            }
        }
        best.map(|b| self.map.tile_center(b.0))
    }

    fn choose_waypoint(&mut self, i: usize) {
        let (pos, id, kind, cur_room) = {
            let u = &self.units[i];
            (u.pos, u.id, u.kind, u.cur_room)
        };
        let t0 = self.map.tile_of(pos);
        let field = self.map.dist_field(t0, u16::MAX - 1);
        // soldiers trail behind the riot cops who lead the way in
        let mut leader: Option<V2> = None;
        if kind != Kind::Cop {
            let mut bd = f32::INFINITY;
            for u in self.units.iter() {
                if u.alive && u.team == Team::Squad && u.kind == Kind::Cop {
                    let d = u.pos.dist(pos);
                    if d < bd {
                        bd = d;
                        leader = Some(u.pos);
                    }
                }
            }
        }
        let mut best: Option<(usize, f32)> = None;
        for (k, w) in self.map.waypoints.iter().enumerate() {
            if self.wp_visited[k] {
                continue;
            }
            let (cid, cexp) = self.wp_claim[k];
            if cexp > self.time && cid != id && self.units[cid].alive {
                continue;
            }
            let wt = self.map.tile_of(w.pos);
            let steps = field[self.map.idx(wt.0, wt.1)];
            if steps == u16::MAX {
                continue;
            }
            let mut cost = steps as f32 * TS;
            if let Some(l) = leader {
                cost += 0.6 * l.dist(w.pos);
            }
            if Some(w.room) == cur_room {
                cost -= 110.0;
            }
            if best.map_or(true, |b| cost < b.1) {
                best = Some((k, cost));
            }
        }
        if let Some((k, _)) = best {
            self.wp_claim[k] = (id, self.time + 12.0);
            let room = self.map.waypoints[k].room;
            let u = &mut self.units[i];
            u.wp = Some(k);
            u.cur_room = Some(room);
        } else {
            self.units[i].wp = None;
        }
    }

    // ------------------------------------------------------------ looting

    fn try_loot(&mut self, i: usize, dt: f32) -> bool {
        let (pos, gun_ok, gun_score, melee_score) = {
            let u = &self.units[i];
            let ok = matches!(u.gun, Some(g) if g.ammo > 0 || g.reserve > 0);
            (u.pos, ok, u.gun.map_or(-1.0, |g| g.kind.score()), u.melee.kind.score())
        };
        let mut best: Option<(usize, f32)> = None;
        for (k, it) in self.items.iter().enumerate() {
            if it.taken {
                continue;
            }
            let d = it.pos.dist(pos);
            if d > 320.0 {
                continue;
            }
            let s = it.weapon.kind.stats();
            let sc = it.weapon.kind.score();
            let better = if s.melee {
                !gun_ok && sc > melee_score + 0.9
            } else {
                it.weapon.ammo + it.weapon.reserve > 0 && (!gun_ok || sc > gun_score + 0.4)
            };
            if better && best.map_or(true, |b| d < b.1) {
                best = Some((k, d));
            }
        }
        if let Some((k, d)) = best {
            if d < 20.0 {
                self.pickup(i, k);
                return false;
            }
            let goal = self.items[k].pos;
            self.units[i].state = AiState::Loot;
            let r = self.go_to(i, goal, 0.9, dt);
            return r != GoRes::NoPath;
        }
        false
    }

    fn pickup(&mut self, i: usize, k: usize) {
        let w = self.items[k].weapon;
        self.items[k].taken = true;
        let pos = self.units[i].pos;
        let mut dropped: Option<Weapon> = None;
        {
            let u = &mut self.units[i];
            if w.kind.stats().melee {
                let old = u.melee;
                u.melee = w;
                if !matches!(old.kind, WKind::Fists | WKind::Knife) {
                    dropped = Some(old);
                }
            } else {
                if let Some(old) = u.gun {
                    if old.ammo + old.reserve > 0 {
                        dropped = Some(old);
                    }
                }
                u.gun = Some(w);
                u.reload_t = 0.0;
                u.cd = 0.5;
                u.burst = 0;
            }
        }
        if let Some(d) = dropped {
            let p = pos + self.rng.dir() * 10.0;
            self.items.push(Item { pos: p, weapon: d, taken: false, spin: 0.0 });
        }
    }

    // ------------------------------------------------------------ hunting

    fn hunt(&mut self, i: usize, dt: f32, aimed: &mut bool) {
        let p = match self.units[i].last_seen {
            Some(p) => p,
            None => return,
        };
        let (pos, iq) = (self.units[i].pos, self.units[i].iq);
        self.units[i].state = AiState::Investigate;
        if pos.dist(p) < 38.0 {
            let u = &mut self.units[i];
            u.look_t += dt;
            u.want_ang = u.ang + 1.4;
            *aimed = true;
            if u.look_t > 1.5 {
                u.last_seen = None;
                u.target = None;
                u.look_t = 0.0;
            }
            return;
        }
        self.units[i].look_t = 0.0;
        let frac = if iq > 0.6 { 0.78 } else { 1.0 };
        let r = self.go_to(i, p, frac, dt);
        if r == GoRes::NoPath {
            self.units[i].last_seen = None;
            self.units[i].target = None;
        }
    }

    // ------------------------------------------------------------ combat

    fn combat(&mut self, i: usize, dt: f32, aimed: &mut bool) {
        let j = match self.units[i].target {
            Some(j) if self.units[j].alive => j,
            _ => {
                self.units[i].target = None;
                self.units[i].seen_t = 99.0;
                return;
            }
        };
        let epos = self.units[j].pos;
        let eradius = self.units[j].radius;
        let (pos, iq, shield, hp, max_hp, speed) = {
            let u = &self.units[i];
            (u.pos, u.iq, u.shield, u.hp, u.max_hp, u.speed)
        };
        let to = epos - pos;
        let d = to.len().max(0.001);
        let dirn = to * (1.0 / d);
        let has_gun = self.gun_ok(i);
        let (rmin, rmax) = self.band(i);
        let hp_frac = hp / max_hp;

        // reaction delay: freeze and turn towards the threat
        if self.units[i].react_t > 0.0 {
            let u = &mut self.units[i];
            u.react_t -= dt;
            u.want_ang = to.angle();
            u.state = AiState::Engage;
            *aimed = true;
            return;
        }
        {
            let u = &mut self.units[i];
            u.engage_t += dt;
            u.fire_t -= dt;
            u.strafe_t -= dt;
        }
        if self.units[i].strafe_t <= 0.0 {
            let s = if self.rng.chance(0.5) { 1.0 } else { -1.0 };
            let t = self.rng.range(0.6, 1.7);
            self.units[i].strafe = s;
            self.units[i].strafe_t = t;
        }

        // --- smart units duck behind cover to reload, recover and to peek-and-shoot
        if iq >= 0.5 && has_gun && !shield {
            let (ammo, reload_time) = {
                let u = &self.units[i];
                let g = u.gun.unwrap();
                (g.ammo, g.kind.stats().reload)
            };
            let dry = ammo == 0;
            let hurt = self.units[i].dmg_recent > 24.0 && hp_frac < 0.75;
            let low = hp_frac < 0.3;
            let cycle = self.units[i].fire_t <= 0.0 && d > 70.0;
            if dry || hurt || low || cycle {
                if let Some(c) = self.find_cover(i, epos) {
                    let ht = if low {
                        self.rng.range(2.5, 5.0)
                    } else if dry {
                        reload_time + 0.5
                    } else {
                        self.rng.range(0.8, 1.7)
                    };
                    let ft = self.rng.range(1.5, 3.2) * (1.3 - iq * 0.4);
                    let u = &mut self.units[i];
                    u.cover = Some(c);
                    u.hide_t = ht;
                    u.fire_t = ft;
                    u.path.clear();
                    u.repath_t = 0.0;
                    self.do_hide(i, dt, aimed);
                    self.engage_fire(i, j, aimed);
                    return;
                } else {
                    self.units[i].fire_t = self.rng.range(0.8, 1.6);
                }
            }
        }

        // --- flank a dug-in target
        if iq >= 0.65 && has_gun && self.units[i].flank.is_none() && self.units[i].engage_t > self.units[i].flank_wait && d > 120.0 {
            if self.path_budget > 0 {
                self.path_budget -= 1;
                let f = self.find_flank(i, epos);
                let w = self.rng.range(5.0, 9.0);
                let u = &mut self.units[i];
                u.engage_t = 0.0;
                u.flank_wait = w;
                if let Some(f) = f {
                    u.flank = Some(f);
                    u.flank_t = 7.0;
                }
            }
        }

        // --- movement
        if has_gun {
            let mut handled = false;
            if let Some(f) = self.units[i].flank {
                let r = self.go_to(i, f, 1.0, dt);
                let u = &mut self.units[i];
                u.flank_t -= dt;
                u.state = AiState::Flank;
                if r != GoRes::Moving || u.flank_t <= 0.0 {
                    u.flank = None;
                }
                handled = true;
            }
            if !handled {
                self.units[i].state = AiState::Engage;
                let target_has_gun = self.gun_ok(j);
                let back_free = !self.map.circle_blocked(pos - dirn * 22.0, self.units[i].radius);
                if shield {
                    // push forward behind the shield
                    if d > (rmax * 0.7).max(70.0) {
                        self.go_to(i, epos, 0.85, dt);
                    }
                } else if !target_has_gun && d < 150.0 && iq > 0.5 && back_free {
                    // kite a melee-only enemy
                    self.units[i].want_vel = -dirn * speed * 0.9;
                } else if d > rmax {
                    self.go_to(i, epos, 0.95, dt);
                } else if d < rmin * 0.8 && iq > 0.4 && back_free {
                    self.units[i].want_vel = -dirn * speed * 0.6;
                } else if iq >= 0.55 && self.units[i].strafe_t > 0.25 {
                    let s = self.units[i].strafe;
                    self.units[i].want_vel = dirn.perp() * s * speed * 0.4;
                }
            }
        } else {
            // melee only: close the distance
            self.units[i].state = AiState::Melee;
            let reach = self.units[i].melee.kind.stats().range + eradius;
            if d > reach * 0.85 {
                let frac = if shield { 0.85 } else { 1.0 };
                self.go_to(i, epos, frac, dt);
                if iq > 0.5 && d < 120.0 {
                    let s = self.units[i].strafe;
                    let wv = self.units[i].want_vel;
                    self.units[i].want_vel = (wv + dirn.perp() * s * speed * 0.5).clamp_len(speed);
                }
            }
            self.units[i].want_ang = to.angle();
            *aimed = true;
        }

        // --- attacks: melee if they are in reach, otherwise shoot
        let reach = self.units[i].melee.kind.stats().range + eradius + 4.0;
        let mut swung = false;
        if d < reach && (!has_gun || iq > 0.25 || d < reach * 0.7) {
            self.units[i].want_ang = to.angle();
            *aimed = true;
            let err = angle_diff(self.units[i].ang, to.angle()).abs();
            if err < 0.5 && self.start_melee(i) {
                swung = true;
            }
            self.units[i].state = AiState::Melee;
        }
        if !swung && has_gun {
            self.engage_fire(i, j, aimed);
        }
    }

    /// Aim and shoot the current target (or a nearby barrel) if the line of fire is acceptable.
    fn engage_fire(&mut self, i: usize, j: usize, aimed: &mut bool) {
        if !self.units[j].alive {
            return;
        }
        let g = match self.units[i].gun {
            Some(g) => g,
            None => return,
        };
        let (pos, iq, ang) = {
            let u = &self.units[i];
            (u.pos, u.iq, u.ang)
        };
        let (epos, evel) = (self.units[j].pos, self.units[j].vel);
        let s = g.kind.stats();
        let lead = if iq > 0.6 {
            1.0
        } else if iq > 0.4 {
            0.5
        } else {
            0.15
        };
        let tt = pos.dist(epos) / s.speed;
        let mut aim = epos + evel * (tt * lead);
        let mut shoot_barrel = false;
        if let Some(b) = self.units[i].barrel_target {
            let bt = self.map.tile_of(b);
            if matches!(self.map.obj_idx(bt.0, bt.1), Some(o) if self.map.objs[o].kind == ObjKind::Barrel) {
                aim = b;
                shoot_barrel = true;
            } else {
                self.units[i].barrel_target = None;
            }
        }
        let to = aim - pos;
        self.units[i].want_ang = to.angle();
        *aimed = true;
        if g.ammo == 0 {
            self.start_reload(i);
            return;
        }
        let err = angle_diff(ang, to.angle()).abs();
        let tol = 0.07 + (1.0 - iq) * 0.2 + if s.pellets > 1 { 0.08 } else { 0.0 };
        let dd = to.len();
        if err > tol || dd > s.range * 0.95 {
            return;
        }
        if !shoot_barrel {
            // don't pop a barrel that's in the way (unless it would be a good idea)
            let blocked_by_barrel = self
                .map
                .ray_first(pos, epos, |m, x, y| matches!(m.obj_idx(x, y), Some(o) if m.objs[o].kind == ObjKind::Barrel))
                .is_some();
            if blocked_by_barrel && iq >= 0.4 {
                return;
            }
            if iq > 0.4 && self.ally_in_line(i, pos, epos) {
                let u = &mut self.units[i];
                u.strafe = -u.strafe;
                return;
            }
        }
        self.try_fire(i, aim);
    }

    fn ally_in_line(&self, i: usize, from: V2, to: V2) -> bool {
        let team = self.units[i].team;
        for (k, a) in self.units.iter().enumerate() {
            if k == i || !a.alive || a.team != team {
                continue;
            }
            let (d, t) = point_seg(a.pos, from, to);
            if t > 0.02 && t < 0.98 && d < a.radius + 4.0 {
                return true;
            }
        }
        false
    }

    fn do_hide(&mut self, i: usize, dt: f32, aimed: &mut bool) {
        let pos = self.units[i].pos;
        let threat = self.units[i].last_seen.unwrap_or(pos + V2::from_angle(self.units[i].ang) * 100.0);
        self.units[i].hide_t -= dt;
        self.units[i].state = AiState::Cover;
        if let Some(c) = self.units[i].cover {
            let r = self.go_to(i, c, 1.0, dt);
            if r != GoRes::Moving {
                self.units[i].want_ang = (threat - pos).angle();
                *aimed = true;
                let need = matches!(self.units[i].gun, Some(g) if g.ammo < g.kind.stats().mag / 2 + 1);
                if need {
                    self.start_reload(i);
                }
            }
        }
        if self.units[i].hide_t <= 0.0 {
            self.units[i].cover = None;
        }
    }

    /// A tile close by that has no line of sight to the threat.
    fn find_cover(&mut self, i: usize, threat: V2) -> Option<V2> {
        let (pos, _iq) = (self.units[i].pos, self.units[i].iq);
        let (_rmin, rmax) = self.band(i);
        let t0 = self.map.tile_of(pos);
        let field = self.map.dist_field(t0, 10);
        let mut best: Option<(V2, f32)> = None;
        for dy in -8..=8 {
            for dx in -8..=8 {
                let t = (t0.0 + dx, t0.1 + dy);
                if !self.map.walkable_tile(t.0, t.1) {
                    continue;
                }
                let steps = field[self.map.idx(t.0, t.1)];
                if steps == u16::MAX {
                    continue;
                }
                let c = self.map.tile_center(t);
                if self.map.los(c, threat) {
                    continue;
                }
                let dthreat = c.dist(threat);
                if dthreat < 90.0 {
                    continue;
                }
                let mut score = steps as f32 * TS;
                if dthreat > rmax + 160.0 {
                    score += (dthreat - rmax - 160.0) * 0.6;
                }
                // prefer spots hugging an obstacle (a proper corner to peek from)
                let hug = [(1, 0), (-1, 0), (0, 1), (0, -1)]
                    .iter()
                    .any(|(ox, oy)| self.map.blocks_move(t.0 + ox, t.1 + oy));
                if !hug {
                    score += 40.0;
                }
                score += ((t.0 * 31 + t.1 * 17) % 13) as f32;
                if best.map_or(true, |b| score < b.1) {
                    best = Some((c, score));
                }
            }
        }
        best.map(|b| b.0)
    }

    /// A tile with line of sight on the target from a clearly different angle.
    fn find_flank(&mut self, i: usize, epos: V2) -> Option<V2> {
        let pos = self.units[i].pos;
        let (rmin, rmax) = self.band(i);
        let base = (pos - epos).angle();
        let mut best: Option<(V2, f32)> = None;
        for k in 0..16 {
            let a = k as f32 * std::f32::consts::TAU / 16.0;
            let diff = angle_diff(a, base).abs();
            if diff < 1.1 {
                continue;
            }
            for rad in [(rmin + 60.0).max(130.0), ((rmin + rmax) * 0.5).max(180.0)] {
                let p = epos + V2::from_angle(a) * rad;
                let t = self.map.tile_of(p);
                if !self.map.walkable_tile(t.0, t.1) {
                    continue;
                }
                let c = self.map.tile_center(t);
                if !self.map.los(c, epos) {
                    continue;
                }
                let score = c.dist(pos) - diff * 40.0;
                if best.map_or(true, |b| score < b.1) {
                    best = Some((c, score));
                }
            }
        }
        let (c, _) = best?;
        let path = self.map.find_path(pos, c)?;
        let mut len = 0.0;
        let mut prev = pos;
        for p in &path {
            len += prev.dist(*p);
            prev = *p;
        }
        if len < 750.0 {
            Some(c)
        } else {
            None
        }
    }

    /// A barrel with enemies next to it and none of our own in the blast.
    fn pick_barrel(&self, i: usize) -> Option<V2> {
        let (pos, team) = (self.units[i].pos, self.units[i].team);
        let range = match self.units[i].gun {
            Some(g) => g.kind.stats().range * 0.85,
            None => return None,
        };
        let mut best: Option<(V2, usize)> = None;
        for o in self.map.objs.iter() {
            if !o.alive || o.kind != ObjKind::Barrel {
                continue;
            }
            let c = self.map.tile_center((o.tx, o.ty));
            let d = c.dist(pos);
            if d < 140.0 || d > range {
                continue;
            }
            if !self.map.los(pos, c) {
                continue;
            }
            let mut enemies = 0;
            let mut friends = 0;
            for u in self.units.iter() {
                if !u.alive {
                    continue;
                }
                let dd = u.pos.dist(c);
                if u.team == team {
                    if dd < 140.0 {
                        friends += 1;
                    }
                } else if dd < 95.0 {
                    enemies += 1;
                }
            }
            if enemies >= 1 && friends == 0 && best.map_or(true, |b| enemies > b.1) {
                best = Some((c, enemies));
            }
        }
        best.map(|b| b.0)
    }

    // ------------------------------------------------------------ movement helper

    /// Walk towards `goal` using A* when it isn't a straight shot. Sets `want_vel`.
    pub fn go_to(&mut self, i: usize, goal: V2, frac: f32, _dt: f32) -> GoRes {
        let (pos, r, speed) = {
            let u = &self.units[i];
            (u.pos, u.radius, u.speed)
        };
        let d = pos.dist(goal);
        if d < 14.0 {
            self.units[i].path.clear();
            return GoRes::Arrived;
        }
        let direct = d < 300.0 && self.map.line_walkable(pos, goal, r - 1.5);
        let mut next = None;
        if direct {
            self.units[i].path.clear();
            next = Some(goal);
        } else {
            let need = {
                let u = &self.units[i];
                u.path.is_empty() || u.path_goal.dist(goal) > 48.0 || u.repath_t <= 0.0
            };
            if need && self.path_budget > 0 {
                self.path_budget -= 1;
                let res = self.map.find_path(pos, goal);
                let jitter = self.rng.range(0.0, 0.4);
                let u = &mut self.units[i];
                u.path_goal = goal;
                u.repath_t = 0.7 + jitter;
                match res {
                    Some(p) => u.path = p,
                    None => {
                        u.path.clear();
                        return GoRes::NoPath;
                    }
                }
            }
            let map = &self.map;
            let u = &mut self.units[i];
            while u.path.len() >= 2 && (u.path[0].dist(pos) < 14.0 || map.line_walkable(pos, u.path[1], r - 1.5)) {
                u.path.remove(0);
            }
            if u.path.len() == 1 && u.path[0].dist(pos) < 12.0 {
                u.path.clear();
            }
            if let Some(p) = u.path.first() {
                next = Some(*p);
            }
        }
        if let Some(n) = next {
            let dir = (n - pos).norm();
            self.units[i].want_vel = dir * speed * frac;
        }
        GoRes::Moving
    }
}
