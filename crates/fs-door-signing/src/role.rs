//! `Role`: what a key may sign, a closed set.
//!
//! Pattern: Value object, a closed set (it grows only by a reviewed change of this crate).

/// What a trusted key is for. A key of another role is refused with the same equal refusal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    /// Packages the installer stages.
    Package,
    /// The signed catalog.
    Catalog,
    /// Files of the format packages.
    Format,
    /// The signed plan of an elevated install: the helper runs only what a plan of this role says.
    Plan,
}

impl Role {
    /// Reads the name of a role; `None` for any other text.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "package" => Some(Self::Package),
            "catalog" => Some(Self::Catalog),
            "format" => Some(Self::Format),
            "plan" => Some(Self::Plan),
            _ => None,
        }
    }

    /// The name of the role.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Package => "package",
            Self::Catalog => "catalog",
            Self::Format => "format",
            Self::Plan => "plan",
        }
    }
}
