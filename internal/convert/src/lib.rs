#![forbid(unsafe_code)]

//! Enum↔string conversion macros and trait.
//!
//! Eliminates repetitive `as_str()` + `FromStr` + `Display` + `Serialize`
//! boilerplate for enums with a fixed string mapping. Also provides
//! `project_enum!` for 1:1 `From<A> for B` variant mappings.

/// Trait for enums with a bijective mapping to string keys.
pub trait KeyedEnum: Sized {
    /// Returns the wire string for this variant.
    fn as_str(&self) -> &'static str;

    /// Looks up a variant by its wire string. Returns `None` for unknown keys.
    fn from_key(s: &str) -> Option<Self>;

    /// Returns a slice of all variants in declaration order.
    fn variants() -> &'static [Self];
}

/// Generates `as_str()`, `KeyedEnum`, `FromStr`, `Display`, and optionally
/// `Serialize` for an enum with a fixed string mapping.
///
/// # Strict mode with unit error
///
/// ```ignore
/// str_enum! {
///     impl MyEnum {
///         Variant1 => "variant-1",
///         Variant2 => "variant-2",
///     }
///     strict(());
/// }
/// ```
///
/// Generates `FromStr` with `type Err = ()` and `Err(())` on unknown input.
///
/// # Strict mode with named error type
///
/// ```ignore
/// str_enum! {
///     impl MyEnum {
///         Variant1 => "variant-1",
///         Variant2 => "variant-2",
///     }
///     strict(UnknownMyEnum);
/// }
/// ```
///
/// Generates `FromStr` with `type Err = UnknownMyEnum` and
/// `Err(UnknownMyEnum(s.to_string()))` on unknown input.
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
                <Self as $crate::KeyedEnum>::from_key(s).ok_or(())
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
                <Self as $crate::KeyedEnum>::from_key(s)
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

        impl $crate::KeyedEnum for $Enum {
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
                f.write_str($crate::KeyedEnum::as_str(self))
            }
        }
    };
}

/// Generates a `Serialize` impl that delegates to `KeyedEnum::as_str`.
///
/// Separated from `str_enum!` so that `#[cfg(feature = "serde")]` is
/// evaluated in the calling crate's feature set, not the convert crate's.
/// Crates that depend on serde invoke this macro once after `str_enum!`.
#[macro_export]
macro_rules! str_enum_serialize {
    ( $Enum:ident ) => {
        impl ::serde::Serialize for $Enum {
            fn serialize<S>(&self, serializer: S) -> ::core::result::Result<S::Ok, S::Error>
            where
                S: ::serde::Serializer,
            {
                serializer.serialize_str($crate::KeyedEnum::as_str(self))
            }
        }
    };
}

/// Generates a `From<A> for B` impl that maps variants 1:1.
///
/// ```ignore
/// project_enum! {
///     Direction => mast_store::catalog::TraversalDirection {
///         In => In,
///         Out => Out,
///     }
/// }
/// ```
///
/// Expands to:
///
/// ```ignore
/// impl From<Direction> for mast_store::catalog::TraversalDirection {
///     fn from(v: Direction) -> Self {
///         match v {
///             Direction::In => mast_store::catalog::TraversalDirection::In,
///             Direction::Out => mast_store::catalog::TraversalDirection::Out,
///         }
///     }
/// }
/// ```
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

#[cfg(test)]
mod tests {
    use super::*;

    // ── str_enum! with unit error ────────────────────────────────────

    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    enum Color {
        Red,
        Green,
        Blue,
    }

    str_enum! {
        impl Color {
            Red => "red",
            Green => "green",
            Blue => "blue",
        }
        strict(());
    }

    #[test]
    fn as_str_returns_expected_keys() {
        assert_eq!(Color::Red.as_str(), "red");
        assert_eq!(Color::Green.as_str(), "green");
        assert_eq!(Color::Blue.as_str(), "blue");
    }

    #[test]
    fn from_str_round_trips() {
        for v in Color::variants() {
            let s = v.as_str();
            let parsed: Color = s.parse().unwrap();
            assert_eq!(*v, parsed);
        }
    }

    #[test]
    fn from_str_rejects_unknown() {
        let result: Result<Color, ()> = "yellow".parse();
        assert!(result.is_err());
    }

    #[test]
    fn display_matches_as_str() {
        for v in Color::variants() {
            assert_eq!(format!("{v}"), v.as_str());
        }
    }

    #[test]
    fn from_key_returns_some_for_known() {
        assert_eq!(Color::from_key("red"), Some(Color::Red));
        assert_eq!(Color::from_key("green"), Some(Color::Green));
        assert_eq!(Color::from_key("blue"), Some(Color::Blue));
    }

    #[test]
    fn from_key_returns_none_for_unknown() {
        assert_eq!(Color::from_key("purple"), None);
    }

    #[test]
    fn variants_returns_all_in_declaration_order() {
        let vs = Color::variants();
        assert_eq!(vs, &[Color::Red, Color::Green, Color::Blue]);
    }

    // ── str_enum! with named error type ──────────────────────────────

    #[derive(Debug, Clone, PartialEq, Eq)]
    struct UnknownSize(pub String);

    impl From<String> for UnknownSize {
        fn from(s: String) -> Self {
            UnknownSize(s)
        }
    }

    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    enum Size {
        Small,
        Large,
    }

    str_enum! {
        impl Size {
            Small => "small",
            Large => "large",
        }
        strict(UnknownSize);
    }

    #[test]
    fn named_error_from_str_works() {
        let ok: Result<Size, UnknownSize> = "small".parse();
        assert_eq!(ok.unwrap(), Size::Small);

        let err: Result<Size, UnknownSize> = "medium".parse();
        assert_eq!(err.unwrap_err(), UnknownSize("medium".to_string()));
    }

    // ── project_enum! ────────────────────────────────────────────────

    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    enum Direction {
        Up,
        Down,
    }

    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    enum Arrow {
        Up,
        Down,
    }

    project_enum! {
        Direction => Arrow {
            Up => Up,
            Down => Down,
        }
    }

    #[test]
    fn project_enum_converts() {
        let a: Arrow = Direction::Up.into();
        assert_eq!(a, Arrow::Up);

        let b: Arrow = Direction::Down.into();
        assert_eq!(b, Arrow::Down);
    }
}
