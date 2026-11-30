//! Java's formatting of numbers, which differs from Rust's: `Double.toString` (at least one
//! digit after the point, scientific notation below 10^-3 and from 10^7) and
//! `String.format("%.Nf")` (which rounds the exact value half up, where Rust rounds half to
//! even). Major functions: [`double`], [`fixed`].

//=======================================
/// Write a double as Java's `Double.toString` does: the shortest digits that identify it,
/// "1.0" rather than "1", "1.0E-4" and "1.2E7" for small and large magnitudes.
///
/// * `value` - the number
///
/// Returns the text.
pub fn double(value: f64) -> String {
    if value.is_nan() {
        return "NaN".to_string();
    }
    if value.is_infinite() {
        return if value > 0.0 { "Infinity" } else { "-Infinity" }.to_string();
    }
    if value == 0.0 {
        return if value.is_sign_negative() { "-0.0" } else { "0.0" }.to_string();
    }
    let sci = format!("{:e}", value.abs());            // shortest digits: "4e-4", "1.2345e7"
    let (mantissa, exponent) = sci.split_once('e').unwrap();
    let exponent: i32 = exponent.parse().unwrap();
    let digits: String = mantissa.chars().filter(|c| c.is_ascii_digit()).collect();
    let sign = if value < 0.0 { "-" } else { "" };
    let magnitude = value.abs();
    if (1e-3..1e7).contains(&magnitude) {
        let point = exponent + 1;                       // digits before the decimal point
        let (int_part, frac_part) = if point <= 0 {
            ("0".to_string(), format!("{}{}", "0".repeat((-point) as usize), digits))
        } else if point as usize >= digits.len() {
            (format!("{}{}", digits, "0".repeat(point as usize - digits.len())), String::new())
        } else {
            (digits[..point as usize].to_string(), digits[point as usize..].to_string())
        };
        let frac = if frac_part.is_empty() { "0".to_string() } else { frac_part };
        format!("{}{}.{}", sign, int_part, frac)
    } else {
        let frac = if digits.len() > 1 { &digits[1..] } else { "0" };
        format!("{}{}.{}E{}", sign, &digits[..1], frac, exponent)
    }
}

//=======================================
/// Write a double with a fixed number of decimals, as Java's `String.format("%.Nf")`:
/// the shortest decimal digits that identify the double (those of `Double.toString`) are
/// rounded half up.
///
/// * `value` - the number
/// * `decimals` - the number of digits after the point
///
/// Returns the text.
pub fn fixed(value: f64, decimals: usize) -> String {
    if !value.is_finite() {
        return double(value);
    }
    // the shortest digits and the exponent of the first one: 11.9345 -> "119345", 1
    let sci = format!("{:e}", value.abs());
    let (mantissa, exponent) = sci.split_once('e').unwrap();
    let exponent: i64 = exponent.parse().unwrap();
    let shortest: Vec<u8> = mantissa.bytes().filter(|b| b.is_ascii_digit()).map(|b| b - b'0').collect();
    // the digits of the integer part and of the fraction, padded with zeros
    let int_count = (exponent + 1).max(0) as usize;
    let mut all: Vec<u8> = Vec::new();
    if exponent < 0 {
        all.extend(std::iter::repeat(0).take((-exponent) as usize));
        all.extend(shortest.iter());
    } else {
        all.extend(shortest.iter());
    }
    let int_len = if exponent < 0 { 1 } else { int_count };
    if exponent < 0 {
        // a leading zero for the integer part: "0" then the fraction digits
        all.remove(0);
        all.insert(0, 0);
    }
    while all.len() < int_len + decimals + 1 {
        all.push(0);
    }
    let mut digits: Vec<u8> = all[..int_len + decimals].to_vec();
    let round_up = all[int_len + decimals] >= 5;
    if round_up {
        let mut index = digits.len();
        loop {
            if index == 0 {
                digits.insert(0, 1);
                break;
            }
            index -= 1;
            if digits[index] == 9 {
                digits[index] = 0;
            } else {
                digits[index] += 1;
                break;
            }
        }
    }
    let int_len = digits.len() - decimals;
    let mut out = String::new();
    if value.is_sign_negative() {
        out.push('-');               // as Java, also for a negative number that rounds to zero
    }
    for &d in &digits[..int_len] {
        out.push((b'0' + d) as char);
    }
    if decimals > 0 {
        out.push('.');
        for &d in &digits[int_len..] {
            out.push((b'0' + d) as char);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn java_doubles() {
        assert_eq!(double(1.0), "1.0");
        assert_eq!(double(4e-4), "4.0E-4");
        assert_eq!(double(0.0164), "0.0164");
        assert_eq!(double(12345678.0), "1.2345678E7");
        assert_eq!(double(100.0), "100.0");
        assert_eq!(double(-2.5), "-2.5");
        assert_eq!(fixed(11.25, 1), "11.3");
        assert_eq!(fixed(0.125, 2), "0.13");
        assert_eq!(fixed(2.0, 3), "2.000");
        assert_eq!(fixed(-0.04, 1), "-0.0");
        assert_eq!(fixed(9.96, 1), "10.0");
        assert_eq!(fixed(0.125, 1), "0.1");
        assert_eq!(fixed(11.9345, 3), "11.935");
        assert_eq!(fixed(8.5185, 3), "8.519");
        assert_eq!(fixed(0.15, 1), "0.2");
        assert_eq!(fixed(0.0004, 2), "0.00");
        assert_eq!(fixed(0.0005, 3), "0.001");
        assert_eq!(fixed(123.0, 0), "123");
    }
}
