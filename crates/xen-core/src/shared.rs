//! Data that copies of a document share until one of them changes it.
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::{ops::{Deref, DerefMut}, sync::Arc};

/// Reads like a `T`; cloning it is free, and the first change after that copies.
pub struct Shared<T>(Arc<T>);
impl<T> Shared<T> { pub fn new(v: T) -> Self { Self(Arc::new(v)) } }
impl<T> Clone for Shared<T> { fn clone(&self) -> Self { Self(self.0.clone()) } }
impl<T> Deref for Shared<T> { type Target = T; fn deref(&self) -> &T { &self.0 } }
impl<T: Clone> DerefMut for Shared<T> { fn deref_mut(&mut self) -> &mut T { Arc::make_mut(&mut self.0) } }
impl<T: Default> Default for Shared<T> { fn default() -> Self { Self::new(T::default()) } }
impl<T> From<T> for Shared<T> { fn from(v: T) -> Self { Self::new(v) } }
impl<T: PartialEq> PartialEq for Shared<T> { fn eq(&self, o: &Self) -> bool { Arc::ptr_eq(&self.0, &o.0) || *self.0 == *o.0 } }
impl<T: std::fmt::Debug> std::fmt::Debug for Shared<T> { fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result { self.0.fmt(f) } }
impl<T: Serialize> Serialize for Shared<T> { fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> { self.0.serialize(s) } }
impl<'de, T: Deserialize<'de>> Deserialize<'de> for Shared<T> { fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> { T::deserialize(d).map(Self::new) } }
impl<A, T: FromIterator<A>> FromIterator<A> for Shared<T> { fn from_iter<I: IntoIterator<Item = A>>(i: I) -> Self { Self::new(T::from_iter(i)) } }
impl<T: Clone + IntoIterator> IntoIterator for Shared<T> { type Item = T::Item; type IntoIter = T::IntoIter; fn into_iter(self) -> T::IntoIter { Arc::unwrap_or_clone(self.0).into_iter() } }
impl<'a, T> IntoIterator for &'a Shared<T> where &'a T: IntoIterator { type Item = <&'a T as IntoIterator>::Item; type IntoIter = <&'a T as IntoIterator>::IntoIter; fn into_iter(self) -> Self::IntoIter { (**self).into_iter() } }
impl<'a, T: Clone> IntoIterator for &'a mut Shared<T> where &'a mut T: IntoIterator { type Item = <&'a mut T as IntoIterator>::Item; type IntoIter = <&'a mut T as IntoIterator>::IntoIter; fn into_iter(self) -> Self::IntoIter { (**self).into_iter() } }
