use rand::seq::IteratorRandom;
use rand::Rng;

/// Picks one item uniformly at random in a single pass (reservoir sampling),
/// so memory stays constant however many items the iterator yields.
pub fn select_random<T, I, R>(items: I, rng: &mut R) -> Option<T>
where
    I: IntoIterator<Item = T>,
    R: Rng + ?Sized,
{
    items.into_iter().choose(rng)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rand::rngs::StdRng;
    use rand::SeedableRng;

    #[test]
    fn test_select_random_from_empty() {
        let mut rng = StdRng::seed_from_u64(1);
        assert!(select_random(Vec::<u8>::new(), &mut rng).is_none());
    }

    #[test]
    fn test_select_random_returns_an_item() {
        let mut rng = StdRng::seed_from_u64(1);
        let picked = select_random(vec!["A", "B"], &mut rng).unwrap();
        assert!(picked == "A" || picked == "B");
    }

    #[test]
    fn test_select_random_reaches_every_item_from_a_lazy_iterator() {
        let mut rng = StdRng::seed_from_u64(7);
        let mut seen = [false; 5];
        for _ in 0..200 {
            let picked = select_random((0..5).filter(|_| true), &mut rng).unwrap();
            seen[picked] = true;
        }
        assert!(seen.iter().all(|s| *s));
    }
}
