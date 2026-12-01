//! Typed-attribute plumbing: value conversion and the macros that generate
//! lossless typed structs over [`Element`](crate::xml::Element).
//!
//! Every generated struct holds its modelled attributes as typed `Option`
//! fields, all other attributes in `extra` (document order), and its child
//! nodes in a typed child enum whose `Other` variant keeps anything
//! unmodelled. A modelled attribute whose value fails to parse stays in
//! `extra`, so nothing is ever dropped.

use crate::xml::{Attrs, Element, Node};

pub trait AttrValue: Sized {
    fn parse_attr(s: &str) -> Option<Self>;
    fn format_attr(&self) -> String;
}

impl AttrValue for String {
    fn parse_attr(s: &str) -> Option<Self> {
        Some(s.to_string())
    }
    fn format_attr(&self) -> String {
        self.clone()
    }
}

impl AttrValue for bool {
    fn parse_attr(s: &str) -> Option<Self> {
        match s {
            "true" => Some(true),
            "false" => Some(false),
            _ => None,
        }
    }
    fn format_attr(&self) -> String {
        self.to_string()
    }
}

impl AttrValue for f64 {
    fn parse_attr(s: &str) -> Option<Self> {
        s.trim().parse::<f64>().ok().filter(|v| v.is_finite())
    }
    fn format_attr(&self) -> String {
        format!("{self}")
    }
}

macro_rules! int_attr {
    ($($t:ty),*) => {$(
        impl AttrValue for $t {
            fn parse_attr(s: &str) -> Option<Self> { s.trim().parse().ok() }
            fn format_attr(&self) -> String { self.to_string() }
        }
    )*};
}
int_attr!(i32, u32);

impl AttrValue for Vec<f64> {
    fn parse_attr(s: &str) -> Option<Self> {
        s.split_whitespace().map(f64::parse_attr).collect()
    }
    fn format_attr(&self) -> String {
        self.iter()
            .map(f64::format_attr)
            .collect::<Vec<_>>()
            .join(" ")
    }
}

impl<const N: usize> AttrValue for [f64; N] {
    fn parse_attr(s: &str) -> Option<Self> {
        let v = Vec::<f64>::parse_attr(s)?;
        v.try_into().ok()
    }
    fn format_attr(&self) -> String {
        self.iter()
            .map(f64::format_attr)
            .collect::<Vec<_>>()
            .join(" ")
    }
}

/// Space-separated list of object references (e.g. `StoryList`).
impl AttrValue for Vec<String> {
    fn parse_attr(s: &str) -> Option<Self> {
        Some(s.split_whitespace().map(str::to_string).collect())
    }
    fn format_attr(&self) -> String {
        self.join(" ")
    }
}

/// Removes modelled attributes from an attribute list.
pub struct AttrTaker {
    attrs: Attrs,
}

impl AttrTaker {
    pub fn new(attrs: Attrs) -> Self {
        AttrTaker { attrs }
    }
    pub fn take<T: AttrValue>(&mut self, name: &str) -> Option<T> {
        let idx = self.attrs.iter().position(|(k, _)| k == name)?;
        let v = T::parse_attr(&self.attrs[idx].1)?;
        self.attrs.remove(idx);
        Some(v)
    }
    pub fn finish(self) -> Attrs {
        self.attrs
    }
}

pub fn put<T: AttrValue>(out: &mut Attrs, name: &str, v: &Option<T>) {
    if let Some(v) = v {
        out.push((name.to_string(), v.format_attr()));
    }
}

/// A typed element.
pub trait XmlType: Sized {
    fn accepts(name: &str) -> bool;
    fn from_element(e: Element) -> Self;
    fn to_element(&self) -> Element;
}

/// A typed child node.
pub trait Child: Sized {
    fn from_node(n: Node) -> Option<Self>;
    fn to_node(&self) -> Node;
}

impl Child for Node {
    fn from_node(n: Node) -> Option<Self> {
        Some(n)
    }
    fn to_node(&self) -> Node {
        self.clone()
    }
}

pub fn children_from<C: Child>(nodes: Vec<Node>) -> Vec<C> {
    nodes.into_iter().filter_map(C::from_node).collect()
}

pub fn children_to<C: Child>(c: &[C]) -> Vec<Node> {
    c.iter().map(Child::to_node).collect()
}

/// A set of attributes shared by several element types and flattened into
/// them (e.g. the text formatting attributes).
pub trait AttrGroup: Sized {
    fn take(t: &mut AttrTaker) -> Self;
    fn write(&self, out: &mut Attrs);
}

macro_rules! xml_struct {
    (
        $(#[$m:meta])*
        $name:ident = $tag:literal {
            $( $(#[$fm:meta])* $field:ident : $ty:ty = $attr:literal ),* $(,)?
        }
        $( group $gfield:ident : $gty:ty ; )?
        children $child:ty
    ) => {
        $(#[$m])*
        #[derive(Debug, Clone, PartialEq, Default)]
        pub struct $name {
            $( $(#[$fm])* pub $field: Option<$ty>, )*
            $( pub $gfield: $gty, )?
            /// Attributes not modelled above, in document order.
            pub extra: $crate::xml::Attrs,
            pub children: Vec<$child>,
        }
        impl $name {
            pub const TAG: &'static str = $tag;
        }
        impl $crate::attrs::XmlType for $name {
            fn accepts(name: &str) -> bool { name == $tag }
            #[allow(unused_mut)]
            fn from_element(e: $crate::xml::Element) -> Self {
                let mut t = $crate::attrs::AttrTaker::new(e.attrs);
                $( let $field = t.take::<$ty>($attr); )*
                $( let $gfield = <$gty as $crate::attrs::AttrGroup>::take(&mut t); )?
                Self {
                    $( $field, )*
                    $( $gfield, )?
                    extra: t.finish(),
                    children: $crate::attrs::children_from(e.children),
                }
            }
            #[allow(unused_mut)]
            fn to_element(&self) -> $crate::xml::Element {
                let mut a = Vec::new();
                $( $crate::attrs::put(&mut a, $attr, &self.$field); )*
                $( $crate::attrs::AttrGroup::write(&self.$gfield, &mut a); )?
                a.extend(self.extra.iter().cloned());
                $crate::xml::Element {
                    name: $tag.to_string(),
                    attrs: a,
                    children: $crate::attrs::children_to(&self.children),
                }
            }
        }
    };
}

/// Like `xml_struct!` but for several element names sharing one struct;
/// the actual name is kept in `tag`.
macro_rules! xml_struct_multi {
    (
        $(#[$m:meta])*
        $name:ident = [$($tag:literal),+] {
            $( $(#[$fm:meta])* $field:ident : $ty:ty = $attr:literal ),* $(,)?
        }
        children $child:ty
    ) => {
        $(#[$m])*
        #[derive(Debug, Clone, PartialEq, Default)]
        pub struct $name {
            /// Element name.
            pub tag: String,
            $( $(#[$fm])* pub $field: Option<$ty>, )*
            pub extra: $crate::xml::Attrs,
            pub children: Vec<$child>,
        }
        impl $crate::attrs::XmlType for $name {
            fn accepts(name: &str) -> bool { matches!(name, $($tag)|+) }
            fn from_element(e: $crate::xml::Element) -> Self {
                let mut t = $crate::attrs::AttrTaker::new(e.attrs);
                $( let $field = t.take::<$ty>($attr); )*
                Self {
                    tag: e.name,
                    $( $field, )*
                    extra: t.finish(),
                    children: $crate::attrs::children_from(e.children),
                }
            }
            fn to_element(&self) -> $crate::xml::Element {
                let mut a = Vec::new();
                $( $crate::attrs::put(&mut a, $attr, &self.$field); )*
                a.extend(self.extra.iter().cloned());
                $crate::xml::Element {
                    name: self.tag.clone(),
                    attrs: a,
                    children: $crate::attrs::children_to(&self.children),
                }
            }
        }
    };
}

macro_rules! attr_group {
    (
        $(#[$m:meta])*
        $name:ident {
            $( $(#[$fm:meta])* $field:ident : $ty:ty = $attr:literal ),* $(,)?
        }
    ) => {
        $(#[$m])*
        #[derive(Debug, Clone, PartialEq, Default)]
        pub struct $name {
            $( $(#[$fm])* pub $field: Option<$ty>, )*
        }
        impl $crate::attrs::AttrGroup for $name {
            fn take(t: &mut $crate::attrs::AttrTaker) -> Self {
                Self { $( $field: t.take::<$ty>($attr), )* }
            }
            fn write(&self, out: &mut $crate::xml::Attrs) {
                $( $crate::attrs::put(out, $attr, &self.$field); )*
            }
        }
        impl $name {
            /// Fill unset fields from `parent` (style inheritance).
            pub fn inherit_from(&mut self, parent: &Self) {
                $( if self.$field.is_none() { self.$field = parent.$field.clone(); } )*
            }
        }
    };
}

macro_rules! string_enum {
    (
        $(#[$m:meta])*
        $name:ident { $( $(#[$vm:meta])* $var:ident = $s:literal ),* $(,)? }
    ) => {
        $(#[$m])*
        #[derive(Debug, Clone, PartialEq, Eq, Hash)]
        pub enum $name {
            $( $(#[$vm])* $var, )*
            /// Any other value, kept verbatim.
            Other(String),
        }
        impl $name {
            pub fn as_str(&self) -> &str {
                match self { $( Self::$var => $s, )* Self::Other(s) => s }
            }
        }
        impl $crate::attrs::AttrValue for $name {
            fn parse_attr(s: &str) -> Option<Self> {
                Some(match s { $( $s => Self::$var, )* o => Self::Other(o.to_string()) })
            }
            fn format_attr(&self) -> String { self.as_str().to_string() }
        }
    };
}

macro_rules! child_enum {
    (
        $(#[$m:meta])*
        $name:ident { $( $var:ident($ty:ty) ),* $(,)? }
    ) => {
        $(#[$m])*
        #[derive(Debug, Clone, PartialEq)]
        pub enum $name {
            $( $var($ty), )*
            /// Unmodelled node, kept verbatim.
            Other($crate::xml::Node),
        }
        impl $crate::attrs::Child for $name {
            fn from_node(n: $crate::xml::Node) -> Option<Self> {
                match n {
                    $crate::xml::Node::Element(e) => {
                        $( if <$ty as $crate::attrs::XmlType>::accepts(&e.name) {
                            return Some(Self::$var(<$ty as $crate::attrs::XmlType>::from_element(e)));
                        } )*
                        Some(Self::Other($crate::xml::Node::Element(e)))
                    }
                    other => Some(Self::Other(other)),
                }
            }
            fn to_node(&self) -> $crate::xml::Node {
                match self {
                    $( Self::$var(v) => $crate::xml::Node::Element($crate::attrs::XmlType::to_element(v)), )*
                    Self::Other(n) => n.clone(),
                }
            }
        }
    };
}

pub(crate) use {attr_group, child_enum, string_enum, xml_struct, xml_struct_multi};
