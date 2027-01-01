//! A small XState-v5-subset interpreter over JSON chart definitions.
//! Supports hierarchy, parallel regions, shallow and deep history, named guards, named actions,
//! final states and run-to-completion of one event. No timers, no eventless or delayed transitions.
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Atomic,
    Compound,
    Parallel,
    Final,
    History { deep: bool },
}

#[derive(Debug, Clone)]
pub struct Trans {
    pub targets: Vec<String>,
    pub guard: Option<String>,
    pub actions: Vec<String>,
    pub reenter: bool,
}

#[derive(Debug, Clone)]
pub struct Node {
    pub key: String,
    pub path: String,
    pub parent: Option<usize>,
    pub kind: Kind,
    pub initial: Option<String>,
    pub children: Vec<usize>,
    pub on: Vec<(String, Vec<Trans>)>,
    pub entry: Vec<String>,
    pub exit: Vec<String>,
    pub history_target: Option<String>,
}

#[derive(Debug, Clone)]
pub struct Chart {
    pub id: String,
    pub nodes: Vec<Node>,
}

/// Persistable state: active leaves, saved history, free-form context.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Snapshot {
    pub value: Vec<String>,
    #[serde(default)]
    pub history: BTreeMap<String, Vec<String>>,
    #[serde(default)]
    pub context: Value,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Step {
    pub before: Vec<String>,
    pub after: Snapshot,
    pub actions: Vec<String>,
    /// Every guard evaluated while choosing transitions, with its result (logged for replay).
    pub guards: BTreeMap<String, bool>,
}

fn strs(v: Option<&Value>) -> Vec<String> {
    match v {
        Some(Value::String(s)) => vec![s.clone()],
        Some(Value::Array(a)) => a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect(),
        _ => vec![],
    }
}

fn parse_trans(v: &Value) -> Result<Trans, String> {
    match v {
        Value::String(s) => Ok(Trans { targets: vec![s.clone()], guard: None, actions: vec![], reenter: false }),
        Value::Object(o) => Ok(Trans {
            targets: strs(o.get("target")),
            guard: o.get("guard").and_then(Value::as_str).map(str::to_string),
            actions: strs(o.get("actions")),
            reenter: o.get("reenter").and_then(Value::as_bool).unwrap_or(false),
        }),
        _ => Err(format!("bad transition {v}")),
    }
}

impl Chart {
    pub fn from_json(v: &Value) -> Result<Chart, String> {
        let id = v.get("id").and_then(Value::as_str).ok_or("chart needs an id")?.to_string();
        let mut c = Chart { id: id.clone(), nodes: vec![] };
        c.add(&id, &id, None, v)?;
        c.check()?;
        Ok(c)
    }

    fn add(&mut self, key: &str, path: &str, parent: Option<usize>, v: &Value) -> Result<usize, String> {
        let states = v.get("states").and_then(Value::as_object);
        let kind = match v.get("type").and_then(Value::as_str) {
            Some("parallel") => Kind::Parallel,
            Some("final") => Kind::Final,
            Some("history") => Kind::History { deep: v.get("history").and_then(Value::as_str) == Some("deep") },
            Some(t) if t != "atomic" && t != "compound" => return Err(format!("{path}: unsupported type {t}")),
            _ if states.is_some_and(|s| !s.is_empty()) => Kind::Compound,
            _ => Kind::Atomic,
        };
        let mut on = vec![];
        if let Some(o) = v.get("on").and_then(Value::as_object) {
            for (ev, t) in o {
                let list = match t {
                    Value::Array(a) => a.iter().map(parse_trans).collect::<Result<Vec<_>, _>>()?,
                    x => vec![parse_trans(x)?],
                };
                on.push((ev.clone(), list));
            }
        }
        let idx = self.nodes.len();
        self.nodes.push(Node {
            key: key.to_string(),
            path: path.to_string(),
            parent,
            kind,
            initial: v.get("initial").and_then(Value::as_str).map(str::to_string),
            children: vec![],
            on,
            entry: strs(v.get("entry")),
            exit: strs(v.get("exit")),
            history_target: v.get("target").and_then(Value::as_str).map(str::to_string),
        });
        for (k, child) in states.into_iter().flatten() {
            let c = self.add(k, &format!("{path}.{k}"), Some(idx), child)?;
            self.nodes[idx].children.push(c);
        }
        Ok(idx)
    }

    fn check(&self) -> Result<(), String> {
        for (i, n) in self.nodes.iter().enumerate() {
            if n.kind == Kind::Compound {
                let init = n.initial.as_deref().ok_or_else(|| format!("{}: compound state needs initial", n.path))?;
                self.child(i, init).ok_or_else(|| format!("{}: initial {init} not found", n.path))?;
            }
            for (_, ts) in &n.on {
                for t in ts {
                    for tg in &t.targets {
                        self.resolve(i, tg)?;
                    }
                }
            }
        }
        Ok(())
    }

    fn child(&self, i: usize, key: &str) -> Option<usize> {
        self.nodes[i].children.iter().copied().find(|&c| self.nodes[c].key == key)
    }

    fn walk(&self, from: usize, path: &str) -> Option<usize> {
        path.split('.').try_fold(from, |at, k| self.child(at, k))
    }

    /// Resolve a target string as XState does: `#id.path`, `.child`, or a sibling path.
    pub fn resolve(&self, src: usize, t: &str) -> Result<usize, String> {
        let found = if let Some(rest) = t.strip_prefix('#') {
            match rest.split_once('.') {
                Some((id, p)) if id == self.id => self.walk(0, p),
                None if rest == self.id => Some(0),
                _ => None,
            }
        } else if let Some(rest) = t.strip_prefix('.') {
            self.walk(src, rest)
        } else {
            self.nodes[src].parent.and_then(|p| self.walk(p, t))
        };
        found.ok_or_else(|| format!("{}: target {t} not found", self.nodes[src].path))
    }

    pub fn index(&self, path: &str) -> Option<usize> {
        self.nodes.iter().position(|n| n.path == path)
    }

    fn ancestors(&self, mut i: usize) -> Vec<usize> {
        let mut out = vec![];
        while let Some(p) = self.nodes[i].parent {
            out.push(p);
            i = p;
        }
        out
    }

    fn is_desc(&self, i: usize, of: usize) -> bool {
        self.ancestors(i).contains(&of)
    }

    fn is_leaf(&self, i: usize) -> bool {
        matches!(self.nodes[i].kind, Kind::Atomic | Kind::Final)
    }

    fn leaves(&self, set: &BTreeSet<usize>) -> Vec<String> {
        set.iter().filter(|&&i| self.is_leaf(i)).map(|&i| self.nodes[i].path.clone()).collect()
    }

    fn active(&self, s: &Snapshot) -> Result<BTreeSet<usize>, String> {
        let mut set = BTreeSet::new();
        for p in &s.value {
            let i = self.index(p).ok_or_else(|| format!("unknown state {p}"))?;
            set.insert(i);
            set.extend(self.ancestors(i));
        }
        Ok(set)
    }

    /// The starting snapshot, with the given context.
    pub fn initial(&self, context: Value) -> Snapshot {
        let mut set = BTreeSet::from([0]);
        let hist = BTreeMap::new();
        self.complete(0, &mut set, &hist);
        Snapshot { value: self.leaves(&set), history: hist, context }
    }

    /// Fill in default descendants of `i` (initial children, every parallel region, history).
    fn complete(&self, i: usize, set: &mut BTreeSet<usize>, hist: &BTreeMap<String, Vec<String>>) {
        let n = &self.nodes[i];
        match n.kind {
            Kind::Parallel => {
                for &c in &n.children {
                    if !matches!(self.nodes[c].kind, Kind::History { .. }) {
                        set.insert(c);
                        self.complete(c, set, hist);
                    }
                }
            }
            Kind::Compound => {
                let c = match n.children.iter().copied().find(|c| set.contains(c)) {
                    Some(c) => c,
                    None => self.child(i, n.initial.as_deref().unwrap_or_default()).unwrap_or(n.children[0]),
                };
                self.enter_node(c, set, hist);
            }
            _ => {}
        }
    }

    fn enter_node(&self, c: usize, set: &mut BTreeSet<usize>, hist: &BTreeMap<String, Vec<String>>) {
        let n = &self.nodes[c];
        if let Kind::History { deep } = n.kind {
            let parent = n.parent.unwrap_or(0);
            if let Some(saved) = hist.get(&self.nodes[parent].path) {
                for p in saved {
                    if let Some(j) = self.index(p) {
                        set.insert(j);
                        for a in self.ancestors(j) {
                            if a == parent {
                                break;
                            }
                            set.insert(a);
                        }
                        if !deep {
                            self.complete(j, set, hist);
                        }
                    }
                }
                // deep leaves are complete already; make sure every saved branch is filled
                self.complete(parent, set, hist);
            } else {
                let dflt = n.history_target.as_deref().and_then(|t| self.resolve(c, t).ok()).unwrap_or_else(|| {
                    self.child(parent, self.nodes[parent].initial.as_deref().unwrap_or_default()).unwrap_or(0)
                });
                self.enter_node(dflt, set, hist);
            }
            return;
        }
        set.insert(c);
        self.complete(c, set, hist);
    }

    /// Process one event. Returns None when no enabled transition handles it.
    pub fn send(&self, s: &Snapshot, event: &str, guard: &mut dyn FnMut(&str) -> bool) -> Result<Option<Step>, String> {
        let active = self.active(s)?;
        let mut guards = BTreeMap::new();
        let mut chosen: Vec<(usize, Trans)> = vec![];
        for &leaf in active.iter().filter(|&&i| self.is_leaf(i)) {
            let chain = std::iter::once(leaf).chain(self.ancestors(leaf));
            'up: for n in chain {
                for (ev, ts) in &self.nodes[n].on {
                    if ev != event {
                        continue;
                    }
                    for t in ts {
                        let ok = match &t.guard {
                            None => true,
                            Some(g) => *guards.entry(g.clone()).or_insert_with(|| guard(g)),
                        };
                        if ok {
                            if !chosen.iter().any(|(src, _)| *src == n) {
                                chosen.push((n, t.clone()));
                            }
                            break 'up;
                        }
                    }
                }
            }
        }
        if chosen.is_empty() {
            return Ok(None);
        }
        // Drop transitions whose exit sets clash with an earlier one (document order wins).
        let mut exits: Vec<BTreeSet<usize>> = vec![];
        let mut plan = vec![];
        let mut plan_src: Vec<usize> = vec![];
        for (src, t) in chosen {
            let tg = t.targets.iter().map(|x| self.resolve(src, x)).collect::<Result<Vec<_>, _>>()?;
            let (domain, exit) = if tg.is_empty() {
                (None, BTreeSet::new())
            } else {
                let d = self.domain(src, &tg, t.reenter);
                (Some(d), active.iter().copied().filter(|&a| self.is_desc(a, d)).collect())
            };
            // XState v5 / SCXML: on a clash a transition from a descendant source preempts the earlier
            // one; otherwise the earlier (document order) wins.
            let clash: Vec<usize> = (0..exits.len()).filter(|&k| !exits[k].is_disjoint(&exit)).collect();
            if clash.iter().any(|&k| !self.is_desc(src, plan_src[k])) {
                continue;
            }
            for &k in clash.iter().rev() {
                exits.remove(k);
                plan.remove(k);
                plan_src.remove(k);
            }
            exits.push(exit);
            plan_src.push(src);
            plan.push((domain, tg, t));
        }
        let mut set = active.clone();
        let mut hist = s.history.clone();
        let mut actions = vec![];
        let all_exit: BTreeSet<usize> = exits.iter().flatten().copied().collect();
        // Save history for every exited node that owns a history child.
        for &x in &all_exit {
            for &h in &self.nodes[x].children {
                if let Kind::History { deep } = self.nodes[h].kind {
                    let saved = active
                        .iter()
                        .copied()
                        .filter(|&a| {
                            if deep {
                                self.is_leaf(a) && self.is_desc(a, x)
                            } else {
                                self.nodes[a].parent == Some(x)
                            }
                        })
                        .map(|a| self.nodes[a].path.clone())
                        .collect();
                    hist.insert(self.nodes[x].path.clone(), saved);
                }
            }
        }
        for &x in all_exit.iter().rev() {
            actions.extend(self.nodes[x].exit.iter().cloned());
            set.remove(&x);
        }
        for (_, _, t) in &plan {
            actions.extend(t.actions.iter().cloned());
        }
        let before_enter = set.clone();
        for (domain, tg, _) in &plan {
            let Some(d) = domain else { continue };
            for &t in tg {
                for a in self.ancestors(t) {
                    if a == *d || !self.is_desc(a, *d) {
                        break;
                    }
                    set.insert(a);
                }
                self.enter_node(t, &mut set, &hist);
            }
            self.complete(*d, &mut set, &hist);
        }
        for &e in set.difference(&before_enter) {
            actions.extend(self.nodes[e].entry.iter().cloned());
        }
        Ok(Some(Step {
            before: s.value.clone(),
            after: Snapshot { value: self.leaves(&set), history: hist, context: s.context.clone() },
            actions,
            guards,
        }))
    }

    fn domain(&self, src: usize, tg: &[usize], reenter: bool) -> usize {
        if !reenter && tg.iter().all(|&t| t == src || self.is_desc(t, src)) {
            return src;
        }
        for a in self.ancestors(src) {
            if tg.iter().all(|&t| self.is_desc(t, a)) {
                return a;
            }
        }
        0
    }

    /// Put one region back to its initial state (e.g. Mode restarts in normal after a restore).
    pub fn reset_region(&self, s: &Snapshot, region: &str) -> Result<Snapshot, String> {
        let r = self.index(region).ok_or_else(|| format!("unknown region {region}"))?;
        let mut set = self.active(s)?;
        set.retain(|&a| !self.is_desc(a, r));
        let empty = BTreeMap::new();
        self.complete(r, &mut set, &empty);
        Ok(Snapshot { value: self.leaves(&set), history: s.history.clone(), context: s.context.clone() })
    }

    /// Every event name the chart reacts to, sorted.
    pub fn events(&self) -> Vec<String> {
        let set: BTreeSet<String> = self.nodes.iter().flat_map(|n| n.on.iter().map(|(e, _)| e.clone())).collect();
        set.into_iter().collect()
    }

    /// Every guard name the chart uses, sorted.
    pub fn guard_names(&self) -> Vec<String> {
        let set: BTreeSet<String> = self
            .nodes
            .iter()
            .flat_map(|n| n.on.iter().flat_map(|(_, ts)| ts.iter().filter_map(|t| t.guard.clone())))
            .collect();
        set.into_iter().collect()
    }
}
