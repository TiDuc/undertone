//! Pure color logic: which color a strip of pixels "is", and whether text on it should be light or dark.

pub type Rgb = [u8; 3];

/// The dominant color of a set of pixels, or None if there are none.
///
/// Text and icons are a minority of the pixels in a strip of UI, so the most common color is the
/// background. Photos and video have no common color; there the average is the calmer choice.
pub fn dominant(pixels: &[Rgb]) -> Option<Rgb> {
    if pixels.is_empty() {
        return None;
    }
    let bin = |p: &Rgb| ((p[0] as usize >> 4) << 8) | ((p[1] as usize >> 4) << 4) | (p[2] as usize >> 4);
    let mut counts = vec![0u32; 4096];
    for p in pixels {
        counts[bin(p)] += 1;
    }
    let (best, &n) = counts.iter().enumerate().max_by_key(|(_, n)| **n)?;
    if (n as usize) * 4 < pixels.len() {
        return Some(average(pixels.iter()));
    }
    // Flat UI: return the exact most common value, so the match has no visible seam.
    let mut exact: Vec<Rgb> = pixels.iter().filter(|p| bin(p) == best).copied().collect();
    exact.sort_unstable();
    let (mut top, mut top_n, mut i) = (exact[0], 0, 0);
    while i < exact.len() {
        let run = exact[i..].iter().take_while(|p| **p == exact[i]).count();
        if run > top_n {
            (top, top_n) = (exact[i], run);
        }
        i += run;
    }
    if top_n * 4 >= exact.len() { Some(top) } else { Some(average(exact.iter())) }
}

fn average<'a>(it: impl Iterator<Item = &'a Rgb>) -> Rgb {
    let (mut s, mut n) = ([0u64; 3], 0u64);
    for p in it {
        for c in 0..3 {
            s[c] += p[c] as u64;
        }
        n += 1;
    }
    s.map(|v| (v / n.max(1)) as u8)
}

/// WCAG relative luminance, 0..1.
pub fn luminance(c: Rgb) -> f32 {
    let f = |v: u8| {
        let v = v as f32 / 255.0;
        if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
    };
    0.2126 * f(c[0]) + 0.7152 * f(c[1]) + 0.0722 * f(c[2])
}

/// Should the taskbar use its light theme (dark text) on this color? Sticky around the crossover
/// point so mid-tones do not flip back and forth.
pub fn wants_light(c: Rgb, currently_light: bool) -> bool {
    let l = luminance(c);
    if currently_light { l > 0.15 } else { l > 0.23 }
}

pub fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    let t = t.clamp(0.0, 1.0);
    let t = 1.0 - (1.0 - t) * (1.0 - t); // ease-out
    std::array::from_fn(|i| (a[i] as f32 + (b[i] as f32 - a[i] as f32) * t).round() as u8)
}

pub fn distance(a: Rgb, b: Rgb) -> u32 {
    (0..3).map(|i| a[i].abs_diff(b[i]) as u32).max().unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn background_wins_over_text() {
        let mut p = vec![[250, 250, 249]; 700];
        p.extend(vec![[20, 20, 20]; 300]);
        assert_eq!(dominant(&p), Some([250, 250, 249]));
    }

    #[test]
    fn photo_falls_back_to_average() {
        let p: Vec<Rgb> = (0..=255u8).map(|v| [v, 255 - v, v / 2]).collect();
        let c = dominant(&p).unwrap();
        assert!(distance(c, [127, 127, 63]) <= 1, "{c:?}");
    }

    #[test]
    fn empty_is_none() {
        assert_eq!(dominant(&[]), None);
    }

    #[test]
    fn theme_choice_is_sticky() {
        assert!(wants_light([255, 255, 255], false));
        assert!(!wants_light([12, 12, 12], true));
        let mid = [118, 118, 118]; // luminance ~0.18
        assert!(wants_light(mid, true));
        assert!(!wants_light(mid, false));
    }

    #[test]
    fn mix_hits_both_ends() {
        assert_eq!(mix([0, 10, 20], [200, 100, 0], 0.0), [0, 10, 20]);
        assert_eq!(mix([0, 10, 20], [200, 100, 0], 1.0), [200, 100, 0]);
    }
}
