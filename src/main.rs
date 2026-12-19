mod ai;
mod map;
mod math;
mod sim;

use macroquad::prelude::*;
use map::*;
use math::*;
use sim::*;

const TAU: f32 = std::f32::consts::TAU;

fn conf() -> Conf {
    Conf {
        window_title: "Outpost Sandbox - AI vs AI".to_owned(),
        window_width: 1280,
        window_height: 720,
        window_resizable: true,
        high_dpi: false,
        ..Default::default()
    }
}

fn col(r: u8, g: u8, b: u8, a: u8) -> Color {
    Color::from_rgba(r, g, b, a)
}

// ---------------------------------------------------------------- camera

#[derive(Clone, Copy)]
struct Cam {
    c: V2,
    z: f32,
    sw: f32,
    sh: f32,
}

impl Cam {
    fn w2s(&self, p: V2) -> (f32, f32) {
        ((p.x - self.c.x) * self.z + self.sw * 0.5, (p.y - self.c.y) * self.z + self.sh * 0.5)
    }
    fn s2w(&self, x: f32, y: f32) -> V2 {
        v2((x - self.sw * 0.5) / self.z + self.c.x, (y - self.sh * 0.5) / self.z + self.c.y)
    }
    fn visible(&self, p: V2, margin: f32) -> bool {
        let (x, y) = self.w2s(p);
        x > -margin && y > -margin && x < self.sw + margin && y < self.sh + margin
    }
}

fn circ(cam: &Cam, p: V2, r: f32, c: Color) {
    let (x, y) = cam.w2s(p);
    draw_circle(x, y, r * cam.z, c);
}

fn poly(cam: &Cam, p: V2, sides: u8, r: f32, rot: f32, c: Color) {
    let (x, y) = cam.w2s(p);
    draw_poly(x, y, sides, r * cam.z, rot.to_degrees(), c);
}

fn line(cam: &Cam, a: V2, b: V2, th: f32, c: Color) {
    let (x0, y0) = cam.w2s(a);
    let (x1, y1) = cam.w2s(b);
    draw_line(x0, y0, x1, y1, (th * cam.z).max(1.0), c);
}

fn quad(cam: &Cam, p: [V2; 4], c: Color) {
    let s: Vec<(f32, f32)> = p.iter().map(|q| cam.w2s(*q)).collect();
    draw_triangle(vec2(s[0].0, s[0].1), vec2(s[1].0, s[1].1), vec2(s[2].0, s[2].1), c);
    draw_triangle(vec2(s[0].0, s[0].1), vec2(s[2].0, s[2].1), vec2(s[3].0, s[3].1), c);
}

fn rect_world(cam: &Cam, x: f32, y: f32, w: f32, h: f32, c: Color) {
    let (sx, sy) = cam.w2s(v2(x, y));
    draw_rectangle(sx, sy, w * cam.z + 0.6, h * cam.z + 0.6, c);
}

fn hash2(x: i32, y: i32) -> u32 {
    let mut h = (x as u32).wrapping_mul(374761393) ^ (y as u32).wrapping_mul(668265263);
    h = (h ^ (h >> 13)).wrapping_mul(1274126177);
    h ^ (h >> 16)
}

// ---------------------------------------------------------------- drawing the world

fn draw_map(cam: &Cam, w: &World) {
    let m = &w.map;
    let tl = cam.s2w(0.0, 0.0);
    let br = cam.s2w(cam.sw, cam.sh);
    let x0 = ((tl.x / TS).floor() as i32 - 1).max(0);
    let y0 = ((tl.y / TS).floor() as i32 - 1).max(0);
    let x1 = ((br.x / TS).ceil() as i32 + 1).min(m.w - 1);
    let y1 = ((br.y / TS).ceil() as i32 + 1).min(m.h - 1);
    for ty in y0..=y1 {
        for tx in x0..=x1 {
            let t = m.tile(tx, ty);
            let h = hash2(tx, ty);
            let v = (h % 7) as i32;
            let c = match t {
                Tile::Floor => {
                    let base = if (tx + ty) % 2 == 0 { 126 } else { 120 };
                    let b = base + v - 3;
                    col(b as u8, (b + 4) as u8, (b + 8) as u8, 255)
                }
                Tile::Yard => {
                    let b = 92 + v - 3;
                    col(b as u8, (b + 5) as u8, (b + 3) as u8, 255)
                }
                Tile::Wall => col(26, 28, 32, 255),
            };
            rect_world(cam, tx as f32 * TS, ty as f32 * TS, TS, TS, c);
        }
    }
    // wall highlights on edges facing open floor
    for ty in y0..=y1 {
        for tx in x0..=x1 {
            if m.tile(tx, ty) != Tile::Wall {
                continue;
            }
            let (px, py) = (tx as f32 * TS, ty as f32 * TS);
            let hi = col(70, 74, 82, 255);
            if m.tile(tx, ty + 1) != Tile::Wall && ty + 1 < m.h {
                rect_world(cam, px, py + TS - 3.0, TS, 3.0, hi);
            }
            if m.tile(tx, ty - 1) != Tile::Wall && ty > 0 {
                rect_world(cam, px, py, TS, 3.0, hi);
            }
            if m.tile(tx + 1, ty) != Tile::Wall && tx + 1 < m.w {
                rect_world(cam, px + TS - 3.0, py, 3.0, TS, hi);
            }
            if m.tile(tx - 1, ty) != Tile::Wall && tx > 0 {
                rect_world(cam, px, py, 3.0, TS, hi);
            }
        }
    }
}

fn draw_decals(cam: &Cam, w: &World) {
    for d in &w.decals {
        if !cam.visible(d.pos, 40.0) {
            continue;
        }
        match d.kind {
            DKind::Blood => {
                let r = 110.0 + d.shade * 60.0;
                poly(cam, d.pos, 8, d.r, d.rot, col(r as u8, 8, 10, 235));
            }
            DKind::Streak => {
                let dir = V2::from_angle(d.rot);
                let r = 100.0 + d.shade * 60.0;
                line(cam, d.pos - dir * d.r, d.pos + dir * d.r * 1.6, d.r * 0.5, col(r as u8, 8, 10, 225));
            }
            DKind::Scorch => poly(cam, d.pos, 14, d.r, d.rot, col(12, 12, 14, 170)),
            DKind::Hole => circ(cam, d.pos, d.r, col(10, 10, 12, 230)),
        }
    }
}

fn draw_objects(cam: &Cam, w: &World) {
    for o in &w.map.objs {
        if !o.alive {
            continue;
        }
        let c = w.map.tile_center((o.tx, o.ty));
        if !cam.visible(c, 50.0) {
            continue;
        }
        match o.kind {
            ObjKind::Crate => {
                let hp = (o.hp / 60.0).clamp(0.0, 1.0);
                let s = TS * 0.46;
                let tint = (60.0 + 70.0 * hp) as u8;
                rect_world(cam, c.x - s, c.y - s, s * 2.0, s * 2.0, col(20, 20, 22, 255));
                rect_world(cam, c.x - s + 2.0, c.y - s + 2.0, s * 2.0 - 4.0, s * 2.0 - 4.0, col(tint, tint - 8, tint - 24, 255));
                line(cam, c + v2(-s + 3.0, -s + 3.0), c + v2(s - 3.0, s - 3.0), 2.0, col(25, 22, 18, 255));
                line(cam, c + v2(s - 3.0, -s + 3.0), c + v2(-s + 3.0, s - 3.0), 2.0, col(25, 22, 18, 255));
            }
            ObjKind::Barrel => {
                circ(cam, c, 13.0, col(15, 15, 16, 255));
                circ(cam, c, 11.0, col(150, 38, 30, 255));
                circ(cam, c, 6.5, col(110, 26, 22, 255));
                circ(cam, c + v2(-3.0, -3.0), 2.5, col(210, 130, 110, 255));
            }
        }
    }
}

fn gun_len(k: WKind) -> f32 {
    match k {
        WKind::Fists => 0.0,
        WKind::Knife => 11.0,
        WKind::Machete => 21.0,
        WKind::Baton => 18.0,
        WKind::Pistol => 13.0,
        WKind::Smg => 17.0,
        WKind::Rifle => 25.0,
        WKind::Shotgun => 23.0,
    }
}

fn draw_weapon_shape(cam: &Cam, p: V2, dir: V2, k: WKind, alpha: u8) {
    let l = gun_len(k);
    if l <= 0.0 {
        return;
    }
    let c = match k {
        WKind::Knife | WKind::Machete => col(200, 205, 210, alpha),
        WKind::Baton => col(35, 35, 40, alpha),
        _ => col(30, 30, 34, alpha),
    };
    let th = match k {
        WKind::Machete => 3.5,
        WKind::Knife => 2.0,
        WKind::Shotgun | WKind::Rifle => 3.5,
        _ => 3.0,
    };
    line(cam, p, p + dir * l, th, c);
    if k == WKind::Machete {
        line(cam, p, p + dir * 6.0, 3.5, col(60, 40, 30, alpha));
    }
}

fn head_color(k: Kind) -> Color {
    match k {
        Kind::Soldier => col(214, 208, 198, 255),
        Kind::Cop => col(216, 210, 202, 255),
        Kind::Grunt => col(206, 206, 202, 255),
        Kind::Agent => col(222, 222, 218, 255),
    }
}

fn body_color(k: Kind) -> Color {
    match k {
        Kind::Soldier => col(28, 31, 26, 255),
        Kind::Cop => col(22, 27, 42, 255),
        Kind::Grunt => col(34, 34, 36, 255),
        Kind::Agent => col(10, 10, 12, 255),
    }
}

fn draw_head(cam: &Cam, p: V2, fwd: V2, r: f32, k: Kind, flash: f32) {
    let side = fwd.perp();
    let hc = if flash > 0.0 { col(255, 190, 190, 255) } else { head_color(k) };
    circ(cam, p, r + 1.2, col(12, 12, 14, 255));
    circ(cam, p, r, hc);
    match k {
        Kind::Grunt => {
            // black X eyes on a pale bald head
            for s in [-1.0f32, 1.0] {
                let e = p + fwd * r * 0.35 + side * s * r * 0.4;
                let d = r * 0.22;
                line(cam, e + v2(-d, -d), e + v2(d, d), 1.3, col(10, 10, 10, 255));
                line(cam, e + v2(-d, d), e + v2(d, -d), 1.3, col(10, 10, 10, 255));
            }
        }
        Kind::Agent => {
            let a = p + fwd * r * 0.3 + side * r * 0.75;
            let b = p + fwd * r * 0.3 - side * r * 0.75;
            line(cam, a, b, r * 0.55, col(8, 8, 8, 255));
        }
        Kind::Soldier => {
            // olive helmet over the back of the head
            let c = p - fwd * r * 0.25;
            circ(cam, c, r * 0.95, col(58, 76, 44, 255));
            let a = p + fwd * r * 0.45 + side * r * 0.6;
            let b = p + fwd * r * 0.45 - side * r * 0.6;
            line(cam, a, b, r * 0.45, col(10, 10, 10, 255));
        }
        Kind::Cop => {
            let c = p - fwd * r * 0.15;
            circ(cam, c, r * 1.0, col(52, 88, 146, 255));
            let a = p + fwd * r * 0.55 + side * r * 0.7;
            let b = p + fwd * r * 0.55 - side * r * 0.7;
            line(cam, a, b, r * 0.5, col(160, 205, 235, 220));
        }
    }
}

fn draw_unit(cam: &Cam, u: &Unit, selected: bool, bars: bool, time: f32) {
    if !cam.visible(u.pos, 60.0) {
        return;
    }
    let r = u.radius;
    let fwd = V2::from_angle(u.ang);
    let side = fwd.perp();
    // ground ring
    let ring = if u.team == Team::Squad { col(90, 230, 130, 70) } else { col(230, 70, 60, 60) };
    circ(cam, u.pos, r + 4.0, ring);
    if selected {
        let pulse = 0.5 + 0.5 * (time * 6.0).sin();
        poly(cam, u.pos, 24, r + 8.0 + pulse * 2.0, 0.0, col(255, 255, 255, 60));
    }
    circ(cam, u.pos + v2(2.0, 3.0), r, col(0, 0, 0, 80));
    let bob = (u.anim * 2.0).sin() * 1.6 * (u.mv.len() / u.speed.max(1.0)).min(1.0);
    let pos = u.pos + side * bob * 0.4;
    // shoulders / torso
    let body = if u.hit_flash > 0.0 { col(150, 40, 40, 255) } else { body_color(u.kind) };
    line(cam, pos + side * r * 0.85, pos - side * r * 0.85, r * 1.25, col(8, 8, 8, 255));
    line(cam, pos + side * r * 0.8, pos - side * r * 0.8, r * 1.05, body);
    if u.kind == Kind::Agent {
        line(cam, pos + fwd * 1.0, pos + fwd * (r * 0.6), 2.0, col(235, 235, 235, 255));
    }
    if u.kind == Kind::Soldier {
        circ(cam, pos + side * r * 0.85, 2.2, col(120, 220, 90, 255));
    }
    // weapon arm(s)
    let hand = pos + fwd * (r * 0.5);
    let swinging = u.swing_vis > 0.0;
    if swinging {
        let t = 1.0 - (u.swing_vis / 0.28);
        let a = u.ang - 1.0 + t * 2.0;
        let d = V2::from_angle(a);
        let kind = u.swing_kind;
        let l = gun_len(kind).max(12.0);
        line(cam, pos, pos + d * (r + 4.0), 3.0, body);
        draw_weapon_shape(cam, pos + d * (r + 4.0), d, kind, 255);
        let tip = pos + d * (r + 4.0 + l);
        if kind != WKind::Fists {
            let pa = V2::from_angle(a - 0.35);
            line(cam, tip, pos + pa * (r + 4.0 + l * 0.8), 1.5, col(255, 255, 255, 120));
        }
    } else {
        let gun_active = matches!(u.gun, Some(g) if g.ammo > 0 || g.reserve > 0);
        if gun_active {
            let g = u.gun.unwrap();
            line(cam, pos, hand + fwd * 5.0, 3.0, body);
            draw_weapon_shape(cam, hand, fwd, g.kind, 255);
            if u.flash > 0.0 {
                let tip = hand + fwd * (gun_len(g.kind) + 4.0);
                poly(cam, tip, 5, 6.5 + (u.flash * 40.0), time * 20.0, col(255, 230, 120, 255));
                poly(cam, tip, 5, 3.2, 0.0, col(255, 255, 230, 255));
            }
        } else {
            line(cam, pos + side * r * 0.5, pos + fwd * (r + 2.0) + side * r * 0.4, 3.0, body);
            line(cam, pos - side * r * 0.5, pos + fwd * (r + 2.0) - side * r * 0.4, 3.0, body);
            draw_weapon_shape(cam, hand + side * r * 0.3, fwd, u.melee.kind, 255);
        }
    }
    draw_head(cam, pos + fwd * 1.5, fwd, r * 0.66, u.kind, u.hit_flash);
    if u.shield {
        let c = pos + fwd * (r + 7.0);
        let hw = 15.0;
        let t = 3.0;
        quad(
            cam,
            [c + side * hw - fwd * t, c + side * hw + fwd * t, c - side * hw + fwd * t, c - side * hw - fwd * t],
            col(170, 200, 220, 150),
        );
        line(cam, c + side * hw, c - side * hw, 2.0, col(235, 245, 255, 230));
    }
    if u.reload_t > 0.0 {
        let a = 1.0 - (u.reload_t / 2.0).clamp(0.0, 1.0);
        let (x, y) = cam.w2s(u.pos + v2(-10.0, -r - 12.0));
        draw_rectangle(x, y, 20.0 * cam.z * a.max(0.1), 2.0 * cam.z.max(1.0), col(255, 220, 80, 220));
    }
    if bars || selected || u.hit_flash > 0.0 {
        let (x, y) = cam.w2s(u.pos + v2(-14.0, -r - 8.0));
        let wpx = 28.0 * cam.z;
        let f = (u.hp / u.max_hp).clamp(0.0, 1.0);
        draw_rectangle(x - 1.0, y - 1.0, wpx + 2.0, 4.0 * cam.z.max(1.0) + 2.0, col(0, 0, 0, 200));
        let c = if u.team == Team::Squad { col(80, 220, 120, 255) } else { col(225, 70, 60, 255) };
        draw_rectangle(x, y, wpx * f, 4.0 * cam.z.max(1.0), c);
    }
}

fn draw_corpse(cam: &Cam, c: &Corpse) {
    if !cam.visible(c.pos, 40.0) {
        return;
    }
    let d = V2::from_angle(c.ang);
    let side = d.perp();
    let body = body_color(c.kind);
    line(cam, c.pos + side * 9.0, c.pos - side * 9.0, 11.0, col(8, 8, 8, 255));
    line(cam, c.pos + side * 8.0, c.pos - side * 8.0, 9.5, body);
    // limbs sprawled
    line(cam, c.pos + side * 8.0, c.pos + side * 12.0 + d * 8.0, 3.0, body);
    line(cam, c.pos - side * 8.0, c.pos - side * 11.0 - d * 7.0, 3.0, body);
    line(cam, c.pos - d * 2.0, c.pos - d * 14.0 + side * 3.0, 4.0, body);
    if c.headless {
        circ(cam, c.pos + d * 8.0, 4.0, col(130, 10, 12, 255));
    } else {
        draw_head(cam, c.pos + d * 9.0, d, 6.4, c.kind, 0.0);
    }
    // wound
    circ(cam, c.pos, 4.5, col(120, 8, 10, 230));
}

fn draw_gib(cam: &Cam, g: &Gib) {
    if !cam.visible(g.pos, 30.0) {
        return;
    }
    let d = V2::from_angle(g.ang);
    match g.kind {
        GibKind::Head(k) => {
            circ(cam, g.pos, 6.0, col(12, 12, 14, 255));
            circ(cam, g.pos, 5.0, head_color(k));
            circ(cam, g.pos + d * 2.0, 2.2, col(150, 10, 12, 255));
        }
        GibKind::Arm => {
            line(cam, g.pos - d * 6.0, g.pos + d * 6.0, 3.2, col(30, 30, 32, 255));
            circ(cam, g.pos + d * 6.0, 2.6, col(150, 10, 12, 255));
        }
        GibKind::Leg => {
            line(cam, g.pos - d * 8.0, g.pos + d * 8.0, 4.0, col(24, 24, 26, 255));
            circ(cam, g.pos - d * 8.0, 3.0, col(150, 10, 12, 255));
        }
        GibKind::Torso => {
            line(cam, g.pos - d * 6.0, g.pos + d * 6.0, 9.0, col(26, 26, 28, 255));
            circ(cam, g.pos, 5.0, col(130, 8, 10, 255));
        }
        GibKind::Meat => {
            poly(cam, g.pos, 6, g.size, g.ang, col(150, 14, 16, 255));
            circ(cam, g.pos, g.size * 0.5, col(200, 40, 40, 255));
        }
    }
}

fn draw_fx(cam: &Cam, w: &World) {
    for p in &w.parts {
        if !cam.visible(p.pos, 20.0) {
            continue;
        }
        let f = (p.life / p.max_life).clamp(0.0, 1.0);
        match p.kind {
            PKind::Blood => circ(cam, p.pos, p.size, col(170, 10, 12, 255)),
            PKind::Spark => circ(cam, p.pos, p.size * (0.5 + f), col(255, 220, 120, (255.0 * f.sqrt()) as u8)),
            PKind::Smoke => circ(cam, p.pos, p.size * (2.0 - f), col(40, 40, 44, (120.0 * f) as u8)),
            PKind::Fire => circ(cam, p.pos, p.size * (0.4 + f), col(255, (80.0 + 150.0 * f) as u8, 20, (255.0 * f) as u8)),
            PKind::Wood => poly(cam, p.pos, 4, p.size * 0.6, p.rot + p.life * 8.0, col(110, 84, 54, 255)),
            PKind::Casing => circ(cam, p.pos, 1.3, col(200, 170, 70, (255.0 * f.min(1.0)) as u8)),
        }
    }
}

fn draw_items(cam: &Cam, w: &World, time: f32) {
    for it in &w.items {
        if it.taken || !cam.visible(it.pos, 30.0) {
            continue;
        }
        let pulse = 0.5 + 0.5 * (time * 3.0 + it.pos.x).sin();
        circ(cam, it.pos, 11.0 + pulse * 2.0, col(255, 255, 255, 28));
        let d = V2::from_angle(0.5);
        draw_weapon_shape(cam, it.pos - d * 8.0, d, it.weapon.kind, 255);
        if it.weapon.kind.stats().melee {
            line(cam, it.pos - d * 8.0, it.pos + d * 8.0, 3.0, col(210, 215, 220, 255));
        }
    }
}

fn draw_blasts(cam: &Cam, w: &World) {
    for b in &w.blasts {
        let f = b.t / 0.45;
        let r = b.r * (0.3 + 0.9 * f.sqrt());
        poly(cam, b.pos, 24, r, 0.0, col(255, 170, 40, ((1.0 - f) * 150.0) as u8));
        poly(cam, b.pos, 24, r * 0.6, 0.0, col(255, 240, 180, ((1.0 - f) * 200.0) as u8));
    }
}

fn draw_bullets(cam: &Cam, w: &World) {
    for b in &w.bullets {
        if !cam.visible(b.pos, 30.0) {
            continue;
        }
        let d = b.vel.norm();
        let tail = b.pos - d * (if b.pellet { 6.0 } else { 16.0 });
        line(cam, tail, b.pos, if b.pellet { 1.2 } else { 1.8 }, col(255, 235, 150, 255));
    }
}

// ---------------------------------------------------------------- HUD

fn text_shadow(t: &str, x: f32, y: f32, s: f32, c: Color) {
    draw_text(t, x + 1.0, y + 1.0, s, col(0, 0, 0, 220));
    draw_text(t, x, y, s, c);
}

fn weapon_label(u: &Unit) -> String {
    match u.gun {
        Some(g) if g.ammo > 0 || g.reserve > 0 => {
            format!("{} {}/{}", g.kind.stats().name, g.ammo, g.reserve)
        }
        _ => u.melee.kind.stats().name.to_string(),
    }
}

fn draw_hud(w: &World, follow: Option<usize>, speed: f32, paused: bool, fps: i32) {
    let sw = screen_width();
    let sh = screen_height();
    // squad panel
    draw_rectangle(8.0, 8.0, 290.0, 22.0 + 22.0 * w.units.iter().filter(|u| u.team == Team::Squad).count() as f32, col(0, 0, 0, 140));
    text_shadow("SQUAD", 16.0, 25.0, 20.0, col(120, 240, 150, 255));
    let mut y = 46.0;
    for u in w.units.iter().filter(|u| u.team == Team::Squad) {
        let sel = follow == Some(u.id);
        let c = if !u.alive { col(120, 120, 120, 255) } else if sel { col(255, 255, 255, 255) } else { col(220, 230, 220, 255) };
        let label = if u.alive { format!("{}  {}", u.name, weapon_label(u)) } else { format!("{}  KIA", u.name) };
        text_shadow(&label, 16.0, y, 16.0, c);
        if u.alive {
            let f = (u.hp / u.max_hp).clamp(0.0, 1.0);
            draw_rectangle(210.0, y - 11.0, 80.0, 8.0, col(0, 0, 0, 200));
            draw_rectangle(211.0, y - 10.0, 78.0 * f, 6.0, col(80, 220, 120, 255));
        }
        y += 22.0;
    }
    // enemy count + time
    let hostiles = w.alive_count(Team::Hostile);
    let txt = format!("HOSTILES: {} / {}   TIME {:.0}s   KILLS {}  LOST {}", hostiles, w.stats.hostile_start, w.time, w.stats.hostile_killed, w.stats.squad_lost);
    let tw = measure_text(&txt, None, 20, 1.0).width;
    draw_rectangle(sw - tw - 24.0, 8.0, tw + 16.0, 26.0, col(0, 0, 0, 140));
    text_shadow(&txt, sw - tw - 16.0, 27.0, 20.0, col(255, 120, 110, 255));
    let sp = if paused { "PAUSED".to_string() } else { format!("{}x", speed) };
    text_shadow(&format!("speed {}   {} fps", sp, fps), sw - 190.0, 52.0, 16.0, col(200, 200, 200, 255));

    // selected unit info
    if let Some(id) = follow {
        if let Some(u) = w.units.get(id) {
            let t = format!(
                "{}  HP {:.0}/{:.0}  IQ {:.2}  {}  kills {}  [{}]",
                u.name,
                u.hp.max(0.0),
                u.max_hp,
                u.iq,
                weapon_label(u),
                u.kills,
                if u.alive { u.state.name() } else { "dead" }
            );
            let tw = measure_text(&t, None, 18, 1.0).width;
            draw_rectangle(sw * 0.5 - tw * 0.5 - 8.0, sh - 66.0, tw + 16.0, 26.0, col(0, 0, 0, 160));
            text_shadow(&t, sw * 0.5 - tw * 0.5, sh - 47.0, 18.0, col(255, 255, 255, 255));
        }
    }
    // kill feed
    let mut y = sh - 60.0 - 18.0 * w.log.len() as f32;
    for l in &w.log {
        let age = w.time - l.t;
        let a = if age > 7.0 { ((9.0 - age) / 2.0 * 255.0).clamp(0.0, 255.0) as u8 } else { 255 };
        let c = if l.text.contains("FRIENDLY") {
            col(255, 200, 60, a)
        } else if l.team == Team::Squad {
            col(255, 130, 120, a)
        } else {
            col(150, 240, 170, a)
        };
        text_shadow(&l.text, 12.0, y, 17.0, c);
        y += 18.0;
    }
    text_shadow(
        "Space pause | 1/2/3 speed | WASD/RMB pan | wheel zoom | click unit to follow | Tab next | F free cam | H bars | R restart | G new outpost | Esc menu",
        10.0,
        sh - 6.0,
        14.0,
        col(210, 210, 210, 200),
    );
    text_shadow("Sandbox (at cursor): Z grunt  X agent  C soldier  V riot cop  B barrel  E explosion", 10.0, sh - 22.0, 14.0, col(190, 190, 160, 200));

    match w.outcome {
        Outcome::Victory => {
            banner("OUTPOST CLEARED", &format!("{:.0}s  |  {} hostiles down  |  {} squad lost  |  {} gibbed  |  {} friendly kills", w.end_time, w.stats.hostile_killed, w.stats.squad_lost, w.stats.gibbed, w.stats.teamkills), col(120, 255, 150, 255));
        }
        Outcome::Defeat => {
            banner("SQUAD WIPED", &format!("{:.0}s  |  {} hostiles still alive", w.end_time, hostiles), col(255, 90, 80, 255));
        }
        Outcome::Running => {}
    }
}

fn banner(title: &str, sub: &str, c: Color) {
    let sw = screen_width();
    let sh = screen_height();
    draw_rectangle(0.0, sh * 0.30, sw, 110.0, col(0, 0, 0, 170));
    let tw = measure_text(title, None, 64, 1.0).width;
    text_shadow(title, sw * 0.5 - tw * 0.5, sh * 0.30 + 60.0, 64.0, c);
    let sw2 = measure_text(sub, None, 22, 1.0).width;
    text_shadow(sub, sw * 0.5 - sw2 * 0.5, sh * 0.30 + 94.0, 22.0, col(230, 230, 230, 255));
    let hint = "R: run it again   G: new outpost   Esc: back to setup";
    let hw = measure_text(hint, None, 18, 1.0).width;
    text_shadow(hint, sw * 0.5 - hw * 0.5, sh * 0.30 + 130.0, 18.0, col(200, 200, 200, 255));
}

// ---------------------------------------------------------------- menu

struct Menu {
    setup: Setup,
}

fn button(x: f32, y: f32, w: f32, h: f32, label: &str, hot: bool) -> bool {
    let (mx, my) = mouse_position();
    let over = mx >= x && mx <= x + w && my >= y && my <= y + h;
    let base = if hot { col(150, 40, 36, 255) } else { col(50, 54, 60, 255) };
    let c = if over { col(base.r as u8 * 0 + (base.r * 255.0) as u8 + 30, ((base.g * 255.0) as u8).saturating_add(30), ((base.b * 255.0) as u8).saturating_add(30), 255) } else { base };
    draw_rectangle(x, y, w, h, col(0, 0, 0, 255));
    draw_rectangle(x + 2.0, y + 2.0, w - 4.0, h - 4.0, c);
    let tw = measure_text(label, None, 22, 1.0).width;
    draw_text(label, x + w * 0.5 - tw * 0.5, y + h * 0.5 + 7.0, 22.0, WHITE);
    over && is_mouse_button_pressed(MouseButton::Left)
}

fn stepper(x: f32, y: f32, label: &str, value: &str) -> i32 {
    draw_text(label, x, y + 24.0, 24.0, col(225, 225, 225, 255));
    let mut r = 0;
    if button(x + 300.0, y, 34.0, 34.0, "-", false) {
        r = -1;
    }
    let tw = measure_text(value, None, 24, 1.0).width;
    draw_text(value, x + 395.0 - tw * 0.5, y + 25.0, 24.0, col(255, 220, 140, 255));
    if button(x + 456.0, y, 34.0, 34.0, "+", false) {
        r = 1;
    }
    r
}

fn cyc(v: usize, d: i32, n: usize) -> usize {
    ((v as i32 + d).rem_euclid(n as i32)) as usize
}

fn clampi(v: usize, d: i32, lo: usize, hi: usize) -> usize {
    ((v as i32 + d).clamp(lo as i32, hi as i32)) as usize
}

fn draw_menu(menu: &mut Menu) -> bool {
    clear_background(col(22, 24, 28, 255));
    let sw = screen_width();
    // backdrop splatter
    for i in 0..40 {
        let h = hash2(i, 77);
        let x = (h % 1000) as f32 / 1000.0 * sw;
        let y = ((h >> 10) % 1000) as f32 / 1000.0 * screen_height();
        draw_circle(x, y, 6.0 + (h % 23) as f32, col(90, 8, 10, 120));
    }
    let x = (sw * 0.5 - 250.0).max(20.0);
    text_shadow("OUTPOST SANDBOX", x, 70.0, 56.0, col(235, 235, 235, 255));
    text_shadow("Pick a squad, pick a target, then watch the AI fight it out. Nobody has plot armor.", x, 98.0, 20.0, col(190, 190, 190, 255));
    text_shadow("MISSION: clear the outpost - eliminate every hostile in the building", x, 124.0, 20.0, col(255, 170, 120, 255));
    let s = &mut menu.setup;
    let mut y = 150.0;
    let d = stepper(x, y, "Soldiers (high IQ, flexible)", &format!("{}", s.soldiers));
    s.soldiers = clampi(s.soldiers, d, 0, 8);
    y += 44.0;
    let d = stepper(x, y, "  Soldier weapon", SOLDIER_KITS[s.soldier_kit]);
    s.soldier_kit = cyc(s.soldier_kit, d, SOLDIER_KITS.len());
    y += 44.0;
    let d = stepper(x, y, "Riot cops (tough, shield)", &format!("{}", s.cops));
    s.cops = clampi(s.cops, d, 0, 8);
    y += 44.0;
    let d = stepper(x, y, "  Riot cop weapon", COP_KITS[s.cop_kit]);
    s.cop_kit = cyc(s.cop_kit, d, COP_KITS.len());
    y += 54.0;
    let d = stepper(x, y, "Enemies", &format!("{}", s.enemies));
    s.enemies = clampi(s.enemies, d * if is_key_down(KeyCode::LeftShift) { 5 } else { 1 }, 1, 80);
    y += 44.0;
    let d = stepper(x, y, "Enemy mix", MIX_NAMES[s.mix as usize]);
    s.mix = cyc(s.mix as usize, d, 3) as u8;
    y += 44.0;
    let d = stepper(x, y, "Rooms in the outpost", &format!("{}", s.rooms));
    s.rooms = clampi(s.rooms, d, 1, 20);
    y += 44.0;
    let d = stepper(x, y, "Clutter (crates, barrels)", CLUTTER_NAMES[s.clutter as usize]);
    s.clutter = cyc(s.clutter as usize, d, 3) as u8;
    y += 44.0;
    draw_text(&format!("Seed {}", s.seed), x, y + 24.0, 24.0, col(225, 225, 225, 255));
    if button(x + 300.0, y, 190.0, 34.0, "Randomize seed", false) {
        s.seed = (get_time() * 1000.0) as u64 % 1_000_000 + 1;
    }
    y += 64.0;
    if s.soldiers + s.cops == 0 {
        s.soldiers = 1;
    }
    let go = button(x, y, 490.0, 52.0, "DEPLOY", true) || is_key_pressed(KeyCode::Enter);
    text_shadow("Soldier: IQ ~0.85  |  Riot cop: IQ ~0.72  |  Agent: IQ ~0.58  |  Grunt: IQ ~0.33", x, y + 82.0, 18.0, col(170, 170, 170, 255));
    text_shadow("Shift+click on Enemies steps by 5.", x, y + 104.0, 16.0, col(140, 140, 140, 255));
    go
}

// ---------------------------------------------------------------- game session

struct Game {
    world: World,
    cam: V2,
    zoom: f32,
    follow: Option<usize>,
    speed: f32,
    paused: bool,
    bars: bool,
    acc: f32,
    drag: Option<(f32, f32)>,
}

fn fit_zoom(w: &World) -> f32 {
    let mw = w.map.w as f32 * TS;
    let mh = w.map.h as f32 * TS;
    (screen_width() / mw).min(screen_height() / mh) * 0.96
}

fn new_game(setup: &Setup) -> Game {
    let world = World::new(setup);
    let zoom = fit_zoom(&world);
    let cam = v2(world.map.w as f32 * TS * 0.5, world.map.h as f32 * TS * 0.5);
    Game { world, cam, zoom, follow: None, speed: 1.0, paused: false, bars: true, acc: 0.0, drag: None }
}

fn cycle_follow(g: &mut Game) {
    let n = g.world.units.len();
    if n == 0 {
        return;
    }
    let start = g.follow.map_or(0, |f| f + 1);
    for k in 0..n {
        let i = (start + k) % n;
        let u = &g.world.units[i];
        if u.alive && u.team == Team::Squad {
            g.follow = Some(i);
            if g.zoom < 1.1 {
                g.zoom = 1.6;
            }
            return;
        }
    }
}

fn update_game(g: &mut Game, setup: &mut Setup) -> bool {
    let dt = get_frame_time().min(0.05);
    let sw = screen_width();
    let sh = screen_height();
    // input
    if is_key_pressed(KeyCode::Escape) {
        return true;
    }
    if is_key_pressed(KeyCode::Space) {
        g.paused = !g.paused;
    }
    if is_key_pressed(KeyCode::Key1) {
        g.speed = 1.0;
    }
    if is_key_pressed(KeyCode::Key2) {
        g.speed = 2.0;
    }
    if is_key_pressed(KeyCode::Key3) {
        g.speed = 4.0;
    }
    if is_key_pressed(KeyCode::H) {
        g.bars = !g.bars;
    }
    if is_key_pressed(KeyCode::F) {
        g.follow = None;
    }
    if is_key_pressed(KeyCode::Tab) {
        cycle_follow(g);
    }
    if is_key_pressed(KeyCode::R) {
        *g = new_game(setup);
    }
    if is_key_pressed(KeyCode::G) {
        setup.seed = setup.seed.wrapping_add(1 + (get_time() * 1000.0) as u64 % 9973);
        *g = new_game(setup);
    }
    let (mx, my) = mouse_position();
    let cam = Cam { c: g.cam, z: g.zoom, sw, sh };
    let mworld = cam.s2w(mx, my);
    let spawn = |g: &mut Game, k: Kind| g.world.sandbox_spawn(k, mworld);
    if is_key_pressed(KeyCode::Z) {
        spawn(g, Kind::Grunt);
    }
    if is_key_pressed(KeyCode::X) {
        spawn(g, Kind::Agent);
    }
    if is_key_pressed(KeyCode::C) {
        spawn(g, Kind::Soldier);
    }
    if is_key_pressed(KeyCode::V) {
        spawn(g, Kind::Cop);
    }
    if is_key_pressed(KeyCode::B) {
        g.world.sandbox_barrel(mworld);
    }
    if is_key_pressed(KeyCode::E) {
        g.world.explode(mworld, 125.0, 150.0, None);
    }
    // zoom
    let wheel = mouse_wheel().1;
    if wheel != 0.0 {
        let before = cam.s2w(mx, my);
        g.zoom = (g.zoom * (1.0 + wheel.signum() * 0.12)).clamp(0.25, 4.0);
        if g.follow.is_none() {
            let c2 = Cam { c: g.cam, z: g.zoom, sw, sh };
            let after = c2.s2w(mx, my);
            g.cam += before - after;
        }
    }
    // click to follow
    if is_mouse_button_pressed(MouseButton::Left) {
        let mut best: Option<(usize, f32)> = None;
        for u in &g.world.units {
            if !u.alive {
                continue;
            }
            let d = u.pos.dist(mworld);
            if d < 26.0 && best.map_or(true, |b| d < b.1) {
                best = Some((u.id, d));
            }
        }
        if let Some((id, _)) = best {
            g.follow = Some(id);
        }
    }
    // pan
    let mut pan = V2::ZERO;
    if is_key_down(KeyCode::W) || is_key_down(KeyCode::Up) {
        pan.y -= 1.0;
    }
    if is_key_down(KeyCode::S) || is_key_down(KeyCode::Down) {
        pan.y += 1.0;
    }
    if is_key_down(KeyCode::A) || is_key_down(KeyCode::Left) {
        pan.x -= 1.0;
    }
    if is_key_down(KeyCode::D) || is_key_down(KeyCode::Right) {
        pan.x += 1.0;
    }
    if pan.len2() > 0.0 {
        g.follow = None;
        g.cam += pan.norm() * (700.0 / g.zoom) * dt;
    }
    if is_mouse_button_down(MouseButton::Right) {
        if let Some((px, py)) = g.drag {
            g.cam -= v2((mx - px) / g.zoom, (my - py) / g.zoom);
            g.follow = None;
        }
        g.drag = Some((mx, my));
    } else {
        g.drag = None;
    }
    // simulate (fixed step)
    if !g.paused {
        g.acc += dt * g.speed;
        let step = 1.0 / 60.0;
        let mut n = 0;
        while g.acc >= step && n < 12 {
            g.world.update(step);
            g.acc -= step;
            n += 1;
        }
        if n == 12 {
            g.acc = 0.0;
        }
    }
    // camera follow
    if let Some(id) = g.follow {
        if let Some(u) = g.world.units.get(id) {
            let k = 1.0 - (-6.0 * dt).exp();
            g.cam = g.cam.lerp(u.pos, k);
        }
    }
    false
}

fn render_game(g: &Game, fps: i32) {
    clear_background(col(10, 10, 12, 255));
    let sw = screen_width();
    let sh = screen_height();
    let mut c = g.cam;
    if g.world.shake > 0.3 {
        let s = g.world.shake.min(18.0);
        c += v2((rand::gen_range(-1.0, 1.0)) * s, (rand::gen_range(-1.0, 1.0)) * s) * (1.0 / g.zoom.max(0.5));
    }
    let cam = Cam { c, z: g.zoom, sw, sh };
    let w = &g.world;
    draw_map(&cam, w);
    draw_decals(&cam, w);
    draw_items(&cam, w, w.time);
    for cp in &w.corpses {
        draw_corpse(&cam, cp);
    }
    for gb in &w.gibs {
        draw_gib(&cam, gb);
    }
    draw_objects(&cam, w);
    for u in w.units.iter().filter(|u| u.alive) {
        draw_unit(&cam, u, g.follow == Some(u.id), g.bars, w.time);
    }
    draw_bullets(&cam, w);
    draw_blasts(&cam, w);
    draw_fx(&cam, w);
    draw_hud(w, g.follow, g.speed, g.paused, fps);
}

// ---------------------------------------------------------------- headless self-test

fn headless(runs: usize) {
    let t0 = std::time::Instant::now();
    let mut wins = 0;
    let mut total_t = 0.0;
    let mut rng = Rng::new(99);
    for r in 0..runs {
        let big = std::env::var("BIG").is_ok();
        let s = if big { Setup { soldiers: 8, cops: 8, soldier_kit: rng.below(5), cop_kit: rng.below(4), enemies: 80, mix: 1, rooms: 20, clutter: 2, seed: 500 + r as u64 } } else { Setup {
            soldiers: rng.irange(1, 5) as usize,
            cops: rng.irange(0, 3) as usize,
            soldier_kit: rng.below(5),
            cop_kit: rng.below(4),
            enemies: rng.irange(6, 24) as usize,
            mix: rng.below(3) as u8,
            rooms: rng.irange(2, 9) as usize,
            clutter: rng.below(3) as u8,
            seed: 1000 + r as u64,
        } };
        let mut w = World::new(&s);
        let mut steps = 0;
        let verbose = std::env::var("TRACE").ok().and_then(|v| v.parse::<usize>().ok()) == Some(r);
        let mut last = String::new();
        while steps < 60 * 420 && w.outcome == Outcome::Running {
            w.update(1.0 / 60.0);
            steps += 1;
            if verbose && steps % 600 == 0 {
                for u in w.units.iter().filter(|u| u.alive && u.team == Team::Squad) {
                    println!("  t={:5.0} {} tile {:?} wp {:?} state {} visited {}", w.time, u.name, w.map.tile_of(u.pos), u.wp, u.state.name(), w.wp_visited.iter().filter(|v| **v).count());
                }
            }
            if verbose {
                if let Some(l) = w.log.last() {
                    if l.text != last {
                        println!("  [{:5.1}s] {}", w.time, l.text);
                        last = l.text.clone();
                    }
                }
            }
        }
        if w.outcome == Outcome::Running && std::env::var("DUMP").is_ok() {
            for u in w.units.iter().filter(|u| u.alive) {
                let tile = w.map.tile_of(u.pos);
                println!("   alive {} {:?} pos {:?} tile {:?} state {} wp {:?} hp {:.0} stuck {:.1} path {} last_seen {:?} alert {} room {:?}", u.name, u.team, u.pos, tile, u.state.name(), u.wp, u.hp, u.stuck_t, u.path.len(), u.last_seen, u.alert, w.map.room_at(u.pos));
            }
            println!("   visited {}/{} ; tile walkable? {}", w.wp_visited.iter().filter(|v| **v).count(), w.wp_visited.len(), 0);
        }
        let res = match w.outcome {
            Outcome::Victory => {
                wins += 1;
                "WIN "
            }
            Outcome::Defeat => "LOSS",
            Outcome::Running => "TIME",
        };
        total_t += w.time;
        println!(
            "run {:2}: {} t={:5.1}s  squad {}S+{}C ({}) vs {} enemies (mix {}) rooms {} | kills {} lost {} teamkills {} gibbed {} shots {} decals {}",
            r, res, w.time, s.soldiers, s.cops, if s.soldier_kit == 4 { "melee" } else { SOLDIER_KITS[s.soldier_kit] }, s.enemies, s.mix, s.rooms,
            w.stats.hostile_killed, w.stats.squad_lost, w.stats.teamkills, w.stats.gibbed, w.stats.shots, w.decals.len()
        );
    }
    println!("{} runs, {} squad wins, avg sim time {:.1}s, wall {:.2}s", runs, wins, total_t / runs as f32, t0.elapsed().as_secs_f32());
}

// ---------------------------------------------------------------- main

async fn app(args: Vec<String>) {
    let mut menu = Menu { setup: Setup::default() };
    menu.setup.seed = (miniquad::date::now() * 1000.0) as u64 % 1_000_000 + 1;
    let mut game: Option<Game> = None;
    // --demo SECONDS out.png : run a game headlessly-ish, screenshot, quit (used for verification)
    if let Some(p) = args.iter().position(|a| a == "--demo") {
        let secs: f32 = args.get(p + 1).and_then(|s| s.parse().ok()).unwrap_or(20.0);
        let out = args.get(p + 2).cloned().unwrap_or("shot.png".into());
        let follow = args.iter().any(|a| a == "--follow");
        let mut s = Setup::default();
        s.seed = 7;
        let mut g = new_game(&s);
        let mut t = 0.0;
        while t < secs {
            g.world.update(1.0 / 60.0);
            t += 1.0 / 60.0;
        }
        if follow {
            g.follow = g.world.units.iter().position(|u| u.alive && u.team == Team::Squad);
            if let Some(id) = g.follow {
                g.cam = g.world.units[id].pos;
            }
            g.zoom = 1.5;
        }
        next_frame().await;
        render_game(&g, 60);
        next_frame().await;
        render_game(&g, 60);
        get_screen_data().export_png(&out);
        println!("saved {}", out);
        return;
    }
    loop {
        let fps = get_fps();
        if let Some(g) = game.as_mut() {
            let mut setup = menu.setup.clone();
            let back = update_game(g, &mut setup);
            menu.setup = setup;
            render_game(g, fps);
            if back {
                game = None;
            }
        } else if draw_menu(&mut menu) {
            game = Some(new_game(&menu.setup));
        }
        next_frame().await;
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if let Some(p) = args.iter().position(|a| a == "--headless") {
        let n = args.get(p + 1).and_then(|s| s.parse().ok()).unwrap_or(10);
        headless(n);
        return;
    }
    macroquad::Window::from_config(conf(), app(args));
}
