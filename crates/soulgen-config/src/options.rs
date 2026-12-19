//! Typed option tables: the [`Options`] trait every configuration type implements, and the
//! [`options!`](crate::options) macro that declares a table once (doc comment, default, range)
//! and derives its parsing, defaults, range checks and reference documentation from that.

use serde::Serialize;

use crate::problems::{Problems, join};

/// A value or table of the configuration.
///
/// Tables declared with [`options!`](crate::options) implement it with their checks and
/// documentation. Plain values (numbers, `bool`, `String`) implement it without checks; an enum
/// used as an option value implements it with an empty `impl Options for MyEnum {}`.
pub trait Options {
    /// Whether this is a table of options (documented option by option) rather than a value.
    const TABLE: bool = false;

    /// The documentation of the table type itself (its doc comment).
    const DOC: &'static str = "";

    /// Checks ranges and rules of this value found at `at`.
    fn check(&self, at: &str, problems: &mut Problems) {
        let _ = (at, problems);
    }

    /// Adds the documentation of every option inside this table, found at `at`.
    fn reference(at: &str, out: &mut Vec<OptionDoc>) {
        let _ = (at, out);
    }
}

/// The documentation of one option, for the generated reference.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OptionDoc {
    /// Its path, e.g. `rivers.depth_blocks` (`[]` marks the elements of a list of tables).
    pub path: String,
    /// The Rust type, e.g. `u32`.
    pub ty: &'static str,
    /// Its default as TOML; `None` for tables.
    pub default: Option<String>,
    /// The allowed range, e.g. `1..=24`.
    pub range: Option<&'static str>,
    /// Its doc comment: what it changes, unit and meaning.
    pub doc: &'static str,
}

macro_rules! plain_values {
    ($($ty:ty),*) => {
        $(impl Options for $ty {})*
    };
}

plain_values!(
    bool, i8, i16, i32, i64, u8, u16, u32, u64, usize, f32, f64, String
);

impl<T: Options> Options for Option<T> {
    fn check(&self, at: &str, problems: &mut Problems) {
        if let Some(value) = self {
            value.check(at, problems);
        }
    }
}

impl<T: Options> Options for Vec<T> {
    const TABLE: bool = T::TABLE;
    const DOC: &'static str = T::DOC;

    fn check(&self, at: &str, problems: &mut Problems) {
        for (i, value) in self.iter().enumerate() {
            value.check(&format!("{at}[{i}]"), problems);
        }
    }

    fn reference(at: &str, out: &mut Vec<OptionDoc>) {
        T::reference(&format!("{at}[]"), out);
    }
}

/// The defaults of a table as TOML, for the reference; empty if they cannot be written.
#[doc(hidden)]
pub fn defaults_of<T: Serialize>(table: &T) -> toml::Table {
    toml::Table::try_from(table).unwrap_or_default()
}

/// The documentation of one field of a table; used by [`options!`](crate::options).
#[doc(hidden)]
pub fn field_doc<T: Options>(
    path: String,
    ty: &'static str,
    default: Option<&toml::Value>,
    range: Option<&'static str>,
    doc: &'static str,
    out: &mut Vec<OptionDoc>,
) {
    let table = default.and_then(toml::Value::as_table);
    let default = if T::TABLE {
        None
    } else {
        Some(default.map_or_else(|| "none".to_owned(), ToString::to_string))
    };
    let at = path.clone();
    out.push(OptionDoc {
        path,
        ty,
        default,
        range,
        doc,
    });
    let first = out.len();
    T::reference(&at, out);
    // A table's own defaults may differ from its type's (`villages` and `igloos` share a type):
    // the options inside show the defaults of this field.
    let Some(table) = table else { return };
    for option in out.iter_mut().skip(first) {
        let Some(inner) = option
            .path
            .strip_prefix(&at)
            .and_then(|p| p.strip_prefix('.'))
        else {
            continue;
        };
        let mut value = None;
        let mut inside = Some(table);
        for key in inner.split('.') {
            value = inside.and_then(|t| t.get(key));
            inside = value.and_then(toml::Value::as_table);
        }
        if let Some(value) = value.filter(|v| !v.is_table()) {
            option.default = Some(value.to_string());
        }
    }
}

/// Checks one field of a table; used by [`options!`](crate::options).
#[doc(hidden)]
pub fn check_field<T: Options>(at: &str, name: &str, value: &T, problems: &mut Problems) {
    value.check(&join(at, name), problems);
}

/// Declares a table of options: the struct, its defaults, its range checks and its reference
/// documentation, from one declaration.
///
/// Each field has a doc comment (the user documentation: what it changes, unit), a default
/// and optionally an inclusive range of literals:
///
/// ```
/// soulgen_config::options! {
///     /// Rivers: how big they are carved.
///     pub struct Rivers {
///         /// Depth of the largest rivers below their banks, in blocks.
///         pub depth_blocks: u32 = 10, 1..=24;
///         /// Whether rivers meander.
///         pub meanders: bool = true;
///     }
/// }
/// ```
///
/// The struct reads from TOML with unknown keys refused and missing keys at their defaults.
/// A field of a type declared with this macro is a nested table, checked and documented with
/// its own fields. The crate using the macro needs `serde` as a dependency.
#[macro_export]
macro_rules! options {
    (
        $(#[doc = $table_doc:literal])*
        $vis:vis struct $name:ident {
            $(
                $(#[doc = $doc:literal])*
                $field_vis:vis $field:ident : $ty:ty = $default:expr $(, $min:literal ..= $max:literal)?;
            )*
        }
    ) => {
        $(#[doc = $table_doc])*
        #[derive(Debug, Clone, PartialEq, ::serde::Serialize, ::serde::Deserialize)]
        #[serde(deny_unknown_fields, default)]
        $vis struct $name {
            $(
                $(#[doc = $doc])*
                $field_vis $field: $ty,
            )*
        }

        impl ::core::default::Default for $name {
            fn default() -> Self {
                Self {
                    $($field: $default,)*
                }
            }
        }

        impl $crate::Options for $name {
            const TABLE: bool = true;
            const DOC: &'static str = concat!($($table_doc, "\n",)*);

            fn check(&self, at: &str, problems: &mut $crate::Problems) {
                $(
                    $(problems.range(
                        &$crate::join(at, stringify!($field)),
                        &self.$field,
                        &$min,
                        &$max,
                    );)?
                    $crate::options::check_field(at, stringify!($field), &self.$field, problems);
                )*
            }

            fn reference(at: &str, out: &mut ::std::vec::Vec<$crate::OptionDoc>) {
                let defaults = $crate::options::defaults_of(&<Self as ::core::default::Default>::default());
                $(
                    $crate::options::field_doc::<$ty>(
                        $crate::join(at, stringify!($field)),
                        stringify!($ty),
                        defaults.get(stringify!($field)),
                        $crate::__option_range!($($min, $max)?),
                        concat!($($doc, "\n",)*),
                        out,
                    );
                )*
            }
        }
    };
}

/// The documented range of an option; used by [`options!`](crate::options).
#[doc(hidden)]
#[macro_export]
macro_rules! __option_range {
    () => {
        None
    };
    ($min:literal, $max:literal) => {
        Some(concat!(stringify!($min), "..=", stringify!($max)))
    };
}

#[cfg(test)]
mod tests {
    use crate::{OptionDoc, Options, Problems};

    crate::options! {
        /// A depth profile.
        pub(crate) struct Depth {
            /// Smallest depth, in blocks.
            pub(crate) min: i32 = 2, -4..=8;
            /// Largest depth, in blocks.
            pub(crate) max: i32 = 10, 1..=24;
        }
    }

    crate::options! {
        /// Test rivers.
        pub(crate) struct Rivers {
            /// Share of land with rivers.
            pub(crate) share: f64 = 0.5, 0.0..=1.0;
            /// Names.
            pub(crate) names: Vec<String> = vec!["a".to_owned()];
            /// The depths.
            pub(crate) depth: Depth = Depth { min: 3, max: 10 };
            /// Depths per order.
            pub(crate) orders: Vec<Depth> = Vec::new();
        }
    }

    #[test]
    fn defaults_and_missing_keys() {
        let rivers: Rivers = toml::from_str("share = 0.25\n[depth]\nmax = 12").unwrap();
        assert_eq!(rivers.share, 0.25);
        assert_eq!(rivers.depth, Depth { min: 2, max: 12 });
        assert_eq!(rivers.names, ["a"]);
        assert!(toml::from_str::<Rivers>("[depth]\nmaxx = 1").is_err());
    }

    #[test]
    fn checks_reach_nested_tables_and_lists() {
        let rivers = Rivers {
            share: 2.0,
            depth: Depth { min: 2, max: 40 },
            orders: vec![Depth::default(), Depth { min: -5, max: 3 }],
            ..Rivers::default()
        };
        let mut problems = Problems::new();
        rivers.check("rivers", &mut problems);
        assert_eq!(
            problems.into_result().unwrap_err().0,
            [
                "rivers.share: 2 is above 1",
                "rivers.depth.max: 40 is above 24",
                "rivers.orders[1].min: -5 is below -4",
            ]
        );
    }

    #[test]
    fn reference_lists_every_option() {
        let mut out = Vec::new();
        Rivers::reference("rivers", &mut out);
        let paths: Vec<&str> = out.iter().map(|d| d.path.as_str()).collect();
        assert_eq!(
            paths,
            [
                "rivers.share",
                "rivers.names",
                "rivers.depth",
                "rivers.depth.min",
                "rivers.depth.max",
                "rivers.orders",
                "rivers.orders[].min",
                "rivers.orders[].max",
            ]
        );
        assert_eq!(
            out[3],
            OptionDoc {
                path: "rivers.depth.min".to_owned(),
                ty: "i32",
                default: Some("3".to_owned()),
                range: Some("-4..=8"),
                doc: " Smallest depth, in blocks.\n",
            }
        );
        assert_eq!(out[1].default.as_deref(), Some("[\"a\"]"));
        assert_eq!(out[2].default, None);
        assert_eq!(Rivers::DOC, " Test rivers.\n");
    }
}
