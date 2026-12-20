//! The configuration of a world as a whole: the sections the modules register ([`Schema`]),
//! the layers they are read from (built-in defaults < built-in preset < the server's file) and
//! the effective result ([`Config`]).

use std::fmt::{self, Write as _};

use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::options::{OptionDoc, Options};
use crate::problems::{ConfigError, Problems};

/// The version of the configuration format this build reads.
pub const VERSION: u32 = 1;

/// The preset of worlds that name none (`plugin:soulgen`).
pub const DEFAULT_PRESET: &str = "default";

/// The top-level key holding the format version.
const VERSION_KEY: &str = "version";

/// A module's section of the configuration (`[rivers]`), registered in the [`Schema`].
///
/// Declare the table with [`options!`](crate::options) next to the module, then name it here.
pub trait Section: Options + Default + Serialize + DeserializeOwned + 'static {
    /// The section's key, e.g. `rivers`.
    const NAME: &'static str;

    /// Rules across options (`depth.min` not above `depth.max`), after the range checks.
    fn rules(&self, problems: &mut Problems) {
        let _ = problems;
    }
}

/// What the configuration of a world may contain: the registered sections and built-in presets.
/// Made once by the world crate; adding a module adds one section line.
#[derive(Debug, Default)]
pub struct Schema {
    sections: Vec<SectionEntry>,
    presets: Vec<(&'static str, &'static str)>,
}

/// The type-erased calls of one section.
#[derive(Debug)]
struct SectionEntry {
    name: &'static str,
    doc: &'static str,
    defaults: fn() -> Result<toml::Value, String>,
    parse: fn(toml::Value, &str, &mut Problems),
    check: fn(toml::Value, &mut Problems),
    reference: fn(&mut Vec<OptionDoc>),
}

/// The effective configuration of a world: every section complete, layered and validated.
/// Resolved once per world; modules read their typed section from it while building.
#[derive(Debug, Clone, PartialEq)]
pub struct Config {
    table: toml::Table,
}

impl Default for Config {
    /// Every section at its built-in default.
    fn default() -> Self {
        let mut table = toml::Table::new();
        table.insert(VERSION_KEY.to_owned(), toml::Value::Integer(VERSION.into()));
        Self { table }
    }
}

impl Config {
    /// The typed section `S`; its defaults if the configuration lacks it.
    pub fn section<S: Section>(&self) -> Result<S, ConfigError> {
        match self.table.get(S::NAME) {
            Some(value) => deserialize::<S>(value.clone()).map_err(|e| {
                ConfigError(vec![format!("{}: {}", S::NAME, e.into_inner().message())])
            }),
            None => Ok(S::default()),
        }
    }

    /// The whole configuration as TOML, every value written out (the pinned form).
    pub fn to_toml(&self) -> String {
        toml::to_string(&self.table).unwrap_or_default()
    }
}

/// Section `S` from `value`, noting the path to a failing option. Every read of a section goes
/// through this one deserializer: each further one would compile all sections' serde code again.
fn deserialize<S: Section>(
    value: toml::Value,
) -> Result<S, serde_path_to_error::Error<toml::de::Error>> {
    serde_path_to_error::deserialize(value)
}

impl Schema {
    /// A schema without sections or presets.
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers the section `S`.
    #[must_use]
    pub fn section<S: Section>(mut self) -> Self {
        self.sections.push(SectionEntry {
            name: S::NAME,
            doc: S::DOC,
            defaults: || toml::Value::try_from(S::default()).map_err(|e| e.to_string()),
            parse: |value, origin, problems| {
                if let Err(e) = deserialize::<S>(value) {
                    let path = e.path().to_string();
                    let at = if path == "." {
                        S::NAME.to_owned()
                    } else {
                        format!("{}.{path}", S::NAME)
                    };
                    problems.push(&format!("{origin}{at}"), e.into_inner().message());
                }
            },
            check: |value, problems| match deserialize::<S>(value) {
                Ok(section) => {
                    section.check(S::NAME, problems);
                    section.rules(problems);
                }
                Err(e) => problems.push(S::NAME, e.into_inner().message()),
            },
            reference: |out| S::reference(S::NAME, out),
        });
        self
    }

    /// Registers the built-in preset `name`: TOML naming only what it changes.
    #[must_use]
    pub fn preset(mut self, name: &'static str, toml: &'static str) -> Self {
        self.presets.push((name, toml));
        self
    }

    /// The names of the built-in presets, in registration order.
    pub fn presets(&self) -> impl Iterator<Item = &'static str> + '_ {
        self.presets.iter().map(|(name, _)| *name)
    }

    /// The configuration of preset `preset` (empty: [`DEFAULT_PRESET`]): the built-in defaults,
    /// then the built-in preset of that name, then `file`, the server's preset file of that name
    /// as `(its path for messages, its text)`. One of the two presets must exist.
    pub fn resolve(&self, preset: &str, file: Option<(&str, &str)>) -> Result<Config, ConfigError> {
        let preset = if preset.is_empty() {
            DEFAULT_PRESET
        } else {
            preset
        };
        let built_in = self.presets.iter().find(|(name, _)| *name == preset);
        if built_in.is_none() && file.is_none() {
            let known: Vec<&str> = self.presets().collect();
            return Err(ConfigError(vec![format!(
                "unknown preset {preset:?} (built in: {}; or add presets/{preset}.toml)",
                known.join(", ")
            )]));
        }
        let mut layers = Vec::new();
        if let Some((name, text)) = built_in {
            layers.push((format!("built-in preset {name}"), *text));
        }
        if let Some((path, text)) = file {
            layers.push((path.to_owned(), text));
        }
        self.layered(&layers)
    }

    /// A complete configuration read back (a pinned world's file): defaults, then `text`.
    pub fn load(&self, origin: &str, text: &str) -> Result<Config, ConfigError> {
        self.layered(&[(origin.to_owned(), text)])
    }

    /// The built-in defaults with `layers` (origin for messages, TOML) applied in order, checked.
    fn layered(&self, layers: &[(String, &str)]) -> Result<Config, ConfigError> {
        let mut problems = Problems::new();
        let mut config = self.defaults(&mut problems);
        for (origin, text) in layers {
            if let Some(layer) = self.parse_layer(origin, text, &mut problems) {
                merge(&mut config.table, layer);
            }
        }
        if problems.is_empty() {
            for section in &self.sections {
                if let Some(value) = config.table.get(section.name) {
                    (section.check)(value.clone(), &mut problems);
                }
            }
        }
        problems.into_result().map(|()| config)
    }

    /// Every section at its default.
    fn defaults(&self, problems: &mut Problems) -> Config {
        let mut config = Config::default();
        for section in &self.sections {
            match (section.defaults)() {
                Ok(value) => {
                    config.table.insert(section.name.to_owned(), value);
                }
                Err(e) => problems.push(section.name, format_args!("defaults unusable: {e}")),
            }
        }
        config
    }

    /// One layer's TOML, its version, known sections and value types checked.
    fn parse_layer(
        &self,
        origin: &str,
        text: &str,
        problems: &mut Problems,
    ) -> Option<toml::Table> {
        let table = match text.parse::<toml::Table>() {
            Ok(table) => table,
            Err(e) => {
                problems.push(origin, e.to_string().trim_end());
                return None;
            }
        };
        let before = problems.len();
        let prefix = format!("{origin}: ");
        for (key, value) in &table {
            if key == VERSION_KEY {
                if value.as_integer() != Some(VERSION.into()) {
                    problems.push(
                        &format!("{prefix}{VERSION_KEY}"),
                        format_args!("{value} is not supported (this build reads {VERSION})"),
                    );
                }
            } else if let Some(section) = self.sections.iter().find(|s| s.name == key) {
                (section.parse)(value.clone(), &prefix, problems);
            } else {
                problems.push(&format!("{prefix}{key}"), "unknown section");
            }
        }
        (problems.len() == before).then_some(table)
    }

    /// The option reference in Markdown: every section and option with type, default, range
    /// and documentation.
    pub fn reference(&self) -> String {
        let mut out = String::new();
        // Writing to a `String` cannot fail.
        let _ = self.write_reference(&mut out);
        out
    }

    fn write_reference(&self, out: &mut String) -> fmt::Result {
        out.push_str(REFERENCE_HEADER);
        let presets: Vec<String> = self.presets().map(|p| format!("`{p}`")).collect();
        writeln!(out, "Built-in presets: {}.", presets.join(", "))?;
        for section in &self.sections {
            write!(
                out,
                "\n## `[{}]`\n\n{}",
                section.name,
                doc_text(section.doc)
            )?;
            let mut options = Vec::new();
            (section.reference)(&mut options);
            for option in &options {
                write_option(out, option)?;
            }
        }
        Ok(())
    }
}

/// The start of the generated reference.
const REFERENCE_HEADER: &str = "# SoulGen configuration reference

Generated from the doc comments of the configuration types (`soulgen_world::config::schema`);
do not edit. Regenerate with `SOULGEN_BLESS=1 cargo test -p soulgen-world reference`.

A world chooses a preset with `generator = \"plugin:soulgen:<preset>\"` (without `:<preset>`:
`default`). Its configuration is layered: built-in defaults, then the built-in preset of that
name, then the server's file `plugins/soulgen/<dimension>/presets/<preset>.toml` (`<dimension>`:
`overworld`). A file names only what it changes; unknown keys and values out of range refuse
the world with every problem listed.

When a world is created, its effective configuration is pinned to
`plugins/soulgen/<dimension>/worlds/<world>.toml` and used from then on, so editing a preset never cuts
seams into existing worlds. Delete that file to re-pin the world to its preset (new chunks may
then not match old ones).

Top level: `version` (`u32`, default `1`): the format version; files may leave it out.

";

/// Appends one option of the reference.
fn write_option(out: &mut String, option: &OptionDoc) -> fmt::Result {
    write!(out, "\n### `{}`\n\n{}", option.path, doc_text(option.doc))?;
    match &option.default {
        Some(default) => {
            write!(out, "\nType `{}`, default `{default}`", option.ty)?;
            if let Some(range) = option.range {
                write!(out, ", range `{range}`")?;
            }
            writeln!(out, ".")
        }
        None => writeln!(out, "\nTable (`{}`).", option.ty),
    }
}

/// A doc comment as Markdown paragraph text: each line without the leading space.
fn doc_text(doc: &str) -> String {
    doc.lines()
        .map(|line| line.strip_prefix(' ').unwrap_or(line))
        .fold(String::new(), |mut text, line| {
            text.push_str(line);
            text.push('\n');
            text
        })
}

/// Lays `layer` over `base`: tables merge key by key, every other value (lists included)
/// replaces the one below.
fn merge(base: &mut toml::Table, layer: toml::Table) {
    for (key, value) in layer {
        match (base.get_mut(&key), value) {
            (Some(toml::Value::Table(below)), toml::Value::Table(above)) => merge(below, above),
            (_, value) => {
                base.insert(key, value);
            }
        }
    }
}
