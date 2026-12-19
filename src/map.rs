//! Tile map, procedural outpost generation, line of sight and A* pathfinding.
use crate::math::*;
use std::cmp::Ordering;
use std::collections::BinaryHeap;

pub const TS: f32 = 32.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tile {
    Floor, // inside the building
    Yard,  // outside ground
    Wall,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ObjKind {
    Crate,
    Barrel,
}

#[derive(Clone, Debug)]
pub struct Obj {
    pub kind: ObjKind,
    pub tx: i32,
    pub ty: i32,
    pub hp: f32,
    pub alive: bool,
    pub seed: f32,
}

#[derive(Clone, Debug)]
pub struct Room {
    pub id: usize,
    pub x0: i32,
    pub y0: i32,
    pub x1: i32, // inclusive
    pub y1: i32, // inclusive
    pub cell: (i32, i32),
}

impl Room {
    pub fn center(&self) -> V2 {
        v2(
            (self.x0 + self.x1 + 1) as f32 * 0.5 * TS,
            (self.y0 + self.y1 + 1) as f32 * 0.5 * TS,
        )
    }
}

#[derive(Clone, Debug)]
pub struct Waypoint {
    pub pos: V2,
    pub room: usize,
}

#[derive(Clone, Debug)]
pub struct GenParams {
    pub rooms: usize,
    pub clutter: u8, // 0 low, 1 medium, 2 high
    pub seed: u64,
}

pub struct Map {
    pub w: i32,
    pub h: i32,
    pub tiles: Vec<Tile>,
    pub room_of: Vec<i16>,
    pub objs: Vec<Obj>,
    pub obj_at: Vec<i32>,
    pub rooms: Vec<Room>,
    pub waypoints: Vec<Waypoint>,
    pub doors: Vec<V2>,
    /// Squad spawn rectangle (tile coords, inclusive).
    pub spawn: (i32, i32, i32, i32),
}

#[derive(Copy, Clone, PartialEq)]
struct Node {
    f: f32,
    i: usize,
}
impl Eq for Node {}
impl Ord for Node {
    fn cmp(&self, o: &Self) -> Ordering {
        o.f.partial_cmp(&self.f).unwrap_or(Ordering::Equal)
    }
}
impl PartialOrd for Node {
    fn partial_cmp(&self, o: &Self) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}

const CW: i32 = 15; // cell width  (14 interior + 1 wall line)
const CH: i32 = 12; // cell height (11 interior + 1 wall line)

impl Map {
    pub fn idx(&self, tx: i32, ty: i32) -> usize {
        (ty * self.w + tx) as usize
    }
    pub fn in_bounds(&self, tx: i32, ty: i32) -> bool {
        tx >= 0 && ty >= 0 && tx < self.w && ty < self.h
    }
    pub fn tile(&self, tx: i32, ty: i32) -> Tile {
        if !self.in_bounds(tx, ty) {
            Tile::Wall
        } else {
            self.tiles[self.idx(tx, ty)]
        }
    }
    pub fn obj_idx(&self, tx: i32, ty: i32) -> Option<usize> {
        if !self.in_bounds(tx, ty) {
            return None;
        }
        let o = self.obj_at[self.idx(tx, ty)];
        if o >= 0 {
            Some(o as usize)
        } else {
            None
        }
    }
    pub fn blocks_move(&self, tx: i32, ty: i32) -> bool {
        self.tile(tx, ty) == Tile::Wall || self.obj_idx(tx, ty).is_some()
    }
    pub fn blocks_los(&self, tx: i32, ty: i32) -> bool {
        if self.tile(tx, ty) == Tile::Wall {
            return true;
        }
        match self.obj_idx(tx, ty) {
            Some(i) => self.objs[i].kind == ObjKind::Crate,
            None => false,
        }
    }
    pub fn tile_of(&self, p: V2) -> (i32, i32) {
        ((p.x / TS).floor() as i32, (p.y / TS).floor() as i32)
    }
    pub fn tile_center(&self, t: (i32, i32)) -> V2 {
        v2((t.0 as f32 + 0.5) * TS, (t.1 as f32 + 0.5) * TS)
    }
    pub fn room_at(&self, p: V2) -> Option<usize> {
        let (tx, ty) = self.tile_of(p);
        if !self.in_bounds(tx, ty) {
            return None;
        }
        let r = self.room_of[self.idx(tx, ty)];
        if r >= 0 {
            Some(r as usize)
        } else {
            None
        }
    }

    pub fn remove_obj(&mut self, i: usize) {
        if self.objs[i].alive {
            self.objs[i].alive = false;
            let ix = self.idx(self.objs[i].tx, self.objs[i].ty);
            self.obj_at[ix] = -1;
        }
    }

    /// Circle (position p, radius r) overlapping anything solid?
    pub fn circle_blocked(&self, p: V2, r: f32) -> bool {
        let x0 = ((p.x - r) / TS).floor() as i32;
        let x1 = ((p.x + r) / TS).floor() as i32;
        let y0 = ((p.y - r) / TS).floor() as i32;
        let y1 = ((p.y + r) / TS).floor() as i32;
        for ty in y0..=y1 {
            for tx in x0..=x1 {
                if self.blocks_move(tx, ty) {
                    let minx = tx as f32 * TS;
                    let miny = ty as f32 * TS;
                    let cx = p.x.clamp(minx, minx + TS);
                    let cy = p.y.clamp(miny, miny + TS);
                    let dx = p.x - cx;
                    let dy = p.y - cy;
                    if dx * dx + dy * dy < r * r {
                        return true;
                    }
                }
            }
        }
        false
    }

    /// Walk a grid DDA from a to b; returns the first tile where pred is true (start tile excluded).
    pub fn ray_first(
        &self,
        a: V2,
        b: V2,
        pred: impl Fn(&Map, i32, i32) -> bool,
    ) -> Option<(i32, i32)> {
        let mut tx = (a.x / TS).floor() as i32;
        let mut ty = (a.y / TS).floor() as i32;
        let ex = (b.x / TS).floor() as i32;
        let ey = (b.y / TS).floor() as i32;
        let d = b - a;
        let sx = if d.x > 0.0 { 1 } else { -1 };
        let sy = if d.y > 0.0 { 1 } else { -1 };
        let tdx = if d.x.abs() > 1e-6 { TS / d.x.abs() } else { f32::INFINITY };
        let tdy = if d.y.abs() > 1e-6 { TS / d.y.abs() } else { f32::INFINITY };
        let nbx = if sx > 0 { (tx + 1) as f32 * TS } else { tx as f32 * TS };
        let nby = if sy > 0 { (ty + 1) as f32 * TS } else { ty as f32 * TS };
        let mut tmx = if d.x.abs() > 1e-6 { (nbx - a.x) / d.x } else { f32::INFINITY };
        let mut tmy = if d.y.abs() > 1e-6 { (nby - a.y) / d.y } else { f32::INFINITY };
        let mut guard = 0;
        while (tx != ex || ty != ey) && guard < 400 {
            guard += 1;
            if tmx < tmy {
                tx += sx;
                tmx += tdx;
            } else {
                ty += sy;
                tmy += tdy;
            }
            if pred(self, tx, ty) {
                return Some((tx, ty));
            }
        }
        None
    }

    /// Clear line of sight (walls and crates block, barrels do not).
    pub fn los(&self, a: V2, b: V2) -> bool {
        self.ray_first(a, b, |m, x, y| m.blocks_los(x, y)).is_none()
    }

    /// Can a unit of radius r walk straight from a to b?
    pub fn line_walkable(&self, a: V2, b: V2, r: f32) -> bool {
        let d = b - a;
        let l = d.len();
        let n = (l / 8.0).ceil().max(1.0) as i32;
        for i in 1..=n {
            let p = a + d * (i as f32 / n as f32);
            if self.circle_blocked(p, r) {
                return false;
            }
        }
        true
    }

    pub fn walkable_tile(&self, tx: i32, ty: i32) -> bool {
        self.in_bounds(tx, ty) && !self.blocks_move(tx, ty)
    }

    pub fn nearest_free(&self, t: (i32, i32), maxr: i32) -> Option<(i32, i32)> {
        if self.walkable_tile(t.0, t.1) {
            return Some(t);
        }
        for r in 1..=maxr {
            let mut best: Option<((i32, i32), i32)> = None;
            for dy in -r..=r {
                for dx in -r..=r {
                    if dx.abs().max(dy.abs()) != r {
                        continue;
                    }
                    let (x, y) = (t.0 + dx, t.1 + dy);
                    if self.walkable_tile(x, y) {
                        let d = dx * dx + dy * dy;
                        if best.map_or(true, |b| d < b.1) {
                            best = Some(((x, y), d));
                        }
                    }
                }
            }
            if let Some((t, _)) = best {
                return Some(t);
            }
        }
        None
    }

    fn near_wall(&self, tx: i32, ty: i32) -> bool {
        self.tile(tx + 1, ty) == Tile::Wall
            || self.tile(tx - 1, ty) == Tile::Wall
            || self.tile(tx, ty + 1) == Tile::Wall
            || self.tile(tx, ty - 1) == Tile::Wall
    }

    /// A* over the tile grid. Returns tile-center waypoints (start excluded).
    pub fn find_path(&self, from: V2, to: V2) -> Option<Vec<V2>> {
        let s = self.nearest_free(self.tile_of(from), 3)?;
        let g = self.nearest_free(self.tile_of(to), 4)?;
        if s == g {
            return Some(vec![to]);
        }
        let n = (self.w * self.h) as usize;
        let mut cost = vec![f32::INFINITY; n];
        let mut prev = vec![u32::MAX; n];
        let mut open = BinaryHeap::new();
        let si = self.idx(s.0, s.1);
        let gi = self.idx(g.0, g.1);
        cost[si] = 0.0;
        open.push(Node { f: 0.0, i: si });
        let mut expanded = 0;
        const DIRS: [(i32, i32); 8] =
            [(1, 0), (-1, 0), (0, 1), (0, -1), (1, 1), (1, -1), (-1, 1), (-1, -1)];
        let mut found = false;
        while let Some(Node { i, .. }) = open.pop() {
            if i == gi {
                found = true;
                break;
            }
            expanded += 1;
            if expanded > 9000 {
                break;
            }
            let cx = (i as i32) % self.w;
            let cy = (i as i32) / self.w;
            let cc = cost[i];
            for (dx, dy) in DIRS {
                let nx = cx + dx;
                let ny = cy + dy;
                if !self.walkable_tile(nx, ny) {
                    continue;
                }
                if dx != 0 && dy != 0 && (!self.walkable_tile(cx + dx, cy) || !self.walkable_tile(cx, cy + dy)) {
                    continue;
                }
                let step = if dx != 0 && dy != 0 { 1.414 } else { 1.0 };
                let pen = if self.near_wall(nx, ny) { 0.45 } else { 0.0 };
                let nc = cc + step + pen;
                let ni = self.idx(nx, ny);
                if nc < cost[ni] {
                    cost[ni] = nc;
                    prev[ni] = i as u32;
                    let hx = (nx - g.0).abs() as f32;
                    let hy = (ny - g.1).abs() as f32;
                    let h = (hx + hy) - 0.586 * hx.min(hy);
                    open.push(Node { f: nc + h, i: ni });
                }
            }
        }
        if !found {
            return None;
        }
        let mut path = Vec::new();
        let mut c = gi;
        while c != si {
            let t = ((c as i32) % self.w, (c as i32) / self.w);
            path.push(self.tile_center(t));
            c = prev[c] as usize;
        }
        path.reverse();
        if let Some(last) = path.last_mut() {
            if self.tile_of(to) == g && !self.circle_blocked(to, 9.0) {
                *last = to;
            }
        }
        Some(path)
    }

    /// Number of walkable tiles reachable (4-connected) from t.
    fn reach_count(&self, t: (i32, i32)) -> usize {
        let mut seen = vec![false; (self.w * self.h) as usize];
        let mut stack = vec![t];
        seen[self.idx(t.0, t.1)] = true;
        let mut c = 0;
        while let Some((x, y)) = stack.pop() {
            c += 1;
            for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                let (nx, ny) = (x + dx, y + dy);
                if self.walkable_tile(nx, ny) {
                    let i = self.idx(nx, ny);
                    if !seen[i] {
                        seen[i] = true;
                        stack.push((nx, ny));
                    }
                }
            }
        }
        c
    }

    fn walkable_total(&self) -> usize {
        let mut c = 0;
        for y in 0..self.h {
            for x in 0..self.w {
                if self.walkable_tile(x, y) {
                    c += 1;
                }
            }
        }
        c
    }

    fn near_door(&self, tx: i32, ty: i32, r: i32) -> bool {
        self.doors.iter().any(|d| {
            let dt = self.tile_of(*d);
            (dt.0 - tx).abs() <= r && (dt.1 - ty).abs() <= r
        })
    }

    fn add_obj(&mut self, kind: ObjKind, tx: i32, ty: i32, rng: &mut Rng) {
        let hp = match kind {
            ObjKind::Crate => 60.0,
            ObjKind::Barrel => 25.0,
        };
        let i = self.objs.len();
        self.objs.push(Obj { kind, tx, ty, hp, alive: true, seed: rng.f() });
        let ix = self.idx(tx, ty);
        self.obj_at[ix] = i as i32;
    }

    /// Try to place something solid; revert if it would cut the level in two.
    fn try_place(&mut self, kind: Option<ObjKind>, tx: i32, ty: i32, rng: &mut Rng) -> bool {
        if !self.walkable_tile(tx, ty) {
            return false;
        }
        let spawn_t = (self.spawn.0, (self.spawn.1 + self.spawn.3) / 2);
        let before = self.walkable_total();
        let ix = self.idx(tx, ty);
        match kind {
            Some(k) => self.add_obj(k, tx, ty, rng),
            None => self.tiles[ix] = Tile::Wall,
        }
        let ok = self.reach_count(spawn_t) == before - 1;
        if !ok {
            match kind {
                Some(_) => {
                    self.objs.pop();
                    self.obj_at[ix] = -1;
                }
                None => self.tiles[ix] = Tile::Floor,
            }
        }
        ok
    }

    pub fn generate(p: &GenParams) -> Map {
        let mut rng = Rng::new(p.seed);
        let n = p.rooms.clamp(1, 20);
        let mut cols = ((n as f32 * 1.6).sqrt().ceil() as i32).max(1);
        cols = cols.min(n as i32);
        let rows = ((n as i32 + cols - 1) / cols).max(1);

        // choose which grid cells become rooms (random growth from the entrance cell)
        let cell_i = |cx: i32, cy: i32| (cy * cols + cx) as usize;
        let mut used = vec![false; (cols * rows) as usize];
        let start = (0, rows / 2);
        used[cell_i(start.0, start.1)] = true;
        let mut count = 1;
        while count < n {
            let mut frontier = Vec::new();
            for cy in 0..rows {
                for cx in 0..cols {
                    if used[cell_i(cx, cy)] {
                        continue;
                    }
                    let adj = [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|(dx, dy)| {
                        let (x, y) = (cx + dx, cy + dy);
                        x >= 0 && y >= 0 && x < cols && y < rows && used[cell_i(x, y)]
                    });
                    if adj {
                        frontier.push((cx, cy));
                    }
                }
            }
            if frontier.is_empty() {
                break;
            }
            let (cx, cy) = frontier[rng.below(frontier.len())];
            used[cell_i(cx, cy)] = true;
            count += 1;
        }

        let bw = cols * CW + 1;
        let bh = rows * CH + 1;
        let yard_w = 12;
        let margin = 3;
        let w = yard_w + bw + margin;
        let h = bh + 2 * margin;
        let bx = yard_w;
        let by = margin;

        let mut m = Map {
            w,
            h,
            tiles: vec![Tile::Yard; (w * h) as usize],
            room_of: vec![-1; (w * h) as usize],
            objs: Vec::new(),
            obj_at: vec![-1; (w * h) as usize],
            rooms: Vec::new(),
            waypoints: Vec::new(),
            doors: Vec::new(),
            spawn: (2, 0, 5, 0),
        };
        // fence around the map
        for y in 0..h {
            for x in 0..w {
                if x == 0 || y == 0 || x == w - 1 || y == h - 1 {
                    let i = m.idx(x, y);
                    m.tiles[i] = Tile::Wall;
                }
            }
        }
        // building block, solid by default
        for y in by..by + bh {
            for x in bx..bx + bw {
                let i = m.idx(x, y);
                m.tiles[i] = Tile::Wall;
            }
        }
        // carve rooms
        let mut cell_room = vec![usize::MAX; (cols * rows) as usize];
        for cy in 0..rows {
            for cx in 0..cols {
                if !used[cell_i(cx, cy)] {
                    continue;
                }
                let x0 = bx + cx * CW + 1;
                let y0 = by + cy * CH + 1;
                let x1 = bx + cx * CW + CW - 1;
                let y1 = by + cy * CH + CH - 1;
                let id = m.rooms.len();
                cell_room[cell_i(cx, cy)] = id;
                m.rooms.push(Room { id, x0, y0, x1, y1, cell: (cx, cy) });
                for y in y0..=y1 {
                    for x in x0..=x1 {
                        let i = m.idx(x, y);
                        m.tiles[i] = Tile::Floor;
                        m.room_of[i] = id as i16;
                    }
                }
            }
        }

        // doors: spanning tree + a few extra loops so there are flanking routes
        struct Edge {
            a: (i32, i32),
            b: (i32, i32),
            horiz: bool, // true: a->b is left/right neighbours
        }
        let mut edges = Vec::new();
        for cy in 0..rows {
            for cx in 0..cols {
                if !used[cell_i(cx, cy)] {
                    continue;
                }
                if cx + 1 < cols && used[cell_i(cx + 1, cy)] {
                    edges.push(Edge { a: (cx, cy), b: (cx + 1, cy), horiz: true });
                }
                if cy + 1 < rows && used[cell_i(cx, cy + 1)] {
                    edges.push(Edge { a: (cx, cy), b: (cx, cy + 1), horiz: false });
                }
            }
        }
        rng.shuffle(&mut edges);
        let mut parent: Vec<usize> = (0..(cols * rows) as usize).collect();
        fn find(p: &mut Vec<usize>, x: usize) -> usize {
            let mut r = x;
            while p[r] != r {
                r = p[r];
            }
            let mut c = x;
            while p[c] != r {
                let nx = p[c];
                p[c] = r;
                c = nx;
            }
            r
        }
        for e in &edges {
            let ra = find(&mut parent, cell_i(e.a.0, e.a.1));
            let rb = find(&mut parent, cell_i(e.b.0, e.b.1));
            let carve = if ra != rb {
                parent[ra] = rb;
                true
            } else {
                rng.chance(0.4)
            };
            if !carve {
                continue;
            }
            if e.horiz {
                let wx = bx + e.b.0 * CW; // wall line between the two cells
                let ylo = by + e.a.1 * CH + 1;
                let yc = ylo + rng.irange(2, CH - 5);
                for dy in 0..2 {
                    let i = m.idx(wx, yc + dy);
                    m.tiles[i] = Tile::Floor;
                }
                m.doors.push(v2(wx as f32 * TS + TS * 0.5, (yc + 1) as f32 * TS));
            } else {
                let wy = by + e.b.1 * CH;
                let xlo = bx + e.a.0 * CW + 1;
                let xc = xlo + rng.irange(2, CW - 5);
                for dx in 0..2 {
                    let i = m.idx(xc + dx, wy);
                    m.tiles[i] = Tile::Floor;
                }
                m.doors.push(v2((xc + 1) as f32 * TS, wy as f32 * TS + TS * 0.5));
            }
        }

        // front entrance (3 wide) on the left wall of the start cell, plus back doors
        let ymid = by + start.1 * CH + CH / 2;
        for dy in -1..=1 {
            let i = m.idx(bx, ymid + dy);
            m.tiles[i] = Tile::Floor;
        }
        m.doors.push(v2(bx as f32 * TS + TS * 0.5, (ymid as f32 + 0.5) * TS));
        m.spawn = (2, ymid - 4, 5, ymid + 4);
        let mut back_cells = Vec::new();
        for cy in 0..rows {
            for cx in 0..cols {
                if !used[cell_i(cx, cy)] || (cx, cy) == start {
                    continue;
                }
                if cx == cols - 1 {
                    back_cells.push((cx, cy, 0));
                }
                if cy == 0 {
                    back_cells.push((cx, cy, 1));
                }
                if cy == rows - 1 {
                    back_cells.push((cx, cy, 2));
                }
            }
        }
        rng.shuffle(&mut back_cells);
        let want_back = if n >= 8 { 2 } else if n >= 3 { 1 } else { 0 };
        for &(cx, cy, side) in back_cells.iter().take(want_back) {
            match side {
                0 => {
                    let wx = bx + (cx + 1) * CW;
                    let yc = by + cy * CH + 1 + rng.irange(2, CH - 5);
                    for dy in 0..2 {
                        let i = m.idx(wx, yc + dy);
                        m.tiles[i] = Tile::Floor;
                    }
                    m.doors.push(v2(wx as f32 * TS + TS * 0.5, (yc + 1) as f32 * TS));
                }
                1 => {
                    let wy = by + cy * CH;
                    let xc = bx + cx * CW + 1 + rng.irange(2, CW - 5);
                    for dx in 0..2 {
                        let i = m.idx(xc + dx, wy);
                        m.tiles[i] = Tile::Floor;
                    }
                    m.doors.push(v2((xc + 1) as f32 * TS, wy as f32 * TS + TS * 0.5));
                }
                _ => {
                    let wy = by + (cy + 1) * CH;
                    let xc = bx + cx * CW + 1 + rng.irange(2, CW - 5);
                    for dx in 0..2 {
                        let i = m.idx(xc + dx, wy);
                        m.tiles[i] = Tile::Floor;
                    }
                    m.doors.push(v2((xc + 1) as f32 * TS, wy as f32 * TS + TS * 0.5));
                }
            }
        }

        // pillars, crates and barrels (each placement keeps the level fully connected)
        let rooms = m.rooms.clone();
        for r in &rooms {
            let pillars = rng.irange(0, 3);
            for _ in 0..pillars {
                let x = rng.irange(r.x0 + 3, r.x1 - 4);
                let y = rng.irange(r.y0 + 3, r.y1 - 3);
                let big = rng.chance(0.5);
                let cells: Vec<(i32, i32)> = if big {
                    vec![(x, y), (x + 1, y), (x, y + 1), (x + 1, y + 1)]
                } else {
                    vec![(x, y)]
                };
                let mut placed = Vec::new();
                for (cx, cy) in cells {
                    if !m.near_door(cx, cy, 2) && m.try_place(None, cx, cy, &mut rng) {
                        placed.push((cx, cy));
                    }
                }
                let _ = placed;
            }
            let (crate_n, barrel_n) = match p.clutter {
                0 => (rng.irange(1, 3), rng.irange(0, 1)),
                1 => (rng.irange(3, 6), rng.irange(1, 2)),
                _ => (rng.irange(6, 11), rng.irange(2, 4)),
            };
            for _ in 0..crate_n {
                let mut tries = 0;
                while tries < 12 {
                    tries += 1;
                    let x = rng.irange(r.x0, r.x1);
                    let y = rng.irange(r.y0, r.y1);
                    if m.near_door(x, y, 2) {
                        continue;
                    }
                    if m.try_place(Some(ObjKind::Crate), x, y, &mut rng) {
                        // sometimes a small cluster
                        let (dx, dy) = [(1, 0), (0, 1), (-1, 0), (0, -1)][rng.below(4)];
                        if rng.chance(0.45) && !m.near_door(x + dx, y + dy, 2) {
                            m.try_place(Some(ObjKind::Crate), x + dx, y + dy, &mut rng);
                        }
                        break;
                    }
                }
            }
            for _ in 0..barrel_n {
                let mut tries = 0;
                while tries < 12 {
                    tries += 1;
                    let x = rng.irange(r.x0, r.x1);
                    let y = rng.irange(r.y0, r.y1);
                    if m.near_door(x, y, 2) {
                        continue;
                    }
                    if m.try_place(Some(ObjKind::Barrel), x, y, &mut rng) {
                        break;
                    }
                }
            }
        }
        // yard clutter (keeps the squad spawn zone clear)
        let yard_n = match p.clutter {
            0 => 6,
            1 => 12,
            _ => 22,
        };
        for _ in 0..yard_n {
            for _ in 0..10 {
                let x = rng.irange(8, w - 2);
                let y = rng.irange(1, h - 2);
                if m.tile(x, y) != Tile::Yard || m.near_door(x, y, 3) {
                    continue;
                }
                // explosive barrels stay well clear of the squad's drop-off point
                let kind = if x >= 14 && rng.chance(0.25) { ObjKind::Barrel } else { ObjKind::Crate };
                if m.try_place(Some(kind), x, y, &mut rng) {
                    break;
                }
            }
        }

        // sweep waypoints for the squad AI (and patrol points for enemies)
        for r in &rooms {
            let mut y = r.y0 + 2;
            while y <= r.y1 - 2 {
                let mut x = r.x0 + 2;
                while x <= r.x1 - 2 {
                    if let Some(t) = m.nearest_free((x, y), 2) {
                        if m.room_of[m.idx(t.0, t.1)] == r.id as i16 {
                            let pos = m.tile_center(t);
                            m.waypoints.push(Waypoint { pos, room: r.id });
                        }
                    }
                    x += 4;
                }
                y += 4;
            }
        }
        m
    }

    /// Random walkable position inside a room (tile center).
    pub fn random_in_room(&self, room: usize, rng: &mut Rng) -> Option<V2> {
        let r = &self.rooms[room];
        for _ in 0..30 {
            let x = rng.irange(r.x0 + 1, r.x1 - 1);
            let y = rng.irange(r.y0 + 1, r.y1 - 1);
            if self.walkable_tile(x, y) && !self.near_door(x, y, 1) {
                return Some(self.tile_center((x, y)));
            }
        }
        None
    }
}
