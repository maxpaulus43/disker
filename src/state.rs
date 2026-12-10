use crate::drives::{self, Drive};
use crate::model::{Kind, NONE, Tree};
use crate::scan::{self, Engine, Job};
use crate::sunburst::{self, Hit, Layout, Petal, Target};
use crate::{format, platform};
use rune::Waker;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, channel};

pub const TOP_BAR: f32 = 52.0;
pub const SIDEBAR: f32 = 340.0;
pub const COLLECTOR: f32 = 64.0;
pub const COUNTDOWN_SECONDS: f64 = 5.0;
const ZOOM_SECONDS: f64 = 0.55;
const REVEAL_SECONDS: f64 = 0.9;
const MORPH_SECONDS: f64 = 0.6;
const FLIGHT_SECONDS: f64 = 0.45;
const NOTICE_SECONDS: f64 = 5.0;
const DRAG_THRESHOLD: f32 = 5.0;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Screen {
    Start,
    Icon,
    Scanning,
    Map,
}

#[derive(Clone, Copy)]
pub struct Anim {
    pub start: Option<f64>,
    pub duration: f64,
}

impl Anim {
    pub fn new(duration: f64) -> Anim {
        Anim { start: None, duration }
    }

    pub fn progress(&self, now: f64) -> f32 {
        self.start.map_or(0.0, |start| ((now - start) / self.duration).clamp(0.0, 1.0) as f32)
    }

    fn advance(&mut self, now: f64) -> bool {
        let start = *self.start.get_or_insert(now);
        now - start < self.duration
    }
}

pub struct ZoomAnim {
    pub layout: Layout,
    pub inward: bool,
    pub anim: Anim,
}

pub struct Morph {
    pub from: Vec<Petal>,
    pub anim: Anim,
}

#[derive(Clone, Copy, PartialEq)]
pub struct Hover {
    pub target: Target,
    pub on_map: bool,
}

pub struct Menu {
    pub node: u32,
    pub x: f32,
    pub y: f32,
}

pub struct DragState {
    pub node: u32,
    pub x: f32,
    pub y: f32,
    pub active: bool,
}

pub struct Flight {
    pub label: String,
    pub from: [f32; 2],
    pub anim: Anim,
}

pub struct Deletion {
    pub result: Receiver<Vec<(u32, Result<(), String>)>>,
}

pub struct State {
    pub screen: Screen,
    pub drives: Vec<Drive>,
    pub elevated: bool,
    pub needs_disk_permission: bool,
    pub sync: bool,
    pub pending_scan: Option<(PathBuf, Engine)>,
    pub job: Option<Job>,
    pub rescan: Option<(u32, Job)>,
    pub engine: Engine,
    pub tree: Tree,
    pub root: u32,
    pub petals: Vec<Petal>,
    pub zoom: Option<ZoomAnim>,
    pub reveal: Option<Anim>,
    pub morph: Option<Morph>,
    pub hover: Option<Hover>,
    pub pressed: Option<Hit>,
    pub expanded_group: Option<u32>,
    pub staged: Vec<u32>,
    pub collector_open: bool,
    pub permanent: bool,
    pub countdown: Option<Anim>,
    pub deletion: Option<Deletion>,
    pub menu: Option<Menu>,
    pub drag: Option<DragState>,
    pub flights: Vec<Flight>,
    pub notice: Option<(String, Anim)>,
    pub update: Option<String>,
    pub update_check: Option<std::sync::mpsc::Receiver<String>>,
    pub now: f64,
    pub window: (f32, f32),
    pub map_offset: [f32; 2],
    pub waker: Option<Waker>,
}

impl State {
    pub fn new() -> State {
        let arguments = rune::extra_args();
        let fast = arguments.iter().position(|a| a == "--fast-scan").and_then(|i| arguments.get(i + 1)).map(|p| (PathBuf::from(p), Engine::Mft));
        let positional = arguments.iter().find(|a| !a.starts_with("--") && std::path::Path::new(a).is_dir()).map(|p| (PathBuf::from(p), Engine::Walk));
        let mut state = State {
            screen: Screen::Start,
            drives: drives::list(),
            elevated: platform::is_elevated(),
            needs_disk_permission: platform::needs_disk_permission(),
            sync: std::env::var_os("DISKER_SYNC").is_some(),
            pending_scan: fast.or(positional),
            job: None,
            rescan: None,
            engine: Engine::Walk,
            tree: Tree::new(PathBuf::new()),
            root: 0,
            petals: Vec::new(),
            zoom: None,
            reveal: None,
            morph: None,
            hover: None,
            pressed: None,
            expanded_group: None,
            staged: Vec::new(),
            collector_open: false,
            permanent: false,
            countdown: None,
            deletion: None,
            menu: None,
            drag: None,
            flights: Vec::new(),
            notice: None,
            update: None,
            update_check: None,
            now: 0.0,
            window: (1200.0, 800.0),
            map_offset: [0.0, TOP_BAR],
            waker: None,
        };
        if state.sync
            && let Some((path, engine)) = state.pending_scan.take()
        {
            state.begin_scan(path, engine);
        }
        state
    }

    pub fn map_size(&self) -> (f32, f32) {
        ((self.window.0 - SIDEBAR).max(200.0), (self.window.1 - TOP_BAR - COLLECTOR).max(200.0))
    }

    pub fn geometry(&self) -> sunburst::Geometry {
        let (width, height) = self.map_size();
        sunburst::Geometry::fit(width, height)
    }

    pub fn notify(&mut self, message: impl Into<String>) {
        self.notice = Some((message.into(), Anim::new(NOTICE_SECONDS)));
    }

    pub fn begin_scan(&mut self, path: PathBuf, engine: Engine) {
        self.engine = engine;
        self.menu = None;
        if self.sync {
            let progress = std::sync::Arc::new(scan::Progress::default());
            match scan::run(&path, engine, &progress) {
                Ok(tree) => self.install(tree),
                Err(message) => self.notify(message),
            }
            return;
        }
        self.job = Some(scan::start(path, engine, self.waker.clone()));
        self.screen = Screen::Scanning;
    }

    pub fn fast_scan(&mut self, root: &str) {
        if self.elevated {
            self.begin_scan(PathBuf::from(root), Engine::Mft);
        } else if {
            rune::release_instance();
            platform::relaunch_elevated(&format!("--fast-scan {root}"))
        } {
            std::process::exit(0);
        } else {
            if crate::plain_launch() {
                rune::single_instance(crate::INSTANCE);
            }
            self.notify("Administrator access was declined, so the standard scan is running instead.");
            self.begin_scan(PathBuf::from(root), Engine::Walk);
        }
    }

    pub fn cancel_scan(&mut self) {
        if let Some(job) = self.job.take() {
            job.progress.cancel.store(true, std::sync::atomic::Ordering::Relaxed);
        }
        self.screen = Screen::Start;
    }

    pub fn install(&mut self, tree: Tree) {
        self.tree = tree;
        self.root = 0;
        self.staged.clear();
        self.hover = None;
        self.expanded_group = None;
        self.zoom = None;
        self.morph = None;
        self.collector_open = false;
        self.countdown = None;
        self.settle();
        self.reveal = Some(Anim::new(REVEAL_SECONDS));
        self.screen = Screen::Map;
    }

    pub fn go_home(&mut self) {
        self.screen = Screen::Start;
        self.drives = if self.sync { self.drives.clone() } else { drives::list() };
        if !self.sync {
            self.needs_disk_permission = platform::needs_disk_permission();
        }
        self.menu = None;
        self.countdown = None;
    }

    fn settle(&mut self) {
        self.petals = sunburst::layout(&self.tree, self.root, None).petals;
    }

    pub fn busy(&self) -> bool {
        self.zoom.is_some() || self.deletion.is_some()
    }

    pub fn drill(&mut self, node: u32) {
        if self.busy() || node == self.root || !self.tree.is_container(node) || self.tree.node(node).size == 0 {
            return;
        }
        let inward = self.tree.contains(self.root, node);
        if !inward && !self.tree.contains(node, self.root) {
            return;
        }
        let (outer, focus) = if inward { (self.root, node) } else { (node, self.root) };
        let layout = sunburst::layout(&self.tree, outer, Some(focus));
        self.root = node;
        self.hover = None;
        self.expanded_group = None;
        self.reveal = None;
        self.morph = None;
        self.settle();
        if layout.focus.is_some() {
            self.zoom = Some(ZoomAnim { layout, inward, anim: Anim::new(ZOOM_SECONDS) });
        }
    }

    pub fn go_up(&mut self) {
        let parent = self.tree.node(self.root).parent;
        if parent != NONE {
            self.drill(parent);
        }
    }

    pub fn activate(&mut self, target: Target) {
        match target {
            Target::Group(parent) => self.expanded_group = Some(parent),
            Target::Node(node) => self.drill(node),
        }
    }

    pub fn staged_root(&self, node: u32) -> Option<u32> {
        self.staged.iter().copied().find(|&staged| self.tree.contains(staged, node))
    }

    pub fn staged_bytes(&self) -> u64 {
        self.staged.iter().map(|&id| self.tree.node(id).size).sum()
    }

    pub fn collector_spot(&self) -> [f32; 2] {
        [44.0, self.window.1 - COLLECTOR / 2.0]
    }

    pub fn toggle_stage(&mut self, node: u32, from: Option<[f32; 2]>) {
        if self.countdown.is_some() || self.deletion.is_some() {
            return;
        }
        if let Some(position) = self.staged.iter().position(|&id| id == node) {
            self.staged.remove(position);
            return;
        }
        let entry = self.tree.node(node);
        if let Some(outer) = self.staged_root(node) {
            self.notify(format!("{} is already staged as part of {}.", entry.name, self.tree.node(outer).name));
            return;
        }
        if entry.kind == Kind::Hidden {
            self.notify("Hidden space cannot be deleted from here.");
            return;
        }
        if node == 0 || platform::is_protected(&self.tree.path(node)) {
            self.notify(format!("{} is protected and cannot be staged.", entry.name));
            return;
        }
        let label = format!("{}  {}", entry.name, format::bytes(entry.size));
        let tree = &self.tree;
        self.staged.retain(|&id| !tree.contains(node, id));
        self.staged.push(node);
        let from = from.unwrap_or([self.window.0 - SIDEBAR / 2.0, self.window.1 / 2.0]);
        self.flights.push(Flight { label, from, anim: Anim::new(FLIGHT_SECONDS) });
    }

    pub fn request_delete(&mut self) {
        if !self.staged.is_empty() && self.deletion.is_none() {
            self.countdown = Some(Anim::new(COUNTDOWN_SECONDS));
            self.collector_open = false;
        }
    }

    fn begin_delete(&mut self) {
        let jobs: Vec<(u32, PathBuf)> = self.staged.iter().map(|&id| (id, self.tree.path(id))).collect();
        let permanent = self.permanent;
        let work = move || -> Vec<(u32, Result<(), String>)> {
            jobs.into_iter().map(|(id, path)| (id, if permanent { platform::erase(&path) } else { platform::recycle(&path) })).collect()
        };
        if self.sync {
            let outcome = work();
            self.finish_delete(outcome);
            return;
        }
        let (sender, result) = channel();
        let waker = self.waker.clone();
        std::thread::spawn(move || {
            let _ = sender.send(work());
            if let Some(wake) = waker {
                wake();
            }
        });
        self.deletion = Some(Deletion { result });
    }

    fn finish_delete(&mut self, outcome: Vec<(u32, Result<(), String>)>) {
        let before = std::mem::take(&mut self.petals);
        let mut failures = Vec::new();
        let mut stale = None;
        let mut freed = 0u64;
        for (id, result) in outcome {
            match result {
                Ok(()) => {
                    freed += self.tree.node(id).size;
                    self.tree.remove(id);
                }
                Err(reason) => {
                    failures.push(format!("{}: {reason}", self.tree.node(id).name));
                    stale = stale.or(self.tree.is_container(id).then_some(id));
                }
            }
        }
        self.staged.clear();
        if !self.tree.is_attached(self.root) {
            self.root = 0;
        }
        if let Some(volume) = &mut self.tree.volume {
            volume.free += freed;
        }
        self.hover = None;
        self.expanded_group = None;
        self.settle();
        self.morph = Some(Morph { from: before, anim: Anim::new(MORPH_SECONDS) });
        let destination = if self.permanent { "permanently deleted".to_string() } else { format!("moved to {}", platform::TRASH_PHRASE) };
        match failures.len() {
            0 => self.notify(format!("{} {destination}.", format::bytes(freed))),
            n => self.notify(format!("{} {destination}. {n} could not be deleted — {}", format::bytes(freed), failures.join("; "))),
        }
        if let Some(folder) = stale {
            self.rescan(folder);
        }
    }

    pub fn rescan(&mut self, node: u32) {
        if self.rescan.is_some() || self.busy() {
            return;
        }
        let path = self.tree.path(node);
        if node == 0 {
            self.begin_scan(path, self.engine);
        } else if self.sync {
            let progress = std::sync::Arc::new(scan::Progress::default());
            if let Ok(fresh) = scan::run(&path, Engine::Walk, &progress) {
                self.apply_rescan(node, fresh);
            }
        } else {
            self.rescan = Some((node, scan::start(path, Engine::Walk, self.waker.clone())));
        }
    }

    fn apply_rescan(&mut self, node: u32, fresh: Tree) {
        let before = std::mem::take(&mut self.petals);
        let tree = &self.tree;
        self.staged.retain(|&id| !tree.contains(node, id) || id == node);
        self.tree.graft(node, fresh);
        if !self.tree.is_attached(self.root) {
            self.root = node;
        }
        self.hover = None;
        self.expanded_group = None;
        self.settle();
        self.morph = Some(Morph { from: before, anim: Anim::new(MORPH_SECONDS) });
        if self.notice.is_none() {
            self.notify(format!("{} rescanned.", self.tree.node(node).name));
        }
    }

    pub fn poll(&mut self, now: f64) -> bool {
        self.now = now;
        let mut active = false;
        if let Some((path, engine)) = self.pending_scan.take() {
            self.begin_scan(path, engine);
        }
        if let Some(version) = self.update_check.as_ref().and_then(|found| found.try_recv().ok()) {
            self.update = Some(version);
            self.update_check = None;
        }
        if let Some(job) = &self.job {
            match job.result.try_recv() {
                Ok(Ok(tree)) => {
                    self.job = None;
                    self.install(tree);
                }
                Ok(Err(message)) => {
                    self.job = None;
                    self.screen = Screen::Start;
                    self.notify(message);
                }
                Err(_) => {}
            }
            active = true;
        }
        if let Some((node, job)) = &self.rescan {
            let node = *node;
            match job.result.try_recv() {
                Ok(outcome) => {
                    self.rescan = None;
                    match outcome {
                        Ok(fresh) if self.tree.is_attached(node) => self.apply_rescan(node, fresh),
                        Ok(_) => {}
                        Err(message) => self.notify(message),
                    }
                }
                Err(_) => {}
            }
            active = true;
        }
        if let Some(deletion) = &self.deletion {
            if let Ok(outcome) = deletion.result.try_recv() {
                self.deletion = None;
                self.finish_delete(outcome);
            }
            active = true;
        }
        if let Some(countdown) = &mut self.countdown {
            if countdown.advance(now) {
                active = true;
            } else {
                self.countdown = None;
                self.begin_delete();
                active = true;
            }
        }
        if let Some(zoom) = &mut self.zoom {
            if !zoom.anim.advance(now) {
                self.zoom = None;
            }
            active = true;
        }
        if let Some(reveal) = &mut self.reveal {
            if !reveal.advance(now) {
                self.reveal = None;
            }
            active = true;
        }
        if let Some(morph) = &mut self.morph {
            if !morph.anim.advance(now) {
                self.morph = None;
            }
            active = true;
        }
        if !self.flights.is_empty() {
            self.flights.retain_mut(|flight| flight.anim.advance(now));
            active = true;
        }
        if let Some((_, anim)) = &mut self.notice {
            if !anim.advance(now) {
                self.notice = None;
            }
            active = true;
        }
        active
    }

    pub fn pointer_on_map(&mut self, x: f32, y: f32) {
        if self.zoom.is_some() || self.drag.as_ref().is_some_and(|d| d.active) || self.menu.is_some() {
            return;
        }
        self.hover = match sunburst::hit(&self.petals, &self.geometry(), x, y) {
            Some(Hit::Petal(target)) => Some(Hover { target, on_map: true }),
            _ => None,
        };
    }

    pub fn hit_on_map(&self, x: f32, y: f32) -> Option<Hit> {
        sunburst::hit(&self.petals, &self.geometry(), x, y)
    }

    pub fn drag_moved(&mut self, node: u32, travel: (f32, f32), point: [f32; 2]) {
        let far = travel.0.hypot(travel.1) > DRAG_THRESHOLD;
        match &mut self.drag {
            Some(drag) => {
                drag.x = point[0];
                drag.y = point[1];
            }
            None if far => {
                self.drag = Some(DragState { node, x: point[0], y: point[1], active: true });
                self.hover = None;
            }
            None => {}
        }
    }

    pub fn over_collector(&self, y: f32) -> bool {
        y >= self.window.1 - COLLECTOR
    }

    pub fn drag_released(&mut self, cancelled: bool) -> bool {
        let Some(drag) = self.drag.take() else { return false };
        if !cancelled && self.over_collector(drag.y) && !self.staged.contains(&drag.node) {
            self.toggle_stage(drag.node, Some([drag.x, drag.y]));
        }
        true
    }

    pub fn list_node(&self) -> u32 {
        match self.hover {
            Some(Hover { target: Target::Node(node), on_map: true }) if self.tree.is_container(node) => node,
            _ => self.root,
        }
    }

}

impl State {
    pub fn spot(&self, node: u32) -> Option<[f32; 2]> {
        let geometry = self.geometry();
        self.petals.iter().find(|p| p.target == Target::Node(node)).map(|petal| {
            let (sector, _) = sunburst::sector(petal, &geometry, None);
            let middle = sector.middle(&geometry);
            [middle[0] + self.map_offset[0], middle[1] + self.map_offset[1]]
        })
    }
}
