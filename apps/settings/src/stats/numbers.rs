//! 给人看的数：千位分隔与万 / 亿紧凑格式。

use crate::i18n::tr;

/// 千位分隔：`12345` → `12,345`（分隔符随界面语言）。
pub fn group_digits(value: u64) -> String {
    let separator = tr("numbers.thousands_separator");
    let digits = value.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3 * separator.len());
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            out.push_str(separator);
        }
        out.push(digit);
    }
    out
}

/// 一万以上的数拆成一位小数与单位：界面语言按万进（中文、日文）就是万 / 亿，否则千 / 百万 / 十亿。
pub fn compact(value: u64) -> Option<(String, &'static str)> {
    if value < 10_000 {
        return None;
    }
    let units: &[(f64, &str)] = if tr("numbers.myriad") == "true" {
        &[(1e8, "numbers.unit_2"), (1e4, "numbers.unit_1")]
    } else {
        &[
            (1e9, "numbers.unit_3"),
            (1e6, "numbers.unit_2"),
            (1e3, "numbers.unit_1"),
        ]
    };
    let value = value as f64;
    units
        .iter()
        .find(|(size, _)| value >= *size)
        .map(|(size, unit)| (trim_decimal(value / size), tr(unit)))
}

/// 一位小数，`.0` 去掉；小数点随界面语言。
fn trim_decimal(value: f64) -> String {
    let text = format!("{value:.1}");
    let text = text.strip_suffix(".0").map_or(text.clone(), str::to_owned);
    text.replace('.', tr("numbers.decimal_separator"))
}

#[cfg(test)]
mod tests {
    use super::{compact, group_digits};

    #[test]
    fn numbers_read_in_chinese_units() {
        bamboo_slip_i18n::pin_locale("zh-Hans");
        assert_eq!(group_digits(1_234_567), "1,234,567");
        assert_eq!(compact(9_999), None);
        assert_eq!(compact(123_000), Some(("12.3".to_owned(), "万")));
        assert_eq!(compact(250_000_000), Some(("2.5".to_owned(), "亿")));
    }
}
