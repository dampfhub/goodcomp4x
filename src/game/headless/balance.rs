//! Balance overrides scoped to a simulation worker. The graphical game
//! and network sessions use the default values.

use std::cell::Cell;

use anyhow::{Context, Result, ensure};

#[derive(Clone, Copy)]
pub(super) struct Balance {
    pub damage: u32,
    pub health: u32,
    pub yields: u32,
    pub work: u32,
}

impl Default for Balance {
    fn default() -> Self {
        DEFAULT
    }
}

const DEFAULT: Balance = Balance {
    damage: 100,
    health: 100,
    yields: 100,
    work: 100,
};

thread_local! {
    static CURRENT: Cell<Balance> = const { Cell::new(DEFAULT) };
}

pub(super) fn with_balance<T>(balance: Balance, run: impl FnOnce() -> T) -> T {
    struct Restore(Balance);
    impl Drop for Restore {
        fn drop(&mut self) {
            CURRENT.set(self.0);
        }
    }
    let _restore = Restore(CURRENT.replace(balance));
    run()
}

pub(super) fn percent(value: &str) -> Result<u32> {
    let percent = value.parse().context("expected a whole percentage")?;
    ensure!(
        (25..=400).contains(&percent),
        "percentage must be in 25..=400"
    );
    Ok(percent)
}

fn scale_float(value: f32, percent: u32) -> f32 {
    if percent == 100 {
        value
    } else {
        value * (percent as f32 / 100.0)
    }
}

pub(in crate::game) fn damage(value: f32) -> f32 {
    scale_float(value, CURRENT.get().damage)
}

pub(in crate::game) fn health(value: f32) -> f32 {
    scale_float(value, CURRENT.get().health)
}

pub(in crate::game) fn tile_yields((food, wood, metal): (i32, i32, i32)) -> (i32, i32, i32) {
    let scale = CURRENT.get().yields as i32;
    if scale == 100 {
        (food, wood, metal)
    } else {
        let round = |value| (value * scale + 50) / 100;
        (round(food), round(wood), round(metal))
    }
}

pub(in crate::game) fn work(value: i32) -> i32 {
    let scale = CURRENT.get().work as i32;
    if scale == 100 {
        value
    } else {
        ((value * scale + 50) / 100).max(1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::unit::UnitType;

    #[test]
    fn worker_override_is_local_and_restores_the_shared_rules() {
        let damage_before = crate::game::combat::damage_against(20.0, 20.0);
        let hp_before = UnitType::Melee.stats().max_hp;
        with_balance(
            Balance {
                damage: 125,
                health: 75,
                yields: 150,
                work: 125,
            },
            || {
                assert_eq!(crate::game::combat::damage_against(20.0, 20.0), 37.5);
                assert_eq!(UnitType::Melee.stats().max_hp, 75.0);
                assert_eq!(tile_yields((1, 2, 3)), (2, 3, 5));
                assert_eq!(work(4), 5);
                assert_eq!(
                    std::thread::spawn(|| UnitType::Melee.stats().max_hp)
                        .join()
                        .unwrap(),
                    hp_before
                );
            },
        );
        assert_eq!(
            crate::game::combat::damage_against(20.0, 20.0),
            damage_before
        );
        assert_eq!(UnitType::Melee.stats().max_hp, hp_before);
    }
}
