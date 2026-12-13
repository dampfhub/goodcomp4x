use super::*;

#[test]
fn ranged_plans_shots_from_its_start_on_both_sides() {
    let mut game = GameState::city_scenario();
    game.play_ai_turns(1);
    for team in [Team::Blue, Team::Red] {
        game.plan_ai_turn(team);
    }
    for unit in game
        .units
        .iter()
        .filter(|u| u.unit_type == UnitType::Ranged)
    {
        assert!(
            unit.planned_attack
                .is_none_or(|h| unit.pos.distance(h) <= unit.stats().attack_range)
        );
    }
}
