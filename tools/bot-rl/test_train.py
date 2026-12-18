import math
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))

from train_bc import action_features, decision_features, predict, split_games
from train_ppo import critic_features, value_vector


def decision(players):
    public = [
        {"money": 1000 * (i + 1), "assets": 0, "hand": 0, "field": []}
        for i in range(players)
    ]
    hidden = [{"hand": [], "deck": [], "graveyard": []} for _ in range(players)]
    return {
        "seat": 0,
        "view": {"state": {"players": public}},
        "critic": {"st": {"players": public, "round": 1}, "hidden": hidden},
    }


class VariablePlayerTest(unittest.TestCase):
    def test_critic_width_and_value_vector_are_player_count_independent(self):
        widths = set()
        for n in (2, 3, 4, 6, 10):
            d = decision(n)
            widths.add(len(critic_features(d)))
            values = value_vector([0.0] * len(critic_features(d)), d)
            self.assertEqual(len(values), n)
            self.assertTrue(all(math.isfinite(v) for v in values))
        self.assertEqual(len(widths), 1)
    def test_split_games_stratifies_each_player_count(self):
        games = [
            {"players": n, "game": i}
            for n in (2, 4, 10)
            for i in range(5)
        ]
        train, validation = split_games(games)
        self.assertEqual(len(train), 12)
        self.assertEqual(len(validation), 3)
        for n in (2, 4, 10):
            self.assertEqual(sum(g["players"] == n for g in train), 4)
            self.assertEqual(sum(g["players"] == n for g in validation), 1)
        self.assertTrue(all(g["game"] == 4 for g in validation))
    def test_residual_prior_changes_candidate_probability(self):
        probabilities = predict([0.0, 0.0], [[0.0, 0.0], [0.0, 0.0]], [0.9, 0.1])
        self.assertGreater(probabilities[0], probabilities[1])
        self.assertAlmostEqual(sum(probabilities), 1.0)
    def test_hierarchical_features_share_dynamic_action_width(self):
        d = decision(4)
        d["actions"] = [
            {"play": {"card": "card-a"}},
            {"answer": {"index": 2}},
        ]
        rows = decision_features(d)
        self.assertEqual(len(rows), 2)
        self.assertEqual(len(rows[0]), 67)
        self.assertEqual(len(action_features(d["actions"][0], 2)), 23)
        self.assertEqual(rows[0][-4:], [1.0, rows[0][-3], 0.0, 0.0])
        self.assertEqual(rows[1][-4], 2.0)
        self.assertEqual(rows[1][-1], 2.0 / 60.0)


if __name__ == "__main__":
    unittest.main()
