//! Повторяемая «случайность».

/// Число от 0 до 1 для клетки карты. При одинаковых аргументах результат
/// всегда один и тот же, поэтому карту можно воссоздать по её seed.
/// `salt` даёт несколько независимых чисел для одной клетки.
pub fn random(seed: i32, x: usize, z: usize, salt: u32) -> f32 {
    // Перемешиваем биты умножениями и сдвигами (финал хеша MurmurHash3).
    // Большие нечётные множители разводят соседние клетки далеко друг от друга.
    let mut hash = (seed as u32)
        .wrapping_add((x as u32).wrapping_mul(0x9E37_79B1))
        .wrapping_add((z as u32).wrapping_mul(0x85EB_CA77))
        .wrapping_add(salt.wrapping_mul(0xC2B2_AE3D));
    hash ^= hash >> 16;
    hash = hash.wrapping_mul(0x85EB_CA6B);
    hash ^= hash >> 13;
    hash = hash.wrapping_mul(0xC2B2_AE35);
    hash ^= hash >> 16;
    hash as f32 / u32::MAX as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repeatable_and_evenly_spread() {
        assert_eq!(random(1, 2, 3, 4), random(1, 2, 3, 4));

        let values: Vec<f32> = (0..10_000)
            .map(|i| random(7, i % 100, i / 100, 0))
            .collect();
        assert!(values.iter().all(|value| (0.0..=1.0).contains(value)));
        let average = values.iter().sum::<f32>() / values.len() as f32;
        assert!((average - 0.5).abs() < 0.02, "{average}");
    }
}
