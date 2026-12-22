use serde::{Deserialize, Serialize};
use std::{fmt, hash, marker::PhantomData};

/// A generational handle: stale ones are detected, never aliased.
#[derive(Serialize, Deserialize)]
#[serde(bound = "")]
pub struct Id<T> { pub index: u32, pub generation: u32, #[serde(skip)] _t: PhantomData<fn() -> T> }

impl<T> Id<T> { pub fn from_raw(index: u32, generation: u32) -> Self { Self { index, generation, _t: PhantomData } } }
impl<T> Clone for Id<T> { fn clone(&self) -> Self { *self } }
impl<T> Copy for Id<T> {}
impl<T> PartialEq for Id<T> { fn eq(&self, o: &Self) -> bool { (self.index, self.generation) == (o.index, o.generation) } }
impl<T> Eq for Id<T> {}
impl<T> PartialOrd for Id<T> { fn partial_cmp(&self, o: &Self) -> Option<std::cmp::Ordering> { Some(self.cmp(o)) } }
impl<T> Ord for Id<T> { fn cmp(&self, o: &Self) -> std::cmp::Ordering { (self.index, self.generation).cmp(&(o.index, o.generation)) } }
impl<T> hash::Hash for Id<T> { fn hash<H: hash::Hasher>(&self, h: &mut H) { (self.index, self.generation).hash(h) } }
impl<T> fmt::Debug for Id<T> { fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { write!(f, "#{}.{}", self.index, self.generation) } }

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Slot<T> { generation: u32, item: Option<T>, #[serde(skip, default = "fresh")] stamp: u64 }

/// A number never given before in this process, so that two copies that went different ways cannot carry the same one.
fn fresh() -> u64 { static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1); NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed) }

/// Datablocks of one kind, in creation order.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Pool<T> { slots: Vec<Slot<T>>, order: Vec<u32>, #[serde(skip, default = "fresh")] stamp: u64 }

impl<T> Default for Pool<T> { fn default() -> Self { Self { slots: vec![], order: vec![], stamp: fresh() } } }

impl<T> Pool<T> {
    pub fn insert(&mut self, item: T) -> Id<T> {
        // Slots are never reused: an Id stays unique for the document's life, and iteration order is creation order.
        let i = self.slots.len() as u32;
        self.stamp = fresh(); self.slots.push(Slot { generation: 1, item: Some(item), stamp: self.stamp });
        self.order.push(i);
        Id::from_raw(i, 1)
    }
    pub fn get(&self, id: Id<T>) -> Option<&T> { self.slots.get(id.index as usize).filter(|s| s.generation == id.generation)?.item.as_ref() }
    pub fn get_mut(&mut self, id: Id<T>) -> Option<&mut T> {
        let s = self.slots.get_mut(id.index as usize).filter(|s| s.generation == id.generation)?; let item = s.item.as_mut()?; self.stamp = fresh(); s.stamp = self.stamp; Some(item)
    }
    /// Equal stamps mean equal contents, also between copies of a document: every way to change the pool renews it. Not saved.
    pub fn stamp(&self) -> u64 { self.stamp }
    /// The same for one item; None if there is none.
    pub fn item_stamp(&self, id: Id<T>) -> Option<u64> { self.slots.get(id.index as usize).filter(|s| s.generation == id.generation && s.item.is_some()).map(|s| s.stamp) }
    pub fn contains(&self, id: Id<T>) -> bool { self.get(id).is_some() }
    pub fn remove(&mut self, id: Id<T>) -> Option<T> {
        let s = self.slots.get_mut(id.index as usize).filter(|s| s.generation == id.generation)?;
        let item = s.item.take()?;
        s.generation += 1; s.stamp = fresh(); self.stamp = s.stamp;
        self.order.retain(|&i| i != id.index);
        Some(item)
    }
    pub fn len(&self) -> usize { self.order.len() }
    pub fn is_empty(&self) -> bool { self.order.is_empty() }
    pub fn iter(&self) -> impl DoubleEndedIterator<Item = (Id<T>, &T)> + '_ {
        self.order.iter().filter_map(|&i| { let s = &self.slots[i as usize]; Some((Id::from_raw(i, s.generation), s.item.as_ref()?)) })
    }
    pub fn ids(&self) -> Vec<Id<T>> { self.iter().map(|(i, _)| i).collect() }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stamps_tell_contents_apart() {
        let mut p = Pool::default(); let a = p.insert(1); let b = p.insert(2); let s = p.stamp(); assert_eq!(p.iter().count(), 2); let _ = p.get(a); assert_eq!(p.stamp(), s);
        let mut q = p.clone(); assert_eq!(q.stamp(), s); *q.get_mut(a).unwrap() = 5; *p.get_mut(a).unwrap() = 6; assert!(p.stamp() != q.stamp() && p.stamp() != s && p.item_stamp(a) != q.item_stamp(a)); assert_eq!(p.item_stamp(b), q.item_stamp(b));
        let s = p.stamp(); p.remove(b); assert!(p.stamp() != s && p.item_stamp(b).is_none()); let j = serde_json::to_string(&p).unwrap(); assert!(!j.contains("stamp")); let r: Pool<i32> = serde_json::from_str(&j).unwrap(); assert!(r.stamp() != p.stamp());
        assert_ne!(Pool::<i32>::default().stamp(), Pool::<i32>::default().stamp());
    }
    #[test]
    fn stale_ids_do_not_alias() {
        let mut p = Pool::default();
        let a = p.insert(1); let b = p.insert(2);
        assert_eq!(p.remove(a), Some(1));
        let c = p.insert(3);
        assert!(p.get(a).is_none() && c != a);
        assert_eq!(p.iter().map(|x| *x.1).collect::<Vec<_>>(), [2, 3]);
        assert_eq!(p.get(b), Some(&2));
    }
}
