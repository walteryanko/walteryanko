"""Gerar uma composição independente; não lê modelos pessoais ou corpora."""
import argparse
import json
from pathlib import Path

from pcm_score.analysis import COLLECTIONS
from pcm_score.composer import Intent, compose
from pcm_score.ir import primitive


def gerar(compassos, semente, modo):
    intent = Intent(bars=compassos, seed=semente, collection_label=modo, collection=COLLECTIONS[modo])
    result = compose(intent, None)
    return {name: primitive(result[name]) for name in ("score", "plan", "guard")}


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("saida", type=Path, help="novo arquivo JSON de partitura, plano e verificações")
    cli.add_argument("--compassos", type=int, choices=range(4, 65), default=8, metavar="4–64")
    cli.add_argument("--semente", type=int, default=42)
    cli.add_argument("--modo", choices=sorted(COLLECTIONS), default="DORIAN")
    args = cli.parse_args()
    score = gerar(args.compassos, args.semente, args.modo)
    with args.saida.open("x", encoding="utf-8") as out:
        json.dump(score, out, ensure_ascii=False, indent=2)
