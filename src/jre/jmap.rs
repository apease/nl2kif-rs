//! Maps and sets that iterate in the order Java's do, so that output which depends on
//! iteration order is the same as the Java program's:
//!
//! * [`JMap`] / [`JSet`] in hashed mode iterate as java.util.HashMap and HashSet: by bucket
//!   (the key's Java `hashCode`, spread as `h ^ (h >>> 16)`, masked by the table's capacity,
//!   which doubles past three quarters full and never shrinks), and within a bucket in
//!   insertion order;
//! * in linked mode they iterate as LinkedHashMap and LinkedHashSet: in insertion order.
//!
//! Keys need [`JHash`], Java's `hashCode` for the key type. Lookups use a Rust HashMap.
//! Major items: [`JMap::hashed`], [`JMap::linked`], [`JMap::insert`], [`JMap::iter`],
//! [`JSet`].

use std::borrow::Borrow;
use std::cell::RefCell;
use std::rc::Rc;
use crate::jre::fxhash::HashMap;
use std::hash::Hash;

/// Java's `hashCode` of a key.
pub trait JHash {
    //=======================================
    /// The key's Java hash code.
    ///
    /// Returns the hash, as Java's int.
    fn jhash(&self) -> i32;
}

//=======================================
/// Java's `String.hashCode`: s[0]*31^(n-1) + ... + s[n-1], over UTF-16 code units, in
/// 32-bit arithmetic.
///
/// * `text` - the string
///
/// Returns the hash.
pub fn string_hash(text: &str) -> i32 {
    let mut hash: i32 = 0;
    for unit in text.encode_utf16() {
        hash = hash.wrapping_mul(31).wrapping_add(unit as i32);
    }
    hash
}

impl JHash for String {
    fn jhash(&self) -> i32 {
        string_hash(self)
    }
}

impl JHash for str {
    fn jhash(&self) -> i32 {
        string_hash(self)
    }
}

impl JHash for i32 {
    fn jhash(&self) -> i32 {
        *self
    }
}

impl JHash for usize {
    fn jhash(&self) -> i32 {
        *self as i32
    }
}

impl JHash for char {
    fn jhash(&self) -> i32 {
        *self as i32
    }
}

impl<A: JHash, B: JHash> JHash for (A, B) {
    fn jhash(&self) -> i32 {
        (31i32.wrapping_mul(self.0.jhash())).wrapping_add(self.1.jhash())
    }
}

/// A map with Java's iteration order: hashed (HashMap) or linked (LinkedHashMap).
#[derive(Clone, Debug)]
pub struct JMap<K, V> {
    slots: Vec<Option<(K, V)>>,
    /// Each slot's key's Java hash, spread as `h ^ (h >>> 16)`.
    hashes: Vec<u32>,
    index: HashMap<K, usize>,
    capacity: usize,
    linked: bool,
    live: usize,
    /// The slots in Java's order, once computed (cleared when an entry is added or removed).
    order_cache: RefCell<Option<Rc<Vec<usize>>>>,
}

//=======================================
/// Java's `HashMap.tableSizeFor`: the power of two at least n (at least 1).
///
/// * `n` - the wanted capacity
///
/// Returns the capacity.
fn table_size_for(n: usize) -> usize {
    n.max(1).next_power_of_two()
}

impl<K: Eq + Hash + Clone + JHash, V> Default for JMap<K, V> {
    fn default() -> Self {
        JMap::hashed()
    }
}

impl<K: Eq + Hash + Clone + JHash, V> JMap<K, V> {
    //=======================================
    /// An empty map that iterates as Java's HashMap (`new HashMap<>()`).
    ///
    /// Returns the map.
    pub fn hashed() -> Self {
        JMap { slots: Vec::new(), hashes: Vec::new(), order_cache: RefCell::new(None), index: HashMap::default(), capacity: 16, linked: false, live: 0 }
    }

    //=======================================
    /// An empty map that iterates as Java's HashMap made with an initial capacity
    /// (`new HashMap<>(n)`).
    ///
    /// * `capacity` - the initial capacity
    ///
    /// Returns the map.
    pub fn with_capacity(capacity: usize) -> Self {
        JMap { slots: Vec::new(), hashes: Vec::new(), order_cache: RefCell::new(None), index: HashMap::default(), capacity: table_size_for(capacity), linked: false, live: 0 }
    }

    //=======================================
    /// An empty map that iterates in insertion order, as Java's LinkedHashMap.
    ///
    /// Returns the map.
    pub fn linked() -> Self {
        JMap { slots: Vec::new(), hashes: Vec::new(), order_cache: RefCell::new(None), index: HashMap::default(), capacity: 16, linked: true, live: 0 }
    }

    //=======================================
    /// A hashed copy of another map, as Java's `new HashMap<>(map)`: the capacity it would
    /// be given, and the entries inserted in the other map's order.
    ///
    /// * `other` - the map to copy
    ///
    /// Returns the copy.
    pub fn hashed_copy(other: &JMap<K, V>) -> Self
    where
        V: Clone,
    {
        let size = other.len();
        let wanted = (size as f32 / 0.75 + 1.0) as usize;
        let mut map = JMap { slots: Vec::new(), hashes: Vec::new(), order_cache: RefCell::new(None), index: HashMap::default(), capacity: if size == 0 { 16 } else { table_size_for(wanted) }, linked: false, live: 0 };
        for (key, value) in other.iter() {
            map.insert(key.clone(), value.clone());
        }
        map
    }

    //=======================================
    /// A copy in the same mode (Java's copy constructor of the same class).
    ///
    /// Returns the copy.
    pub fn copy(&self) -> Self
    where
        V: Clone,
    {
        if self.linked {
            let mut map = JMap::linked();
            for (key, value) in self.iter() {
                map.insert(key.clone(), value.clone());
            }
            map
        } else {
            JMap::hashed_copy(self)
        }
    }

    //=======================================
    /// The number of entries.
    ///
    /// Returns the number.
    pub fn len(&self) -> usize {
        self.live
    }

    //=======================================
    /// Decide whether the map is empty.
    ///
    /// Returns true if it has no entries.
    pub fn is_empty(&self) -> bool {
        self.live == 0
    }

    //=======================================
    /// Look up a key.
    ///
    /// * `key` - the key
    ///
    /// Returns its value, or None.
    pub fn get<Q>(&self, key: &Q) -> Option<&V>
    where
        K: Borrow<Q>,
        Q: Hash + Eq + ?Sized,
    {
        self.index.get(key).and_then(|&slot| self.slots[slot].as_ref().map(|(_, value)| value))
    }

    //=======================================
    /// Look up a key for changing its value.
    ///
    /// * `key` - the key
    ///
    /// Returns its value, or None.
    pub fn get_mut<Q>(&mut self, key: &Q) -> Option<&mut V>
    where
        K: Borrow<Q>,
        Q: Hash + Eq + ?Sized,
    {
        match self.index.get(key) {
            Some(&slot) => self.slots[slot].as_mut().map(|(_, value)| value),
            None => None,
        }
    }

    //=======================================
    /// Decide whether a key is in the map.
    ///
    /// * `key` - the key
    ///
    /// Returns true if it is.
    pub fn contains_key<Q>(&self, key: &Q) -> bool
    where
        K: Borrow<Q>,
        Q: Hash + Eq + ?Sized,
    {
        self.index.contains_key(key)
    }

    //=======================================
    /// Put a value, as Java's `put`: a new key goes last in its bucket (or, linked, last
    /// overall); an existing key keeps its place. Side effect: the table may grow.
    ///
    /// * `key` - the key
    /// * `value` - the value
    ///
    /// Returns the old value, if there was one.
    pub fn insert(&mut self, key: K, value: V) -> Option<V> {
        if let Some(&slot) = self.index.get(&key) {
            let old = self.slots[slot].replace((key, value));
            return old.map(|(_, value)| value);
        }
        self.index.insert(key.clone(), self.slots.len());
        let hash = key.jhash() as u32;
        self.hashes.push(hash ^ (hash >> 16));
        self.slots.push(Some((key, value)));
        self.live += 1;
        self.order_cache.replace(None);
        if !self.linked && self.live as f64 > self.capacity as f64 * 0.75 {
            self.capacity *= 2;
        }
        None
    }

    //=======================================
    /// Put a value only if the key is absent, as Java's `putIfAbsent`.
    ///
    /// * `key` - the key
    /// * `value` - the value
    ///
    /// Returns true if it was put.
    pub fn insert_if_absent(&mut self, key: K, value: V) -> bool {
        if self.contains_key(&key) {
            return false;
        }
        self.insert(key, value);
        true
    }

    //=======================================
    /// The value of a key, putting one made by a function if it is absent, as Java's
    /// `computeIfAbsent`.
    ///
    /// * `key` - the key
    /// * `make` - makes the value
    ///
    /// Returns the value.
    pub fn entry_or_insert_with(&mut self, key: K, make: impl FnOnce() -> V) -> &mut V {
        if !self.contains_key(&key) {
            self.insert(key.clone(), make());
        }
        self.get_mut(&key).unwrap()
    }

    //=======================================
    /// Merge a value into the map, as Java's `merge`: put it if the key is absent, else
    /// replace the value with what the function makes of the old and the new.
    ///
    /// * `key` - the key
    /// * `value` - the value
    /// * `combine` - combines the old value and the new one
    pub fn merge(&mut self, key: K, value: V, combine: impl FnOnce(&V, V) -> V) {
        match self.index.get(&key) {
            Some(&slot) => {
                let (old_key, old_value) = self.slots[slot].take().unwrap();
                let merged = combine(&old_value, value);
                self.slots[slot] = Some((old_key, merged));
            }
            None => {
                self.insert(key, value);
            }
        }
    }

    //=======================================
    /// Remove a key, as Java's `remove`.
    ///
    /// * `key` - the key
    ///
    /// Returns its value, if it was there.
    pub fn remove<Q>(&mut self, key: &Q) -> Option<V>
    where
        K: Borrow<Q>,
        Q: Hash + Eq + ?Sized,
    {
        let slot = self.index.remove(key)?;
        self.live -= 1;
        self.order_cache.replace(None);
        self.slots[slot].take().map(|(_, value)| value)
    }

    //=======================================
    /// Remove every entry, as Java's `clear` (the table keeps its capacity).
    pub fn clear(&mut self) {
        self.slots.clear();
        self.hashes.clear();
        self.index.clear();
        self.live = 0;
        self.order_cache.replace(None);
    }

    //=======================================
    /// The order of the live slots: insertion order (linked), or Java's bucket order.
    ///
    /// Returns the slot numbers.
    fn order(&self) -> Rc<Vec<usize>> {
        if let Some(order) = self.order_cache.borrow().as_ref() {
            return order.clone();
        }
        let mut live: Vec<usize> = (0..self.slots.len()).filter(|&slot| self.slots[slot].is_some()).collect();
        if !self.linked {
            let mask = (self.capacity - 1) as u32;
            live.sort_by_key(|&slot| (self.hashes[slot] & mask, slot));
        }
        let order = Rc::new(live);
        self.order_cache.replace(Some(order.clone()));
        order
    }

    //=======================================
    /// The entries, in Java's order.
    ///
    /// Returns the (key, value) pairs.
    pub fn iter(&self) -> impl Iterator<Item = (&K, &V)> + '_ {
        let order = self.order();
        (0..order.len()).map(move |at| {
            let (key, value) = self.slots[order[at]].as_ref().unwrap();
            (key, value)
        })
    }

    //=======================================
    /// Whether some key passes a test (in no particular order: for a test without side effects).
    ///
    /// * `test` - the test
    ///
    /// Returns true if one does.
    pub fn any_key(&self, test: impl FnMut(&K) -> bool) -> bool {
        self.index.keys().any(test)
    }

    //=======================================
    /// The keys, in Java's order.
    ///
    /// Returns the keys.
    pub fn keys(&self) -> impl Iterator<Item = &K> + '_ {
        self.iter().map(|(key, _)| key)
    }

    //=======================================
    /// The values, in Java's order.
    ///
    /// Returns the values.
    pub fn values(&self) -> impl Iterator<Item = &V> + '_ {
        self.iter().map(|(_, value)| value)
    }

    //=======================================
    /// Remove the entries a test rejects, as Java's `entrySet().removeIf` (negated).
    ///
    /// * `keep` - the test
    pub fn retain(&mut self, mut keep: impl FnMut(&K, &V) -> bool) {
        let doomed: Vec<K> = self.iter().filter(|(key, value)| !keep(key, value)).map(|(key, _)| key.clone()).collect();
        for key in doomed {
            self.remove(&key);
        }
    }
}

/// A set with Java's iteration order: hashed (HashSet) or linked (LinkedHashSet).
#[derive(Clone, Debug)]
pub struct JSet<K> {
    map: JMap<K, ()>,
}

impl<K: Eq + Hash + Clone + JHash> Default for JSet<K> {
    fn default() -> Self {
        JSet::hashed()
    }
}

impl<K: Eq + Hash + Clone + JHash> JSet<K> {
    //=======================================
    /// An empty set that iterates as Java's HashSet.
    ///
    /// Returns the set.
    pub fn hashed() -> Self {
        JSet { map: JMap::hashed() }
    }

    //=======================================
    /// An empty set that iterates in insertion order, as Java's LinkedHashSet.
    ///
    /// Returns the set.
    pub fn linked() -> Self {
        JSet { map: JMap::linked() }
    }

    //=======================================
    /// A hashed set of some items, as Java's `new HashSet<>(collection)`: its capacity, then
    /// the items added in order.
    ///
    /// * `items` - the items
    ///
    /// Returns the set.
    pub fn hashed_from<I: IntoIterator<Item = K>>(items: I) -> Self {
        let items: Vec<K> = items.into_iter().collect();
        let wanted = ((items.len() as f32 / 0.75) as usize + 1).max(16);
        let mut set = JSet { map: JMap::with_capacity(wanted) };
        for item in items {
            set.insert(item);
        }
        set
    }

    //=======================================
    /// A linked set of some items, as Java's `new LinkedHashSet<>(collection)`.
    ///
    /// * `items` - the items
    ///
    /// Returns the set.
    pub fn linked_from<I: IntoIterator<Item = K>>(items: I) -> Self {
        let mut set = JSet::linked();
        for item in items {
            set.insert(item);
        }
        set
    }

    //=======================================
    /// Add an item, as Java's `add`.
    ///
    /// * `item` - the item
    ///
    /// Returns true if it was not there.
    pub fn insert(&mut self, item: K) -> bool {
        self.map.insert_if_absent(item, ())
    }

    //=======================================
    /// Decide whether an item is in the set.
    ///
    /// * `item` - the item
    ///
    /// Returns true if it is.
    pub fn contains<Q>(&self, item: &Q) -> bool
    where
        K: Borrow<Q>,
        Q: Hash + Eq + ?Sized,
    {
        self.map.contains_key(item)
    }

    //=======================================
    /// Remove an item.
    ///
    /// * `item` - the item
    ///
    /// Returns true if it was there.
    pub fn remove<Q>(&mut self, item: &Q) -> bool
    where
        K: Borrow<Q>,
        Q: Hash + Eq + ?Sized,
    {
        self.map.remove(item).is_some()
    }

    //=======================================
    /// The number of items.
    ///
    /// Returns the number.
    pub fn len(&self) -> usize {
        self.map.len()
    }

    //=======================================
    /// Decide whether the set is empty.
    ///
    /// Returns true if it is.
    pub fn is_empty(&self) -> bool {
        self.map.is_empty()
    }

    //=======================================
    /// The items, in Java's order.
    ///
    /// Returns the items.
    pub fn iter(&self) -> impl Iterator<Item = &K> + '_ {
        self.map.keys()
    }

    //=======================================
    /// The items, in Java's order, copied into a vector.
    ///
    /// Returns the items.
    pub fn to_vec(&self) -> Vec<K> {
        self.iter().cloned().collect()
    }

    //=======================================
    /// Remove the items a test rejects.
    ///
    /// * `keep` - the test
    pub fn retain(&mut self, mut keep: impl FnMut(&K) -> bool) {
        self.map.retain(|key, _| keep(key));
    }

    //=======================================
    /// Remove every item.
    pub fn clear(&mut self) {
        self.map.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn java_order() {
        // new HashSet<>(List.of("b", "a", "c")) iterates a, b, c in Java (hashes 98, 97, 99)
        let set = JSet::hashed_from(vec!["b".to_string(), "a".to_string(), "c".to_string()]);
        assert_eq!(set.to_vec(), vec!["a", "b", "c"]);
        assert_eq!(string_hash("Automobile"), "Automobile".encode_utf16().fold(0i32, |h, u| h.wrapping_mul(31).wrapping_add(u as i32)));
        let mut linked = JMap::linked();
        linked.insert("z".to_string(), 1);
        linked.insert("a".to_string(), 2);
        assert_eq!(linked.keys().cloned().collect::<Vec<_>>(), vec!["z", "a"]);
    }
}
