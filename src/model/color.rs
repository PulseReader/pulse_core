#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hsv {
    pub hue: f32,
    pub saturation: f32,
    pub value: f32,
}

impl Hsv {
    pub fn from_hex(hex: u32) -> Self {
        let [r, g, b] = [16, 8, 0].map(|shift| ((hex >> shift) & 0xFF) as f32 / 255.);
        let most = r.max(g).max(b);
        let range = most - r.min(g).min(b);
        let sixth = if range == 0. {
            0.
        } else if most == r {
            ((g - b) / range).rem_euclid(6.)
        } else if most == g {
            (b - r) / range + 2.
        } else {
            (r - g) / range + 4.
        };
        Self {
            hue: sixth / 6.,
            saturation: if most == 0. { 0. } else { range / most },
            value: most,
        }
    }

    pub fn hex(self) -> u32 {
        let part = |n: f32| {
            let k = (n + self.hue * 6.).rem_euclid(6.);
            let drop = self.saturation * k.min(4. - k).clamp(0., 1.);
            (self.value * (1. - drop) * 255.).round() as u32
        };
        (part(5.) << 16) | (part(3.) << 8) | part(1.)
    }

    pub fn with(mut self, color: u32) -> Self {
        if self.hex() == color {
            return self;
        }
        let new = Self::from_hex(color);
        self.value = new.value;
        if new.value > 0. {
            self.saturation = new.saturation;
        }
        if new.saturation > 0. {
            self.hue = new.hue;
        }
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_kind_of_color_survives_the_round_trip() {
        for r in (0..=255u32).step_by(15) {
            for g in (0..=255u32).step_by(15) {
                for b in (0..=255u32).step_by(15) {
                    let hex = (r << 16) | (g << 8) | b;
                    assert_eq!(Hsv::from_hex(hex).hex(), hex, "{hex:06X}");
                }
            }
        }
    }

    #[test]
    fn gray_and_black_keep_the_hue() {
        let blue = Hsv::from_hex(0x1D4DB8);
        assert_eq!(blue.with(0x808080).hue, blue.hue);
        let black = blue.with(0x000000);
        assert_eq!((black.hue, black.saturation), (blue.hue, blue.saturation));
    }
}
