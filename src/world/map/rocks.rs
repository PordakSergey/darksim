//! Форма скал: насколько земля поднимается над равниной внутри клеток скалы.

use fastnoise_lite::{FastNoiseLite, FractalType, NoiseType};
use glam::{Vec2, Vec3};

use super::PLAIN_HEIGHT;

/// На каком расстоянии от подножия стена достигает полной высоты, метры.
const WALL_WIDTH: f32 = 0.45;
/// Насколько подножие отступает внутрь клетки, самое большее. Не отступает
/// наружу: рядом могут стоять дома и ходить поселенцы.
const FOOT_INSET: f32 = 0.40;
/// Высота одного слоя породы. Слои выступают ступенями.
const LAYER: f32 = 0.72;

const STONE: Vec3 = Vec3::new(0.088, 0.088, 0.098);
const STONE_LIGHT: Vec3 = Vec3::new(0.128, 0.125, 0.128);
const STONE_DARK: Vec3 = Vec3::new(0.050, 0.051, 0.060);
const LICHEN: Vec3 = Vec3::new(0.064, 0.078, 0.042);

pub struct RockShape {
    noise: FastNoiseLite,
    /// Шум с острыми гребнями вместо плавных холмов.
    ridges: FastNoiseLite,
}

impl RockShape {
    pub fn new() -> Self {
        let mut noise = FastNoiseLite::with_seed(311);
        noise.set_noise_type(Some(NoiseType::OpenSimplex2));
        noise.set_frequency(Some(1.0));
        let mut ridges = FastNoiseLite::with_seed(97);
        ridges.set_noise_type(Some(NoiseType::OpenSimplex2));
        ridges.set_fractal_type(Some(FractalType::Ridged));
        ridges.set_fractal_octaves(Some(2));
        ridges.set_frequency(Some(0.15));
        Self { noise, ridges }
    }

    /// От -1 до 1.
    fn noise(&self, place: Vec2, frequency: f32) -> f32 {
        self.noise
            .get_noise_2d(place.x * frequency, place.y * frequency)
    }

    /// Высота над равниной. `inside`: расстояние до края скалы (0 на краю
    /// и снаружи), `bulk`: высота скалы в этом месте по клеткам, сглаженная.
    pub fn height(&self, place: Vec2, inside: f32, bulk: f32) -> f32 {
        if inside <= 0.0 {
            return 0.0;
        }
        let inset = FOOT_INSET * (0.5 + 0.5 * self.noise(place, 0.45));
        let wall = smooth((inside - inset) / WALL_WIDTH);
        if wall <= 0.0 {
            return 0.0;
        }
        let ridge = self.ridges.get_noise_2d(place.x, place.y);
        let top = 0.55 + bulk * 1.15 + 0.60 * ridge * (0.3 + bulk).min(1.4);
        let height = wall * top.max(0.25);

        // Слои породы: склон то почти отвесный, то почти плоский. Сдвиг шумом,
        // чтобы уступы не лежали по линейке.
        let shifted = height / LAYER + 0.9 * self.noise(place, 0.13);
        let layered = shifted.floor() + smooth(((shifted - shifted.floor()) - 0.55) / 0.40);
        let stepped = height + (layered - shifted) * LAYER * 0.88;
        // Мелкие выбоины.
        (stepped + 0.045 * self.noise(place, 1.5) * wall).max(0.0)
    }

    /// Сдвиг точки сетки в сторону: без него все грани стояли бы ровными рядами.
    pub fn jitter(&self, place: Vec2, inside: f32) -> Vec2 {
        let amount = 0.075 * (inside / 0.25).min(1.0);
        Vec2::new(
            self.noise(place + 500.0, 3.7),
            self.noise(place + 900.0, 3.7),
        ) * amount
    }

    /// Цвет одной грани камня. `ground`: цвет земли в этом месте, если грань
    /// часть склона, а не отдельный камень.
    pub fn color(&self, center: Vec3, normal: Vec3, ground: Option<Vec3>) -> Vec3 {
        let place = Vec2::new(center.x, center.z);
        // Слои породы немного разного тона, поэтому на обрывах видны полосы.
        let layer = (center.y + 0.12 * self.noise(place, 0.5)) / (LAYER * 0.33);
        let band = self.noise(Vec2::new(layer.floor() * 7.3, 0.5), 1.0);
        let mut color = STONE.lerp(STONE_LIGHT, (0.35 + 0.65 * band).clamp(0.0, 1.0));
        // Отвесное темнее: туда затекает вода, и там не лежит пыль.
        color = color.lerp(STONE_DARK, smooth((0.75 - normal.y) / 0.6) * 0.75);
        // На плоском растёт лишайник, но не везде.
        let flat = smooth((normal.y - 0.86) / 0.12);
        let patch = smooth((self.noise(place, 0.28) + 0.35 * self.noise(place, 1.4) + 0.10) / 0.35);
        color = color.lerp(LICHEN, flat * patch * 0.9);
        // Каждый скол чуть своего оттенка.
        color *= 1.0 + 0.09 * self.noise(place + center.y * 3.0, 5.0);
        // Там, где скала ещё не поднялась, это обычная земля.
        match ground {
            Some(ground) => ground.lerp(color, smooth((center.y - PLAIN_HEIGHT - 0.03) / 0.10)),
            None => color,
        }
    }
}

/// Плавный переход от 0 к 1.
fn smooth(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rock_starts_at_its_own_edge_and_rises() {
        let rocks = RockShape::new();
        let (mut low, mut high) = (0.0, 0.0);
        for i in 0..400 {
            let place = Vec2::new(i as f32 * 0.37, i as f32 * 0.21);
            assert_eq!(rocks.height(place, 0.0, 2.0), 0.0);
            assert_eq!(rocks.jitter(place, 0.0), Vec2::ZERO);
            low += rocks.height(place, 1.0, 0.5) / 400.0;
            high += rocks.height(place, 3.0, 2.5) / 400.0;
        }
        assert!(low > 0.6, "{low}");
        assert!(high > low + 1.5 && high < 4.0, "{high}");
    }
}
