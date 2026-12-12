//! Type used for string keys that need to be namespaced/avoid duplicates.

use core::fmt;

use neoprismatic_proc_macro::Deref;
use serde::{Deserialize, Serialize};
use serde_with::SerializeDisplay;

/// Identifier string with split namespace and path.
#[derive(SerializeDisplay, Deserialize, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
#[serde(try_from = "String")]
pub struct Id {
    pub namespace: IdString,
    pub path: IdString,
}

impl Id {
    /// Creates a new identifier.
    pub fn new(namespace: IdString, path: IdString) -> Self {
        Self {
            namespace,
            path,
        }
    }

    /// Attempts to create a new identifier.
    pub fn try_new<N, P, NE, PE>(namespace: N, path: P) -> Result<Self, IdParseError<NE, PE>> 
    where 
        N: TryInto<IdString, Error = NE>, 
        P: TryInto<IdString, Error = PE>, {
        match (namespace.try_into(), path.try_into()) {
            (Ok(n), Ok(p)) => Ok(Self::new(n, p)),
            (Ok(_), Err(p)) => Err(IdParseError::Path(p)),
            (Err(n), Ok(_)) => Err(IdParseError::Namespace(n)),
            (Err(n), Err(p)) => Err(IdParseError::Both(n, p)),
        }
    }

    /// Attempts to create a new identifier from the given string.
    pub fn try_new_from_str(identifier: &str) -> Result<Self, IdParseStringError> {
        let split = identifier.split(':').collect::<Box<[_]>>();
        if split.len() > 2 {
            return Err(IdParseStringError::TooManySplit)
        }
        else if split.len() < 2 {
            return Err(IdParseStringError::NoSplit);
        }

        let [namespace, path] = (unsafe { split.get_unchecked(0..2) }) else { unreachable!("Length validated before call") };
        Self::try_new(namespace.to_string(), path.to_string()).map_err(IdParseStringError::from)
    }

    /// Returns a reference to this as an [`IdRef`].
    pub fn as_ref(&self) -> IdRef<'_> {
        IdRef { 
            namespace: self.namespace.as_ref(), 
            path: self.path.as_ref(), 
        }
    }
}

impl From<IdRef<'_>> for Id {
    fn from(value: IdRef<'_>) -> Self {
        value.to_id()
    }
}

impl TryFrom<String> for Id {
    type Error = IdParseStringError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::try_new_from_str(&value)
    }
}

impl TryFrom<&'_ str> for Id {
    type Error = IdParseStringError;

    fn try_from(value: &'_ str) -> Result<Self, Self::Error> {
        Self::try_new_from_str(value)
    }
}

impl fmt::Display for Id {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}:{}", self.namespace, self.path)
    }
}

/// String slice variant of [`Id`].
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct IdRef<'a> {
    pub namespace: IdStr<'a>,
    pub path: IdStr<'a>,
}

impl<'a> IdRef<'a> {
    /// Creates a new identifier reference.
    pub const fn new(namespace: IdStr<'a>, path: IdStr<'a>) -> Self {
        Self {
            namespace,
            path,
        }
    }

    /// Attempts to create a new identifier reference.
    pub fn try_new<N, P, NE, PE>(namespace: N, path: P) -> Result<Self, IdParseError<NE, PE>> 
    where 
        N: TryInto<IdStr<'a>, Error = NE>, 
        P: TryInto<IdStr<'a>, Error = PE>, {
        match (namespace.try_into(), path.try_into()) {
            (Ok(n), Ok(p)) => Ok(Self::new(n, p)),
            (Ok(_), Err(p)) => Err(IdParseError::Path(p)),
            (Err(n), Ok(_)) => Err(IdParseError::Namespace(n)),
            (Err(n), Err(p)) => Err(IdParseError::Both(n, p)),
        }
    }

    /// Attempts to create a new identifier reference.
    /// 
    /// Similar to [`try_new`](Self::try_new) but designed to work in a const context.
    pub const fn try_new_const(namespace: &'a str, path: &'a str) -> Option<Self> {
        let Some(namespace) = IdStr::try_new_const(namespace) else {
            return None;
        };
        let Some(path) = IdStr::try_new_const(path) else {
            return None;
        };
        Some(Self {
            namespace,
            path,
        })
    }
    
    /// Converts this into an [`Id`].
    pub fn to_id(&self) -> Id {
        Id {
            namespace: self.namespace.to_id_string(),
            path: self.path.to_id_string(),
        }
    }
}

impl<'a> From<&'a Id> for IdRef<'a> {
    fn from(value: &'a Id) -> Self {
        value.as_ref()
    }
} 

impl fmt::Display for IdRef<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}:{}", self.namespace, self.path)
    }
}

/// String valid for use in an [`Id`].
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Deref)]
#[serde(try_from = "String")]
pub struct IdString(String);

impl IdString {
    /// Attempts to create a new [`IdString`].
    pub fn try_new(string: String) -> Result<Self, IdStringParseError> {
        if string.is_empty() {
            return Err(IdStringParseError::Empty);
        }
        match string.chars().all(Self::valid) {
            true => Ok(Self(string)),
            false => Err(IdStringParseError::InvalidCharacter),
        }
    }

    /// Returns a reference to this as an [`IdStr`].
    pub fn as_ref(&self) -> IdStr<'_> {
        IdStr(&self.0)
    }

    /// True if `c` is a-z, 0-9, or _.
    pub const fn valid(c: char) -> bool {
        c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_'
    }
}

impl From<IdStr<'_>> for IdString {
    fn from(value: IdStr<'_>) -> Self {
        value.to_id_string()
    }
}

impl From<IdString> for String {
    fn from(value: IdString) -> Self {
        value.0
    }
}

impl TryFrom<String> for IdString {
    type Error = IdStringParseError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::try_new(value)
    }
}

impl fmt::Display for IdString {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// String slice variant of [`IdString`].
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Deref)]
pub struct IdStr<'a>(&'a str);

impl<'a> IdStr<'a> {
    /// Attempts to create a new [`IdStr`].
    pub fn try_new(string: &'a str) -> Result<Self, IdStringParseError> {
        if string.is_empty() {
            return Err(IdStringParseError::Empty);
        }
        match string.chars().all(IdString::valid) {
            true => Ok(Self(string)),
            false => Err(IdStringParseError::InvalidCharacter),
        }
    }
    
    /// Attempts to create a new [`IdStr`].
    /// 
    /// Similar to [`try_new`](Self::try_new) but designed to work in a const context.
    pub const fn try_new_const(string: &'a str) -> Option<Self> {
        if string.is_empty() {
            return None;
        }
        let bytes = string.as_bytes();
        let mut i = 0;
        while i < bytes.len() {
            if !Self::valid_const(bytes[i]) {
                return None;
            }
            i += 1;
        }
        Some(Self(string))
    }
    
    /// Converts this into an [`IdString`].
    pub fn to_id_string(&self) -> IdString {
        IdString(self.0.to_string())
    }

    /// Returns the inner `str`.
    pub const fn into_inner(self) -> &'a str {
        self.0
    }

    /// True if `b` is a-z, 0-9, or _.
    pub const fn valid_const(b: u8) -> bool {
        (b >= b'a' && b <= b'z') ||
        (b >= b'0' && b <= b'9') ||
        b == b'_'
    }
}

impl<'a> From<&'a IdString> for IdStr<'a> {
    fn from(value: &'a IdString) -> Self {
        value.as_ref()
    }
}

impl<'a> From<IdStr<'a>> for &'a str {
    fn from(value: IdStr<'a>) -> Self {
        value.0
    }
}

impl<'a> TryFrom<&'a str> for IdStr<'a> {
    type Error = IdStringParseError;

    fn try_from(value: &'a str) -> Result<Self, Self::Error> {
        Self::try_new(value)
    }
}

impl fmt::Display for IdStr<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// Type used to prefix an arbitrary string with a namespace.
/// 
/// Like an [`Id`] but we only care that what namespace it belongs to is valid.
#[derive(SerializeDisplay, Deserialize, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
#[serde(try_from = "String")]
pub struct NamespacedString {
    pub namespace: IdString,
    pub value: String,
}

impl NamespacedString {
    /// Creates a new namespaced string.
    pub fn new(namespace: IdString, value: String) -> Self {
        Self {
            namespace,
            value,
        }
    }

    /// Attempts to create a new namespaced string.
    pub fn try_new<N, E>(namespace: N, value: String) -> Result<Self, E> 
    where 
        N: TryInto<IdString, Error = E>, {
        Ok(Self::new(namespace.try_into()?, value))
    }

    /// Attempts to create a new namespaced string from the given string.
    pub fn try_new_from_str(namespaced_string: &str) -> Result<Self, NamespacedStringParseStringError> {
        let Some((namespace, value)) = namespaced_string.split_once(':') else {
            return Err(NamespacedStringParseStringError::NoSplit);
        };

        Self::try_new(namespace.to_string(), value.to_string()).map_err(NamespacedStringParseStringError::from)
    }

    /// Returns a reference to this as an [`NamespacedStr`].
    pub fn as_ref(&self) -> NamespacedStringRef<'_> {
        NamespacedStringRef { 
            namespace: self.namespace.as_ref(), 
            value: &self.value, 
        }
    }
}

impl From<Id> for NamespacedString {
    fn from(value: Id) -> Self {
        Self::new(value.namespace, value.path.0)
    }
}

impl From<NamespacedStringRef<'_>> for NamespacedString {
    fn from(value: NamespacedStringRef<'_>) -> Self {
        value.to_namespaced_string()
    }
}

impl TryFrom<String> for NamespacedString {
    type Error = NamespacedStringParseStringError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::try_new_from_str(&value)
    }
}

impl TryFrom<&'_ str> for NamespacedString {
    type Error = NamespacedStringParseStringError;

    fn try_from(value: &'_ str) -> Result<Self, Self::Error> {
        Self::try_new_from_str(value)
    }
}

impl fmt::Display for NamespacedString {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}:{}", self.namespace, self.value)
    }
}

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct NamespacedStringRef<'a> {
    pub namespace: IdStr<'a>,
    pub value: &'a str,
}

impl<'a> NamespacedStringRef<'a> {
    /// Creates a new identifier reference.
    pub const fn new(namespace: IdStr<'a>, value: &'a str) -> Self {
        Self {
            namespace,
            value,
        }
    }

    /// Attempts to create a new namespaced string reference.
    pub fn try_new<N, E>(namespace: N, value: &'a str) -> Result<Self, E> 
    where 
        N: TryInto<IdStr<'a>, Error = E>, {
        Ok(Self::new(namespace.try_into()?, value))
    }

    /// Attempts to create a new namespaced string reference.
    /// 
    /// Similar to [`try_new`](Self::try_new) but designed to work in a const context.
    pub const fn try_new_const(namespace: &'a str, value: &'a str) -> Option<Self> {
        let Some(namespace) = IdStr::try_new_const(namespace) else {
            return None;
        };
        Some(Self {
            namespace,
            value,
        })
    }
    
    /// Converts this into a [`NamespacedString`].
    pub fn to_namespaced_string(&self) -> NamespacedString {
        NamespacedString {
            namespace: self.namespace.to_id_string(),
            value: self.value.to_owned(),
        }
    }
}

impl<'a> From<IdRef<'a>> for NamespacedStringRef<'a> {
    fn from(value: IdRef<'a>) -> Self {
        Self::new(value.namespace, value.path.0)
    }
}

impl<'a> From<&'a NamespacedString> for NamespacedStringRef<'a> {
    fn from(value: &'a NamespacedString) -> Self {
        value.as_ref()
    }
} 

impl fmt::Display for NamespacedStringRef<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}:{}", self.namespace, self.value)
    }
}

/// Error thrown while parsing an [`Id`].
#[derive(thiserror::Error, Clone, Copy, PartialEq, Eq, Debug)]
pub enum IdParseError<N, P> {
    /// Issue parsing namespace.
    #[error("error parsing id namespace: {0}")]
    Namespace(N),
    /// Issue parsing path.
    #[error("error parsing id path: {0}")]
    Path(P),
    /// Issue parsing namespace and path.
    #[error("error parsing id: ( namespace: {0}, path: {1} )")]
    Both(N, P),
}

/// Error thrown while parsing an [`Id`] from a [`str`].
#[derive(thiserror::Error, Clone, Copy, PartialEq, Eq, Debug)]
pub enum IdParseStringError {
    /// Splitting the string returned >2 substrings.
    #[error("string had more than 1 \':\' character")]
    TooManySplit,
    /// Splitting the string returned 0 or 1 substring.
    #[error("string had 0 \':\' characters")]
    NoSplit,
    /// Encountered error while parsing namespace and/or path.
    #[error("{0}")]
    IntoError(#[from] IdParseError<IdStringParseError, IdStringParseError>)
}

/// Error thrown while parsing an [`IdString`].
#[derive(thiserror::Error, Clone, Copy, PartialEq, Eq, Debug)]
pub enum IdStringParseError {
    #[error("string cannot be empty")]
    Empty,
    #[error("string contained one or more invalid character, valid characters are a-z, 0-9, and _")]
    InvalidCharacter,
}

/// Error thrown while parsing an [`NamespacedString`] from a [`str`].
#[derive(thiserror::Error, Clone, Copy, PartialEq, Eq, Debug)]
pub enum NamespacedStringParseStringError {
    /// Splitting the string returned 0 or 1 substring.
    #[error("string had 0 \':\' characters")]
    NoSplit,
    /// Encountered error while parsing namespace and/or path.
    #[error("{0}")]
    NamespaceError(#[from] IdStringParseError)
}