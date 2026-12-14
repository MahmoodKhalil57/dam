//! The dam: a row of columns from bank to bank, each built from twigs (height) and mud (the seal).
//!
//! - The pond only rises as high as the LOWEST column: water pours out through the gap.
//! - Bare twigs leak (a twiggy column holds back less water than its height); about one mud per twig seals it.
//! - Silt: where water seeps through loose twigs, the river slowly packs it with mud. The column seals itself
//!   but settles a little lower (twig height turns into less mud height).
//! - Structure: mud locks twigs in place and twigs reinforce mud. Material neither holds sits loose on top, and
//!   loose layers carry load: water pressure on loose twigs (growing with the square of the depth, like any dam) and
//!   their own toppling weight once stacked high; the own weight of unreinforced mud, which can stand only so tall
//!   (less when soaked). While the load beats what holds the layer, strain builds (faster the bigger the overload)
//!   and the column creaks; at the limit the top layer gives way and falls off the back of the dam as real twig
//!   bundles or mud clumps. A broken column keeps its cracks, so it fails sooner the next time.
//! - River twigs snag on the dam where the current drops them (mostly mid-river), a few per minute.
use bba_web::*;
use crate::data::*;
use bba_juice::Pop;
use crate::models::*;
use bba_core::*;
use crate::world::*;
use bevy::prelude::*;
use bevy_rapier3d::prelude::*;

pub const NCOL: usize = 12;
/// metres of height per twig bundle / per mud clump
pub const TWIG_H: f32 = 0.3;
pub const MUD_H: f32 = 0.22;
/// a column can't grow much past this river's goal height
pub fn max_h() -> f32 { lv().goal + 0.6 }
/// how tall the starting sill is (progress counts from here)
pub const START_H: f32 = 1.5 * TWIG_H + 1.5 * MUD_H;
/// the highest the pond can sit (the valley overflows above this)
pub const POND_MAX: f32 = 0.35;
pub const COL_W: f32 = DAM_HALF * 2.0 / NCOL as f32;
/// quality of twigs the river brings (chewed logs give 1 to 3)
pub const RIVER_Q: f32 = 0.7;
/// twig bundles one mud clump locks in place
pub const BIND: f32 = 1.0;
/// mud clumps one twig bundle reinforces, and the thin cap of mud any column carries without twigs
pub const HOLD: f32 = 1.4;
pub const MUD_CAP: f32 = 1.0;
/// how fast strain builds per unit of overload, per second; how fast it eases back when the load drops
pub const STRAIN_RATE: f32 = 0.25;
pub const STRAIN_EASE: f32 = 0.1;
/// strain a column keeps after its top layer breaks (the cracks stay)
pub const CRACKED: f32 = 0.3;

/// what a column is made of, where it matters which
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Piece { Twigs, Mud }
/// the top layer of a column gave way: `n` pieces of it fall behind the dam (`q`: the twigs' quality)
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fall { pub col: usize, pub piece: Piece, pub n: u32, pub q: f32 }

#[derive(Clone, Copy, Default, Debug, serde::Serialize, serde::Deserialize, PartialEq, Reflect)]
pub struct Col { pub twigs: f32, pub mud: f32, /// sum of the twigs' quality
    pub q: f32 }
impl Col {
    pub fn height(&self) -> f32 { (self.twigs * TWIG_H + self.mud * MUD_H).min(max_h()) }
    /// 0 = sealed, 1 = bare twigs
    pub fn leak(&self) -> f32 { if self.twigs <= 0.01 { 0.0 } else { clamp(1.0 - self.mud / self.twigs, 0.0, 1.0) } }
    /// the water level this column holds back (y)
    pub fn hold(&self) -> f32 { BED + self.height() * (1.0 - 0.45 * self.leak()) }
    pub fn quality(&self) -> f32 { if self.twigs > 0.01 { self.q / self.twigs } else { 1.0 } }
    /// twig bundles no mud holds in place: a loose layer on top
    pub fn loose_twigs(&self) -> f32 { (self.twigs - self.mud * BIND).max(0.0) }
    /// mud no twigs reinforce: a soft cap on top
    pub fn loose_mud(&self) -> f32 { (self.mud - self.twigs * HOLD - MUD_CAP).max(0.0) }
    /// load on the loose twig layer over what holds it (above 1 it is being pushed apart), with the pond at `water`
    pub fn twig_stress(&self, water: f32) -> f32 {
        let loose = self.loose_twigs();
        if loose < 0.05 { return 0.0; }
        let lh = loose * TWIG_H;
        let base = BED + self.height() - lh;
        // water pushes on the part of the layer it covers: force grows with the square of that depth
        let d = (water - base).clamp(0.0, lh);
        let push = 3.0 * d * d;
        // a loose stack taller than about two bundles leans and topples under its own weight
        let topple = 3.0 * (lh - 0.6).max(0.0).powi(2);
        // what holds it: the layer's weight on the column (friction) and how well the twigs interlock
        let hold = 0.4 + loose * 0.25 * (0.6 + 0.4 * self.quality().min(2.5));
        (push + topple) / hold
    }
    /// unreinforced mud's height over the most it can stand (soaked mud stands lower), with the pond at `water`
    pub fn mud_stress(&self, water: f32) -> f32 {
        let loose = self.loose_mud();
        if loose < 0.05 { return 0.0; }
        let h = loose * MUD_H;
        let soaked = water > BED + self.height() - h - 0.05;
        h / if soaked { 0.35 } else { 0.6 }
    }
    fn take(&mut self, twigs: f32, mud: f32) -> f32 {
        let t = twigs.min(self.twigs); let m = mud.min(self.mud);
        if self.twigs > 0.0 { self.q -= self.q * t / self.twigs; }
        self.twigs -= t; self.mud -= m; t + m
    }
}

#[derive(Reflect)]
pub struct Decor { pub name: String, pub rating: f32, pub color: u32, pub ent: Option<Entity> }

#[derive(Resource, Reflect)]
#[reflect(Resource)]
pub struct Dam {
    pub cols: [Col; NCOL], pub decor: Vec<Decor>, pub dirty: bool, pub best: [f32; 5],
    /// twig bundles placed (for the end screen)
    pub wedged: u32,
    /// river twigs the dam can still snag right now (refills over time)
    pub snag: f32,
    /// a saved dam to rebuild on the next level load (columns, decor)
    #[reflect(ignore)] pub pending: Option<(Vec<Col>, Vec<(String, f32, u32)>)>,
    /// structural strain per column: [loose twigs, loose mud]; a layer breaks at 1
    pub strain: [[f32; 2]; NCOL],
    ents: [Option<Entity>; NCOL], keys: [(i32, i32); NCOL], sim_t: f32, spill_t: f32,
}
impl Default for Dam {
    fn default() -> Self {
        Dam { cols: [Col::default(); NCOL], decor: vec![], dirty: true, best: [0.0; 5], wedged: 0, snag: 2.0, pending: None, strain: [[0.0; 2]; NCOL],
            ents: [None; NCOL], keys: [(-1, -1); NCOL], sim_t: 0.0, spill_t: 0.0 }
    }
}
impl Dam {
    pub fn col_x(i: usize) -> f32 { -DAM_HALF + (i as f32 + 0.5) * COL_W }
    pub fn col_at(x: f32) -> usize { clamp(((x + DAM_HALF) / COL_W).floor(), 0.0, NCOL as f32 - 1.0) as usize }
    pub fn is_empty(&self) -> bool { self.cols.iter().all(|c| c.height() < 0.05) }
    pub fn top(&self) -> f32 { BED + self.cols.iter().map(|c| c.height()).fold(0.0, f32::max) }
    pub fn back_z(&self) -> f32 { -0.6 }
    /// which column limits the pond, and the level it allows
    pub fn lowest(&self) -> (usize, f32) {
        let mut best = (0, f32::MAX);
        for (i, c) in self.cols.iter().enumerate() { let h = c.hold(); if h < best.1 { best = (i, h); } }
        best
    }
    pub fn pond(&self) -> f32 { clamp(self.lowest().1 - 0.05, BASE_WATER, POND_MAX) }
    /// how close the dam is to this river's goal (0..1): every column counts, each capped at the goal
    pub fn progress(&self) -> f32 {
        let g = lv().goal;
        self.cols.iter().map(|c| clamp((c.height() - START_H) / (g - START_H), 0.0, 1.0)).sum::<f32>() / NCOL as f32
    }
    /// every column has reached the goal
    pub fn finished(&self) -> bool { self.cols.iter().all(|c| c.height() >= lv().goal - 0.01) }
    /// the rating: mostly how much water the dam holds back, plus how much good material is in it, plus trophies
    pub fn rating(&self) -> f32 {
        let li = loc_idx();
        let pond = (self.pond() - BASE_WATER) * 400.0 * MULT[li];
        let build: f32 = self.cols.iter().map(|c| (c.twigs * TWIG_H * c.quality() + c.mud * MUD_H) * 8.0 * MULT[li].sqrt()).sum();
        (pond + build).round() + self.decor.iter().map(|d| d.rating).sum::<f32>()
    }
    /// add material to column i; false if it's already as tall as it can be
    pub fn add(&mut self, i: usize, twigs: f32, mud: f32, q: f32) -> bool {
        let c = &mut self.cols[i];
        if c.height() >= max_h() - 0.05 { return false; }
        c.twigs += twigs; c.q += twigs * q; c.mud += mud;
        self.dirty = true;
        true
    }
    /// `dt` seconds of load on every column with the pond at `water`: strain builds where a loose layer is overloaded
    /// and eases where it isn't; a layer that reaches the limit breaks off its top. Returns what fell, and the
    /// columns close to breaking (they creak).
    pub fn settle(&mut self, water: f32, dt: f32) -> (Vec<Fall>, Vec<(usize, Piece)>) {
        let (mut falls, mut creaks) = (vec![], vec![]);
        for (i, c) in self.cols.iter_mut().enumerate() {
            for (k, piece) in [Piece::Twigs, Piece::Mud].into_iter().enumerate() {
                let load = match piece { Piece::Twigs => c.twig_stress(water), Piece::Mud => c.mud_stress(water) };
                let s = &mut self.strain[i][k];
                *s = if load > 1.0 { *s + STRAIN_RATE * (load - 1.0) * dt } else { (*s - STRAIN_EASE * dt).max(0.0) };
                if *s < 1.0 { if *s > 0.55 && load > 1.0 { creaks.push((i, piece)); } continue; }
                // the top layer gives way: more of it when more of it is loose
                let loose = match piece { Piece::Twigs => c.loose_twigs(), Piece::Mud => c.loose_mud() };
                let have = match piece { Piece::Twigs => c.twigs, Piece::Mud => c.mud };
                let n = ((loose * 0.35).round() as u32).clamp(1, 3).min(have.floor() as u32);
                *s = CRACKED;
                if n == 0 { continue; }
                let q = c.quality();
                match piece { Piece::Twigs => c.take(n as f32, 0.0), Piece::Mud => c.take(0.0, n as f32) };
                falls.push(Fall { col: i, piece, n, q });
            }
        }
        if !falls.is_empty() { self.dirty = true; }
        (falls, creaks)
    }
    pub fn add_decor(&mut self, name: String, rating: f32, color: u32) { self.decor.push(Decor { name, rating, color, ent: None }); self.dirty = true; }
    /// claws and blasts tear material out of the column at x (and a little from its neighbours);
    /// returns a chunk (position, colour) for every whole bundle or clump torn loose
    pub fn damage(&mut self, a: f32, x: f32) -> Vec<(Vec3, u32)> {
        let i = Self::col_at(x);
        let mut out = vec![];
        for (j, k) in [(Some(i), 1.0), (i.checked_sub(1), 0.25), (Some(i + 1), 0.25)] {
            let Some(j) = j.filter(|j| *j < NCOL) else { continue; };
            let c = &mut self.cols[j];
            let before = c.twigs + c.mud;
            // strong twigs resist claws
            let hq = c.quality().max(0.7);
            c.take(a * 0.012 * k / hq, a * 0.01 * k);
            let after = c.twigs + c.mud;
            if after < before { self.dirty = true; }
            if before.floor() > after.floor() { out.push((Vec3::new(Self::col_x(j), BED + c.height(), 0.0), if c.leak() > 0.5 { 0x9a7040 } else { 0x5a4030 })); }
        }
        out
    }
    /// a failed defence: the raiders tear a quarter out of every column
    pub fn wreck(&mut self, frac: f32) -> Vec<(Vec3, u32)> {
        let mut out = vec![];
        for (i, c) in self.cols.iter_mut().enumerate() {
            let (t, m) = (c.twigs * frac, c.mud * frac);
            c.take(t, m);
            if t + m > 0.3 { out.push((Vec3::new(Self::col_x(i), BED + c.height(), 0.0), 0x6a4a2a)); }
        }
        self.dirty = true;
        out
    }
    /// the starting dam of a river: a low, even, sealed sill (the pond sits at the river's natural level)
    pub fn starter(&mut self) {
        for c in self.cols.iter_mut() { *c = Col { twigs: 1.5, mud: 1.5, q: 1.5 * RIVER_Q }; }
        self.dirty = true;
    }
    /// the shape of the dam for the HUD: per column [height, holds, leak] as a fraction of the goal height, plus the pond
    pub fn hud(&self) -> serde_json::Value {
        let n = |y: f32| clamp((y - BED) / lv().goal, 0.0, 1.2);
        let (lo, _) = self.lowest();
        serde_json::json!({
            "cols": self.cols.iter().map(|c| [n(BED + c.height()), n(c.hold()), c.leak()]).collect::<Vec<_>>(),
            "pond": n(self.pond()), "base": n(BASE_WATER), "max": n(POND_MAX), "low": lo, "goal": lv().goal, "prog": self.progress(), "done": self.finished(),
        })
    }
}

#[derive(Component)]
pub struct DamPart;
#[derive(Component)]
pub struct DamBody;

pub struct DamPlugin;
impl Plugin for DamPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Dam>().add_systems(Update, (reset_on_load, dam_sim.run_if(crate::net::authority), dam_sync).chain().after(LevelSet));
    }
}

fn reset_on_load(mut ev: MessageReader<LevelLoaded>, mut dam: ResMut<Dam>) {
    if ev.read().count() == 0 { return; }
    // level entities (including the dam's) are despawned by the loader
    dam.decor.clear(); dam.ents = [None; NCOL]; dam.keys = [(-1, -1); NCOL]; dam.snag = 2.0;
    if let Some((cols, decor)) = dam.pending.take() {
        for (i, c) in cols.into_iter().take(NCOL).enumerate() { dam.cols[i] = c; }
        for (n, r, c) in decor { dam.add_decor(n, r, c); }
    } else {
        dam.starter();
        if dam.wedged == 0 && loc_idx() == 0 {
            toast("the pond is only as high as <b>the lowest gap in your dam</b>. chew logs into twigs, dig mud from the dark banks, and build it up bank to bank.", false, 9000);
        }
    }
    dam.dirty = true;
}

/// silt, the structure (overloaded tops break off), the river's snag allowance, and water spilling through the lowest gap
fn dam_sim(time: Res<Time>, mut dam: ResMut<Dam>, geo: Res<Geo>, mut told: Local<[bool; 2]>, mut creak_t: Local<[f32; NCOL]>) {
    let dt = time.delta_secs().min(0.1);
    dam.snag = (dam.snag + dt / 12.0).min(3.0);
    dam.sim_t += dt;
    if dam.sim_t >= 0.5 {
        let st = dam.sim_t; dam.sim_t = 0.0;
        let wet = geo.water_up;
        let mut changed = false;
        for c in dam.cols.iter_mut() {
            // water seeping through loose twigs leaves silt behind: twigs get packed into mud
            let leak = c.leak();
            if leak > 0.0 && wet > BED + 0.3 && c.twigs > 0.3 {
                let x = 0.035 * leak * st;
                c.take(x, 0.0); c.mud += x * 0.85; changed = true;
            }
        }
        if changed { dam.dirty = true; }
        let (falls, creaks) = dam.settle(wet, st);
        for f in falls { fall_off(&dam, f, wet, &mut told); }
        for (i, piece) in creaks {
            if creak_t[i] > geo.time { continue; }
            creak_t[i] = geo.time + rand(0.8, 1.6);
            let top = Vec3::new(Dam::col_x(i) + rand(-0.3, 0.3) * COL_W, BED + dam.cols[i].height(), rand(-0.3, 0.3));
            sfx_at("creak", top, 0.0, "");
            bba_juice::puff(top, if piece == Piece::Twigs { 0x9a7a50 } else { 0x5a4030 }, 3, 1.0, 0.1);
        }
    }
    // the spill: water pours over (or through) the column that limits the pond
    dam.spill_t -= dt;
    let (lo, hold) = dam.lowest();
    if dam.spill_t <= 0.0 && geo.water_up >= hold - 0.12 && geo.water_up > BASE_WATER + 0.02 && geo.water_up < POND_MAX - 0.02 {
        dam.spill_t = 0.14;
        let p = Vec3::new(Dam::col_x(lo) + rand(-COL_W * 0.4, COL_W * 0.4), geo.water_up, 0.75);
        bba_juice::puff(p, 0xe4f6ff, 2, 1.6, 0.14);
    }
}

/// a broken top layer: real twig bundles or mud clumps tumbling off the back of the column (the water shoves loose
/// twigs over the top; unreinforced mud slumps down the back face), with the crack and the splash
fn fall_off(dam: &Dam, f: Fall, water: f32, told: &mut [bool; 2]) {
    let c = dam.cols[f.col];
    let top = BED + c.height();
    let over = (water - top + 0.3).clamp(0.0, 1.2);
    for k in 0..f.n {
        let at = Vec3::new(Dam::col_x(f.col) + rand(-0.35, 0.35) * COL_W, top + 0.25 + k as f32 * 0.25, rand(0.3, 0.5));
        let (key, vel, opts) = match f.piece {
            Piece::Twigs => ("twigs", Vec3::new(rand(-0.6, 0.6), rand(0.8, 1.6), 2.0 + over * 2.5 + rand(0.0, 1.0)), crate::things::SpawnOpts { rating: f.q, ..default() }),
            Piece::Mud => ("clump", Vec3::new(rand(-0.3, 0.3), rand(0.2, 0.6), rand(0.8, 1.6)), default()),
        };
        crate::things::queue_spawn(key, at, crate::things::SpawnOpts { vel, yaw: Some(rand(0.0, std::f32::consts::TAU)), ..opts });
    }
    let at = Vec3::new(Dam::col_x(f.col), top, 0.4);
    match f.piece {
        Piece::Twigs => { sfx_at("crack", at, 0.0, ""); bba_juice::burst(at, 0x9a7a50, 10, 3.0, 0.1); }
        Piece::Mud => { sfx_at("thud", at, 0.0, ""); bba_juice::burst(at, 0x5a4030, 12, 2.0, 0.12); }
    }
    let k = if f.piece == Piece::Twigs { 0 } else { 1 };
    if !told[k] {
        told[k] = true;
        toast(if f.piece == Piece::Twigs { "loose twigs on top of the dam gave way. <b>mud locks twigs in place</b>: about one clump per bundle." }
            else { "the mud on top slumped off. <b>mud needs twigs inside it</b> to stand tall." }, false, 5000);
    }
}

/// a column, drawn: twigs criss-crossed up its height, packed mud filling the sealed part
fn column_model(c: &Col, i: usize) -> Model {
    let mut m = Model::new();
    let h = c.height();
    if h < 0.02 { return m; }
    let sealed = h * (1.0 - c.leak()).max(c.mud * MUD_H / h.max(0.01));
    let mh = sealed.min(h).max(c.mud * MUD_H);
    if mh > 0.02 {
        let k = m.part(None, Shape::Box(COL_W * 0.98, mh, 1.0), 0x5a4030, Vec3::new(0.0, mh / 2.0, -0.1));
        m.rot(k, 0.0, 0.0, ((i as f32) * 2.7).sin() * 0.015);
        // a rounded, wet-looking top
        for j in 0..3 {
            let s = (i * 13 + j * 7) as f32;
            let b = m.part(None, Shape::Sphere(0.45, 7, 4), if j == 1 { 0x654a36 } else { 0x5a4030 }, Vec3::new((j as f32 - 1.0) * COL_W * 0.3, mh, -0.1 + (s * 1.9).sin() * 0.15));
            m.scl(b, 1.0, 0.35, 1.15);
        }
    }
    let q = c.quality();
    let tc = if q > 2.2 { 0x4b4a55 } else if q > 1.4 { 0x6e4728 } else if q > 0.9 { 0x8a5a33 } else { 0x9a7a50 };
    let n = (c.twigs.round() as usize * 3).min(42);
    for k in 0..n {
        let s = (i * 97 + k * 31) as f32;
        let y = (k as f32 + 0.5) / n as f32 * h;
        let len = 1.3 + (s * 1.7).sin().abs() * 0.9;
        let p = Vec3::new((s * 3.1).sin() * COL_W * 0.3, y, (s * 5.3).sin() * 0.45 - 0.1);
        let st = m.part(None, Shape::Cyl(0.045, 0.035, len, 5), tc, p);
        m.rot(st, (s * 2.3).sin() * 0.5, (s * 1.3).sin() * 0.8, std::f32::consts::FRAC_PI_2 + (s * 0.7).sin() * 0.35);
    }
    m
}

fn dam_sync(mut dam: ResMut<Dam>, mut geo: ResMut<Geo>, mut cmd: Commands, mut kit: ResMut<Kit>, mut meshes: ResMut<Assets<Mesh>>, mut mats: ResMut<Assets<StandardMaterial>>,
    mut first: Local<bool>) {
    if !dam.dirty { return; }
    dam.dirty = false;
    let silent = !*first; *first = true;
    for i in 0..NCOL {
        let c = dam.cols[i];
        let key = (c.twigs.round() as i32 * 100 + (c.quality() * 3.0) as i32, (c.mud * 2.0).round() as i32 + ((c.leak() * 4.0).round() as i32) * 1000);
        if dam.keys[i] == key && dam.ents[i].is_some() { continue; }
        let grew = dam.keys[i].0 >= 0 && key.0 / 100 > dam.keys[i].0 / 100;
        dam.keys[i] = key;
        if let Some(e) = dam.ents[i].take() { cmd.entity(e).despawn(); }
        let h = c.height();
        let x = Dam::col_x(i);
        let e = cmd.spawn((Transform::from_xyz(x, BED, 0.0), Visibility::default(), DamPart, LevelEnt)).id();
        spawn_model(&mut cmd, &mut kit, &mut meshes, &mut mats, e, &column_model(&c, i), false);
        if h > 0.05 {
            cmd.spawn((Collider::cuboid(COL_W / 2.0, h / 2.0 + 0.5, 0.6), Transform::from_xyz(0.0, h / 2.0 - 0.5, -0.1), RigidBody::Fixed,
                CollisionGroups::new(G_GROUND, G_THING | G_HELD), Friction::coefficient(0.5), DamBody, crate::things::Ground, ChildOf(e)));
        }
        if grew && !silent { cmd.entity(e).insert(Pop { t: 0.6, s: 1.0, dur: 0.75 }); }
        dam.ents[i] = Some(e);
    }
    let top = dam.top();
    let nd = dam.decor.len();
    for i in 0..nd {
        if dam.decor[i].ent.is_some() { continue; }
        let m = trophy(dam.decor[i].color);
        let x = -6.0 + (i % 5) as f32 * 3.0;
        let y = (BED + dam.cols[Dam::col_at(x)].height()).max(BASE_WATER);
        let e = cmd.spawn((Transform::from_xyz(x, y + 0.45, -0.25).with_scale(Vec3::splat(0.01)), Visibility::default(), DamPart, LevelEnt, Pop { t: 0.0, s: 1.5, dur: 0.5 })).id();
        spawn_model(&mut cmd, &mut kit, &mut meshes, &mut mats, e, &m, false);
        dam.decor[i].ent = Some(e);
    }
    let r = dam.rating(); let li = loc_idx(); dam.best[li] = dam.best[li].max(r);
    let was_catching = geo.catching();
    for i in 0..NCOL { geo.cols[i] = BED + dam.cols[i].height(); }
    geo.dam_n = if dam.is_empty() { 0 } else { NCOL };
    geo.dam_top = top; geo.dam_back_z = dam.back_z();
    geo.water_up_target = dam.pond();
    if silent { geo.water_up = geo.water_up_target; }
    if !silent && !was_catching && geo.catching() {
        toast("the pond rises over the old river line. <b>floating things now get stuck against your dam</b>, and fish move into your pond.", false, 6000);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn col(twigs: f32, mud: f32) -> Col { Col { twigs, mud, q: twigs * RIVER_Q } }
    fn dam_with(c: Col) -> Dam { let mut d = Dam::default(); d.starter(); d.cols[5] = c; d }
    /// the pond far below every column, and up to the top of column 5
    const DRY: f32 = BED - 1.0;
    fn wet(d: &Dam) -> f32 { BED + d.cols[5].height() }
    /// seconds until something falls (half-second steps, like the game), and what
    fn first_fall(d: &mut Dam, water: f32) -> Option<(f32, Fall)> {
        (1..=1200).find_map(|k| d.settle(water, 0.5).0.first().map(|f| (k as f32 * 0.5, *f)))
    }

    #[test]
    fn balanced_columns_stand_wet_or_dry() {
        for c in [col(1.5, 1.5), col(6.0, 6.0), col(4.0, 6.0)] {
            let mut d = dam_with(c);
            let w = wet(&d);
            assert_eq!(first_fall(&mut d, w), None, "{c:?} stands in water");
            assert_eq!(d.cols[5], c, "and keeps all its material");
        }
    }

    #[test]
    fn a_tall_bare_twig_stack_topples_its_top() {
        let mut d = dam_with(col(8.0, 0.0));
        let (t, f) = first_fall(&mut d, DRY).expect("eight loose bundles don't stand");
        assert!(t < 30.0 && f.piece == Piece::Twigs && f.n >= 1, "{t} s: {f:?}");
        assert!((d.cols[5].twigs - (8.0 - f.n as f32)).abs() < 1e-4, "the fallen bundles left the column");
        assert!((d.strain[5][0] - CRACKED).abs() < 0.1, "the cracks stay: {}", d.strain[5][0]);
    }

    #[test]
    fn water_pushes_off_loose_twigs_that_stand_dry() {
        let c = col(3.5, 1.5);
        assert_eq!(first_fall(&mut dam_with(c), DRY), None, "two loose bundles stand on a dry dam");
        let mut d = dam_with(c);
        let w = wet(&d);
        let (_, f) = first_fall(&mut d, w).expect("the pond pushes them off");
        assert_eq!(f.piece, Piece::Twigs);
    }

    #[test]
    fn a_bigger_overload_breaks_sooner() {
        let t6 = first_fall(&mut dam_with(col(6.0, 0.0)), DRY).expect("six bare bundles fall").0;
        let t9 = first_fall(&mut dam_with(col(9.0, 0.0)), DRY).expect("nine bare bundles fall").0;
        assert!(t9 < t6, "nine loose bundles break before six: {t9} s vs {t6} s");
    }

    #[test]
    fn soaked_mud_slumps_sooner_than_dry() {
        let c = col(0.0, 4.0);
        let dry = first_fall(&mut dam_with(c), DRY).expect("a tall plain mud cap slumps").0;
        let mut d = dam_with(c);
        let w = wet(&d);
        let (soaked, f) = first_fall(&mut d, w).expect("soaked too");
        assert!(soaked < dry && f.piece == Piece::Mud, "soaked {soaked} s vs dry {dry} s");
    }

    #[test]
    fn strain_eases_once_the_column_is_fixed() {
        let mut d = dam_with(col(6.0, 0.0));
        for _ in 0..3 { assert!(d.settle(DRY, 0.5).0.is_empty()); }
        assert!(d.strain[5][0] > 0.0, "the loose stack is straining");
        d.cols[5].mud = 8.0;
        for _ in 0..60 { assert!(d.settle(DRY, 0.5).0.is_empty(), "mud locked the twigs in: nothing falls"); }
        assert_eq!(d.strain[5][0], 0.0, "and the strain is gone");
    }
}
