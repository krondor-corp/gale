# /// script
# requires-python = ">=3.10"
# dependencies = [
#     "numpy==2.6.0",
#     "pandas==3.1.2",
#     "statsmodels==0.15.0",
# ]
# [tool.uv]
# exclude-newer = "2027-01-01T00:00:00Z"
# ///
"""Regenerate the conditional-logit reference fixture with statsmodels.

Run via `make ref-fixtures` (or `uv run scripts/ref_logit.py`). Tests never
execute this script; `cargo test` reads the committed fixture:

  - crates/gale-sim/tests/fixtures/ref_logit.json

The fixture holds the choice situations themselves (drawn here from a fixed
seed) and what statsmodels' `ConditionalLogit` estimates from them: the
coefficients, their standard errors, the log-likelihood, and standard errors
clustered by teacher. The Rust estimator in `gale_sim::estimate` must match
all of them to 1e-6.

Model: each situation is one teacher choosing among a few schools or the
outside option (utility normalised to 0, so its feature row is all zeros).
statsmodels has no outside option of its own; a zero row in the group is
exactly that.
"""

from __future__ import annotations

import json
from pathlib import Path

import numpy as np
import pandas as pd
from statsmodels.discrete.conditional_models import ConditionalLogit

ROOT = Path(__file__).resolve().parent.parent
FIXTURE = ROOT / "crates" / "gale-sim" / "tests" / "fixtures" / "ref_logit.json"

SEED = 21
FEATURES = ["distance_km", "same_borough", "hts"]
BETA = np.array([-0.35, 0.8, -0.5])
TEACHERS = 80
SITUATIONS_PER_TEACHER = 5
CHOICE_SET = "teacher picks one of 2-5 listed vacancies or the outside option (no move)"


def draw_situations(rng: np.random.Generator) -> list[dict]:
    """Choices drawn from the planted BETA with Gumbel errors."""
    situations = []
    for teacher in range(TEACHERS):
        for _ in range(SITUATIONS_PER_TEACHER):
            n_inside = int(rng.integers(2, 6))
            x = np.column_stack(
                [
                    rng.gamma(2.0, 1.0, n_inside),
                    rng.integers(0, 2, n_inside).astype(float),
                    rng.integers(0, 2, n_inside).astype(float),
                ]
            )
            utility = np.append(x @ BETA, 0.0) + rng.gumbel(size=n_inside + 1)
            best = int(np.argmax(utility))
            situations.append(
                {
                    "cluster": teacher,
                    "alternatives": x.tolist(),
                    "chosen": None if best == n_inside else best,
                }
            )
    return situations


def long_form(situations: list[dict]) -> pd.DataFrame:
    """One row per alternative, the outside option as an all-zero row."""
    rows = []
    for group, s in enumerate(situations):
        alternatives = s["alternatives"] + [[0.0] * len(FEATURES)]
        chosen = len(s["alternatives"]) if s["chosen"] is None else s["chosen"]
        for a, x in enumerate(alternatives):
            rows.append({"group": group, "chosen": float(a == chosen), **dict(zip(FEATURES, x))})
    return pd.DataFrame(rows)


def clustered_cov(model: ConditionalLogit, params, cov, situations) -> np.ndarray:
    """Sandwich covariance clustered by teacher, with the CR1 G/(G-1) factor."""
    clusters = sorted({s["cluster"] for s in situations})
    meat_scores = {c: np.zeros(len(params)) for c in clusters}
    for group, s in enumerate(situations):
        meat_scores[s["cluster"]] += model.score_grp(group, params)
    meat = sum(np.outer(v, v) for v in meat_scores.values())
    g = len(clusters)
    return g / (g - 1) * cov @ meat @ cov


def main() -> None:
    rng = np.random.default_rng(SEED)
    situations = draw_situations(rng)
    df = long_form(situations)

    model = ConditionalLogit(df["chosen"], df[FEATURES], groups=df["group"])
    result = model.fit(method="newton", maxiter=100)
    params = np.asarray(result.params)
    cov = np.asarray(result.cov_params())
    cov_cluster = clustered_cov(model, params, cov, situations)

    fixture = {
        "source": "scripts/ref_logit.py (statsmodels ConditionalLogit, method=newton)",
        "seed": SEED,
        "choice_set": CHOICE_SET,
        "feature_names": FEATURES,
        "situations": situations,
        "beta_hat": params.tolist(),
        "se": np.sqrt(np.diag(cov)).tolist(),
        "se_cluster": np.sqrt(np.diag(cov_cluster)).tolist(),
        "loglik": float(result.llf),
    }
    FIXTURE.parent.mkdir(parents=True, exist_ok=True)
    FIXTURE.write_text(json.dumps(fixture, indent=1) + "\n")
    print(f"wrote {FIXTURE.relative_to(ROOT)}: {len(situations)} situations")
    print(result.summary())


if __name__ == "__main__":
    main()
