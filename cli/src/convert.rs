//! Enum↔string conversion macros and trait, vendored into `mast-cli`.
//!
//! ADR-009 B3 relocated the small slice of `mast-internal-convert` that the
//! client actually uses (`str_enum!`, `project_enum!`, and the `KeyedEnum`
//! trait they rely on) into the CLI crate itself, so `mast-cli` no longer
//! depends on `mast-internal-convert`. The macro bodies reference `$crate`,
//! which now resolves to `mast_cli`; the trait below is the `$crate::KeyedEnum`
//! the `str_enum!` expansion needs.

/// Trait for enums with a bijective mapping to string keys.
pub trait KeyedEnum: Sized {
    /// Returns the wire string for this variant.
    fn as_str(&self) -> &'static str;

    /// Looks up a variant by its wire string. Returns `None` for unknown keys.
    fn from_key(s: &str) -> Option<Self>;

    /// Returns a slice of all variants in declaration order. Part of the
    /// vendored trait surface; the `str_enum!`-generated impl always provides
    /// it even though the CLI client does not currently call it directly.
    #[allow(dead_code)]
    fn variants() -> &'static [Self];
}

/// Generates `as_str()`, `KeyedEnum`, `FromStr`, and `Display` for an enum with
/// a fixed string mapping. Mirrors `mast-internal-convert`'s `str_enum!`.
#[macro_export]
macro_rules! str_enum {
    // ── strict mode with unit error ──────────────────────────────────
    (
        impl $Enum:ident {
            $( $Variant:ident => $key:expr ),+ $(,)?
        }
        strict(());
    ) => {
        $crate::str_enum!(@core $Enum { $( $Variant => $key ),+ });

        impl ::core::str::FromStr for $Enum {
            type Err = ();

            fn from_str(s: &str) -> ::core::result::Result<Self, Self::Err> {
                <Self as $crate::convert::KeyedEnum>::from_key(s).ok_or(())
            }
        }
    };

    // ── strict mode with named error type (tuple struct) ─────────────
    (
        impl $Enum:ident {
            $( $Variant:ident => $key:expr ),+ $(,)?
        }
        strict( $ErrType:ty );
    ) => {
        $crate::str_enum!(@core $Enum { $( $Variant => $key ),+ });

        impl ::core::str::FromStr for $Enum {
            type Err = $ErrType;

            fn from_str(s: &str) -> ::core::result::Result<Self, Self::Err> {
                <Self as $crate::convert::KeyedEnum>::from_key(s)
                    .ok_or_else(|| <$ErrType>::from(s.to_string()))
            }
        }
    };

    // ── internal: shared core (as_str, KeyedEnum, Display) ────────────
    (@core $Enum:ident { $( $Variant:ident => $key:expr ),+ }) => {
        impl $Enum {
            /// Stable string key for this variant.
            pub fn as_str(&self) -> &'static str {
                match self {
                    $( $Enum::$Variant => $key ),+
                }
            }
        }

        impl $crate::convert::KeyedEnum for $Enum {
            fn as_str(&self) -> &'static str {
                $Enum::as_str(self)
            }

            fn from_key(s: &str) -> ::core::option::Option<Self> {
                match s {
                    $( $key => ::core::option::Option::Some($Enum::$Variant), )+
                    _ => ::core::option::Option::None,
                }
            }

            fn variants() -> &'static [Self] {
                &[ $( $Enum::$Variant ),+ ]
            }
        }

        impl ::core::fmt::Display for $Enum {
            fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
                f.write_str($crate::convert::KeyedEnum::as_str(self))
            }
        }
    };
}

/// Generates a `From<A> for B` impl that maps variants 1:1. Mirrors
/// `mast-internal-convert`'s `project_enum!`.
#[macro_export]
macro_rules! project_enum {
    (
        $Src:ident => $Dst:ty {
            $( $SrcVariant:ident => $DstVariant:ident ),+ $(,)?
        }
    ) => {
        impl ::core::convert::From<$Src> for $Dst {
            fn from(v: $Src) -> Self {
                match v {
                    $( $Src::$SrcVariant => <$Dst>::$DstVariant ),+
                }
            }
        }
    };
}
