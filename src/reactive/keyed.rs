use super::{Read, Runtime, Rx, ScopeId, Signal, State, Tx};
use std::{
    any::Any,
    cell::{Cell, RefCell},
    collections::{HashMap, VecDeque},
    hash::Hash,
    rc::{Rc, Weak},
};

/// The edits needed by a structural subscriber. A reset supplies all keys
/// in current order. It occurs on first observation or after falling behind
/// the bounded change log.
#[derive(Debug, Clone, Eq, PartialEq)]
pub enum KeyDelta<K> {
    Reset(Vec<K>),
    Insert { index: usize, key: K },
    Remove { index: usize, key: K },
    Move { from: usize, to: usize },
}

/// An ordered, observable collection. Item replacement, membership and order
/// are independent dependencies. A key kept across edits keeps its [Read]
/// identity. Removing then reinserting it always creates a fresh instance.
pub struct Keyed<K, V>(State<Map<K, V>>);

impl<K, V> Copy for Keyed<K, V> {}
impl<K, V> Clone for Keyed<K, V> {
    fn clone(&self) -> Self {
        *self
    }
}

struct Entry<V> {
    value: State<V>,
    owner: Option<ScopeId>,
}

type Membership<K> = Rc<RefCell<HashMap<K, Weak<Signal>>>>;

struct Map<K, V> {
    scope: ScopeId,
    order: Vec<K>,
    items: HashMap<K, Entry<V>>,
    membership: Membership<K>,
    version: u64,
    log: VecDeque<KeyDelta<K>>,
}

const HISTORY: usize = 256;

impl<K: Clone + Hash + Eq + 'static, V: 'static> Map<K, V> {
    fn push(&mut self, change: KeyDelta<K>) {
        self.version += 1;
        if self.log.len() == HISTORY {
            self.log.pop_front();
        }
        self.log.push_back(change);
    }

    fn watch(&self, rx: &Rx, key: &K) {
        if !rx.tracking() {
            return;
        }
        let mut watches = self.membership.borrow_mut();
        let signal = watches.get(key).and_then(Weak::upgrade).unwrap_or_else(|| {
            let entries = Rc::downgrade(&self.membership);
            let watched_key = key.clone();
            let signal = Rc::new(Signal::cleanup(move || {
                if let Some(entries) = entries.upgrade() {
                    entries.borrow_mut().remove(&watched_key);
                }
            }));
            watches.insert(key.clone(), Rc::downgrade(&signal));
            signal
        });
        drop(watches);
        rx.track(&signal);
    }

    fn remove_all(rx: &mut Rx, map: &dyn Any) {
        let map = map.downcast_ref::<Self>().unwrap();
        for signal in map.membership.borrow().values().filter_map(Weak::upgrade) {
            rx.changed(&signal);
        }
        for entry in map.items.values() {
            if entry.owner.is_none()
                && let Some(item) = rx.values.remove(entry.value.id)
                && let Some(signal) = item.signal.get()
            {
                rx.changed(signal);
            }
        }
    }

    fn since(&self, version: Option<u64>) -> Vec<KeyDelta<K>> {
        if let Some(n) = version
            && let Ok(count) = usize::try_from(self.version - n)
            && count <= self.log.len()
        {
            let delta = self.log.range(self.log.len() - count..);
            // An insert followed by a removal in a single batch has no
            // corresponding live item to mount during replay.
            if !delta.clone().enumerate().any(|(i, change)| {
                if let KeyDelta::Remove { key, .. } = change {
                    delta
                        .clone()
                        .take(i)
                        .any(|prev| matches!(prev, KeyDelta::Insert { key: k, .. } if k == key))
                } else {
                    false
                }
            }) {
                return delta.cloned().collect();
            }
        }
        vec![KeyDelta::Reset(self.order.clone())]
    }
}

/// Builder for state owned by a particular keyed entry. Its values and
/// collections leave the graph when the entry is removed.
pub struct EntryScope<'a> {
    runtime: &'a mut Runtime,
    scope: ScopeId,
}

impl EntryScope<'_> {
    pub fn state<T: 'static>(&mut self, value: T) -> State<T> {
        self.runtime.state(self.scope, value)
    }

    pub fn keyed<K: Clone + Eq + Hash + 'static, V: 'static>(&mut self) -> Keyed<K, V> {
        self.runtime.keyed(self.scope)
    }
}

impl Runtime {
    pub fn keyed<K: Clone + Hash + Eq + 'static, V: 'static>(
        &mut self,
        scope: ScopeId,
    ) -> Keyed<K, V> {
        let key = self.state(
            scope,
            Map {
                scope,
                order: Vec::new(),
                items: HashMap::new(),
                membership: Membership::default(),
                version: 0,
                log: VecDeque::new(),
            },
        );
        self.rx.values[key.id].on_remove = Some(Map::<K, V>::remove_all);
        Keyed(key)
    }

    /// Watches structure only. Read each row's fields separately using [Keyed::item].
    pub fn watch_keys<K: Clone + Eq + Hash + 'static, V: 'static>(
        &mut self,
        scope: ScopeId,
        items: Keyed<K, V>,
        mut apply: impl FnMut(&mut Runtime, KeyDelta<K>) + 'static,
    ) {
        let cursor = Cell::new(None);
        self.structure(
            scope,
            move |rx| {
                items.0.with(rx, |map| {
                    let changes = map.since(cursor.get());
                    cursor.set(Some(map.version));
                    changes
                })
            },
            move |rt, changes| {
                for change in changes {
                    if !rt.is_alive(scope) {
                        break;
                    }
                    apply(rt, change);
                }
            },
        );
    }
}

impl<K: Clone + Eq + Hash + 'static, V: 'static> Keyed<K, V> {
    // Lookup by key does not subscribe to iteration order.
    #[track_caller]
    fn map(self, rx: &Rx) -> &Map<K, V> {
        rx.check(self.0.world);
        rx.values
            .get(self.0.id)
            .expect("keyed collection is disposed")
            .payload
            .downcast_ref()
            .unwrap()
    }

    /// Subscribes to presence, even if the requested key is missing.
    pub fn item(self, rx: &Rx, key: &K) -> Option<Read<V>> {
        let map = self.map(rx);
        map.watch(rx, key);
        map.items.get(key).map(|entry| entry.value.read())
    }

    /// Subscribes to presence and to changes of this one value.
    pub fn with<R>(self, rx: &Rx, key: &K, f: impl FnOnce(Option<&V>) -> R) -> R {
        match self.item(rx, key) {
            Some(value) => value.with(rx, |v| f(Some(v))),
            None => f(None),
        }
    }

    pub fn keys(self, rx: &Rx) -> Vec<K> {
        self.0.with(rx, |map| map.order.clone())
    }
    pub fn key_at(self, rx: &Rx, index: usize) -> Option<K> {
        self.0.with(rx, |map| map.order.get(index).cloned())
    }
    pub fn len(self, rx: &Rx) -> usize {
        self.0.with(rx, |map| map.order.len())
    }
    pub fn is_empty(self, rx: &Rx) -> bool {
        self.len(rx) == 0
    }

    /// Modifies a single existing value. A missing entry is left missing.
    pub fn update<R>(self, tx: &mut Tx<'_>, key: &K, f: impl FnOnce(&mut V) -> R) -> Option<R> {
        Some(self.map(tx).items.get(key)?.value.update(tx, f))
    }

    /// Appends a new entry or replaces an existing value without moving it.
    pub fn insert(self, tx: &mut Tx<'_>, key: K, value: V) -> Read<V> {
        self.insert_at(tx, self.len(tx), key, value)
    }

    /// Inserts a new key at an index. Existing entries stay at their current index.
    pub fn insert_at(self, tx: &mut Tx<'_>, index: usize, key: K, value: V) -> Read<V> {
        if let Some(old) = self.map(tx).items.get(&key) {
            let state = old.value;
            state.update(tx, |v| *v = value);
            return state.read();
        }
        assert!(index <= self.len(tx), "insertion index out of range");
        // Ordinary entries live in the collection. Only observed entries
        // allocate a signal, and only nested state needs a child scope.
        let state = State(tx.runtime.allocate(value));
        self.link(
            tx,
            key,
            Entry {
                value: state,
                owner: None,
            },
            index,
        )
    }

    /// Returns the existing entry, or creates it and the state it owns.
    pub fn or_insert_with(
        self,
        tx: &mut Tx<'_>,
        key: K,
        make: impl FnOnce(&mut EntryScope<'_>) -> V,
    ) -> Read<V> {
        if let Some(old) = self.item(tx, &key) {
            return old;
        }
        let owner = tx.runtime.child(self.map(tx).scope);
        let value = make(&mut EntryScope {
            runtime: tx.runtime,
            scope: owner,
        });
        let state = tx.runtime.state(owner, value);
        self.link(
            tx,
            key,
            Entry {
                value: state,
                owner: Some(owner),
            },
            self.len(tx),
        )
    }

    fn link(self, tx: &mut Tx<'_>, key: K, entry: Entry<V>, index: usize) -> Read<V> {
        let state = entry.value.read();
        let member = self.0.update(tx, |map| {
            let member = map.membership.borrow().get(&key).and_then(Weak::upgrade);
            map.items.insert(key.clone(), entry);
            map.order.insert(index, key.clone());
            map.push(KeyDelta::Insert { index, key });
            member
        });
        if let Some(member) = member {
            tx.runtime.changed(&member)
        }
        state
    }

    /// Returns false if the key was absent.
    pub fn remove(self, tx: &mut Tx<'_>, key: &K) -> bool {
        let Some(index) = self.map(tx).order.iter().position(|k| k == key) else {
            return false;
        };
        let (entry, member) = self.0.update(tx, |map| {
            let key = map.order.remove(index);
            let member = map.membership.borrow().get(&key).and_then(Weak::upgrade);
            let entry = map.items.remove(&key).unwrap();
            map.push(KeyDelta::Remove { index, key });
            (entry, member)
        });
        if let Some(member) = member {
            tx.runtime.changed(&member)
        }
        if let Some(owner) = entry.owner {
            tx.runtime.dispose(owner);
        } else if let Some(value) = tx.runtime.rx.values.remove(entry.value.id)
            && let Some(signal) = value.signal.get()
        {
            tx.runtime.changed(signal);
        }
        true
    }

    /// Moves a key to a final index without invalidating item bindings.
    pub fn move_to(self, tx: &mut Tx<'_>, key: &K, to: usize) -> bool {
        let order = &self.map(tx).order;
        if to >= order.len() {
            return false;
        }
        let Some(from) = order.iter().position(|k| k == key) else {
            return false;
        };
        if from == to {
            return true;
        }
        self.0.update(tx, |map| {
            let key = map.order.remove(from);
            map.order.insert(to, key);
            map.push(KeyDelta::Move { from, to });
        });
        true
    }
}
