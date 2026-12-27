// This replaces d/arithmetic.d

//! Numeric conventions for the interpreter.

// Most of arithmetic.d has no Rust counterpart because
// Rust has built-in arithmetic operations +,-,*,/, etc.
// between objects of the same type. When we need to do
// an operation between objects of differing types later
// we will manually convert.

/// A code for the hash of an M2 object.
///
/// Hash arithmetic must wrap around on overflow, but Rust panics on overflow
/// in debug builds, so combine hash codes with `wrapping_add`/`wrapping_mul`.
pub type HashCode = u64;

// These tests mostly verify known behavior.
// We include them to ensure that things behave
// like we want them to later when we replace d code.
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[cfg(debug_assertions)]
    #[should_panic(expected = "attempt to add with overflow")]
    fn overflow_panic() {
        let _ = std::hint::black_box(u64::MAX) + 1;
    }

    #[test]
    fn wrapping_add_max_is_zero() {
        assert_eq!(u64::MAX.wrapping_add(1), 0);
    }

    #[test]
    fn wrapping_mul_shifts_up() {
        assert_eq!(u64::MAX.wrapping_mul(2), u64::MAX - 1);
    }

    #[test]
    #[allow(clippy::manual_rotate)] // We are writing this to compare to D
    fn rotation_vs_bitwise_or() {
        let x: HashCode = u64::MAX - 42;
        assert_eq!((x >> 54) | (x << 10), x.rotate_left(10));
    }

    #[test]
    fn truncating_div() {
        assert_eq!(-7 / 2, -3);
    }

    #[test]
    fn remainder_to_zero() {
        assert_eq!(-7 % 2, -1);
    }

    #[test]
    fn remainder_as_euclid() {
        assert_eq!((-7i32).rem_euclid(2), 1);
    }

    #[test]
    #[allow(clippy::cast_possible_truncation)]
    fn truncating_as() {
        assert_eq!(300i32 as u8, 44);
    }

    #[test]
    fn try_from_error() {
        assert!(u8::try_from(300i32).is_err());
    }

    #[test]
    fn size_preserves_value() {
        assert_eq!(i64::from(-1i32), -1);
        assert_eq!(u64::from(255u8), 255);
    }

    #[test]
    fn bitwise_shriek() {
        assert_eq!(!0u8, 255);
        assert_ne!(0b1_0010_1100_i32 & !255, 0);
    }
}
