use std::path::PathBuf;

pub const NONE: u32 = u32::MAX;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Dir,
    File,
    Restricted,
    Hidden,
}

pub struct Node {
    pub name: Box<str>,
    pub size: u64,
    pub parent: u32,
    pub children: Vec<u32>,
    pub kind: Kind,
    pub files: u32,
}

#[derive(Clone, Copy, Default)]
pub struct Volume {
    pub total: u64,
    pub free: u64,
}

pub struct Tree {
    pub nodes: Vec<Node>,
    pub root_path: PathBuf,
    pub volume: Option<Volume>,
}

impl Tree {
    pub fn new(root_path: PathBuf) -> Tree {
        let name = root_path.to_string_lossy().into_owned().into_boxed_str();
        let root = Node { name, size: 0, parent: NONE, children: Vec::new(), kind: Kind::Dir, files: 0 };
        Tree { nodes: vec![root], root_path, volume: None }
    }

    pub fn add(&mut self, parent: u32, name: &str, kind: Kind, size: u64) -> u32 {
        let id = self.nodes.len() as u32;
        let files = u32::from(kind == Kind::File);
        self.nodes.push(Node { name: name.into(), size, parent, children: Vec::new(), kind, files });
        self.nodes[parent as usize].children.push(id);
        id
    }

    pub fn node(&self, id: u32) -> &Node {
        &self.nodes[id as usize]
    }

    pub fn is_container(&self, id: u32) -> bool {
        self.node(id).kind == Kind::Dir
    }

    pub fn finalize(&mut self) {
        let order = self.post_order(0);
        for id in order {
            let node = &self.nodes[id as usize];
            if node.kind == Kind::Dir {
                let (size, files) = node
                    .children
                    .iter()
                    .fold((0u64, 0u32), |(size, files), &c| (size + self.nodes[c as usize].size, files + self.nodes[c as usize].files));
                let mut children = std::mem::take(&mut self.nodes[id as usize].children);
                children.sort_by(|&a, &b| self.nodes[b as usize].size.cmp(&self.nodes[a as usize].size));
                let node = &mut self.nodes[id as usize];
                node.children = children;
                node.size = size;
                node.files = files;
            }
        }
    }

    fn post_order(&self, from: u32) -> Vec<u32> {
        let mut order = Vec::new();
        let mut stack = vec![from];
        while let Some(id) = stack.pop() {
            order.push(id);
            stack.extend(self.node(id).children.iter().copied());
        }
        order.reverse();
        order
    }

    pub fn path(&self, id: u32) -> PathBuf {
        let mut names = Vec::new();
        let mut at = id;
        while at != 0 && at != NONE {
            names.push(&*self.node(at).name);
            at = self.node(at).parent;
        }
        let mut path = self.root_path.clone();
        for name in names.into_iter().rev() {
            path.push(name);
        }
        path
    }

    pub fn ancestors(&self, id: u32) -> Vec<u32> {
        let mut chain = Vec::new();
        let mut at = id;
        while at != NONE {
            chain.push(at);
            at = self.node(at).parent;
        }
        chain.reverse();
        chain
    }

    pub fn contains(&self, ancestor: u32, id: u32) -> bool {
        let mut at = id;
        while at != NONE {
            if at == ancestor {
                return true;
            }
            at = self.node(at).parent;
        }
        false
    }

    pub fn is_attached(&self, id: u32) -> bool {
        self.contains(0, id)
    }

    pub fn depth_below(&self, ancestor: u32, id: u32) -> u32 {
        let mut depth = 0;
        let mut at = id;
        while at != ancestor && at != NONE {
            depth += 1;
            at = self.node(at).parent;
        }
        depth
    }

    pub fn remove(&mut self, id: u32) {
        let parent = self.node(id).parent;
        if id == 0 || parent == NONE {
            return;
        }
        let (size, files) = (self.node(id).size, self.node(id).files);
        self.nodes[parent as usize].children.retain(|&c| c != id);
        self.nodes[id as usize].parent = NONE;
        self.adjust_chain(parent, size, files, false);
    }

    fn adjust_chain(&mut self, from: u32, size: u64, files: u32, grow: bool) {
        let mut at = from;
        while at != NONE {
            let node = &mut self.nodes[at as usize];
            if grow {
                node.size += size;
                node.files += files;
            } else {
                node.size = node.size.saturating_sub(size);
                node.files = node.files.saturating_sub(files);
            }
            at = node.parent;
        }
        self.resort_chain(from);
    }

    fn resort_chain(&mut self, from: u32) {
        let mut at = from;
        while at != NONE {
            let mut children = std::mem::take(&mut self.nodes[at as usize].children);
            children.sort_by(|&a, &b| self.nodes[b as usize].size.cmp(&self.nodes[a as usize].size));
            self.nodes[at as usize].children = children;
            at = self.nodes[at as usize].parent;
        }
    }

    pub fn graft(&mut self, at: u32, fresh: Tree) {
        let offset = self.nodes.len() as u32 - 1;
        let remap = |id: u32| if id == 0 { at } else { id + offset };
        let (old_size, old_files) = (self.node(at).size, self.node(at).files);
        for orphan in std::mem::take(&mut self.nodes[at as usize].children) {
            self.nodes[orphan as usize].parent = NONE;
        }
        let mut fresh_nodes = fresh.nodes.into_iter();
        let fresh_root = fresh_nodes.next().expect("a tree always has a root");
        self.nodes[at as usize].children = fresh_root.children.iter().map(|&c| remap(c)).collect();
        for mut node in fresh_nodes {
            node.parent = remap(node.parent);
            for child in &mut node.children {
                *child = remap(*child);
            }
            self.nodes.push(node);
        }
        self.nodes[at as usize].size = fresh_root.size;
        self.nodes[at as usize].files = fresh_root.files;
        let parent = self.node(at).parent;
        if parent != NONE {
            self.adjust_chain(parent, old_size, old_files, false);
            self.adjust_chain(parent, fresh_root.size, fresh_root.files, true);
        }
    }

    pub fn add_hidden_space(&mut self) {
        let Some(volume) = self.volume else { return };
        let used = volume.total.saturating_sub(volume.free);
        let measured = self.node(0).size;
        let hidden = used.saturating_sub(measured);
        if hidden > volume.total / 1000 {
            self.add(0, "Hidden space", Kind::Hidden, hidden);
            self.nodes[0].size += hidden;
            self.resort_chain(0);
        }
    }
}

impl Tree {
    pub fn label(&self, id: u32) -> String {
        if id != 0 {
            return self.node(id).name.to_string();
        }
        match self.root_path.file_name() {
            Some(name) if self.root_path.parent().is_some() => name.to_string_lossy().into_owned(),
            _ => self.root_path.display().to_string(),
        }
    }
}
