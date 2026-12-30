use std::cmp::Ordering;

pub(crate) fn natural_cmp(mut left: &str, mut right: &str) -> Ordering {
    while !left.is_empty() && !right.is_empty() {
        let a = left.bytes().take_while(u8::is_ascii_digit).count();
        let b = right.bytes().take_while(u8::is_ascii_digit).count();
        if a > 0 && b > 0 {
            let num1 = left[..a].trim_start_matches('0');
            let num2 = right[..b].trim_start_matches('0');
            let cmp = num1.len().cmp(&num2.len()).then_with(|| num1.cmp(num2));
            if !cmp.is_eq() {
                return cmp;
            }
            left = &left[a..];
            right = &right[b..];
        } else {
            let c1 = left.chars().next().unwrap();
            let c2 = right.chars().next().unwrap();
            if c1 != c2 {
                return c1.cmp(&c2);
            }
            left = &left[c1.len_utf8()..];
            right = &right[c2.len_utf8()..];
        }
    }
    left.len().cmp(&right.len())
}
