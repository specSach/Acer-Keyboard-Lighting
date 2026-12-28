// The studio samples the actual image, including neutral shades. Wallpaper
// algorithms deliberately boost saturation and brightness, so keep them separate.
#[derive(Clone, Copy, Default)]
struct Bin {
    rgb: [u32; 3],
    weight: u32,
}

impl Bin {
    fn mean(self) -> [u32; 3] {
        self.rgb.map(|n| (n + self.weight / 2) / self.weight)
    }
}

pub fn studio_colors(rgba: &[u8]) -> Vec<u32> {
    // At most 128² samples; even a single fully opaque bin fits in u32.
    let mut bins = vec![Bin::default(); 4096];
    for &[r, g, b, a] in rgba.as_chunks::<4>().0.iter().take(128 * 128) {
        if a == 0 || r.max(g).max(b) < 12 {
            continue;
        }
        let index = (usize::from(r >> 4) << 8) | (usize::from(g >> 4) << 4) | usize::from(b >> 4);
        let bin = &mut bins[index];
        bin.weight += u32::from(a);
        for (sum, v) in bin.rgb.iter_mut().zip([r, g, b]) {
            *sum += u32::from(v) * u32::from(a);
        }
    }
    bins.retain(|bin| bin.weight != 0);
    let mut colors = Vec::with_capacity(6);
    // Suppress near-duplicates after each pick instead of sorting every bin.
    while colors.len() < 6 {
        let Some(best) = bins.iter().max_by_key(|bin| bin.weight) else {
            break;
        };
        let [r, g, b] = best.mean();
        colors.push((r << 16) | (g << 8) | b);
        bins.retain(|bin| {
            let [x, y, z] = bin.mean();
            3 * r.abs_diff(x).pow(2) + 4 * g.abs_diff(y).pow(2) + 2 * b.abs_diff(z).pow(2)
                >= 3 * 44 * 44
        });
    }
    colors
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ignores_invisible_pixels_and_preserves_neutrals() {
        assert!(studio_colors(&[0, 0, 0, 255, 255, 0, 0, 0]).is_empty());
        assert_eq!(
            studio_colors(&[255, 255, 255, 10, 128, 128, 128, 255]),
            [0x808080, 0xffffff]
        );
    }

    #[test]
    fn keeps_an_accent_instead_of_duplicate_backgrounds() {
        let mut pixels = [16, 80, 160, 255].repeat(128 * 128 - 2);
        pixels.extend([25, 82, 176, 255, 255, 100, 0, 255]);
        assert_eq!(studio_colors(&pixels), [0x1050a0, 0xff6400]);
    }
}
