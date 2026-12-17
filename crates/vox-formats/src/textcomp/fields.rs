//! Per-kind field tables, C-style numeric formatting and typed
//! value parsing for text components (REA report 13 §2.3/§3.3).

/// C `printf("%g")` equivalent (6 significant digits, trailing
/// zeros stripped, exponent with at least two digits).
pub fn fmt_g(v: f64) -> String {
    if v.is_nan() {
        return "nan".into();
    }
    if v.is_infinite() {
        return if v > 0.0 { "inf" } else { "-inf" }.into();
    }
    if v == 0.0 {
        return if v.is_sign_negative() { "-0" } else { "0" }.into();
    }
    // Get decimal exponent + 6 significant digits via %e formatting.
    let sci = format!("{v:.5e}"); // d.ddddde±X  (1 + 5 = 6 sig digits)
    let (mant, exp_s) = sci.split_once('e').unwrap();
    let exp: i32 = exp_s.parse().unwrap_or(0);
    let neg = mant.starts_with('-');
    let digits: String = mant.chars().filter(|c| c.is_ascii_digit()).collect();
    let sign = if neg { "-" } else { "" };
    if (-4..6).contains(&exp) {
        // Fixed notation.
        let int_len = (exp + 1).max(0) as usize;
        let int_part = if int_len == 0 {
            "0".to_string()
        } else if digits.len() >= int_len {
            digits[..int_len].to_string()
        } else {
            format!("{}{}", digits, "0".repeat(int_len - digits.len()))
        };
        let frac_src = if digits.len() > int_len {
            &digits[int_len..]
        } else {
            ""
        };
        let frac = frac_src.trim_end_matches('0');
        if frac.is_empty() {
            format!("{sign}{int_part}")
        } else if int_len == 0 {
            // exp < 0: leading zeros between the point and the
            // first significant digit (0.0001 → "0.0001").
            let zeros = (-exp - 1) as usize;
            format!("{sign}0.{}{frac}", "0".repeat(zeros))
        } else {
            format!("{sign}{int_part}.{frac}")
        }
    } else {
        // Scientific: d[.ddd]e±XX with trailing zeros stripped.
        let mut mant = digits.clone();
        while mant.len() > 1 && mant.ends_with('0') {
            mant.pop();
        }
        let m = if mant.len() > 1 {
            format!("{}.{}", &mant[..1], &mant[1..])
        } else {
            mant.clone()
        };
        format!(
            "{sign}{m}e{}{:02}",
            if exp < 0 { "-" } else { "+" },
            exp.abs()
        )
    }
}

/// C `printf("%f")` equivalent (6 decimals).
pub fn fmt_f(v: f64) -> String {
    format!("{v:.6}")
}

/// Parse an integer token (dec/hex/oct/bin, optional sign) from a
/// value string; trailing junk after the first token is ignored
/// (reference re-lexes the value and reads one token).
pub(super) fn parse_int_value(s: &str) -> Option<i64> {
    let s = s.trim();
    let (neg, rest) = if let Some(r) = s.strip_prefix('-') {
        (true, r)
    } else if let Some(r) = s.strip_prefix('+') {
        (false, r)
    } else {
        (false, s)
    };
    let rest: String = rest.chars().take_while(|c| !c.is_whitespace()).collect();
    let (radix, digits) = if let Some(h) = rest.strip_prefix("0x").or(rest.strip_prefix("0X")) {
        (16, h)
    } else if let Some(o) = rest.strip_prefix("0o").or(rest.strip_prefix("0O")) {
        (8, o)
    } else if let Some(b) = rest.strip_prefix("0b").or(rest.strip_prefix("0B")) {
        (2, b)
    } else {
        (10, rest.as_str())
    };
    let digits: String = digits.chars().take_while(|c| c.is_digit(radix)).collect();
    if digits.is_empty() {
        return None;
    }
    i64::from_str_radix(&digits, radix)
        .ok()
        .map(|v| if neg { -v } else { v })
}

/// Parse a float from the first token of a value string.
pub(super) fn parse_float_value(s: &str) -> Option<f64> {
    let first = s.split_whitespace().next()?;
    first
        .parse::<f64>()
        .ok()
        .or_else(|| parse_int_value(first).map(|v| v as f64))
}

/// Material float-loop keys in reference emission order
/// (`_alpha`/`_ior` shadow the table entries at i=0/i=3).
pub(super) const MTL_FLOAT_KEYS: [&str; 10] = [
    "_alpha", "_metal", "_rough", "_ior", "_sp", "_g", "_d", "_emit", "_flux", "_ldr",
];

/// Default (omitted) float per MTL_FLOAT_KEYS slot: 0.0 except
/// `_ior` (stored f[5] default 1.0 ⇒ emitted 0.0) and `_sp`
/// (f[6] default 1.0 ⇒ emitted raw default 1.0). Compared against
/// the *emitted* value: `_ior` emitted = stored−1, `_sp` raw.
pub(super) fn mtl_float_default(key: &str) -> f64 {
    match key {
        "_sp" => 1.0,
        _ => 0.0,
    }
}

/// Media type names (index by `_media` value).
pub(super) const MTL_MEDIA: [&str; 4] = ["_absorb", "_scatter", "_emit", "_sss"];

/// Render sub-dict key sets in reference block order (report 13 §2.3;
/// `_setting` tail beyond the listed flag keys is [U] in the source
/// report — the seven keys here are the documented subset).
pub(super) const RENDER_SUBDICTS: [(&str, &[&str]); 15] = [
    ("_bounce", &["_diffuse", "_specular", "_scatter", "_energy"]),
    ("_env", &["_mode"]),
    ("_inf", &["_i", "_k", "_angle", "_area", "_disk"]),
    ("_uni", &["_i", "_k"]),
    ("_ibl", &["_path", "_i", "_rot", "_angle"]),
    (
        "_atm",
        &[
            "_ray_d", "_ray_k", "_mie_d", "_mie_k", "_o3_d", "_o3_k", "_mie_g",
        ],
    ),
    ("_fog_uni", &["_d", "_k", "_g"]),
    (
        "_lens",
        &["_proj", "_fov", "_aperture", "_blade_n", "_blade_r"],
    ),
    ("_film", &["_expo", "_vig", "_aces", "_gam"]),
    ("_bloom", &["_mix", "_scale", "_aspect", "_threshold"]),
    ("_ground", &["_color", "_hor"]),
    ("_bg", &["_color"]),
    ("_edge", &["_color", "_width"]),
    ("_grid", &["_color", "_spacing", "_width", "_display"]),
    (
        "_setting",
        &["_ground", "_grid", "_edge", "_bg_c", "_bg_a", "_sw", "_aa"],
    ),
];

/// Camera mode names by numeric code (report 13 §2.3).
pub(super) const CAMERA_MODES: [&str; 5] = ["pers", "free", "orth", "iso", "none"];
