//! Bounded recognition of Python number boundaries within committed code.

#[derive(Clone, Copy)]
pub(super) enum Digits {
    Integer,
    Fraction,
    Exponent,
    Radix(u8),
}

impl Digits {
    fn accepts(self, byte: u8) -> bool {
        match self {
            Self::Radix(2) => matches!(byte, b'0' | b'1'),
            Self::Radix(8) => matches!(byte, b'0'..=b'7'),
            Self::Radix(_) => byte.is_ascii_hexdigit(),
            _ => byte.is_ascii_digit(),
        }
    }
}

#[derive(Clone, Copy)]
pub(super) enum Number {
    LeadingZero,
    Digits(Digits),
    Required(Digits),
    RadixPrefix(u8),
    Point,
    Exponent,
    Imaginary,
}

impl Number {
    pub(super) fn first(digit: u8) -> Self {
        if digit == b'0' { Self::LeadingZero } else { Self::Digits(Digits::Integer) }
    }

    pub(super) fn starting_with_point() -> Self {
        Self::Digits(Digits::Fraction)
    }

    /// Failure to extend leaves the next byte for the following token. Only complete
    /// states may produce a number at that boundary.
    pub(super) fn extend(self, byte: u8) -> Option<Self> {
        match self {
            Self::LeadingZero => match byte.to_ascii_lowercase() {
                b'b' => Some(Self::RadixPrefix(2)),
                b'o' => Some(Self::RadixPrefix(8)),
                b'x' => Some(Self::RadixPrefix(16)),
                _ => Self::Digits(Digits::Integer).extend(byte),
            },
            Self::RadixPrefix(radix) if byte == b'_' => Some(Self::Required(Digits::Radix(radix))),
            Self::RadixPrefix(radix) => Self::Required(Digits::Radix(radix)).extend(byte),
            Self::Required(digits) if digits.accepts(byte) => Some(Self::Digits(digits)),
            Self::Required(_) | Self::Imaginary => None,
            Self::Exponent if matches!(byte, b'+' | b'-') => Some(Self::Required(Digits::Exponent)),
            Self::Exponent => Self::Required(Digits::Exponent).extend(byte),
            Self::Point if byte.is_ascii_digit() => Some(Self::Digits(Digits::Fraction)),
            Self::Point => Self::decimal_suffix(byte, false, true),
            Self::Digits(digits) if digits.accepts(byte) => Some(self),
            Self::Digits(digits) if byte == b'_' => Some(Self::Required(digits)),
            Self::Digits(Digits::Radix(_)) => None,
            Self::Digits(digits) => Self::decimal_suffix(
                byte,
                matches!(digits, Digits::Integer),
                !matches!(digits, Digits::Exponent),
            ),
        }
    }

    fn decimal_suffix(byte: u8, point: bool, exponent: bool) -> Option<Self> {
        match byte.to_ascii_lowercase() {
            b'.' if point => Some(Self::Point),
            b'e' if exponent => Some(Self::Exponent),
            b'j' => Some(Self::Imaginary),
            _ => None,
        }
    }

    pub(super) fn invalid_radix_digit(self, byte: u8) -> bool {
        matches!(self, Self::Digits(digits @ Digits::Radix(_))
            if byte.is_ascii_digit() && !digits.accepts(byte))
    }

    pub(super) fn complete(self) -> bool {
        !matches!(self, Self::Required(_) | Self::RadixPrefix(_) | Self::Exponent)
    }
}
